// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the routes of `engramma serve` — the way in (`/enter`), the
//! mint (`/mint`), what the app asks first and what this server serves
//! (`/api/v1`) — with the boundary of the API: the rule that under
//! `/api/` nobody hears anything without being in, and the two fallbacks
//! that keep it.
//!
//! v0.7.1: the memory and its decisions are two more files of routes,
//! [`memory`] and [`decisions`], merged into [`v1`]. What they share is
//! here: the extractors that keep every refusal in the one shape —
//! [`TheCell`] (the cell of the path is THE cell), [`Params`] (the path,
//! typed), [`Json`] (the body) — the one road to the engine ([`engine`]),
//! and the shape of what goes out (the types ending in `Out`), built from
//! the engine's types and never through the engine's own serialization:
//! the engine stays free to change.
//!
//! The other sections of the app — grants, devices, assistants, settings,
//! updates — are two more files, [`grants`] and [`system`], merged the
//! same way. They read the root rather than the cell (the registry of the
//! grants, `reviewers.yaml`, this computer), through the functions the
//! CLI shares with them, on the same thread off the runtime
//! ([`blocking`]).
//!
//! The handlers live in this folder; where they sit is
//! [`super::router`]'s — the fence, where `/api/` begins, and the
//! registration of the fallbacks, in the order the rule needs. v0.7.1:
//! outside the API the fallback is also where the interface of the app
//! answers, when the binary carries one ([`super::ui`]) — behind the
//! session, like everything here.
//!
//! v0.7.1: every handler carries its `#[utoipa::path]` — the method, the
//! path, the parameters, the body, the answers — and [`routes`] registers
//! it where the attribute says and tells the OpenAPI document of it
//! ([`super::openapi`]): the router and the document come from one
//! declaration. The tag of each operation is the class of the route
//! ([`super::openapi::Class`]); `/enter` and `/mint`, which are no API,
//! are tagged `session`. A 200 is a value of a type ending in `Out`, so
//! the schema of the document is the shape of the answer.

mod decisions;
mod documents;
mod grants;
mod memory;
mod query;
mod relevance;
mod system;
pub(super) mod transfer;

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{FromRequest, FromRequestParts, RawQuery, Request, State as AxumState};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use engramma_core::cell::VersionEntry;
use engramma_core::cell::proposals::{DecisionRow, ProposalMode, ProposalRow};
use engramma_core::docs::{PassageCite, round_bbox};
use engramma_core::format::NoteType;
use engramma_core::search::{Hit, Neighbor, TagInfo};
use engramma_core::{Cell, CellError, Note};
use ulid::Ulid;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::review::same_secret;

// what every operation of the document repeats: the statuses, the cell of
// the path, the class of the route — here for this folder and the folders
// below it
use super::error::{
    A_WRITE_WITHOUT_GUARDS, ANOTHER_CELL, ApiError, ApiErrorOut, FOREIGN_HOST, INTERNAL, NO_SESSION,
};
use super::openapi::{self, Class, THE_CELL};
use super::session::{self, Person};
use super::{Serving, State, json, ui, under_api};

/// The entry: the token in the URL is used once, exchanged for the cookie,
/// and the address is rewritten clean.
#[utoipa::path(
    get,
    path = "/enter",
    operation_id = "enter",
    summary = "The way in: an entry token becomes the session cookie",
    params(("token" = String, Query, description = "The way in `engramma app` printed: 64 hex characters, good once.")),
    responses(
        (status = SEE_OTHER, description = "The token is spent. The browser is sent on to `/` with the session cookie set: `engramma_app_<port>`, HttpOnly, SameSite=Strict.", headers(
            ("Location" = String, description = "Where the browser goes: `/`."),
            ("Set-Cookie" = String, description = "The session cookie, under the name of the port."),
        )),
        (status = UNAUTHORIZED, description = "No token, one that is not a token, or one already used: run `engramma app` again.", body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
    ),
    tag = "session",
)]
pub(super) async fn enter(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(query): RawQuery,
) -> Response {
    // the token is hex: it never needs decoding, and anything else is
    // simply not it
    let token = query.as_deref().and_then(|query| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("token="))
    });
    let Some(secret) = token.and_then(|token| state.sessions.enter(token)) else {
        return session::unknown_token().into_response();
    };
    let mut response = Redirect::to("/").into_response();
    let cookie = format!(
        "{}={secret}; HttpOnly; SameSite=Strict; Path=/",
        session::cookie_name(state.port)
    );
    // cannot fail (a name and a hex secret) — and without the cookie nobody comes in
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

/// v0.7.1-a: the mint — a fresh way in for `engramma app`, when a server
/// is already running. The bearer is the mint secret of `serve.json`,
/// compared through `same_secret`; anything else is 401, in the one shape.
///
/// No CSRF token is asked: nothing here is a cookie. A browser attaches no
/// bearer of its own, and a script of another origin stops at the preflight
/// this server never answers.
#[utoipa::path(
    post,
    path = "/mint",
    operation_id = "mint",
    summary = "A fresh entry for the app, for the bearer of serve.json",
    params(("Authorization" = String, Header, description = "`Bearer <mint_secret>`: the `mint_secret` of `serve.json`.")),
    responses(
        (status = OK, description = "An entry nobody has used yet, on the address the server bound.", body = MintedOut),
        (status = UNAUTHORIZED, description = "No bearer, or one that is not the secret of the file.", body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
    ),
    tag = "session",
)]
pub(super) async fn mint(
    AxumState(state): AxumState<Arc<State>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let shown =
        session::text(&headers, "authorization").and_then(|value| value.strip_prefix("Bearer "));
    if !shown.is_some_and(|shown| same_secret(shown, &state.mint_secret)) {
        return Err(ApiError::unauthorized(
            "A mint takes the bearer of serve.json: the server's own mint secret",
        ));
    }
    let fresh = Serving::new(&state.base, &state.sessions.issue_entry());
    ok(&MintedOut { url: fresh.entry })
}

/// What `POST /mint` answers: the way in, good once.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct MintedOut {
    /// `{base}/enter?token=<64 hex characters>`: an entry nobody has used
    /// yet, on the address the server bound.
    #[schema(example = "http://127.0.0.1:43110/enter?token=<64 hex characters>")]
    url: String,
}

/// The `/api/v1` router: routes only, each where its `#[utoipa::path]`
/// says. It sets no fallback and no `method_not_allowed_fallback` of its
/// own — the rule is in [`super::router`], at ITS
/// `method_not_allowed_fallback`, the last call there that touches a
/// route.
pub(super) fn v1() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(session))
        .routes(routes!(capabilities))
        .routes(routes!(openapi::openapi))
        // merged under their full paths — not nested: axum 0.8 does not
        // nest under a path that carries a parameter, and the document
        // wants the whole path on each operation
        .merge(memory::routes())
        .merge(decisions::routes())
        // v0.7.1: the other sections of the app
        .merge(grants::routes())
        .merge(system::routes())
        // v0.7.7: documents
        .merge(documents::routes())
        // the whole memory in one file, out and in
        .merge(transfer::routes())
}

/// What the app asks first: the CSRF token of its session, and who acts.
#[utoipa::path(
    get,
    path = "/api/v1/session",
    operation_id = "session",
    summary = "What every write of this session repeats, and who acts",
    responses(
        (status = OK, description = "The CSRF token of the session, and `actor`: what the person's own acts are signed with. The grants' acts are signed by the device; the bulk revert is signed `user@bulk-revert`.", body = SessionOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn session(
    AxumState(state): AxumState<Arc<State>>,
    person: Person,
) -> Result<Response, ApiError> {
    ok(&SessionOut {
        csrf: state.sessions.csrf(person.session()),
        actor: session::APP_ACTOR,
    })
}

/// What `GET /session` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct SessionOut {
    /// The CSRF token of this session: 32 hex characters, what every
    /// write of it repeats in `X-Engramma-CSRF`.
    #[schema(example = "7d1f0c9a3b5e8246a0c1d3e5f7b9a2c4")]
    csrf: String,
    /// The actor the person's own acts are signed with: the person's hand,
    /// in the app — the decision, the restore, the single revert, the policy.
    /// The grants' acts are signed by the device; the bulk revert is signed
    /// `user@bulk-revert`.
    #[schema(example = "user@app")]
    actor: &'static str,
}

/// What this server serves: the version, the sections of the app, the
/// connection it came through, and the cell.
#[utoipa::path(
    get,
    path = "/api/v1/capabilities",
    operation_id = "capabilities",
    summary = "What this server serves",
    responses(
        (status = OK, description = "The version of the binary, the sections of the app it answers for, the device it is called, and the one cell it serves.", body = CapabilitiesOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn capabilities(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
) -> Result<Response, ApiError> {
    let state_bg = Arc::clone(&state);
    let documents_cells = blocking(move || Ok::<_, ApiError>(state_bg.documents_cells())).await?;
    ok(&CapabilitiesOut {
        version: env!("CARGO_PKG_VERSION"),
        sections: vec![
            "memory",
            "documents",
            "grants",
            "devices",
            "updates",
            "settings",
        ],
        connection: ConnectionOut {
            id: "local",
            label: state.label.clone(),
        },
        cell: state.cell_name.clone(),
        documents_cells,
    })
}

/// What `GET /capabilities` answers.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct CapabilitiesOut {
    /// The version of the binary.
    version: &'static str,
    /// The sections of the app this server answers for.
    sections: Vec<&'static str>,
    /// The connection the app came through.
    connection: ConnectionOut,
    /// The primary cell this server serves: the one `--cell` named. It is
    /// the `{cell}` of every path under `/api/v1/cells/…` — the app
    /// reads it here and never writes `default` by its own hand.
    cell: String,
    /// Existing `Documents` cells under this root (sorted by name); empty
    /// before the first document is added.
    documents_cells: Vec<String>,
}

/// The connection: local, always, in this phase.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct ConnectionOut {
    /// `local`: the app talks to this computer, on the loopback.
    id: &'static str,
    /// What this computer is called — the name of the device in the
    /// root's device list, else the computer's own name.
    label: String,
}

// ---------------------------------------------------------------------------
// the boundary of the API
// ---------------------------------------------------------------------------

/// The one rule of the boundary: under `/api/` the person has to be in —
/// `Person` decides, and for a write asks its guards.
///
/// # Errors
///
/// The refusal of [`Person`]: 401 without a live session, 403 for a write
/// without its guards.
async fn person_if_under_api(parts: &mut Parts, state: &Arc<State>) -> Result<(), ApiError> {
    if under_api(parts.uri.path()) {
        Person::from_request_parts(parts, state).await.map(|_| ())?;
    }
    Ok(())
}

/// An unknown path. Under the API the person has to be in even to hear
/// that: a stranger gets the 401, never a map of the routes.
///
/// v0.7.1: outside the API, the interface of the app answers where the
/// binary carries one ([`super::ui::answers`]) — in this order. `GET`
/// and `HEAD` alone: no route of the app writes, and another method is
/// the 405 of a path that is there. Then the person, on EVERY path: a
/// stranger hears the 401 of the gate for the index, a hashed file and a
/// file that is not there alike, and learns nothing of the interface. In
/// session, what the path answers: a file of the table, the index at
/// every route of the app, and the 404 in the one shape for a file that
/// is not there ([`super::ui::Answer`]). A binary built without
/// `app/dist/` carries an empty table: no path is the interface's, and
/// every answer outside the API is the 404 it always was.
pub(super) async fn not_found(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<Response, ApiError> {
    // the rule of the boundary first: under the API nothing changed
    person_if_under_api(&mut parts, &state).await?;
    let path = parts.uri.path();
    if under_api(path) {
        return Err(ApiError::not_found());
    }
    let Some(what) = ui::answers(path) else {
        return Err(ApiError::not_found());
    };
    if !matches!(parts.method.as_str(), "GET" | "HEAD") {
        return Err(ApiError::wrong_method());
    }
    Person::from_request_parts(&mut parts, &state).await?;
    Ok(what.into_response())
}

/// A route that exists, called with a method it does not take. Under the
/// API the person has to be in, and a write has to carry its guards.
pub(super) async fn wrong_method(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::wrong_method())
}

// ---------------------------------------------------------------------------
// what reads a request, and never answers in another shape
// ---------------------------------------------------------------------------

/// The cell of a route: `{cell}` in the path, resolved against the primary
/// cell this server serves (`--cell`) and every `Documents` cell in its root.
/// Any other name (including other memory cells) is 404. Placed after
/// [`Person`] in a handler's arguments — axum runs extractors in parameter
/// order — so a stranger gets 401 before learning whether any cell exists.
pub(super) struct TheCell {
    pub name: String,
    pub cell: Cell,
}

impl FromRequestParts<Arc<State>> for TheCell {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<State>,
    ) -> Result<Self, Self::Rejection> {
        let Params(path) =
            Params::<HashMap<String, String>>::from_request_parts(parts, state).await?;
        let Some(name) = path.get("cell").cloned() else {
            return Err(ApiError::no_such("cell"));
        };
        if name == state.cell_name {
            return Ok(Self {
                name,
                cell: state.cell.clone(),
            });
        }
        let state_bg = Arc::clone(state);
        let lookup = name.clone();
        let cell = blocking(move || state_bg.open_served_cell(&lookup)).await?;
        Ok(Self { name, cell })
    }
}

/// The parameters of the path, typed — axum's `Path` behind the one
/// shape: its own rejections answer in text/plain, here each of them is
/// 400 `BAD_REQUEST`, with axum's words.
#[derive(Clone, Copy, Default)]
pub(super) struct Params<T>(pub T);

impl<S, T> FromRequestParts<S> for Params<T>
where
    S: Send + Sync,
    T: serde::de::DeserializeOwned + Send,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        axum::extract::Path::<T>::from_request_parts(parts, state)
            .await
            .map(|axum::extract::Path(value)| Self(value))
            .map_err(|refusal| ApiError::bad_request(refusal.body_text()))
    }
}

/// The body of a write, typed — axum's `Json` behind the one shape: a
/// body that is not JSON, or is not of the type, is 400 `BAD_REQUEST`,
/// with axum's words. (The content type is [`Person`]'s to ask first:
/// 403.) Last in a handler's arguments: it is the one that reads the
/// body.
#[derive(Clone, Copy, Default)]
pub(super) struct Json<T>(pub T);

impl<T, S> FromRequest<S> for Json<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        axum::Json::<T>::from_request(request, state)
            .await
            .map(|axum::Json(value)| Self(value))
            .map_err(|refusal| ApiError::bad_request(refusal.body_text()))
    }
}

// ---------------------------------------------------------------------------
// the engine, and the answer
// ---------------------------------------------------------------------------

/// The one road to the engine from a handler: a clone of the cell is
/// handed to a thread that may block, so the runtime never waits on the
/// cell's locks and no lock is held across an `await`. `work` answers
/// with the engine's own error, which [`ApiError`] knows how to say; a
/// `work` that panics is 500 `ENGINE`.
pub(super) async fn engine<T, E, F>(cell: &Cell, work: F) -> Result<T, ApiError>
where
    F: FnOnce(Cell) -> Result<T, E> + Send + 'static,
    T: Send + 'static,
    E: Send + 'static,
    ApiError: From<E>,
{
    let cell = cell.clone();
    off_the_runtime(move || work(cell), "the engine could not answer").await
}

/// v0.7.1: work that may block and does not touch the cell — the registry
/// of the grants, `connect`'s reading of this computer, the update check
/// — on a thread of its own, as [`engine`] does: the runtime never waits,
/// and a panic is 500 `ENGINE`. `work` answers with an error
/// [`ApiError`] knows (the CLI's, the engine's).
pub(super) async fn blocking<T, E, F>(work: F) -> Result<T, ApiError>
where
    F: FnOnce() -> Result<T, E> + Send + 'static,
    T: Send + 'static,
    E: Send + 'static,
    ApiError: From<E>,
{
    off_the_runtime(work, "the server could not answer").await
}

/// The thread both roads take: a closure that may block, off the runtime;
/// one that panics is 500 `ENGINE`, with `died` as its words.
async fn off_the_runtime<T, E, F>(work: F, died: &'static str) -> Result<T, ApiError>
where
    F: FnOnce() -> Result<T, E> + Send + 'static,
    T: Send + 'static,
    E: Send + 'static,
    ApiError: From<E>,
{
    match tokio::task::spawn_blocking(work).await {
        Ok(answer) => answer.map_err(ApiError::from),
        Err(_) => Err(ApiError::engine(died)),
    }
}

/// A 200 whose body is a value of the API.
pub(super) fn ok(value: &impl serde::Serialize) -> Result<Response, ApiError> {
    serde_json::to_value(value)
        .map(|value| json(StatusCode::OK, value))
        .map_err(|_| ApiError::engine("the answer could not be written"))
}

// ---------------------------------------------------------------------------
// what goes out: the engine's types, in shapes of the API's own
// ---------------------------------------------------------------------------

/// A note as the API gives it: the KEYS of the engine's own note JSON
/// (`Note::to_json`), under the same names — and each of them always
/// there, `null` or empty where the note has nothing: the app reads one
/// shape from every note.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct NoteOut {
    /// The note's id: a ULID.
    #[schema(example = "01M96HRA5HXVPK04EKHPX9ZKP4")]
    pub id: String,
    /// `fact`, `person`, `note`…
    #[schema(example = "fact")]
    #[serde(rename = "type")]
    pub note_type: String,
    pub title: Option<String>,
    pub body: String,
    pub tags: Vec<String>,
    pub scope: Option<String>,
    /// The note's language, when it has one.
    pub lang: Option<String>,
    /// Who wrote it (`user`, `cli`, `mcp:<label>`…): the note's `actor`
    /// in the filters of the list.
    pub source: String,
    /// `stated`, `inferred`, `external`…
    pub confidence: String,
    /// `active`, `superseded`, `quarantined`, `deleted`.
    #[schema(example = "active")]
    pub status: String,
    /// From when the note holds: a day (`YYYY-MM-DD`) or an RFC 3339
    /// datetime in UTC; `null` when always.
    #[schema(example = "2026-09-01")]
    pub valid_from: Option<String>,
    /// Until when it held; `null` while it does.
    #[schema(example = json!(null))]
    pub valid_to: Option<String>,
    /// The notes this one corrected, when it is a correction.
    pub supersedes: Vec<String>,
    /// When the note was born: RFC 3339, in UTC.
    #[schema(example = "2026-12-07T09:41:02Z")]
    pub created_at: String,
    /// When it last changed: RFC 3339, in UTC.
    #[schema(example = "2026-12-07T09:41:02Z")]
    pub updated_at: String,
    /// The `x-*` extensions, as the engine writes them: pairs, in the
    /// order of the note.
    pub x: Vec<(String, serde_json::Value)>,
}

impl From<&Note> for NoteOut {
    fn from(note: &Note) -> Self {
        Self {
            id: note.id.to_string(),
            note_type: note.note_type.as_str().to_string(),
            title: note.title.clone(),
            body: note.body.clone(),
            tags: note.tags.clone(),
            scope: note.scope.clone(),
            lang: note.lang.map(|lang| lang.as_str().to_string()),
            source: note.source.clone(),
            confidence: note.confidence.as_str().to_string(),
            status: note.status.as_str().to_string(),
            valid_from: note.valid_from.as_ref().map(|v| v.to_db_string()),
            valid_to: note.valid_to.as_ref().map(|v| v.to_db_string()),
            supersedes: note.supersedes.iter().map(Ulid::to_string).collect(),
            created_at: note.created_at.to_db_string(),
            updated_at: note.updated_at.to_db_string(),
            x: note
                .extensions
                .iter()
                .map(|(key, value)| (key.clone(), value.to_json()))
                .collect(),
        }
    }
}

/// One version of a note's story.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct VersionOut {
    /// The version: from 1, one more per change.
    pub version: i64,
    /// The operation that wrote it: a ULID.
    pub op_id: String,
    pub note: NoteOut,
}

impl From<&VersionEntry> for VersionOut {
    fn from(entry: &VersionEntry) -> Self {
        Self {
            version: entry.version,
            op_id: entry.op_id.to_string(),
            note: NoteOut::from(&entry.note),
        }
    }
}

/// A proposal of the queue, as the app reads it to decide.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct ProposalOut {
    /// The proposal's id: a ULID — the id of its note too.
    pub id: String,
    /// `new` or `supersede`.
    pub mode: &'static str,
    /// The note a correction would replace, when it is one.
    pub target: Option<String>,
    /// That note's body as it stands now — what the person compares the
    /// correction with. `None` for a new fact, and when the target is
    /// gone (purged).
    pub target_text: Option<String>,
    /// Who proposed it (`mcp:<label>`).
    pub proposer: String,
    /// The client it came through, when it said so.
    pub client: Option<String>,
    /// Why the assistant proposed it.
    pub reason: Option<String>,
    /// `pending`, `accepted`, `rejected`, `reverted`… as the queue says it.
    #[schema(example = "pending")]
    pub state: &'static str,
    /// When it was proposed: RFC 3339, in UTC.
    pub proposed_at: String,
    /// Who decided it, when it was decided: `user@app` from the app,
    /// `user@cli` from the terminal, `reviewer:<name>` for an automatic
    /// decision.
    pub decided_by: Option<String>,
    /// When it was decided: RFC 3339, in UTC.
    pub decided_at: Option<String>,
    /// The reason of the decision, when the person gave one.
    pub decision_reason: Option<String>,
    /// The verdict of the automatic review, when one ran.
    #[schema(value_type = Option<Object>)]
    pub review: Option<serde_json::Value>,
    /// An automatic review was tried, and failed: the proposal is the
    /// person's to decide.
    pub auto_failed: bool,
    /// Why it failed, in the engine's words — read from the proposal's
    /// own operation, where the engine keeps it.
    pub review_error: Option<String>,
    pub note: NoteOut,
}

impl ProposalOut {
    /// The row of the queue with what the queue listing does not carry:
    /// the error of a failed review, and the text of the target.
    pub(super) fn read(cell: &Cell, row: &ProposalRow) -> Result<Self, CellError> {
        let target_text = match row.target {
            // gone (purged): nothing to compare with
            Some(target) => match cell.get(&target) {
                Ok(note) => Some(note.body),
                Err(CellError::NoteNotFound(_)) => None,
                Err(other) => return Err(other),
            },
            None => None,
        };
        Ok(Self {
            target_text,
            review_error: cell.review_error(&row.id)?,
            id: row.id.to_string(),
            mode: match row.mode {
                ProposalMode::New => "new",
                ProposalMode::Supersede(_) => "supersede",
            },
            target: row.target.map(|target| target.to_string()),
            proposer: row.proposer.clone(),
            client: row.client.clone(),
            reason: row.reason.clone(),
            state: row.state.as_str(),
            proposed_at: row.proposed_at.clone(),
            decided_by: row.decided_by.clone(),
            decided_at: row.decided_at.clone(),
            decision_reason: row.decision_reason.clone(),
            review: row.review.clone(),
            auto_failed: row.auto_failed,
            note: NoteOut::from(&row.note),
        })
    }
}

/// A decision of the registry.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct DecisionOut {
    /// The decision's operation: what a revert takes — a ULID.
    pub op_id: String,
    /// The proposal it decided: a ULID.
    pub proposal: String,
    /// The note the decided proposal would have replaced, when it was a
    /// correction.
    pub target: Option<String>,
    /// `accept` or `reject`, as the registry says it.
    #[schema(example = "accept")]
    pub decision: String,
    /// Who decided: `user@app` from the app, `user@cli` from the terminal,
    /// `reviewer:<name>` for an automatic decision.
    pub actor: String,
    /// When: RFC 3339, in UTC.
    pub decided_at: String,
    /// The reason of the decision, when one was given.
    pub reason: Option<String>,
    /// What the automatic review said, when one decided.
    #[schema(value_type = Option<Object>)]
    pub review: Option<serde_json::Value>,
    /// `active`, or `reverted` once a revert cancelled it.
    pub state: &'static str,
    /// v0.7.1: the operation that cancelled the decision, when one did —
    /// a ULID, as the registry keeps it; `null` while the decision stands.
    pub reverted_by: Option<String>,
    /// v0.7.1: the name of the note decided — its title, else the first
    /// line of its text —, so a list says what was decided and not only
    /// its id; `null` when the note is no longer there to read.
    pub title: Option<String>,
}

impl DecisionOut {
    /// The decision, with the name of the note it decided.
    pub(super) fn named(row: &DecisionRow, note: Option<&engramma_core::format::Note>) -> Self {
        let mut out = Self::from(row);
        out.title = note.map(|note| match note.title.as_deref().map(str::trim) {
            Some(title) if !title.is_empty() => title.to_string(),
            _ => note
                .body
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string(),
        });
        out
    }
}

impl From<&DecisionRow> for DecisionOut {
    fn from(row: &DecisionRow) -> Self {
        Self {
            op_id: row.op_id.to_string(),
            proposal: row.proposal.to_string(),
            target: row.target.map(|target| target.to_string()),
            decision: row.decision.clone(),
            actor: row.actor.clone(),
            decided_at: row.decided_at.clone(),
            reason: row.reason.clone(),
            review: row.review.clone(),
            state: match row.state() {
                engramma_core::cell::proposals::DecisionState::Active => "active",
                engramma_core::cell::proposals::DecisionState::Reverted => "reverted",
            },
            reverted_by: row.reverted_by.map(|op| op.to_string()),
            title: None,
        }
    }
}

/// Structured citation attached to a `passage` search hit.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct CiteOut {
    /// Parent document title.
    pub document: String,
    /// Parent document ULID, when resolved.
    pub document_id: Option<String>,
    /// 1-based page number, if any.
    pub page: Option<u32>,
    /// Format-specific locator (`"slide 3"`, `"Sheet1!A1:C10"`, etc.), if any.
    pub locator: Option<String>,
    /// Normalised bounding box `[x0, y0, x1, y1]` in `0.0..=1.0`, rounded to 4 decimal places.
    pub bbox: Option<[f64; 4]>,
    /// Enclosing section heading, slide title, or worksheet name, if any.
    pub section: Option<String>,
}

/// A result of a search: its kind, cell, score, note, and (for passages)
/// structured and human-readable citation.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct HitOut {
    /// Hidden by default in the app: "related" is too far from the best
    /// result of this search.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary: Option<&'static str>,
    /// Candidate lists contributing to this result: text, vector, graph.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<&'static str>,
    /// A weak match should be checked against its source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weak: Option<bool>,
    /// `"note"` for memory notes, `"passage"` for document passages.
    #[schema(example = "note")]
    pub kind: &'static str,
    /// The cell this result came from.
    #[schema(example = "default")]
    pub cell: String,
    /// Normalised for display: the best hit is `1.0`.
    #[schema(example = 1.0)]
    pub score: f64,
    pub note: NoteOut,
    /// Structured citation for `passage` hits; absent for notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cite: Option<CiteOut>,
    /// One-line readable citation for `passage` hits, e.g.
    /// `"Contratto Acme.pdf, p. 4 — Recesso"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citation: Option<String>,
    /// Whether this passage has been corrected by a person; absent for notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrected: Option<bool>,
}

impl HitOut {
    pub(super) fn from_hit(hit: &Hit, cell: String, passage_cite: Option<PassageCite>) -> Self {
        let is_passage = hit.note.note_type == NoteType::Passage;
        let kind = if is_passage { "passage" } else { "note" };
        let corrected = is_passage.then(|| engramma_core::docs::is_corrected(&hit.note));
        let (cite, citation) = match passage_cite {
            Some(pc) => (
                Some(CiteOut {
                    document: pc.cite.document,
                    document_id: pc.cite.document_id,
                    page: pc.cite.page,
                    locator: pc.cite.locator,
                    bbox: pc.cite.bbox.map(round_bbox),
                    section: pc.cite.section,
                }),
                Some(pc.citation),
            ),
            None => (None, None),
        };
        Self {
            kind,
            cell,
            secondary: None,
            signals: hit.explain.lists.clone(),
            weak: hit.explain.support.map(|s| s == "weak"),
            score: hit.score,
            note: NoteOut::from(&hit.note),
            cite,
            citation,
            corrected,
        }
    }
}

/// One step of a walk in the graph: a neighbour of the entity.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct NeighborOut {
    /// 1 for the entity's own neighbours, 2 one step further.
    pub depth: u8,
    pub entity: String,
    /// v0.7.1: the entity the step starts from, in the namespace of
    /// `entity` (a note's is `note:<id>`): the entity asked for at the
    /// first depth — named as the graph names it, the display name, where
    /// the case of the query's may differ —, an entity the depth before
    /// reached at the next ones.
    pub from: String,
    pub rel: String,
    /// `->` or `<-`, from the walk's point of view.
    pub direction: String,
    /// The note that declares the edge, when one does.
    pub note_id: Option<String>,
    /// v0.7.1: the title of the note that declares the edge. `null` when
    /// the step has no `note_id`, when the note has no title, or when the
    /// note is gone.
    // read by the handler, after the cut (`memory::titled`)
    pub title: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
}

impl From<&Neighbor> for NeighborOut {
    fn from(neighbor: &Neighbor) -> Self {
        Self {
            depth: neighbor.depth,
            entity: neighbor.entity.clone(),
            from: neighbor.from.clone(),
            rel: neighbor.rel.clone(),
            direction: neighbor.direction.clone(),
            note_id: neighbor.note_id.clone(),
            title: None,
            valid_from: neighbor.valid_from.clone(),
            valid_to: neighbor.valid_to.clone(),
        }
    }
}

/// A tag with the notes that carry it.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(super) struct TagOut {
    pub name: String,
    pub parent: Option<String>,
    pub note_count: i64,
}

impl From<&TagInfo> for TagOut {
    fn from(tag: &TagInfo) -> Self {
        Self {
            name: tag.name.clone(),
            parent: tag.parent.clone(),
            note_count: tag.note_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::test_dir;
    use super::*;

    #[tokio::test]
    async fn a_panic_in_the_engine_is_a_500_and_the_cell_survives() {
        let dir = test_dir();
        let cell = Cell::create_unjudged(&dir.path().join("c.sqlite"), "c", "test").unwrap(/* t */);
        // the panic stays in the thread that ran the work: the handler
        // gets the 500, in the one shape
        let died = engine(&cell, |_| -> Result<(), CellError> {
            panic!("the engine dies here, on purpose")
        })
        .await
        .unwrap_err();
        assert_eq!(died.parts().0, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(died.parts().1, "ENGINE");
        assert_eq!(died.parts().2, "the engine could not answer");
        // and the cell is still there to answer
        let now = time::OffsetDateTime::now_utc();
        let overview = engine(&cell, move |cell| cell.overview(now)).await;
        assert!(overview.is_ok());
        // an error of the engine travels as it is
        let missing = engine(&cell, |cell| {
            cell.get(&Ulid::from_string("01AAAAAAAAAAAAAAAAAAAAAAAA").unwrap(/* t */))
        })
        .await
        .unwrap_err();
        assert_eq!(missing.parts().0, StatusCode::NOT_FOUND);
    }
}
