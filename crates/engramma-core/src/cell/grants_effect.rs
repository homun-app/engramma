// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 3, DESIGN § 8.7): **the judgment at arrival and in the
//! replay.**
//!
//! The judgment at creation (tappa 2) REFUSES an operation the actor may
//! not write — nothing exists, the caller reads the words. At the arrival
//! the rule of the v0.6.22 holds instead: no operation is refused for its
//! state. An operation of an agent is judged by the concessions **in force
//! at its HLC**, read from the set of the acts the cell holds:
//!
//! - a write that makes a note (`put_note`, `supersede`) not covered by
//!   `scrivi` but covered by `proponi` derives as a **proposal in
//!   quarantine**, with the machine that already exists — the note is born
//!   quarantined and its queue row says why (`concessione assente o
//!   revocata`); it leaves the queue only by a decision (M3);
//! - every other operation not granted is **without effect** — the text
//!   stays in the log, the state never shows it.
//!
//! It is so that a revoca reaches the device that stayed offline: the
//! operations the tool wrote after the revoca in the total order lose their
//! effect when the revoca arrives, on every copy, the one that wrote them
//! included.
//!
//! **The projection.** The state of a cell is a function of the set of its
//! operations AND of the set of the acts that touch it. The cell keeps a
//! projection of those acts (`grant_acts`, the rows of the registry whose
//! cell is every cell or this one, and the `collega` of the tools; the era
//! in `meta.grants_era`; in `meta.grants_set` the fingerprint of the set the
//! state was derived under — written LAST, like `derived_rules`). The
//! derivation reads the projection, never a handle: it is the same function
//! on every copy and in every replay (`verify`, `rematerialize_for_test`),
//! whatever process holds the cell. When the judge sees a newer set, the
//! cell writes the new acts, re-derives the objects of the principals the
//! new acts name ([`Cell::follow_grants`]), and writes the fingerprint last;
//! the subjects still owed sit in `meta.grants_owed` (local bookkeeping, out
//! of every comparison) until the walk is over — an interruption resumes
//! where it was.
//!
//! The acts are read once per fingerprint: the index (the derived `Set`) is
//! cached by fingerprint in the process, and a fingerprint is a function of
//! the set alone, so two cells holding the same acts share one index.
//!
//! The reading of the tracts here ([`grants::Set::permits`]) is held equal
//! to Cedar by the property `the_cache_equals_cedar`: the judge at creation
//! speaks through Cedar, the derivation through the tracts, and the two
//! never disagree.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::{Connection, OptionalExtension};
use serde_json::json;
use ulid::Ulid;

use super::conflicts::{ActorClass, classify_actor};
use super::ops::{Op, OpKind};
use super::policy::{Policy as CellPolicy, WritePolicy};
use crate::error::CellError;
use crate::grants::registry::decode_act;
use crate::grants::{self, Act, ActBody, Action, Set, derive};
use crate::hlc::Hlc;

/// The projection's table: the acts that touch the cell, as they travel
/// (each row carries the signature it was born with). It is created the
/// day the cell gets its projection — never at the migration, so that the
/// audit of a cell an older engine wrote changes no byte (`catch_up.rs`).
/// An older engine ignores it; the rules version (`DERIVED_RULES`, the
/// ALPN) refuses the exchange with it.
pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS grant_acts (
    id         TEXT PRIMARY KEY,
    hlc        TEXT NOT NULL,
    body_json  TEXT NOT NULL,
    by_device  TEXT NOT NULL,
    sig        TEXT NOT NULL);";

/// `meta.grants_set`: the fingerprint of the acts the state was derived
/// under — written LAST, when the walk of the owed objects is over.
pub(crate) const SET_KEY: &str = "grants_set";
/// `meta.grants_era`: the first act of the registry — below it nothing is
/// judged.
pub(crate) const ERA_KEY: &str = "grants_era";
/// `meta.grants_cell`: the name the projection was taken for (the grants
/// name a cell by its file's stem; a file renamed re-projects itself).
pub(crate) const CELL_KEY: &str = "grants_cell";
/// `meta.grants_owed`: the subjects whose objects still owe the
/// re-derivation (local bookkeeping, never in a comparison of state).
pub(crate) const OWED_KEY: &str = "grants_owed";

/// The meta keys the RECONSTRUCTION needs: the replay judges under them
/// (`verify` and the oracle carry them into the rebuild). They are local
/// bookkeeping for the rest — under which set of acts THIS file's state
/// was last derived — and stay out of every comparison of state, like
/// `derived_rules`.
pub(crate) const STATE_KEYS: [&str; 3] = [SET_KEY, ERA_KEY, CELL_KEY];
/// The verdicts of the computer a memory came from (`Cell::copy_to`), when
/// they were not «as written». An import leaves the acts of that computer
/// behind, and its operations keep the effect those acts gave them: the
/// grants of the new root speak only of what is written from there on.
/// Born with the copy, like [`TABLE`]: a cell that never travelled has none.
const CARRIED_TABLE: &str = "CREATE TABLE IF NOT EXISTS carried_effects (
    op_id   TEXT PRIMARY KEY,
    effect  TEXT NOT NULL);";
/// `meta.carried_until`: the instant of the last operation that travelled.
/// At or below it nothing is judged here. Local bookkeeping, like
/// `grants_set`: out of every comparison of state.
pub(crate) const CARRIED_KEY: &str = "carried_until";
const SET_SQL: &str = "SELECT value FROM meta WHERE key = 'grants_set'";
const ERA_SQL: &str = "SELECT value FROM meta WHERE key = 'grants_era'";
const CELL_SQL: &str = "SELECT value FROM meta WHERE key = 'grants_cell'";
const OWED_SQL: &str = "SELECT value FROM meta WHERE key = 'grants_owed'";
/// v0.7.0 (the fine fase): the two rows every local write reads, in ONE
/// question — the fingerprint the state was derived under and the subjects
/// still owed. Nothing else is read when the set did not move, which is
/// every write of every day.
const MARKS_SQL: &str = "SELECT key, value FROM meta WHERE key IN ('grants_set', 'grants_owed')";
/// The queue line of a write that landed as a proposal: the words of the
/// DESIGN, on a surface that speaks English.
pub(crate) const NOT_GRANTED_WORDS: &str =
    "concession absent or revoked: the write was not granted at its instant, and waits here";

/// What the grants make of an operation that arrives, or replays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// The operation lands as it was written.
    AsWritten,
    /// A write the actor could not land but could propose: it lands as a
    /// proposal in quarantine.
    AsProposal,
    /// Without effect — the text stays in the log.
    Held,
}

/// The acts the cell holds, derived: what the derivation judges with.
pub(crate) struct Index {
    /// The state of the grants, from the touching acts.
    pub set: Set,
    /// The era: an operation before it derives as it always did.
    pub era_ms: u64,
    /// The cell's name as the grants know it.
    pub cell: String,
}

type Cache = HashMap<String, Arc<Index>>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The most indexes a process keeps: a fingerprint names one set of acts,
/// and the root of a test binary may change it a thousand times.
const CACHE_CAP: usize = 32;

/// The projection of this cell, when it holds one: `None` when the cell was
/// never opened under a judge (the cells before the v0.7.0, the tests, the
/// benches) — nothing is judged there, as it always was.
pub(crate) fn load(conn: &Connection) -> Result<Option<Arc<Index>>, CellError> {
    let fingerprint: Option<String> = conn
        .prepare_cached(SET_SQL)?
        .query_row([], |r| r.get(0))
        .optional()?;
    let Some(fingerprint) = fingerprint else {
        return Ok(None);
    };
    if let Some(index) = cached(&fingerprint) {
        return Ok(Some(index));
    }
    let acts = acts_of(conn)?;
    let (cell, era) = cell_and_era_of(conn)?;
    let index = Arc::new(Index {
        set: derive(&acts),
        era_ms: era.unwrap_or(0),
        cell: cell.unwrap_or_default(),
    });
    if let Ok(mut c) = cache().lock() {
        if c.len() >= CACHE_CAP {
            c.clear();
        }
        c.insert(fingerprint, Arc::clone(&index));
    }
    Ok(Some(index))
}

fn cached(fingerprint: &str) -> Option<Arc<Index>> {
    cache().lock().ok()?.get(fingerprint).cloned()
}

/// The name and the era the projection was taken for.
fn cell_and_era_of(conn: &Connection) -> Result<(Option<String>, Option<u64>), CellError> {
    let cell: Option<String> = conn
        .prepare_cached(CELL_SQL)?
        .query_row([], |r| r.get(0))
        .optional()?;
    let era: Option<u64> = conn
        .prepare_cached(ERA_SQL)?
        .query_row([], |r| r.get::<_, Option<String>>(0))
        .optional()?
        .flatten()
        .and_then(|s| s.parse().ok());
    Ok((cell, era))
}

/// v0.7.0: the rows of the projection against the fingerprint the cell was
/// derived under. The acts are signed and the fingerprint covers every
/// field: rows that changed under it are a tampered projection, and the
/// audit names it instead of replaying under acts nobody signed.
pub(crate) fn tampering(conn: &Connection) -> Result<Option<String>, CellError> {
    let Some(recorded) = fingerprint_of(conn)? else {
        return Ok(None);
    };
    let acts = acts_of(conn)?;
    let (cell, era) = cell_and_era_of(conn)?;
    let computed = grants::Projection::fingerprint(cell.as_deref().unwrap_or_default(), era, &acts);
    Ok((computed != recorded).then(|| {
        "the projection of the grants does not match its fingerprint: the acts the cell \
         holds are not the ones its state was derived under"
            .to_string()
    }))
}

/// The acts the cell holds.
pub(crate) fn acts_of(conn: &Connection) -> Result<Vec<Act>, CellError> {
    let mut stmt = conn
        .prepare_cached("SELECT id, hlc, body_json, by_device, sig FROM grant_acts ORDER BY id")?;
    let rows = stmt.query_map([], |r| {
        Ok(json!({
            "id": r.get::<_, String>(0)?,
            "hlc": r.get::<_, String>(1)?,
            "body": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(2)?)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e)))?,
            "by": r.get::<_, String>(3)?,
            "sig": r.get::<_, String>(4)?,
        }))
    })?;
    let mut acts = Vec::new();
    for row in rows {
        let row = row?;
        acts.push(
            decode_act(&row)
                .map_err(|e| CellError::Db(format!("the projection of the grants: {e}")))?,
        );
    }
    Ok(acts)
}

/// The instant the memory travelled at, when it did.
pub(crate) fn carried_until(conn: &Connection) -> Result<Option<Hlc>, CellError> {
    let value: Option<String> = conn
        .prepare_cached("SELECT value FROM meta WHERE key = 'carried_until'")?
        .query_row([], |r| r.get(0))
        .optional()?;
    value
        .map(|v| Hlc::parse(&v).map_err(|e| CellError::Db(format!("meta.carried_until: {e}"))))
        .transpose()
}

/// What an operation that travelled with the memory is worth: the verdict
/// it left with. `None`: it was written here, and is judged here.
fn carried_effect(conn: &Connection, hlc: &Hlc, op_id: &str) -> Result<Option<Effect>, CellError> {
    if carried_until(conn)?.is_none_or(|until| *hlc > until) {
        return Ok(None);
    }
    let effect: Option<String> = conn
        .prepare_cached("SELECT effect FROM carried_effects WHERE op_id = ?1")?
        .query_row([op_id], |r| r.get(0))
        .optional()?;
    Ok(Some(match effect.as_deref() {
        None => Effect::AsWritten,
        Some("proposal") => Effect::AsProposal,
        Some(_) => Effect::Held,
    }))
}

/// Write down what every operation is worth under the acts the cell holds,
/// and let the acts go: the cell is about to leave this computer.
pub(crate) fn carry(tx: &rusqlite::Transaction<'_>) -> Result<(), CellError> {
    tx.execute_batch(CARRIED_TABLE)?;
    let mut until: Option<Hlc> = None;
    let mut effects = Vec::new();
    for op in super::ops::read_ops(tx)? {
        match effect_of(tx, &op)? {
            Effect::AsWritten => {}
            Effect::AsProposal => effects.push((op.op_id.to_string(), "proposal")),
            Effect::Held => effects.push((op.op_id.to_string(), "held")),
        }
        if until.as_ref().is_none_or(|u| op.hlc > *u) {
            until = Some(op.hlc);
        }
    }
    tx.execute("DELETE FROM carried_effects", [])?;
    for (op_id, effect) in effects {
        tx.execute(
            "INSERT INTO carried_effects (op_id, effect) VALUES (?1, ?2)",
            [op_id.as_str(), effect],
        )?;
    }
    if let Some(until) = until {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            [CARRIED_KEY, until.to_string().as_str()],
        )?;
    }
    forget(tx)
}

/// Take the acts of this root, and the marks of their use, out of a copy.
pub(crate) fn forget(tx: &rusqlite::Transaction<'_>) -> Result<(), CellError> {
    tx.execute_batch(
        "DROP TABLE IF EXISTS grant_acts;
         DELETE FROM meta WHERE key IN ('grants_set', 'grants_era', 'grants_cell', 'grants_owed')
             OR key GLOB 'direct:*';",
    )?;
    Ok(())
}

/// The judgment of an operation that arrives or replays.
pub(crate) fn effect_of(conn: &Connection, op: &Op) -> Result<Effect, CellError> {
    // the owner never asks, and an operation before the era is never judged
    if classify_actor(&op.actor) == ActorClass::Human {
        return Ok(Effect::AsWritten);
    }
    if let Some(effect) = carried_effect(conn, &op.hlc, &op.op_id.to_string())? {
        return Ok(effect);
    }
    let Some(index) = load(conn)? else {
        return Ok(Effect::AsWritten);
    };
    let now = op.hlc.physical_ms;
    if now < index.era_ms {
        return Ok(Effect::AsWritten);
    }
    // the engine's hands, each inside its own fence
    if let Some(reviewer) = op.actor.strip_prefix(grants::RESERVED_PREFIXES[1]) {
        let inside = op.kind == OpKind::Decide
            && policy_at(conn, &index, op)?.is_some_and(|p| {
                p.write == WritePolicy::Auto && p.reviewer.as_deref() == Some(reviewer)
            });
        return Ok(if inside {
            Effect::AsWritten
        } else {
            Effect::Held
        });
    }
    if op.actor.starts_with(grants::RESERVED_PREFIXES[0]) {
        // `repair()` writes one form alone: a `put_note` of the content it
        // moves, under a new id — anything else in that name has no effect
        return Ok(
            if op.actor == "engramma:repair" && op.kind == OpKind::PutNote {
                Effect::AsWritten
            } else {
                Effect::Held
            },
        );
    }
    let action = grants::action_of(op.kind);
    if index.set.permits(&op.actor, &index.cell, action, now)
        || super::narrow_action(conn, op)?
            .is_some_and(|a| index.set.permits(&op.actor, &index.cell, a, now))
    {
        return Ok(Effect::AsWritten);
    }
    let proposes = matches!(op.kind, OpKind::PutNote | OpKind::Supersede)
        && index
            .set
            .permits(&op.actor, &index.cell, Action::Proponi, now);
    Ok(if proposes {
        Effect::AsProposal
    } else {
        Effect::Held
    })
}

/// The cell's policy at an instant: the last `set_policy` at or below it
/// in the total order that took effect — the owner's, or one before the era
/// (an agent's never does: no agent holds `gestisci`). `None`: the defaults.
/// A document the cut removed (the compaction, still off) cannot be read:
/// it counts for nothing — said in the DESIGN next to the cut's limits.
fn policy_at(conn: &Connection, index: &Index, op: &Op) -> Result<Option<CellPolicy>, CellError> {
    let mut stmt = conn.prepare_cached(
        "SELECT o.hlc, o.op_id, o.actor, p.body FROM ops o
         LEFT JOIN op_payloads p ON p.op_id = o.op_id
         WHERE o.kind = 'set_policy'
         ORDER BY o.hlc, o.op_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })?;
    let mut found: Option<((crate::hlc::Hlc, String), CellPolicy)> = None;
    for row in rows {
        let (hlc, op_id, actor, body) = row?;
        let Ok(hlc) = crate::hlc::Hlc::parse(&hlc) else {
            continue;
        };
        let key = (hlc.clone(), op_id.clone());
        if key > (op.hlc.clone(), op.op_id.to_string()) {
            continue;
        }
        let an_agents = classify_actor(&actor) == ActorClass::Agent;
        let void = match carried_effect(conn, &hlc, &op_id)? {
            Some(effect) => effect == Effect::Held,
            None => hlc.physical_ms >= index.era_ms,
        };
        if an_agents && void {
            continue;
        }
        let Some(body) = body else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&body) else {
            continue;
        };
        let Ok(policy) = CellPolicy::parse(&value) else {
            continue;
        };
        if found.as_ref().is_none_or(|(k, _)| *k < key) {
            found = Some((key, policy));
        }
    }
    Ok(found.map(|(_, p)| p))
}

// ---------------------------------------------------------------------------
// the projection: written, re-derived, seeded
// ---------------------------------------------------------------------------

/// Does this cell owe the re-derivation of the grants (a walk that was
/// interrupted)? The audit says so instead of a mute red.
pub(crate) fn owes(conn: &Connection) -> Result<bool, CellError> {
    Ok(!owed_of(conn)?.is_empty())
}

/// The fingerprint the cell was derived under, when it holds a projection.
pub(crate) fn fingerprint_of(conn: &Connection) -> Result<Option<String>, CellError> {
    conn.prepare_cached(SET_SQL)?
        .query_row([], |r| r.get(0))
        .optional()
        .map_err(CellError::from)
}

/// v0.7.0 (the fine fase): what [`marks_of`] read — the two rows a local
/// write asks the cell's `meta` in one question.
pub(crate) struct Marks {
    /// `meta.grants_set`: the fingerprint the state was derived under.
    pub fingerprint: Option<String>,
    /// `meta.grants_owed`: the subjects whose objects still owe the walk
    /// of the grants (empty when none does).
    pub owed: BTreeSet<String>,
}

/// v0.7.0 (the fine fase): the fingerprint and the owed subjects, in ONE
/// question — the two reads of every local write when the set did not
/// move ([`fingerprint_of`] and [`owed_of`] apart were two).
pub(crate) fn marks_of(conn: &Connection) -> Result<Marks, CellError> {
    let mut stmt = conn.prepare_cached(MARKS_SQL)?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut marks = Marks {
        fingerprint: None,
        owed: BTreeSet::new(),
    };
    for row in rows {
        let (key, value) = row?;
        match key.as_str() {
            SET_KEY => marks.fingerprint = Some(value),
            OWED_KEY => marks.owed = owed_set(&value),
            _ => {}
        }
    }
    Ok(marks)
}

/// Write the acts of the new projection and say which subjects are owed:
/// the ones the acts ADD name (the table held none of them), with the ones
/// (`owed`) an interrupted walk left owed — read by the caller before, in
/// the same question as the fingerprint. The fingerprint is written with
/// the acts — the walk judges under the new set — and the owed row says,
/// until the walk is over, that the state is not whole yet ([`owes`]).
pub(crate) fn project(
    conn: &mut Connection,
    acts: &[Act],
    era_ms: Option<u64>,
    cell: &str,
    fingerprint: &str,
    mut owed: BTreeSet<String>,
) -> Result<BTreeSet<String>, CellError> {
    // the table is born with the first projection — never at the migration,
    // so that the audit of a cell an older engine wrote changes no byte
    conn.execute_batch(TABLE)?;
    let before: BTreeSet<String> = acts_of(conn)?.into_iter().map(|a| a.id).collect();
    for a in acts.iter().filter(|a| !before.contains(&a.id)) {
        match &a.body {
            ActBody::Collega { tool, .. } => {
                owed.insert(tool.clone());
            }
            _ => {
                if let Some(s) = a.body.subject() {
                    owed.insert(s.to_string());
                }
            }
        }
    }
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute("DELETE FROM grant_acts", [])?;
    for a in acts {
        tx.execute(
            "INSERT INTO grant_acts (id, hlc, body_json, by_device, sig) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                a.id,
                a.hlc.to_string(),
                serde_json::to_string(&a.body).map_err(|e| CellError::Db(e.to_string()))?,
                a.by,
                a.sig
            ],
        )?;
    }
    let era = era_ms.map_or(String::new(), |e| e.to_string());
    for (key, value) in [
        (ERA_KEY, era.as_str()),
        (CELL_KEY, cell),
        (SET_KEY, fingerprint),
    ] {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            rusqlite::params![key, value],
        )?;
    }
    write_owed(&tx, &owed)?;
    tx.commit()?;
    Ok(owed)
}

pub(crate) fn owed_of(conn: &Connection) -> Result<BTreeSet<String>, CellError> {
    let owed: Option<String> = conn
        .prepare_cached(OWED_SQL)?
        .query_row([], |r| r.get(0))
        .optional()?;
    Ok(owed_set(owed.as_deref().unwrap_or("[]")))
}

/// The subjects a row of `meta.grants_owed` names (a JSON list; a row that
/// does not read owes nothing).
fn owed_set(value: &str) -> BTreeSet<String> {
    serde_json::from_str::<Vec<String>>(value)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

fn write_owed(tx: &rusqlite::Transaction<'_>, owed: &BTreeSet<String>) -> Result<(), CellError> {
    let list: Vec<String> = owed.iter().cloned().collect();
    let value = if list.is_empty() {
        "[]".to_string()
    } else {
        serde_json::to_string(&list).map_err(|e| CellError::Db(e.to_string()))?
    };
    tx.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        rusqlite::params![OWED_KEY, value],
    )?;
    Ok(())
}

/// The objects the owed subjects' operations touch, from the era on: the
/// notes, the edges and the policy their operations name.
pub(crate) fn objects_owed(
    conn: &Connection,
    index: &Index,
    owed: &BTreeSet<String>,
) -> Result<Vec<String>, CellError> {
    let actors: Vec<String> = {
        let mut stmt = conn.prepare_cached("SELECT DISTINCT actor FROM ops ORDER BY actor")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let mine = |actor: &str| -> bool {
        if classify_actor(actor) == ActorClass::Human || grants::is_reserved_actor(actor) {
            return false;
        }
        // the owed names are the subjects' wire form: `tool:<id>`, `host:*`,
        // or a host actor's label
        owed.iter().any(|s| {
            if s == grants::HOST_ALL {
                !actor.starts_with(grants::TOOL_PREFIX) && !actor.starts_with(grants::MCP_PREFIX)
            } else if let Some(tool) = s.strip_prefix(grants::TOOL_PREFIX) {
                let tool = format!("{}{tool}", grants::TOOL_PREFIX);
                actor == tool
                    || index
                        .set
                        .bindings
                        .iter()
                        .any(|b| b.actor == actor && b.tool == tool)
            } else {
                actor == s
            }
        })
    };
    let mut objects: BTreeSet<String> = BTreeSet::new();
    for actor in actors.iter().filter(|a| mine(a)) {
        let mut stmt = conn.prepare_cached(
            "SELECT oo.object, o.hlc FROM ops o JOIN op_objects oo ON oo.op_id = o.op_id
             WHERE o.actor = ?1",
        )?;
        let rows = stmt.query_map([actor], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (object, hlc) = row?;
            // an operation before the era is never judged: it owes nothing
            let after_era = crate::hlc::Hlc::parse(&hlc)
                .map(|h| h.physical_ms >= index.era_ms)
                .unwrap_or(false);
            if after_era {
                objects.insert(object);
            }
        }
    }
    Ok(objects.into_iter().collect())
}

/// The walk is over: nobody is owed any more.
pub(crate) fn settled(conn: &mut Connection) -> Result<(), CellError> {
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute("DELETE FROM meta WHERE key = ?1", [OWED_KEY])?;
    tx.commit()?;
    Ok(())
}

/// Copy the projection from one connection to another — the replay of
/// `verify` and of the oracle derive under the acts the live cell holds.
pub(crate) fn seed(from: &Connection, into: &rusqlite::Transaction<'_>) -> Result<(), CellError> {
    if let Some(until) = carried_until(from)? {
        into.execute_batch(CARRIED_TABLE)?;
        into.execute("DELETE FROM carried_effects", [])?;
        let mut stmt = from.prepare("SELECT op_id, effect FROM carried_effects")?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            into.execute(
                "INSERT INTO carried_effects (op_id, effect) VALUES (?1, ?2)",
                [r.get::<_, String>(0)?, r.get::<_, String>(1)?],
            )?;
        }
        into.execute("DELETE FROM meta WHERE key = ?1", [CARRIED_KEY])?;
        into.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)",
            [CARRIED_KEY, until.to_string().as_str()],
        )?;
    }
    // a cell that was never opened under a judge holds no projection — and
    // no table: nothing to carry
    if fingerprint_of(from)?.is_none() {
        return Ok(());
    }
    let acts = acts_of(from)?;
    let mut keys: Vec<(&str, String)> = Vec::new();
    for key in STATE_KEYS {
        let value: Option<String> = from
            .prepare_cached("SELECT value FROM meta WHERE key = ?1")?
            .query_row([key], |r| r.get(0))
            .optional()?;
        if let Some(v) = value {
            keys.push((key, v));
        }
    }
    into.execute_batch(TABLE)?;
    into.execute("DELETE FROM grant_acts", [])?;
    for a in &acts {
        into.execute(
            "INSERT INTO grant_acts (id, hlc, body_json, by_device, sig) VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                a.id,
                a.hlc.to_string(),
                serde_json::to_string(&a.body).map_err(|e| CellError::Db(e.to_string()))?,
                a.by,
                a.sig
            ],
        )?;
    }
    for (key, value) in keys {
        into.execute("DELETE FROM meta WHERE key = ?1", [key])?;
        into.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)",
            rusqlite::params![key, value],
        )?;
    }
    Ok(())
}

/// The queue row of a write that landed as a proposal: the machine that
/// already exists (`apply_propose`), with the line that says why.
pub(crate) fn queue_row_of(
    tx: &rusqlite::Transaction<'_>,
    op: &Op,
    note: &Ulid,
    target: Option<&Ulid>,
) -> Result<(), CellError> {
    let mode = if target.is_some() { "supersede" } else { "new" };
    let ms = op.hlc.physical_ms;
    let proposed_at = crate::format::At(
        time::OffsetDateTime::from_unix_timestamp(i64::try_from(ms / 1000).unwrap_or(0))
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
            .replace_millisecond(u16::try_from(ms % 1000).unwrap_or(0))
            .unwrap_or(time::OffsetDateTime::UNIX_EPOCH),
    )
    .to_db_string();
    tx.execute(
        "INSERT INTO proposals (note_id, mode, target, proposer, client, reason, state,
                                proposed_at, auto_failed)
         VALUES (?1, ?2, ?3, ?4, NULL, ?5, 'pending', ?6, 0)",
        rusqlite::params![
            note.to_string(),
            mode,
            target.map(Ulid::to_string),
            op.actor,
            NOT_GRANTED_WORDS,
            proposed_at
        ],
    )?;
    Ok(())
}
