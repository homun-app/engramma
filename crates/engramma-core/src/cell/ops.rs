// SPDX-License-Identifier: Apache-2.0

//! The change log, version 2: forgettable payloads (DESIGN §4.3, v0.3).
//!
//! `apply(state, op)` reads no clock, no randomness, no I/O: every ID, HLC,
//! timestamp and **salt** is generated when the operation is **created** and
//! travels with it. The chain no longer covers the payload itself but its
//! **salted digest** — the SD-JWT technique (RFC 9901): a naked hash of
//! personal data can still be personal data, a salted one whose salt is
//! destroyed cannot be linked back. The payload body lives in `op_payloads`
//! and can be forgotten (`purge`, compaction) without breaking the chain.
//!
//! ```text
//! payload_digest = blake3(salt ‖ canonical JSON of the body)
//! hash           = blake3(prev_hash ‖ canonical JSON of
//!                         {actor, hlc, kind, note_id, op_id, payload_digest})
//! ```
//!
//! A **redacted** operation (body forgotten) applies as a no-op: only its
//! skeleton row and the HLC tick are replayed. This can only happen for
//! notes later removed by `purge` or under a compaction snapshot; in both
//! cases the live state agrees with the redacted replay, and the spec says
//! exactly that.
//!
//! The v1 rule (`hash = blake3(prev_hash ‖ canonical payload with the
//! envelope inside)`) is kept for the v5 migration, which verifies the old
//! chain before rewriting it.

use rusqlite::{Connection, OptionalExtension, Transaction};
use serde_json::Value;
use ulid::Ulid;

use super::grants_effect::Effect;

use crate::error::CellError;
use crate::format::body;
use crate::format::{Note, Status, Validity};
use crate::text;

/// Operation kinds (one row in `ops` each).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpKind {
    /// Cell creation: writes `cell_id` and `name` into `meta`.
    Init,
    /// Create or fully replace a note.
    PutNote,
    /// Partial update of a note.
    PatchNote,
    /// Change status (never to `active` for `external`, never superseded/deleted).
    SetStatus,
    /// Replace a note with a newer one (closes the old validity).
    Supersede,
    /// Logical delete (tombstone).
    DeleteNote,
    /// Restore a previous version.
    Restore,
    /// Add a manual edge.
    Link,
    /// Remove an edge by id.
    Unlink,
    /// Promote a quarantined note to `active`.
    Confirm,
    /// Right to be forgotten (v0.3): remove the note and everything derived
    /// from it, and forget the payloads of its operations.
    Purge,
    /// v0.5 (P1): an assistant proposes a fact — a note is born in
    /// quarantine, in the proposals queue.
    Propose,
    /// v0.5 (P1): a decision on a proposal (accept, accept with edit,
    /// reject), applied in the same operation that records it.
    Decide,
    /// v0.5 (P1): cancel a decision — the proposal returns to the queue,
    /// the history is never rewritten.
    RevertDecision,
    /// v0.5 (P2): set the cell's policy. Introduced with the schema in P1;
    /// the op belongs to the log so the history says who allowed what, when.
    SetPolicy,
    /// v0.6 (P1.6): a cell becomes shared — the sharing device signs the
    /// Merkle root of the content hashes of every operation written before
    /// the sync era. Those operations carry no signature of their own: an
    /// unsigned operation is accepted only under a valid `adopt`.
    Adopt,
}

impl OpKind {
    /// Every kind, in declaration order (tests count coverage).
    pub const ALL: [OpKind; 16] = [
        OpKind::Init,
        OpKind::PutNote,
        OpKind::PatchNote,
        OpKind::SetStatus,
        OpKind::Supersede,
        OpKind::DeleteNote,
        OpKind::Restore,
        OpKind::Link,
        OpKind::Unlink,
        OpKind::Confirm,
        OpKind::Purge,
        OpKind::Propose,
        OpKind::Decide,
        OpKind::RevertDecision,
        OpKind::SetPolicy,
        OpKind::Adopt,
    ];

    /// Wire name.
    pub fn as_str(&self) -> &'static str {
        match self {
            OpKind::Init => "init",
            OpKind::PutNote => "put_note",
            OpKind::PatchNote => "patch_note",
            OpKind::SetStatus => "set_status",
            OpKind::Supersede => "supersede",
            OpKind::DeleteNote => "delete_note",
            OpKind::Restore => "restore",
            OpKind::Link => "link",
            OpKind::Unlink => "unlink",
            OpKind::Confirm => "confirm",
            OpKind::Purge => "purge",
            OpKind::Propose => "propose",
            OpKind::Decide => "decide",
            OpKind::RevertDecision => "revert_decision",
            OpKind::SetPolicy => "set_policy",
            OpKind::Adopt => "adopt",
        }
    }

    /// Parse the wire name.
    ///
    /// # Errors
    /// [`CellError::Invalid`] for unknown kinds.
    pub fn parse(s: &str) -> Result<Self, CellError> {
        Ok(match s {
            "init" => OpKind::Init,
            "put_note" => OpKind::PutNote,
            "patch_note" => OpKind::PatchNote,
            "set_status" => OpKind::SetStatus,
            "supersede" => OpKind::Supersede,
            "delete_note" => OpKind::DeleteNote,
            "restore" => OpKind::Restore,
            "link" => OpKind::Link,
            "unlink" => OpKind::Unlink,
            "confirm" => OpKind::Confirm,
            "purge" => OpKind::Purge,
            "propose" => OpKind::Propose,
            "decide" => OpKind::Decide,
            "revert_decision" => OpKind::RevertDecision,
            "set_policy" => OpKind::SetPolicy,
            "adopt" => OpKind::Adopt,
            other => return Err(CellError::Invalid(format!("unknown op kind `{other}`"))),
        })
    }
}

/// The state of an operation's payload (v0.6.1, P0). The identity —
/// `payload_digest`, hence `content_hash` and `sig` — is minted ONCE, at
/// birth, over the ORIGINAL payload, and never changes: redaction,
/// censorship and compaction touch the payload, never the identity. The
/// state says which of the three shapes the payload on THIS disk is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadState {
    /// The original body and its salt: the digest must still match.
    Whole,
    /// The body is gone (a purge forgot it, a compaction cut it): the
    /// original digest stays, nothing is left to check it against.
    Redacted,
    /// The purge's censor replaced the body with the deterministic
    /// replacement (the shape [`censor_shape_ok`] pins); the salt is the
    /// deterministic [`censor_salt`]. The original digest stays.
    Censored,
}

impl PayloadState {
    /// Wire name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::Redacted => "redacted",
            Self::Censored => "censored",
        }
    }

    /// Parse the wire name (everything unknown is refused).
    ///
    /// # Errors
    /// [`CellError::Invalid`] for unknown states.
    pub fn parse(s: &str) -> Result<Self, CellError> {
        Ok(match s {
            "whole" => Self::Whole,
            "redacted" => Self::Redacted,
            "censored" => Self::Censored,
            other => {
                return Err(CellError::Invalid(format!(
                    "unknown payload state `{other}`"
                )));
            }
        })
    }
}

/// One row of the change log. The payload body and its salt are `None` for a
/// redacted operation (forgotten by `purge` or compaction); the skeleton —
/// columns and hashes — is always whole.
#[derive(Debug, Clone)]
pub struct Op {
    /// Sequence number (insert order).
    pub seq: i64,
    /// Operation ULID.
    pub op_id: Ulid,
    /// Hybrid logical clock value.
    pub hlc: crate::hlc::Hlc,
    /// Who wrote it.
    pub actor: String,
    /// Kind.
    pub kind: OpKind,
    /// Note involved, when applicable.
    pub note_id: Option<Ulid>,
    /// The content_hash of the last operation of the same note the AUTHOR
    /// had applied (v0.6, P1): two operations with the same `base` are
    /// concurrent. `None` before v0.6 (sequential by declaration) and for
    /// operations that modify no existing note.
    pub base: Option<String>,
    /// The payload body — everything but the envelope fields — when present.
    pub body: Option<Value>,
    /// The 16-byte salt of the digest, when the payload lives on.
    pub salt: Option<Vec<u8>>,
    /// Which of the three shapes the payload is in (v0.6.1, P0). The digest
    /// below is ALWAYS the original one, whatever this says.
    pub payload_state: PayloadState,
    /// `blake3(salt ‖ canonical body)` of the ORIGINAL payload; the chain
    /// covers this, not the body. It never changes after birth.
    pub payload_digest: String,
    /// Identity on the wire (v0.6, P1): `content_hash` of the content — the
    /// same operation, the same identity on every copy, whatever each
    /// copy's local arrival chain is. It never changes after birth:
    /// redaction, censorship and compaction touch the payload, never this.
    pub content_hash: String,
    /// Previous op hash (genesis: 64 `0`s).
    pub prev_hash: String,
    /// This op hash.
    pub hash: String,
    /// The cryptographic author (v0.6, P2): the signing device's id, when
    /// the sync era signed this operation.
    pub device: Option<String>,
    /// Its Ed25519 signature over the `content_hash`, base64.
    pub sig: Option<String>,
}

impl Op {
    /// The envelope this op hashes over: the `ops` columns themselves plus
    /// the payload digest, as canonical JSON with sorted keys. `base` joins
    /// only when present — the pre-v0.6 rows (base NULL) must hash exactly
    /// as they always did, or every migrated chain would break.
    fn envelope_json(&self) -> String {
        let note_id = self
            .note_id
            .map(|u| Value::String(u.to_string()))
            .unwrap_or(Value::Null);
        let mut envelope = serde_json::json!({
            "actor": self.actor,
            "hlc": self.hlc.to_string(),
            "kind": self.kind.as_str(),
            "note_id": note_id,
            "op_id": self.op_id.to_string(),
            "payload_digest": self.payload_digest,
        });
        if let Some(base) = &self.base {
            envelope["base"] = Value::String(base.clone());
        }
        // v0.7.0: the chain hash covers the CANONICAL form — the same bytes
        // a v0.6 binary wrote with its sorted maps, whatever order this
        // binary's maps iterate in
        canonical_json(&envelope)
    }

    /// Seal the op against its predecessor: sets `prev_hash` and `hash`.
    pub fn seal(&mut self, prev_hash: &str) {
        self.prev_hash = prev_hash.to_string();
        self.hash = op_hash(prev_hash, &self.envelope_json());
    }

    /// The merged payload (envelope + body) — the reader's view, v1 shape.
    #[must_use]
    pub fn payload(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("op_id".into(), self.op_id.to_string().into());
        m.insert("hlc".into(), self.hlc.to_string().into());
        m.insert("actor".into(), self.actor.clone().into());
        m.insert("kind".into(), self.kind.as_str().into());
        m.insert(
            "note_id".into(),
            self.note_id
                .map(|u| Value::String(u.to_string()))
                .unwrap_or(Value::Null),
        );
        if let Some(body) = &self.body
            && let Value::Object(fields) = body
        {
            for (k, v) in fields {
                m.insert(k.clone(), v.clone());
            }
        }
        Value::Object(m)
    }
}

/// Genesis `prev_hash`.
pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Canonical JSON: keys sorted at every level, no spaces — BY
/// CONSTRUCTION, whatever order the maps hold. Until the v0.7.0 this was
/// `v.to_string()` and the comment said «serde_json maps are BTreeMaps»:
/// true only while no dependency turned `preserve_order` on. One does from
/// the v0.7.0 (`cedar-policy-core`, for the grants), and a cargo feature
/// unifies over the whole binary: every map of the engine became an
/// insertion-ordered one, and with it the digest — the IDENTITY — of every
/// operation. The identity of an operation must not depend on a feature
/// flag of a dependency: the canonical form is written here, and a value
/// whose maps already iterate sorted (the engine's own, built in sorted
/// order) takes the fast road.
pub fn canonical_json(v: &Value) -> String {
    if is_sorted(v) {
        return v.to_string();
    }
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

/// Does every map of `v` iterate in sorted key order? No allocation: a
/// walk of the keys beside each other, and of the values.
fn is_sorted(v: &Value) -> bool {
    match v {
        Value::Object(m) => {
            let mut keys = m.keys();
            let mut prev = keys.next();
            for k in keys {
                match prev {
                    Some(p) if p >= k => return false,
                    _ => prev = Some(k),
                }
            }
            m.values().all(is_sorted)
        }
        Value::Array(xs) => xs.iter().all(is_sorted),
        _ => true,
    }
}

/// The canonical writer: objects by sorted key, arrays in order, scalars
/// as serde_json writes them.
fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&str> = m.keys().map(String::as_str).collect();
            keys.sort_unstable();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                // the key, escaped as serde_json escapes it
                out.push_str(&Value::String((*k).to_string()).to_string());
                out.push(':');
                write_canonical(&m[*k], out);
            }
            out.push('}');
        }
        Value::Array(xs) => {
            out.push('[');
            for (i, x) in xs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(x, out);
            }
            out.push(']');
        }
        _ => out.push_str(&v.to_string()),
    }
}

/// The salted payload digest (SD-JWT technique, RFC 9901).
pub fn payload_digest(salt: &[u8], body: &Value) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(salt);
    hasher.update(canonical_json(body).as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Compute a v2 op hash over the predecessor and the envelope.
pub fn op_hash(prev_hash: &str, envelope_json: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(envelope_json.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// The sync era's signer (v0.6, P2): the cell asks it to sign every
/// LOCAL operation over its `content_hash` and to name the device. The
/// implementation lives in the sync crate (the device key never enters
/// the core).
pub trait Signer: Send + Sync {
    /// The device id (its signing public key, hex).
    fn device_id(&self) -> String;
    /// Sign the content hash, base64.
    fn sign(&self, msg: &[u8]) -> String;
    /// Verify a signature: `(device id, message, signature base64)` → ok?
    fn verify(device: &str, msg: &[u8], sig: &str) -> bool
    where
        Self: Sized;
}

/// The canonical CONTENT of an operation — what its wire identity covers:
/// `{op_id, hlc, actor, kind, note_id, base, payload_digest}`. The payload
/// digest already commits to the body and its salt, so the identity is
/// stable under redaction (a redacted op keeps recognizing itself), and no
/// copy's arrival chain enters it.
fn content_json(
    op_id: &Ulid,
    hlc: &crate::hlc::Hlc,
    actor: &str,
    kind: OpKind,
    note_id: Option<Ulid>,
    base: Option<&str>,
    payload_digest: &str,
) -> Value {
    // the canonical form, hand-serialized: every local write pays this,
    // and the serde Value + to_string round trip was measurable at 10k.
    // Only `actor` is free-form input: it goes through the escaper; every
    // other field is ULID, hex or a fixed word. The golden vector (and the
    // whole suite) pins the bytes.
    let mut out = String::with_capacity(200);
    out.push_str("{\"actor\":");
    json_escape_into(&mut out, actor);
    // the canonical order is the map's sorted-key order: base, when it
    // lives, comes second
    if let Some(base) = base {
        out.push_str(",\"base\":");
        json_escape_into(&mut out, base);
    }
    out.push_str(",\"hlc\":");
    json_escape_into(&mut out, &hlc.to_string());
    out.push_str(",\"kind\":");
    json_escape_into(&mut out, kind.as_str());
    out.push_str(",\"note_id\":");
    match note_id {
        Some(n) => json_escape_into(&mut out, &n.to_string()),
        None => out.push_str("null"),
    }
    out.push_str(",\"op_id\":");
    json_escape_into(&mut out, &op_id.to_string());
    out.push_str(",\"payload_digest\":");
    json_escape_into(&mut out, payload_digest);
    out.push('}');
    Value::String(out)
}

/// Append `s` to `out` as a JSON string literal (quotes included),
/// escaping exactly as serde_json does: quote, backslash, and the control
/// range below 0x20 as `\u00xx`.
fn json_escape_into(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The identity of an operation on the wire (v0.6, P1): blake3 over the
/// canonical content. Two copies that hold the same operation hold the
/// same `content_hash`.
pub fn content_hash(
    op_id: &Ulid,
    hlc: &crate::hlc::Hlc,
    actor: &str,
    kind: OpKind,
    note_id: Option<Ulid>,
    base: Option<&str>,
    payload_digest: &str,
) -> String {
    let content = content_json(op_id, hlc, actor, kind, note_id, base, payload_digest);
    let fallback;
    let bytes: &[u8] = match &content {
        Value::String(s) => s.as_bytes(),
        other => {
            fallback = other.to_string();
            fallback.as_bytes()
        }
    };
    let mut hasher = blake3::Hasher::new();
    hasher.update(bytes);
    hasher.finalize().to_hex().to_string()
}

/// The v1 rule (`hash = blake3(prev_hash ‖ canonical payload)`), kept for the
/// v5 migration: it must verify the old chain before rewriting it.
pub fn op_hash_v1(prev_hash: &str, payload_json: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(payload_json.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// One step of a Merkle proof over the adopt tree: the sibling hash and
/// whether it is the RIGHT operand of the pair (the walker is the left).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleStep {
    /// The sibling's hash bytes.
    pub sibling: [u8; 32],
    /// Is the sibling the right operand of the pair?
    pub right: bool,
}

/// The Merkle proof that one hash is a leaf of the tree whose root
/// [`merkle_root`] computes over `content_hashes` (v0.6.1, P1): what an
/// UNSIGNED operation carries on the wire, so the receiver can verify it
/// sits inside an `adopt`'s root while holding none of the other leaves.
/// The tree pairs the SORTED hashes two by two, an odd trailing leaf
/// duplicating itself as its own right operand.
///
/// # Errors
/// [`CellError::Invalid`] when the target is not among the hashes.
pub fn merkle_prove(
    content_hashes: &mut [String],
    target: &str,
) -> Result<Vec<MerkleStep>, CellError> {
    content_hashes.sort();
    let leaf = hash_bytes32(target).ok_or_else(|| CellError::Invalid("bad content hash".into()))?;
    let mut level: Vec<[u8; 32]> = content_hashes
        .iter()
        .filter_map(|h| hash_bytes32(h))
        .collect();
    let mut idx = level
        .iter()
        .position(|h| h == &leaf)
        .ok_or_else(|| CellError::Invalid("the hash is not a leaf of the set".into()))?;
    let mut path = Vec::new();
    while level.len() > 1 {
        let sibling_idx = if idx % 2 == 0 {
            // the odd trailing leaf pairs with itself, as its own right
            // operand — exactly as `merkle_root` does
            (idx + 1).min(level.len() - 1)
        } else {
            idx - 1
        };
        path.push(MerkleStep {
            sibling: level[sibling_idx],
            right: sibling_idx >= idx,
        });
        level = level
            .chunks(2)
            .map(|pair| {
                let a = pair[0];
                let b = if pair.len() > 1 { pair[1] } else { pair[0] };
                let mut h = blake3::Hasher::new();
                h.update(&a);
                h.update(&b);
                h.finalize().into()
            })
            .collect();
        idx /= 2;
    }
    Ok(path)
}

/// The root a Merkle proof walks to: the leaf's hash, paired up the path.
#[must_use]
pub fn merkle_root_with(target: &str, path: &[MerkleStep]) -> Option<String> {
    let mut cur = hash_bytes32(target)?;
    for step in path {
        let mut h = blake3::Hasher::new();
        if step.right {
            h.update(&cur);
            h.update(&step.sibling);
        } else {
            h.update(&step.sibling);
            h.update(&cur);
        }
        cur = h.finalize().into();
    }
    Some(blake3::Hash::from(cur).to_hex().to_string())
}

fn hash_bytes32(hex: &str) -> Option<[u8; 32]> {
    let parsed = blake3::Hash::from_hex(hex).ok()?;
    let mut out = [0_u8; 32];
    out.copy_from_slice(parsed.as_bytes());
    Some(out)
}

/// The parts an operation is CREATED from (v0.6, P1): the envelope fields
/// plus the payload and its salt — everything minted at creation time (op
/// id, HLC, salt) so `apply` stays deterministic.
#[allow(missing_docs)]
pub struct OpParts {
    pub op_id: Ulid,
    pub hlc: crate::hlc::Hlc,
    pub actor: String,
    pub kind: OpKind,
    pub note_id: Option<Ulid>,
    pub base: Option<String>,
    pub body: Value,
    pub salt: Vec<u8>,
    /// The signing device and its signature, when the sync era signs.
    pub device: Option<String>,
    pub sig: Option<String>,
}

/// Build an operation from its parts.
///
/// # Errors
/// [`CellError::Invalid`] when the body is not an object or smuggles an
/// envelope field.
pub fn make_op(parts: OpParts) -> Result<Op, CellError> {
    let OpParts {
        op_id,
        hlc,
        actor,
        kind,
        note_id,
        base,
        body,
        salt,
        device,
        sig,
    } = parts;
    let Value::Object(fields) = &body else {
        return Err(CellError::Invalid(
            "op payload body must be an object".into(),
        ));
    };
    for k in fields.keys() {
        if matches!(
            k.as_str(),
            "op_id" | "hlc" | "actor" | "kind" | "note_id" | "payload_digest" | "base"
        ) {
            return Err(CellError::Invalid(format!(
                "op payload body must not carry the envelope field `{k}`"
            )));
        }
    }
    let digest = payload_digest(&salt, &body);
    let ch = content_hash(
        &op_id,
        &hlc,
        &actor,
        kind,
        note_id,
        base.as_deref(),
        &digest,
    );
    Ok(Op {
        seq: 0,
        op_id,
        hlc,
        actor,
        kind,
        note_id,
        base,
        body: Some(body),
        salt: Some(salt),
        payload_state: PayloadState::Whole,
        payload_digest: digest,
        content_hash: ch,
        prev_hash: String::new(),
        hash: String::new(),
        device,
        sig,
    })
}

/// The semantic objects an operation touches (v0.6, P1): `"note:<ulid>"`,
/// `"edge:<id>"` or `"policy"`. Written at apply time from the payload —
/// it holds ids only, so it survives redaction — and answers "which
/// operations concern this object" without reading a single body. A
/// `supersede` concerns BOTH notes (it writes the new one and closes the
/// old one); a `decide` concerns the proposal and, in supersede mode, the
/// note it replaces.
pub fn objects_of(op: &Op) -> Vec<String> {
    let mut objects = Vec::new();
    match op.kind {
        OpKind::Init | OpKind::SetPolicy | OpKind::Adopt => {
            objects.push("policy".to_string());
        }
        OpKind::Link | OpKind::Unlink => {
            // a link carries its edge under `edge`, an unlink names the edge
            // by `edge_id` — both address the same object key
            if let Some(id) = op
                .body
                .as_ref()
                .and_then(|b| b.get("edge"))
                .and_then(|e| e.get("id"))
                .or_else(|| op.body.as_ref().and_then(|b| b.get("id")))
                .or_else(|| op.body.as_ref().and_then(|b| b.get("edge_id")))
                .and_then(Value::as_str)
            {
                objects.push(format!("edge:{id}"));
            }
        }
        _ => {
            if let Some(n) = op.note_id {
                objects.push(format!("note:{n}"));
            }
        }
    }
    if op.kind == OpKind::Supersede
        && let Some(new) = op
            .body
            .as_ref()
            .and_then(|b| b.get("note"))
            .and_then(|n| n.get("id"))
            .and_then(Value::as_str)
            // v0.6.10 (J1): the censor keeps the new note's id by itself —
            // a censored supersede still concerns both its notes
            .or_else(|| {
                op.body
                    .as_ref()
                    .and_then(|b| b.get("new_id"))
                    .and_then(Value::as_str)
            })
    {
        let key = format!("note:{new}");
        if !objects.contains(&key) {
            objects.push(key);
        }
    }
    if op.kind == OpKind::Decide
        && let Some(target) = op
            .body
            .as_ref()
            .and_then(|b| b.get("target"))
            .and_then(Value::as_str)
    {
        let key = format!("note:{target}");
        if !objects.contains(&key) {
            objects.push(key);
        }
    }
    // a revert_decision reopens the target its decision had closed (the
    // restore values ride in the revert's own body)
    if op.kind == OpKind::RevertDecision
        && let Some(target) = op
            .body
            .as_ref()
            .and_then(|b| b.get("restore_target"))
            .and_then(|t| t.get("id"))
            .and_then(Value::as_str)
    {
        let key = format!("note:{target}");
        if !objects.contains(&key) {
            objects.push(key);
        }
    }
    objects
}

/// The raw fields of a stored `ops` row (one per column) with its joined
/// payload, when present.
#[allow(missing_docs)]
pub struct OpRow<'a> {
    pub seq: i64,
    pub op_id: &'a str,
    pub hlc: &'a str,
    pub actor: &'a str,
    pub kind: &'a str,
    pub note_id: Option<&'a str>,
    pub base: Option<&'a str>,
    pub content_hash: &'a str,
    pub payload_digest: &'a str,
    pub payload_state: &'a str,
    pub salt: Option<&'a [u8]>,
    pub body_json: Option<&'a str>,
    pub prev_hash: &'a str,
    pub hash: &'a str,
    pub device: Option<&'a str>,
    pub sig: Option<&'a str>,
}

/// Rebuild an [`Op`] from a stored row.
///
/// # Errors
/// [`CellError::Invalid`] on malformed rows or a body/salt disagreement
/// (both must be present, or both forgotten).
pub fn op_from_row(r: OpRow<'_>) -> Result<Op, CellError> {
    if r.salt.is_some() != r.body_json.is_some() {
        return Err(CellError::Invalid(format!(
            "op {}: payload body and salt disagree (one forgotten, one present)",
            r.op_id
        )));
    }
    let payload_state = PayloadState::parse(r.payload_state)?;
    let body = r
        .body_json
        .map(|b| {
            serde_json::from_str::<Value>(b)
                .map_err(|e| CellError::Invalid(format!("bad payload in op {}: {e}", r.op_id)))
        })
        .transpose()?;
    if payload_state == PayloadState::Redacted && body.is_some() {
        return Err(CellError::Invalid(format!(
            "op {}: a redacted operation carries a payload",
            r.op_id
        )));
    }
    let op_id = Ulid::from_string(r.op_id)
        .map_err(|_| CellError::Invalid(format!("bad op_id `{}`", r.op_id)))?;
    let hlc = crate::hlc::Hlc::parse(r.hlc)?;
    let kind = OpKind::parse(r.kind)?;
    let note_id = r
        .note_id
        .map(Ulid::from_string)
        .transpose()
        .map_err(|_| CellError::Invalid(format!("bad note_id in op {}", r.op_id)))?;
    // the stored identity must be the identity of the stored content: a row
    // that claims to be an operation it is not is corruption, not drift
    let expect = content_hash(
        &op_id,
        &hlc,
        r.actor,
        kind,
        note_id,
        r.base,
        r.payload_digest,
    );
    if r.content_hash != expect {
        return Err(CellError::Invalid(format!(
            "op {}: content_hash disagrees with its content",
            r.op_id
        )));
    }
    Ok(Op {
        seq: r.seq,
        op_id,
        hlc,
        actor: r.actor.to_string(),
        kind,
        note_id,
        base: r.base.map(str::to_string),
        body,
        salt: r.salt.map(<[u8]>::to_vec),
        payload_state,
        payload_digest: r.payload_digest.to_string(),
        content_hash: r.content_hash.to_string(),
        prev_hash: r.prev_hash.to_string(),
        hash: r.hash.to_string(),
        device: r.device.map(str::to_string),
        sig: r.sig.map(str::to_string),
    })
}

// ---------------------------------------------------------------------------
// apply: the deterministic state transition
// ---------------------------------------------------------------------------

/// Which half of an operation a state application runs (v0.6, P1). Most
/// kinds touch ONE object and ignore this; the three two-object kinds
/// (`supersede`, `decide`, `revert_decision`) split along it, so a copy
/// that rematerializes ONE note replays only that note's half of them —
/// and the whole operation is the two halves in sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every object the operation touches (the local fast path, the
    /// incremental application of an operation that arrived last).
    Full,
    /// Only the half concerning `note:<ulid>`.
    Note(Ulid),
}

impl Scope {
    /// Does this scope ask for the half concerning `id`?
    pub fn wants(self, id: &Ulid) -> bool {
        match self {
            Self::Full => true,
            Self::Note(x) => x == *id,
        }
    }
}

/// What the application of one operation — or of one of its halves —
/// found in the state (v0.6.22). The state of a copy is a function of the
/// SET of its operations: an operation valid where it was written lands
/// everywhere, and where the context does not allow it, it stays in the
/// log without the effect the context refuses — never refused, since a
/// refusal leaves two devices with two logs. The precondition is checked
/// ONCE, at CREATION, before anything is written, through this very
/// application: what the context would not allow there is what the
/// creation answers, with `words`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applied {
    /// The context allowed all of it.
    Whole,
    /// Nothing moved: the context does not allow this operation here (a
    /// confirm over a note that is not in quarantine, a status an
    /// `external` note reaches only through `confirm`, the half of an
    /// operation that closes what does not close).
    Held {
        /// The refusal a LOCAL creation answers.
        words: String,
    },
    /// Part of its effect stayed out and the rest landed — never the
    /// text: a rewrite over a state that moved keeps the state it finds,
    /// a patch keeps the closing of a closed note or the state of a
    /// confirmed `external` one.
    Trimmed {
        /// The refusal a LOCAL creation answers.
        words: String,
    },
}

impl Applied {
    /// The refusal a LOCAL creation answers: `None` when the context
    /// allowed the whole application.
    #[must_use]
    pub fn words(&self) -> Option<&str> {
        match self {
            Self::Whole => None,
            Self::Held { words } | Self::Trimmed { words } => Some(words),
        }
    }

    /// From the first word the application found, when it found one.
    fn trimmed(words: Option<String>) -> Self {
        match words {
            None => Self::Whole,
            Some(words) => Self::Trimmed { words },
        }
    }

    /// Half of an operation that closes or reopens another note: held when
    /// that note does not allow it (it is `external`), whole otherwise.
    fn closes(held: bool) -> Self {
        if held {
            Self::Held {
                words: EXTERNAL_WORDS.to_string(),
            }
        } else {
            Self::Whole
        }
    }
}

/// Store the LOG side of one operation: the `ops` row (the local chain of
/// arrival), the payload with its salt, the object index. No state. Every
/// statement is CACHED (v0.6.1-ciclo, K4): a `put_note` pays this whole
/// function per note, and a fresh `prepare` per call was measurable at
/// 10k — the object index lands in ONE multi-row insert, never one
/// statement per object.
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub fn store_op(tx: &Transaction<'_>, op: &Op) -> Result<(), CellError> {
    tx.prepare_cached(
        "INSERT INTO ops (seq, op_id, hlc, actor, kind, note_id, base, content_hash,
                          payload_digest, payload_state, prev_hash, hash, device, sig)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
    )?
    .execute(rusqlite::params![
        op.seq,
        op.op_id.to_string(),
        op.hlc.to_string(),
        op.actor,
        op.kind.as_str(),
        op.note_id.map(|u| u.to_string()),
        op.base,
        op.content_hash,
        op.payload_digest,
        op.payload_state.as_str(),
        op.prev_hash,
        op.hash,
        op.device,
        op.sig,
    ])?;
    if let (Some(salt), Some(body)) = (&op.salt, &op.body) {
        tx.prepare_cached(
            "INSERT INTO op_payloads (op_id, salt, body) VALUES (?1, ?2, ?3)
             ON CONFLICT(op_id) DO UPDATE SET salt = ?2, body = ?3",
        )?
        .execute(rusqlite::params![
            op.op_id.to_string(),
            salt,
            canonical_json(body)
        ])?;
    }
    // v0.6 (P1): the object index of the operation — ids only, written from
    // the payload at apply time, alive after any redaction. One multi-row
    // insert for them all: a supersede or a decide concerns two objects,
    // and one statement per object doubled the index's cost.
    let objects = objects_of(op);
    if objects.is_empty() {
        return Ok(());
    }
    let op_id = op.op_id.to_string();
    // `(?1, ?2), (?1, ?3), …` — the op id once, one parameter per object;
    // the arity is in the SQL string, so each arity caches its own
    // statement (a handful, at most, per cell)
    let values = objects
        .iter()
        .enumerate()
        .map(|(i, _)| format!("(?1, ?{})", i + 2))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "INSERT INTO op_objects (op_id, object) VALUES {values}
         ON CONFLICT(op_id, object) DO NOTHING"
    );
    let mut params = Vec::with_capacity(objects.len() + 1);
    params.push(rusqlite::types::Value::Text(op_id));
    for object in &objects {
        params.push(rusqlite::types::Value::Text(object.clone()));
    }
    tx.prepare_cached(&sql)?
        .execute(rusqlite::params_from_iter(params))?;
    Ok(())
}

/// The state side of one operation, for the objects its scope selects.
/// Deterministic: the payload carries everything; nothing is read from the
/// environment. A **redacted** op (no body) changes no state — only its
/// skeleton row and the HLC tick, which is only ever correct for purged
/// notes or ops under a compaction snapshot.
///
/// v0.6.22: what the application found comes back as [`Applied`] — whole,
/// held or trimmed by the context it met. The arrival and the replay keep
/// the operation either way; a LOCAL creation refuses it with the same
/// words ([`Applied::words`]).
///
/// # Errors
/// [`CellError`] on what is not valid in itself (a malformed payload), on
/// a missing note or version — which WAITS, see `material.rs` — or on SQL
/// failure.
pub fn apply_scoped(tx: &Transaction<'_>, op: &Op, scope: Scope) -> Result<Applied, CellError> {
    // v0.7.0 (tappa 3): the judgment at arrival and in the replay — an
    // operation of an agent is read against the concessions in force at its
    // HLC (`super::grants_effect`): as written, as a proposal, or without
    // effect. The owner, an operation before the era and a cell that was
    // never opened under a judge are never judged.
    let effect = super::grants_effect::effect_of(tx, op)?;
    apply_under(tx, op, scope, effect)
}

/// [`apply_scoped`] under an effect the caller already knows. The creation
/// ([`apply`]) passes [`Effect::AsWritten`]: its judgment was the refusal
/// of `append_local_op`, and nothing is converted there (D4).
pub(crate) fn apply_under(
    tx: &Transaction<'_>,
    op: &Op,
    scope: Scope,
    effect: Effect,
) -> Result<Applied, CellError> {
    let applied = match effect {
        Effect::Held => Applied::Held {
            words: HELD_AT_ARRIVAL.to_string(),
        },
        Effect::AsWritten | Effect::AsProposal if op.body.is_none() => Applied::Whole,
        effect => match op.kind {
            OpKind::Init => apply_init(tx, op)?,
            OpKind::PutNote => apply_put(
                tx,
                op,
                &note_from_body(op, "note")?,
                effect == Effect::AsProposal,
            )?,
            OpKind::PatchNote => apply_patch(tx, op)?,
            OpKind::SetStatus => apply_set_status(tx, op)?,
            OpKind::Supersede => apply_supersede(tx, op, scope, effect == Effect::AsProposal)?,
            OpKind::DeleteNote => apply_delete(tx, op)?,
            OpKind::Restore => apply_restore(tx, op)?,
            OpKind::Link => apply_link(tx, op)?,
            OpKind::Unlink => apply_unlink(tx, op)?,
            OpKind::Confirm => apply_confirm(tx, op)?,
            OpKind::Purge => apply_purge(tx, op)?,
            OpKind::Propose => apply_propose(tx, op)?,
            OpKind::Decide => apply_decide(tx, op, scope)?,
            OpKind::RevertDecision => apply_revert_decision(tx, op, scope)?,
            OpKind::SetPolicy => apply_set_policy(tx, op)?,
            OpKind::Adopt => apply_adopt(tx, op)?,
        },
    };
    // The cell HLC always advances to the op's HLC (ops apply in order).
    tx.prepare_cached(
        "INSERT INTO meta (key, value) VALUES ('hlc', ?1)
         ON CONFLICT(key) DO UPDATE SET value = ?1",
    )?
    .execute([op.hlc.to_string()])?;
    Ok(applied)
}

/// The words of an operation that arrived without effect: the grants at its
/// HLC did not allow it.
pub(crate) const HELD_AT_ARRIVAL: &str =
    "not granted at its instant (concession absent or revoked): without effect";

/// Apply one operation inside an open transaction: the log side and the
/// whole state side. The local fast path — an operation created here is
/// always the newest of its objects, so no rematerialization is needed.
/// Back comes what the application found ([`Applied`]): a local creation
/// refuses an operation the context did not allow whole. v0.7.0: the
/// creation is not judged here — the judgment at creation refused what was
/// not granted before the operation existed (`append_local_op`), and the
/// engine's hands are inside their fences by construction.
///
/// # Errors
/// [`CellError`] on what is not valid in itself or on SQL failure.
pub fn apply(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    store_op(tx, op)?;
    apply_under(tx, op, Scope::Full, Effect::AsWritten)
}

/// Read a required string field of the op body.
fn body_str(op: &Op, key: &str) -> Result<String, CellError> {
    op.body
        .as_ref()
        .and_then(|b| b.get(key))
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| CellError::Invalid(format!("op {} misses `{key}`", op.op_id)))
}

fn note_from_body(op: &Op, key: &str) -> Result<Note, CellError> {
    let n = Note::from_json(
        op.body
            .as_ref()
            .and_then(|b| b.get(key))
            .unwrap_or(&Value::Null),
    )
    .map_err(|e| CellError::Invalid(format!("op {} carries a bad note: {e}", op.op_id)))?;
    Ok(n)
}

fn apply_init(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let cell_id = body_str(op, "cell_id")?;
    let name = body_str(op, "name")?;
    let kind = match op.body.as_ref().and_then(|b| b.get("cell_kind")) {
        None | Some(Value::Null) => None,
        Some(v) => {
            let s = v.as_str().ok_or_else(|| {
                CellError::Invalid(format!("op {}: `cell_kind` must be a string", op.op_id))
            })?;
            Some(super::CellKind::parse(s)?)
        }
    };
    for (k, v) in [("cell_id", cell_id), ("cell_name", name)] {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            rusqlite::params![k, v],
        )?;
    }
    if let Some(kind) = kind {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES ('cell_kind', ?1)
             ON CONFLICT(key) DO UPDATE SET value = ?1",
            [kind.as_str()],
        )?;
    }
    Ok(Applied::Whole)
}

/// Full column set of `notes` (FTS twin columns included).
const NOTE_COLS: &str = "id, type, title, body, frontmatter_json, scope, source, confidence, status, \
     valid_from, valid_to, created_at, updated_at, version, body_norm, tags_text";

/// Header-only canonical JSON for `frontmatter_json` (the body lives in the
/// `notes.body` column; the placeholder keeps the JSON model complete).
fn header_json(note: &Note) -> String {
    let full = note.to_json();
    let mut m = match full {
        Value::Object(m) => m,
        _ => unreachable!("Note::to_json returns an object"),
    };
    m.insert("body".into(), Value::String(String::new()));
    canonical_json(&Value::Object(m))
}

fn valid_to_db(v: &Option<Validity>) -> Option<String> {
    v.as_ref().map(|x| x.to_db_string())
}

/// A stored note row, with what the derived structures need.
pub(crate) struct NoteRow {
    pub(crate) rowid: i64,
    pub(crate) note: Note,
    pub(crate) version: i64,
    /// `body_norm` as last written (FTS delete values must match the insert).
    pub(crate) body_norm: String,
    /// `tags_text` as last written: the exact value the FTS index holds for
    /// this row (external-content deletes must repeat it byte for byte).
    pub(crate) tags_text: String,
}

pub(crate) fn read_note_row(conn: &Connection, id: &Ulid) -> Result<Option<NoteRow>, CellError> {
    read_note(conn, id)
}

fn read_note(conn: &Connection, id: &Ulid) -> Result<Option<NoteRow>, CellError> {
    let sql = format!("SELECT rowid, {NOTE_COLS} FROM notes WHERE id = ?1");
    let mut stmt = conn.prepare_cached(&sql)?;
    let mut rows = stmt.query([id.to_string()])?;
    let Some(row) = rows.next().map_err(CellError::from)? else {
        return Ok(None);
    };
    let frontmatter_json: String = row.get(5)?;
    let mut note = Note::from_json(
        &serde_json::from_str::<Value>(&frontmatter_json)
            .map_err(|e| CellError::Db(format!("corrupt frontmatter_json: {e}")))?,
    )
    .map_err(|e| CellError::Db(format!("corrupt frontmatter_json: {e}")))?;
    // The header JSON carries a body placeholder: use the column.
    note.body = row.get(4)?;
    let rowid: i64 = row.get(0)?;
    let version: i64 = row.get(14)?;
    let body_norm: String = row.get(15).unwrap_or_default();
    let tags_text: String = row.get(16).unwrap_or_default();
    Ok(Some(NoteRow {
        rowid,
        note,
        version,
        body_norm,
        tags_text,
    }))
}

/// Deterministic FTS `tags` column value: tags sorted, space-joined.
fn fts_tags_value(tags: &[String]) -> String {
    let mut sorted = tags.to_vec();
    sorted.sort();
    sorted.join(" ")
}

/// Which of the two text indices a note lives in (v0.6, P0): the base one
/// answers the default view — its IDF never sees a hidden row, so a
/// quarantined note cannot bend a visible score — and the hidden one holds
/// the quarantined notes for the owner's `include_quarantined`. Tombstones
/// live in neither.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FtsIndex {
    /// `active` and `superseded` notes.
    Base,
    /// `quarantined` notes.
    Hidden,
}

impl FtsIndex {
    pub(crate) fn table(self) -> &'static str {
        match self {
            Self::Base => "notes_fts",
            Self::Hidden => "notes_fts_hidden",
        }
    }
}

/// The index a note's status routes it to, if any (`deleted` → none).
pub(crate) fn index_for(status: Status) -> Option<FtsIndex> {
    match status {
        Status::Active | Status::Superseded => Some(FtsIndex::Base),
        Status::Quarantined => Some(FtsIndex::Hidden),
        Status::Deleted => None,
    }
}

/// Remove a note from one FTS index (values must match the insert exactly).
fn fts_delete(
    tx: &Transaction<'_>,
    idx: FtsIndex,
    rowid: i64,
    title: &str,
    body_norm: &str,
    tags_text: &str,
) -> Result<(), CellError> {
    let table = idx.table();
    tx.prepare_cached(&format!(
        "INSERT INTO {table}({table}, rowid, title, body_norm, tags_text)
         VALUES ('delete', ?1, ?2, ?3, ?4)"
    ))?
    .execute(rusqlite::params![rowid, title, body_norm, tags_text])?;
    // v0.6.7 (G1): every delete from the HIDDEN index lights the dirty
    // bit — a persistent meta row, never memory. The row is gone from
    // today's state, but its stems stay in the old segments until a merge
    // (the very phenomenon P0.1 built the purge's `optimize` for), and a
    // COUNT of today's rows cannot see history. Whatever the cause of the
    // exit — a release from quarantine, an edit, a deletion, a purge —
    // this one place sees it.
    if idx == FtsIndex::Hidden {
        tx.prepare_cached(
            "INSERT INTO meta (key, value) VALUES ('fts_hidden_dirty', '1')
             ON CONFLICT(key) DO NOTHING",
        )?
        .execute([])?;
    }
    Ok(())
}

/// The materializer's FTS delete — the same discipline, exposed.
pub(crate) fn fts_delete_row(
    tx: &Transaction<'_>,
    idx: FtsIndex,
    rowid: i64,
    title: &str,
    body_norm: &str,
    tags_text: &str,
) -> Result<(), CellError> {
    fts_delete(tx, idx, rowid, title, body_norm, tags_text)
}

fn fts_insert(
    tx: &Transaction<'_>,
    idx: FtsIndex,
    rowid: i64,
    title: &str,
    body_norm: &str,
    tags_text: &str,
) -> Result<(), CellError> {
    let table = idx.table();
    tx.prepare_cached(&format!(
        "INSERT INTO {table}(rowid, title, body_norm, tags_text) VALUES (?1, ?2, ?3, ?4)"
    ))?
    .execute(rusqlite::params![rowid, title, body_norm, tags_text])?;
    Ok(())
}

/// Save the current state of a note into `note_versions`.
/// Does this kind's application photograph the note it touches? (v0.6.12,
/// L1: the purge-dominated halves that still record their pre-state are
/// exactly the ones whose application would have.) The kinds that never
/// wrote a version row — a link, a propose, the policy — record nothing
/// under dominance either: dominance takes an EFFECT, not a history the
/// operation never made.
pub(crate) fn records_a_version(kind: OpKind) -> bool {
    matches!(
        kind,
        OpKind::PutNote
            | OpKind::PatchNote
            | OpKind::SetStatus
            | OpKind::Supersede
            | OpKind::DeleteNote
            | OpKind::Restore
            | OpKind::Confirm
            | OpKind::Decide
            | OpKind::RevertDecision
    )
}

/// Record the pre-state photograph of a note at `version`, under the
/// operation that observed it. v0.6.12 (L1): **the frozen prefix is
/// immutable** — a row whose recording operation sits at or below the
/// compaction cut is history the cut froze (its payload is gone; the
/// row can never be re-derived), and NO write may replace it: the guard
/// turns the old `INSERT OR REPLACE` into a conditional one. Above the
/// cut the row is live derivation and rewrites as it always did.
///
/// v0.6.14 (N1.4): the guard reads the cut INLINE, from the one table
/// it lives in (`snapshots`, the same words as `registered_cut`). This is
/// the hottest read of the engine — every write photographs — and the
/// subquery costs no round trip; a bound parameter would cost one. It is
/// the ONE inline read; every other reader goes through the function.
///
/// v0.6.13 (M1): the photograph now takes the WHOLE OBJECT — beside the
/// note row, the derived rows a reconstruction deletes (the queue row,
/// the registry rows, the `supersedes` rows of the new side) are
/// photographed under the SAME operation, so the anchor of a note is
/// the object it was, not one field of it. A row born at or below the
/// cut that an above-cut operation MODIFIED comes back to the state it
/// had at the cut, then the tail replays over it.
pub(crate) fn snapshot(
    tx: &Transaction<'_>,
    id: &Ulid,
    version: i64,
    op_id: &Ulid,
) -> Result<(), CellError> {
    let Some(row) = read_note(tx, id)? else {
        return Ok(());
    };
    tx.execute(
        "INSERT INTO note_versions (note_id, version, op_id, snapshot_json)
         SELECT ?1, ?2, ?3, ?4
         WHERE NOT EXISTS (
             SELECT 1 FROM note_versions nv
             WHERE nv.note_id = ?1 AND nv.version = ?2
               AND nv.op_id IN (SELECT op_id FROM ops
                                WHERE seq <= (SELECT COALESCE(MAX(seq), 0) FROM snapshots))
         )
         ON CONFLICT(note_id, version) DO UPDATE SET
             op_id = excluded.op_id, snapshot_json = excluded.snapshot_json",
        rusqlite::params![
            id.to_string(),
            version,
            op_id.to_string(),
            canonical_json(&row.note.to_json())
        ],
    )?;
    snapshot_object(tx, id, op_id)?;
    Ok(())
}

/// v0.6.13 (M1): does this note hold ANY derived row of the anchor —
/// a queue row, a registry row, a `supersedes` row of the new side?
/// One probe over three indexes; the common note answers none, and its
/// photograph is the EMPTY object — which needs no storing: an absent
/// anchor restores nothing, exactly as an empty one would.
pub(crate) fn has_derived_rows(tx: &Transaction<'_>, id: &Ulid) -> Result<bool, CellError> {
    let any: i64 = tx.query_row(
        "SELECT (SELECT COUNT(*) FROM proposals WHERE note_id = ?1)
              + (SELECT COUNT(*) FROM decisions WHERE proposal = ?1)
              + (SELECT COUNT(*) FROM supersedes WHERE new_id = ?1)",
        [id.to_string()],
        |r| r.get(0),
    )?;
    Ok(any > 0)
}

/// v0.6.13 (M1): the DERIVED rows of one note's object, as one
/// photograph — the queue row, the registry rows, the `supersedes` rows
/// of the new side. Read as JSON so the writer (`snapshot_object`) and
/// the reader (`materialize_note`'s restore step) share one shape.
pub(crate) fn derived_anchor_json(conn: &Connection, id: &Ulid) -> Result<String, CellError> {
    let mut anchor = serde_json::Map::new();
    let proposal: Option<String> = conn
        .query_row(
            "SELECT json_object(
                     'mode', mode, 'target', target, 'proposer', proposer, 'client', client,
                     'reason', reason, 'state', state, 'proposed_at', proposed_at,
                     'decision_op', decision_op, 'decided_by', decided_by,
                     'decided_at', decided_at, 'decision_reason', decision_reason,
                     'review_json', review_json, 'auto_failed', auto_failed)
             FROM proposals WHERE note_id = ?1",
            [id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    anchor.insert(
        "proposals".into(),
        proposal.map_or(Value::Null, Value::String),
    );
    let mut stmt = conn.prepare(
        "SELECT json_array(op_id, proposal, decision, actor, decided_at, reason,
                           review_json, reverted_by)
         FROM decisions WHERE proposal = ?1 ORDER BY op_id",
    )?;
    let decisions: Vec<String> = stmt
        .query_map([id.to_string()], |r| r.get::<_, String>(0))?
        .flatten()
        .collect();
    drop(stmt);
    anchor.insert(
        "decisions".into(),
        Value::Array(
            decisions
                .into_iter()
                .map(|d| serde_json::from_str(&d).unwrap_or(Value::Null))
                .collect(),
        ),
    );
    let mut stmt = conn.prepare(
        "SELECT json_array(new_id, old_id) FROM supersedes WHERE new_id = ?1 ORDER BY old_id",
    )?;
    let supersedes: Vec<String> = stmt
        .query_map([id.to_string()], |r| r.get::<_, String>(0))?
        .flatten()
        .collect();
    drop(stmt);
    anchor.insert(
        "supersedes".into(),
        Value::Array(
            supersedes
                .into_iter()
                .map(|d| serde_json::from_str(&d).unwrap_or(Value::Null))
                .collect(),
        ),
    );
    Ok(canonical_json(&Value::Object(anchor)))
}

/// Write the whole-object photograph under `op_id` (v0.6.13, M1): the
/// derived rows as they are NOW — the caller photographs the pre-state,
/// the same moment the note row is photographed. Like the version
/// photograph, the row rewrites above the cut and stays put below it
/// (the guard inside `snapshot` reads the cut once; here the simpler
/// INSERT OR REPLACE is enough: the reader walks the ops in TOTAL order
/// and takes the FIRST, so a later photograph under a later operation
/// never hides an earlier one).
fn snapshot_object(tx: &Transaction<'_>, id: &Ulid, op_id: &Ulid) -> Result<(), CellError> {
    // the EMPTY object (the common note: no queue, no registry, no new
    // side) is not stored: an absent anchor restores nothing, exactly
    // as an empty one would, and the write path pays one probe instead
    // of a photograph per note
    if !has_derived_rows(tx, id)? {
        return Ok(());
    }
    let json = derived_anchor_json(tx, id)?;
    tx.execute(
        "INSERT INTO object_anchors (note_id, op_id, anchor_json)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(note_id, op_id) DO UPDATE SET anchor_json = ?3",
        rusqlite::params![id.to_string(), op_id.to_string(), json],
    )?;
    Ok(())
}

/// Restore the derived rows of one note's object from a photograph
/// (v0.6.13, M1): the caller deleted them whole; this puts back exactly
/// what the photograph holds — the queue row, the registry rows, the
/// `supersedes` rows of the new side. The tail replays over them.
/// v0.6.24: `supersedes` says whether the rows come back — the caller
/// keeps them out when the tail above the cut undoes the closing they
/// froze (`material::tail_undoes_a_closing`).
pub(crate) fn restore_derived_anchor(
    tx: &Transaction<'_>,
    id: &Ulid,
    json: &str,
    supersedes: bool,
) -> Result<(), CellError> {
    let anchor: Value = serde_json::from_str(json)
        .map_err(|e| CellError::Db(format!("corrupt object anchor for {id}: {e}")))?;
    if let Some(p) = anchor
        .get("proposals")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
    {
        let s = |k: &str| p.get(k).and_then(Value::as_str);
        tx.execute(
            "INSERT INTO proposals (note_id, mode, target, proposer, client, reason, state,
                                    proposed_at, decision_op, decided_by, decided_at,
                                    decision_reason, review_json, auto_failed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                id.to_string(),
                s("mode").unwrap_or("new"),
                s("target"),
                s("proposer").unwrap_or(""),
                s("client"),
                s("reason"),
                s("state").unwrap_or("pending"),
                s("proposed_at").unwrap_or(""),
                s("decision_op"),
                s("decided_by"),
                s("decided_at"),
                s("decision_reason"),
                s("review_json"),
                p.get("auto_failed").and_then(Value::as_i64).unwrap_or(0),
            ],
        )?;
    }
    if let Some(rows) = anchor.get("decisions").and_then(Value::as_array) {
        for row in rows {
            let s = |i: usize| row.get(i).and_then(Value::as_str);
            tx.execute(
                "INSERT OR REPLACE INTO decisions (op_id, proposal, decision, actor, decided_at,
                                                   reason, review_json, reverted_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![
                    s(0).unwrap_or(""),
                    id.to_string(),
                    s(2).unwrap_or("accept"),
                    s(3).unwrap_or(""),
                    s(4).unwrap_or(""),
                    s(5),
                    s(6),
                    s(7),
                ],
            )?;
        }
    }
    if supersedes && let Some(rows) = anchor.get("supersedes").and_then(Value::as_array) {
        for row in rows {
            let s = |i: usize| row.get(i).and_then(Value::as_str);
            if let (Some(new), Some(old)) = (s(0), s(1)) {
                // a row that names a note the set PURGED does not come
                // back (K1): the photograph is older than the purge,
                // and the purge's word is newer than the anchor's
                let purged = match Ulid::from_string(old) {
                    Ok(o) => super::material::note_purged_in_set(tx, &o)?,
                    Err(_) => false,
                };
                if purged {
                    continue;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
                    rusqlite::params![new, old],
                )?;
            }
        }
    }
    Ok(())
}

/// The words of the row's first rule, `write_note` below: the same for the
/// creation, the arrival and the binding (which reads them).
pub(crate) const EXTERNAL_WORDS: &str =
    "an `external` note can only be `quarantined` (only `confirm` promotes it)";

/// v0.6.24: the words of the closing a LAPIDE holds. A closing written
/// where the note was alive — an accept of its correction, a `supersede`
/// of it — arrives where the note is in the bin and used to close it all
/// the same: the tombstone turned `superseded`, legible, `verify` green.
/// The lapide rule of the v0.6.22 («chi non l'ha vista non la muove»),
/// which was never written for the half that closes. On arrival the other
/// half lands as ever (the accepted proposal, the new note); a LOCAL
/// creation answers these words.
pub(crate) const LAPIDE_WORDS: &str =
    "a note in the bin does not close: the lapide stays (bring it back before correcting it)";

/// Write a note row (insert or full update), bumping the version; returns the
/// rowid and the new version. `allow_external_active` is set only by
/// `confirm`, the single operation that can bring an `external` note to
/// `active` — and (v0.6.14) by a `restore` over a note that is already
/// active and external: it preserves the state, it promotes nothing.
fn write_note(
    tx: &Transaction<'_>,
    note: &Note,
    existed: bool,
    allow_external_active: bool,
) -> Result<(i64, i64), CellError> {
    if note.confidence == crate::format::Confidence::External
        && !matches!(note.status, Status::Quarantined | Status::Deleted)
        && !(allow_external_active && note.status == Status::Active)
    {
        return Err(CellError::Invalid(EXTERNAL_WORDS.into()));
    }
    // The cell-level twin of the format rule: a superseded note always has a
    // closed validity. The format rejects it on parse and the import closes
    // it in two phases, but a patch (or a full replace) could still produce
    // one through the API.
    if note.status == Status::Superseded && note.valid_to.is_none() {
        return Err(CellError::Invalid(
            "a `superseded` note must have `valid_to` (use `supersede`)".into(),
        ));
    }
    // Manual edges that cite this note follow its status in the same
    // operation (deterministic, replayed like the rest): a quarantined or
    // deleted note must not keep its manual edges visible.
    tx.prepare_cached("UPDATE edges SET status = ?2 WHERE note_id = ?1 AND id NOT LIKE 'd%'")?
        .execute(rusqlite::params![note.id.to_string(), note.status.as_str()])?;
    let lang = note
        .lang
        .or_else(|| text::detect_lang(&format!("{}\n{}", note.display_title(), note.body)));
    let body_norm = text::normalize_for_index(note.title.as_deref(), &note.body, lang);
    let id = note.id.to_string();
    let header = header_json(note);
    if existed {
        let (rowid, version): (i64, i64) = tx.query_row(
            "SELECT rowid, version FROM notes WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        tx.execute(
            "UPDATE notes SET type=?2, title=?3, body=?4, frontmatter_json=?5, scope=?6,
                    source=?7, confidence=?8, status=?9, valid_from=?10, valid_to=?11,
                    created_at=?12, updated_at=?13, version=?14, body_norm=?15
             WHERE id = ?1",
            rusqlite::params![
                id,
                note.note_type.as_str(),
                note.title,
                note.body,
                header,
                note.scope,
                note.source,
                note.confidence.as_str(),
                note.status.as_str(),
                valid_to_db(&note.valid_from),
                valid_to_db(&note.valid_to),
                note.created_at.to_db_string(),
                note.updated_at.to_db_string(),
                version + 1,
                body_norm,
            ],
        )?;
        Ok((rowid, version + 1))
    } else {
        // RETURNING, not a second read: the rowid comes back with the
        // insert itself (K4 — one statement less per fresh note, and the
        // statement is cached like the rest of the write path)
        let rowid: i64 = tx
            .prepare_cached(
                "INSERT INTO notes (id, type, title, body, frontmatter_json, scope, source,
                                    confidence, status, valid_from, valid_to, created_at,
                                    updated_at, version, body_norm)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1, ?14)
                 RETURNING rowid",
            )?
            .query_row(
                rusqlite::params![
                    id,
                    note.note_type.as_str(),
                    note.title,
                    note.body,
                    header,
                    note.scope,
                    note.source,
                    note.confidence.as_str(),
                    note.status.as_str(),
                    valid_to_db(&note.valid_from),
                    valid_to_db(&note.valid_to),
                    note.created_at.to_db_string(),
                    note.updated_at.to_db_string(),
                    body_norm,
                ],
                |r| r.get(0),
            )?;
        Ok((rowid, 1))
    }
}

/// Restore a note row at an EXACT version (v0.6, P1: the materializer
/// rebuilding the state a compaction cut froze — `write_note` with
/// `existed = false` mints version 1, and the versions above the cut must
/// continue from where the cut left them). The caller reindexes.
pub(crate) fn restore_note(
    tx: &Transaction<'_>,
    note: &Note,
    version: i64,
) -> Result<i64, CellError> {
    let lang = note
        .lang
        .or_else(|| text::detect_lang(&format!("{}\n{}", note.display_title(), note.body)));
    let body_norm = text::normalize_for_index(note.title.as_deref(), &note.body, lang);
    let id = note.id.to_string();
    let header = header_json(note);
    tx.execute(
        "INSERT INTO notes (id, type, title, body, frontmatter_json, scope, source,
                            confidence, status, valid_from, valid_to, created_at,
                            updated_at, version, body_norm)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        rusqlite::params![
            id,
            note.note_type.as_str(),
            note.title,
            note.body,
            header,
            note.scope,
            note.source,
            note.confidence.as_str(),
            note.status.as_str(),
            valid_to_db(&note.valid_from),
            valid_to_db(&note.valid_to),
            note.created_at.to_db_string(),
            note.updated_at.to_db_string(),
            version,
            body_norm,
        ],
    )?;
    let rowid: i64 = tx.query_row("SELECT rowid FROM notes WHERE id = ?1", [&id], |r| r.get(0))?;
    Ok(rowid)
}

/// v0.6.21 (F2, B): a tag and every '/' prefix of it — `a/b/c` gives
/// `a/b/c`, `a/b` and `a` — the outermost last.
fn tag_prefixes(tag: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(tag), |rest| rest.rfind('/').map(|i| &rest[..i]))
}

/// v0.6.21 (F2, B): the tags a note carries, to be read BEFORE its
/// `note_tags` rows go: they are the input of [`prune_tags`].
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn tags_carried_by(tx: &Transaction<'_>, id: &Ulid) -> Result<Vec<String>, CellError> {
    let mut stmt = tx.prepare("SELECT tag FROM note_tags WHERE note_id = ?1 ORDER BY tag")?;
    let tags = stmt
        .query_map([id.to_string()], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(tags)
}

/// v0.6.21 (F2, B): the candidates of [`prune_tags`] for a list of tags the
/// note carried: each one and every '/' prefix of it, sorted, without
/// repeats. A prefix can be orphaned too: `a/b/c` is what keeps `a/b` and
/// `a` alive.
pub(crate) fn with_prefixes(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = tags
        .iter()
        .flat_map(|tag| tag_prefixes(tag).map(str::to_string))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// v0.6.21 (F2, B): the prune of the `tags` table, PROPORTIONAL TO THE NOTE.
///
/// The table is DERIVED from `note_tags` (v0.6.10, J1): a tag lives while a
/// note carries it or a descendant of it. Until now every prune compared the
/// WHOLE table with EVERY `note_tags` row, under a `LIKE` that no index
/// serves — T × N rows visited for each materialization, quadratic in a cell
/// where each note has a tag of its own: 2.5 s for one rewrite at 10 000
/// notes in the story cell (REPORT, v0.6.21).
///
/// Only a road that DELETES `note_tags` rows can orphan a tag, and only the
/// tags THOSE rows carried, with their prefixes. Every such road reads them
/// first ([`tags_carried_by`]) and, once its rows are gone, hands them here:
/// each candidate costs one lookup on `idx_note_tags_tag`
/// ([`TAG_STILL_CARRIED`]) — O(k log N), k the tags of the note.
///
/// The comparison is the index's, BINARY — like `note_tags.tag = ?` and the
/// unique `tags.name` everywhere else. The `LIKE` it replaces was
/// case-insensitive for ASCII: after the purge of a note tagged `Arg/x`, a
/// note tagged `arg/y` kept `Arg` alive in the live state while the replay
/// of the redacted log, which never recreates the purged note's tags, had
/// it not — and `verify` failed (tests/tags_derived.rs).
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn prune_tags(tx: &Transaction<'_>, candidates: &[String]) -> Result<(), CellError> {
    for tag in candidates {
        let still: i64 = tx
            .prepare_cached(TAG_STILL_CARRIED)?
            .query_row([tag], |r| r.get(0))?;
        if still == 0 {
            tx.execute("DELETE FROM tags WHERE name = ?1", [tag])?;
        }
    }
    Ok(())
}

/// v0.6.21 (F2, B): does any note carry `?1`, or a descendant of it? One
/// lookup on `idx_note_tags_tag`, in its two halves: the exact tag, and the
/// descendants by range — `'/'` comes right before `'0'`, so every
/// `tag/…` sorts inside `[tag || '/', tag || '0')` and the index serves
/// it (`MULTI-INDEX OR`: two searches, no scan).
const TAG_STILL_CARRIED: &str = "SELECT EXISTS(
    SELECT 1 FROM note_tags nt
    WHERE nt.tag = ?1 OR (nt.tag >= ?1 || '/' AND nt.tag < ?1 || '0'))";

/// The materializer's reindex: for a note whose FTS row was just DELETED
/// (the rematerialization's delete-first), so there is no old row whose
/// exact values an external-content delete would have to repeat.
pub(crate) fn reindex_note_row(tx: &Transaction<'_>, id: &Ulid) -> Result<(), CellError> {
    reindex_note(tx, id, None)
}

/// Bring a note out of the bin for the write that holds its lapide (DESIGN
/// §4.3: «una modifica successiva alla lapide la riapre solo se la sua
/// `base` è la lapide stessa»). v0.6.24: **to the state the note had
/// BEFORE its lapide** — read where the replay writes it, in the
/// photograph the lapide itself took at its own place in the total order
/// ([`super::material::status_before_the_lapide`]). Until the v0.6.23 the
/// row flipped to `active` (the quarantine for an `external` note): a
/// state COMPUTED from the confidence, not derived — and a `stated` note a
/// hand had put in quarantine came out of it with a body write and no
/// decision after its entry (M3, `open-defects.txt` of the v0.6.24). The
/// lapide is not undone here: the writes it beat stay beaten, the ones it
/// rolled back stay gone; only the status it found comes back. Version and
/// history do not move: the write that reopens is the one that counts
/// them. Both carriers of the status move together: the column the queries
/// filter on, and the header JSON the note is rebuilt from.
pub(crate) fn reopen_tombstone(
    tx: &Transaction<'_>,
    id: &Ulid,
    status: Status,
) -> Result<(), CellError> {
    let Some(row) = read_note(tx, id)? else {
        return Ok(());
    };
    let mut header: Value = serde_json::from_str(
        &tx.query_row(
            "SELECT frontmatter_json FROM notes WHERE id = ?1",
            [id.to_string()],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_default(),
    )
    .unwrap_or_else(|_| row.note.to_json());
    if let Value::Object(map) = &mut header {
        map.insert("status".into(), Value::String(status.as_str().into()));
    }
    tx.execute(
        "UPDATE notes SET status = ?2, frontmatter_json = ?3 WHERE id = ?1",
        rusqlite::params![id.to_string(), status.as_str(), canonical_json(&header)],
    )?;
    Ok(())
}

/// v0.6.24: the reopen a write performs itself, with no materializer
/// before it — a LOCAL patch over the lapide its author holds
/// ([`apply_patch`]). Same word as the materializer's: the status the note
/// had before the lapide, from the set; the computed state of the v0.6.22
/// only where no photograph is left to read (a cell an older engine
/// compacted before the rule).
pub(crate) fn reopen_over_the_lapide(
    tx: &Transaction<'_>,
    id: &Ulid,
    op: &Op,
) -> Result<(), CellError> {
    let status = match super::material::status_before_the_lapide(tx, id, op)? {
        Some(status) => status,
        None => {
            let external = read_note(tx, id)?
                .is_some_and(|row| row.note.confidence == crate::format::Confidence::External);
            if external {
                Status::Quarantined
            } else {
                Status::Active
            }
        }
    };
    reopen_tombstone(tx, id, status)
}

pub(crate) fn reindex_note(
    tx: &Transaction<'_>,
    id: &Ulid,
    old: Option<&NoteRow>,
) -> Result<(), CellError> {
    let Some(row) = read_note(tx, id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    let analysis = body::analyze(&row.note.body)
        .map_err(|e| CellError::Invalid(format!("note {id} body: {e}")))?;
    // v0.6.21 (F2, B): what the note carries NOW, read before its
    // `note_tags` rows go — a tag this reindex drops may be nobody's
    let carried = tags_carried_by(tx, id)?;

    // --- FTS: drop the old row first (values as inserted), then rebuild.
    // Each index holds exactly the notes its side of the status split owns:
    // a delete for a rowid that is not there corrupts FTS5's internal
    // accounting (the "database disk image is malformed" error it raises is
    // not a no-op — one delete later the row refuses to leave the index).
    // v0.6 (P1): the presence is CHECKED, not assumed — a reopened tombstone
    // is an active row with no index entry, and the purge's own guard
    // becomes the one discipline everywhere.
    if let Some(old) = old
        && let Some(idx) = index_for(old.note.status)
    {
        let table = idx.table();
        let in_index: i64 = tx
            .prepare_cached(&format!(
                "SELECT COUNT(*) FROM {table}_docsize WHERE id = ?1"
            ))?
            .query_row([old.rowid], |r| r.get(0))?;
        if in_index > 0 {
            fts_delete(
                tx,
                idx,
                old.rowid,
                old.note.title.as_deref().unwrap_or(""),
                &old.body_norm,
                &old.tags_text,
            )?;
        }
    }
    // --- tags tables
    tx.prepare_cached("DELETE FROM note_tags WHERE note_id = ?1")?
        .execute([id.to_string()])?;
    let mut all_tags = row.note.tags.clone();
    for t in &analysis.tags {
        if !all_tags.contains(t) {
            all_tags.push(t.clone());
        }
    }
    for tag in &all_tags {
        tx.prepare_cached("INSERT INTO note_tags (note_id, tag) VALUES (?1, ?2)")?
            .execute(rusqlite::params![id.to_string(), tag])?;
        // Ancestor chain: casa/milano/duomo -> casa, casa/milano.
        let mut prefix = String::new();
        let segments: Vec<&str> = tag.split('/').collect();
        for (i, seg) in segments.iter().enumerate() {
            if i > 0 {
                prefix.push('/');
            }
            prefix.push_str(seg);
            let parent = if i == 0 {
                None
            } else {
                Some(segments[..i].join("/"))
            };
            tx.prepare_cached(
                "INSERT INTO tags (name, parent) VALUES (?1, ?2)
                 ON CONFLICT(name) DO NOTHING",
            )?
            .execute(rusqlite::params![prefix, parent])?;
        }
    }
    // --- tags_text twin + FTS insert with the same deterministic value.
    let tags_text = fts_tags_value(&all_tags);
    tx.prepare_cached("UPDATE notes SET tags_text = ?2 WHERE id = ?1")?
        .execute(rusqlite::params![id.to_string(), tags_text])?;
    if let Some(idx) = index_for(row.note.status) {
        fts_insert(
            tx,
            idx,
            row.rowid,
            row.note.title.as_deref().unwrap_or(""),
            &row.body_norm,
            &tags_text,
        )?;
    }

    // --- entities and edges
    tx.prepare_cached("DELETE FROM edges WHERE note_id = ?1 AND id LIKE 'd%'")?
        .execute([id.to_string()])?;
    // Passages carry third-party document text: body `[[links]]` never create
    // entities or `mentions` edges — only explicit `## Relations` entries
    // (such as `part_of:: [[<document title>]]`) declare graph endpoints.
    let mut names: Vec<String> = if row.note.note_type == crate::format::NoteType::Passage {
        Vec::new()
    } else {
        analysis.links.clone()
    };
    for r in &analysis.relations {
        if !names.contains(&r.dst) {
            names.push(r.dst.clone());
        }
    }
    if let Some(subject) = row.note.subject_entity()
        && !names.contains(&subject)
    {
        names.push(subject.clone());
    }
    for name in &names {
        ensure_entity(tx, name)?;
    }
    if let Some(subject) = row.note.subject_entity() {
        tx.prepare_cached("UPDATE entities SET note_id = ?1 WHERE name = ?2 COLLATE NOCASE")?
            .execute(rusqlite::params![id.to_string(), subject])?;
    }
    // the derived edges, from the one source of truth (v0.3.2, P0.2: the
    // same function verify re-derives them with, chain-only)
    for e in derived_edges_of(&row.note)? {
        tx.prepare_cached(
            "INSERT INTO edges (id, src, rel, dst, note_id, valid_from, valid_to, confidence, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute(rusqlite::params![
            e.id,
            e.src,
            e.rel,
            e.dst,
            id.to_string(),
            e.valid_from,
            e.valid_to,
            e.confidence,
            e.status,
        ])?;
    }
    // v0.6.21 (F2, B): the tags the note no longer carries — nobody's,
    // unless another note has them or a descendant of them
    let still_here: std::collections::HashSet<String> = all_tags
        .iter()
        .flat_map(|tag| tag_prefixes(tag).map(str::to_string))
        .collect();
    let gone: Vec<String> = with_prefixes(&carried)
        .into_iter()
        .filter(|tag| !still_here.contains(tag))
        .collect();
    prune_tags(tx, &gone)?;
    Ok(())
}

/// One derived (declared) edge of a note, exactly as `reindex_note` writes
/// it (v0.3.2, P0.2): the single source of truth for the `edges` rows a
/// note declares, so that `verify` can re-derive them without a replay.
pub(crate) struct DerivedEdge {
    /// Deterministic id (`d…`).
    pub id: String,
    /// Source endpoint.
    pub src: String,
    /// Relation.
    pub rel: String,
    /// Destination endpoint.
    pub dst: String,
    /// Validity start as stored.
    pub valid_from: Option<String>,
    /// Validity end as stored.
    pub valid_to: Option<String>,
    /// The note's confidence.
    pub confidence: String,
    /// The note's status.
    pub status: String,
}

/// The derived edges of a note: its mentions and its relations, with the
/// note's validity, confidence and status (the same deterministic analysis
/// `reindex_note` applies).
pub(crate) fn derived_edges_of(note: &Note) -> Result<Vec<DerivedEdge>, CellError> {
    let analysis = body::analyze(&note.body)
        .map_err(|e| CellError::Invalid(format!("note {} body: {e}", note.id)))?;
    let vf = valid_to_db(&note.valid_from);
    let vt = valid_to_db(&note.valid_to);
    let mut out = Vec::new();
    // Mention edges: note -> entity (never for passages: body `[[links]]`
    // inside document text do not populate the graph).
    if note.note_type != crate::format::NoteType::Passage {
        for name in &analysis.links {
            out.push(DerivedEdge {
                id: derived_edge_id(&note.id, &format!("mentions:{name}")),
                src: format!("note:{}", note.id),
                rel: "mentions".into(),
                dst: name.clone(),
                valid_from: vf.clone(),
                valid_to: vt.clone(),
                confidence: note.confidence.as_str().into(),
                status: note.status.as_str().into(),
            });
        }
    }
    // Relation edges: subject entity (or the note) -> entity.
    for r in &analysis.relations {
        let src = note
            .subject_entity()
            .unwrap_or_else(|| format!("note:{}", note.id));
        let rvf = r
            .from
            .as_ref()
            .map(|v| v.to_db_string())
            .or_else(|| vf.clone());
        let rvt =
            r.to.as_ref()
                .map(|v| v.to_db_string())
                .or_else(|| vt.clone());
        out.push(DerivedEdge {
            id: derived_edge_id(&note.id, &format!("{}:{}", r.rel, r.dst)),
            src,
            rel: r.rel.clone(),
            dst: r.dst.clone(),
            valid_from: rvf,
            valid_to: rvt,
            confidence: note.confidence.as_str().into(),
            status: note.status.as_str().into(),
        });
    }
    Ok(out)
}

/// Deterministic id for a derived edge.
fn derived_edge_id(note_id: &Ulid, salt: &str) -> String {
    let h = blake3::hash(format!("{}:{salt}", note_id).as_bytes());
    format!("d{}", &h.to_hex()[..24])
}

/// Deterministic id for an entity.
pub fn entity_id(name: &str) -> String {
    let h = blake3::hash(name.to_lowercase().as_bytes());
    format!("e{}", &h.to_hex()[..24])
}

fn ensure_entity(tx: &Transaction<'_>, name: &str) -> Result<(), CellError> {
    tx.prepare_cached(
        "INSERT INTO entities (id, name) VALUES (?1, ?2)
         ON CONFLICT(name) DO NOTHING",
    )?
    .execute(rusqlite::params![entity_id(name), name])?;
    Ok(())
}

/// v0.6.24: does the set close `old` over `new` with a `supersede`
/// operation? Then the row between them is that operation's word, in the
/// old side's half — never the new note's declared list (`apply_put`).
fn a_supersede_closes(tx: &Transaction<'_>, new: &Ulid, old: &Ulid) -> Result<bool, CellError> {
    let n: i64 = tx.query_row(
        "SELECT COUNT(*) FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE o.kind = 'supersede' AND o.note_id = ?1 AND oo.object = ?2",
        rusqlite::params![old.to_string(), format!("note:{new}")],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn apply_put(
    tx: &Transaction<'_>,
    op: &Op,
    note: &Note,
    as_proposal: bool,
) -> Result<Applied, CellError> {
    if note.status == Status::Deleted {
        return Err(CellError::Invalid(
            "use delete_note for tombstones, not put".into(),
        ));
    }
    if as_proposal {
        // v0.7.0 (tappa 3): a write the actor could not land but could
        // propose — the machine that already exists, `apply_propose`: the
        // note is born quarantined with its queue row, and leaves the queue
        // only by a decision (M3). It does not REWRITE: a note that lives
        // here stays as it is (the way is `propose` in mode `supersede`),
        // exactly as a proposal whose note exists.
        if read_note(tx, &note.id)?.is_some() {
            return Ok(Applied::Held {
                words: format!(
                    "op {}: the note {} lives: a proposal is born, it does not rewrite",
                    op.op_id, note.id
                ),
            });
        }
        let mut proposal = note.clone();
        proposal.status = Status::Quarantined;
        write_note(tx, &proposal, false, false)?;
        reindex_note(tx, &proposal.id, None)?;
        super::grants_effect::queue_row_of(tx, op, &proposal.id, None)?;
        return Ok(Applied::Whole);
    }
    let old = read_note(tx, &note.id)?;
    let mut note = note.clone();
    // Adding or editing a document/passage from a human surface (`user@cli`,
    // `user@app`, …) is itself the decision (design § 9-bis): `document` and
    // `passage` notes may be born `active` (and stay `active` on human
    // rewrites) with `confidence: external`. A rewrite still never promotes
    // a quarantined note, and an agent can never write an active `external`
    // document or passage.
    let human_doc_active = note.note_type.is_document_type()
        && super::conflicts::classify_actor(&op.actor) == super::conflicts::ActorClass::Human;
    // v0.6.22: the first word of what the context did not allow
    let mut found = None;
    let mut allow_external_active = human_doc_active && old.is_none();
    if let Some(row) = &old {
        // v0.4.1 (P0.1): a rewrite PRESERVES the note's state — the state
        // changes only through `set_status`, `confirm`, `delete` (and the
        // other operations of the lifecycle: since v0.6.14 the `restore`
        // brings the content back and leaves it). The one exception is the quarantine: a new version
        // with `external` confidence brings an active note to quarantine,
        // never the opposite. Every caller builds the note it wants; this
        // is the single place that decides, so the CLI, the vault sync and
        // the Node binding all inherit it (and so does the replay).
        //
        // v0.6 (P1): a rewrite whose author had SEEN the lapide reopens the
        // note (their base is the tombstone); one that did not see it is
        // held back by the materializer, and the lapide wins.
        // v0.4.1 (P0.1): a rewrite PRESERVES the note's state — and a
        // tombstone is not resurrected (restore it first). The reopen rule
        // of v0.6 (P1) lives in the materializer, for the arriving write
        // whose `base` is the lapide.
        //
        // v0.6.22: a rewrite that asks for another state lands with its
        // TEXT and keeps the state it finds — an operation loses the
        // effect the context does not allow, never the text. The word of
        // the refusal a LOCAL creation answers comes back with it.
        let preserved = if row.note.status == Status::Active
            && note.confidence == crate::format::Confidence::External
            && !human_doc_active
        {
            Status::Quarantined
        } else {
            row.note.status
        };
        if note.status != preserved {
            found = Some(format!(
                "a rewrite preserves the note's state (`{}` requested, `{}` is \
                 the state): use `setStatus`, `confirm` or `delete` to change it",
                note.status.as_str(),
                preserved.as_str(),
            ));
        }
        note.status = preserved;
        if human_doc_active && note.status == Status::Active {
            allow_external_active = true;
        }
        // a superseded note must keep a closed validity, and the rewrite of
        // one does not carry it: keep the closing the old version had
        if row.note.status == Status::Superseded && note.valid_to.is_none() {
            note.valid_to = row.note.valid_to;
        }
        // v0.6.22: the rewrite makes a closed note `external`, and a
        // closed note is never `external` (the rule of `write_note`): the
        // confidence stays the row's, the text is the rewrite's
        if note.confidence == crate::format::Confidence::External
            && !matches!(note.status, Status::Quarantined | Status::Deleted)
            && !(allow_external_active && note.status == Status::Active)
        {
            note.confidence = row.note.confidence;
            found = found.or_else(|| Some(EXTERNAL_WORDS.to_string()));
        }
        // v0.4.1 (P1.4): the birth date belongs to the NOTE, not to the
        // version — a rewrite keeps it; the edit time (`updated_at`) moves
        note.created_at = row.note.created_at;
        snapshot(tx, &note.id, row.version, &op.op_id)?;
    }
    write_note(tx, &note, old.is_some(), allow_external_active)?;
    reindex_note(tx, &note.id, old.as_ref())?;
    for old_id in &note.supersedes {
        // v0.6.24: a pair the set closes with a `supersede` operation is
        // the OLD side's word alone (`apply_supersede`, at the closing's
        // place). The declared list is the note's claim, and that closing
        // may have been held — the old note in the bin at its place: the
        // row written here came back at every rewrite of the new note (the
        // backfill of a device, a rebuild), after the old side's replay
        // had taken it (the hunt's seed `6272777031475219297`: the live
        // state and its reconstruction disagreed on the row)
        if a_supersede_closes(tx, &note.id, old_id)? {
            continue;
        }
        tx.execute(
            "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
            rusqlite::params![note.id.to_string(), old_id.to_string()],
        )?;
    }
    Ok(Applied::trimmed(found))
}

fn apply_patch(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad id", op.op_id)))?;
    let Some(old) = read_note(tx, &id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    // v0.6 (P1): a PATCH whose author had SEEN the lapide reopens the
    // note — and a local author always has (their base is the tombstone).
    // A patch that did not see it never reaches this line on the arrival
    // path: the materializer's tombstone rule holds it back, and the lapide
    // wins. A tombstone has no FTS row (the index's discipline), so the
    // reindex below must not try to delete one: the note re-enters the
    // index as if new. A full REWRITE (`put`) of a tombstone stays a usage
    // error — the way back is `setStatus` (or this patch, with the lapide
    // as its base). v0.6.14 (N2): no longer `restore`, which brings the
    // content back and leaves the state. v0.6.24: the reopen is to the
    // state the note had BEFORE the lapide (`reopen_over_the_lapide`) — a
    // quarantined note comes back quarantined, not `active`.
    let mut reopened = false;
    let old = if old.note.status == Status::Deleted {
        reopened = true;
        reopen_over_the_lapide(tx, &id, op)?;
        read_note(tx, &id)?.ok_or_else(|| CellError::NoteNotFound(id.to_string()))?
    } else {
        old
    };
    snapshot(tx, &id, old.version, &op.op_id)?;
    let set = op
        .body
        .as_ref()
        .and_then(|b| b.get("set"))
        .and_then(Value::as_object)
        .ok_or_else(|| CellError::Invalid(format!("op {} misses `set`", op.op_id)))?;
    let get_s = |k: &str| set.get(k).and_then(Value::as_str);
    let mut note = old.note.clone();
    // v0.6.22: the words of what the context did not allow
    let mut found = None;
    if let Some(v) = set.get("title") {
        note.title = v.as_str().map(String::from);
    }
    if let Some(v) = get_s("body") {
        note.body = v.to_string();
    }
    if let Some(v) = set.get("tags") {
        note.tags = v
            .as_array()
            .ok_or_else(|| CellError::Invalid("`tags` must be a list".into()))?
            .iter()
            .map(|x| {
                x.as_str()
                    .map(String::from)
                    .ok_or_else(|| CellError::Invalid("`tags` must contain strings".into()))
            })
            .collect::<Result<Vec<_>, _>>()?;
    }
    if let Some(v) = set.get("scope") {
        note.scope = v.as_str().map(String::from);
    }
    if let Some(v) = get_s("lang") {
        note.lang = Some(
            crate::format::Lang::parse(v)
                .map_err(|e| CellError::Invalid(format!("bad `lang`: {e}")))?,
        );
    }
    if let Some(v) = get_s("source") {
        note.source = v.to_string();
    }
    if let Some(v) = get_s("confidence") {
        note.confidence = crate::format::Confidence::parse(v)
            .map_err(|e| CellError::Invalid(format!("bad `confidence`: {e}")))?;
        if note.confidence == crate::format::Confidence::External {
            note.status = Status::Quarantined;
        }
    }
    if let Some(v) = set.get("valid_from") {
        note.valid_from = v
            .as_str()
            .map(Validity::parse)
            .transpose()
            .map_err(|e| CellError::Invalid(format!("bad `valid_from`: {e}")))?;
    }
    if let Some(v) = set.get("valid_to") {
        note.valid_to = v
            .as_str()
            .map(Validity::parse)
            .transpose()
            .map_err(|e| CellError::Invalid(format!("bad `valid_to`: {e}")))?;
    }
    if let Some(v) = set.get("x") {
        note.extensions =
            v.as_array()
                .ok_or_else(|| CellError::Invalid("`x` must be an array of pairs".into()))?
                .iter()
                .map(|pair| {
                    let arr = pair.as_array().filter(|a| a.len() == 2).ok_or_else(|| {
                        CellError::Invalid("`x` must be [key, value] pairs".into())
                    })?;
                    let k = arr[0]
                        .as_str()
                        .ok_or_else(|| CellError::Invalid("`x` keys must be strings".into()))?;
                    let val = crate::format::yaml::YamlValue::from_json(&arr[1])
                        .map_err(|e| CellError::Invalid(format!("bad `x` value: {e}")))?;
                    Ok((k.to_string(), val))
                })
                .collect::<Result<Vec<_>, CellError>>()?;
    }
    note.updated_at = crate::format::At::parse(&body_str(op, "updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `updated_at`: {e}")))?;
    // v0.6.22: the two rules of the row (`write_note`), met by a patch
    // that did not see the state. The operation loses the effect the
    // context does not allow, never the text: the fields land, and —
    //   • a CONFIRMED `external` note (active, and the patch leaves it
    //     `external`) keeps its state, as a `restore` does since v0.6.14:
    //     it promotes nothing. (A patch that makes a note `external`
    //     quarantines it above, whatever it was.)
    //   • a CLOSED note keeps its closing: a validity the patch clears
    //     stays, as a rewrite's does.
    // A LOCAL creation answers the words of `write_note` for the same
    // patch: they come back with the application.
    let confirmed_external = old.note.status == Status::Active
        && old.note.confidence == crate::format::Confidence::External
        && note.confidence == crate::format::Confidence::External;
    if confirmed_external {
        found = Some(EXTERNAL_WORDS.to_string());
    }
    if note.status == Status::Superseded && note.valid_to.is_none() {
        let Some(closing) = old.note.valid_to else {
            // a closed row without a closing: no engine writes one
            return Err(CellError::Invalid(
                "a `superseded` note must have `valid_to` (use `supersede`)".into(),
            ));
        };
        note.valid_to = Some(closing);
        found = found.or_else(|| {
            Some("a `superseded` note must have `valid_to` (use `supersede`)".to_string())
        });
    }
    write_note(tx, &note, true, confirmed_external)?;
    reindex_note(tx, &id, if reopened { None } else { Some(&old) })?;
    Ok(Applied::trimmed(found))
}

fn apply_set_status(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad id", op.op_id)))?;
    let status = Status::parse(&body_str(op, "status")?)
        .map_err(|e| CellError::Invalid(format!("bad `status`: {e}")))?;
    let updated_at = crate::format::At::parse(&body_str(op, "updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `updated_at`: {e}")))?;
    let Some(old) = read_note(tx, &id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    match status {
        // v0.6.22: where the note is `external` the status has no effect —
        // it stays in the log; a LOCAL creation answers the words
        Status::Active if old.note.confidence == crate::format::Confidence::External => {
            return Ok(Applied::Held {
                words: "an `external` note reaches `active` only through `confirm`".into(),
            });
        }
        Status::Superseded => {
            return Err(CellError::Invalid(
                "use `supersede` to mark a note superseded".into(),
            ));
        }
        Status::Deleted => {
            return Err(CellError::Invalid(
                "use `delete_note` for tombstones".into(),
            ));
        }
        _ => {}
    }
    snapshot(tx, &id, old.version, &op.op_id)?;
    let mut note = old.note.clone();
    note.status = status;
    note.updated_at = updated_at;
    write_note(tx, &note, true, false)?;
    reindex_note(tx, &id, Some(&old))?;
    Ok(Applied::Whole)
}

fn apply_supersede(
    tx: &Transaction<'_>,
    op: &Op,
    scope: Scope,
    as_proposal: bool,
) -> Result<Applied, CellError> {
    let old_id = Ulid::from_string(&body_str(op, "old_id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad old_id", op.op_id)))?;
    // A `purge` of the new note censors this body: the new note's content
    // is gone, the closing of the old note's validity stays replayable.
    // The old side alone — the new note does not materialize at all.
    // v0.6.10 (J1): this branch is the INCREMENTAL order's road — a
    // replay that walks the log in seq order meets the censored
    // supersede BEFORE the purge that censored it, and the dominance
    // cannot see a purge that has not arrived yet. Whatever this branch
    // closes here, the purge's own application takes back: it
    // rematerializes the old note with the dominance in force, and the
    // dominated supersede closes nothing (the fast path and every
    // rematerialization AFTER the purge skip the whole operation).
    if op
        .body
        .as_ref()
        .is_some_and(|b| b.get("note") == Some(&Value::Null))
    {
        if !scope.wants(&old_id) {
            return Ok(Applied::Whole);
        }
        let valid_to = Validity::parse(&body_str(op, "valid_to")?)
            .map_err(|e| CellError::Invalid(format!("bad `valid_to`: {e}")))?;
        let old_updated_at = crate::format::At::parse(&body_str(op, "old_updated_at")?)
            .map_err(|e| CellError::Invalid(format!("bad `old_updated_at`: {e}")))?;
        let Some(old_row) = read_note(tx, &old_id)? else {
            return Ok(Applied::Whole); // the old note is gone too (both purged)
        };
        // v0.6.24: a lapide does not close (the rule of the whole branch
        // below): the half photographs what it found and keeps its slot
        if old_row.note.status == Status::Deleted {
            hold_the_closing(tx, &old_id, &old_row, op)?;
            return Ok(Applied::Held {
                words: LAPIDE_WORDS.to_string(),
            });
        }
        snapshot(tx, &old_id, old_row.version, &op.op_id)?;
        let mut old = old_row.note.clone();
        old.status = Status::Superseded;
        old.valid_to = Some(valid_to);
        old.updated_at = old_updated_at;
        write_note(tx, &old, true, false)?;
        reindex_note(tx, &old_id, Some(&old_row))?;
        return Ok(Applied::Whole);
    }
    let new = note_from_body(op, "note")?;
    if as_proposal {
        // v0.7.0 (tappa 3): the correction the actor could not land but
        // could propose — a proposal in mode `supersede`: the new note is
        // born quarantined with its queue row, and the old note closes only
        // if the person accepts. The way the propose machine already works.
        if scope.wants(&new.id) && read_note(tx, &new.id)?.is_none() {
            let mut proposal = new.clone();
            proposal.status = Status::Quarantined;
            write_note(tx, &proposal, false, false)?;
            reindex_note(tx, &proposal.id, None)?;
            super::grants_effect::queue_row_of(tx, op, &proposal.id, Some(&old_id))?;
        }
        // v0.7.0 (the fine fase): the closing does not happen — and a copy
        // may hold the `supersedes` row from an application that ran BEFORE
        // the acts that make this write a proposal arrived (the device that
        // wrote it, granted by the set it held). The old side takes the row
        // back at the closing's place, as it does for a closing the lapide
        // holds (v0.6.24), so the row is a function of the set: found by
        // the golden cell `v0700`, two copies diverging on that row alone.
        if scope.wants(&old_id) {
            take_back_the_row(tx, &new.id, &old_id)?;
        }
        return Ok(Applied::Whole);
    }
    let valid_to = Validity::parse(&body_str(op, "valid_to")?)
        .map_err(|e| CellError::Invalid(format!("bad `valid_to`: {e}")))?;
    let old_updated_at = crate::format::At::parse(&body_str(op, "old_updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `old_updated_at`: {e}")))?;
    // The old note may be absent on a replay of a redacted log (its ops were
    // forgotten with its purge): the new note still exists in the live state,
    // so create it — without the closure and without the supersedes row,
    // which the purge removed in the live state too.
    let old_row = read_note(tx, &old_id)?;
    if old_row.is_none() {
        if !scope.wants(&new.id) {
            return Ok(Applied::Whole);
        }
        let new_old = read_note(tx, &new.id)?;
        if let Some(r) = &new_old {
            snapshot(tx, &new.id, r.version, &op.op_id)?;
        }
        write_note(tx, &new, new_old.is_some(), false)?;
        reindex_note(tx, &new.id, new_old.as_ref())?;
        return Ok(Applied::Whole);
    }
    let old_row = old_row.unwrap(/* checked above */);
    if new.id == old_id {
        return Err(CellError::Invalid("a note cannot supersede itself".into()));
    }
    // v0.6.22, PER HALF: an `external` note does not close (the rule of
    // `write_note`: only `confirm` takes it out of quarantine). The
    // closing — and the `supersedes` row, which was its work — is held;
    // the new note is its own content, and lives (the rule the purge
    // already follows, K1: another note's context never touches it). A
    // LOCAL creation answers the words of the rule.
    // v0.6.24: nor does a note in the bin (`LAPIDE_WORDS`) — the same
    // half, the same two carriers (the status and the row), the new note
    // living all the same.
    let external = old_row.note.confidence == crate::format::Confidence::External;
    let closing_words: Option<&'static str> = if external {
        Some(EXTERNAL_WORDS)
    } else if old_row.note.status == Status::Deleted {
        Some(LAPIDE_WORDS)
    } else {
        None
    };
    // 1. the new note — the new side: its own content, and nothing of the
    //    old note's. **The `supersedes` row is the old side's word alone**
    //    (v0.6.24). It used to be written by both halves, so that a copy
    //    rematerializing the new note alone would not lose it — and for
    //    that the new side had to know whether the closing had applied:
    //    the old note's row «as it is now» (its final state: a lapide
    //    written afterwards took the row away), then the old side's
    //    photograph (which the rollback of a later lapide overwrites, at
    //    the same version: the hunt's seed `10444437632848138666` — three
    //    devices without the row, one with it). Neither is the set's. The
    //    old side runs wherever the operation applies — on the fast path
    //    or in the old note's replay, on every copy — and decides there,
    //    at the closing's place; the new note's materialization keeps the
    //    row (`material::materialize_note_with`).
    if scope.wants(&new.id) {
        let new_old = read_note(tx, &new.id)?;
        if let Some(r) = &new_old {
            snapshot(tx, &new.id, r.version, &op.op_id)?;
        }
        write_note(tx, &new, new_old.is_some(), false)?;
        reindex_note(tx, &new.id, new_old.as_ref())?;
    }
    // 2. the old note closes — the old side. Here the row IS the old
    //    note's state at the closing's place: its replay applies the
    //    operations in the total order, and this is one of them.
    if scope.wants(&old_id)
        && let Some(words) = closing_words
    {
        // a copy may hold the row from an application that ran before
        // the note became `external`, or before the lapide that sorts
        // before this closing arrived: the old side's replay takes it
        // back, so the row is a function of the set
        take_back_the_row(tx, &new.id, &old_id)?;
        if old_row.note.status == Status::Deleted {
            hold_the_closing(tx, &old_id, &old_row, op)?;
        }
        return Ok(Applied::Held {
            words: words.to_string(),
        });
    }
    if scope.wants(&old_id) {
        snapshot(tx, &old_id, old_row.version, &op.op_id)?;
        let mut old = old_row.note.clone();
        old.status = Status::Superseded;
        old.valid_to = Some(valid_to);
        old.updated_at = old_updated_at;
        write_note(tx, &old, true, false)?;
        reindex_note(tx, &old_id, Some(&old_row))?;
        tx.execute(
            "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
            rusqlite::params![new.id.to_string(), old_id.to_string()],
        )?;
    }
    Ok(Applied::Whole)
}

/// v0.6.24: a closing that does not apply because the old side is in the
/// bin at its place — held like the closing of a purge-dominated half
/// (K1), and for the same reason it keeps its photograph and its version
/// slot (L1): where the closing was WRITTEN the old side was alive and
/// the closing applied and counted; a copy that receives the lapide first
/// counts the same, so that a `restore` written above the closing finds
/// their version on every copy.
fn hold_the_closing(
    tx: &Transaction<'_>,
    old_id: &Ulid,
    old_row: &NoteRow,
    op: &Op,
) -> Result<(), CellError> {
    snapshot(tx, old_id, old_row.version, &op.op_id)?;
    super::material::consume_version_slot(tx, old_id)?;
    Ok(())
}

fn apply_delete(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad id", op.op_id)))?;
    let updated_at = crate::format::At::parse(&body_str(op, "updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `updated_at`: {e}")))?;
    let Some(old) = read_note(tx, &id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    snapshot(tx, &id, old.version, &op.op_id)?;
    let mut note = old.note.clone();
    note.status = Status::Deleted;
    note.updated_at = updated_at;
    write_note(tx, &note, true, false)?;
    reindex_note(tx, &id, Some(&old))?;
    // A tombstone has no vectors, in any model (derived data: the delete is
    // the single authority, no later sweep needed).
    super::vectors::delete_note_vectors(tx, &id)?;
    Ok(Applied::Whole)
}

/// v0.6.14 (N2): the fields of [`Note`] the `restore` brings back — the
/// CONTENT of the version, the text and what the text declares. This and
/// [`RESTORE_KEPT_FIELDS`] are the ONE list of the fields, written here,
/// beside the operation that reads it; the test `restore_content.rs`
/// holds them against the struct: a field of `Note` in neither fails it.
pub const RESTORE_CONTENT_FIELDS: &[(&str, &str)] = &[
    (
        "note_type",
        "what the note is — a fact, a person, a place: the text says it",
    ),
    ("title", "the title the text carries in its frontmatter"),
    ("body", "the text itself"),
    (
        "tags",
        "the classification the text carries in its frontmatter",
    ),
    ("scope", "who the text is for: a field of the content"),
    (
        "lang",
        "the language the text is written in (the override of the stemmer)",
    ),
    ("valid_from", "the validity the content declares"),
    (
        "valid_to",
        "the validity the content declares — EXCEPT on a closed note, where \
         the field is the CLOSING and stays: the lifecycle's, as `apply_put` \
         keeps it",
    ),
    ("extensions", "the `x-*` frontmatter, in file order"),
];

/// v0.6.14 (N2): the fields the `restore` LEAVES — the lifecycle and the
/// provenance. The lifecycle is a state machine and only the operations
/// made for it move it (`supersede`, `decide`, `revert_decision`,
/// `set_status`, `confirm`, `delete`, `purge`); a restore that copied the
/// state produced what no lifecycle operation makes — a note closed with
/// no closing row, a quarantined note read as active — and every rule on
/// the closings had to guess (the v0.6.13 declaration, seed
/// `11895058361907748327`).
pub const RESTORE_KEPT_FIELDS: &[(&str, &str)] = &[
    (
        "id",
        "the note's identity: a restore is of the note, never of another",
    ),
    ("status", "the lifecycle's state"),
    (
        "confidence",
        "how the cell came to hold the text (stated, inferred, external): it \
         decides the visibility together with the status, and is the \
         lifecycle's",
    ),
    (
        "supersedes",
        "the closing relation: the work of the supersede that made the note",
    ),
    (
        "source",
        "PROVENANCE: who or what the note comes from — the proposer stamps it, \
         the import stamps the path. A property of the note's existence, set \
         at birth, which no rule reads as version content",
    ),
    (
        "created_at",
        "the birth date belongs to the NOTE, not to the version (the rule of \
         `apply_put`)",
    ),
    (
        "updated_at",
        "the restore's own stamp, like every operation that writes",
    ),
];

/// v0.6.14 (N2): the content of `version` onto `note` — and nothing else.
/// The restore is the `git revert` of a file: the text comes back, the
/// branches stay.
fn apply_restored_content(note: &mut Note, version: &Note) {
    note.note_type = version.note_type;
    note.title = version.title.clone();
    note.body = version.body.clone();
    note.tags = version.tags.clone();
    note.scope = version.scope.clone();
    note.lang = version.lang;
    note.valid_from = version.valid_from;
    // a closed note keeps its CLOSING: there `valid_to` is the lifecycle's
    if note.status != Status::Superseded {
        note.valid_to = version.valid_to;
    }
    note.extensions = version.extensions.clone();
}

fn apply_restore(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad id", op.op_id)))?;
    let version: i64 = op
        .body
        .as_ref()
        .and_then(|b| b.get("version"))
        .and_then(Value::as_i64)
        .ok_or_else(|| CellError::Invalid(format!("op {} misses `version`", op.op_id)))?;
    let updated_at = crate::format::At::parse(&body_str(op, "updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `updated_at`: {e}")))?;
    let snap: String = tx
        .query_row(
            "SELECT snapshot_json FROM note_versions WHERE note_id = ?1 AND version = ?2",
            rusqlite::params![id.to_string(), version],
            |r| r.get(0),
        )
        .map_err(|_| CellError::VersionNotFound(id.to_string(), version))?;
    let restored = Note::from_json(
        &serde_json::from_str(&snap)
            .map_err(|e| CellError::Db(format!("corrupt snapshot for {id} v{version}: {e}")))?,
    )
    .map_err(|e| CellError::Db(format!("corrupt snapshot for {id} v{version}: {e}")))?;
    let Some(old) = read_note(tx, &id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    snapshot(tx, &id, old.version, &op.op_id)?;
    // v0.6.14 (N2): the CONTENT of the version comes back over the note
    // as it stands; its state, its confidence, its provenance stay. The
    // old rule wrote the whole photograph and produced states no
    // lifecycle operation makes (a note closed with no closing row).
    let mut note = old.note.clone();
    apply_restored_content(&mut note, &restored);
    note.updated_at = updated_at;
    // a note `confirm` already promoted is active AND external: the
    // restore preserves that state — it does not promote anything
    let promoted = old.note.status == Status::Active
        && old.note.confidence == crate::format::Confidence::External;
    write_note(tx, &note, true, promoted)?;
    reindex_note(tx, &id, Some(&old))?;
    Ok(Applied::Whole)
}

fn apply_link(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let e = op
        .body
        .as_ref()
        .and_then(|b| b.get("edge"))
        .ok_or_else(|| CellError::Invalid(format!("op {} misses `edge`", op.op_id)))?;
    let get_s = |k: &str| -> Result<String, CellError> {
        e.get(k)
            .and_then(Value::as_str)
            .map(String::from)
            .ok_or_else(|| CellError::Invalid(format!("edge misses `{k}`")))
    };
    let id = get_s("id")?;
    let src = get_s("src")?;
    let rel = get_s("rel")?;
    let dst = get_s("dst")?;
    // Entity endpoints are created implicitly; note endpoints must exist.
    for endpoint in [&src, &dst] {
        if let Some(note_id) = endpoint.strip_prefix("note:") {
            let n: i64 =
                tx.query_row("SELECT COUNT(*) FROM notes WHERE id = ?1", [note_id], |r| {
                    r.get(0)
                })?;
            if n == 0 {
                return Err(CellError::NoteNotFound(note_id.to_string()));
            }
        } else {
            ensure_entity(tx, endpoint)?;
        }
    }
    // A manual edge is born with the status of the note it cites (when it
    // cites one): visibility must be coherent from the first moment, not only
    // after the note's next write.
    let cited = e.get("note_id").and_then(Value::as_str);
    let status = match cited {
        Some(note_id) => tx
            .query_row("SELECT status FROM notes WHERE id = ?1", [note_id], |r| {
                r.get::<_, String>(0)
            })
            .unwrap_or_else(|_| "active".to_string()),
        None => "active".to_string(),
    };
    tx.execute(
        "INSERT INTO edges (id, src, rel, dst, note_id, valid_from, valid_to, confidence, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            id,
            src,
            rel,
            dst,
            cited,
            e.get("valid_from").and_then(Value::as_str),
            e.get("valid_to").and_then(Value::as_str),
            e.get("confidence")
                .and_then(Value::as_str)
                .unwrap_or("stated"),
            status,
        ],
    )?;
    Ok(Applied::Whole)
}

fn apply_unlink(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = body_str(op, "edge_id")?;
    let n = tx.execute("DELETE FROM edges WHERE id = ?1", [&id])?;
    if n == 0 {
        // v0.6.22: the edge is not here to be removed — it is gone
        // already (a hand removed it first), and the operation stays in
        // the log without effect. An edge that has not ARRIVED yet never
        // reaches this line: the materializer keeps the unlink waiting
        // (`material.rs`). A LOCAL creation answers the words.
        return Ok(Applied::Held {
            words: format!("edge `{id}` not found"),
        });
    }
    Ok(Applied::Whole)
}

/// (v0.6.6, F3; v0.6.7, G1) How many rows of the note's family — itself
/// and its conflict copies, the same transitive closure
/// `purge_conflict_copies` walks — sit in the HIDDEN index right now.
/// The purge's disk hygiene optimizes that index only when this is
/// non-zero OR the dirty bit is lit: an index the cell never wrote to
/// holds none of the purged stems and merging its segments is pure cost
/// (the 10 000-note probe measured it, REPORT §v0.6.6), but a row that
/// LEFT the index leaves its stems behind until a merge — the count
/// looks at today's state, the roots are history, and the bit is the
/// history's one-row memory. Counted BEFORE the purge op: the FTS
/// `delete` leaves a tombstone the count could no longer see.
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn hidden_rows_in_family(conn: &Connection, id: &Ulid) -> Result<i64, CellError> {
    conn.query_row(
        "WITH RECURSIVE fam(id) AS (
             SELECT ?1
             UNION
             SELECT cc.copy_id FROM conflict_copies cc JOIN fam ON cc.original_id = fam.id
         )
         SELECT COUNT(*) FROM fam f
         JOIN notes n ON n.id = f.id
         JOIN notes_fts_hidden_docsize h ON h.id = n.rowid",
        [id.to_string()],
        |r| r.get(0),
    )
    .map_err(CellError::from)
}

/// (v0.6.7, G3) The ids of the note's FAMILY — itself and its conflict
/// copies, transitively, the same closure `purge_conflict_copies` walks
/// and the purge takes with it. Read BEFORE the purge op: afterwards the
/// rows are gone, and the earned `scrubbed` check needs the names.
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn family_of(conn: &Connection, id: &Ulid) -> Result<Vec<String>, CellError> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE fam(id) AS (
             SELECT ?1
             UNION
             SELECT cc.copy_id FROM conflict_copies cc JOIN fam ON cc.original_id = fam.id
         )
         SELECT f.id FROM fam f",
    )?;
    let rows = stmt.query_map([id.to_string()], |r| r.get::<_, String>(0))?;
    Ok(rows.flatten().collect())
}

/// (v0.6.7, G1) Is the HIDDEN index's dirty bit lit? The bit is a meta
/// row every `delete` from that index lights (see [`fts_delete`]); a
/// purge merges the segments when it is lit OR the family holds rows —
/// the exact gate `hidden_rows_in_family` alone could not be.
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn hidden_dirty(conn: &Connection) -> Result<bool, CellError> {
    let on: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'fts_hidden_dirty'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(on.is_some())
}

/// (v0.6.7, G1) Merge ALL the segments of the hidden index and put the
/// dirty bit out: after an `optimize` no old segment survives, so no
/// root of a deleted row can either. The pair is one operation — the bit
/// must never go out while the roots are still in.
///
/// # Errors
/// [`CellError::Db`] on SQL failure.
pub(crate) fn hidden_optimize(conn: &Connection) -> Result<(), CellError> {
    conn.execute_batch(
        "INSERT INTO notes_fts_hidden(notes_fts_hidden) VALUES('optimize');
         DELETE FROM meta WHERE key = 'fts_hidden_dirty';",
    )?;
    Ok(())
}

/// The right to be forgotten (DESIGN §4.4). Removes the note, its versions,
/// the edges it declares, its vectors and FTS row, the entities left with no
/// references, and **forgets the payloads** of every operation about the
/// note — including the `supersede` ops where it appeared as the new note.
/// The purge's own payload stays (it holds only the id and a reason).
///
/// A purge of a note that is not there is a no-op: on the live cell it makes
/// `purge` idempotent, and on a replay of a redacted log (the creating ops
/// are already forgotten) it is what keeps the replay equal to the live
/// state. The `[[Mentions]]` of the purged note in OTHER notes stay: they are
/// other notes (documented in the CLI help).
/// v0.6.10 (J1): the closure the purge's application walks — the
/// co-objects of every operation this purge (of `id`) dominates
/// rematerialize, transitively. Called by `apply_purge` and by
/// [`Cell::repair`](super::Cell::repair)'s reconciliation of cells the
/// older engines wrote; idempotent (the same set derives the same state).
pub(crate) fn dominated_comaterialize(tx: &Transaction<'_>, id: &Ulid) -> Result<(), CellError> {
    // v0.6.10 (J1): the purge dominates per OPERATION, and the halves it
    // dominates may have LANDED already — a copy that applied the decide
    // before the proposal's purge arrived holds the target's closing,
    // and the purge's own state step never undid it (the target is not
    // the purge's object). The state must equal what the set replays
    // under the new rule, so the co-objects of every operation this
    // purge dominates REMATERIALIZE here: their ops replay with the
    // dominance in force and the dominated halves go. Local write,
    // arrival and the verify rebuild all pass through this function, so
    // every copy lands on the same state. The EDGES of a dominated link
    // need no rematerialization: `purge_state` just deleted every row
    // that names the purged id, and the guarded `materialize_edge`
    // cannot recreate them.
    //
    // The pass is a TRANSITIVE closure, a worklist: taking a co-object
    // away changes what the operations that lean on it derive (a
    // supersede whose old note the domination revoked closes nothing
    // and writes no link row — the fleet property's seed
    // `6770163031176974400`), so the OTHER objects of the co-object's
    // own operations follow it, and so on. The `seen` set bounds the
    // walk at one materialization per object — the same bound the
    // reconstruction's fixpoint pays.
    let mut frontier: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    seen.insert(format!("note:{id}"));
    {
        let object = format!("note:{id}");
        let mut stmt = tx.prepare(
            "SELECT DISTINCT oo2.object FROM op_objects oo1
             JOIN ops o ON o.op_id = oo1.op_id
             JOIN op_objects oo2 ON oo2.op_id = oo1.op_id
             WHERE oo1.object = ?1
               AND o.kind NOT IN ('purge', 'revert_decision')
               AND oo2.object != ?1
               AND oo2.object LIKE 'note:%'",
        )?;
        let rows: Vec<String> = stmt.query_map([&object], |r| r.get(0))?.flatten().collect();
        for object in rows {
            if seen.insert(object.clone()) {
                frontier.push(object);
            }
        }
    }
    // a PROPOSE whose target is the purged id names the target in its
    // body only — the queue row is the index that still knows it. The
    // proposal itself is a co-object: v0.6.11 (K1) keeps it ALIVE in the
    // queue (its text is the agent's content, and a decide, if it comes,
    // lands it as a new note), so its rematerialization writes the queue
    // row back wherever an older state had lost it
    {
        let mut stmt = tx.prepare("SELECT note_id FROM proposals WHERE target = ?1")?;
        let rows: Vec<String> = stmt
            .query_map([id.to_string()], |r| r.get(0))?
            .flatten()
            .collect();
        for nid in rows {
            let object = format!("note:{nid}");
            if seen.insert(object.clone()) {
                frontier.push(object);
            }
        }
    }
    while let Some(object) = frontier.pop() {
        let Some(nid) = object.strip_prefix("note:") else {
            // an edge object of the walk: its link and unlink operations
            // re-derive under the dominance, nothing leans on it
            if object.starts_with("edge:") {
                super::material::materialize(tx, &object)?;
            }
            continue;
        };
        let Ok(nid) = Ulid::from_string(nid) else {
            continue;
        };
        // the purge already answered for its own id: a co-object that is
        // itself purged has nothing to rematerialize
        if super::material::note_purged_in_set(tx, &nid)? {
            continue;
        }
        super::material::materialize(tx, &object)?;
        // the EDGES that name this co-object re-derive with it: a link
        // written while the co-object lived (before this purge arrived)
        // may now point at a note the domination took away — the
        // reconstruction parks that link (its endpoint is missing), and
        // the live state must land on the same row (found by the fleet
        // property, seed `2788425701518801064`). The DECLARED edges
        // (`d…`) are their note's own state — they ride the note's
        // materialization and never this pass (found by the compaction
        // property, seed `6820126298563524126`: an edge with no
        // operations of its own would be deleted and never reborn)
        let named = format!("note:{nid}");
        {
            let mut stmt = tx.prepare(
                "SELECT DISTINCT 'edge:' || e.id FROM edges e
                 WHERE e.id NOT LIKE 'd%'
                   AND (e.src = ?2 OR e.dst = ?2 OR e.note_id = ?1)",
            )?;
            let edge_objects: Vec<String> = stmt
                .query_map(rusqlite::params![nid.to_string(), named], |r| r.get(0))?
                .flatten()
                .collect();
            for edge in edge_objects {
                if seen.insert(edge.clone()) {
                    frontier.push(edge);
                }
            }
        }
        // the operations that lean on this object follow it: their other
        // objects derive from a state that just changed
        {
            let mut stmt = tx.prepare(
                "SELECT DISTINCT oo2.object FROM op_objects oo1
                 JOIN ops o ON o.op_id = oo1.op_id
                 JOIN op_objects oo2 ON oo2.op_id = oo1.op_id
                 WHERE oo1.object = ?1
                   AND o.kind NOT IN ('purge', 'revert_decision')
                   AND oo2.object != ?1
                   AND oo2.object LIKE 'note:%'",
            )?;
            let rows: Vec<String> = stmt.query_map([&object], |r| r.get(0))?.flatten().collect();
            for next in rows {
                if seen.insert(next.clone()) {
                    frontier.push(next);
                }
            }
        }
    }
    Ok(())
}

fn apply_purge(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let Some(id) = op.note_id else {
        return Err(CellError::Invalid(format!(
            "op {}: purge needs `note_id`",
            op.op_id
        )));
    };
    purge_state(tx, &id)?;
    scrub_log(tx, &id)?;
    // v0.6 (P1): the purge dominates the note's whole derivation — its
    // conflict copies go with it
    super::material::purge_conflict_copies(tx, &id)?;
    dominated_comaterialize(tx, &id)?;
    Ok(Applied::Whole)
}

/// The state side of the right to be forgotten: everything the note touched —
/// rows, FTS entry, vectors, orphaned entities and tags. Also the purge step
/// for a **compaction snapshot** (v0.3.1, P0.3): there no op row is appended,
/// the frozen log keeps its shape and only the state changes.
pub(crate) fn purge_state(tx: &Transaction<'_>, id: &Ulid) -> Result<(), CellError> {
    let id_str = id.to_string();
    super::local_import::purge(tx, &id_str)?;
    // everything the note touched, when it is still there
    if let Some(row) = read_note(tx, id)?
        && let Some(idx) = index_for(row.note.status)
    {
        // The FTS row is removed only when an index really holds it (v0.6,
        // P0: either of the two): a compaction snapshot's indices are empty
        // by construction (P0.4: `delete-all` at compact, rebuilt at
        // verify), and a `delete` for a rowid that is not there corrupts
        // FTS5's accounting.
        let in_index: i64 = tx.query_row(
            "SELECT (SELECT COUNT(*) FROM notes_fts_docsize WHERE id = ?1)
                  + (SELECT COUNT(*) FROM notes_fts_hidden_docsize WHERE id = ?1)",
            [row.rowid],
            |r| r.get(0),
        )?;
        if in_index > 0 {
            // (v0.6.8, H3 — the module's second test-only injection,
            // same discipline as the snapshot-copy one: the env var
            // fabricates the most likely half-scrub, the notes row gone
            // and the index row left, so the earned `scrubbed` check can
            // prove it SEES the orphan. It can never make a purge lie.)
            if std::env::var("ENGRAMMA_TEST_SKIP_PURGE_FTS_DELETE").is_err() {
                fts_delete(
                    tx,
                    idx,
                    row.rowid,
                    row.note.title.as_deref().unwrap_or(""),
                    &row.body_norm,
                    &row.tags_text,
                )?;
            }
        }
    }
    // v0.6.21 (F2, B): the tags the note carries, read before its rows
    // go — the candidates of the prune below
    let carried = tags_carried_by(tx, id)?;
    tx.execute("DELETE FROM notes WHERE id = ?1", [&id_str])?;
    tx.execute("DELETE FROM note_versions WHERE note_id = ?1", [&id_str])?;
    tx.execute("DELETE FROM note_tags WHERE note_id = ?1", [&id_str])?;
    // v0.6.13 (M1): the whole-object anchors of the note go with it —
    // the queue metadata they photograph is payload-body content, and
    // the right to be forgotten reaches the photographs like the rows.
    // (The purge also runs INSIDE compaction snapshot files, whose
    // schema may predate the table — the guard keeps the old files
    // scrubbable; the reconstruction-time correction covers them.)
    let v0613_tables: i64 = tx.query_row(
        "SELECT (SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'object_anchors')
              + (SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'op_objects')",
        [],
        |r| r.get(0),
    )?;
    if v0613_tables == 2 {
        tx.execute("DELETE FROM object_anchors WHERE note_id = ?1", [&id_str])?;
    }
    // tags no note carries anymore (directly or through a descendant): the
    // redacted replay never creates them, so the live state must not keep
    // them either. v0.6.21 (F2, B): only the tags THIS note carried — the
    // whole-table comparison was quadratic
    prune_tags(tx, &with_prefixes(&carried))?;
    // v0.6.13 (M1): the old sides of the rows this purge is about to
    // take — read BEFORE the delete, so the reopenings below know who
    // the note closed
    let purged_old_sides: Vec<String> = if v0613_tables == 2 {
        let mut stmt = tx.prepare("SELECT DISTINCT old_id FROM supersedes WHERE new_id = ?1")?;
        let sides: Vec<String> = stmt
            .query_map([&id_str], |r| r.get::<_, String>(0))?
            .flatten()
            .collect();
        drop(stmt);
        sides
    } else {
        Vec::new()
    };
    tx.execute(
        "DELETE FROM supersedes WHERE new_id = ?1 OR old_id = ?1",
        [&id_str],
    )?;
    // v0.6.13 (M1): the reopenings the purge owes. A closing was the
    // CLOSER's work on the old side (K1); when the closer is the note
    // being forgotten, the closing goes with it — and on a cell with a
    // cut the old side cannot earn that back by replay (the closing's
    // payload is gone). The live row goes back to the state the closing
    // itself photographed (status and validity alone: the body, the
    // dates and the version are the note's own), the same word the
    // whole-log replay speaks where the dominated closing never
    // applies. `dominated_comaterialize` walks the old sides anyway
    // (the operations name them): a reconstruction that anchors above
    // the cut corrects its anchor the same way (material.rs). The
    // guard skips the schemas that predate the index this reads.
    if v0613_tables == 2 {
        for old in purged_old_sides {
            let Some(a) = Ulid::from_string(&old).ok() else {
                continue;
            };
            let trow = read_note(tx, &a)?;
            let Some(trow) = trow else {
                continue;
            };
            if trow.note.status != Status::Superseded {
                continue; // open already, or a later word stands (a lapide)
            }
            // v0.7.0 (the corrective step): the NEWEST CLOSING — the refusal
            // of another correction of this note is none
            // (`material::CLOSINGS_OF`); it used to be read as «another
            // closing, whose closer lives», and the purge reopened nothing
            // (the hunt's seed `4508092127571963564`)
            let newest = super::material::newest_closing_of(tx, &a)?;
            let Some((closing_op, closer, dominated)) = newest else {
                continue;
            };
            // the closing's closer is the note being forgotten HERE: its
            // purge is in force by this very call — also inside a
            // compaction SNAPSHOT FILE, whose frozen log can never hold
            // the purge operation itself (the scrub runs on behalf of a
            // purge that happened in the live cell), and in the verify
            // rebuild, where the row this read began from is already gone
            let dominated = dominated || closer == format!("note:{id_str}");
            if !dominated {
                continue; // another closing, whose closer lives, stands
            }
            let json: Option<String> = tx
                .query_row(
                    "SELECT snapshot_json FROM note_versions
                     WHERE note_id = ?1 AND op_id = ?2",
                    rusqlite::params![old, closing_op],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(json) = json else {
                continue; // no honest pre-state to return to: the row stands
            };
            let before = Note::from_json(
                &serde_json::from_str::<Value>(&json)
                    .map_err(|e| CellError::Db(format!("corrupt snapshot: {e}")))?,
            )
            .map_err(|e| CellError::Db(format!("corrupt snapshot: {e}")))?;
            // both carriers of the status move together (the column the
            // queries filter on, and the header the note is rebuilt from)
            let mut header: Value = serde_json::from_str(
                &tx.query_row(
                    "SELECT frontmatter_json FROM notes WHERE id = ?1",
                    [&old],
                    |r| r.get::<_, String>(0),
                )
                .unwrap_or_default(),
            )
            .unwrap_or_else(|_| before.to_json());
            if let Value::Object(map) = &mut header {
                map.insert(
                    "status".into(),
                    Value::String(before.status.as_str().into()),
                );
                let valid_to = before
                    .valid_to
                    .as_ref()
                    .map(|v| v.to_db_string())
                    .unwrap_or_default();
                map.insert(
                    "valid_to".into(),
                    if valid_to.is_empty() {
                        Value::Null
                    } else {
                        Value::String(valid_to)
                    },
                );
            }
            tx.execute(
                "UPDATE notes SET status = ?2, valid_to = ?3, frontmatter_json = ?4 WHERE id = ?1",
                rusqlite::params![
                    old,
                    before.status.as_str(),
                    valid_to_db(&before.valid_to),
                    canonical_json(&header),
                ],
            )?;
            // the index discipline every status change pays (v0.6, P0):
            // the row moves only when the status crosses the split —
            // superseded and active live in the SAME index, and a
            // quarantine-bound reopening walks to the hidden one. The
            // edges follow the note (the declared ones carry its
            // validity too; the manual ones its status alone).
            let idx_old = index_for(Status::Superseded);
            let idx_new = index_for(before.status);
            if idx_old != idx_new {
                if let Some(idx) = idx_old {
                    let table = idx.table();
                    let in_index: i64 = tx.query_row(
                        &format!("SELECT COUNT(*) FROM {table}_docsize WHERE id = ?1"),
                        [trow.rowid],
                        |r| r.get(0),
                    )?;
                    if in_index > 0 {
                        fts_delete_row(
                            tx,
                            idx,
                            trow.rowid,
                            trow.note.title.as_deref().unwrap_or(""),
                            &trow.body_norm,
                            &trow.tags_text,
                        )?;
                    }
                }
                reindex_note(tx, &a, None)?;
            } else {
                tx.execute(
                    "UPDATE edges SET status = ?2 WHERE note_id = ?1",
                    rusqlite::params![old, before.status.as_str()],
                )?;
                tx.execute(
                    "UPDATE edges SET valid_to = ?2
                     WHERE note_id = ?1 AND id LIKE 'd%'",
                    rusqlite::params![old, valid_to_db(&before.valid_to)],
                )?;
            }
        }
    }
    // the edges the note declares (derived and manual alike), and every
    // edge that NAMES it as an endpoint (v0.6, P1: a manual edge pointing
    // at the purged note would survive on the copies that built it before
    // the purge arrived and never exist on the others — the name is part of
    // what the purge forgets)
    tx.execute(
        "DELETE FROM edges WHERE note_id = ?1 OR src = ?2 OR dst = ?2",
        rusqlite::params![id_str, format!("note:{id_str}")],
    )?;
    // The purged note's subject entity: unhook it, then RE-DERIVE the claim
    // (an alive note with the same title) and only then delete the entities
    // left with no claim and no references. The re-derivation is what keeps
    // a replay of the redacted log equal: there, the last surviving claim
    // still points at the alive note — without it the purge would delete an
    // entity the replay keeps (found by the compaction property tests).
    tx.execute(
        "UPDATE entities SET note_id = NULL WHERE note_id = ?1",
        [&id_str],
    )?;
    tx.execute(
        "UPDATE entities SET note_id = (
             SELECT n.id FROM notes n
             WHERE n.title IS entities.name COLLATE NOCASE
               AND n.status != 'deleted'
             ORDER BY n.updated_at DESC, n.id LIMIT 1
         )
         WHERE note_id IS NULL
           AND EXISTS (SELECT 1 FROM notes n
                       WHERE n.title IS entities.name COLLATE NOCASE
                         AND n.status != 'deleted')",
        [],
    )?;
    // delete the entities with no references at all — where "reference"
    // means an edge, or the claim of an ALIVE note with that title: a claim
    // held by a tombstone is stale (the redacted replay keeps its claim on
    // the tombstone, the live side unhooks at the purge — only an
    // alive-note claim is identical on both sides)
    tx.execute(
        "DELETE FROM entities WHERE id NOT IN (
             SELECT e.id FROM entities e
             JOIN edges ed ON ed.src = e.name OR ed.dst = e.name
         )
         AND NOT EXISTS (
             SELECT 1 FROM notes n
             WHERE n.id = entities.note_id
               AND n.status != 'deleted'
               AND n.title IS entities.name COLLATE NOCASE
         )",
        [],
    )?;
    super::vectors::delete_note_vectors(tx, id)?;
    Ok(())
}

/// The log side of the purge on the LIVE cell: forget the payloads of the
/// note's operations and **censor** the `supersede` ops where it was the NEW
/// note, and the `decide` ops that closed another note over it (deterministic
/// salt, recomputed chain tail).
pub(crate) fn scrub_log(tx: &Transaction<'_>, id: &Ulid) -> Result<(), CellError> {
    forget_note_payloads(tx, id)?;
    censor_purged_ops(tx, id, &CensorFilter::Live)
}

/// The log side of the purge on a **compaction snapshot** (v0.3.1, P0.3):
/// the snapshot's log must end up identical to the live log's prefix. A
/// snapshot is a copy taken at compaction time: it may still carry payloads
/// the live log forgot with the compaction cut — for those the live `ops`
/// row kept the ORIGINAL digest, so the snapshot only deletes the body. The
/// payloads the live log still carries (`censorable`, their op ids) are
/// censored exactly like the live purge did: deterministic salt, same
/// digest, same rehash — the tail replay stays equal.
pub(crate) fn scrub_log_snapshot(
    tx: &Transaction<'_>,
    id: &Ulid,
    censorable: &std::collections::HashSet<String>,
) -> Result<(), CellError> {
    forget_note_payloads(tx, id)?;
    censor_purged_ops(tx, id, &CensorFilter::Snapshot(censorable))
}

/// Which censored payloads a censor may rewrite (see [`scrub_log_snapshot`]).
enum CensorFilter<'a> {
    /// The live log: every match is censored.
    Live,
    /// A snapshot: only op ids the live log still carries a payload for.
    Snapshot(&'a std::collections::HashSet<String>),
}

impl CensorFilter<'_> {
    fn may_censor(&self, op_id: &str) -> bool {
        match self {
            CensorFilter::Live => true,
            CensorFilter::Snapshot(set) => set.contains(op_id),
        }
    }
}

/// Forget the payloads of every op about the note (but never the `supersede`
/// ops, nor the `decide` ops that closed another note over it: they carry
/// the OTHER note's content — forgetting them would erase the surviving
/// note from every replay; they are censored instead). The rows turn
/// `redacted`: their identity stays the original one, forever.
fn forget_note_payloads(tx: &Transaction<'_>, id: &Ulid) -> Result<(), CellError> {
    tx.execute(
        "UPDATE ops SET payload_state = 'redacted'
         WHERE note_id = ?1
           AND kind NOT IN ('purge', 'supersede', 'decide', 'revert_decision')",
        [id.to_string()],
    )?;
    let mut stmt = tx.prepare(
        "DELETE FROM op_payloads WHERE op_id IN (
             SELECT op_id FROM ops
             WHERE note_id = ?1
               AND kind NOT IN ('purge', 'supersede', 'decide', 'revert_decision'))",
    )?;
    stmt.execute([id.to_string()])?;
    Ok(())
}

/// Censor the payloads the purge must not merely forget:
/// - `supersede` ops where the note was the NEW note: the content goes, the
///   closing of the OLD note's validity stays replayable;
/// - v0.5 (P1), `decide` ops that ACCEPTED a supersede proposal about this
///   note: the proposal's content goes, the closing of the TARGET stays
///   replayable (the target is another note's history). Every other `decide`
///   op (rejects, plain accepts) carries nothing that outlives the proposal:
///   its payload is simply deleted.
/// - v0.7.0, NOT the audit of a cancel: a `revert_decision` whose body is
///   `purged` was written after the purge, carries no content of the note
///   and moves nothing — it stays as the writer wrote it, on every road.
fn censor_purged_ops(
    tx: &Transaction<'_>,
    id: &Ulid,
    filter: &CensorFilter<'_>,
) -> Result<(), CellError> {
    let id_str = id.to_string();
    let mut stmt = tx.prepare(
        "SELECT o.op_id, o.note_id, p.body FROM ops o
         JOIN op_payloads p ON p.op_id = o.op_id
         WHERE o.kind IN ('supersede', 'decide', 'revert_decision')",
    )?;
    let rows: Vec<(String, Option<String>, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .flatten()
        .collect();
    drop(stmt);
    let mut censored: Vec<(i64, String, String)> = Vec::new(); // (seq, op_id, body)
    let mut plain_deleted: Vec<String> = Vec::new();
    for (op_id, op_note, body) in rows {
        let parsed = serde_json::from_str::<Value>(&body).ok();
        // what survives the purge, per kind — everything is derived from the
        // ORIGINAL body alone, so the live censor and the in-snapshot censor
        // build byte-identical replacements (a value read from the notes
        // table would fork the two logs)
        // a revert_decision about this note (and ONLY this note — a purge
        // never rewrites the reverts of other proposals): its own proposal
        // is gone with the purge, but a TARGET it reopened must stay
        // reopened in every replay — forgetting the whole body diverged the
        // target's version bumps (found by the replay property tests)
        //
        // v0.7.0 (the fine fase): the AUDIT of a cancel is none of the
        // purge's business. A cancel written when the proposal was ALREADY
        // gone (`RevertOutcome::Purged`) carries `purged` true and moves
        // nothing — and it is the one operation a hand still writes about
        // a purged note, AFTER the purge, which the live purge never saw.
        // A later rematerialization of the note replays the purge op, and
        // this scrub censored the audit on that road only: the replay held
        // it censored, the live state whole (`verify` red on one cell
        // alone), and the censor dropped the very flag `the_ruling` reads
        // to tell an audit from a cancel that took effect.
        let is_an_audit = parsed
            .as_ref()
            .is_some_and(|b| b.get("purged").and_then(Value::as_bool) == Some(true));
        if !is_an_audit
            && op_note.as_deref() == Some(id_str.as_str())
            && parsed
                .as_ref()
                .is_some_and(|b| b.get("decision").is_some() && b.get("proposal").is_none())
        {
            let mut kept = serde_json::Map::new();
            kept.insert("censored".into(), Value::Bool(true));
            for k in ["decision", "decided_at", "restore_target"] {
                if let Some(v) = parsed.as_ref().and_then(|b| b.get(k)) {
                    kept.insert(k.into(), v.clone());
                }
            }
            let seq: i64 = tx
                .query_row("SELECT seq FROM ops WHERE op_id = ?1", [&op_id], |r| {
                    r.get(0)
                })
                .unwrap_or(0);
            censored.push((seq, op_id, canonical_json(&Value::Object(kept))));
            continue;
        }
        let kept: Option<serde_json::Map<String, Value>> = match parsed
            .as_ref()
            .and_then(|b| b.get("proposal"))
            .and_then(Value::as_str)
        {
            // a decide op about this note
            Some(proposal) if proposal == id_str => {
                let accept = parsed
                    .as_ref()
                    .and_then(|b| b.get("decision"))
                    .and_then(Value::as_str)
                    .is_some_and(|d| d == "accept");
                let target = parsed
                    .as_ref()
                    .and_then(|b| b.get("target"))
                    .and_then(Value::as_str)
                    .map(String::from);
                let target = match target {
                    Some(t) if accept => Some(t),
                    _ => None, // reject or plain accept: nothing survives
                };
                match target {
                    Some(target) => {
                        // the decide body recorded the closing it applied
                        // (`target_closing`); the censor keeps it verbatim —
                        // recomputing it could only diverge from what the
                        // live state applied
                        let mut kept = serde_json::Map::new();
                        kept.insert("proposal".into(), Value::String(id_str.clone()));
                        kept.insert("decision".into(), Value::String("accept".into()));
                        kept.insert("censored".into(), Value::Bool(true));
                        kept.insert("target".into(), Value::String(target));
                        for k in ["target_closing", "decided_at"] {
                            if let Some(v) = parsed.as_ref().and_then(|b| b.get(k)) {
                                kept.insert(k.into(), v.clone());
                            }
                        }
                        Some(kept)
                    }
                    None => {
                        plain_deleted.push(op_id);
                        continue;
                    }
                }
            }
            // a supersede op where the note was the new note (v0.3)
            _ => {
                let new_id = parsed
                    .as_ref()
                    .and_then(|b| b.get("note"))
                    .and_then(|n| n.get("id"))
                    .and_then(Value::as_str)
                    .map(String::from);
                if new_id.as_deref() != Some(id_str.as_str()) {
                    continue;
                }
                let mut kept = serde_json::Map::new();
                for k in ["old_id", "valid_to", "old_updated_at"] {
                    if let Some(v) = parsed.as_ref().and_then(|b| b.get(k)) {
                        kept.insert(k.into(), v.clone());
                    }
                }
                // v0.6.10 (J1): the NEW note's id survives the censor — an
                // id, not content. A copy that receives only the censored
                // body must still index the operation under `note:<new>`
                // (the purge's per-operation dominance and the
                // rematerialization of the old note's co-object both ask
                // the index), and without the id the receiving copy could
                // neither see the dominance nor take the closing back.
                kept.insert("new_id".into(), Value::String(id_str.clone()));
                kept.insert("note".into(), Value::Null);
                Some(kept)
            }
        };
        let Some(kept) = kept else {
            continue;
        };
        if !filter.may_censor(&op_id) {
            // the live log already forgot this payload (compaction cut): its
            // ops row keeps the original digest, so here the body only goes
            plain_deleted.push(op_id);
            continue;
        }
        let seq: i64 = tx
            .query_row("SELECT seq FROM ops WHERE op_id = ?1", [&op_id], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        censored.push((seq, op_id, canonical_json(&Value::Object(kept))));
    }
    // v0.6.1 (P0): the censor touches ONLY the payload. The identity —
    // `payload_digest`, therefore `content_hash` and `sig` — is minted once,
    // at birth, and never changes: a copy that saw the operation before the
    // purge and a copy that saw it after hold the SAME identity (the rewrite
    // of the digest was the convergence bug — a `base` pointing at the
    // original hash became "unknown" on the censored copy only, and the
    // conflict rules forked with the arrival order). The local chain keeps
    // covering the ORIGINAL digest, which is still the column's value: no
    // rehash, on any copy, ever again.
    censored.sort_by_key(|(seq, _, _)| *seq);
    for (_seq, op_id, censored_body) in &censored {
        censor_payload(tx, op_id, censored_body)?;
    }
    for op_id in &plain_deleted {
        forget_payload(tx, op_id)?;
    }
    Ok(())
}

/// The censor's DETERMINISTIC salt (blake3 over the op id): the live purge
/// and the in-snapshot purge censor the same original body and must land on
/// the same bytes — and so must every copy that applies the purge, whatever
/// order things arrived in. The censored body carries none of the purged
/// note's content, so the salt has nothing personal left to decouple.
#[must_use]
pub fn censor_salt(op_id: &str) -> [u8; 16] {
    let h = blake3::hash(format!("censor:{op_id}").as_bytes());
    let mut s = [0_u8; 16];
    s.copy_from_slice(&h.as_bytes()[..16]);
    s
}

/// Replace an op's payload with the censor's deterministic replacement and
/// mark the row `censored` (v0.6.1, P0): the body and the salt change, the
/// identity does not — `payload_digest`, `content_hash` and `sig` keep the
/// values they were born with, so bases keep resolving and signatures keep
/// verifying on every copy, censored or not.
fn censor_payload(tx: &Transaction<'_>, op_id: &str, censored_body: &str) -> Result<(), CellError> {
    let salt = censor_salt(op_id);
    // parse once: a censored body that is not canonical JSON is a bug, not
    // something to paper over
    serde_json::from_str::<Value>(censored_body)
        .map_err(|e| CellError::Db(format!("censored body: {e}")))?;
    tx.execute(
        "UPDATE op_payloads SET salt = ?2, body = ?3 WHERE op_id = ?1",
        rusqlite::params![op_id, salt, censored_body],
    )?;
    tx.execute(
        "UPDATE ops SET payload_state = 'censored' WHERE op_id = ?1",
        [op_id],
    )?;
    Ok(())
}

/// Forget one op's payload entirely and mark the row `redacted` (the
/// censor's plain-delete path, the purge's forget, the compaction cut).
fn forget_payload(tx: &Transaction<'_>, op_id: &str) -> Result<(), CellError> {
    tx.execute("DELETE FROM op_payloads WHERE op_id = ?1", [op_id])?;
    tx.execute(
        "UPDATE ops SET payload_state = 'redacted' WHERE op_id = ?1",
        [op_id],
    )?;
    Ok(())
}

/// Does this payload hold EXACTLY the shape the censor's deterministic rule
/// produces? The rule's output is determined by the op and the purge that
/// covers it modulo the ids and timestamps of OTHER notes (the old note's
/// id, the closing validity, the target's id — data the purge has no right
/// to touch), which no re-derivation can recover once the original body is
/// gone. What CAN be checked — and here is — is that nothing BEYOND the
/// rule's kept fields survives: an altered "censored" body that smuggles
/// content in, or claims a field the rule never writes, fails this and the
/// op is refused. This is the whole point: the identity stopped covering the
/// payload, so the shape is what bounds what a censored payload may say.
///
/// The kept strings must also be WHAT THEY CLAIM (R6, v0.6.1): the ids are
/// ULIDs, the closings parse as a `Validity`, the timestamps as an RFC 3339
/// `At` — the keys alone left a live device a place to hide text.
#[must_use]
pub fn censor_shape_ok(op: &Op) -> bool {
    let Some(body) = &op.body else {
        return false;
    };
    let Value::Object(fields) = body else {
        return false;
    };
    let is_str = |v: &Value| v.is_string();
    let is_ulid = |v: &Value| v.as_str().is_some_and(|s| Ulid::from_string(s).is_ok());
    let is_validity = |v: &Value| {
        v.as_str()
            .is_some_and(|s| crate::format::Validity::parse(s).is_ok())
    };
    let is_at = |v: &Value| {
        v.as_str()
            .is_some_and(|s| crate::format::At::parse(s).is_ok())
    };
    match op.kind {
        OpKind::Supersede => {
            // {old_id?, valid_to?, old_updated_at?, new_id?, note: null} —
            // the closing of the OLD note stays replayable, the new note's
            // content goes; its ID survives (v0.6.10, J1: the index of a
            // receiving copy needs it), and the v0.6.9 shape — no `new_id` —
            // is still a valid censor's product
            fields.get("note") == Some(&Value::Null)
                && fields.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "old_id" | "valid_to" | "old_updated_at" | "new_id" | "note"
                    )
                })
                && fields.get("old_id").is_none_or(is_ulid)
                && fields.get("new_id").is_none_or(is_ulid)
                && fields.get("valid_to").is_none_or(is_validity)
                && fields.get("old_updated_at").is_none_or(is_at)
        }
        OpKind::Decide => {
            // an accepted supersede proposal: {proposal, decision:
            // "accept", censored: true, target, target_closing?,
            // decided_at?}
            fields.get("decision").and_then(Value::as_str) == Some("accept")
                && fields.get("censored") == Some(&Value::Bool(true))
                && fields.get("proposal").is_some_and(is_ulid)
                && fields.get("target").is_some_and(is_ulid)
                && fields.get("target_closing").is_none_or(is_validity)
                && fields.get("decided_at").is_none_or(is_at)
                && fields.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "proposal"
                            | "decision"
                            | "censored"
                            | "target"
                            | "target_closing"
                            | "decided_at"
                    )
                })
        }
        OpKind::RevertDecision => {
            // {censored: true, decision?, decided_at?, restore_target?} — the
            // restore_target is the TARGET note's pre-state (another note's
            // content, which the purge has no right to touch), copied
            // verbatim: an object, never free-form text
            fields.get("censored") == Some(&Value::Bool(true))
                && fields.get("decision").is_none_or(is_str)
                && fields.get("decided_at").is_none_or(is_at)
                && fields
                    .get("restore_target")
                    .is_none_or(|v| v.is_object() || v.is_null())
                && fields.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "censored" | "decision" | "decided_at" | "restore_target"
                    )
                })
        }
        _ => false,
    }
}

fn apply_confirm(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "id")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad id", op.op_id)))?;
    let updated_at = crate::format::At::parse(&body_str(op, "updated_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `updated_at`: {e}")))?;
    let Some(old) = read_note(tx, &id)? else {
        return Err(CellError::NoteNotFound(id.to_string()));
    };
    if old.note.status != Status::Quarantined {
        // v0.6.22: the case the phase is about. A confirm promotes; where
        // the note is already out of the queue — another hand accepted,
        // rejected or confirmed it — there is nothing to promote. The
        // operation was valid where it was written, so it lands and stays
        // in the log, without effect (like a «decisione superata»); it
        // used to be REFUSED here, and the transaction with it: the
        // operation never entered this device's log, and two devices held
        // two logs for ever. A LOCAL creation answers the words.
        return Ok(Applied::Held {
            words: format!("note {id} is not quarantined; nothing to confirm"),
        });
    }
    snapshot(tx, &id, old.version, &op.op_id)?;
    let mut note = old.note.clone();
    note.status = Status::Active;
    note.updated_at = updated_at;
    write_note(tx, &note, true, true)?;
    reindex_note(tx, &id, Some(&old))?;
    Ok(Applied::Whole)
}

// ---------------------------------------------------------------------------
// v0.5 (P1): proposals, decisions, revert
// ---------------------------------------------------------------------------

/// An assistant proposes a fact: the note is born quarantined — in the
/// queue, invisible to the search — and the derived `proposals` row carries
/// the queue metadata (proposer, declared client, motivation, mode).
fn apply_propose(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let note = note_from_body(op, "note")?;
    if note.status != Status::Quarantined {
        return Err(CellError::Invalid(format!(
            "op {}: a proposal is born quarantined (`{}` given)",
            op.op_id,
            note.status.as_str()
        )));
    }
    if read_note(tx, &note.id)?.is_some() {
        // v0.6.22: a note with this id lives here — two devices gave two
        // notes the same id, and the first in the total order is the
        // note. The second proposal stays in the log without effect; it
        // used to be refused, and with it the arrival. A LOCAL creation
        // answers the words.
        return Ok(Applied::Held {
            words: format!("op {}: the proposal note already exists", op.op_id),
        });
    }
    let mode = body_str(op, "mode")?;
    let target = match mode.as_str() {
        "new" => None,
        "supersede" => Some(
            Ulid::from_string(&body_str(op, "target")?)
                .map_err(|_| CellError::Invalid(format!("op {}: bad target", op.op_id)))?,
        ),
        other => {
            return Err(CellError::Invalid(format!(
                "op {}: unknown proposal mode `{other}`",
                op.op_id
            )));
        }
    };
    write_note(tx, &note, false, false)?;
    reindex_note(tx, &note.id, None)?;
    tx.execute(
        "INSERT INTO proposals (note_id, mode, target, proposer, client, reason, state,
                                proposed_at, auto_failed)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', ?7, ?8)",
        rusqlite::params![
            note.id.to_string(),
            mode,
            target.map(|t| t.to_string()),
            op.actor,
            op.body
                .as_ref()
                .and_then(|b| b.get("client"))
                .and_then(Value::as_str),
            op.body
                .as_ref()
                .and_then(|b| b.get("reason"))
                .and_then(Value::as_str),
            body_str(op, "proposed_at")?,
            // v0.5 (P2): the automatic review ran inside the propose and
            // failed — the marker replays with the op that carried it
            op.body
                .as_ref()
                .and_then(|b| b.get("auto_failed"))
                .and_then(Value::as_bool)
                .unwrap_or(false),
        ],
    )?;
    Ok(Applied::Whole)
}

/// The proposal metadata the decide/revert applications read: `(mode,
/// target, state)`. Works on a `Connection` (the creation-time reads) and on
/// a `Transaction` (the applications, by deref).
pub(crate) fn proposal_meta(
    conn: &Connection,
    id: &Ulid,
) -> Result<Option<(String, Option<Ulid>, String)>, CellError> {
    conn.query_row(
        "SELECT mode, target, state FROM proposals WHERE note_id = ?1",
        [id.to_string()],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        },
    )
    .optional()
    .map_err(CellError::from)
    .and_then(|row| {
        row.map(|(mode, target, state)| {
            let target = target
                .map(|t| Ulid::from_string(&t))
                .transpose()
                .map_err(|_| CellError::Db(format!("bad proposal target for {id}")))?;
            Ok((mode, target, state))
        })
        .transpose()
    })
}

/// Whether a note row exists (any status) — creation-time checks.
pub(crate) fn note_exists(conn: &Connection, id: &Ulid) -> Result<bool, CellError> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM notes WHERE id = ?1",
        [id.to_string()],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// v0.6.9 (I1): does the set hold a PURGE of this note? The local write
/// path's guard — one EXISTS probe that stops at the first purge: the
/// object leads through `idx_op_objects_object`, the op row through the
/// `ops.op_id` unique index. No scan (the plan is in the phase's
/// REPORT). [`material::note_purged_in_set`] answers the same question
/// for the derivation, inside its transaction.
pub(crate) fn note_purged(conn: &Connection, id: &Ulid) -> Result<bool, CellError> {
    let found: i64 = conn.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM op_objects oo
             JOIN ops o ON o.op_id = oo.op_id
             WHERE oo.object = ?1 AND o.kind = 'purge')",
        [format!("note:{id}")],
        |r| r.get(0),
    )?;
    Ok(found > 0)
}

/// `(status, valid_to)` of a note row, when it exists — what a decision
/// records about its supersede target and what a revert restores.
pub(crate) fn read_note_status(
    conn: &Connection,
    id: &Ulid,
) -> Result<Option<(Status, Option<Validity>)>, CellError> {
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT status, valid_to FROM notes WHERE id = ?1",
            [id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    row.map(|(status, valid_to)| {
        let status = Status::parse(&status)
            .map_err(|e| CellError::Db(format!("bad status for {id}: {e}")))?;
        let valid_to = valid_to
            .map(|v| Validity::parse(&v))
            .transpose()
            .map_err(|e| CellError::Db(format!("bad valid_to for {id}: {e}")))?;
        Ok((status, valid_to))
    })
    .transpose()
}

/// A decision on a proposal, applied in the same operation that records it.
/// `accept` activates the note (the decision IS the human confirmation: an
/// `external` proposal may go active here, like `confirm`), closes the
/// supersede target when the mode is `supersede`; `reject` tombstones the
/// note — the text stays, so the decision can be reverted. A **censored**
/// body (the proposal was purged later) replays only the closing of the
/// target: everything about the proposal itself is gone on both sides.
fn apply_decide(tx: &Transaction<'_>, op: &Op, scope: Scope) -> Result<Applied, CellError> {
    let id = Ulid::from_string(&body_str(op, "proposal")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad proposal id", op.op_id)))?;
    let decision = body_str(op, "decision")?;
    let decided_at = crate::format::At::parse(&body_str(op, "decided_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `decided_at`: {e}")))?;
    let body = op.body.as_ref().unwrap_or(&Value::Null);
    // v0.6.22: the target's half, when the target does not close
    let mut closing_held = false;

    if body.get("censored").and_then(Value::as_bool) == Some(true) {
        // the purge of the proposal kept only what survives it: the closing
        // of the supersede target (its content is another note's history) —
        // the target side alone, the proposal does not materialize at all.
        // v0.6.10 (J1): this branch is the INCREMENTAL order's road — a
        // replay that walks the log in seq order meets the censored
        // decide BEFORE the purge that censored it, and the dominance
        // cannot see a purge that has not arrived yet. Whatever it
        // closes here, the purge's own application takes back: it
        // rematerializes the target with the dominance in force, and the
        // dominated decide closes nothing (the fast path and every
        // rematerialization AFTER the purge skip the whole operation).
        if let (Some(target), true) = (
            body.get("target")
                .and_then(Value::as_str)
                .and_then(|s| Ulid::from_string(s).ok()),
            decision == "accept",
        ) && scope.wants(&target)
            && let Some(trow) = read_note(tx, &target)?
        {
            if trow.note.confidence == crate::format::Confidence::External
                || trow.note.status == Status::Deleted
            {
                // v0.6.22, PER HALF: an `external` target does not close
                // (the rule of `write_note`) — the half is held, and the
                // row that was the closing's goes with it. v0.6.24: nor
                // does a target in the bin (`LAPIDE_WORDS`), which keeps
                // its photograph and its slot (`hold_the_closing`)
                closing_held = true;
                take_back_the_row(tx, &id, &target)?;
                if trow.note.status == Status::Deleted {
                    hold_the_closing(tx, &target, &trow, op)?;
                }
            } else {
                let closing = body
                    .get("target_closing")
                    .and_then(Value::as_str)
                    .and_then(|s| Validity::parse(s).ok());
                snapshot(tx, &target, trow.version, &op.op_id)?;
                let mut t = trow.note.clone();
                t.status = Status::Superseded;
                t.valid_to = closing.or(t.valid_to);
                t.updated_at = decided_at;
                write_note(tx, &t, true, false)?;
                reindex_note(tx, &target, Some(&trow))?;
                // v0.6.10 (J1): same rule as the whole body — the row only
                // when the target lives (the censored body keeps the target
                // id; the note may be long gone)
                if read_note(tx, &target)?.is_some() {
                    tx.execute(
                        "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
                        rusqlite::params![id.to_string(), target.to_string()],
                    )?;
                }
            }
        }
        return Ok(Applied::closes(closing_held));
    }

    // v0.6.24: the TARGET's half alone does not read the proposal's queue
    // row — «ogni metà legge lo stato del suo oggetto, mai la riga
    // dell'altro». What this half needs is in the decision's own body:
    // whether it closed a target, and which. A copy that replays the
    // target before the proposal's own object (the rebuild object by
    // object) holds no queue row yet, and used to hold the whole decision
    // back: the target's slot and photograph were not the set's. (The
    // proposal's half alone still reads its row: below.)
    let meta = proposal_meta(tx, &id)?;
    let (mode, target, state) = match meta {
        Some(found) => found,
        None if !scope.wants(&id) => {
            let target = body
                .get("target")
                .and_then(Value::as_str)
                .and_then(|s| Ulid::from_string(s).ok());
            (
                if target.is_some() { "supersede" } else { "new" }.to_string(),
                target,
                String::new(),
            )
        }
        None => {
            // v0.6.22: no proposal to decide here — the note lives under
            // this id and is no proposal (two devices, one id), or its
            // queue row is gone. The decision was valid where it was
            // written: it lands and stays in the log, without effect. A
            // LOCAL creation answers the words.
            return Ok(Applied::Held {
                words: format!("op {}: note {id} is not a proposal", op.op_id),
            });
        }
    };
    let reason = body.get("reason").and_then(Value::as_str);
    // v0.7.0.2: the canonical form, whatever the body's map order — the
    // write builds it with `json!` (insertion order, since `serde_json`
    // keeps the order of its maps in this workspace), the replay parses the
    // stored canonical payload: `to_string` made two states of one log
    let review = body
        .get("review")
        .filter(|v| !v.is_null())
        .map(canonical_json);
    // the once-only rule belongs to the PROPOSAL's half: the target's half
    // of the same operation (a copy rematerializing the target alone) reads
    // the queue row after the proposal half has run — `accepted`, by then —
    // and must not mistake itself for a second decision. And a decision that
    // LOST the total order to a concurrent one stays in the registry
    // WITHOUT effect («decisione superata», DESIGN §4.3): the proposal's
    // `decision_op` names the winner, every other row is the record of a
    // decision that arrived too late.
    if scope.wants(&id) && state != "pending" && state != "reverted" {
        if state == "accepted" || state == "rejected" {
            // v0.6.13 (M1): OR REPLACE — the reconstruction of an
            // already-decided proposal replays this record over the
            // restored rows, and the registry row is deterministic from
            // the operation itself
            tx.execute(
                "INSERT OR REPLACE INTO decisions (op_id, proposal, decision, actor, decided_at,
                                                   reason, review_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    op.op_id.to_string(),
                    id.to_string(),
                    decision,
                    op.actor,
                    decided_at.to_db_string(),
                    reason,
                    review,
                ],
            )?;
            // the registry row IS its effect — the precedent this phase
            // follows: a decision that lost the total order stays recorded
            return Ok(Applied::Whole);
        }
        return Err(CellError::Invalid(format!(
            "op {}: the proposal is `{state}`; revert the decision before deciding again",
            op.op_id
        )));
    }

    match decision.as_str() {
        "accept" => {
            // v0.6.22: an accept over a proposal that is IN THE BIN here —
            // a `delete_note` this decision did not see (who saw it is
            // refused at creation, with these words). The decision was
            // valid where it was written: it lands and stays in the log.
            // The PROPOSAL does not move: the lapide wins. It used to be
            // refused (the check read the tombstone of the row as an
            // edited one), and the arrival with it.
            //
            // The proposal's row is read by the proposal's HALF alone.
            // The target's half never reads it: a copy that
            // rematerializes the target alone holds the proposal's row
            // from ANOTHER time — on the seed 11895058361907748327 of
            // `purge_takes_only_its_family` a reject written LATER had
            // left it deleted, and the accept that came first closed
            // nothing. The target closes as it always did, whenever it
            // lives: one rule on every scope.
            let mut proposal_held = false;
            // the proposal side: the note is accepted (its text may be edited)
            if scope.wants(&id) {
                let Some(old) = read_note(tx, &id)? else {
                    return Err(CellError::NoteNotFound(id.to_string()));
                };
                let edited = body.get("edited").filter(|v| !v.is_null());
                if edited.is_none() && old.note.status == Status::Deleted {
                    proposal_held = true;
                } else {
                    // accept-with-edit: the human fixed the text while accepting
                    let mut note = match edited {
                        Some(v) => {
                            let n = Note::from_json(v).map_err(|e| {
                                CellError::Invalid(format!("op {}: bad edited note: {e}", op.op_id))
                            })?;
                            if n.id != id {
                                return Err(CellError::Invalid(format!(
                                    "op {}: the edited note changes the proposal's id",
                                    op.op_id
                                )));
                            }
                            // the edit is the payload's: a tombstone in it is
                            // refused everywhere (what is not valid in itself)
                            if n.status == Status::Deleted {
                                return Err(CellError::Invalid(
                                    "an edited proposal cannot be a tombstone".into(),
                                ));
                            }
                            n
                        }
                        None => old.note.clone(),
                    };
                    note.status = Status::Active;
                    note.updated_at = decided_at;
                    snapshot(tx, &id, old.version, &op.op_id)?;
                    write_note(tx, &note, true, true)?;
                    reindex_note(tx, &id, Some(&old))?;
                }
            }
            // the target side: the supersede closes the target when it still
            // exists (a purge may have taken it — then there is nothing to
            // close and no supersedes row, exactly like the live state after
            // that purge). The closing the creator recorded wins
            // (`target_closing`): the purge's censor keeps that field
            // verbatim, and the redacted replay must close exactly like the
            // live state did.
            if mode == "supersede"
                && let Some(target) = target
            {
                let trow = read_note(tx, &target)?;
                // v0.6.22, PER HALF: an `external` target does not close —
                // the row was the closing's work, and it is not written
                // either.
                // v0.6.24: nor does a target in the bin (`LAPIDE_WORDS`) —
                // the lapide rule of the v0.6.22, «chi non l'ha vista non
                // la muove», written for the half that closes: an accept
                // written where the target was alive used to turn its
                // tombstone `superseded` where the target was in the bin.
                // Whether the target is in the bin is asked AT THIS
                // CLOSING'S PLACE in the total order — here, where the
                // target's own half runs (the fast path, or the target's
                // replay): never the target's row «as it is now», its
                // final state, which a later lapide may have changed.
                let external = trow
                    .as_ref()
                    .is_some_and(|t| t.note.confidence == crate::format::Confidence::External);
                let deleted_here = trow
                    .as_ref()
                    .is_some_and(|t| t.note.status == Status::Deleted);
                // v0.6.24 (A): does THIS decision stand in the set? It
                // ruled at its place — it did not lose the total order
                // to another decision — and the set holds no cancel of it
                // that took effect. When it does not stand, the closing
                // never applied: the target's state is what its OTHER
                // operations give, in the total order — never the
                // photograph the decision took of it (`target_before`,
                // kept in the body as a trace: it no longer decides
                // anything). The same word as a closer the set purged
                // (K1), asked of the set and never of the arrival order.
                let stands =
                    super::material::decision_standing_in_set(tx, &op.op_id, &id)?.stands();
                // the CLOSE belongs to the target's half alone, and so does
                // the link row (v0.6.24: it is the target's word, as a
                // supersede's row is the old side's — `apply_supersede`;
                // the proposal's materialization keeps it). The target's
                // half runs wherever the operation applies, on every copy.
                if scope.wants(&target)
                    && let Some(trow) = &trow
                {
                    if external {
                        closing_held = true;
                        take_back_the_row(tx, &id, &target)?;
                    } else if deleted_here {
                        closing_held = true;
                        take_back_the_row(tx, &id, &target)?;
                        hold_the_closing(tx, &target, trow, op)?;
                    } else if !stands {
                        // a dominated half keeps its photograph and its
                        // version slot (L1): the numbering is the note's
                        // own history and does not move with the rules —
                        // where the decision was written it ruled and
                        // counted. It closes nothing and writes no row.
                        // Nor does it take one: the decision that LOST
                        // leaves the row of the one that won, and the
                        // row of an ANNULLED one goes with the cancel
                        // that names this note (`reopen_target`, in this
                        // half — the only cancel that annuls it)
                        snapshot(tx, &target, trow.version, &op.op_id)?;
                        super::material::consume_version_slot(tx, &target)?;
                    } else {
                        // the closing the creator recorded wins; the fallback
                        // is a function of the op content alone (the decision
                        // date), never of another note's CURRENT state
                        let computed = crate::format::Validity(decided_at.get().date(), None);
                        let closing = body
                            .get("target_closing")
                            .and_then(Value::as_str)
                            .and_then(|s| Validity::parse(s).ok())
                            .unwrap_or(computed);
                        snapshot(tx, &target, trow.version, &op.op_id)?;
                        let mut t = trow.note.clone();
                        t.status = Status::Superseded;
                        t.valid_to = Some(closing);
                        t.updated_at = decided_at;
                        write_note(tx, &t, true, false)?;
                        reindex_note(tx, &target, Some(trow))?;
                        tx.execute(
                            "INSERT OR IGNORE INTO supersedes (new_id, old_id) VALUES (?1, ?2)",
                            rusqlite::params![id.to_string(), target.to_string()],
                        )?;
                    }
                }
            }
            // in the bin: the proposal's half moved nothing, and the
            // queue and the registry stay as the lapide left them
            if proposal_held {
                return Ok(Applied::Held {
                    words: "an edited proposal cannot be a tombstone".into(),
                });
            }
        }
        "reject" => {
            // v0.6.24: the target's half. A refusal that STANDS refuses the
            // correction: nothing of the proposal corrects the target, and
            // the row an accept that lost left on the device that wrote it
            // goes. A refusal that lost leaves the row of the decision that
            // won, as a lost accept does (`!stands`, above).
            // On every road alike — the whole application of a local
            // refusal (`Scope::Full`) and the target's replay — so that
            // the live cell and its reconstruction read the same row
            if let Some(target) = target
                && scope.wants(&target)
                && super::material::decision_standing_in_set(tx, &op.op_id, &id)?.stands()
            {
                take_back_the_row(tx, &id, &target)?;
            }
            if !scope.wants(&id) {
                return Ok(Applied::Whole);
            }
            let Some(old) = read_note(tx, &id)? else {
                return Err(CellError::NoteNotFound(id.to_string()));
            };
            snapshot(tx, &id, old.version, &op.op_id)?;
            let mut note = old.note.clone();
            note.status = Status::Deleted; // the lapide: the text stays, the revert can undo
            note.updated_at = decided_at;
            write_note(tx, &note, true, false)?;
            reindex_note(tx, &id, Some(&old))?;
            super::vectors::delete_note_vectors(tx, &id)?;
        }
        other => {
            return Err(CellError::Invalid(format!(
                "op {}: unknown decision `{other}`",
                op.op_id
            )));
        }
    }
    if !scope.wants(&id) {
        return Ok(Applied::closes(closing_held));
    }
    tx.execute(
        "UPDATE proposals SET state = ?2, decision_op = ?3, decided_by = ?4, decided_at = ?5,
                             decision_reason = ?6, review_json = ?7, auto_failed = 0
         WHERE note_id = ?1",
        rusqlite::params![
            id.to_string(),
            if decision == "accept" {
                "accepted"
            } else {
                "rejected"
            },
            op.op_id.to_string(),
            op.actor,
            decided_at.to_db_string(),
            reason,
            review,
        ],
    )?;
    tx.execute(
        "INSERT INTO decisions (op_id, proposal, decision, actor, decided_at, reason, review_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            op.op_id.to_string(),
            id.to_string(),
            decision,
            op.actor,
            decided_at.to_db_string(),
            reason,
            review,
        ],
    )?;
    Ok(Applied::closes(closing_held))
}

/// v0.6.22: the `supersedes` row of a closing that did not happen — the
/// target is `external` and does not close. A copy may hold the row from
/// an application that ran before the target became `external` (the
/// closing's own half, or the new note's); the target's replay in total
/// order takes it back, so the row is a function of the set.
/// v0.7.0: also for a closing the grants did not let happen (`material::
/// held_half`, and the correction that lands as a proposal).
pub(crate) fn take_back_the_row(
    tx: &Transaction<'_>,
    new_id: &Ulid,
    old_id: &Ulid,
) -> Result<(), CellError> {
    tx.execute(
        "DELETE FROM supersedes WHERE new_id = ?1 AND old_id = ?2",
        rusqlite::params![new_id.to_string(), old_id.to_string()],
    )?;
    Ok(())
}

/// Cancel a decision: the proposal returns to the queue (quarantined again,
/// invisible), and the history gains an operation instead of losing one —
/// the `git revert` of the log. The target of the annulled decision (when
/// the decision closed one) keeps the state its OWN operations give: since
/// v0.6.24 the annulled closing is a dominated half of the target's
/// replay (`reopen_target`). A `purged` body (the content was purged after the decision)
/// changes no state: the op row is the audit that the decision was
/// cancelled, nothing more.
fn apply_revert_decision(
    tx: &Transaction<'_>,
    op: &Op,
    scope: Scope,
) -> Result<Applied, CellError> {
    let decision_op = Ulid::from_string(&body_str(op, "decision")?)
        .map_err(|_| CellError::Invalid(format!("op {}: bad decision id", op.op_id)))?;
    let body = op.body.as_ref().unwrap_or(&Value::Null);
    if body.get("censored").and_then(Value::as_bool) == Some(true) {
        // the purge of the proposal kept only what outlives it: the target
        // it named. The registry rows it touched are gone on both sides
        // (the live purge deleted them; this replay never wrote them — the
        // decide op is censored too). The target side alone — which, since
        // v0.6.24, writes nothing: the censor kept `restore_target` for the
        // reopen of the v0.6.5, and it is a trace now, like in every body.
        return reopen_target(tx, op, body, scope);
    }
    if body.get("purged").and_then(Value::as_bool) == Some(true) {
        return Ok(Applied::Whole); // nothing survives the purge: audit only
    }
    // the target a revert concerns belongs to another object's half; the
    // registry and the proposal note are the proposal's own
    let Some(id) = op.note_id else {
        return Err(CellError::Invalid(format!(
            "op {}: revert_decision needs `note_id`",
            op.op_id
        )));
    };
    if !scope.wants(&id) {
        return reopen_target(tx, op, body, scope);
    }
    let decided_at = crate::format::At::parse(&body_str(op, "decided_at")?)
        .map_err(|e| CellError::Invalid(format!("bad `decided_at`: {e}")))?;
    // the proposal note goes back to the queue — the photograph comes
    // FIRST (v0.6.13, M1): the whole-object anchor holds the state this
    // operation FOUND, and the queue/registry updates below are its
    // effect, never part of what it observed
    let old = read_note(tx, &id)?;
    if let Some(old) = &old {
        snapshot(tx, &id, old.version, &op.op_id)?;
    }
    // cancel the decision — once, and only the decision that RULED the
    // queue. A revert that finds nothing to cancel (a concurrent revert
    // won the total order, or the decision is unknown here yet) is the
    // record of a cancelled cancellation: no state moves.
    // v0.6.24: a decision that LOST the total order never ruled anything
    // — its row is the record, «decisione superata» — and a cancel of an
    // operation without effect is without effect: it used to send the
    // proposal back to the queue while the decision that won still stood
    // in the registry. The queue's `decision_op` names the one that rules,
    // here, at this operation's own place in the replay.
    let n = tx.execute(
        "UPDATE decisions SET reverted_by = ?2
          WHERE op_id = ?1 AND reverted_by IS NULL
            AND ?1 = (SELECT decision_op FROM proposals WHERE note_id = ?3)",
        rusqlite::params![
            decision_op.to_string(),
            op.op_id.to_string(),
            id.to_string()
        ],
    )?;
    if n == 0 {
        return Ok(Applied::Whole);
    }
    let n = tx.execute(
        "UPDATE proposals SET state = 'reverted', decision_op = NULL, decided_by = NULL,
                              decided_at = NULL, decision_reason = NULL
         WHERE note_id = ?1",
        [id.to_string()],
    )?;
    if n == 0 {
        // v0.6.22: no queue row under this id — unreachable as far as the
        // inventory goes (the note's row, its queue row and its registry
        // rows are written and removed together); held, never refused
        return Ok(Applied::Held {
            words: format!("op {}: note {id} is not a proposal", op.op_id),
        });
    }
    let Some(old) = old else {
        // v0.6.22: the queue row and the registry are there, the note's
        // row is not — unreachable as far as the inventory goes; the
        // cancellation is recorded, the note has no queue to go back to
        return Ok(Applied::Held {
            words: format!("op {}: the proposal note {id} is gone", op.op_id),
        });
    };
    let mut note = old.note.clone();
    note.status = Status::Quarantined;
    note.updated_at = decided_at;
    write_note(tx, &note, true, false)?;
    reindex_note(tx, &id, Some(&old))?;
    // the target's half (v0.6.24: no state — the target's own operations
    // decide it, `reopen_target`)
    reopen_target(tx, op, body, scope)
}

/// The half of a cancel that concerns the TARGET of the annulled decision.
/// v0.6.24: it **writes no state**. The target's state is what its own
/// operations give without the closing the cancel annulled — the closing
/// is a dominated half from the moment the cancel is in the set
/// (`apply_decide`), and the target replays when the cancel arrives
/// (`material::arrive`), as the co-objects of a purge do. Until the
/// v0.6.23 this half wrote the photograph the decision had taken of the
/// target (`target_before` → `restore_target`: the state as WHO DECIDED
/// held it, on their device, at that moment) over whatever the target had
/// become — its own return to the queue included — and a note left the
/// quarantine with no decision after its entry (M3; `open-defects.txt` of
/// the v0.6.23, seed `2339631127619409434`). The field stays in the body:
/// the schema and the format do not change, and it still names the
/// target's object in the index; it no longer decides anything.
///
/// What the half still does — in the TARGET's half alone (v0.6.24: the
/// `supersedes` row is the target's word — `apply_decide` writes it
/// there, and the proposal's materialization keeps it): it takes back the
/// row the decision wrote, since a copy that applied the decision before
/// the cancel arrived holds it; and the target keeps its photograph and
/// its version slot (L1): the numbering never moved with the rules, and a
/// `restore` written above the cancel still finds its version. The
/// proposal's half touches no row: a proposal reconstructed alone, after
/// a NEW decision stood on it, would take back the row that decision
/// wrote. And only the cancel that TOOK EFFECT reaches the row and the
/// slot: the proposal's half asks its registry (`reverted_by`, set
/// once); this half holds no registry and asks the set, which reads the
/// decisions and their cancels as that registry does
/// (`material::cancel_took_effect`). The cancel of a decision that lost,
/// or a concurrent one that lost, is a record: it leaves the row of the
/// decision that stands, and takes no slot.
fn reopen_target(
    tx: &Transaction<'_>,
    op: &Op,
    body: &Value,
    scope: Scope,
) -> Result<Applied, CellError> {
    let Some(v) = body.get("restore_target").filter(|v| !v.is_null()) else {
        return Ok(Applied::Whole);
    };
    let t_id = v
        .get("id")
        .and_then(Value::as_str)
        .and_then(|s| Ulid::from_string(s).ok())
        .ok_or_else(|| CellError::Invalid(format!("op {}: bad restore_target", op.op_id)))?;
    if !scope.wants(&t_id) {
        return Ok(Applied::Whole);
    }
    // v0.6.24: nor on a LOCAL write's fast path — the whole operation,
    // `Scope::Full`. The target's replay does this half, right after
    // (`material::replay_the_restored_target`), as the arrival's does
    // (`material::arrive` never hands a cancel's target to the fast
    // path). Running here it photographed the target as the fast path
    // found it — still closed by the decision the cancel annuls — and
    // under a cut that photograph was the anchor, written back byte for
    // byte over the one the replay took: the live cell and its
    // reconstruction disagreed on that row (the hunt's seed
    // `16763048165811052290`)
    if matches!(scope, Scope::Full) {
        return Ok(Applied::Whole);
    }
    if let Some(proposal) = op.note_id
        && !super::material::cancel_took_effect(tx, &op.op_id, &proposal)?
    {
        return Ok(Applied::Whole);
    }
    tx.execute(
        "DELETE FROM supersedes WHERE new_id = ?1 AND old_id = ?2",
        rusqlite::params![
            op.note_id.map(|n| n.to_string()).unwrap_or_default(),
            t_id.to_string()
        ],
    )?;
    let Some(trow) = read_note(tx, &t_id)? else {
        return Ok(Applied::Whole); // a purge took the target: nothing of it is left
    };
    snapshot(tx, &t_id, trow.version, &op.op_id)?;
    super::material::consume_version_slot(tx, &t_id)?;
    Ok(Applied::Whole)
}

/// The cell's policy, an operation of the log (P2 owns the semantics; P1
/// introduces the op with the schema so the history can say who allowed
/// what, and when). The body IS the policy document.
/// The Merkle root over the wire identities of a set of operations (v0.6,
/// P1.6): the content hashes sorted, paired, hashed; an odd level carries
/// its last leaf twice. Order-independent — two copies that hold the same
/// operations, however they arrived, compute the same root.
pub fn merkle_root(content_hashes: &mut [String]) -> String {
    content_hashes.sort();
    let mut level: Vec<[u8; 32]> = content_hashes
        .iter()
        .filter_map(|h| {
            let bytes = blake3::Hash::from_hex(h).ok()?;
            let mut out = [0_u8; 32];
            out.copy_from_slice(bytes.as_bytes());
            Some(out)
        })
        .collect::<Vec<_>>();
    if level.is_empty() {
        return blake3::Hasher::new().finalize().to_hex().to_string();
    }
    while level.len() > 1 {
        let mut next: Vec<[u8; 32]> = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i < level.len() {
            let a = level[i];
            let b = if i + 1 < level.len() {
                level[i + 1]
            } else {
                level[i]
            };
            let mut h = blake3::Hasher::new();
            h.update(&a);
            h.update(&b);
            let mut out = [0_u8; 32];
            out.copy_from_slice(h.finalize().as_bytes());
            next.push(out);
            i += 2;
        }
        level = next;
    }
    blake3::Hash::from_bytes(level[0]).to_hex().to_string()
}

/// The cell becomes shared (v0.6, P1.6): the sharing device records the
/// Merkle root of everything written before the sync era, so an unsigned
/// operation is accepted only under the root that covers it — the
/// signatures of P2 hang the device's key on this very op.
fn apply_adopt(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let root = body_str(op, "root")?;
    let count = op
        .body
        .as_ref()
        .and_then(|b| b.get("count"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('adopted_root', ?1)
         ON CONFLICT(key) DO UPDATE SET value = ?1",
        [root],
    )?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('adopted_count', ?1)
         ON CONFLICT(key) DO UPDATE SET value = ?1",
        [count.to_string()],
    )?;
    Ok(Applied::Whole)
}

fn apply_set_policy(tx: &Transaction<'_>, op: &Op) -> Result<Applied, CellError> {
    let Some(body) = op.body.as_ref() else {
        return Ok(Applied::Whole);
    };
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('policy', ?1)
         ON CONFLICT(key) DO UPDATE SET value = ?1",
        [canonical_json(body)],
    )?;
    Ok(Applied::Whole)
}

/// Read every op row in sequence order (for replay and verification), with
/// the joined payload when it still exists.
///
/// # Errors
/// [`CellError::Db`] on SQL failure or malformed rows.
pub fn read_ops(conn: &Connection) -> Result<Vec<Op>, CellError> {
    let mut stmt = conn.prepare(
        "SELECT o.seq, o.op_id, o.hlc, o.actor, o.kind, o.note_id, o.base, o.content_hash,
                o.payload_digest, o.payload_state, p.salt, p.body, o.prev_hash, o.hash, o.device, o.sig
         FROM ops o LEFT JOIN op_payloads p ON p.op_id = o.op_id
         ORDER BY o.seq",
    )?;
    let ops = stmt
        .query_map([], |r| {
            Ok(op_from_row(OpRow {
                seq: r.get(0)?,
                op_id: &r.get::<_, String>(1)?,
                hlc: &r.get::<_, String>(2)?,
                actor: &r.get::<_, String>(3)?,
                kind: &r.get::<_, String>(4)?,
                note_id: r.get::<_, Option<String>>(5)?.as_deref(),
                base: r.get::<_, Option<String>>(6)?.as_deref(),
                content_hash: &r.get::<_, String>(7)?,
                payload_digest: &r.get::<_, String>(8)?,
                payload_state: &r.get::<_, String>(9)?,
                salt: r.get::<_, Option<Vec<u8>>>(10)?.as_deref(),
                body_json: r.get::<_, Option<String>>(11)?.as_deref(),
                prev_hash: &r.get::<_, String>(12)?,
                hash: &r.get::<_, String>(13)?,
                device: r.get::<_, Option<String>>(14)?.as_deref(),
                sig: r.get::<_, Option<String>>(15)?.as_deref(),
            }))
        })?
        .collect::<Result<Result<Vec<_>, _>, _>>()??;
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The v2 golden vector: a fixed salt, a known body, the digest and the
    /// chain hash that must come out. Any silent change of the canonical JSON
    /// or of the envelope shape breaks this before it breaks a cell.
    #[test]
    fn hash_golden_vector_v2() {
        let salt = [7_u8; 16];
        let body: Value = serde_json::json!({ "note": { "body": "corpo", "x": 1 } });
        let digest = payload_digest(&salt, &body);
        assert_eq!(
            digest,
            "aeff683a134c22f54b920c36db80d1f730083f862962decd73876ac533fb34d3"
        );
        // keys sorted, no spaces: the envelope is the row, not the payload
        let mut op = make_op(OpParts {
            op_id: Ulid::from_string("01F7ZQ6VTSATW2BQ5Z9R0P1S8T").unwrap(/* test-only */),
            hlc: crate::hlc::Hlc::parse("01a17720ca0000000007.0123456789ab").unwrap(/* t */),
            actor: "engramma".into(),
            kind: OpKind::PutNote,
            note_id: Some(Ulid::from_string("01F7ZQ6VTSATW2BQ5Z9R0P1S8T").unwrap(/* t */)),
            base: None,
            body,
            salt: salt.to_vec(),
            device: None,
            sig: None,
        })
        .unwrap(/* test-only */);
        op.seal(GENESIS_HASH);
        assert_eq!(
            op.envelope_json(),
            "{\"actor\":\"engramma\",\"hlc\":\"01a17720ca0000000007.0123456789ab\",\
             \"kind\":\"put_note\",\"note_id\":\"01F7ZQ6VTSATW2BQ5Z9R0P1S8T\",\
             \"op_id\":\"01F7ZQ6VTSATW2BQ5Z9R0P1S8T\",\
             \"payload_digest\":\"aeff683a134c22f54b920c36db80d1f730083f862962decd73876ac533fb34d3\"}"
        );
        assert_eq!(
            op.hash,
            "13c81593af51e2faf2f301fdf1a2c85172048bc25c5cec2bb12411e974849418"
        );
    }

    /// The v1 rule stays frozen for the migration.
    #[test]
    fn hash_golden_vector_v1() {
        let mut m = serde_json::Map::new();
        m.insert("x".into(), serde_json::json!(1));
        m.insert("kind".into(), serde_json::json!("init"));
        m.insert("note_id".into(), serde_json::Value::Null);
        m.insert(
            "hlc".into(),
            serde_json::json!("01a17720ca0000000007.0123456789ab"),
        );
        m.insert(
            "op_id".into(),
            serde_json::json!("01F7ZQ6VTSATW2BQ5Z9R0P1S8T"),
        );
        m.insert("actor".into(), serde_json::json!("engramma"));
        let canonical = canonical_json(&serde_json::Value::Object(m));
        assert_eq!(
            op_hash_v1(GENESIS_HASH, &canonical),
            "a217239290ba91e17196ab1812bd01a1e3d05e71f6048387017212636c555d46"
        );
    }

    /// The hand-rolled canonical content must be byte-identical to the
    /// serde form for ANY actor string — including control characters and
    /// quotes — because a content_hash that moves would break every old
    /// row's verification.
    #[test]
    fn hand_rolled_content_matches_serde_bytes() {
        let cases = [
            "user@cli",
            "mcp:claude-desktop",
            "a\"quote",
            "back\\slash",
            "line\nbreak",
            "tab\there",
            "ctrl\u{1}x",
            "unicode àèìòù",
            "",
        ];
        for actor in cases {
            let op_id = Ulid::from_string("01F7ZQ6VTSATW2BQ5Z9R0P1S8T").unwrap(/* t */);
            let hlc = crate::hlc::Hlc::parse("01a17720ca0000000007.0123456789ab").unwrap(/* t */);
            let note = Ulid::from_string("01F7ZQ6VTSATW2BQ5Z9R0P1S8T").unwrap(/* t */);
            for (nid, base) in [(Some(note), None), (None, Some("deadbeef"))] {
                let hand = content_json(&op_id, &hlc, actor, OpKind::PutNote, nid, base, "digest");
                let hand = match &hand {
                    Value::String(s) => s.clone(),
                    v => v.to_string(),
                };
                let note_json = nid
                    .map(|u| Value::String(u.to_string()))
                    .unwrap_or(Value::Null);
                let mut serde_form = serde_json::json!({
                    "actor": actor,
                    "hlc": hlc.to_string(),
                    "kind": "put_note",
                    "note_id": note_json,
                    "op_id": op_id.to_string(),
                    "payload_digest": "digest",
                });
                if let Some(b) = base {
                    serde_form["base"] = Value::String(b.into());
                }
                // the canonical form, whatever order the map holds: from
                // the v0.7.0 the engine's maps may be insertion-ordered
                assert_eq!(hand, canonical_json(&serde_form), "actor {actor:?}");
            }
        }
    }

    /// v0.7.0: the canonical JSON is a function of the VALUE, not of the
    /// order its maps hold — a dependency may turn serde_json's
    /// `preserve_order` on (`cedar-policy-core` does), and the digest of an
    /// operation must not move with it. Both roads — the map that already
    /// iterates sorted, and the one that does not — write the same bytes.
    #[test]
    fn canonical_json_does_not_depend_on_the_map_order() {
        let mut sorted = serde_json::Map::new();
        for k in ["a", "b", "c"] {
            sorted.insert(
                k.into(),
                serde_json::json!({ "x": 1, "y": [1, {"k": "v", "a": null}] }),
            );
        }
        let mut unsorted = serde_json::Map::new();
        for k in ["c", "a", "b"] {
            let mut inner = serde_json::Map::new();
            inner.insert("y".into(), serde_json::json!([1, {"k": "v", "a": null}]));
            inner.insert("x".into(), serde_json::json!(1));
            unsorted.insert(k.into(), Value::Object(inner));
        }
        let want = r#"{"a":{"x":1,"y":[1,{"a":null,"k":"v"}]},"b":{"x":1,"y":[1,{"a":null,"k":"v"}]},"c":{"x":1,"y":[1,{"a":null,"k":"v"}]}}"#;
        assert_eq!(canonical_json(&Value::Object(sorted)), want);
        assert_eq!(canonical_json(&Value::Object(unsorted)), want);
        // scalars and escapes as serde_json writes them
        assert_eq!(
            canonical_json(&serde_json::json!("a\"b\n")),
            "\"a\\\"b\\n\""
        );
        assert_eq!(
            canonical_json(&serde_json::json!([1, -2.5, true, null])),
            r#"[1,-2.5,true,null]"#
        );
        assert_eq!(canonical_json(&serde_json::json!({})), "{}");
        assert_eq!(canonical_json(&serde_json::Value::Null), "null");
    }

    #[test]
    fn body_cannot_smuggle_envelope_keys() {
        let hlc = crate::hlc::Hlc::parse("01a17720ca0000000007.0123456789ab").unwrap(/* t */);
        let parts = |body| OpParts {
            op_id: Ulid::nil(),
            hlc: hlc.clone(),
            actor: "engramma".into(),
            kind: OpKind::Init,
            note_id: None,
            base: None,
            body,
            salt: vec![0; 16],
            device: None,
            sig: None,
        };
        assert!(make_op(parts(serde_json::json!({ "kind": "confirm" }))).is_err());
        assert!(make_op(parts(serde_json::json!([]))).is_err());
    }
}

#[cfg(test)]
mod merkle_proof_tests {
    use super::*;

    /// The proof of every leaf walks to the very root `merkle_root`
    /// computes — for every set size around the powers of two, where the
    /// odd-leaf duplication kicks in.
    #[test]
    fn every_leaf_proves_to_the_root() {
        for n in [1_usize, 2, 3, 4, 5, 7, 8, 9, 16, 17, 100, 1000] {
            let hashes: Vec<String> = (0..n)
                .map(|i| blake3::hash(&(i as u64).to_le_bytes()).to_hex().to_string())
                .collect();
            let root = merkle_root(&mut hashes.clone());
            for target in &hashes {
                let path = merkle_prove(&mut hashes.clone(), target)
                    .unwrap_or_else(|e| panic!("n={n}: {e}"));
                assert_eq!(
                    merkle_root_with(target, &path).as_deref(),
                    Some(root.as_str()),
                    "n={n} leaf {target} proves to the root"
                );
            }
        }
    }

    /// A proof for a leaf that is not in the set cannot be built, and a
    /// tampered step walks somewhere else.
    #[test]
    fn a_proof_cannot_be_forged() {
        let mut hashes: Vec<String> = (0..7)
            .map(|i| blake3::hash(&(i as u64).to_le_bytes()).to_hex().to_string())
            .collect();
        let outsider = blake3::hash(&[255_u8; 8]).to_hex().to_string();
        assert!(merkle_prove(&mut hashes.clone(), &outsider).is_err());
        let target = hashes[3].clone();
        let mut path = merkle_prove(&mut hashes.clone(), &target).unwrap(/* t */);
        let root = merkle_root(&mut hashes);
        assert_eq!(
            merkle_root_with(&target, &path).as_deref(),
            Some(root.as_str())
        );
        path[0].sibling[0] ^= 0xff;
        assert_ne!(
            merkle_root_with(&target, &path).as_deref(),
            Some(root.as_str())
        );
    }
}

#[cfg(test)]
mod tag_prune_cost {
    use crate::cell::testkit::{note, vm_steps};

    /// A cell of `n` notes, a tag of their own each (the story cell of
    /// Homun), and the VM instructions of ONE rewrite that changes a body:
    /// the road that materializes the note and ends with the prune of the
    /// tags.
    fn steps_of_a_rewrite(n: u64) -> u64 {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* test-only */);
        let cell =
            crate::Cell::create_unjudged(&dir.path().join("a.sqlite"), "a", "user").unwrap(/* t */);
        for i in 0..n {
            cell.put_note(&note(i, "il corpo"), "user")
                .expect(/* t */ "put");
        }
        vm_steps(&cell, || {
            cell.put_note(&note(0, "un altro corpo"), "user")
                .expect(/* t */ "the rewrite");
        })
    }

    /// v0.6.21 (F2, B): the prune of the `tags` table is PROPORTIONAL TO
    /// THE NOTE. Until B every materialization compared the whole table
    /// with every `note_tags` row, T × N: with eight times the notes the
    /// one rewrite cost sixty-four times the instructions (726 316 at 400
    /// notes, 2 889 716 at 800, measured before the correction). Now the
    /// cost of a rewrite does not follow the size of the cell: it looks at
    /// the tags the note carried, one indexed lookup each (3 014 at 200
    /// notes and at 1 600 alike).
    #[test]
    fn the_rewrite_of_a_tagged_note_does_not_follow_the_size_of_the_cell() {
        let small = steps_of_a_rewrite(200);
        let big = steps_of_a_rewrite(1_600);
        assert!(
            big * 2 < small * 3,
            "eight times the notes, {} instructions against {}: the prune follows the size of the cell",
            big,
            small
        );
    }
}
