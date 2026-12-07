// SPDX-License-Identifier: Apache-2.0

//! v0.7.1: the decisions over the API — the routes under
//! `/api/v1/cells/{cell}` that decide the queue and cancel decisions: a
//! proposal decided (accepted, edited, rejected), the registry read, one
//! decision reverted and many at once (the preview is the same route,
//! `dry_run`). Every act is the person's, signed `user@app`.
//!
//! Like [`super::memory`]: [`Person`] on [`TheCell`], the body through
//! [`Json`] (a body that is not of the type is 400, in the one shape),
//! the engine through [`engine`], and the answers in shapes of the API's
//! own. The engine's refusals arrive as they are: a proposal decided
//! twice is 409 `CONFLICT`, a target a later correction closed is 409
//! `STALE_TARGET` ([`super::error`] holds the table).

use std::sync::Arc;

use axum::Router;
use axum::extract::{Query, State as AxumState};
use axum::response::Response;
use axum::routing::{get, post};
use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, DecisionsFilter, RevertFilter, RevertOutcome,
};
use engramma_core::{Cell, CellError};
use ulid::Ulid;

use super::query::{self, Args};
use super::session::{APP_ACTOR, Person};
use super::{ApiError, DecisionOut, Json, Params, State, TheCell, engine, ok};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// Routes only, under their full paths: [`super::v1`] merges them.
pub(super) fn routes() -> Router<Arc<State>> {
    Router::new()
        .route("/cells/{cell}/proposals/{id}/decision", post(decide))
        .route("/cells/{cell}/decisions", get(decisions))
        .route("/cells/{cell}/decisions/revert", post(revert_many))
        .route("/cells/{cell}/decisions/{op}/revert", post(revert_one))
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
#[derive(serde::Deserialize)]
struct DecisionBody {
    decision: String,
    #[serde(default)]
    text: Option<String>,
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
async fn decide(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Params(path): Params<ProposalPath>,
    Json(body): Json<DecisionBody>,
) -> Result<Response, ApiError> {
    let plan = body.plan()?;
    let rejected = matches!(plan, Plan::Reject);
    // an empty reason is no reason
    let reason = body.reason.filter(|reason| !reason.is_empty());
    let id = Ulid::from_string(&path.id).map_err(|_| ApiError::no_such("proposal"))?;
    let decided = engine(&state.cell, move |cell| {
        let action = match plan {
            Plan::Accept => DecisionAction::Accept { edited: None },
            Plan::Reject => DecisionAction::Reject,
            // the person fixed the text while accepting — and the same
            // text is a plain accept, as the review page reads it
            Plan::Edit(text) => {
                let mut note = cell.get(&id)?;
                if note.body == text {
                    DecisionAction::Accept { edited: None }
                } else {
                    note.body = text;
                    DecisionAction::Accept { edited: Some(note) }
                }
            }
        };
        let op = cell.decide(
            &id,
            &DecisionInput {
                action,
                reason,
                review: None,
            },
            APP_ACTOR,
        )?;
        Ok::<_, CellError>(DecidedOut {
            op: op.to_string(),
            decision: if rejected { "rejected" } else { "accepted" },
        })
    })
    .await?;
    ok(&decided)
}

/// What a decision answered.
#[derive(serde::Serialize)]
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
async fn decisions(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Query(query): Query<Args>,
) -> Result<Response, ApiError> {
    let filter = DecisionsFilter {
        by: query::text(&query, "actor").map(str::to_string),
        proposer: None,
        since: query::day(&query, "since", false)?,
        until: query::day(&query, "until", true)?,
        state: None,
    };
    let decisions = engine(&state.cell, move |cell| cell.decisions(&filter)).await?;
    ok(&DecisionsOut {
        decisions: decisions.iter().map(DecisionOut::from).collect(),
    })
}

/// The registry.
#[derive(serde::Serialize)]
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
#[derive(serde::Deserialize)]
struct RevertBody {
    reason: String,
}

/// A decision by the id of its operation: the whole ULID, or its unique
/// last characters — the eight the app shows — as the CLI resolves
/// `revert <id>`.
fn decision(cell: &Cell, input: &str) -> Result<Ulid, ApiError> {
    if input.len() == 26 {
        return Ulid::from_string(input).map_err(|_| {
            ApiError::bad_request("the decision must be a ULID, or the last characters of one")
        });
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
/// the registry says so, and nothing comes back.
async fn revert_one(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
    Params(path): Params<DecisionPath>,
    Json(body): Json<RevertBody>,
) -> Result<Response, ApiError> {
    let outcome = engine(&state.cell, move |cell| {
        let op = decision(&cell, &path.op)?;
        cell.revert_decision(&op, &body.reason, APP_ACTOR)
            .map_err(ApiError::from)
    })
    .await?;
    let answered = match outcome {
        RevertOutcome::Reverted { decision, proposal } => RevertedOut {
            outcome: "reverted",
            decision: decision.to_string(),
            proposal: Some(proposal.to_string()),
        },
        RevertOutcome::Purged { decision } => RevertedOut {
            outcome: "purged",
            decision: decision.to_string(),
            proposal: None,
        },
    };
    ok(&answered)
}

/// What a revert did.
#[derive(serde::Serialize)]
struct RevertedOut {
    /// `reverted`: the proposal is back in the queue. `purged`: the
    /// decision is cancelled in the registry, and the content does not
    /// come back.
    outcome: &'static str,
    decision: String,
    /// The proposal back in the queue — absent when the content was
    /// purged.
    #[serde(skip_serializing_if = "Option::is_none")]
    proposal: Option<String>,
}

/// `{ by?, proposed_by?, since?, until?, dry_run }`: the filter of a bulk
/// revert, and whether to run it.
#[derive(serde::Deserialize)]
struct BulkBody {
    #[serde(default)]
    by: Option<String>,
    #[serde(default)]
    proposed_by: Option<String>,
    #[serde(default)]
    since: Option<String>,
    #[serde(default)]
    until: Option<String>,
    /// Required, on purpose: a bulk revert never runs by a body that
    /// forgot to say so — the preview comes first.
    dry_run: bool,
}

/// `POST /decisions/revert`: many decisions at once — every decision of
/// an actor, of a proposer's proposals, in a range of days. With
/// `dry_run` nothing moves: the report says what WOULD happen.
async fn revert_many(
    AxumState(state): AxumState<Arc<State>>,
    _person: Person,
    _: TheCell,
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
    let report = engine(&state.cell, move |cell| {
        cell.revert_decisions(&filter, body.dry_run)
    })
    .await?;
    ok(&RevertReportOut {
        reverted: report.reverted,
        conflicts: report.conflicts,
        purged: report.purged,
        dry_run: body.dry_run,
    })
}

/// What a bulk revert did — or, with `dry_run`, what it would do.
#[derive(serde::Serialize)]
struct RevertReportOut {
    reverted: usize,
    /// The decisions a later operation stood in the way of, each named.
    conflicts: Vec<String>,
    purged: usize,
    dry_run: bool,
}
