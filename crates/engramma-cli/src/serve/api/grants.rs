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
//!
//! v0.7.1: every handler carries its `#[utoipa::path]` and its class as
//! the tag of its operation — the four acts are [`Class::Person`], the
//! local inspection is also restricted to the person. The acts answer the CLI's own JSON (`grantscli::done`):
//! [`ActOut`] stands for it in the document, and says so.

use std::sync::Arc;

use axum::extract::State as AxumState;
use axum::response::Response;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use serde_json::{Map, Value};

use crate::connect::access::repair::{LinkRequest, LinkResult, RepairRequest, RepairResult};
use crate::grantscli;
use crate::output::CliError;
use crate::profiles::{GroupRequest, GroupResult, ProfileRequest, ProfileResult};

use super::session::Person;
use super::{
    A_WRITE_WITHOUT_GUARDS, ApiError, ApiErrorOut, Class, FOREIGN_HOST, INTERNAL, Json, NO_SESSION,
    Params, State, blocking, ok,
};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, each where its `#[utoipa::path]` says: [`super::v1`]
/// merges them.
pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(grants))
        .routes(routes!(profile))
        .routes(routes!(profiles))
        .routes(routes!(repair))
        .routes(routes!(link_client))
        .routes(routes!(restrict))
        .routes(routes!(revoke))
        .routes(routes!(approve))
        .routes(routes!(deny))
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
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct RestrictBody {
    /// The actions the concession keeps, in the words the CLI takes
    /// (`read`, `propose`…). Empty: the expiry alone moves.
    #[serde(default)]
    actions: Vec<String>,
    /// When it ends: a date, a duration (`+30d`, `+12h`) or `never`.
    #[serde(default)]
    until: Option<String>,
    /// Why, for the audit.
    #[serde(default)]
    note: Option<String>,
}

/// `{ "note"? }`: why, for the audit. No other key is read: an unknown
/// one is 400 ([`RestrictBody`] says why it matters).
#[derive(serde::Deserialize, Default, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct NoteBody {
    /// Why, for the audit.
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
#[utoipa::path(
    get,
    path = "/api/v1/grants",
    operation_id = "grants",
    summary = "The concessions with their expiry, the open requests and the tools linked",
    description = "The grants view with an optional local stdio inspection for the person. On a root of before the v0.7.0 the registry is born on this read.",
    responses(
        (status = OK, description = "The grants of the root.", body = crate::grantscli::GrantsView),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn grants(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let view = blocking(move || {
        let mut view = grantscli::grants_view(&root, grantscli::now_ms())?;
        view.access = crate::connect::access::inspect(&root, &view.tools);
        Ok::<_, CliError>(view)
    })
    .await?;
    ok(&view)
}

/// `POST /grants/{id}/restrict`: narrow a concession — never wider: an
/// action it does not hold is refused with the registry's words, and
/// nothing is written; a body that names neither actions nor an expiry
/// is refused the same way. The answer is the act's JSON,
/// `done: "restricted"`.
#[utoipa::path(
    post,
    path = "/api/v1/grants/{id}/restrict",
    operation_id = "restrict",
    summary = "Narrow a concession — never wider",
    description = "An action the concession does not hold is refused with the registry's words, and nothing is written. The act is signed by this device: it carries no actor. The answer is the act's JSON, `done: \"restricted\"`.",
    params(("id" = String, Path, description = "The concession's id.")),
    request_body(content = RestrictBody, description = "An object, and nothing else: a sequence, a string or a number is 400."),
    responses(
        (status = OK, description = "The act's JSON.", body = ActOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No such concession.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one; a restriction that names neither actions nor an expiry; an action the concession does not hold, or a word that names none; an `until` that is not a date; a restriction that would widen.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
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
#[utoipa::path(
    post,
    path = "/api/v1/grants/{id}/revoke",
    operation_id = "revoke",
    summary = "End a concession",
    description = "The act is signed by this device: it carries no actor. The answer is the act's JSON, `done: \"revoked\"`.",
    params(("id" = String, Path, description = "The concession's id.")),
    request_body(content = NoteBody, description = "An object, and nothing else: a sequence, a string or a number is 400."),
    responses(
        (status = OK, description = "The act's JSON.", body = ActOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No such concession.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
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
#[utoipa::path(
    post,
    path = "/api/v1/asks/{id}/approve",
    operation_id = "approve_ask",
    summary = "Grant exactly what a request asked",
    description = "Its actions and its own end — no other expiry is taken; the request closes. The act is signed by this device: it carries no actor. The answer is the act's JSON, `done: \"granted\"`.",
    params(("id" = String, Path, description = "The request's id.")),
    request_body(content = NoteBody, description = "An object, and nothing else: a sequence, a string or a number is 400."),
    responses(
        (status = OK, description = "The act's JSON.", body = ActOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No such request.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "The request is closed already; a body that is not of this one.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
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
#[utoipa::path(
    post,
    path = "/api/v1/asks/{id}/deny",
    operation_id = "deny_ask",
    summary = "Say no to a request",
    description = "The request closes, and nothing is granted. The act is signed by this device: it carries no actor. The answer is the act's JSON, `done: \"denied\"`.",
    params(("id" = String, Path, description = "The request's id.")),
    request_body(content = NoteBody, description = "An object, and nothing else: a sequence, a string or a number is 400."),
    responses(
        (status = OK, description = "The act's JSON.", body = ActOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "No such request.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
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

/// What the four acts answer: the JSON the CLI prints for an act with
/// `--json`, `done` first (`grantscli::act_json`). For the document
/// only — the answer is the CLI's own value, never one of this type: the
/// keys are the ones every act carries, and those of its kind. The fields
/// are read by the derive, never by code.
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
struct ActOut {
    /// What was done: `restricted`, `revoked`, `granted` or `denied`.
    #[schema(example = "restricted")]
    done: String,
    /// The id of the act: a ULID.
    #[schema(example = "01M96HRA5HXVPK04EKHPX9ZKP4")]
    id: String,
    /// Its kind: `restringi`, `revoca`, `concedi` or `nega`.
    kind: String,
    /// Who the act is about, as `grants list` names it and as `act_json`
    /// writes it: `tool:<id>`, `host:*` or a label — or nothing, when the
    /// act names no one. A string, never an object.
    subject: Option<String>,
    /// The cell it is on, when it names one.
    cell: Option<String>,
    /// The actions it names: empty for the kinds that name none.
    #[schema(example = json!(["read"]))]
    actions: Vec<String>,
    /// When the concession ends: milliseconds of the Unix epoch. `null`
    /// when it does not, and for the kinds that name no end.
    #[schema(example = json!(null))]
    until_ms: Option<u64>,
    /// When the act was written: RFC 3339, in UTC.
    at: String,
    /// The device that signed it — the signing comes from the device; the
    /// act carries no actor.
    by: String,
}

#[utoipa::path(
    post, path="/api/v1/grants/profile",operation_id="profile",
    summary="Preview or apply a local tool profile",
    request_body(content=ProfileRequest,description="Review token omitted for preview."),
    responses(
        (status=OK,description="Profile result.",body=ProfileResult),
        (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
        (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
        (status=BAD_REQUEST,description="Invalid or stale plan.",body=ApiErrorOut),
        (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)
    ),tag=Class::Person.as_str(),
)]
async fn profile(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<Object<ProfileRequest>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let result = blocking(move || body.0.execute(&root)).await?;
    ok(&result)
}

#[utoipa::path(
    post, path="/api/v1/grants/profiles",operation_id="profiles",
    summary="Preview or apply selected cells for local tools atomically",
    request_body(content=GroupRequest,description="Review token omitted for preview."),
    responses(
        (status=OK,description="Profile result.",body=GroupResult),
        (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
        (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
        (status=BAD_REQUEST,description="Invalid or stale plan.",body=ApiErrorOut),
        (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)
    ),tag=Class::Person.as_str(),
)]
async fn profiles(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<Object<GroupRequest>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let result = blocking(move || body.0.execute(&root)).await?;
    ok(&result)
}

#[utoipa::path(
    post, path="/api/v1/assistants/repair",operation_id="repair",
    summary="Review or repair a local assistant launch without changing permissions",
    request_body(content=RepairRequest,description="Review token omitted for preview."),
    responses(
        (status=OK,description="Reviewed launch settings.",body=RepairResult),
        (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
        (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
        (status=BAD_REQUEST,description="Invalid or stale plan.",body=ApiErrorOut),
        (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)
    ),tag=Class::Person.as_str(),
)]
async fn repair(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<Object<RepairRequest>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let result = blocking(move || body.0.execute(&root)).await?;
    ok(&result)
}
#[utoipa::path(
    post, path="/api/v1/assistants/link",operation_id="link_client",
    summary="Review a local connection or disconnect and revoke",
    request_body(content=LinkRequest,description="Review token omitted for preview."),
    responses(
        (status=OK,description="Reviewed launch settings.",body=LinkResult),
        (status=UNAUTHORIZED,description=NO_SESSION,body=ApiErrorOut),
        (status=FORBIDDEN,description=A_WRITE_WITHOUT_GUARDS,body=ApiErrorOut),
        (status=BAD_REQUEST,description="Invalid or stale plan.",body=ApiErrorOut),
        (status=INTERNAL_SERVER_ERROR,description=INTERNAL,body=ApiErrorOut)
    ),tag=Class::Person.as_str(),
)]
async fn link_client(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    Json(body): Json<Object<LinkRequest>>,
) -> Result<Response, ApiError> {
    let root = state.root.clone();
    let cell = state.cell_name.clone();
    let result = blocking(move || body.0.execute(&root, cell)).await?;
    ok(&result)
}
