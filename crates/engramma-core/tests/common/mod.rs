// SPDX-License-Identifier: Apache-2.0

//! The shared stage of the v0.6.4 conflict tests: fixed clocks,
//! deterministic mints, a shared init, and the open-copies reader.

#![allow(dead_code)]

use engramma_core::cell::ops::Op;
use engramma_core::format::{At, Note, NoteType};
use engramma_core::{Cell, Confidence, NotePatch, Status};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use time::OffsetDateTime;
use ulid::Ulid;

/// A fixed «now» far from the real clock, so every HLC in the case is
/// chosen by the test, never by the wall.
pub const K: u64 = 1_800_400_000_000;

pub fn now() -> At {
    At(OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* fixed */))
}

pub fn base_note(id: u32, body: &str) -> Note {
    Note {
        id: Ulid::from_string(&format!("01{}{:08}", "0".repeat(16), id))
            .unwrap(/* test-only: valid Crockford */),
        note_type: NoteType::Fact,
        title: Some("il titolo di partenza".into()),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: None,
        source: "test".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now(),
        updated_at: now(),
        extensions: vec![],
    }
}

/// v0.6.12 (L3): a test folder with OUR name. A run killed mid-flight
/// (Ctrl-C on a long hunt: SIGINT kills without unwinding, and the
/// `TempDir` drops never run) leaves behind whatever folders were in
/// flight — the three `.tmp*` of the 21st of November, with `a.sqlite`,
/// `b.sqlite` and `c.sqlite` inside, were exactly that. With a name of
/// our own the NEXT suite run can tell them from every other process's
/// folders and sweep them once they are stale (below). A test that
/// FAILS leaves nothing instead: the panic unwinds, the drops run.
pub fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "a fresh folder")
}

/// v0.6.12 (L3): sweep the STALE test folders a killed run left behind.
/// Only `engramma-test-*` folders older than six hours go: ours by
/// name, stale by age — a folder another test of THIS run holds is
/// seconds old, and a folder that is not ours is never touched (the
/// system's `$TMPDIR` is shared with every other process). Best effort
/// by design: a folder that refuses to go waits for the next sweep.
pub fn sweep_stale_test_dirs() -> usize {
    let tmp = std::env::temp_dir();
    let threshold = std::time::Duration::from_secs(6 * 3600);
    let now = std::time::SystemTime::now();
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return 0;
    };
    let mut swept = 0;
    for e in entries.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("engramma-test-") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&p) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let modified = meta.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or_default() <= threshold {
            continue;
        }
        if std::fs::remove_dir_all(&p).is_ok() {
            swept += 1;
        }
    }
    swept
}

/// A copy and the folder that holds its file (the folder outlives the
/// cell: fields drop in declaration order).
pub struct Kept {
    cell: Cell,
    _dir: tempfile::TempDir,
}

impl std::ops::Deref for Kept {
    type Target = Cell;
    fn deref(&self) -> &Cell {
        &self.cell
    }
}

/// v0.7.0: the example set of `spec/concessioni/esempio-atti.json`, as acts
/// (the documentation's flat form: `hlc_ms` is the instant, the node and
/// the signature are the example's). The tests assert that this set
/// decides what the DESIGN says it decides.
#[must_use]
pub fn example_acts() -> Vec<engramma_core::Act> {
    use engramma_core::{Act, ActBody, Action};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/concessioni/esempio-atti.json");
    let text = std::fs::read_to_string(&path).unwrap(/* the example is in the repo */);
    let v: serde_json::Value = serde_json::from_str(&text).unwrap(/* t */);
    let s = |a: &serde_json::Value, k: &str| a[k].as_str().unwrap_or_default().to_string();
    let opt = |a: &serde_json::Value, k: &str| a[k].as_str().map(str::to_string);
    let ms = |a: &serde_json::Value, k: &str| a[k].as_u64();
    let acts = |a: &serde_json::Value| {
        a["actions"]
            .as_array()
            .map(|xs| {
                xs.iter()
                    .map(|x| Action::parse(x.as_str().unwrap_or_default()).unwrap(/* t */))
                    .collect()
            })
            .unwrap_or_default()
    };
    let list = |a: &serde_json::Value, k: &str| {
        a[k].as_array()
            .map(|xs| {
                xs.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    v["attivi"]
        .as_array()
            .unwrap(/* t */)
        .iter()
        .map(|a| {
            let body = match s(a, "kind").as_str() {
                "collega" => ActBody::Collega {
                    tool: s(a, "tool"),
                    actor: s(a, "actor"),
                    label: s(a, "label"),
                    source: s(a, "source"),
                    oauth_grant: opt(a, "oauth_grant"),
                },
                "concedi" => ActBody::Concedi {
                    subject: s(a, "subject"),
                    cell: opt(a, "cell"),
                    actions: acts(a),
                    until_ms: ms(a, "until_ms"),
                    seen: list(a, "seen"),
                    answers: opt(a, "answers"),
                    note: s(a, "note"),
                },
                "restringi" => ActBody::Restringi {
                    subject: s(a, "subject"),
                    cell: opt(a, "cell"),
                    grant: opt(a, "grant"),
                    actions: acts(a),
                    until_ms: ms(a, "until_ms"),
                    note: s(a, "note"),
                },
                "revoca" => ActBody::Revoca {
                    subject: s(a, "subject"),
                    cell: opt(a, "cell"),
                    grant: opt(a, "grant"),
                    note: s(a, "note"),
                },
                "richiedi" => ActBody::Richiedi {
                    subject: s(a, "subject"),
                    cell: s(a, "cell"),
                    actions: acts(a),
                    until_ms: ms(a, "until_ms"),
                    note: s(a, "note"),
                },
                "nega" => ActBody::Nega {
                    grant: s(a, "grant"),
                    note: s(a, "note"),
                },
                other => panic!("the example names a kind the set does not know: {other}"),
            };
            Act {
                id: s(a, "id"),
                hlc: engramma_core::hlc::Hlc {
                    physical_ms: a["hlc_ms"].as_u64().unwrap_or_default(),
                    counter: 0,
                    node: "esempio".into(),
                },
                body,
                by: "esempio".into(),
                sig: String::new(),
            }
        })
        .collect()
}

/// v0.7.0: a test device that signs acts — an Ed25519 key, the id is the
/// public key (as the sync crate's `DeviceKey`, without the derivation).
#[derive(Clone)]
pub struct TestDevice {
    /// The signing key.
    pub key: ed25519_dalek::SigningKey,
    /// The device id (the public key, hex).
    pub id: String,
}

impl TestDevice {
    /// A new random device.
    #[must_use]
    pub fn new() -> Self {
        let mut seed = [0_u8; 32];
        getrandom::fill(&mut seed).expect(/* test-only */ "randomness");
        Self::from_seed(seed)
    }

    /// A device from a known seed.
    #[must_use]
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let id = key
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Self { key, id }
    }

    /// Sign `content`, base64url — the form the registry stores.
    #[must_use]
    pub fn sign(&self, content: &[u8]) -> String {
        use base64ct::{Base64UrlUnpadded as B64, Encoding};
        use ed25519_dalek::Signer;
        B64::encode_string(&self.key.sign(content).to_bytes())
    }

    /// Verify a signature of `device` over `content`.
    #[must_use]
    pub fn verifies(device: &str, content: &[u8], sig: &str) -> bool {
        use base64ct::{Base64UrlUnpadded as B64, Encoding};
        use ed25519_dalek::Verifier;
        let bytes = device.as_bytes();
        if bytes.len() != 64 {
            return false;
        }
        let mut key = [0_u8; 32];
        for (i, chunk) in bytes.chunks(2).enumerate() {
            let (Some(hi), Some(lo)) = (
                (chunk[0] as char).to_digit(16),
                (chunk[1] as char).to_digit(16),
            ) else {
                return false;
            };
            key[i] = ((hi as u8) << 4) | lo as u8;
        }
        let (Ok(sig), Ok(pk)) = (
            B64::decode_vec(sig),
            ed25519_dalek::VerifyingKey::from_bytes(&key),
        ) else {
            return false;
        };
        let Ok(sig) = ed25519_dalek::Signature::from_slice(&sig) else {
            return false;
        };
        pk.verify(content, &sig).is_ok()
    }
}

impl Default for TestDevice {
    fn default() -> Self {
        Self::new()
    }
}

/// The root's live members, as the tests hold them: the ids that may sign.
pub struct LiveDevices(pub Vec<String>);

impl engramma_core::grants::registry::Members for LiveDevices {
    fn is_live(&self, device: &str) -> bool {
        self.0.iter().any(|d| d == device)
    }
    fn verifies(&self, device: &str, content: &[u8], sig: &str) -> bool {
        TestDevice::verifies(device, content, sig)
    }
}

/// The test device as the cell's and the registry's signer.
impl engramma_core::cell::ops::Signer for TestDevice {
    fn device_id(&self) -> String {
        self.id.clone()
    }
    fn sign(&self, msg: &[u8]) -> String {
        TestDevice::sign(self, msg)
    }
    fn verify(device: &str, msg: &[u8], sig: &str) -> bool {
        TestDevice::verifies(device, msg, sig)
    }
}

/// A cell with a hand-set wall clock (the test moves it between writes)
/// and a deterministic mint, so every HLC and every id is chosen by the
/// case, not by the machine.
pub fn cell_with(name: &str) -> (Kept, Arc<AtomicU64>) {
    let wall = Arc::new(AtomicU64::new(K));
    let dir = test_dir();
    let cell = Cell::open_bare(&dir.path().join(format!("{name}.sqlite"))).unwrap(/* t */);
    let w = Arc::clone(&wall);
    cell.inject_clock(engramma_core::hlc::HlcClock::new(
        format!("{name}000000000x"),
        move || w.load(Ordering::SeqCst),
    ))
    .unwrap(/* t */);
    let n = Arc::new(Mutex::new(0_u64));
    let tag = name.to_string();
    cell.inject_minter(Arc::new(move || {
        let mut g = n.lock().map_err(|_| engramma_core::CellError::Db("mint".into()))?;
        *g += 1;
        let h = blake3::hash(format!("mint/{tag}/{}", *g).as_bytes());
        let b = h.as_bytes();
        let mut randomness: u128 = 0;
        for x in &b[..10] {
            randomness = (randomness << 8) | u128::from(*x);
        }
        let op_id = Ulid::from_parts(K, randomness);
        let mut salt = [0_u8; 16];
        salt.copy_from_slice(&b[10..26]);
        Ok((op_id, salt))
    }))
    .unwrap(/* t */);
    (Kept { cell, _dir: dir }, wall)
}

/// One shared init, hand-minted (a `Cell::create` would mint from the
/// process CSPRNG and the case would not reproduce).
pub fn shared_init(tag: &str) -> Op {
    let h = blake3::hash(format!("init/{tag}").as_bytes());
    let b = h.as_bytes();
    let mut randomness: u128 = 0;
    for x in &b[..10] {
        randomness = (randomness << 8) | u128::from(*x);
    }
    let cell_id = Ulid::from_parts(K, randomness);
    let mut salt = [0_u8; 16];
    salt.copy_from_slice(&b[10..26]);
    engramma_core::cell::ops::make_op(engramma_core::cell::ops::OpParts {
        op_id: cell_id,
        hlc: engramma_core::hlc::Hlc {
            physical_ms: K - 1,
            counter: 0,
            node: "base00000000x".into(),
        },
        actor: "user".into(),
        kind: engramma_core::cell::ops::OpKind::Init,
        note_id: None,
        base: None,
        body: serde_json::json!({ "cell_id": cell_id.to_string(), "name": "conv" }),
        salt: salt.to_vec(),
        device: None,
        sig: None,
    })
    .unwrap(/* t */)
}

/// The union of two logs, deduplicated by op id (first occurrence wins).
pub fn union(a: &Cell, b: &Cell) -> Vec<Op> {
    let mut out: BTreeMap<String, Op> = BTreeMap::new();
    for op in a.ops().unwrap(/* t */).iter().chain(b.ops().unwrap(/* t */).iter()) {
        out.entry(op.op_id.to_string())
            .or_insert_with(|| op.clone());
    }
    let mut v: Vec<Op> = out.into_values().collect();
    v.sort_by(|p, q| p.hlc.cmp(&q.hlc).then(p.op_id.cmp(&q.op_id)));
    v
}

/// Every OPEN conflict copy of `original` as a notes row (the user's
/// eye: what the cell shows, tagged `conflitto`), as
/// `(id, body, status)`.
pub fn open_copies(cell: &Cell, original: &Ulid) -> Vec<(String, String, String)> {
    cell.debug_column(&format!(
        "SELECT n.id || '' || n.body || '' || n.status FROM notes n
         JOIN note_tags t ON t.note_id = n.id
         WHERE t.tag = 'conflitto' AND n.id != '{}' AND n.status != 'deleted'
         ORDER BY n.id",
        original
    ))
    .unwrap(/* t */)
    .into_iter()
    .map(|row| {
        let (id, rest) = row.split_once('').unwrap(/* t */);
        let (body, status) = rest.split_once('').unwrap(/* t */);
        (id.to_string(), body.to_string(), status.to_string())
    })
    .collect()
}

/// v0.6.5 (E4): the fleet's own record of every body write — the body
/// its author READ before writing (the `get` on their device, or the
/// copy's body for a hand merge), and the R4/R1 case counters the
/// REPORT's frequencies count. The judge of «no body text is lost»
/// never reads the `base` chain as its premise: these recorded bodies
/// are what "the author had seen it" means.
#[derive(Default)]
pub struct FleetModel {
    /// op_id → the bodies its author read before writing: the `get` on
    /// their device — and, for a hand merge, the copy's body too (the
    /// author of a merge has TWO texts in front of them). Each entry is
    /// (body, the op whose text that was — the containment's fork)
    pub reads: std::collections::HashMap<String, Vec<(String, Option<String>)>>,
    /// every body write ever written: op_id → (note, text, hash, key)
    pub writes: std::collections::HashMap<String, (Ulid, String, String, (String, String))>,
    /// R4: a header-only patch written right after a body write on the
    /// same device, before any sync (the reviewer's shape)
    pub r4_bursts: u64,
    /// …of those, the body writes that ended up LOSING somewhere (the
    /// shape did its work: a copy opened)
    pub r4_bursts_lost: u64,
    /// the burst body writes, to ask the copies about at the settle
    pub r4_ops: Vec<String>,
    /// R1: an agent's body write on a body a HUMAN hand authored (the
    /// older hand that wins; the follow-up the quarantine used to eat)
    pub r1_agent_on_human: u64,
    /// the body writes not yet carried anywhere (cleared at every sync
    /// round): the retouch candidates
    pub unsynced: Vec<(usize, Ulid)>,
}

impl FleetModel {
    /// Record one body write: what the author read, and the op itself.
    /// `read` is `(body, hash)` — the hash of the op whose body it was.
    pub fn record(
        &mut self,
        dev: usize,
        cell: &Cell,
        note: &Ulid,
        read: Vec<(String, Option<String>)>,
    ) -> Option<String> {
        let op = last_op_of(cell, note)?;
        if !matches!(op.kind.as_str(), "put_note" | "patch_note") {
            return None;
        }
        let text = op
            .body
            .as_ref()
            .and_then(|b| b.get("set"))
            .and_then(|s| s.get("body"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                op.body
                    .as_ref()
                    .and_then(|b| b.get("note"))
                    .and_then(|n| n.get("body"))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            });
        let text = text?;
        let key = (op.hlc.to_string(), op.op_id.to_string());
        self.reads.insert(op.op_id.to_string(), read);
        self.writes.insert(
            op.op_id.to_string(),
            (*note, text, op.content_hash.clone(), key),
        );
        self.unsynced.push((dev, *note));
        Some(op.op_id.to_string())
    }
}

/// The newest operation of one note on one device (the write just made).
pub fn last_op_of(cell: &Cell, note: &Ulid) -> Option<Op> {
    cell.ops()
        .unwrap_or_default()
        .into_iter()
        .filter(|o| o.note_id.is_some_and(|n| n == *note))
        .max_by(|a, b| a.hlc.cmp(&b.hlc).then(a.op_id.cmp(&b.op_id)))
}
/// The body THIS device shows, with its middle line replaced by the
/// writer's own — the read-modify hand (what an editor does), or the
/// empty body born full.
pub fn middle_replaced(seen: &str, dev: usize, token: &str) -> String {
    let mut lines: Vec<String> = seen.split('\n').map(str::to_string).collect();
    let mid = lines.len() / 2;
    if lines.len() < 3 {
        lines.push(format!("corpo di {dev}: {token}"));
    } else {
        lines[mid] = format!("corpo di {dev}: {token}");
    }
    lines.join("\n")
}

/// The class of an actor, the engine's own word.
use engramma_core::cell::conflicts::ActorClass;
pub fn classify(actor: &str) -> ActorClass {
    engramma_core::cell::conflicts::classify_actor(actor)
}

/// The op whose text the note SHOWS — the winner's word, not merely the
/// newest writer's (a newer write may have LOST the class, and then the
/// screen still shows someone else's body).
pub fn shown_body_hash_of(cell: &Cell, id: &Ulid, shown: &str) -> Option<String> {
    cell.debug_column(&format!(
        "SELECT o.content_hash FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         JOIN op_payloads p ON p.op_id = o.op_id
         WHERE oo.object = 'note:{id}'
           AND (json_extract(p.body, '$.set.body') = '{shown_escaped}'
                OR json_extract(p.body, '$.note.body') = '{shown_escaped}')
           AND ((o.kind = 'patch_note' AND o.note_id = '{id}')
                OR (o.kind IN ('put_note', 'supersede')
                    AND json_extract(p.body, '$.note.id') = '{id}'))
         ORDER BY o.hlc DESC, o.op_id DESC LIMIT 1",
        shown_escaped = shown.replace('\'', "''"),
    ))
    .unwrap_or_default()
    .into_iter()
    .next()
}

/// The read of an ordinary body write: the body the device shows, and
/// the op whose text that is.
pub fn read_of_shown(cell: &Cell, id: &Ulid) -> Vec<(String, Option<String>)> {
    let shown = cell.get(id).map(|n| n.body).unwrap_or_default();
    let hash = if shown.is_empty() {
        None
    } else {
        shown_body_hash_of(cell, id, &shown)
    };
    vec![(shown, hash)]
}

/// Who wrote the op a hash names.
pub fn actor_of_hash(cell: &Cell, hash: &str) -> Option<String> {
    cell.debug_column(&format!(
        "SELECT actor FROM ops WHERE content_hash = '{}'",
        hash.replace('\'', "''")
    ))
    .unwrap_or_default()
    .into_iter()
    .next()
}

// ---------------------------------------------------------------------------

/// The open copies of one device, with the loser op the derivation
/// names (the witness check's key).
fn open_copies_with_loser(cell: &Cell) -> Vec<(Ulid, Ulid, Ulid)> {
    let rows = cell
        .debug_column(
            "SELECT copy_id || ' ' || original_id || ' ' || loser_op FROM conflict_copies
             WHERE open = 1",
        )
        .unwrap(/* test-only */);
    rows.into_iter()
        .filter_map(|row| {
            let mut it = row.split(' ');
            let (Some(c), Some(o), Some(l)) = (it.next(), it.next(), it.next()) else {
                return None;
            };
            Some((
                Ulid::from_string(c).unwrap(/* test-only */),
                Ulid::from_string(o).unwrap(/* test-only */),
                Ulid::from_string(l).unwrap(/* test-only */),
            ))
        })
        .collect()
}

/// The purge dominates with a rule of its own (D1.6 has no say there):
/// a purged original takes its copies without a witness.
fn original_purged(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE oo.object = 'note:{original}' AND o.kind = 'purge'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n != "0")
}

/// The lapide closes without a D1.6 witness too — its rule is today's
/// own, kept by this phase (REPORT, «prima della correzione», punto 1):
/// a body write that did not see the delete wins nothing and leaves the
/// tip set; a write the rollback erased is gone; and a tip the lapide
/// held can hand the winnership to a former loser, whose copy closes
/// with it. Wherever the original holds a delete, the conflict set
/// follows the lapide, not the witnesses — the property hunts the
/// derivation on the notes the lapide never touched.
/// The original's derivation row is GONE. Only the purge ever removes
/// the row of a copy that carries operations (every other path keeps it
/// as the note's replay base): its absence says the purge took it — and
/// the purge reaches the copies of copies, transitively.
fn original_row_gone(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM conflict_copies WHERE original_id = '{original}'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n == "0")
        && cell
            .debug_column(&format!(
                "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
                 JOIN op_objects oo ON oo.op_id = o.op_id
                 WHERE oo.object = 'note:{original}'"
            ))
            .unwrap_or_default()
            .first()
            .is_some_and(|n| n != "0")
}

fn lapide_active(cell: &Cell, original: &Ulid) -> bool {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE oo.object = 'note:{original}' AND o.kind = 'delete_note'"
    ))
    .unwrap_or_default()
    .first()
    .is_some_and(|n| n != "0")
}

// ---------------------------------------------------------------------------
// v0.6.5 (E4): the independent judge — «no body text is lost». For every
// body write a device HOLDS, at every round, at least one of: the note's
// body contains it; an open copy carries its body; an operation lives on
// its copy's id; a later write whose author READ a body containing it
// writes a text containing it; or a declared dominance (purge, lapide)
// covers it. The judge never reads the `base` chain as its premise —
// «seen» is the RECORDED body the author had in front of them, not the
// ancestry. The diff3 forks below locate TEXT (the plumbing of
// containment), never descent-as-witness.
// ---------------------------------------------------------------------------

use engramma_core::cell::conflicts::{conflict_copy_id_for_test, diff3_merge};

/// The judge's own view of a fleet: borrowed cells plus the model.
pub struct FleetView<'a> {
    pub cells: &'a [&'a Cell],
    pub model: &'a FleetModel,
}

/// The fork of the judge's containment, from the op graph, STRICT: the
/// deepest common past that is NEITHER endpoint. When the body descends
/// from the loser the fork is the loser's PARENT — descent alone never
/// counts as «contains» here (the judge's charter: the base chain is
/// not a witness premise; a body that merely REPLACED the loser's one
/// distinctive line does not «contain» it).
pub fn model_fork_strict(
    parent: &std::collections::HashMap<String, Option<String>>,
    a: &str,
    b: &str,
) -> Option<String> {
    let past_a: Vec<String> = {
        let mut out = Vec::new();
        let mut cur = Some(a.to_string());
        while let Some(h) = cur {
            out.push(h.clone());
            cur = parent.get(&h).cloned().flatten();
        }
        out
    };
    // walk b's STRICT chain; skip b's own node and a's node alike
    let mut cur = parent.get(b).cloned().flatten();
    while let Some(h) = cur {
        if h != a && past_a.contains(&h) {
            return Some(h);
        }
        if h == a {
            // a is b's ancestor: the fork is a's parent, deeper
            return parent.get(&h).cloned().flatten();
        }
        cur = parent.get(&h).cloned().flatten();
    }
    // b's chain may end before meeting a's past only if they share no
    // root — but every note's writes share the note's first op, except
    // the double imports (no base at all): then the past of a alone
    // decides nothing, and the fork is none
    None
}

/// The body the fork left: the first body write walking up from it.
fn model_body_at_fork(
    parent: &std::collections::HashMap<String, Option<String>>,
    text_of: &std::collections::HashMap<String, String>,
    fork: &Option<String>,
) -> Option<String> {
    let mut cur = fork.clone();
    while let Some(h) = cur {
        if let Some(t) = text_of.get(&h) {
            return Some(t.clone());
        }
        cur = parent.get(&h).cloned().flatten();
    }
    None
}

/// Does `text` contain `loser` from their fork? The new diff3, the
/// engine's own word (the cap included: too big to judge «contains»).
pub fn model_contains(
    parent: &std::collections::HashMap<String, Option<String>>,
    text_of: &std::collections::HashMap<String, String>,
    loser: &(String, String),
    text: &str,
    of_hash: &str,
) -> bool {
    if of_hash == loser.1 {
        // reading the very body: contained, trivially
        return text == loser.0;
    }
    let Some(fork) = model_fork_strict(parent, &loser.1, of_hash) else {
        return false;
    };
    let Some(fork_body) = model_body_at_fork(parent, text_of, &Some(fork)) else {
        return false;
    };
    diff3_merge(&fork_body, text, &loser.0).is_some_and(|m| m == text)
}

/// One judge pass over one fleet state. `saved` carries the writes a
/// LATER WRITE has already preserved forever (facts about recorded
/// reads and texts never change).
pub fn judge_no_text_lost(
    cells: &[&Cell],
    model: &FleetModel,
    saved: &mut [std::collections::HashSet<String>],
    label: &str,
) -> Result<(), String> {
    let fleet = FleetView { cells, model };
    for (dev, cell) in cells.iter().enumerate() {
        let cell: &Cell = cell;
        let held: std::collections::HashSet<String> = cell
            .debug_column("SELECT op_id FROM ops")
            .unwrap_or_default()
            .into_iter()
            .collect();
        // the device's held body writes, from the MODEL (not the engine)
        #[allow(clippy::type_complexity)]
        let mine: Vec<(&String, &(Ulid, String, String, (String, String)))> = fleet
            .model
            .writes
            .iter()
            .filter(|(id, _)| held.contains(*id))
            .collect();
        let notes: std::collections::HashMap<String, (String, String)> = cell
            .debug_column("SELECT id || char(1) || body || char(1) || status FROM notes")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|row| {
                let (id, rest) = row.split_once('\u{1}')?;
                let (body, status) = rest.split_once('\u{1}')?;
                Some((id.to_string(), (body.to_string(), status.to_string())))
            })
            .collect();
        let pending: std::collections::HashSet<String> = cell
            .debug_column("SELECT object FROM pending_objects")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|o| o.strip_prefix("note:").map(str::to_string))
            .collect();
        let lapide_notes: std::collections::HashSet<String> = cell
            .debug_column(
                "SELECT DISTINCT substr(oo.object, 6) FROM ops o
                 JOIN op_objects oo ON oo.op_id = o.op_id
                 WHERE o.kind = 'delete_note' AND oo.object LIKE 'note:%'",
            )
            .unwrap_or_default()
            .into_iter()
            .collect();
        let open_copies: std::collections::HashSet<String> = cell
            .debug_column("SELECT loser_op FROM conflict_copies WHERE open = 1")
            .unwrap_or_default()
            .into_iter()
            .collect();
        let parent: std::collections::HashMap<String, Option<String>> = cell
            .debug_column(
                "SELECT content_hash || char(1) || COALESCE(base, '') FROM ops WHERE base IS NOT NULL",
            )
            .unwrap_or_default()
            .into_iter()
            .filter_map(|row| {
                let (h, b) = row.split_once('\u{1}')?;
                Some((h.to_string(), if b.is_empty() { None } else { Some(b.to_string()) }))
            })
            .collect();
        let text_of: std::collections::HashMap<String, String> = fleet
            .model
            .writes
            .values()
            .map(|(_, t, h, _)| (h.clone(), t.clone()))
            .collect();
        for (op_id, (note, text, hash, key)) in &mine {
            let note_s = note.to_string();
            // the declared dominances step aside: the purge (the note is
            // gone here) and the lapide (a note with a tombstone past
            // follows the lapide's own rule, not the witnesses')
            if !notes.contains_key(&note_s) || pending.contains(&note_s) {
                continue;
            }
            if lapide_notes.contains(&note_s) {
                continue;
            }
            if saved[dev].contains(*op_id) {
                continue;
            }
            // (a) the note's body contains it — the containment target
            // is the op whose text the note shows (the winner, usually)
            if let Some((body, _)) = notes.get(&note_s).cloned() {
                let target = fleet
                    .model
                    .writes
                    .iter()
                    .filter(|(id, (n, t, _, _))| {
                        held.contains(id.as_str()) && *n == *note && *t == body
                    })
                    .max_by(|a, b| a.1.3.cmp(&b.1.3));
                if let Some((_, (_, _, y_hash, _))) = target
                    && model_contains(
                        &parent,
                        &text_of,
                        &(text.clone(), hash.clone()),
                        &body,
                        y_hash,
                    )
                {
                    continue;
                }
            }
            // (b) an open copy carries its body
            if open_copies.iter().any(|loser| {
                fleet
                    .model
                    .writes
                    .get(loser)
                    .is_some_and(|(_, t, _, _)| t == text)
            }) {
                continue;
            }
            // (c) an operation lives on its copy's id
            let copy = conflict_copy_id_for_test(hash, &key.0);
            let ops_on_copy: i64 = cell
                .debug_column(&format!(
                    "SELECT CAST(COUNT(*) AS TEXT) FROM op_objects WHERE object = 'note:{copy}'"
                ))
                .unwrap_or_default()
                .first()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            if ops_on_copy > 0 {
                continue;
            }
            // (d) a later write whose author READ a body containing it,
            // and whose text contains it — the facts are immutable, so
            // the save is forever
            let mut preserved = false;
            for (x_id, (x_note, _x_text, _x_hash, x_key)) in &fleet.model.writes {
                if x_note != note || !held.contains(x_id) || x_key <= key {
                    continue;
                }
                let Some(reads) = fleet.model.reads.get(x_id) else {
                    continue;
                };
                let mut hit = false;
                for (read_body, read_hash) in reads {
                    let Some(read_hash) = read_hash else { continue };
                    if model_contains(
                        &parent,
                        &text_of,
                        &(text.clone(), hash.clone()),
                        read_body,
                        read_hash,
                    ) {
                        // the text was ON A SCREEN — seen; whatever the
                        // writer then did with it is editing, not loss
                        // (the spec's «e il suo testo contiene L» would
                        // condemn every first body ever rewritten; the
                        // R4 closer still fails here: its read never
                        // held the loser)
                        hit = true;
                        break;
                    }
                }
                if hit {
                    preserved = true;
                    break;
                }
            }
            if preserved {
                saved[dev].insert((*op_id).clone());
                continue;
            }
            return Err(format!(
                "{label}: device {dev} LOST the body of {op_id} ({text:?}) on note {note}"
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// v0.6.8 (H4): the REFERENCE WITNESS — the monotonicity judge's own
// oracle, written from DESIGN § 4.3 from scratch. It calls NO conflict
// function of the engine: not `has_witness`, not `Ancestry`, not
// `winner_and_candidates`. It reads the LOG (a public surface) and the
// copy id's deterministic formula (a hash, not a judgement), it is
// naive and quadratic, and its diff3 is `diffy`'s — a different
// realization than the engine's own.
// ---------------------------------------------------------------------------

/// One body write of the note, as the reference sees it.
pub struct RefWrite {
    pub hash: String,
    pub key: (String, String),
    pub text: String,
    pub base: Option<String>,
}

/// The reference witness of one (original, loser op): does the SET
/// contain a closure witness for the copy the loser would open?
///
/// The rule (DESIGN § 4.3, written anew):
/// - (a) an operation on the copy's id — an edit, the resolving delete,
///   a decision on its proposal;
/// - (b) a body write SUBSEQUENT to the loser in the total order that
///   DESCENDS from it (its base chain passes through the loser);
/// - (c) a subsequent body write that CONTAINS it: the rigorous diff3
///   from F = nca(perdente, testimone), both ends included — when the
///   loser is the witness's ancestor, F is the loser itself, and (b)
///   has already answered.
///
/// Every body write the set carries counts — applied, lapide-beaten or
/// rolled back alike (the v0.6.7 rule: the witness is an existence, and
/// it does not depend on the lapide); a payload the compaction cut no
/// longer carries is beyond anyone's judgement, exactly as the engine's
/// own scan says.
///
/// Boundary with the engine's realization, declared: both merge
/// line-wise from the same fork; when the loser's and the witness's
/// changes touch the SAME lines, the engine's diff3 answers «conflict,
/// no containment» and diffy's merge answers Err — the same word. Where
/// two correct line merges could part ways (adjacent-context hunks),
/// the differential judge FAILS and the case is looked at by hand: that
/// is the point of a reference.
pub fn reference_witness(cell: &Cell, original: &Ulid, loser_op: &str) -> Result<bool, String> {
    let ops = cell.ops().map_err(|e| e.to_string())?;
    // the note's body writes and the parent map, over the WHOLE log
    let mut writes: Vec<RefWrite> = Vec::new();
    let mut parent: std::collections::HashMap<String, Option<String>> =
        std::collections::HashMap::new();
    let mut loser: Option<RefWrite> = None;
    for op in &ops {
        if op.note_id.is_some_and(|n| n == *original) {
            parent.insert(op.content_hash.clone(), op.base.clone());
        }
        let text = op
            .body
            .as_ref()
            .and_then(|b| b.get("set"))
            .and_then(|s| s.get("body"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .or_else(|| {
                let mine = op
                    .body
                    .as_ref()
                    .and_then(|b| b.get("note"))
                    .and_then(|n| n.get("id"))
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|id| id == original.to_string().as_str());
                mine.then(|| {
                    op.body
                        .as_ref()
                        .and_then(|b| b.get("note"))
                        .and_then(|n| n.get("body"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                })
                .flatten()
            });
        if let Some(text) = text {
            let w = RefWrite {
                hash: op.content_hash.clone(),
                key: (op.hlc.to_string(), op.op_id.to_string()),
                text,
                base: op.base.clone(),
            };
            if op.op_id.to_string() == loser_op {
                loser = Some(RefWrite {
                    hash: w.hash.clone(),
                    key: w.key.clone(),
                    text: w.text.clone(),
                    base: w.base.clone(),
                });
            }
            writes.push(w);
        }
    }
    let Some(loser) = loser else {
        return Ok(false);
    };
    // (a) an operation on the copy's id — the log's own object index
    let copy = conflict_copy_id_for_test(&loser.hash, &loser.key.0);
    let on_copy: i64 = cell
        .debug_column(&format!(
            "SELECT CAST(COUNT(*) AS TEXT) FROM op_objects WHERE object = 'note:{copy}'"
        ))
        .unwrap_or_default()
        .first()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    if on_copy > 0 {
        return Ok(true);
    }
    // (b) and (c): the subsequent body writes, in the total order
    let past = |from: &str| -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(from.to_string());
        while let Some(h) = cur {
            out.push(h.clone());
            cur = parent.get(&h).cloned().flatten();
        }
        out
    };
    let loser_past = past(&loser.hash);
    for w in &writes {
        if w.key <= loser.key {
            continue;
        }
        // (b) descent: the witness's chain passes through the loser
        if past(&w.hash).contains(&loser.hash) {
            return Ok(true);
        }
        // (c) containment from the pair's own fork, both ends included
        let fork = {
            let w_chain = past(&w.hash);
            let mut meet = None;
            for h in &w_chain {
                if h == &loser.hash || loser_past.contains(h) {
                    meet = Some(h.clone());
                    break;
                }
            }
            meet
        };
        let Some(fork) = fork else { continue };
        // the fork's body: the first body write at or above it
        let mut cur = Some(fork);
        let mut fork_text: Option<&String> = None;
        while let Some(h) = cur {
            if let Some(fw) = writes.iter().find(|x| x.hash == h) {
                fork_text = Some(&fw.text);
                break;
            }
            cur = parent.get(&h).cloned().flatten();
        }
        let Some(f) = fork_text else { continue };
        if ref_diff3_contains(f, &w.text, &loser.text) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The reference's own rigorous diff3 (v0.6.8, H4), quadratic and
/// naive by design: the LCS against the fork by dynamic programming,
/// the stable points both sides still match, and the unstable chunks in
/// between merge by the RULE of DESIGN § 4.3 — one side unchanged takes
/// the other, identical changes never count as an overlap, everything
/// else is one. `true` when the witness's text CONTAINS the loser's
/// change cleanly (the merge is the witness itself).
///
/// Why not `diffy`'s merge, measured and declared: on the hunt's own
/// first disagreement (seed 11196124333436581517) the loser and the
/// witness rewrote the fork's middle line to the SAME text, and diffy
/// answered «conflict» — identical overlapping changes, which the
/// rigorous diff3 merges. diffy's merge is not a realization of this
/// rule, so the reference carries its own (a different one than the
/// engine's all the same: DP matches against the fork, not the
/// engine's walk). The declared boundary: two longest common
/// subsequences of the same length can cut the stable points
/// differently on ties; the reference's DP takes one canonical walk —
/// a disagreement born there fails the property and is read by hand.
pub fn ref_diff3_contains(fork: &str, witness: &str, loser: &str) -> bool {
    let fb: Vec<&str> = fork.split('\n').collect();
    let fw: Vec<&str> = witness.split('\n').collect();
    let fl: Vec<&str> = loser.split('\n').collect();
    let mw = ref_lcs_matches(&fb, &fw);
    let ml = ref_lcs_matches(&fb, &fl);
    let mut out: Vec<&str> = Vec::new();
    let mut bi = 0_usize;
    let mut wi = 0_usize;
    let mut li = 0_usize;
    let mut iw = 0_usize;
    let mut il = 0_usize;
    loop {
        while iw < mw.len() && mw[iw].0 < bi {
            iw += 1;
        }
        while il < ml.len() && ml[il].0 < bi {
            il += 1;
        }
        // the next fork line BOTH sides still match: the next stable point
        let mut jw = iw;
        let mut jl = il;
        let common = loop {
            match (mw.get(jw), ml.get(jl)) {
                (Some(x), Some(y)) if x.0 == y.0 => break Some((x.0, x.1, y.1)),
                (Some(x), Some(y)) if x.0 < y.0 => jw += 1,
                (Some(_), Some(_)) => jl += 1,
                _ => break None,
            }
        };
        let Some((k, sw, sl)) = common else {
            return ref_merge_chunk(&fb[bi..], &fw[wi..], &fl[li..], &mut out)
                .then_some(out.join("\n"))
                .is_some_and(|m| m == witness);
        };
        if !ref_merge_chunk(&fb[bi..k], &fw[wi..sw], &fl[li..sl], &mut out) {
            return false;
        }
        // the stable line itself — both sides kept it
        out.push(fb[k]);
        bi = k + 1;
        wi = sw + 1;
        li = sl + 1;
    }
}

/// One unstable chunk by the rule: one side unchanged takes the other,
/// identical changes never count as an overlap.
pub fn ref_merge_chunk<'a>(
    base: &[&'a str],
    a: &[&'a str],
    b: &[&'a str],
    out: &mut Vec<&'a str>,
) -> bool {
    if a == b {
        out.extend_from_slice(a);
        true
    } else if a == base {
        out.extend_from_slice(b);
        true
    } else if b == base {
        out.extend_from_slice(a);
        true
    } else {
        false
    }
}

/// The LCS matches of two line lists, by the quadratic DP: `(i, j)`
/// pairs, both strictly increasing. One canonical walk on ties — the
/// declared boundary of the reference.
pub fn ref_lcs_matches(base: &[&str], side: &[&str]) -> Vec<(usize, usize)> {
    let n = base.len();
    let m = side.len();
    // dp[i][j]: the LCS length of base[i..] and side[j..]
    let mut dp = vec![vec![0_usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if base[i] == side[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < n && j < m {
        if base[i] == side[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// v0.6.22 (tappa 3): the notes of the LAPIDE shapes, as
/// [`cell_with_the_lapide_shapes`] builds them.
pub struct LapideShapes {
    /// A lapide, then a retouch from a device that had not seen it — the
    /// shape the rules of the phase changed on. Three notes: a body
    /// retouch, a title retouch, a body retouch.
    pub under_a_lapide: Vec<Ulid>,
    /// A lapide, and nothing after it.
    pub in_the_bin_only: Ulid,
    /// No lapide at all.
    pub no_lapide: Ulid,
}

/// v0.6.22 (tappa 3): the cell of the lapide shapes, built by TODAY'S
/// engine at `path` — it stays where it is, to be opened again. Two other
/// devices mint the words: `td` deletes, `tb` retouches without having
/// seen the lapide (it holds the note, not the deletion). Every clock is
/// the stage's, or the arrivals would be beyond the drift cap.
pub fn cell_with_the_lapide_shapes(path: &std::path::Path) -> LapideShapes {
    let cell = Cell::open_bare(path).expect(/* t */ "a cell at a known path");
    cell.inject_clock(engramma_core::hlc::HlcClock::new("testa000000x", || K))
        .expect(/* t */ "the clock");
    let (deleter, wd) = cell_with("td");
    let (blind, wb) = cell_with("tb");
    let mut under_a_lapide = Vec::new();
    let (mut in_the_bin_only, mut no_lapide) = (None, None);
    for i in 0..5_u32 {
        wd.store(K + 10 + u64::from(i) * 100, Ordering::SeqCst);
        let n = base_note(i + 1, "il corpo");
        deleter.put_note(&n, "user@d").expect(/* t */ "the note");
        deliver(&deleter, &cell);
        deliver(&deleter, &blind);
        match i {
            // 0: a lapide, and nothing after it
            0 => {
                wd.store(K + 20, Ordering::SeqCst);
                deleter
                    .delete_note(&n.id, "user@d")
                    .expect(/* t */ "the lapide");
                deliver(&deleter, &cell);
                in_the_bin_only = Some(n.id);
            }
            // 1: no lapide at all
            1 => {
                wb.store(K + 20, Ordering::SeqCst);
                blind
                    .patch_note(
                        &n.id,
                        &NotePatch {
                            title: Some(Some("ritoccato".into())),
                            ..Default::default()
                        },
                        "user@b",
                    )
                    .expect(/* t */ "the retouch");
                deliver(&blind, &cell);
                no_lapide = Some(n.id);
            }
            // 2, 3, 4: a lapide, then a retouch from the device that had
            // not seen it — the shape
            _ => {
                wd.store(K + 20 + u64::from(i) * 100, Ordering::SeqCst);
                deleter
                    .delete_note(&n.id, "user@d")
                    .expect(/* t */ "the lapide");
                deliver(&deleter, &cell);
                wb.store(K + 30 + u64::from(i) * 100, Ordering::SeqCst);
                let retouch = if i % 2 == 0 {
                    NotePatch {
                        body: Some("il corpo alla cieca".into()),
                        ..Default::default()
                    }
                } else {
                    NotePatch {
                        title: Some(Some("il titolo alla cieca".into())),
                        ..Default::default()
                    }
                };
                blind
                    .patch_note(&n.id, &retouch, "user@b")
                    .expect(/* t */ "the blind retouch: there the note is alive");
                deliver(&blind, &cell);
                under_a_lapide.push(n.id);
            }
        }
    }
    drop(cell);
    drop(blind);
    drop(deleter);
    LapideShapes {
        under_a_lapide,
        in_the_bin_only: in_the_bin_only.expect(/* t */ "built"),
        no_lapide: no_lapide.expect(/* t */ "built"),
    }
}

/// v0.6.22: one delivery, `from` → `to`: everything `from` holds and
/// `to` lacks.
fn deliver(from: &Cell, to: &Cell) {
    let held: BTreeMap<String, ()> = to
        .debug_column("SELECT op_id FROM ops")
        .expect(/* t */ "the log")
        .into_iter()
        .map(|id| (id, ()))
        .collect();
    for op in from.ops().expect(/* t */ "the log") {
        if held.contains_key(&op.op_id.to_string()) {
            continue;
        }
        to.ingest_op(&op).expect(/* t */ "it lands");
    }
}

// ---------------------------------------------------------------------------
// v0.6.13 (M3): the quarantine exits only by decision — a state
// invariant on generated stories, judged from the LOG and the state,
// never from the mechanism that produced them.
//
// v0.6.24: the judge lives HERE. `quarantine_exits_only_by_decision`
// (props.rs) panics on its first word, as it always did; the fleet with
// the decisions (convergence.rs) asks it of every device at the end of a
// story. One judge, one text — and the fleet judges a vocabulary the
// single cell writes only in part.
// ---------------------------------------------------------------------------

/// v0.6.24: who takes a note OUT of the quarantine, in the judge's eyes.
pub type Decider<'a> = &'a dyn Fn(&str) -> bool;

/// The engine's own word: a decision is a human's — `classify_actor`
/// leaves everything else to the agents.
pub fn a_human_decides(actor: &str) -> bool {
    !matches!(classify(actor), ActorClass::Agent)
}

/// One note's status, as the M3 oracle reads it.
pub fn statuses_now(cell: &Cell) -> Vec<(String, String)> {
    cell.debug_column("SELECT id || char(31) || status FROM notes")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let (id, status) = r.split_once('\u{1f}')?;
            Some((id.to_string(), status.to_string()))
        })
        .collect()
}

/// The seq of the LAST operation that QUARANTINED a note — the entry the
/// exits must answer. Evidence that survives the cut: a `propose` (the
/// skeleton says the kind), a `set_status`/`patch_note` whose payload
/// still speaks, and any PHOTOGRAPH of a quarantined state (the version
/// rows never go).
pub fn last_quarantine_entry(cell: &Cell, id: &str) -> Option<(String, String)> {
    let via_ops = cell
        .debug_column(&format!(
            "SELECT o.hlc || char(31) || o.op_id FROM ops o
             JOIN op_objects oo ON oo.op_id = o.op_id
             LEFT JOIN op_payloads p ON p.op_id = o.op_id
             WHERE oo.object = 'note:{id}'
               AND (o.kind = 'propose'
                    OR (o.kind = 'set_status'
                        AND json_extract(p.body, '$.status') = 'quarantined')
                    OR (o.kind = 'patch_note'
                        AND json_extract(p.body, '$.set.confidence') = 'external'))
             ORDER BY o.hlc DESC, o.op_id DESC LIMIT 1"
        ))
        .unwrap_or_default()
        .into_iter()
        .next()
        .and_then(|r| {
            let (hlc, op) = r.split_once('\u{1f}')?;
            Some((hlc.to_string(), op.to_string()))
        });
    let via_photos = cell
        .debug_column(&format!(
            "SELECT o.hlc || char(31) || o.op_id
             FROM note_versions nv JOIN ops o ON o.op_id = nv.op_id
             WHERE nv.note_id = '{id}'
               AND json_extract(nv.snapshot_json, '$.status') = 'quarantined'
             ORDER BY o.hlc DESC, o.op_id DESC LIMIT 1"
        ))
        .unwrap_or_default()
        .into_iter()
        .next()
        .and_then(|r| {
            let (hlc, op) = r.split_once('\u{1f}')?;
            Some((hlc.to_string(), op.to_string()))
        });
    // the PHOTO evidence says «it was quarantined once» but never WHEN
    // the entry happened: an exit's own pre-state photograph (a decide
    // photographs the quarantined note it is about to lift) would pose
    // as an entry and demand an exit AFTER itself. The seq comes from
    // the entry OPERATIONS alone; a photo with no op behind it (the
    // payload the cut took away) lowers the bar to «any exit at all».
    if via_ops.is_some() {
        via_ops
    } else if via_photos.is_some() {
        // any exit at all: the photo says «it was quarantined once» but
        // the entry op's key is unreadable under the cut
        Some(("".to_string(), "".to_string()))
    } else {
        None
    }
}

/// Does the LOG hold a legitimate EXIT from quarantine for this note,
/// after its last entry — a decision to ACCEPT by `decider`, a `confirm`,
/// a `set_status` to active (each a `decider`'s own act; the engine's own
/// word on the classes is `classify_actor`)? A purge's
/// reopening is NOT one: it returns a state the note HAD — if that
/// state was the quarantine, the note lands back in it.
pub fn has_a_legitimate_exit(
    cell: &Cell,
    id: &str,
    after: (&str, &str),
    decider: Decider<'_>,
) -> bool {
    // the decisions the registry holds (their flavor and their actor
    // survive the cut — the table is derived state, never redacted).
    // The note can be the PROPOSAL (the decision lifts it) or the
    // TARGET of the accepted correction (the decision closes it —
    // visible as superseded, and the decision is the user's own word)
    // the comparisons live in the TOTAL order (hlc, op_id), never in the
    // local seq of arrival: on the receiving device a decision can LAND
    // before the cancel it answers, and the cancel before the closing it
    // follows — the seqs lie, the total order is the story (found by the
    // 20 000 hunt, seed 402504895431060428)
    let after_sql = format!(
        "(o.hlc > '{}' OR (o.hlc = '{}' AND o.op_id > '{}'))",
        after.0, after.0, after.1
    );
    let accepted = cell
        .debug_column(&format!(
            "SELECT d.actor FROM decisions d
             JOIN ops o ON o.op_id = d.op_id
             LEFT JOIN proposals p ON p.note_id = d.proposal
             WHERE (d.proposal = '{id}' OR p.target = '{id}')
               AND d.decision = 'accept' AND {after_sql}"
        ))
        .unwrap_or_default()
        .into_iter()
        .any(|actor| decider(&actor));
    if accepted {
        return true;
    }
    // v0.6.14 (N2): the `restore` is NOT an exit any more — it brings
    // the content back and leaves the state, so a quarantined note it
    // restores stays quarantined (its seed of the v0.6.13 declaration,
    // `11895058361907748327`, is a fixed case in props.rs)
    // the human acts of the other exits — `confirm`, `set_status`, and a
    // `supersede` of the note (v0.6.24: DESIGN § 8.5 declares it — «un
    // atto dell'utente che la vede per id» — and the single cell never
    // generated it; the fleet does: a hand corrects a note an agent had
    // put in quarantine, and the note is closed, legible) — read by KIND
    // and ACTOR (both survive the cut; the payload's target is the
    // declared corner: a `set_status` to quarantine may pose as an exit,
    // and the case is read by hand)
    cell.debug_column(&format!(
        "SELECT o.actor FROM ops o
         JOIN op_objects oo ON oo.op_id = o.op_id
         WHERE oo.object = 'note:{id}' AND {after_sql}
           AND (o.kind IN ('confirm', 'set_status')
                OR (o.kind = 'supersede' AND o.note_id = '{id}'))"
    ))
    .unwrap_or_default()
    .into_iter()
    .any(|actor| decider(&actor))
}

/// v0.6.13 (M3): the invariant — **dalla quarantena si esce solo per
/// decisione**. Three rules, on the state a cell holds:
/// 1. no exit without a decision — a note that WAS quarantined and is
///    now VISIBLE (active or superseded) has, in the log, a legitimate
///    exit after its last entry;
/// 2. no orphan quarantine — every quarantined note born from a
///    proposal holds its queue row (the user can see and decide it);
/// 3. a cancelled decision stays cancelled — after a `revert_decision`
///    that ruled the queue, nothing but a NEW decision puts the note
///    back in a visible state.
///
/// v0.6.24: every violation, one line each, in the order the judge
/// meets them — the first is the one the single-cell property panics
/// on. Empty when the cell keeps the invariant.
pub fn quarantine_violations(cell: &Cell, decider: Decider<'_>) -> Vec<String> {
    let mut said = Vec::new();
    for (id, status) in statuses_now(cell) {
        let visible = status == "active" || status == "superseded";
        // v0.6.24: a DECLARED corner of the lapide (DESIGN § 4.3; the rules
        // of v0.6.4 and v0.6.22). An entry that a lapide beats is no
        // entry: (1) a `delete_note` that sorts AFTER it may have
        // discarded it — a delete written where the note was not yet in
        // quarantine lands on the state ITS author had applied, and the
        // quarantine it did not see is gone with it; (2) a status or a
        // patch that sorts after a lapide and did not see it (its `base`
        // chain does not pass through it) is held by that lapide: the
        // note never left the bin. From a lapide on the note is the
        // lapide's: what a hand that holds it brings back is the state
        // the lapide left (`reopen_tombstone` reads its photograph), never
        // an exit to judge. (A delete that SAW the entry leaves the note
        // quarantined under it, and the reopen says so: not visible,
        // nothing to judge.) The fleet found both shapes at 512 cases
        // (seeds `1482636287916492459` and `9341848005004701398`): a
        // hand quarantines a note while another, which has not seen
        // that, deletes it — then one of them rewrites the note over the
        // lapide, and it is back as the deleter had it, `active`,
        // `verify` green.
        let entry_beaten = |id: &str, entry: &(String, String)| -> bool {
            let key = format!(
                "(o.hlc > '{}' OR (o.hlc = '{}' AND o.op_id > '{}'))",
                entry.0, entry.0, entry.1
            );
            let after: bool = cell
                .debug_column(&format!(
                    "SELECT o.op_id FROM ops o
                     JOIN op_objects oo ON oo.op_id = o.op_id
                     WHERE oo.object = 'note:{id}' AND o.kind = 'delete_note' AND {key}
                     LIMIT 1"
                ))
                .is_ok_and(|rows| !rows.is_empty());
            if after {
                return true;
            }
            // the newest lapide BEFORE the entry, and whether the entry
            // saw it (its chain of `base` passes through it)
            cell.debug_column(&format!(
                "WITH RECURSIVE chain(h) AS (
                     SELECT base FROM ops WHERE op_id = '{op}'
                     UNION
                     SELECT o2.base FROM ops o2 JOIN chain ON o2.content_hash = chain.h
                 )
                 SELECT o.content_hash FROM ops o
                 JOIN op_objects oo ON oo.op_id = o.op_id
                 WHERE oo.object = 'note:{id}' AND o.kind = 'delete_note'
                   AND NOT {key}
                   ORDER BY o.hlc DESC, o.op_id DESC LIMIT 1",
                op = entry.1,
                id = id,
                key = key
            ))
            .is_ok_and(|rows| {
                rows.first().is_some_and(|lapide| {
                    !cell
                        .debug_column(&format!(
                            "WITH RECURSIVE chain(h) AS (
                                 SELECT base FROM ops WHERE op_id = '{op}'
                                 UNION
                                 SELECT o2.base FROM ops o2 JOIN chain
                                        ON o2.content_hash = chain.h
                             )
                             SELECT 1 FROM chain WHERE h = '{lapide}'",
                            op = entry.1,
                            lapide = lapide
                        ))
                        .is_ok_and(|seen| !seen.is_empty())
                })
            })
        };
        if visible
            && let Some(entry) = last_quarantine_entry(cell, &id)
            && !entry_beaten(&id, &entry)
            && !has_a_legitimate_exit(cell, &id, (&entry.0, &entry.1), decider)
        {
            said.push(format!(
                "la nota {id} è `{status}` senza una decisione che la spieghi \
                 (ingresso in quarantena a {})",
                entry.0
            ));
        }
        if status == "quarantined" {
            // born from a proposal? the queue row must be there
            let proposed: i64 = cell
                .debug_column(&format!(
                    "SELECT CAST(COUNT(*) AS TEXT) FROM ops o
                     JOIN op_objects oo ON oo.op_id = o.op_id
                     WHERE oo.object = 'note:{id}' AND o.kind = 'propose'"
                ))
                .unwrap_or_default()
                .first()
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            if proposed > 0 {
                let row: i64 = cell
                    .debug_column(&format!(
                        "SELECT CAST(COUNT(*) AS TEXT) FROM proposals WHERE note_id = '{id}'"
                    ))
                    .unwrap_or_default()
                    .first()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0);
                if row == 0 {
                    said.push(format!(
                        "la nota {id} è in quarantena nata da una proposta, senza la sua \
                         riga di coda"
                    ));
                }
            }
        }
    }
    // rule 3: every CANCELLED decision that RULED THE QUEUE (the
    // registry's mark alone is not enough — a concurrent cancel that
    // lost the total order moves nothing, by declaration, and the
    // accept it named still stands). When the queue says `reverted` the
    // cancel DID move the note, and only a NEW decision may lift it
    // back into a visible state.
    let cancelled: Vec<(String, String, String)> = cell
        .debug_column(
            "SELECT d.proposal || char(31) || r.hlc || char(31) || r.op_id
             FROM decisions d
             JOIN ops r ON r.op_id = d.reverted_by
             JOIN proposals p ON p.note_id = d.proposal
             WHERE d.reverted_by IS NOT NULL AND p.state = 'reverted'",
        )
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let mut it = r.splitn(3, '\u{1f}');
            Some((
                it.next()?.to_string(),
                it.next()?.to_string(),
                it.next()?.to_string(),
            ))
        })
        .collect();
    for (id, revert_hlc, revert_op) in cancelled {
        let status: Option<String> = cell
            .debug_column(&format!("SELECT status FROM notes WHERE id = '{id}'"))
            .unwrap_or_default()
            .into_iter()
            .next();
        let visible = matches!(status.as_deref(), Some("active") | Some("superseded"));
        if visible && !has_a_legitimate_exit(cell, &id, (&revert_hlc, &revert_op), decider) {
            said.push(format!(
                "la decisione annullata di {id} non basta — la nota è di nuovo visibile \
                 senza una nuova decisione"
            ));
        }
    }
    said
}

#[cfg(test)]
mod sweep_gate {
    /// v0.6.13 (M4): the sweeper rides at the start of the suite —
    /// whatever a killed run left behind goes, before the new folders
    /// multiply.
    #[test]
    fn stale_test_dirs_are_swept_at_suite_start() {
        super::sweep_stale_test_dirs();
    }
}
