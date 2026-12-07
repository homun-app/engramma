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
//! registration of the fallbacks, in the order the rule needs.

mod decisions;
mod grants;
mod memory;
mod query;
mod system;

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequest, FromRequestParts, RawQuery, Request, State as AxumState};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use engramma_core::cell::VersionEntry;
use engramma_core::cell::proposals::{DecisionRow, ProposalMode, ProposalRow};
use engramma_core::search::{Hit, Neighbor, TagInfo};
use engramma_core::{Cell, CellError, Note};
use ulid::Ulid;

use crate::review::same_secret;

use super::error::ApiError;
use super::session::{self, Person};
use super::{Serving, State, json, under_api};

/// The entry: the token in the URL is used once, exchanged for the cookie,
/// and the address is rewritten clean.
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
pub(super) async fn mint(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
    let shown =
        session::text(&headers, "authorization").and_then(|value| value.strip_prefix("Bearer "));
    match shown {
        Some(shown) if same_secret(shown, &state.mint_secret) => {
            let fresh = Serving::new(&state.base, &state.sessions.issue_entry());
            json(StatusCode::OK, serde_json::json!({ "url": fresh.entry }))
        }
        _ => ApiError::unauthorized(
            "A mint takes the bearer of serve.json: the server's own mint secret",
        )
        .into_response(),
    }
}

/// The `/api/v1` router: routes only. It sets no fallback and no
/// `method_not_allowed_fallback` of its own — the rule is in
/// [`super::router`], at ITS `method_not_allowed_fallback`, the last call
/// there that touches a route.
pub(super) fn v1() -> Router<Arc<State>> {
    Router::new()
        .route("/session", get(session))
        .route("/capabilities", get(capabilities))
        // with their full paths, merged — not nested under `/cells/{cell}`:
        // axum 0.8 does not nest under a path that carries a parameter
        .merge(memory::routes())
        .merge(decisions::routes())
        // v0.7.1: the other sections of the app
        .merge(grants::routes())
        .merge(system::routes())
}

/// What the app asks first: the CSRF token of its session, and who acts.
async fn session(AxumState(state): AxumState<Arc<State>>, person: Person) -> Response {
    json(
        StatusCode::OK,
        serde_json::json!({
            "csrf": state.sessions.csrf(person.session()),
            "actor": session::APP_ACTOR,
        }),
    )
}

/// What this server serves: the version, the sections of the app, and the
/// connection it came through.
async fn capabilities(AxumState(state): AxumState<Arc<State>>, _person: Person) -> Response {
    json(
        StatusCode::OK,
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "sections": ["memory", "grants", "devices", "updates", "settings"],
            "connection": { "id": "local", "label": &state.label },
        }),
    )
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
pub(super) async fn not_found(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::not_found())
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

/// The cell of a route: `{cell}` in the path, and it has to be THE cell
/// this server serves. After [`Person`] in a handler's arguments — axum
/// runs the extractors in the order they are written — so a stranger gets
/// the 401 on any cell's path, and only someone in session hears that
/// another name is not there (404: one server, one cell; the others are
/// not this server's to speak of).
pub(super) struct TheCell;

impl FromRequestParts<Arc<State>> for TheCell {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<State>,
    ) -> Result<Self, Self::Rejection> {
        let Params(path) =
            Params::<HashMap<String, String>>::from_request_parts(parts, state).await?;
        match path.get("cell") {
            Some(cell) if cell == &state.cell_name => Ok(Self),
            _ => Err(ApiError::no_such("cell")),
        }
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
#[derive(serde::Serialize)]
pub(super) struct NoteOut {
    pub id: String,
    #[serde(rename = "type")]
    pub note_type: String,
    pub title: Option<String>,
    pub body: String,
    pub tags: Vec<String>,
    pub scope: Option<String>,
    pub lang: Option<String>,
    pub source: String,
    pub confidence: String,
    pub status: String,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub supersedes: Vec<String>,
    pub created_at: String,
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
#[derive(serde::Serialize)]
pub(super) struct VersionOut {
    pub version: i64,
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
#[derive(serde::Serialize)]
pub(super) struct ProposalOut {
    pub id: String,
    /// `new` or `supersede`.
    pub mode: &'static str,
    /// The note a correction would replace, when it is one.
    pub target: Option<String>,
    /// That note's body as it stands now — what the person compares the
    /// correction with. `None` for a new fact, and when the target is
    /// gone (purged).
    pub target_text: Option<String>,
    pub proposer: String,
    pub client: Option<String>,
    pub reason: Option<String>,
    /// `pending`, `reverted`… as the queue says it.
    pub state: &'static str,
    pub proposed_at: String,
    pub decided_by: Option<String>,
    pub decided_at: Option<String>,
    pub decision_reason: Option<String>,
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
#[derive(serde::Serialize)]
pub(super) struct DecisionOut {
    pub op_id: String,
    pub proposal: String,
    /// The note the decided proposal would have replaced, when it was a
    /// correction.
    pub target: Option<String>,
    /// `accept` or `reject`, as the registry says it.
    pub decision: String,
    pub actor: String,
    pub decided_at: String,
    pub reason: Option<String>,
    pub review: Option<serde_json::Value>,
    /// `active`, or `reverted` once a revert cancelled it.
    pub state: &'static str,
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
        }
    }
}

/// A result of a search: its score and the note.
#[derive(serde::Serialize)]
pub(super) struct HitOut {
    /// Normalised for display: the best hit is `1.0`.
    pub score: f64,
    pub note: NoteOut,
}

impl From<&Hit> for HitOut {
    fn from(hit: &Hit) -> Self {
        Self {
            score: hit.score,
            note: NoteOut::from(&hit.note),
        }
    }
}

/// One step of a walk in the graph: a neighbour of the entity.
#[derive(serde::Serialize)]
pub(super) struct NeighborOut {
    /// 1 for the entity's own neighbours, 2 one step further.
    pub depth: u8,
    pub entity: String,
    pub rel: String,
    /// `->` or `<-`, from the walk's point of view.
    pub direction: String,
    /// The note that declares the edge, when one does.
    pub note_id: Option<String>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
}

impl From<&Neighbor> for NeighborOut {
    fn from(neighbor: &Neighbor) -> Self {
        Self {
            depth: neighbor.depth,
            entity: neighbor.entity.clone(),
            rel: neighbor.rel.clone(),
            direction: neighbor.direction.clone(),
            note_id: neighbor.note_id.clone(),
            valid_from: neighbor.valid_from.clone(),
            valid_to: neighbor.valid_to.clone(),
        }
    }
}

/// A tag with the notes that carry it.
#[derive(serde::Serialize)]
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
    use super::*;

    #[tokio::test]
    async fn a_panic_in_the_engine_is_a_500_and_the_cell_survives() {
        let dir = tempfile::tempdir().unwrap(/* t */);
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
