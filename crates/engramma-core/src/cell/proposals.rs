// SPDX-License-Identifier: Apache-2.0

//! v0.5 (P1): proposals, decisions and rollback — the engine side.
//!
//! A **proposal** is a note born in quarantine: the search never sees it,
//! the graph never seeds from it, until a **decision** says otherwise. The
//! decision applies in the same operation that records it, and a **revert**
//! brings the proposal back to the queue without rewriting history — never
//! over a later human correction (`CONFLICT`), never resurrecting purged
//! content (`purged`). The queue is a derived table maintained by the ops
//! themselves, so every replay rebuilds it and `verify` covers it.
//!
//! The threat model lives in DESIGN (v0.5): who proposes is an ACTOR in the
//! log, the declared `clientInfo` is registered but is never an identity,
//! and nothing here trusts the proposal's text — the duplicate test is
//! exact (normalized), the semantic hints are hints, never refusals.

use rusqlite::OptionalExtension;
use serde_json::Value;
use time::OffsetDateTime;
use ulid::Ulid;

use crate::embed::Embedder;
use crate::error::CellError;
use crate::format::{Note, Status, Validity};
use crate::text;

use super::Cell;
use super::ops::OpKind;

// ---------------------------------------------------------------------------
// inputs and outputs
// ---------------------------------------------------------------------------

/// How a proposal relates to what the memory already holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalMode {
    /// A new fact.
    New,
    /// A correction of an existing note (the rettifica).
    Supersede(Ulid),
}

impl ProposalMode {
    /// `(wire name, target)` as stored in the op body and the table.
    fn parts(&self) -> (&'static str, Option<Ulid>) {
        match self {
            ProposalMode::New => ("new", None),
            ProposalMode::Supersede(t) => ("supersede", Some(*t)),
        }
    }
}

/// What the propose call may use beyond the cell itself: the embedding
/// model (semantic hints) and the configured reviewers (the automatic
/// decision). Both optional — a propose without a context queues.
#[derive(Clone, Copy, Default)]
pub struct ProposeContext<'a> {
    /// The embedder, when the process has the model loaded.
    pub embedder: Option<&'a dyn Embedder>,
    /// The parsed `reviewers.yaml`, when the data root has one.
    pub reviewers: Option<&'a crate::review::Reviewers>,
}

/// The fence: may the MACHINE take this decision? Whatever is not plainly
/// allowed lands on the human — a limit never refuses the proposal, it
/// only declines to decide it.
fn machine_may_decide(
    policy: &super::policy::Policy,
    note: &Note,
    target: Option<&Note>,
    accept: bool,
) -> bool {
    // never in automatic, either direction: external content, and the
    // corrections of notes the policy does not allow to close
    if note.confidence == crate::format::Confidence::External {
        return false;
    }
    if accept {
        if !policy.kinds.is_empty() && !policy.kinds.contains(&note.note_type) {
            return false;
        }
        if let Some(target) = target {
            use super::policy::AllowSupersede;
            let ok = match policy.allow_supersede {
                AllowSupersede::None => false,
                AllowSupersede::Inferred => target.confidence != crate::format::Confidence::Stated,
                AllowSupersede::Any => true,
            };
            if !ok {
                return false;
            }
            // a tombstone (or anything not living) is never closed by the
            // machine — a purged target does not reach here (it must exist)
            if target.status != Status::Active {
                return false;
            }
        }
    }
    true
}

/// What [`Cell::propose`] is asked to store.
#[derive(Debug, Clone)]
pub struct ProposalInput {
    /// The note. Its status is forced to `quarantined` and its source
    /// becomes the proposing actor — a proposal is never born active and
    /// never claims another provenance.
    pub note: Note,
    /// New fact, or the correction of a note.
    pub mode: ProposalMode,
    /// The client the assistant DECLARED (MCP `clientInfo`): registered in
    /// the queue, never treated as an identity.
    pub client: Option<String>,
    /// The assistant's stated motivation («l'utente l'ha detto»).
    pub reason: Option<String>,
}

/// What [`Cell::propose`] did.
#[derive(Debug, Clone)]
pub struct ProposalOutcome {
    /// `pending` (in the queue), `duplicate` (refused), or — when the
    /// cell's policy lets a reviewer decide inside the propose itself
    /// (P2) — `accepted`/`rejected`.
    pub status: ProposalStatus,
    /// The proposal's note id, when the proposal was written.
    pub id: Option<Ulid>,
    /// The existing twin, on `duplicate`.
    pub existing: Option<Ulid>,
    /// Up to 5 semantically similar ACTIVE notes, when the process has the
    /// model loaded. Hints for the human, never a refusal: the similarity
    /// threshold is not a measured rule.
    pub possible_duplicates: Vec<(Ulid, f32)>,
    /// Who decided, when the policy decided inside the propose (P2).
    pub decided_by: Option<String>,
    /// The decision's reason, when any.
    pub decision_reason: Option<String>,
}

/// The coarse status of a propose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalStatus {
    /// In the queue, invisible to the search.
    Pending,
    /// Refused: normalized text already present.
    Duplicate,
    /// Accepted by the policy's automatic reviewer (P2).
    Accepted,
    /// Rejected by the policy's automatic reviewer (P2).
    Rejected,
}

/// The state of a proposal in the queue's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalState {
    /// In the queue, waiting for a decision.
    Pending,
    /// Accepted — the note is active (or the target is closed).
    Accepted,
    /// Rejected — the note is a tombstone, the text stays for the revert.
    Rejected,
    /// Its decision was cancelled: back in the queue, decidable again.
    Reverted,
}

impl ProposalState {
    /// Wire name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProposalState::Pending => "pending",
            ProposalState::Accepted => "accepted",
            ProposalState::Rejected => "rejected",
            ProposalState::Reverted => "reverted",
        }
    }

    fn parse(s: &str) -> Result<Self, CellError> {
        Ok(match s {
            "pending" => ProposalState::Pending,
            "accepted" => ProposalState::Accepted,
            "rejected" => ProposalState::Rejected,
            "reverted" => ProposalState::Reverted,
            other => {
                return Err(CellError::Db(format!("bad proposal state `{other}`")));
            }
        })
    }

    /// Whether the proposal currently sits in the queue (pending again, or
    /// waiting after a revert): decidable, invisible.
    #[must_use]
    pub fn in_queue(&self) -> bool {
        matches!(self, ProposalState::Pending | ProposalState::Reverted)
    }
}

/// One row of the proposals queue.
#[derive(Debug, Clone)]
pub struct ProposalRow {
    /// The proposed note.
    pub id: Ulid,
    /// New fact, or correction of `target`.
    pub mode: ProposalMode,
    /// The superseded note, when a correction.
    pub target: Option<Ulid>,
    /// Who proposed (the propose op's actor, e.g. `mcp:claude-desktop`).
    pub proposer: String,
    /// The declared client, registered, never an identity.
    pub client: Option<String>,
    /// The assistant's stated motivation.
    pub reason: Option<String>,
    /// Queue state.
    pub state: ProposalState,
    /// When the proposal was made.
    pub proposed_at: String,
    /// Who decided, when decided.
    pub decided_by: Option<String>,
    /// When, when decided.
    pub decided_at: Option<String>,
    /// Why, when decided.
    pub decision_reason: Option<String>,
    /// The reviewer metadata of an automatic decision (name, model, prompt
    /// hash, declared confidence), when any.
    pub review: Option<Value>,
    /// An automatic review was ATTEMPTED and FAILED (error, timeout,
    /// unreadable answer): the proposal waits for a human or a retry. An
    /// escalation is a choice — this stays false.
    pub auto_failed: bool,
    /// The current note.
    pub note: Note,
}

/// Filter for [`Cell::proposals`].
#[derive(Debug, Clone, Default)]
pub struct ProposalsFilter {
    /// Only this state.
    pub state: Option<ProposalState>,
    /// Only this proposer (exact or prefix — `mcp:` catches every MCP actor).
    pub by: Option<String>,
    /// Proposed since (inclusive).
    pub since: Option<OffsetDateTime>,
    /// Proposed until (inclusive).
    pub until: Option<OffsetDateTime>,
}

/// The metadata of an automatic reviewer's decision (P2): recorded with the
/// decision, so the history can say WHICH model, under WHICH prompt,
/// declared WHAT confidence.
#[derive(Debug, Clone)]
pub struct ReviewMeta {
    /// The reviewer's configured name.
    pub reviewer: String,
    /// The model it used, when it says so.
    pub model: Option<String>,
    /// blake3 of the prompt version the decision was taken under.
    pub prompt_hash: String,
    /// The declared confidence, 0..=1.
    pub confidence: f64,
}

impl ReviewMeta {
    fn to_json(&self) -> Value {
        serde_json::json!({
            "name": self.reviewer,
            "model": self.model,
            "prompt_hash": self.prompt_hash,
            "confidence": self.confidence,
        })
    }
}

/// What a decision does.
#[derive(Debug, Clone)]
// one `Note` per accept-with-edit, once per call: the size is the API's
// convenience, not a hot path
#[allow(clippy::large_enum_variant)]
pub enum DecisionAction {
    /// Activate the note. `edited` carries the text the human fixed while
    /// accepting (accept-with-edit); `None` accepts as proposed.
    Accept { edited: Option<Note> },
    /// Tombstone the note — the text stays, so the decision can be undone.
    Reject,
}

/// What [`Cell::decide`] is asked to do.
#[derive(Debug, Clone)]
pub struct DecisionInput {
    /// Accept (with or without edit) or reject.
    pub action: DecisionAction,
    /// The motivation, kept with the decision.
    pub reason: Option<String>,
    /// The automatic reviewer's metadata, when the decider IS a reviewer
    /// (actor `reviewer:<name>`); `None` for human decisions.
    pub review: Option<ReviewMeta>,
}

/// One row of the decisions registry.
#[derive(Debug, Clone)]
pub struct DecisionRow {
    /// The decide op.
    pub op_id: Ulid,
    /// The proposal it decided.
    pub proposal: Ulid,
    /// The proposal's supersede target, when a correction.
    pub target: Option<Ulid>,
    /// `accept` or `reject`.
    pub decision: String,
    /// Who decided (`user@cli`, `user@review`, `reviewer:<name>`…).
    pub actor: String,
    /// When.
    pub decided_at: String,
    /// Why.
    pub reason: Option<String>,
    /// The reviewer metadata, when an automatic decision.
    pub review: Option<Value>,
    /// Whether the decision was cancelled (and by which revert op).
    pub reverted_by: Option<Ulid>,
}

impl DecisionRow {
    /// The decision's current standing.
    #[must_use]
    pub fn state(&self) -> DecisionState {
        if self.reverted_by.is_some() {
            DecisionState::Reverted
        } else {
            DecisionState::Active
        }
    }
}

/// Whether a decision still stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionState {
    /// The decision stands.
    Active,
    /// Cancelled by a revert.
    Reverted,
}

/// Filter for [`Cell::decisions`].
#[derive(Debug, Clone, Default)]
pub struct DecisionsFilter {
    /// Only this actor, exact or PREFIX (`reviewer:` — the bulk cancel of
    /// one reviewer's decisions is a filter, nothing more).
    pub by: Option<String>,
    /// Only decisions taken on the proposals of this actor, exact or
    /// prefix (`mcp:`) — v0.6.18 (F2): who PROPOSED is a different person
    /// than who DECIDED; the selection joins the proposals table.
    pub proposer: Option<String>,
    /// Decided since (inclusive).
    pub since: Option<OffsetDateTime>,
    /// Decided until (inclusive).
    pub until: Option<OffsetDateTime>,
    /// Only this standing.
    pub state: Option<DecisionState>,
}

/// What a single revert did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevertOutcome {
    /// The decision was cancelled: the proposal is back in the queue and a
    /// closed target, when any, was reopened.
    Reverted {
        /// The cancelled decision op.
        decision: Ulid,
        /// The proposal back in the queue.
        proposal: Ulid,
    },
    /// The content was purged after the decision: nothing can come back.
    /// The revert is still recorded in the log — the audit stands — but no
    /// state changes.
    Purged {
        /// The cancelled decision op.
        decision: Ulid,
    },
}

/// Filter for [`Cell::revert_decisions`].
#[derive(Debug, Clone, Default)]
pub struct RevertFilter {
    /// Only decisions of this actor, exact or prefix (`reviewer:x`).
    pub by: Option<String>,
    /// Only decisions taken on the proposals of this actor, exact or
    /// prefix (`mcp:`) — v0.6.18 (F2): the undo of what an assistant
    /// filled the queue with. The selection passes through the proposals
    /// table; the purged decisions keep counting among the `purged`.
    pub proposer: Option<String>,
    /// Decided since (inclusive).
    pub since: Option<OffsetDateTime>,
    /// Decided until (inclusive).
    pub until: Option<OffsetDateTime>,
}

/// What [`Cell::revert_decisions`] did (and what a dry run would do).
#[derive(Debug, Clone, Default)]
pub struct RevertReport {
    /// Decisions cancelled.
    pub reverted: usize,
    /// Refused: a later operation touched the note (or the target) after
    /// the decision. Each entry names the operations in the way.
    pub conflicts: Vec<String>,
    /// Decisions whose content was purged: cancelled in the log, nothing
    /// returned.
    pub purged: usize,
}

/// What [`Cell::revert_decision`] would do with one decision, read without
/// writing anything — v0.6.18 (F1): the honest preview of a `--dry-run`.
/// It comes from the SAME classifier the real revert runs, never from a
/// second guess: the preview says what the revert would find on the ground,
/// and the refusals the revert would raise come back as the same errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevertPreview {
    /// The revert would go: the proposal returns to the queue (the target
    /// of an accepted correction, when any, keeps the state its own
    /// operations give — v0.6.24).
    Revertable {
        /// The proposal that would go back to the queue.
        proposal: Ulid,
    },
    /// The content was purged after the decision: the log op would stand,
    /// nothing would come back.
    Purged {
        /// The proposal whose content is gone.
        proposal: Ulid,
    },
    /// Already cancelled: nothing to do.
    AlreadyReverted,
    /// v0.6.24: the decision LOST the total order — a concurrent one took
    /// effect — so it never ruled the queue: there is nothing to cancel.
    NoEffect {
        /// The proposal whose decision it was.
        proposal: Ulid,
    },
    /// Later operations stand in the way (the message names them).
    Conflict(String),
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

/// The normalized text a duplicate test runs on: title and body together,
/// through [`text::normalize_for_duplicate`].
fn dup_key(title: Option<&str>, body: &str) -> String {
    let joined = match title {
        Some(t) if !t.trim().is_empty() => format!("{t}\n{body}"),
        _ => body.to_string(),
    };
    text::normalize_for_duplicate(&joined)
}

/// Whether two notes carry the exact same title and body once leading and
/// trailing whitespace is trimmed. Used to refuse no-op `supersedes`
/// proposals: an empty or whitespace-only title is equivalent to `None`,
/// matching [`dup_key`].
fn same_trimmed_text(
    a_title: Option<&str>,
    a_body: &str,
    b_title: Option<&str>,
    b_body: &str,
) -> bool {
    fn trim_title(t: Option<&str>) -> Option<&str> {
        t.map(str::trim).filter(|s| !s.is_empty())
    }
    trim_title(a_title) == trim_title(b_title) && a_body.trim() == b_body.trim()
}

// Local authoring only. Historical signed operations still replay unchanged.
fn require_replaceable(conn: &rusqlite::Connection, target: &Ulid) -> Result<(), CellError> {
    if conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM notes WHERE id=?1 AND confidence='external')",
        [target.to_string()],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(CellError::Invalid(
            "external source is read-only; import a separate version".into(),
        ));
    }
    Ok(())
}

/// The duplicate check for a proposal: `Some(existing)` when the text is
/// already among the ACTIVE notes or the QUEUE (pending or reverted
/// proposals). Rejected proposals are tombstones, not the queue: proposing
/// the same fact again after a reject is legitimate.
///
/// For a correction (`supersede_target = Some(x)`), `x` itself is skipped in
/// the normalized comparison so punctuation-only edits (such as adding
/// `[[wikilinks]]`), casing or internal spacing changes are not refused as
/// twins of the note they replace. Every other active note and queued
/// proposal is still compared through [`dup_key`], and a no-op correction
/// whose trimmed title and body match `x` byte for byte is still refused as
/// `duplicate` with `existing = x`.
fn find_duplicate(
    conn: &rusqlite::Connection,
    note: &Note,
    supersede_target: Option<Ulid>,
) -> Result<Option<Ulid>, CellError> {
    if let Some(target) = supersede_target {
        require_replaceable(conn, &target)?;
    }
    let target_str = supersede_target.map(|t| t.to_string());
    if let (Some(target), Some(id)) = (supersede_target, target_str.as_deref()) {
        let row: Option<(Option<String>, String)> = conn
            .query_row("SELECT title, body FROM notes WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        if let Some((title, body)) = row
            && same_trimmed_text(note.title.as_deref(), &note.body, title.as_deref(), &body)
        {
            return Ok(Some(target));
        }
    }
    let key = dup_key(note.title.as_deref(), &note.body);
    let mut stmt = conn.prepare(
        "SELECT id, title, body FROM notes WHERE status = 'active'
         UNION ALL
         SELECT n.id, n.title, n.body FROM notes n
         JOIN proposals p ON p.note_id = n.id
         WHERE p.state IN ('pending', 'reverted')",
    )?;
    let rows: Vec<(String, Option<String>, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .flatten()
        .collect();
    drop(stmt);
    for (id, title, body) in rows {
        if target_str.as_deref() == Some(id.as_str()) {
            continue;
        }
        if dup_key(title.as_deref(), &body) == key {
            return Ok(Ulid::from_string(&id).ok());
        }
    }
    Ok(None)
}

/// One raw `proposals` row, before parsing (the query is one flat tuple).
type ProposalRaw = (
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
);

/// One raw `decisions` row (with the joined proposal target and proposer),
/// before parsing.
type DecisionRaw = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Lexical bound for the fixed-width `Z` timestamps the queue stores.
fn bound(v: &Option<OffsetDateTime>) -> Option<String> {
    v.map(|t| crate::format::At(t).to_db_string())
}

fn row_in_range(at: &Option<String>, since: &Option<String>, until: &Option<String>) -> bool {
    let Some(at) = at else {
        return true;
    };
    if let Some(s) = since
        && at.as_str() < s.as_str()
    {
        return false;
    }
    if let Some(u) = until
        && at.as_str() > u.as_str()
    {
        return false;
    }
    true
}

// ---------------------------------------------------------------------------
// the Cell API
// ---------------------------------------------------------------------------

impl Cell {
    /// Propose a fact. The note is born quarantined — in the queue, invisible
    /// to the search — unless the cell's policy lets a configured reviewer
    /// decide inside this very call (P2). A normalized duplicate of an
    /// active note or of a queued proposal is refused without writing
    /// anything; when `embedder` is given AND the cell's ready model matches
    /// it, the outcome lists up to 5 semantic near-neighbours as HINTS.
    ///
    /// # Errors
    /// [`CellError::NoteNotFound`] for an unknown supersede target;
    /// [`CellError::Invalid`] when the note already exists;
    /// [`CellError::Db`] on SQL failures.
    pub fn propose(
        &self,
        input: &ProposalInput,
        actor: &str,
        ctx: &ProposeContext<'_>,
    ) -> Result<ProposalOutcome, CellError> {
        let mut note = input.note.clone();
        note.status = Status::Quarantined;
        note.source = actor.to_string();

        // Enforce cell kind rules before any policy check, embedding, or review.
        super::check_note_type_for_kind(self.kind()?, note.note_type)?;

        // The policy is the first word: a cell nobody opened to proposals
        // (write: off, the default) refuses them on every surface.
        let policy = self.policy_of()?;
        if policy.write == super::policy::WritePolicy::Off {
            return Err(CellError::Invalid(
                "the cell does not accept proposals (policy `write: off`): \
                 `engramma policy set` opens it"
                    .into(),
            ));
        }

        let reservation = self.begin_proposal(actor)?;
        // The semantic neighbours embed OUTSIDE every lock (the engine's
        // rule), before anything is written: a failed or absent embedding
        // never fails the propose — they are hints for the human AND
        // context for the reviewer.
        let neighbours: Vec<crate::search::VecCand> = match ctx.embedder {
            Some(e) => {
                let text = crate::embed::note_embedding_text(note.title.as_deref(), &note.body);
                e.embed(&[&text], crate::embed::TextKind::Query)
                    .ok()
                    .and_then(|vs| vs.into_iter().next())
                    .and_then(|v| self.semantic_neighbours(&v, e.model_id()).ok())
                    .unwrap_or_default()
            }
            None => Vec::new(),
        };
        let possible: Vec<(Ulid, f32)> = neighbours
            .iter()
            .filter_map(|c| Some((Ulid::from_string(&c.id).ok()?, c.cosine as f32)))
            .collect();

        let supersede_target = match input.mode {
            ProposalMode::Supersede(target) => Some(target),
            ProposalMode::New => None,
        };

        // The creation-time checks, under the cell's write lock.
        let target_note = {
            let _guard = self
                .write_lock
                .lock()
                .map_err(|_| CellError::Db("write lock poisoned".into()))?;
            let inner = self.lock()?;
            if super::ops::note_exists(&inner.conn, &note.id)? {
                return Err(CellError::Invalid(format!(
                    "note {} already exists",
                    note.id
                )));
            }
            if let Some(existing) = find_duplicate(&inner.conn, &note, supersede_target)? {
                return Ok(ProposalOutcome {
                    status: ProposalStatus::Duplicate,
                    id: None,
                    existing: Some(existing),
                    possible_duplicates: possible,
                    decided_by: None,
                    decision_reason: None,
                });
            }
            // The supersede target must exist (and its text rides with the
            // reviewer's request). v0.6.9 (I1): a target the set PURGED is
            // the rule's word first — the existence check below would
            // answer `NoteNotFound` for a row the purge already took.
            match input.mode {
                ProposalMode::Supersede(target) => {
                    super::refuse_purged_ids(&inner.conn, &[target])?;
                    if !super::ops::note_exists(&inner.conn, &target)? {
                        return Err(CellError::NoteNotFound(target.to_string()));
                    }
                    let tx = inner.conn.unchecked_transaction()?;
                    Some(super::get_note_tx(&tx, &target)?)
                }
                ProposalMode::New => None,
            }
        };

        // The automatic review (write: auto) runs INSIDE the propose, with
        // the reviewer's own time limit — and outside every lock: a slow
        // model must not freeze the cell. Every failure lands on the human.
        let mut auto_failed = false;
        let mut review_error: Option<String> = None;
        let mut machine: Option<(bool, String, ReviewMeta)> = None; // (accept?, reason, meta)
        if policy.write == super::policy::WritePolicy::Auto {
            let reviewer_name = policy.reviewer.clone().unwrap_or_default(); // Policy::parse guarantees a name for auto
            let reviewer_actor = format!("reviewer:{reviewer_name}");
            let def = ctx.reviewers.and_then(|rs| rs.get(&reviewer_name));
            let breaker = self.recent_auto_decisions(&reviewer_actor)?;
            match def {
                None => {
                    auto_failed = true;
                    review_error = Some(format!("reviewer `{reviewer_name}` is not configured"));
                }
                Some(_) if breaker >= u64::from(policy.max_auto_per_hour) => {
                    // THE BREAKER: the machine stops, the human takes over.
                    // Not a failure — a deliberate stop.
                }
                Some(def) => {
                    let request = crate::review::ReviewRequest {
                        cell: self
                            .meta()
                            .ok()
                            .and_then(|m| m.get("cell_name").cloned())
                            .unwrap_or_default(),
                        proposal: serde_json::json!({
                            "text": note.body,
                            "title": note.title,
                            "kind": note.note_type.as_str(),
                            "tags": note.tags,
                            "confidence": note.confidence.as_str(),
                            "mode": match input.mode {
                                ProposalMode::New => "new",
                                ProposalMode::Supersede(_) => "supersede",
                            },
                            "reason": input.reason,
                        }),
                        target_text: target_note.as_ref().map(|t| {
                            crate::embed::note_embedding_text(t.title.as_deref(), &t.body)
                        }),
                        similar: neighbours
                            .iter()
                            .map(|c| {
                                (
                                    c.id.clone(),
                                    crate::embed::note_embedding_text(
                                        c.note.title.as_deref(),
                                        &c.note.body,
                                    ),
                                )
                            })
                            .collect(),
                        policy: policy.summary(),
                    };
                    match def.review(&request) {
                        crate::review::ReviewVerdict::Failed { error } => {
                            auto_failed = true;
                            review_error = Some(error);
                        }
                        crate::review::ReviewVerdict::Escalate { .. } => {
                            // the reviewer's own choice: the human, no marker
                        }
                        verdict => {
                            let (accept, reason, confidence) = match verdict {
                                crate::review::ReviewVerdict::Accept { reason, confidence } => {
                                    (true, reason, confidence)
                                }
                                crate::review::ReviewVerdict::Reject { reason, confidence } => {
                                    (false, reason, confidence)
                                }
                                other => unreachable!("the other arms returned above: {other:?}"),
                            };
                            let meta = ReviewMeta {
                                reviewer: reviewer_name.clone(),
                                model: def.model_name(),
                                prompt_hash: crate::review::prompt_hash(),
                                confidence,
                            };
                            // the limits: whatever is not plainly allowed
                            // goes to the human — never a refusal, never an
                            // acceptance. The declared confidence gates BOTH
                            // directions: a doubtful decision is no decision.
                            if confidence >= policy.min_confidence
                                && machine_may_decide(&policy, &note, target_note.as_ref(), accept)
                            {
                                machine = Some((accept, reason, meta));
                            }
                        }
                    }
                }
            }
        }

        // The propose op itself. `auto_failed` and the error ride in the
        // body: the queue row is derived from THIS op, so the marker replays.
        let proposed_at = self.now_at()?;
        let (mode, target) = input.mode.parts();
        let payload = serde_json::json!({
            "note": note.to_json(),
            "mode": mode,
            "target": target.map(|t| t.to_string()),
            "client": input.client,
            "reason": input.reason,
            "proposed_at": proposed_at.to_db_string(),
            "auto_failed": auto_failed,
            "review_error": review_error,
        });
        {
            let _guard = self
                .write_lock
                .lock()
                .map_err(|_| CellError::Db("write lock poisoned".into()))?;
            let mut inner = self.lock()?;
            // the reviewer's window (write: auto) is deliberately
            // unguarded — a slow model must not freeze the cell — so the
            // duplicate check runs AGAIN here, under the lock, right
            // before the write: whatever slipped past the first check
            // while a review was running is caught now (found by the
            // hand-proof session of the v0.5 REPORT)
            if let Some(existing) = find_duplicate(&inner.conn, &note, supersede_target)? {
                return Ok(ProposalOutcome {
                    status: ProposalStatus::Duplicate,
                    id: None,
                    existing: Some(existing),
                    possible_duplicates: possible,
                    decided_by: None,
                    decision_reason: None,
                });
            }
            // v0.7.0 (tappa 3): the projection follows the registry first
            let segnaposto = super::follow_grants_locked(&mut inner)?;
            if actor.starts_with("mcp:") && inner.judge.is_some() {
                let now = inner.clock.wall_ms().max(segnaposto.0);
                let current = super::grants_effect::load(&inner.conn)?
                    .and_then(|i| super::direct::single_proposal(&i, actor, now));
                if current != reservation {
                    return Err(CellError::Invalid("proposal permission changed".into()));
                }
            }
            super::execute_op(
                &mut inner,
                OpKind::Propose,
                Some(note.id),
                actor,
                payload,
                segnaposto,
            )?;
        }
        // A machine decision applies right after its proposal, as its own
        // operation (actor `reviewer:<name>`, with the review metadata).
        // The breaker is re-read INSIDE the same critical section that
        // writes: parallel proposes in one process cannot exceed it.
        if let Some((accept, reason, meta)) = machine {
            let reviewer_actor = format!("reviewer:{}", meta.reviewer);
            let decided = self.decide_under_breaker(
                &note.id,
                accept,
                &reason,
                meta,
                policy.max_auto_per_hour,
            )?;
            if decided {
                return Ok(ProposalOutcome {
                    status: if accept {
                        ProposalStatus::Accepted
                    } else {
                        ProposalStatus::Rejected
                    },
                    // the queue's key is the NOTE, not the op: every caller
                    // (CLI, review page, MCP) shows and accepts this one
                    id: Some(note.id),
                    existing: None,
                    possible_duplicates: possible,
                    decided_by: Some(reviewer_actor),
                    decision_reason: Some(reason),
                });
            }
            // the breaker tripped while our review was running: the
            // proposal stays in the queue, and the caller learns why
            return Ok(ProposalOutcome {
                status: ProposalStatus::Pending,
                id: Some(note.id),
                existing: None,
                possible_duplicates: possible,
                decided_by: None,
                decision_reason: Some(format!(
                    "breaker: max_auto_per_hour ({}) reached while the review was \
                     running; a human decides",
                    policy.max_auto_per_hour
                )),
            });
        }
        Ok(ProposalOutcome {
            status: ProposalStatus::Pending,
            id: Some(note.id),
            existing: None,
            possible_duplicates: possible,
            decided_by: None,
            decision_reason: None,
        })
    }

    /// The decisions an actor (a reviewer) took in the last hour — the
    /// breaker's count.
    fn recent_auto_decisions(&self, actor: &str) -> Result<u64, CellError> {
        let since = OffsetDateTime::now_utc() - time::Duration::hours(1);
        let inner = self.lock()?;
        let n: i64 = inner.conn.query_row(
            "SELECT COUNT(*) FROM decisions WHERE actor = ?1 AND decided_at >= ?2",
            rusqlite::params![actor, crate::format::At(since).to_db_string()],
            |r| r.get(0),
        )?;
        Ok(u64::try_from(n).unwrap_or(0))
    }

    /// Up to 5 semantically similar ACTIVE notes for a propose (the hints
    /// for the human, the context for the reviewer). Builds the vector
    /// index when the cell has a ready model; an absent or mismatched
    /// model returns nothing.
    fn semantic_neighbours(
        &self,
        qv: &[f32],
        model: &str,
    ) -> Result<Vec<crate::search::VecCand>, CellError> {
        let mut inner = self.lock()?;
        let Some((ready, _dim)) =
            crate::search::ensure_index(&mut inner).map_err(|e| CellError::Db(e.to_string()))?
        else {
            return Ok(Vec::new());
        };
        if ready != model {
            return Ok(Vec::new());
        }
        let filters = crate::search::Filters {
            include_quarantined: false,
            ..Default::default()
        };
        let cands = crate::search::vector_candidates(
            &inner.conn,
            &inner,
            qv,
            5,
            &filters,
            OffsetDateTime::now_utc(),
            &ready,
        )
        .map_err(|e| CellError::Db(e.to_string()))?;
        Ok(cands)
    }

    /// The proposals queue (or its history, by state).
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn proposals(&self, filter: &ProposalsFilter) -> Result<Vec<ProposalRow>, CellError> {
        let inner = self.lock()?;
        let since = bound(&filter.since);
        let until = bound(&filter.until);
        let mut stmt = inner.conn.prepare(
            "SELECT p.note_id, p.mode, p.target, p.proposer, p.client, p.reason, p.state,
                    p.proposed_at, p.decided_by, p.decided_at, p.decision_reason, p.review_json,
                    p.auto_failed
             FROM proposals p ORDER BY p.proposed_at, p.note_id",
        )?;
        let raw: Vec<ProposalRaw> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get::<_, i64>(12)? != 0,
                ))
            })?
            .flatten()
            .collect();
        drop(stmt);
        let mut out = Vec::new();
        for (
            note_id,
            mode,
            target,
            proposer,
            client,
            reason,
            state,
            proposed_at,
            decided_by,
            decided_at,
            decision_reason,
            review_json,
            auto_failed,
        ) in raw
        {
            let state = ProposalState::parse(&state)?;
            if let Some(want) = filter.state
                && want != state
            {
                continue;
            }
            if let Some(by) = &filter.by
                && !proposer.starts_with(by.as_str())
            {
                continue;
            }
            if !row_in_range(&Some(proposed_at.clone()), &since, &until) {
                continue;
            }
            // v0.6.7 (G2): a derived conflict-copy row stays in the queue
            // while its original holds an active lapide — the bin keeps
            // its contents — but the LISTING hides it: the row is state
            // (a function of the set), the hiding is the bin's own rule
            // (v0.6.8, H1: the one predicate's word, not a copy of it)
            if reason.as_deref() == Some("conflitto") && state == ProposalState::Pending {
                let hidden: i64 = inner.conn.query_row(
                    &format!(
                        "SELECT COUNT(*) FROM conflict_copies cc
                         WHERE cc.copy_id = ?1 AND {}",
                        super::bin::original_holds_lapide("cc.original_id")
                    ),
                    [&note_id],
                    |r| r.get(0),
                )?;
                if hidden > 0 {
                    continue;
                }
            }
            let note = {
                let tx = inner.conn.unchecked_transaction()?;
                super::get_note_tx(
                    &tx,
                    &Ulid::from_string(&note_id).map_err(|_| CellError::Db("bad id".into()))?,
                )?
            };
            let target_id = target.as_deref().and_then(|t| Ulid::from_string(t).ok());
            out.push(ProposalRow {
                id: Ulid::from_string(&note_id).map_err(|_| CellError::Db("bad id".into()))?,
                mode: if mode == "supersede" {
                    ProposalMode::Supersede(
                        target_id.ok_or_else(|| CellError::Db("bad target".into()))?,
                    )
                } else {
                    ProposalMode::New
                },
                target: target_id,
                proposer,
                client,
                reason,
                state,
                proposed_at,
                decided_by,
                decided_at,
                decision_reason,
                review: review_json
                    .map(|s| serde_json::from_str::<Value>(&s))
                    .transpose()
                    .map_err(|e| CellError::Db(format!("bad review_json: {e}")))?,
                auto_failed,
                note,
            });
        }
        Ok(out)
    }

    /// Decide a proposal. The effect applies in the same operation that
    /// records the decision: `accept` activates the note (and closes the
    /// supersede target), `reject` tombstones it — the text stays, so the
    /// decision can be reverted. Returns the decide op's id.
    ///
    /// # Errors
    /// [`CellError::Invalid`] when the note is not a decidable proposal;
    /// [`CellError::NoteNotFound`] for a missing supersede target;
    /// [`CellError::StaleTarget`] when the accept would not land on the
    /// current version: the target closed, still in the queue, or already
    /// corrected — or the proposal itself already corrected (v0.6.18);
    /// [`CellError::Db`] on SQL failures.
    pub fn decide(&self, id: &Ulid, input: &DecisionInput, actor: &str) -> Result<Ulid, CellError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| CellError::Db("write lock poisoned".into()))?;
        self.decide_locked(id, input, actor, super::Hand::Surface)
    }

    /// v0.7.0, TEST HOOK: [`Cell::decide`] with the ENGINE's hand — the
    /// road the reviewer's decision takes under `write: auto`
    /// (`decide_under_breaker`). The tests that build a history holding
    /// the machine's decisions use it; a surface never does: the reserved
    /// actors are refused on every surface, and the engine reaches this
    /// hand only through the policy's reviewer.
    #[doc(hidden)]
    pub fn decide_as_the_engine_for_test(
        &self,
        id: &Ulid,
        input: &DecisionInput,
        actor: &str,
    ) -> Result<Ulid, CellError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| CellError::Db("write lock poisoned".into()))?;
        self.decide_locked(id, input, actor, super::Hand::Engine)
    }

    /// [`Cell::decide`] for a caller that already holds the write lock (the
    /// breaker's atomic apply, below). v0.7.0: `hand` says whose decision it
    /// is — a surface's, judged like every declared actor, or the engine's
    /// (the reviewer under `write: auto`), which no concession governs.
    fn decide_locked(
        &self,
        id: &Ulid,
        input: &DecisionInput,
        actor: &str,
        hand: super::Hand,
    ) -> Result<Ulid, CellError> {
        // v0.7.0: a surface never decides in the engine's name — said here,
        // before any state is read, so the usage error is the first answer
        if hand == super::Hand::Surface && crate::grants::is_reserved_actor(actor) {
            return Err(CellError::ReservedActor(actor.to_string()));
        }
        let decided_at = self.now_at()?;
        let (target, target_before, target_closing, edited) = {
            let inner = self.lock()?;
            let meta = super::ops::proposal_meta(&inner.conn, id)?;
            let Some((mode, target, state)) = meta else {
                return Err(CellError::Invalid(format!("note {id} is not a proposal")));
            };
            if !ProposalState::parse(&state)?.in_queue() {
                return Err(CellError::Invalid(format!(
                    "the proposal is `{state}`; revert its decision before deciding again"
                )));
            }
            let edited = match &input.action {
                DecisionAction::Accept { edited } => {
                    if let Some(e) = edited {
                        if e.id != *id {
                            return Err(CellError::Invalid(format!(
                                "the edited note must keep the proposal's id ({})",
                                e.id
                            )));
                        }
                        if e.status == Status::Deleted {
                            return Err(CellError::Invalid(
                                "the edited proposal cannot be a tombstone".into(),
                            ));
                        }
                        super::check_note_type_for_kind(
                            super::cell_kind_tx(&inner.conn)?,
                            e.note_type,
                        )?;
                    }
                    edited.clone()
                }
                DecisionAction::Reject => None,
            };
            // the supersede target: it must exist now, and the decision
            // records what it was (the revert restores exactly that).
            // v0.6.11 (K1): a target the set PURGED is not a refusal —
            // the proposal stays decidable and lands as a NEW note:
            // nothing to close, no row to write, nothing to record (the
            // closing was the target's half, and the purge took the
            // target). The agent's text, which the user is accepting,
            // is content that survives the purge.
            // v0.6.18: the proposal ITSELF closed by a standing correction
            // (a history the v0.6.17 engine wrote: a correction of the
            // proposal accepted while it waited in the queue) — accepting
            // it would put it back under its own corrector, two active
            // versions in one chain. The correction carries the fact now.
            if let DecisionAction::Accept { .. } = input.action
                && let Some(head) = current_head_of(&inner.conn, id)?
            {
                return Err(CellError::StaleTarget {
                    target: id.to_string(),
                    closed_by: head.to_string(),
                });
            }
            let mut target_before = None;
            let mut target_closing = None;
            if mode == "supersede" {
                let Some(target) = target else {
                    return Err(CellError::Db("supersede proposal without target".into()));
                };
                if !super::ops::note_purged(&inner.conn, &target)? {
                    if matches!(input.action, DecisionAction::Accept { .. }) {
                        require_replaceable(&inner.conn, &target)?;
                    }
                    let row = super::ops::read_note_status(&inner.conn, &target)?
                        .ok_or_else(|| CellError::NoteNotFound(target.to_string()))?;
                    // v0.6.18 (F3): the rule of a git merge — a correction
                    // is worth against the version it corrected. A target a
                    // LATER correction (or a delete) already closed refuses
                    // the ACCEPT (the machine fence below refuses it the
                    // same way): two accepts used to leave two active
                    // versions of the same fact. A purged target stays
                    // decidable (v0.6.11, K1) — the accept lands as a NEW
                    // note; a quarantined one is not closed, it waits.
                    if let DecisionAction::Accept { .. } = input.action
                        && !matches!(row.0, Status::Active | Status::Quarantined)
                    {
                        let closed_by = current_head_of(&inner.conn, &target)?.unwrap_or(target);
                        return Err(CellError::StaleTarget {
                            target: target.to_string(),
                            closed_by: closed_by.to_string(),
                        });
                    }
                    if let DecisionAction::Accept { .. } = input.action
                        && row.0 == Status::Quarantined
                    {
                        stale_quarantined_target(&inner.conn, id, &target)?;
                    }
                    target_before = Some(serde_json::json!({
                        "id": target.to_string(),
                        "status": row.0.as_str(),
                        "valid_to": row.1.as_ref().map(|v| v.to_db_string()),
                    }));
                    // the closing this decision will apply: the (possibly
                    // edited) note's valid_from, else the decision date —
                    // recorded so the purge's censor can keep it verbatim
                    let vf = edited
                        .as_ref()
                        .and_then(|e| e.valid_from)
                        .or_else(|| self.note_valid_of(&inner, id).ok().flatten())
                        .unwrap_or_else(|| Validity(decided_at.get().date(), None));
                    target_closing = Some(vf.to_db_string());
                }
            }
            (target, target_before, target_closing, edited)
        };
        let decision = match input.action {
            DecisionAction::Accept { .. } => "accept",
            DecisionAction::Reject => "reject",
        };
        // v0.6.11 (K1): the target's bookkeeping keys ride only when there
        // IS a target half to record — an accept over a purged target
        // writes neither (nothing to close, nothing to restore), and a
        // JSON `null` would not survive the censor's shape check when
        // the proposal itself is forgotten later
        let mut payload = serde_json::json!({
            "proposal": id.to_string(),
            "decision": decision,
            "reason": input.reason,
            "edited": edited.map(|n| n.to_json()),
            "target": target.map(|t| t.to_string()),
            "review": input.review.as_ref().map(ReviewMeta::to_json),
            "decided_at": decided_at.to_db_string(),
        });
        if let Some(before) = target_before {
            payload["target_before"] = before;
        }
        if let Some(closing) = target_closing {
            payload["target_closing"] = Value::String(closing);
        }
        let mut inner = self.lock()?;
        // v0.7.0 (tappa 3): the projection follows the registry first (the
        // callers hold the write lock)
        let segnaposto = super::follow_grants_locked(&mut inner)?;
        super::execute_op_as(
            &mut inner,
            OpKind::Decide,
            Some(*id),
            actor,
            payload,
            hand,
            segnaposto,
        )
    }

    /// Apply a MACHINE decision atomically with the breaker's count: the
    /// re-read and the write share the write lock's critical section, so
    /// concurrent proposes in one process (the HTTP surface, v0.5.2 P0)
    /// cannot push past `max_auto_per_hour` however many reviews ran in
    /// parallel outside the locks. Returns `false` — deciding nothing —
    /// when the breaker stopped this decision.
    fn decide_under_breaker(
        &self,
        id: &Ulid,
        accept: bool,
        reason: &str,
        meta: ReviewMeta,
        max_auto_per_hour: u32,
    ) -> Result<bool, CellError> {
        let reviewer_actor = format!("reviewer:{}", meta.reviewer);
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| CellError::Db("write lock poisoned".into()))?;
        // THE BREAKER, re-read where it bites: the count includes every
        // decision another propose wrote while our review was running
        if self.recent_auto_decisions(&reviewer_actor)? >= u64::from(max_auto_per_hour) {
            return Ok(false);
        }
        self.decide_locked(
            id,
            &DecisionInput {
                action: if accept {
                    DecisionAction::Accept { edited: None }
                } else {
                    DecisionAction::Reject
                },
                reason: Some(reason.to_string()),
                review: Some(meta),
            },
            &reviewer_actor,
            // the engine's hand: the reviewer's authority is the cell's
            // policy (above, under the breaker), never a concession
            super::Hand::Engine,
        )?;
        Ok(true)
    }

    /// The `valid_from` of a stored note (creation-time read for the closing
    /// a decision will apply).
    fn note_valid_of(
        &self,
        inner: &super::Inner,
        id: &Ulid,
    ) -> Result<Option<Validity>, CellError> {
        let s: Option<String> = inner
            .conn
            .query_row(
                "SELECT valid_from FROM notes WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(s.and_then(|v| Validity::parse(&v).ok()))
    }

    /// The decisions registry, newest last.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn decisions(&self, filter: &DecisionsFilter) -> Result<Vec<DecisionRow>, CellError> {
        let inner = self.lock()?;
        let since = bound(&filter.since);
        let until = bound(&filter.until);
        let mut stmt = inner.conn.prepare(
            "SELECT d.op_id, d.proposal, d.decision, d.actor, d.decided_at, d.reason,
                    d.review_json, d.reverted_by, p.target, p.proposer
             FROM decisions d LEFT JOIN proposals p ON p.note_id = d.proposal
             ORDER BY d.decided_at, d.op_id",
        )?;
        let raw: Vec<DecisionRaw> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                ))
            })?
            .flatten()
            .collect();
        drop(stmt);
        let mut out = Vec::new();
        for (
            op_id,
            proposal,
            decision,
            actor,
            decided_at,
            reason,
            review_json,
            reverted_by,
            target,
            proposer,
        ) in raw
        {
            if let Some(by) = &filter.by
                && !actor.starts_with(by.as_str())
            {
                continue;
            }
            // v0.6.18 (F2): who PROPOSED, not who decided — a proposal row
            // the censor kept survives its purge, so the attribution holds
            if let Some(want) = &filter.proposer
                && !proposer
                    .as_deref()
                    .is_some_and(|p| p.starts_with(want.as_str()))
            {
                continue;
            }
            if !row_in_range(&Some(decided_at.clone()), &since, &until) {
                continue;
            }
            let reverted_by = reverted_by.and_then(|s| Ulid::from_string(&s).ok());
            if let Some(want) = filter.state {
                let is = if reverted_by.is_some() {
                    DecisionState::Reverted
                } else {
                    DecisionState::Active
                };
                if want != is {
                    continue;
                }
            }
            out.push(DecisionRow {
                op_id: Ulid::from_string(&op_id)
                    .map_err(|_| CellError::Db("bad decision op id".into()))?,
                proposal: Ulid::from_string(&proposal)
                    .map_err(|_| CellError::Db("bad proposal id".into()))?,
                target: target.and_then(|t| Ulid::from_string(&t).ok()),
                decision,
                actor,
                decided_at,
                reason,
                review: review_json
                    .map(|s| serde_json::from_str::<Value>(&s))
                    .transpose()
                    .map_err(|e| CellError::Db(format!("bad review_json: {e}")))?,
                reverted_by,
            });
        }
        Ok(out)
    }

    /// What [`Cell::revert_decision`] would do with this decision, read
    /// without writing anything — v0.6.18 (F1): the preview a `--dry-run`
    /// shows. The same classifier as the real revert, so the preview cannot
    /// drift from what the revert would do; the refusals the revert would
    /// raise come back as the same errors.
    ///
    /// # Errors
    /// [`CellError::Invalid`] when the id is not a decision;
    /// [`CellError::Db`] on SQL failures.
    pub fn revert_preview(&self, decision_op: &Ulid) -> Result<RevertPreview, CellError> {
        let inner = self.lock()?;
        Ok(match classify_revert(&inner.conn, decision_op, &[])? {
            Classified::Revertable { note, .. } => RevertPreview::Revertable { proposal: note },
            Classified::Purged { note } => RevertPreview::Purged { proposal: note },
            Classified::AlreadyReverted => RevertPreview::AlreadyReverted,
            Classified::NoEffect { note } => RevertPreview::NoEffect { proposal: note },
            Classified::Conflict(what) => RevertPreview::Conflict(what),
        })
    }

    /// Cancel one decision: the proposal returns to the queue (quarantined
    /// again, invisible), and the log gains a `revert_decision` op —
    /// history is never rewritten. The target of an annulled correction
    /// keeps the state its own operations give (v0.6.24): the annulled
    /// closing never applied, so nothing is «reopened» — a target that
    /// went back to the queue meanwhile stays there. Refused with [`CellError::Conflict`] when any operation
    /// touched the note (or the target) after the decision; when the content
    /// was purged, the outcome is [`RevertOutcome::Purged`] and nothing
    /// comes back (the audit op is still written).
    ///
    /// # Errors
    /// [`CellError::Invalid`] for an unknown or already-reverted decision;
    /// [`CellError::Conflict`] over later operations; [`CellError::Db`] on
    /// SQL failures.
    pub fn revert_decision(
        &self,
        decision_op: &Ulid,
        reason: &str,
        actor: &str,
    ) -> Result<RevertOutcome, CellError> {
        // BEFORE the locks: now_at takes the inner mutex itself (the same
        // pattern as decide — a non-reentrant mutex under a held guard is a
        // self-deadlock)
        let decided_at = self.now_at()?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| CellError::Db("write lock poisoned".into()))?;
        let mut inner = self.lock()?;
        // v0.7.0 (tappa 3): the projection follows the registry first
        let segnaposto = super::follow_grants_locked(&mut inner)?;
        match classify_revert(&inner.conn, decision_op, &[])? {
            Classified::Purged { note } => {
                let payload = serde_json::json!({
                    "decision": decision_op.to_string(),
                    "reason": reason,
                    "decided_at": decided_at.to_db_string(),
                    "purged": true,
                });
                super::execute_op(
                    &mut inner,
                    OpKind::RevertDecision,
                    Some(note),
                    actor,
                    payload,
                    segnaposto,
                )?;
                Ok(RevertOutcome::Purged {
                    decision: *decision_op,
                })
            }
            Classified::AlreadyReverted => Err(CellError::Invalid(format!(
                "decision {decision_op} was already reverted"
            ))),
            Classified::NoEffect { .. } => Err(CellError::Invalid(format!(
                "decision {decision_op} lost the total order: it never took effect, \
                 there is nothing to cancel"
            ))),
            Classified::Conflict(what) => Err(CellError::Conflict(what)),
            Classified::Revertable {
                note,
                restore_target,
            } => {
                let payload = serde_json::json!({
                    "decision": decision_op.to_string(),
                    "reason": reason,
                    "decided_at": decided_at.to_db_string(),
                    "restore_target": restore_target,
                    "purged": false,
                });
                super::execute_op(
                    &mut inner,
                    OpKind::RevertDecision,
                    Some(note),
                    actor,
                    payload,
                    segnaposto,
                )?;
                Ok(RevertOutcome::Reverted {
                    decision: *decision_op,
                    proposal: note,
                })
            }
        }
    }

    /// Cancel many decisions at once — the bulk undo of one reviewer (actor
    /// or prefix, e.g. `reviewer:x`), optionally bounded by decision dates.
    /// With `dry_run` nothing is written: the report says what WOULD happen.
    /// Every decision is judged on its own — a conflict or a purge stops
    /// THAT revert, not the run. Newest first (v0.6.18): a correction goes
    /// before the note it stands on.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn revert_decisions(
        &self,
        filter: &RevertFilter,
        dry_run: bool,
    ) -> Result<RevertReport, CellError> {
        let since = bound(&filter.since);
        let until = bound(&filter.until);
        // The scan runs over the OPS, not the registry: a purge that took a
        // decision's rows away does not take its op row, and those decisions
        // are exactly the `purged` the report must count. The date of a
        // redacted decision falls back to its HLC (the envelope survives).
        // v0.6.18 (F2): the proposer rides along — the proposals table, and
        // for a decision whose proposal the purge took (its queue row went
        // with it) the propose op's envelope, which the censor keeps with
        // its actor — so `proposer` selects on WHO PROPOSED and the purged
        // decisions keep counting among the `purged`.
        let candidates: Vec<(String, String, Option<String>, Option<String>)> = {
            let inner = self.lock()?;
            let mut stmt = inner.conn.prepare(
                "SELECT o.op_id, o.actor, p.body,
                        COALESCE(pr.proposer, (SELECT po.actor FROM ops po
                                               WHERE po.kind = 'propose' AND po.note_id = o.note_id
                                               LIMIT 1))
                 FROM ops o
                 LEFT JOIN op_payloads p ON p.op_id = o.op_id
                 LEFT JOIN proposals pr ON pr.note_id = o.note_id
                 WHERE o.kind = 'decide' ORDER BY o.seq DESC",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .flatten()
                .collect()
        };
        // v0.6.18: NEWEST FIRST — a correction is undone before the note
        // it stands on, so a run that selects both undoes both; `undone`
        // carries the proposals this run reverts (or would), so the dry
        // run classifies exactly like the real one
        let mut report = RevertReport::default();
        let mut undone: Vec<Ulid> = Vec::new();
        for (op_id, actor, body, proposer) in candidates {
            if let Some(by) = &filter.by
                && !actor.starts_with(by.as_str())
            {
                continue;
            }
            if let Some(want) = &filter.proposer
                && !proposer
                    .as_deref()
                    .is_some_and(|p| p.starts_with(want.as_str()))
            {
                continue;
            }
            let decided_at: Option<String> = body
                .as_deref()
                .and_then(|b| serde_json::from_str::<Value>(b).ok())
                .and_then(|v| {
                    v.get("decided_at")
                        .and_then(Value::as_str)
                        .map(String::from)
                });
            if !row_in_range(&decided_at, &since, &until) {
                continue;
            }
            let Ok(op) = Ulid::from_string(&op_id) else {
                continue;
            };
            let classified = {
                let inner = self.lock()?;
                classify_revert(&inner.conn, &op, &undone)?
            };
            match classified {
                Classified::Purged { .. } => report.purged += 1,
                Classified::AlreadyReverted | Classified::NoEffect { .. } => {}
                Classified::Conflict(what) => {
                    report.conflicts.push(format!("decision {op_id}: {what}"))
                }
                Classified::Revertable { note, .. } => {
                    report.reverted += 1;
                    undone.push(note);
                    if !dry_run {
                        // re-classified inside, under the write lock: between
                        // the two looks nothing changed (this thread owns the
                        // loop), and the single-decision path IS the check
                        self.revert_decision(&op, "bulk revert", "user@bulk-revert")?;
                    }
                }
            }
        }
        Ok(report)
    }

    /// v0.7.0.2: why the automatic review of a proposal failed when it was
    /// made — the error its propose op carries (`reviewer \`x\` is not
    /// configured`, a timeout, an unreadable answer). `None`: no error was
    /// recorded. Read from the op, not from the queue row: the row is
    /// derived state, and its shape is the sync's.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn review_error(&self, id: &Ulid) -> Result<Option<String>, CellError> {
        let inner = self.lock()?;
        let body: Option<String> = inner
            .conn
            .query_row(
                "SELECT p.body FROM ops o
                 JOIN op_objects oo ON oo.op_id = o.op_id
                 JOIN op_payloads p ON p.op_id = o.op_id
                 WHERE o.kind = 'propose' AND oo.object = ?1
                 ORDER BY o.hlc DESC, o.op_id DESC LIMIT 1",
                [format!("note:{id}")],
                |r| r.get(0),
            )
            .optional()?;
        Ok(body
            .and_then(|b| serde_json::from_str::<Value>(&b).ok())
            .and_then(|v| v.get("review_error")?.as_str().map(str::to_string)))
    }

    /// Retry the FAILED automatic reviews (`engramma proposals review`):
    /// only proposals that are pending AND marked `auto_failed` — never the
    /// ones the reviewer deliberately passed to the human. A retry that
    /// decides, decides with the current policy and the current reviewer
    /// (`reviewer:<name>`); one that fails again simply stays marked.
    /// Returns how many were decided.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures; [`CellError::Invalid`] when the
    /// policy refuses (it must be `write: auto` to retry).
    pub fn review_failed(&self, ctx: &ProposeContext<'_>) -> Result<usize, CellError> {
        let policy = self.policy_of()?;
        if policy.write != super::policy::WritePolicy::Auto {
            return Err(CellError::Invalid(
                "the retry wants the policy `write: auto`".into(),
            ));
        }
        let failed: Vec<Ulid> = self
            .proposals(&ProposalsFilter {
                state: Some(ProposalState::Pending),
                ..Default::default()
            })?
            .into_iter()
            .filter(|p| p.auto_failed)
            .map(|p| p.id)
            .collect();
        let mut decided = 0;
        for id in failed {
            // the same path a fresh propose walks, minus the new note: the
            // reviewer sees the stored proposal
            let row = self
                .proposals(&ProposalsFilter::default())?
                .into_iter()
                .find(|p| p.id == id)
                .ok_or_else(|| CellError::Db("the queue row vanished".into()))?;
            let target_note = match row.mode {
                ProposalMode::Supersede(t) => Some(self.get(&t)?),
                ProposalMode::New => None,
            };
            let reviewer_name = policy.reviewer.clone().unwrap_or_default();
            let actor = format!("reviewer:{reviewer_name}");
            let Some(def) = ctx.reviewers.and_then(|rs| rs.get(&reviewer_name)) else {
                continue; // still not configured: stays failed, the CLI says so
            };
            if self.recent_auto_decisions(&actor)? >= u64::from(policy.max_auto_per_hour) {
                break; // the breaker holds on retries too
            }
            let neighbours: Vec<crate::search::VecCand> = match ctx.embedder {
                Some(e) => {
                    let text = crate::embed::note_embedding_text(
                        row.note.title.as_deref(),
                        &row.note.body,
                    );
                    e.embed(&[&text], crate::embed::TextKind::Query)
                        .ok()
                        .and_then(|vs| vs.into_iter().next())
                        .and_then(|v| self.semantic_neighbours(&v, e.model_id()).ok())
                        .unwrap_or_default()
                }
                None => Vec::new(),
            };
            let request = crate::review::ReviewRequest {
                cell: self
                    .meta()
                    .ok()
                    .and_then(|m| m.get("cell_name").cloned())
                    .unwrap_or_default(),
                proposal: serde_json::json!({
                    "text": row.note.body,
                    "title": row.note.title,
                    "kind": row.note.note_type.as_str(),
                    "tags": row.note.tags,
                    "confidence": row.note.confidence.as_str(),
                    "mode": match row.mode {
                        ProposalMode::New => "new",
                        ProposalMode::Supersede(_) => "supersede",
                    },
                    "reason": row.reason,
                }),
                target_text: target_note
                    .as_ref()
                    .map(|t| crate::embed::note_embedding_text(t.title.as_deref(), &t.body)),
                similar: neighbours
                    .iter()
                    .map(|c| {
                        (
                            c.id.clone(),
                            crate::embed::note_embedding_text(
                                c.note.title.as_deref(),
                                &c.note.body,
                            ),
                        )
                    })
                    .collect(),
                policy: policy.summary(),
            };
            let meta = ReviewMeta {
                reviewer: reviewer_name,
                model: def.model_name(),
                prompt_hash: crate::review::prompt_hash(),
                confidence: 0.0,
            };
            match def.review(&request) {
                crate::review::ReviewVerdict::Accept { reason, confidence } => {
                    if confidence >= policy.min_confidence
                        && machine_may_decide(&policy, &row.note, target_note.as_ref(), true)
                    {
                        let meta = ReviewMeta { confidence, ..meta };
                        // the breaker re-read and the write are one section
                        // here too: a retry must not slip past the cap
                        if self.decide_under_breaker(
                            &id,
                            true,
                            &reason,
                            meta,
                            policy.max_auto_per_hour,
                        )? {
                            decided += 1;
                        } else {
                            break;
                        }
                    }
                }
                crate::review::ReviewVerdict::Reject { reason, confidence } => {
                    if confidence >= policy.min_confidence
                        && machine_may_decide(&policy, &row.note, target_note.as_ref(), false)
                    {
                        let meta = ReviewMeta { confidence, ..meta };
                        if self.decide_under_breaker(
                            &id,
                            false,
                            &reason,
                            meta,
                            policy.max_auto_per_hour,
                        )? {
                            decided += 1;
                        } else {
                            break;
                        }
                    }
                }
                crate::review::ReviewVerdict::Escalate { .. }
                | crate::review::ReviewVerdict::Failed { .. } => {}
            }
        }
        Ok(decided)
    }

    /// Set the cell's policy. The op and the schema arrived with P1; the
    /// SEMANTICS (who may propose, who reviews, the breaker) are P2 — this
    /// is the writing surface P2 builds on, so the history says who allowed
    /// what, and when. `policy` is the whole document: it replaces the
    /// previous one.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn set_policy(&self, policy: Value, actor: &str) -> Result<(), CellError> {
        self.execute(OpKind::SetPolicy, None, actor, policy)
    }

    /// The current policy document, when a `set_policy` op ever ran (P2
    /// defines the fields; `None` means the defaults).
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failures.
    pub fn policy(&self) -> Result<Option<Value>, CellError> {
        let inner = self.lock()?;
        let s: Option<String> = inner
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'policy'", [], |r| {
                r.get(0)
            })
            .optional()?;
        s.map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(|e| CellError::Db(format!("bad policy: {e}")))
    }
}

/// The note that carries the fact now: the end of the STANDING supersede
/// chain from `id` (the `supersedes` rows are the standing ones — a revert
/// or a purge takes its rows away), whatever the members' states. `None`
/// when nothing corrected `id`. v0.6.18: it used to walk only through
/// ACTIVE members, and named the closed note itself when a middle link
/// was closed in turn.
fn current_head_of(conn: &rusqlite::Connection, id: &Ulid) -> Result<Option<Ulid>, CellError> {
    let mut current = *id;
    for _ in 0..256 {
        // a chain longer than this is not a chain, it is a loop: the log
        // cannot hold one (the closing always names an OLDER note)
        let next: Option<String> = conn
            .query_row(
                "SELECT new_id FROM supersedes WHERE old_id = ?1 AND new_id != ?1
                 ORDER BY new_id DESC LIMIT 1",
                [current.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(u) = next.and_then(|n| Ulid::from_string(&n).ok()) else {
            break;
        };
        if u == *id {
            break;
        }
        current = u;
    }
    Ok((current != *id).then_some(current))
}

/// v0.6.18: an accept over a QUARANTINED target is admitted (an imported
/// note waiting for review can be corrected) — but not when the target is
/// a proposal still in the queue (it is not the current version: decide
/// it first), nor when a standing correction already closed it (the
/// sibling of F3, through the door the quarantine left open). Both refuse
/// with [`CellError::StaleTarget`], naming the note that carries the fact.
fn stale_quarantined_target(
    conn: &rusqlite::Connection,
    proposal: &Ulid,
    target: &Ulid,
) -> Result<(), CellError> {
    let corrector: Option<String> = conn
        .query_row(
            "SELECT new_id FROM supersedes WHERE old_id = ?1 AND new_id != ?2
             ORDER BY new_id DESC LIMIT 1",
            rusqlite::params![target.to_string(), proposal.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    if corrector.is_some() {
        let head = current_head_of(conn, target)?.unwrap_or(*target);
        return Err(CellError::StaleTarget {
            target: target.to_string(),
            closed_by: head.to_string(),
        });
    }
    if let Some((_, own_target, state)) = super::ops::proposal_meta(conn, target)?
        && ProposalState::parse(&state)?.in_queue()
    {
        // the fact is carried by what the queued proposal would correct
        let carrier = match own_target {
            Some(t) => current_head_of(conn, &t)?.unwrap_or(t),
            None => *target,
        };
        return Err(CellError::StaleTarget {
            target: target.to_string(),
            closed_by: carrier.to_string(),
        });
    }
    Ok(())
}

/// What a revert would find on the ground, read without writing anything.
#[derive(Debug)]
enum Classified {
    /// The revert can go: the proposal returns to the queue; `restore_target`
    /// is the recorded pre-decision state of the target, when any.
    Revertable {
        note: Ulid,
        restore_target: Option<Value>,
    },
    /// Cancelled already: nothing to do.
    AlreadyReverted,
    /// v0.6.24: the decision lost the total order and never took effect —
    /// a cancel of it has nothing to cancel.
    NoEffect { note: Ulid },
    /// Later operations stand in the way (the message names them).
    Conflict(String),
    /// The content was purged: cancelled in the log, nothing comes back.
    Purged { note: Ulid },
}

fn classify_revert(
    conn: &rusqlite::Connection,
    decision_op: &Ulid,
    assume_reverted: &[Ulid],
) -> Result<Classified, CellError> {
    // the decision op itself: its place in the total order, its note, and
    // (when it survives) its body
    let row: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT o.hlc, o.note_id, p.body FROM ops o
             LEFT JOIN op_payloads p ON p.op_id = o.op_id
             WHERE o.op_id = ?1 AND o.kind = 'decide'",
            [decision_op.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((decision_hlc, note_id, body)) = row else {
        return Err(CellError::Invalid(format!(
            "{decision_op} is not a decision"
        )));
    };
    let note = note_id
        .and_then(|s| Ulid::from_string(&s).ok())
        .ok_or_else(|| CellError::Db("decision without note".into()))?;
    let body: Option<Value> = body
        .map(|b| serde_json::from_str(&b))
        .transpose()
        .map_err(|e| CellError::Db(format!("bad decide payload: {e}")))?;
    let mut target: Option<Ulid> = body
        .as_ref()
        .and_then(|b| b.get("target"))
        .and_then(Value::as_str)
        .and_then(|s| Ulid::from_string(s).ok());
    // v0.6.24: the payload gone (a compaction forgot it) — the INDEX still
    // names the target: a `decide` that accepted a correction indexes both
    // objects, and the ids outlive any redaction. The cancel names it.
    if target.is_none() {
        let named: Option<String> = conn
            .query_row(
                "SELECT object FROM op_objects
                 WHERE op_id = ?1 AND object LIKE 'note:%' AND object != ?2",
                rusqlite::params![decision_op.to_string(), format!("note:{note}")],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        target = named
            .as_deref()
            .and_then(|o| o.strip_prefix("note:"))
            .and_then(|t| Ulid::from_string(t).ok());
    }

    // the registry row: absent means a purge already took this decision
    let reverted_by: Option<Option<String>> = conn
        .query_row(
            "SELECT reverted_by FROM decisions WHERE op_id = ?1",
            [decision_op.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    // everything that touched the note or the target after the decision.
    // v0.6.24: AFTER in the TOTAL order `(hlc, op_id)`, never after the seq
    // of arrival. The seq is this device's own: on the device that wrote
    // the cancel of the target's own accept BEFORE receiving the decision
    // it stands next to, that cancel had the lower seq and the higher
    // hlc — and this guard answered `Revertable` there and `Conflict` on
    // the device that wrote the decision, over the same set (REPORT
    // v0.6.24). The guard is a LOCAL precondition — it can only ask what
    // the writer holds — but what it holds, it reads in the order the
    // replay will apply. The right state is the replay's anyway (the
    // annulled closing is dominated: `ops::apply_decide`).
    // And what had no effect is not work done after the decision: it
    // stands aside (v0.6.23: «nulla che non ha avuto effetto si mette in
    // mezzo»). A cancel that took no effect — the registry marks exactly
    // the ones that did (`reverted_by`: a cancel of a decision that lost
    // the total order marks nothing, v0.6.24); and a decision that lost
    // the total order («decisione superata»: a row of the registry that
    // never ruled the queue, and was never cancelled) — both used to
    // make the decision that WON impossible to annul on a device that
    // held them. Records, not obstacles.
    let mut later: Vec<(i64, String, String, Option<String>)> = {
        let mut stmt = conn.prepare(
            "SELECT o.seq, o.kind, o.actor, o.note_id FROM ops o
             WHERE (o.hlc > ?4 OR (o.hlc = ?4 AND o.op_id > ?5))
               AND (o.note_id = ?2 OR o.note_id = ?3)
               AND NOT (o.kind = 'revert_decision'
                        AND NOT EXISTS (SELECT 1 FROM decisions d
                                        WHERE d.reverted_by = o.op_id))
               AND NOT (o.kind = 'decide'
                        AND o.op_id NOT IN (SELECT decision_op FROM proposals
                                            WHERE decision_op IS NOT NULL)
                        AND NOT EXISTS (SELECT 1 FROM decisions d
                                        WHERE d.op_id = o.op_id
                                          AND d.reverted_by IS NOT NULL))
             ORDER BY o.hlc, o.op_id",
        )?;
        stmt.query_map(
            rusqlite::params![
                note.to_string(),
                note.to_string(),
                target.map(|t| t.to_string()).unwrap_or_default(),
                decision_hlc,
                decision_op.to_string()
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?
        .flatten()
        .collect()
    };
    // v0.6.23: NOTHING THAT HAD NO EFFECT STANDS IN THE WAY of annulling
    // a refusal. While THIS reject stood — the queue names it, and nothing
    // annulled it — every write that asked the lapide of the PROPOSAL was
    // held (a put, a patch, a status: `material::tombstone_rule`), and a
    // `delete_note` over its bin changed nothing (the proposal was in the
    // bin already). None of them is work done after the decision: the
    // revert goes. What moved the proposal (a `restore`) and everything on
    // the target still block, as ever. Without this, a refused proposal
    // with a held word in its log — every engine up to the v0.6.22 wrote
    // them, and answered Ok — could neither be written (`PROPOSAL_REJECTED`)
    // nor annulled (`Conflict`): no way back at all.
    let this_refusal_stands: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM proposals p
                       JOIN decisions d ON d.op_id = p.decision_op
                       WHERE p.note_id = ?1 AND p.state = 'rejected'
                         AND d.op_id = ?2 AND d.reverted_by IS NULL)",
        rusqlite::params![note.to_string(), decision_op.to_string()],
        |r| r.get(0),
    )?;
    if this_refusal_stands {
        let note_s = note.to_string();
        later.retain(|(_, kind, _, on)| {
            on.as_deref() != Some(note_s.as_str())
                || !matches!(
                    kind.as_str(),
                    "put_note" | "patch_note" | "set_status" | "delete_note"
                )
        });
    }
    let purged = reverted_by.is_none()
        || later.iter().any(|(_, kind, _, _)| kind == "purge")
        || !super::ops::note_exists(conn, &note)?;
    if purged {
        return Ok(Classified::Purged { note });
    }
    if matches!(reverted_by, Some(Some(_))) {
        return Ok(Classified::AlreadyReverted);
    }
    // v0.6.24: a decision that LOST the total order never ruled the queue
    // — two devices decided the same proposal, the first in the total
    // order took effect, the other stayed in the registry as «decisione
    // superata». A cancel of an operation without effect is without
    // effect: it used to send the proposal back to the queue while the
    // decision that won still stood, not annulled, in the registry. The
    // queue names the one that rules: `decision_op`.
    if reverted_by == Some(None) {
        let ruling: Option<String> = conn
            .query_row(
                "SELECT decision_op FROM proposals WHERE note_id = ?1",
                [note.to_string()],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if ruling.as_deref() != Some(decision_op.to_string().as_str()) {
            return Ok(Classified::NoEffect { note });
        }
    }
    // v0.6.18: the corrections that STAND on the note — the rule of git, a
    // commit another one stands on is not reverted before that one. The
    // decide that closed the note is filed under its corrector's id, so
    // the scan above cannot see it; the standing `supersedes` rows can (a
    // revert or a purge takes its rows away). `assume_reverted` are the
    // correctors a bulk run undoes first: its dry run must say what the
    // real run does.
    let correctors: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT new_id FROM supersedes WHERE old_id = ?1 AND new_id != ?1 ORDER BY new_id",
        )?;
        stmt.query_map([note.to_string()], |r| r.get::<_, String>(0))?
            .flatten()
            .filter(|n| Ulid::from_string(n).map_or(true, |u| !assume_reverted.contains(&u)))
            .collect()
    };
    if !correctors.is_empty() {
        return Ok(Classified::Conflict(format!(
            "{} corrects this note: revert that correction first",
            correctors.join(", ")
        )));
    }
    let blockers: Vec<String> = later
        .iter()
        .map(|(s, kind, by, _)| format!("seq {s} `{kind}` by {by}"))
        .collect();
    if !blockers.is_empty() {
        return Ok(Classified::Conflict(format!(
            "the proposal (or its target) has later operations: {}; \
             the revert would land over them",
            blockers.join(", ")
        )));
    }
    // what the decision's own payload recorded: the target's state before it
    // closed — the only honest way to reopen it. Without the payload (a
    // compaction forgot it) the revert is refused rather than guessed.
    // v0.6.19: only an ACCEPT closed the target, so only its revert reopens
    // it. A reject never touched the target: restoring its photo would put
    // back a state that later operations (a purge of the closer, filed
    // under another note) already changed — a quarantined note left the
    // quarantine with no decision. Old reverts replay as they were written.
    let accepted = body
        .as_ref()
        .and_then(|b| b.get("decision"))
        .and_then(Value::as_str)
        == Some("accept")
        // v0.6.24: with the payload gone, the registry says what it was
        || (body.is_none()
            && conn
                .query_row(
                    "SELECT decision FROM decisions WHERE op_id = ?1",
                    [decision_op.to_string()],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .is_some_and(|d| d == "accept"));
    // v0.6.24: the cancel writes no state on the target — its own
    // operations decide it (`ops::reopen_target`) — so the photograph
    // (`target_before`) is a trace: when the compaction took it, the
    // cancel still NAMES the target, and the target replays. It used to
    // be refused («cannot be reopened exactly; supersede again instead»):
    // a cancel that reached the target only while its decision's payload
    // survived, and left the corrected note closed for ever once the cut
    // had taken it.
    let restore_target: Option<Value> = match target {
        Some(t) if accepted => Some(
            body.as_ref()
                .and_then(|b| b.get("target_before"))
                .filter(|v| !v.is_null())
                .cloned()
                .unwrap_or_else(|| serde_json::json!({ "id": t.to_string() })),
        ),
        _ => None,
    };
    Ok(Classified::Revertable {
        note,
        restore_target,
    })
}
