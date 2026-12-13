// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the decisions over the API — the routes under
//! `/api/v1/cells/{cell}` that decide the queue and cancel decisions: a
//! proposal decided (accepted, edited, rejected), the registry read, one
//! decision reverted and many at once (the preview is the same route,
//! `dry_run`). Every act is the person's: signed `user@app`, the bulk
//! revert `user@bulk-revert`.
//!
//! Like [`super::memory`]: [`Person`] on [`TheCell`], the body through
//! [`Json`] (a body that is not of the type is 400, in the one shape),
//! the engine through [`engine`], and the answers in shapes of the API's
//! own. The engine's refusals arrive as they are: a proposal decided
//! twice is 409 `CONFLICT`, a target a later correction closed is 409
//! `STALE_TARGET` ([`super::error`] holds the table). One thing is told
//! apart before anything is decided or reverted, and it is one rule: an
//! id that names nothing is 404. A well-formed ULID that was never
//! proposed is no proposal — the queue's listing says so; one that was
//! never the op of a decision is no decision — the engine's classifier
//! says so. The engine's word for both (`Invalid`) is elsewhere the word
//! for the state of a thing that IS there, and stays for that.
//!
//! v0.7.1: every handler carries its `#[utoipa::path]` and its class as
//! the tag of its operation — the three writes are [`Class::Person`], the
//! registry a read.

use std::sync::Arc;

use axum::extract::{Query, State as AxumState};
use axum::response::Response;
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, DecisionsFilter, ProposalsFilter, RevertFilter, RevertOutcome,
};
use engramma_core::{Cell, CellError};
use ulid::Ulid;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::query::{self, Args};
use super::session::{APP_ACTOR, Person};
use super::{
    A_WRITE_WITHOUT_GUARDS, ANOTHER_CELL, ApiError, ApiErrorOut, Class, DecisionOut, FOREIGN_HOST,
    INTERNAL, Json, NO_SESSION, Params, State, THE_CELL, TheCell, engine, ok,
};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, each where its `#[utoipa::path]` says: [`super::v1`]
/// merges them.
pub(super) fn routes() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(decide))
        .routes(routes!(decisions))
        .routes(routes!(revert_many))
        .routes(routes!(revert_one))
}

// ---------------------------------------------------------------------------
// a decision on a proposal
// ---------------------------------------------------------------------------

/// `{id}` in the path: the proposal's id, a whole ULID.
#[derive(serde::Deserialize)]
struct ProposalPath {
    id: String,
}

/// `{ "decision": "accept" | "edit" | "reject", "text"?, "reason"? }`.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct DecisionBody {
    /// What the person decided: `accept`, `edit` or `reject`.
    #[schema(example = "accept")]
    decision: String,
    /// With `edit`: the text the note will carry — the body, fixed while
    /// accepting. With any other decision it is not read.
    #[serde(default)]
    text: Option<String>,
    /// Why, for the story of the decision.
    #[serde(default)]
    reason: Option<String>,
}

/// What the person decided, once the body said it.
enum Plan {
    Accept,
    /// Accept with the text the person fixed while accepting.
    Edit(String),
    Reject,
}

impl DecisionBody {
    /// The plan the body names — or why it names none.
    fn plan(&self) -> Result<Plan, ApiError> {
        match self.decision.as_str() {
            "accept" => Ok(Plan::Accept),
            // `edit` wants a text: without one it is no decision
            "edit" => match self.text.as_deref().filter(|text| !text.trim().is_empty()) {
                Some(text) => Ok(Plan::Edit(text.to_string())),
                None => Err(ApiError::bad_request("edit takes a text")),
            },
            "reject" => Ok(Plan::Reject),
            _ => Err(ApiError::bad_request(
                "decision must be accept, edit or reject",
            )),
        }
    }
}

/// `POST /proposals/{id}/decision`: the person decides a proposal of the
/// queue; the engine applies it in the same operation that records it,
/// signed `user@app`.
///
/// An id that is no proposal at all is 404, `no such proposal`, like an
/// id that is not a ULID: the queue's listing is asked first, and it
/// names a proposal in any state. A proposal that IS there, but no longer
/// in the queue, keeps the engine's word (409). The listing is the
/// listing's own view: a pending conflict copy whose original holds a
/// lapide is hidden from it, and that id is not there either.
#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/proposals/{id}/decision",
    operation_id = "decide",
    summary = "The person decides a proposal",
    description = "`accept`, `edit` — accepted with the text the person fixed — or `reject`. The engine applies the decision in the operation that records it, signed `user@app`.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("id" = String, Path, description = "The proposal's id: a whole ULID."),
    ),
    request_body = DecisionBody,
    responses(
        (status = OK, description = "The decision is taken.", body = DecidedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such proposal: an id that is not a ULID is no proposal too.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one: no `decision`, a word that is not one of the three, an `edit` without a text.", body = ApiErrorOut),
        (status = CONFLICT, description = "The proposal is no longer in the queue (decided already: revert that first), or its target was closed by a later correction (`STALE_TARGET`), or it was refused (`PROPOSAL_REJECTED`).", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn decide(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<ProposalPath>,
    Json(body): Json<DecisionBody>,
) -> Result<Response, ApiError> {
    let plan = body.plan()?;
    let rejected = matches!(plan, Plan::Reject);
    // an empty reason is no reason
    let reason = body.reason.filter(|reason| !reason.is_empty());
    let id = Ulid::from_string(&path.id).map_err(|_| ApiError::no_such("proposal"))?;
    let decided = engine(&the_cell.cell, move |cell| {
        // there before the engine is asked to decide: a well-formed id
        // that is no proposal in any state is no such proposal
        let listed = cell
            .proposals(&ProposalsFilter::default())
            .map_err(ApiError::from)?;
        if !listed.iter().any(|row| row.id == id) {
            return Err(ApiError::no_such("proposal"));
        }
        let action = match plan {
            Plan::Accept => DecisionAction::Accept { edited: None },
            Plan::Reject => DecisionAction::Reject,
            // the person fixed the text while accepting — and the same
            // text is a plain accept, as the review page reads it
            Plan::Edit(text) => {
                let mut note = cell.get(&id).map_err(ApiError::from)?;
                if note.body == text {
                    DecisionAction::Accept { edited: None }
                } else {
                    note.body = text;
                    DecisionAction::Accept { edited: Some(note) }
                }
            }
        };
        let op = cell
            .decide(
                &id,
                &DecisionInput {
                    action,
                    reason,
                    review: None,
                },
                APP_ACTOR,
            )
            .map_err(ApiError::from)?;
        Ok::<_, ApiError>(DecidedOut {
            op: op.to_string(),
            decision: if rejected { "rejected" } else { "accepted" },
        })
    })
    .await?;
    if !rejected {
        if the_cell.name == state.cell_name {
            state.embed.schedule();
        } else {
            state.embed.schedule_cell(the_cell.name, the_cell.cell);
        }
    }
    ok(&decided)
}

/// What a decision answered.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DecidedOut {
    /// The id of the decision's operation: what a revert takes.
    op: String,
    /// `accepted` or `rejected`.
    decision: &'static str,
}

// ---------------------------------------------------------------------------
// the registry
// ---------------------------------------------------------------------------

/// `GET /decisions?since&until&actor`: the decisions of the registry, the
/// oldest first.
#[utoipa::path(
    get,
    path = "/api/v1/cells/{cell}/decisions",
    operation_id = "decisions",
    summary = "The decisions of the registry",
    description = "The oldest first: who decided what, and whether the decision still stands. `state` says whether it does, and a cancelled one names in `reverted_by` the operation that cancelled it.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("since" = Option<String>, Query, description = "Decided from that day on: `YYYY-MM-DD`."),
        ("until" = Option<String>, Query, description = "Decided up to that day: `YYYY-MM-DD`."),
        ("actor" = Option<String>, Query, description = "Only the decisions of this actor."),
    ),
    responses(
        (status = OK, description = "The registry.", body = DecisionsOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = FOREIGN_HOST, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A `since` or an `until` that is not a day.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::PersonOrTool.as_str(),
)]
async fn decisions(
    _person: Person,
    the_cell: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let filter = DecisionsFilter {
        by: query::text(&query, "actor").map(str::to_string),
        proposer: None,
        since: query::day(&query, "since", false)?,
        until: query::day(&query, "until", true)?,
        state: None,
    };
    // each with the name of the note it decided, read in the same turn of the engine: a note no longer there has none
    let decisions = engine(&the_cell.cell, move |cell| {
        let rows = cell.decisions(&filter)?;
        Ok::<_, CellError>(
            rows.iter()
                .map(|row| DecisionOut::named(row, cell.get(&row.proposal).ok().as_ref()))
                .collect::<Vec<_>>(),
        )
    })
    .await?;
    ok(&DecisionsOut { decisions })
}

/// The registry.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct DecisionsOut {
    decisions: Vec<DecisionOut>,
}

// ---------------------------------------------------------------------------
// the reverts
// ---------------------------------------------------------------------------

/// `{op}` in the path: the decision's id.
#[derive(serde::Deserialize)]
struct DecisionPath {
    op: String,
}

/// `{ "reason": "…" }`: the body of one revert.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct RevertBody {
    /// Why: kept with the revert, for the story.
    #[schema(example = "a change of mind")]
    reason: String,
}

/// A decision by the id of its operation — the whole ULID, or its unique
/// last characters (the eight the app shows) — as the CLI resolves
/// `revert <id>`. The two forms are told apart on purpose. A whole id is
/// the engine's to judge, through its own classifier
/// ([`Cell::revert_preview`]): it refuses with `Invalid` one id only, the
/// id of no decision (404), while everything else — a decision already
/// reverted, one in conflict, one whose content a purge took — is a
/// decision to it, and the revert goes on to the engine. The last
/// characters need something to match against: the registry's listing,
/// which knows no purged decision (the registry forgot it with the note)
/// — nothing found is 404, more than one is 400.
fn decision(cell: &Cell, input: &str) -> Result<Ulid, ApiError> {
    if input.len() == 26 {
        let op = Ulid::from_string(input).map_err(|_| {
            ApiError::bad_request("the decision must be a ULID, or the last characters of one")
        })?;
        // read whole, the classifier refuses with `Invalid` one id only:
        // the id of no decision
        return match cell.revert_preview(&op) {
            Err(CellError::Invalid(_)) => Err(ApiError::no_such("decision")),
            Err(other) => Err(ApiError::from(other)),
            Ok(_) => Ok(op),
        };
    }
    let rows = cell
        .decisions(&DecisionsFilter::default())
        .map_err(ApiError::from)?;
    let mut found = rows
        .iter()
        .filter(|row| !input.is_empty() && row.op_id.to_string().ends_with(input));
    match (found.next(), found.next()) {
        (Some(only), None) => Ok(only.op_id),
        (None, _) => Err(ApiError::no_such("decision")),
        (Some(_), Some(_)) => Err(ApiError::bad_request(
            "these characters name more than one decision: give more of the id",
        )),
    }
}

/// `POST /decisions/{op}/revert`: one decision is cancelled — the
/// proposal returns to the queue — unless the content was purged: then
/// the registry says so, and nothing comes back. An id that is the op of
/// no decision is 404, `no such decision`. The two forms of the id are
/// told apart on purpose: a whole ULID is judged by the engine, which
/// still knows a decision whose row a purge took from the registry (and
/// answers `purged`), while the last characters are matched against the
/// registry's listing, which cannot find that one. A decision that is
/// there, already reverted, keeps the engine's word (409).
#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/decisions/{op}/revert",
    operation_id = "revert_decision",
    summary = "One decision is cancelled — the proposal returns to the queue",
    description = "The person's act, signed `user@app`. Unless the content was purged: then the registry says so (`purged`) and nothing comes back.",
    params(
        ("cell" = String, Path, description = THE_CELL),
        ("op" = String, Path, description = "The decision's id: its whole ULID, or its unique last characters (the eight the app shows)."),
    ),
    request_body = RevertBody,
    responses(
        (status = OK, description = "What the revert did.", body = RevertedOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = "Another cell, or no such decision.", body = ApiErrorOut),
        (status = BAD_REQUEST, description = "A body that is not of this one; an id that is not a ULID; last characters that name more than one decision.", body = ApiErrorOut),
        (status = CONFLICT, description = "The decision was reverted already, or a later operation stands in the way.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn revert_one(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Params(path): Params<DecisionPath>,
    Json(body): Json<RevertBody>,
) -> Result<Response, ApiError> {
    let outcome = engine(&the_cell.cell, move |cell| {
        let op = decision(&cell, &path.op)?;
        cell.revert_decision(&op, &body.reason, APP_ACTOR)
            .map_err(ApiError::from)
    })
    .await?;
    let answered = match outcome {
        RevertOutcome::Reverted { decision, proposal } => {
            if the_cell.name == state.cell_name {
                state.embed.schedule();
            } else {
                state.embed.schedule_cell(the_cell.name, the_cell.cell);
            }
            RevertedOut {
                outcome: "reverted",
                decision: decision.to_string(),
                proposal: Some(proposal.to_string()),
            }
        }
        RevertOutcome::Purged { decision } => RevertedOut {
            outcome: "purged",
            decision: decision.to_string(),
            proposal: None,
        },
    };
    ok(&answered)
}

/// What a revert did.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct RevertedOut {
    /// `reverted`: the proposal is back in the queue. `purged`: the
    /// decision is cancelled in the registry, and the content does not
    /// come back.
    outcome: &'static str,
    /// The decision cancelled: a ULID.
    #[schema(example = "01M96HRA5HXVPK04EKHPX9ZKP4")]
    decision: String,
    /// The proposal back in the queue — absent when the content was
    /// purged.
    #[serde(skip_serializing_if = "Option::is_none")]
    proposal: Option<String>,
}

/// `{ by?, proposed_by?, since?, until?, dry_run }`: the filter of a bulk
/// revert, and whether to run it.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct BulkBody {
    /// The decisions of this actor — who DECIDES, never who proposes: an
    /// assistant proposes and never decides.
    #[serde(default)]
    by: Option<String>,
    /// The decisions on the proposals of this proposer (an assistant).
    #[serde(default)]
    proposed_by: Option<String>,
    /// Decided from that day on: `YYYY-MM-DD`.
    #[serde(default)]
    since: Option<String>,
    /// Decided up to that day: `YYYY-MM-DD`.
    #[serde(default)]
    until: Option<String>,
    /// Required, on purpose: a bulk revert never runs by a body that
    /// forgot to say so — the preview comes first. `true`: nothing
    /// moves, and the report says what WOULD happen.
    dry_run: bool,
}

/// `POST /decisions/revert`: many decisions at once — every decision of
/// an actor, of a proposer's proposals, in a range of days. With
/// `dry_run` nothing moves: the report says what WOULD happen.
#[utoipa::path(
    post,
    path = "/api/v1/cells/{cell}/decisions/revert",
    operation_id = "revert_decisions",
    summary = "Many decisions undone at once — or, with `dry_run`, the report of what would be",
    description = "Every decision of an actor, of a proposer's proposals, in a range of days. For real, the reverts are signed `user@bulk-revert` — the engine fixes that actor; the preview moves nothing.",
    params(("cell" = String, Path, description = THE_CELL)),
    request_body = BulkBody,
    responses(
        (status = OK, description = "What the bulk revert did — or, with `dry_run`, what it would do.", body = RevertReportOut),
        (status = UNAUTHORIZED, description = NO_SESSION, body = ApiErrorOut),
        (status = FORBIDDEN, description = A_WRITE_WITHOUT_GUARDS, body = ApiErrorOut),
        (status = NOT_FOUND, description = ANOTHER_CELL, body = ApiErrorOut),
        (status = BAD_REQUEST, description = "No filter at all (`by`, `proposed_by`, `since` or `until`: at least one); a `by` that names an assistant — it proposes and never decides; a day that is not one; a body that is not of this one.", body = ApiErrorOut),
        (status = INTERNAL_SERVER_ERROR, description = INTERNAL, body = ApiErrorOut),
    ),
    tag = Class::Person.as_str(),
)]
async fn revert_many(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    the_cell: TheCell,
    Json(body): Json<BulkBody>,
) -> Result<Response, ApiError> {
    let by = body.by.filter(|by| !by.is_empty());
    let proposer = body.proposed_by.filter(|by| !by.is_empty());
    let since = match body.since.as_deref() {
        Some(since) => query::day_of("since", since, false)?,
        None => None,
    };
    let until = match body.until.as_deref() {
        Some(until) => query::day_of("until", until, true)?,
        None => None,
    };
    // as the CLI: the bulk takes a filter — every decision is no selection
    if by.is_none() && proposer.is_none() && since.is_none() && until.is_none() {
        return Err(ApiError::bad_request(
            "a bulk revert takes a filter: by, proposed_by, since or until",
        ));
    }
    // …and `by` names who DECIDES: an assistant proposes and never decides
    // (what it filled the queue with is undone by `proposed_by`)
    if let Some(by) = &by
        && by.starts_with("mcp:")
    {
        return Err(ApiError::bad_request(format!(
            "decisions are signed by who decides; to undo what `{by}` proposed use proposed_by"
        )));
    }
    let filter = RevertFilter {
        by,
        proposer,
        since,
        until,
    };
    let report = engine(&the_cell.cell, move |cell| {
        cell.revert_decisions(&filter, body.dry_run)
    })
    .await?;
    if !body.dry_run && report.reverted > 0 {
        if the_cell.name == state.cell_name {
            state.embed.schedule();
        } else {
            state.embed.schedule_cell(the_cell.name, the_cell.cell);
        }
    }
    ok(&RevertReportOut {
        reverted: report.reverted,
        conflicts: report.conflicts,
        purged: report.purged,
        dry_run: body.dry_run,
    })
}

/// What a bulk revert did — or, with `dry_run`, what it would do.
#[derive(serde::Serialize, utoipa::ToSchema)]
struct RevertReportOut {
    reverted: usize,
    /// The decisions a later operation stood in the way of, each named.
    conflicts: Vec<String>,
    purged: usize,
    dry_run: bool,
}
