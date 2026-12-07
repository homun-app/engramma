// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the grants over the API — the routes under `/api/v1` that
//! show the concessions and write their acts: `GET /grants` (the view of
//! `grants list` and of `grants tools`: the concessions with their
//! expiry, the open requests, the tools linked), `POST /grants/{id}/restrict`,
//! `POST /grants/{id}/revoke`, `POST /asks/{id}/approve` and
//! `POST /asks/{id}/deny`.
//!
//! The acts are the CLI's own functions ([`crate::grantscli`]): the same
//! gate, the same words, the same JSON — the two surfaces cannot drift.
//! A grant act has no actor by design: the DEVICE signs it (`by`), the
//! terminal or the app being only where the person asked. So nothing here
//! names `user@app`.
//!
//! `GET /grants` opens the registry as `grants list` does: on a root of
//! before the v0.7.0 the registry is born on that read (the server itself
//! never runs on a root without a cell — `open_cell` refuses it). And a
//! request's handle is not the server's: the judge of the serving cell
//! reloads on the file stamp of `grants.db`, so an act appended through a
//! request is seen exactly as the CLI's from another process.
//!
//! Like every route: [`Person`] first, the body through [`Json`] (a body
//! that is not of the type — a key that is not one of its own included —
//! is 400), the work on a thread that may block ([`blocking`]). The CLI's
//! errors arrive through [`ApiError`]'s table of them ([`super::error`]):
//! a registry's refusal — a restriction that would widen, a request
//! already closed, a word that names no action — is 400; a concession or
//! a request that is not there is 404, in the API's own words (`no such
//! concession`, `no such request`).

use std::sync::Arc;

use axum::Router;
use axum::extract::State as AxumState;
use axum::response::Response;
use axum::routing::{get, post};

use serde_json::{Map, Value};

use crate::grantscli;
use crate::output::CliError;

use super::session::Person;
use super::{ApiError, Json, Params, State, blocking, ok};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, under their full paths: [`super::v1`] merges them.
pub(super) fn routes() -> Router<Arc<State>> {
    Router::new()
        .route("/grants", get(grants))
        .route("/grants/{id}/restrict", post(restrict))
        .route("/grants/{id}/revoke", post(revoke))
        .route("/asks/{id}/approve", post(approve))
        .route("/asks/{id}/deny", post(deny))
}

/// `{id}` in the path: a concession's id, or a request's.
#[derive(serde::Deserialize)]
struct IdPath {
    id: String,
}

/// `{ "actions"?, "until"?, "note"? }`: a restriction, in the words the
/// CLI takes — `actions` the English names (`read`, `propose`…); `until`
/// a date, a duration (`+30d`, `+12h`) or `never`. A key that is not
/// one of these three is no body of this route: 400, like every body of
/// the API — and here it would change meaning (`actons` for `actions`
/// would read as "no actions").
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RestrictBody {
    #[serde(default)]
    actions: Vec<String>,
    #[serde(default)]
    until: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

/// `{ "note"? }`: why, for the audit. No other key is read: an unknown
/// one is 400 ([`RestrictBody`] says why it matters).
#[derive(serde::Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct NoteBody {
    #[serde(default)]
    note: Option<String>,
}

/// The body of a write as an object, and nothing else. Left to serde
/// alone, a struct whose fields can all be missing reads out of a
/// sequence too (`[]` would be `{}`, `["why"]` a note): no body the app
/// sends. A sequence, a string, a number — anything that is not an
/// object — is 400, in the one shape.
#[derive(serde::Deserialize)]
#[serde(bound = "T: serde::de::DeserializeOwned")]
struct Object<T>(
    /// The type, read out of the object.
    #[serde(deserialize_with = "an_object")]
    T,
);

/// An object first — only an object gets past this — then the type out
/// of it.
fn an_object<'de, T, D>(body: D) -> Result<T, D::Error>
where
    T: serde::de::DeserializeOwned,
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize as _;
    use serde::de::Error as _;
    let body = Map::<String, Value>::deserialize(body)?;
    serde_json::from_value(Value::Object(body)).map_err(D::Error::custom)
}

// ---------------------------------------------------------------------------
// what reads, and what writes
// ---------------------------------------------------------------------------

/// What the CLI said, in the one shape. A concession or a request that is
/// not there keeps the API's words — `no such …` — and not the CLI's,
/// which point at a terminal.
fn said(error: CliError, what: &str) -> ApiError {
    // 3 is the CLI's not found
    if error.code == 3 {
        ApiError::no_such(what)
    } else {
        ApiError::from(error)
    }
}

/// `GET /grants`: the concessions with their expiry, the open requests
/// and the tools — `{ preset, grants, queue, tools }`, each row as
/// `grants list --json` and `grants tools --json` write it.
async fn grants(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let view = blocking(move || grantscli::grants_view(&root, grantscli::now_ms())).await?;
    ok(&view)
}

/// `POST /grants/{id}/restrict`: narrow a concession — never wider: an
/// action it does not hold is refused with the registry's words, and
/// nothing is written; a body that names neither actions nor an expiry
/// is refused the same way. The answer is the act's JSON,
/// `done: "restricted"`.
async fn restrict(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<IdPath>,
    Json(body): Json<Object<RestrictBody>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let RestrictBody {
        actions,
        until,
        note,
    } = body.0;
    // a restriction that names neither actions nor an expiry is no
    // restriction: the registry would take it, and it would change
    // nothing — refused before the registry is opened. A date that is
    // not one keeps the CLI's own words.
    let expiry =
        grantscli::parse_until(until.as_deref().unwrap_or("never")).map_err(ApiError::from)?;
    if actions.is_empty() && expiry.is_none() {
        return Err(ApiError::bad_request(
            "a restriction names actions, an expiry, or both",
        ));
    }
    let value = blocking(move || {
        grantscli::restrict(&root, &path.id, &actions, until.as_deref(), note.as_deref())
            .map_err(|refusal| said(refusal, "concession"))
    })
    .await?;
    ok(&value)
}

/// `POST /grants/{id}/revoke`: end a concession. The answer is the act's
/// JSON, `done: "revoked"`.
async fn revoke(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<IdPath>,
    Json(body): Json<Object<NoteBody>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let value = blocking(move || {
        grantscli::revoke(&root, &path.id, body.0.note.as_deref())
            .map_err(|refusal| said(refusal, "concession"))
    })
    .await?;
    ok(&value)
}

/// `POST /asks/{id}/approve`: grant exactly what the request asked — its
/// actions, its own end (no other expiry is taken). The answer is the
/// act's JSON, `done: "granted"`.
async fn approve(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<IdPath>,
    Json(body): Json<Object<NoteBody>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let value = blocking(move || {
        grantscli::approve_ask(&root, &path.id, None, body.0.note.as_deref())
            .map_err(|refusal| said(refusal, "request"))
    })
    .await?;
    ok(&value)
}

/// `POST /asks/{id}/deny`: say no to a request — the queue closes it. The
/// answer is the act's JSON, `done: "denied"`.
async fn deny(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Params(path): Params<IdPath>,
    Json(body): Json<Object<NoteBody>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let value = blocking(move || {
        grantscli::deny_ask(&root, &path.id, body.0.note.as_deref())
            .map_err(|refusal| said(refusal, "request"))
    })
    .await?;
    ok(&value)
}
