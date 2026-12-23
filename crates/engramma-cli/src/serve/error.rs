// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the one shape of every error of the API —
//! `{"error":{"code":<CODE>,"message":<English>}}`, with the content type
//! of JSON — so the app reads one thing, whichever route failed: a guard,
//! an unknown path, or the engine.
//!
//! v0.7.1: the engine's refusals arrive here too. The table is
//! `From<CellError>`, below: what is not there is 404; what the memory's
//! rules refuse is 409 — with the engine's own code where it has one
//! (`STALE_TARGET`, `NOTE_PURGED`, `PROPOSAL_REJECTED`); what nobody may
//! is 403 `NOT_GRANTED`; an actor no surface may declare is 400 (the
//! request is wrong, not the person); and the rest — the database, a
//! judge that cannot speak, a search that fails — is 500 `ENGINE`: an
//! error of the server, never dressed as a refusal. One error of the
//! search is the client's instead: a text the engine cannot use (no
//! usable term in it) is 400. The engine's words travel in every message.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use engramma_core::{CellError, SearchError};

use crate::output::CliError;

/// An error of the API, as it answers.
#[derive(Debug)]
pub struct ApiError {
    /// The status it answers with.
    status: StatusCode,
    /// `NOT_FOUND`, `FORBIDDEN`, `UNAUTHORIZED`… and a code of the engine
    /// (`NOTE_PURGED`, `STALE_TARGET`): its variant's name, in
    /// SCREAMING_SNAKE_CASE.
    code: String,
    /// For the person, in English.
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_string(),
            message: message.into(),
        }
    }

    /// 401: nobody in.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", message)
    }

    /// 403: a guard refused.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
    }

    /// 404: no such route.
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", "no such route")
    }

    /// 404, with the words given — the engine's, when it names what is
    /// not there.
    pub fn not_found_with(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", message)
    }

    /// 404: no such `what` — a cell, a proposal, a note.
    pub fn no_such(what: &str) -> Self {
        Self::not_found_with(format!("no such {what}"))
    }

    /// 405: a route that exists, called with a method it does not take. The
    /// code stays `NOT_FOUND` (v0.7.1-a): the app need not tell them apart.
    pub fn wrong_method() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "NOT_FOUND",
            "no such route for this method",
        )
    }

    /// 400: the request itself is wrong — a parameter, a body, a word that
    /// names no decision.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "BAD_REQUEST", message)
    }

    /// 409: the memory's rules refuse it — the state moved meanwhile.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "CONFLICT", message)
    }

    /// 413: the request body exceeds the per-route ceiling.
    pub fn payload_too_large(message: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, "PAYLOAD_TOO_LARGE", message)
    }

    /// 500: the engine could not answer.
    pub fn engine(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "ENGINE", message)
    }

    /// What it is, for the tests of its callers: the status, the code and
    /// the message.
    #[cfg(test)]
    pub(super) fn parts(&self) -> (StatusCode, &str, &str) {
        (self.status, &self.code, &self.message)
    }
}

/// The table: every refusal of the engine, by what it means to the
/// person. The engine's words travel in the message of each; a variant
/// born after this table (`CellError` is not exhaustive) falls to the
/// last row — 500, the server's — until someone reads what it means.
impl From<CellError> for ApiError {
    fn from(error: CellError) -> Self {
        let said = error.to_string();
        match error {
            // what is not there
            CellError::NoteNotFound(_)
            | CellError::VersionNotFound(..)
            | CellError::EntityNotFound(_) => Self::not_found_with(said),
            // what the memory's rules refuse: a proposal already decided,
            // a decision already reverted, a later operation in the way
            CellError::Invalid(_) | CellError::Conflict(_) => Self::conflict(said),
            CellError::StaleTarget { .. } => Self::new(StatusCode::CONFLICT, "STALE_TARGET", said),
            CellError::NotePurged(_) => Self::new(StatusCode::CONFLICT, "NOTE_PURGED", said),
            CellError::ProposalRejected { .. } => {
                Self::new(StatusCode::CONFLICT, "PROPOSAL_REJECTED", said)
            }
            // what nobody may
            CellError::NotGranted { .. } => Self::new(StatusCode::FORBIDDEN, "NOT_GRANTED", said),
            // an actor no surface may declare: the request is wrong
            CellError::ReservedActor(_) | CellError::NotHumanClass(_) => Self::bad_request(said),
            // the rest is the server's
            _ => Self::engine(said),
        }
    }
}

/// v0.7.1: the errors of the CLI's own functions — the registry of the
/// grants, the readings of `devices`, `sync` and `connect` — as the API
/// says them. A usage error is the client's (400: the words say what to
/// change; a registry's refusal is one — a restriction that would widen, a
/// request already closed); not found is 404; the one code of its own,
/// `NOT_GRANTED`, stays 403 under its code, without the prefix the CLI
/// prints on a terminal; and the rest — an internal error, an incomplete
/// forgetting, a schema too new, a root another service holds — is the
/// server's, with the CLI's words. A message the CLI left empty (the one
/// `CliError` built to end with a code of its own says nothing) never
/// reaches the shape empty: it becomes a sentence of its own. The grants
/// routes answer `no such …` themselves for an unknown id (the CLI's code
/// 3); this table keeps the CLI's words for every other road.
impl From<CliError> for ApiError {
    fn from(error: CliError) -> Self {
        let CliError { code, message } = error;
        let said = if message.trim().is_empty() {
            format!("the command ended with code {code} and said nothing")
        } else {
            message
        };
        match code {
            2 => Self::bad_request(said),
            3 => Self::not_found_with(said),
            8 => Self::new(
                StatusCode::FORBIDDEN,
                "NOT_GRANTED",
                said.strip_prefix("NOT_GRANTED: ")
                    .unwrap_or(&said)
                    .to_string(),
            ),
            _ => Self::engine(said),
        }
    }
}

/// The errors of a search: a query the engine cannot use is the
/// client's (400); the rest — the database — is the server's (500). The
/// engine's words in each.
impl From<SearchError> for ApiError {
    fn from(error: SearchError) -> Self {
        let said = error.to_string();
        match error {
            SearchError::Invalid(_) => Self::bad_request(said),
            _ => Self::engine(said),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        super::json(
            self.status,
            serde_json::json!({
                "error": { "code": self.code, "message": self.message },
            }),
        )
    }
}

// ---------------------------------------------------------------------------
// v0.7.1: the shape and the statuses, as the document tells them
// ---------------------------------------------------------------------------

/// v0.7.1: the one shape as the OpenAPI document tells it — the INSIDE
/// of the envelope: what the wire answers under `error`. An operation's
/// answer is [`ApiErrorOut`], which holds this. For the document only:
/// no value of this type is ever written. [`ApiError`] writes the same
/// two keys under `error`, and `the_document_s_error_is_the_one_shape`
/// holds the two together. The fields are read by the derive, never by
/// code.
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub(super) struct ErrorOut {
    /// `UNAUTHORIZED`, `FORBIDDEN`, `NOT_FOUND`, `BAD_REQUEST`, `CONFLICT`,
    /// `ENGINE` — and the engine's own where it has one: `NOTE_PURGED`,
    /// `STALE_TARGET`, `PROPOSAL_REJECTED`, `NOT_GRANTED`.
    #[schema(example = "NOT_FOUND")]
    pub code: String,
    /// For the person, in English.
    #[schema(example = "no such route")]
    pub message: String,
}

/// v0.7.1: the envelope of every refusal as the document tells it — the
/// `body` of every refusal, a 4xx or a 5xx, of every operation (`/enter`'s
/// 303 is neither: the way in, which has no body): ONE property, `error`,
/// holding the one shape ([`ErrorOut`]). The wire answers
/// `{"error":{"code":…,"message":…}}`, and so does the document:
/// `every_refusal_of_the_document_is_the_shape_of_a_real_one` holds the
/// two together. For the document only; the fields are read by the
/// derive, never by code.
#[allow(dead_code)]
#[derive(utoipa::ToSchema)]
pub(super) struct ApiErrorOut {
    /// The one shape of every error.
    pub error: ErrorOut,
}

// What a status means in the document, for every operation that can
// answer it — one text each, so every operation says the same thing. The
// operations list the statuses they can answer; these say what they are.

/// 401: nobody in. Under `/api/` the session is asked first, an unknown
/// path included.
pub(super) const NO_SESSION: &str = "No live session: open the address `engramma app` prints.";

/// 403 from the fence, on any route — a read included.
pub(super) const FOREIGN_HOST: &str =
    "A `Host` that is not this server's own loopback address: refused before anything runs.";

/// 403 from the guards, on a write: what [`super::session::Person`] asks
/// of it and did not find.
pub(super) const A_WRITE_WITHOUT_GUARDS: &str = "A write without its guards — the request's own `Origin`, the CSRF token of the session in `X-Engramma-CSRF`, a JSON body — or a foreign Host.";

/// 404 of every route that carries `{cell}`.
pub(super) const ANOTHER_CELL: &str = "Another cell: this server serves its primary cell and every documents cell of the root (`no such cell`).";

/// 500: the server's own fault, never dressed as a refusal.
pub(super) const INTERNAL: &str =
    "The server could not answer: the engine, a file, a judge. The message says what.";

#[cfg(test)]
mod tests {
    use super::*;
    use engramma_core::{CellError, SearchError};
    use serde_json::Value;
    use utoipa::PartialSchema as _;
    use utoipa::openapi::{RefOr, Schema};

    use crate::serve::openapi::CLASSES;

    /// What a refusal is on the wire: its status, and its body.
    async fn wire(error: ApiError) -> (StatusCode, serde_json::Value) {
        let response = error.into_response();
        let status = response.status();
        assert_eq!(
            response.headers().get(axum::http::header::CONTENT_TYPE),
            Some(&axum::http::HeaderValue::from_static("application/json")),
            "the content type of JSON"
        );
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(/* t */);
        (status, serde_json::from_slice(&body).unwrap(/* t */))
    }

    /// One row of the table: the refusal answers with this status, and
    /// its body is the one shape with this code and these words.
    async fn row(error: impl Into<ApiError>, status: StatusCode, code: &str, said: &str) {
        let (on_the_wire, body) = wire(error.into()).await;
        assert_eq!(on_the_wire, status);
        assert_eq!(
            body,
            serde_json::json!({ "error": { "code": code, "message": said } })
        );
    }

    #[tokio::test]
    async fn what_the_surface_refuses() {
        row(
            ApiError::unauthorized("nobody in"),
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "nobody in",
        )
        .await;
        row(
            ApiError::forbidden("a guard"),
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
            "a guard",
        )
        .await;
        row(
            ApiError::not_found(),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "no such route",
        )
        .await;
        row(
            ApiError::no_such("cell"),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "no such cell",
        )
        .await;
        row(
            ApiError::not_found_with("note 01ABC not found"),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "note 01ABC not found",
        )
        .await;
        row(
            ApiError::wrong_method(),
            StatusCode::METHOD_NOT_ALLOWED,
            "NOT_FOUND",
            "no such route for this method",
        )
        .await;
        row(
            ApiError::bad_request("limit must be a whole number from 0 to 200"),
            StatusCode::BAD_REQUEST,
            "BAD_REQUEST",
            "limit must be a whole number from 0 to 200",
        )
        .await;
        row(
            ApiError::conflict("taken meanwhile"),
            StatusCode::CONFLICT,
            "CONFLICT",
            "taken meanwhile",
        )
        .await;
        row(
            ApiError::engine("the engine could not answer"),
            StatusCode::INTERNAL_SERVER_ERROR,
            "ENGINE",
            "the engine could not answer",
        )
        .await;
    }

    #[tokio::test]
    async fn the_codes_of_the_engine_travel_with_its_words() {
        // what is not there
        row(
            CellError::NoteNotFound("01ABC".into()),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "note 01ABC not found",
        )
        .await;
        row(
            CellError::VersionNotFound("01ABC".into(), 7),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "version 7 of note 01ABC not found",
        )
        .await;
        row(
            CellError::EntityNotFound("Milan".into()),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "entity Milan not found",
        )
        .await;
        // what the memory's rules refuse
        row(
            CellError::Invalid("the proposal is `accepted`; revert its decision before deciding again".into()),
            StatusCode::CONFLICT,
            "CONFLICT",
            "invalid operation: the proposal is `accepted`; revert its decision before deciding again",
        )
        .await;
        row(
            CellError::Conflict("a later operation stands in the way".into()),
            StatusCode::CONFLICT,
            "CONFLICT",
            "conflict: a later operation stands in the way",
        )
        .await;
        row(
            CellError::StaleTarget {
                target: "01OLD".into(),
                closed_by: "01NEW".into(),
            },
            StatusCode::CONFLICT,
            "STALE_TARGET",
            "the target 01OLD is no longer active: closed by 01NEW — reject this proposal or \
             propose again against 01NEW",
        )
        .await;
        row(
            CellError::NotePurged("01GONE".into()),
            StatusCode::CONFLICT,
            "NOTE_PURGED",
            "note 01GONE is purged: that id never comes back — write a new note",
        )
        .await;
        row(
            CellError::ProposalRejected {
                proposal: "01NO".into(),
            },
            StatusCode::CONFLICT,
            "PROPOSAL_REJECTED",
            "the proposal 01NO was refused: a write does not bring it back — the decision stands, \
             and reverting it returns the proposal to the queue",
        )
        .await;
        // what nobody may
        row(
            CellError::NotGranted {
                actor: "mcp:x".into(),
                cell: "default".into(),
                action: "write".into(),
                words: "no concession covers it".into(),
                has_proponi: true,
            },
            StatusCode::FORBIDDEN,
            "NOT_GRANTED",
            "not granted: `mcp:x` may not `write` on cell `default` — no concession covers it \
             (you hold `proponi` on the cell: use `propose`)",
        )
        .await;
        row(
            CellError::ReservedActor("reviewer:x".into()),
            StatusCode::BAD_REQUEST,
            "BAD_REQUEST",
            "the actor `reviewer:x` is reserved for the engine: a surface never declares it",
        )
        .await;
        row(
            CellError::NotHumanClass("user:x".into()),
            StatusCode::BAD_REQUEST,
            "BAD_REQUEST",
            "the actor `user:x` is not of the human class — the class is `user`, `<something>:user` \
             or `user@<something>`; an agent's label is anything else, and this one would be \
             judged as an agent's: name the person, or the agent as an agent",
        )
        .await;
    }

    #[tokio::test]
    async fn the_rest_of_the_engine_is_internal() {
        // every other variant of the cell: 500, with the engine's words
        let others = [
            CellError::Db("database is locked".into()),
            CellError::NotACell("a text file".into()),
            CellError::Io(std::io::Error::other("the disk is gone")),
            CellError::BadHash(3, "the hash differs".into()),
            CellError::ReplayMismatch("another state".into()),
            CellError::Compacted { snapshot_seq: 9 },
            CellError::SchemaTooNew {
                found: 9,
                supported: 8,
            },
            CellError::Judge("the set does not validate".into()),
        ];
        for error in others {
            let said = error.to_string();
            row(error, StatusCode::INTERNAL_SERVER_ERROR, "ENGINE", &said).await;
        }
        // and the search, when it is the server that fails
        let error = SearchError::Db("database is locked".into());
        let said = error.to_string();
        row(error, StatusCode::INTERNAL_SERVER_ERROR, "ENGINE", &said).await;
    }

    #[tokio::test]
    async fn a_query_the_engine_cannot_use_is_the_clients_fault() {
        // v0.7.1: a text with no usable term is the client's error — the
        // engine's own words say it, and the status is the client's
        row(
            SearchError::Invalid("query has no usable terms".into()),
            StatusCode::BAD_REQUEST,
            "BAD_REQUEST",
            "invalid query: query has no usable terms",
        )
        .await;
    }

    // v0.7.1: the rows of `From<CliError>` — the registry's refusals, the
    // readings of `connect`, the update check, all through the CLI's own
    // functions, say their errors as the API does

    #[tokio::test]
    async fn the_cli_s_usage_error_is_a_bad_request() {
        // a registry's refusal is a usage error: the words say what to
        // change, and the request was wrong
        row(
            CliError::usage(
                "restringing `mcp:x` on `default` would give `scrivi`: a restriction never widens",
            ),
            StatusCode::BAD_REQUEST,
            "BAD_REQUEST",
            "restringing `mcp:x` on `default` would give `scrivi`: a restriction never widens",
        )
        .await;
    }

    #[tokio::test]
    async fn the_cli_s_not_found_is_not_found() {
        row(
            CliError::not_found("no concession `01AAAAAAAAAAAAAAAAAAAAAAAA` in this root"),
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "no concession `01AAAAAAAAAAAAAAAAAAAAAAAA` in this root",
        )
        .await;
    }

    #[tokio::test]
    async fn the_cli_s_own_faults_are_internal() {
        // internal, incomplete forgetting, schema too new, busy: none of
        // them is the client's doing — 500, with the CLI's words
        for error in [
            CliError::internal("grants lock poisoned"),
            CliError::incomplete_forgetting("bytes stay in the WAL"),
            CliError::schema_too_new(
                "the cell schema is newer than this binary (version 9, this binary supports up to 8)",
            ),
            CliError::busy("another sync service holds this root: sync.lock is someone else's"),
        ] {
            let said = error.message.clone();
            row(error, StatusCode::INTERNAL_SERVER_ERROR, "ENGINE", &said).await;
        }
    }

    #[tokio::test]
    async fn an_empty_message_never_reaches_the_shape() {
        // the one CliError built with nothing to say (`update::exit_code`):
        // the shape still says something
        row(
            CliError {
                code: 10,
                message: String::new(),
            },
            StatusCode::INTERNAL_SERVER_ERROR,
            "ENGINE",
            "the command ended with code 10 and said nothing",
        )
        .await;
    }

    #[tokio::test]
    async fn not_granted_keeps_its_code_and_loses_its_prefix() {
        // the one error of the CLI with a code of its own keeps it; its
        // prefix — the CLI prints it on a terminal — does not travel
        let error = CliError::from(CellError::NotGranted {
            actor: "mcp:x".into(),
            cell: "default".into(),
            action: "write".into(),
            words: "no concession covers it".into(),
            has_proponi: true,
        });
        assert_eq!(error.code, 8, "the CLI's own exit code");
        assert!(error.message.starts_with("NOT_GRANTED: "), "{error}");
        row(
            error,
            StatusCode::FORBIDDEN,
            "NOT_GRANTED",
            "not granted: `mcp:x` may not `write` on cell `default` — no concession covers it \
             (you hold `proponi` on the cell: use `propose`)",
        )
        .await;
    }

    /// v0.7.1: the `ErrorOut` of the document is the shape on the wire —
    /// the same two keys, both there every time — so the document cannot
    /// promise an error the API does not answer.
    #[tokio::test]
    async fn the_document_s_error_is_the_one_shape() {
        let RefOr::T(Schema::Object(schema)) = ErrorOut::schema() else {
            panic!("the error is an object, in the document");
        };
        let documented: Vec<String> = schema.properties.keys().cloned().collect();
        let mut required: Vec<String> = schema.required.to_vec();
        required.sort_unstable();
        // the wire: a refusal of the API, read to its body
        let (_, body) = wire(ApiError::no_such("cell")).await;
        let serde_json::Value::Object(answer) = body else {
            panic!("an object on the wire");
        };
        let serde_json::Value::Object(error) = answer["error"].clone() else {
            panic!("the one shape: {answer:?}");
        };
        let mut on_the_wire: Vec<String> = error.keys().cloned().collect();
        on_the_wire.sort();
        assert_eq!(
            documented, on_the_wire,
            "the keys the document promises and the keys the API answers"
        );
        assert_eq!(required, on_the_wire, "both are there every time");
        assert_eq!(error["code"], "NOT_FOUND");
        assert_eq!(error["message"], "no such cell");
    }

    /// What a JSON value is, as a shape: an object is its keys — each with
    /// its own shape — and the rest is `null`.
    fn shape_of(value: &Value) -> Value {
        match value.as_object() {
            Some(object) => Value::Object(
                object
                    .iter()
                    .map(|(key, value)| (key.clone(), shape_of(value)))
                    .collect(),
            ),
            None => Value::Null,
        }
    }

    /// Where a `$ref` of the document points, inside `components/schemas`.
    fn referenced<'a>(schema: &'a Value, schemas: &'a Value) -> &'a Value {
        match schema["$ref"].as_str() {
            Some(reference) => {
                let name = reference.rsplit('/').next().unwrap_or_default();
                referenced(&schemas[name], schemas)
            }
            None => schema,
        }
    }

    /// What a schema of the document is, as the shape [`shape_of`] writes —
    /// its references resolved. An object with no declared properties (a
    /// free map) is an empty object; anything that is not an object is
    /// `null`.
    fn shape_of_schema(schema: &Value, schemas: &Value) -> Value {
        let schema = referenced(schema, schemas);
        match schema["properties"].as_object() {
            Some(properties) => Value::Object(
                properties
                    .iter()
                    .map(|(key, property)| (key.clone(), shape_of_schema(property, schemas)))
                    .collect(),
            ),
            None if schema["type"].as_str() == Some("object") => {
                Value::Object(serde_json::Map::new())
            }
            None => Value::Null,
        }
    }

    /// Whether every property of a schema of the document is required —
    /// its references resolved, and its objects inside followed through
    /// `properties` alone: not `items`, not `oneOf` / `anyOf` / `allOf`. The
    /// refusals are a two-level object, which is all this is for.
    fn all_required(schema: &Value, schemas: &Value) -> bool {
        let schema = referenced(schema, schemas);
        let Some(properties) = schema["properties"].as_object() else {
            return true;
        };
        let declared: std::collections::BTreeSet<&str> =
            properties.keys().map(String::as_str).collect();
        let required: std::collections::BTreeSet<&str> = schema["required"]
            .as_array()
            .map(|required| required.iter().filter_map(|key| key.as_str()).collect())
            .unwrap_or_default();
        declared == required
            && properties
                .values()
                .all(|property| all_required(property, schemas))
    }

    /// v0.7.1: every refusal the document promises — each answer that is a
    /// 4xx or a 5xx, of each operation, resolved through
    /// `#/components/schemas` — is the shape of a real refusal: ONE
    /// property, `error`, holding `code` and `message`, and nothing beside
    /// them at the top. The document says
    /// what the wire answers, not the inside of its envelope.
    #[tokio::test]
    async fn every_refusal_of_the_document_is_the_shape_of_a_real_one() {
        let document =
            crate::serve::openapi::document().expect(/* t */ "the document is written");
        let schemas = &document["components"]["schemas"];
        // a real refusal, read off the wire
        let (_, on_the_wire) = wire(ApiError::unauthorized("nobody in")).await;
        let on_the_wire = shape_of(&on_the_wire);

        let (mut operations, mut refusals) = (0, 0);
        for (path, item) in document["paths"].as_object().expect("paths: an object") {
            for (method, operation) in item.as_object().expect("a path item") {
                let Some(responses) = operation["responses"].as_object() else {
                    continue;
                };
                operations += 1;
                let mut refused = Vec::new();
                for (status, answered) in responses {
                    // a success is no refusal — nor is the way in's 303
                    if status.starts_with(['2', '3']) {
                        continue;
                    }
                    refusals += 1;
                    refused.push(status.as_str());
                    let schema = &answered["content"]["application/json"]["schema"];
                    assert_eq!(
                        shape_of_schema(schema, schemas),
                        on_the_wire,
                        "{status} of {path}: the document's refusal against the wire's"
                    );
                    assert!(
                        all_required(schema, schemas),
                        "{status} of {path}: a refusal always carries all of its keys"
                    );
                }
                // on each operation, not on the total: 131 in all could hide
                // one that refuses never and another nine times
                assert!(
                    refused.contains(&"401") && refused.len() >= 2,
                    "{method} {path}: an operation refuses at least twice, its 401 \
                     among them: {refused:?}"
                );
            }
        }
        assert_eq!(
            operations,
            CLASSES.len() + 2,
            "every operation was walked: the rows of the table, the way in and the mint"
        );
        // Includes four additional owner operations with 401, 403, 400 and 500, plus 404 for audit.
        assert_eq!(
            refusals, 236,
            "every refusal the annotations declare — to recount: the 4xx and \
             5xx `(status = …)` of the seven files of routes"
        );
    }
}
