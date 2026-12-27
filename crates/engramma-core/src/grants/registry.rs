// SPDX-License-Identifier: Apache-2.0

//! The signed registry of the grants (v0.7.0, DESIGN § 8.7): a small log per
//! data-root, `<root>/grants.db`, next to `devices.db` and with its own
//! discipline — append-only, a local chain of arrival, a total order
//! `(hlc, id)`, the signature verified at the arrival, and a thing that is
//! not valid in itself refused at the gate (a `concedi` that gives
//! `gestisci` to an agent, a `restringi` that widens). It exists from the
//! day the root does: `engramma init` writes the first act — the basic
//! concession of «personale libero», which opens the ERA — and an older
//! root gets it at its first access. It reconciles FIRST, before any cell.
//!
//! The signer is the device key ([`crate::cell::ops::Signer`]: the
//! implementation lives in the sync crate, the key never enters the core);
//! who may sign is the root's device list ([`Members`], which the sync
//! crate answers from `devices.db`). The keys of the tools — the identity of
//! a tool is a key pair — stay here, in the `tools` table, and never travel:
//! what travels is the public key, which IS the tool's id, in a `collega`.

#[path = "registry_preflight.rs"]
mod preflight;
pub use preflight::RegistryWatch;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde_json::{Value, json};
use ulid::Ulid;

use super::{
    Act, ActBody, Action, Followed, GrantsError, Judge, Policy, Set, Verdict, check_in_itself,
    derive,
};
use crate::cell::ops::{self, OpKind};

/// The schema of `grants.db` this binary writes; a NEWER one is refused.
pub const SCHEMA_VERSION: i64 = 2;

// A genuine pre-v0.7 cell may bootstrap its first registry. Once a cell
// has followed grants, a missing registry is data loss, never a new era.
fn ensure_pre_registry(root: &Path) -> Result<(), GrantsError> {
    let cells = root.join("cells");
    let io = |e: std::io::Error| GrantsError::Db(e.to_string());
    if !cells.try_exists().map_err(io)? {
        return Ok(());
    }
    for entry in std::fs::read_dir(cells).map_err(io)? {
        let path = entry.map_err(io)?.path();
        if path.extension().is_none_or(|x| x != "sqlite") {
            continue;
        }
        let pristine = path.symlink_metadata().map_err(io)?.is_file()
            && Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .and_then(|db| db.query_row(
                    "SELECT NOT EXISTS(SELECT 1 FROM meta WHERE key IN ('grants_era','grants_set','grants_cell','grants_owed'))",
                    [], |r| r.get::<_,bool>(0)))
                .unwrap_or(false);
        if !pristine {
            return Err(GrantsError::Refused(
                "missing registry on an existing archive; recover a complete backup".into(),
            ));
        }
    }
    Ok(())
}

/// The registry's own HLC node (a fixed, distinct name: the registry is its
/// own small log, not a cell).
const NODE: &str = "engrammagrants";

const SCHEMA: &str = "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE acts (
    seq        INTEGER PRIMARY KEY,
    id         TEXT NOT NULL UNIQUE,
    hlc        TEXT NOT NULL,
    kind       TEXT NOT NULL,
    body_json  TEXT NOT NULL,
    by_device  TEXT NOT NULL,
    sig        TEXT NOT NULL,
    prev_hash  TEXT NOT NULL,
    hash       TEXT NOT NULL);
CREATE TABLE tools (
    id          TEXT PRIMARY KEY,
    label       TEXT NOT NULL,
    source      TEXT NOT NULL,
    client      TEXT,
    oauth_grant TEXT,
    secret      BLOB NOT NULL,
    created_hlc TEXT NOT NULL);";

/// Who may sign an act of this root: the device list decides. The sync
/// crate answers from `devices.db` (reconciled FIRST, so the answer is
/// current when the grants rows arrive).
pub trait Members: Send {
    /// Is `device` a live member now?
    fn is_live(&self, device: &str) -> bool;
    /// Does `sig` verify `content` under `device`'s signing key?
    fn verifies(&self, device: &str, content: &[u8], sig: &str) -> bool;
}

/// Nobody: the answer of a root without a device list. Every arrival is
/// refused — a root that never synced has no peer to hear.
pub struct NoMembers;

impl Members for NoMembers {
    fn is_live(&self, _device: &str) -> bool {
        false
    }
    fn verifies(&self, _device: &str, _content: &[u8], _sig: &str) -> bool {
        false
    }
}

/// The canonical content a signature covers: the envelope and the body.
#[must_use]
pub fn content_of(id: &str, hlc: &crate::hlc::Hlc, by: &str, body: &ActBody) -> String {
    json!({
        "id": id,
        "hlc": hlc.to_string(),
        "by": by,
        "body": serde_json::to_value(body).unwrap_or(Value::Null),
    })
    .to_string()
}

/// A tool's key pair as the registry keeps it: the id is the public key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolKey {
    /// `tool:<chiave pubblica in esadecimale>`.
    pub id: String,
    /// The actor its operations sign with: `mcp:<etichetta>` (empty from
    /// the `tools` table alone: it lives in the `collega` acts).
    pub actor: String,
    /// The name to show.
    pub label: String,
    /// Where it was linked: `stdio`, `oauth`, `manual`.
    pub source: String,
    /// The private seed (Ed25519). It never travels; v0.7.1 hands it to the
    /// tool at the pairing.
    pub seed: [u8; 32],
}

/// One row of the `tools` table, without the seed (the list).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolRow {
    /// `tool:<hex>`.
    pub id: String,
    /// The name to show.
    pub label: String,
    /// `stdio`, `oauth`, `manual`.
    pub source: String,
    /// The OAuth client it was approved for, when it was.
    pub client: Option<String>,
    /// The OAuth grant it came from, when it did.
    pub oauth_grant: Option<String>,
    /// When it was linked.
    pub created_hlc: String,
}

/// Generate a tool's key pair. The seed is the OS CSPRNG.
///
/// # Errors
/// [`GrantsError::Db`] when the system randomness fails.
pub fn new_tool_key(label: &str, source: &str) -> Result<ToolKey, GrantsError> {
    let mut seed = [0_u8; 32];
    getrandom::fill(&mut seed).map_err(|e| GrantsError::Db(format!("randomness: {e}")))?;
    let pair = ed25519_dalek::SigningKey::from_bytes(&seed);
    let public = pair.verifying_key().to_bytes();
    let id = public
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok(ToolKey {
        id: format!("{}{id}", super::TOOL_PREFIX),
        actor: String::new(),
        label: label.to_string(),
        source: source.to_string(),
        seed,
    })
}

/// The signed registry: `<root>/grants.db`.
pub struct GrantRegistry {
    conn: Connection,
    path: PathBuf,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
}

impl std::fmt::Debug for GrantRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GrantRegistry")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl GrantRegistry {
    /// Match the current binding, not any historical tool with this label.
    ///
    /// # Errors
    /// Propagates registry read failures.
    pub fn matches_oauth(
        &self,
        label: &str,
        client: &str,
        grant: &str,
    ) -> Result<bool, GrantsError> {
        let set = self.set()?;
        let actor = format!("{}{label}", super::MCP_PREFIX);
        let Some(binding) = set.tool_of(&actor, u64::MAX) else {
            return Ok(false);
        };
        Ok(self.tool_row(&binding.tool)?.is_some_and(|row| {
            row.source == "oauth"
                && row.client.as_deref() == Some(client)
                && row.oauth_grant.as_deref() == Some(grant)
        }))
    }

    /// A local process must never inherit an OAuth or remote binding by name.
    ///
    /// # Errors
    /// Refuses a binding without a matching local stdio or manual identity.
    pub fn has_local_actor(&self, actor: &str) -> Result<bool, GrantsError> {
        let set = self.set()?;
        let Some(binding) = set.tool_of(actor, u64::MAX) else {
            return Ok(false);
        };
        if self.tool_row(&binding.tool)?.is_some_and(|row| {
            row.client.is_none() && matches!(row.source.as_str(), "stdio" | "manual")
        }) {
            return Ok(true);
        }
        Err(GrantsError::Refused(format!("{actor} is not a local tool")))
    }

    /// Open (or create) the registry of a data-root, on the system clock.
    ///
    /// # Errors
    /// [`GrantsError::SchemaTooNew`] when the file is newer than this binary;
    /// [`GrantsError::Db`] on SQL or I/O failure.
    pub fn open(root: &Path) -> Result<Self, GrantsError> {
        Self::open_with_clock(root, || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        })
    }

    /// The same, with the wall clock injected (the tests move it).
    ///
    /// # Errors
    /// As [`GrantRegistry::open`].
    pub fn open_with_clock(
        root: &Path,
        now: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Result<Self, GrantsError> {
        if root
            .join(".migration-pending")
            .try_exists()
            .map_err(|e| GrantsError::Db(e.to_string()))?
        {
            return Err(GrantsError::Refused(
                "migration incomplete; keep clients stopped and verify source status".into(),
            ));
        }
        // the folder of a memory is the owner's before anything is written
        // in it: on Windows a new file inherits ITS access list
        crate::private::prepare_root(root).map_err(|e| GrantsError::Db(e.to_string()))?;
        let path = root.join("grants.db");
        if !path
            .try_exists()
            .map_err(|e| GrantsError::Db(e.to_string()))?
        {
            ensure_pre_registry(root)?;
        }
        let mut conn = Connection::open(&path).map_err(|e| GrantsError::Db(e.to_string()))?;
        // several handles may share one grants.db: a write waits, not fails
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        // the tool seeds live here (v0.7.1 hands them to the tools): the
        // file is the owner's alone, tightened at EVERY open and before any
        // write (SQLite gives its journal the database file's mode on Unix,
        // the folder's access list on Windows) — not only by the opener
        // that creates the tables, after its commit, where a kill or a
        // failed chmod left it loose for good. Never through a descriptor
        // of ours: on POSIX, closing one would drop the locks the process
        // holds on the file
        crate::private::tighten_file(&path).map_err(|e| GrantsError::Db(e.to_string()))?;
        // the journal stays the rollback one (never WAL): every commit
        // moves the file's stamp, and the cells' judge reloads on that.
        // Freshness is decided INSIDE the write transaction, never from
        // `path.exists()`: `Connection::open` creates the file empty before
        // any schema, so a second opener (or a first one killed in between)
        // would otherwise find a file without tables. IMMEDIATE serializes
        // the first openers; the loser sees the winner's schema and creates
        // nothing.
        {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| GrantsError::Db(e.to_string()))?;
            let has_schema: bool = tx
                .query_row(
                    "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'meta')",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| GrantsError::Db(e.to_string()))?;
            if !has_schema {
                ensure_pre_registry(root)?;
                tx.execute_batch(SCHEMA)
                    .map_err(|e| GrantsError::Db(e.to_string()))?;
                tx.execute(
                    "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
                    [SCHEMA_VERSION.to_string()],
                )
                .map_err(|e| GrantsError::Db(e.to_string()))?;
            }
            tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
        }
        let found: Option<i64> = conn
            .query_row(
                "SELECT CASE WHEN value=CAST(CAST(value AS INTEGER) AS TEXT) THEN CAST(value AS INTEGER) ELSE 0 END FROM meta WHERE key = 'schema_version'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let found = found.unwrap_or(0);
        if found == 2147483647 {
            return Err(GrantsError::Refused(
                "archive retired; use the verified new root".into(),
            ));
        }
        if found > SCHEMA_VERSION {
            return Err(GrantsError::SchemaTooNew {
                found,
                supported: SCHEMA_VERSION,
            });
        }
        if found != SCHEMA_VERSION {
            return Err(GrantsError::Refused(
                "legacy or invalid registry; close clients and use migrate-archive".into(),
            ));
        }
        Ok(Self {
            conn,
            path,
            now: Box::new(now),
        })
    }

    /// Retire a stopped v1 registry only after the caller has verified both
    /// copies. Recheck the exact input under the SQLite exclusive lock.
    ///
    /// # Errors
    /// Any mismatch, lock, verification or signing failure aborts the transaction.
    pub fn retire_legacy(
        root: &Path,
        expected_hash: &str,
        signer: &dyn ops::Signer,
        check: impl FnOnce() -> Result<(), GrantsError>,
    ) -> Result<(), GrantsError> {
        let path = root.join("grants.db");
        let db = |e: rusqlite::Error| GrantsError::Db(e.to_string());
        // Keep this descriptor open until after COMMIT. Closing another fd
        // for the same inode could release SQLite's POSIX locks.
        let mut reader = std::fs::File::open(&path).map_err(|e| GrantsError::Db(e.to_string()))?;
        let conn = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)
            .map_err(db)?;
        let registry = Self {
            conn,
            path,
            now: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64
            }),
        };
        let tx =
            rusqlite::Transaction::new_unchecked(&registry.conn, TransactionBehavior::Exclusive)
                .map_err(db)?;
        let mut hash = blake3::Hasher::new();
        std::io::copy(&mut reader, &mut hash).map_err(|e| GrantsError::Db(e.to_string()))?;
        if hash.finalize().to_hex().as_str() != expected_hash {
            return Err(GrantsError::Refused("source registry changed".into()));
        }
        registry.verify_chain()?;
        let set = registry.set()?;
        let subjects: std::collections::BTreeSet<_> =
            set.grants.iter().map(|g| g.subject.wire()).collect();
        let mut changes: Vec<_> = subjects
            .into_iter()
            .map(|subject| ActBody::Revoca {
                subject,
                cell: None,
                grant: None,
                note: "offline retirement".into(),
            })
            .collect();
        changes.extend(
            set.asks
                .iter()
                .filter(|q| q.closed.is_none())
                .map(|q| ActBody::Nega {
                    grant: q.id.clone(),
                    note: "offline retirement".into(),
                }),
        );
        check()?;
        registry.append_bodies(changes, signer)?;
        registry.verify_chain()?;
        if tx
            .execute(
                "UPDATE meta SET value='2147483647' WHERE key='schema_version' AND value='1'",
                [],
            )
            .map_err(db)?
            != 1
        {
            return Err(GrantsError::Refused("expected registry v1".into()));
        }
        tx.execute("INSERT INTO meta VALUES ('retired','1')", [])
            .map_err(db)?;
        tx.commit().map_err(db)
    }

    /// The file (the surfaces stat it to know whether the set moved).
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The registry's own clock: the max ever seen, then a tick.
    fn tick(&self) -> crate::hlc::Hlc {
        self.tick_at_least(0)
    }

    fn tick_at_least(&self, minimum: u64) -> crate::hlc::Hlc {
        let logged: Option<String> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'hlc'", [], |r| r.get(0))
            .ok()
            .flatten();
        let wall = (self.now)().max(minimum);
        let mut clock = crate::hlc::HlcClock::new(NODE, move || wall);
        if let Some(s) = logged
            && let Ok(h) = crate::hlc::Hlc::parse(&s)
        {
            clock.observe(&h);
        }
        let t = clock.tick();
        let _ = self.conn.execute(
            "INSERT INTO meta (key, value) VALUES ('hlc', ?1)
             ON CONFLICT(key) DO UPDATE SET value = ?1",
            [t.to_string()],
        );
        t
    }

    /// The chain's step: the previous hash, the content, the signature.
    fn chain_hash(prev_hash: &str, act: &Act) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(prev_hash.as_bytes());
        hasher.update(content_of(&act.id, &act.hlc, &act.by, &act.body).as_bytes());
        hasher.update(act.sig.as_bytes());
        hasher.finalize().to_hex().to_string()
    }

    fn append_in(conn: &Connection, act: &Act) -> Result<(), GrantsError> {
        let (prev_seq, prev_hash): (i64, String) = conn
            .query_row(
                "SELECT seq, hash FROM acts ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| GrantsError::Db(e.to_string()))?
            .unwrap_or((0, "0".repeat(64)));
        let hash = Self::chain_hash(&prev_hash, act);
        conn.execute(
            "INSERT INTO acts (seq, id, hlc, kind, body_json, by_device, sig, prev_hash, hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                prev_seq + 1,
                act.id,
                act.hlc.to_string(),
                act.body.kind().as_str(),
                serde_json::to_string(&act.body).map_err(|e| GrantsError::Db(e.to_string()))?,
                act.by,
                act.sig,
                prev_hash,
                hash
            ],
        )
        .map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(())
    }

    /// Every act, in the total order `(hlc, id)`.
    ///
    /// # Errors
    /// [`GrantsError::Db`] on SQL failure or a row that does not read back.
    pub fn acts(&self) -> Result<Vec<Act>, GrantsError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, hlc, body_json, by_device, sig FROM acts ORDER BY seq")
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, hlc, body_json, by, sig) = row.map_err(|e| GrantsError::Db(e.to_string()))?;
            out.push(decode_act(&json!({
                "id": id,
                "hlc": hlc,
                "body": serde_json::from_str::<Value>(&body_json)
                    .map_err(|e| GrantsError::Db(format!("act {id}: {e}")))?,
                "by": by,
                "sig": sig,
            }))?);
        }
        out.sort_by(|a, b| (&a.hlc, &a.id).cmp(&(&b.hlc, &b.id)));
        Ok(out)
    }

    /// The derived state of the whole set.
    ///
    /// # Errors
    /// As [`GrantRegistry::acts`].
    pub fn set(&self) -> Result<Set, GrantsError> {
        Ok(derive(&self.acts()?))
    }

    /// The era: the first act's instant; `None` while the registry is empty.
    ///
    /// # Errors
    /// As [`GrantRegistry::acts`].
    pub fn era_ms(&self) -> Result<Option<u64>, GrantsError> {
        Ok(self.set()?.era_ms)
    }

    /// A stamp that moves at every append: the count and the last hash.
    ///
    /// # Errors
    /// [`GrantsError::Db`] on SQL failure.
    pub fn fingerprint(&self) -> Result<String, GrantsError> {
        let (n, last): (i64, Option<String>) = self
            .conn
            .query_row(
                "SELECT COUNT(*), (SELECT hash FROM acts ORDER BY seq DESC LIMIT 1) FROM acts",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(format!("{n}/{}", last.unwrap_or_default()))
    }

    /// The judge of the current set (what a new version pays, once).
    ///
    /// # Errors
    /// As [`GrantRegistry::acts`], and [`GrantsError::Judge`] when the set
    /// does not validate.
    pub fn policy(&self) -> Result<Arc<Policy>, GrantsError> {
        Policy::build(&self.acts()?).map(Arc::new)
    }

    /// Serialize a short local commit with grant changes from other processes.
    /// The callback must use a separate read handle for the cell judge.
    pub fn with_stable_policy<T>(&self, f: impl FnOnce(&Policy) -> T) -> Result<T, GrantsError> {
        let _guard =
            rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
                .map_err(|e| GrantsError::Db(e.to_string()))?;
        let policy = self.policy()?;
        Ok(f(&policy))
    }

    /// The first act of a root: the basic concession of «personale libero»,
    /// which opens the era. `Ok(None)` when the registry already holds
    /// something. Everything written before it derives as it always did.
    ///
    /// # Errors
    /// As [`GrantRegistry::append`].
    pub fn open_the_era(&mut self, signer: &dyn ops::Signer) -> Result<Option<Act>, GrantsError> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM acts", [], |r| r.get(0))
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        if n > 0 {
            return Ok(None);
        }
        let act = self.append(
            ActBody::Concedi {
                subject: super::HOST_ALL.to_string(),
                cell: None,
                actions: vec![
                    Action::Leggi,
                    Action::Proponi,
                    Action::Scrivi,
                    Action::Cancella,
                ],
                until_ms: None,
                seen: vec![],
                answers: None,
                // the words a person reads in the list (`engramma grants
                // list`): English, as every surface — the preset keeps its
                // name
                note: "the preset «personale libero»: host actors hold everything but \
                       manage and share, on every cell. Switching to «gestisci i permessi» \
                       revokes this act; coming back is a new grant."
                    .to_string(),
            },
            signer,
        )?;
        Ok(Some(act))
    }

    /// Write an act: the gate (in itself, and against the set), the tick,
    /// the signature of THIS device, the chain. A `concedi`'s `seen` is
    /// filled here — the grant acts of the same key this device holds — and
    /// the body the act carries is the one that was signed.
    ///
    /// # Errors
    /// [`GrantsError::Refused`] when the gate refuses it;
    /// [`GrantsError::Db`] on SQL failure.
    pub fn append(&mut self, body: ActBody, signer: &dyn ops::Signer) -> Result<Act, GrantsError> {
        self.append_batch(None, vec![body], signer)?
            .pop()
            .ok_or_else(|| GrantsError::Db("missing grant act".into()))
    }

    /// Commit a consent decision as one unit. A stale plan cannot overwrite
    /// a revocation made while the client was configuring itself.
    ///
    /// # Errors
    /// As append, or refused if the registry has changed since review.
    pub fn append_batch(
        &mut self,
        expected: Option<&str>,
        bodies: Vec<ActBody>,
        signer: &dyn ops::Signer,
    ) -> Result<Vec<Act>, GrantsError> {
        self.review_batch(expected, bodies, signer, true, |_| Ok(()))
    }

    /// Check the final effective rights inside the writer transaction.
    /// A preview runs the same checks and rolls back.
    ///
    /// # Errors
    /// As append_batch, including any refusal returned by the validator.
    pub fn review_batch(
        &mut self,
        expected: Option<&str>,
        bodies: Vec<ActBody>,
        signer: &dyn ops::Signer,
        apply: bool,
        validate: impl FnOnce(&Self) -> Result<(), GrantsError>,
    ) -> Result<Vec<Act>, GrantsError> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        if let Some(expected) = expected
            && self.fingerprint()? != expected
        {
            return Err(GrantsError::Refused(
                "permissions changed during configuration, review them again".into(),
            ));
        }
        let acts = self.append_bodies(bodies, signer)?;
        validate(self)?;
        if apply {
            tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
        }
        Ok(acts)
    }

    /// Cut permissions after the physical millisecond of a write already
    /// observed by the host. A cell cannot push this cut more than one
    /// millisecond beyond the registry's own time, even with a skewed peer.
    ///
    /// # Errors
    /// As for append. Only restrictions and revocations are accepted.
    pub fn append_cut_after(
        &mut self,
        body: ActBody,
        signer: &dyn ops::Signer,
        observed_ms: u64,
    ) -> Result<Act, GrantsError> {
        if !matches!(body, ActBody::Revoca { .. } | ActBody::Restringi { .. }) {
            return Err(GrantsError::Refused("expected a permission cut".into()));
        }
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let now = (self.now)().max(self.set()?.last_ms.unwrap_or(0));
        let minimum = observed_ms.min(now).saturating_add(1);
        let act = self
            .append_bodies_at(vec![body], signer, minimum)?
            .pop()
            .ok_or_else(|| GrantsError::Db("missing grant act".into()))?;
        tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(act)
    }

    // Called only inside an immediate transaction on self.conn.
    fn append_bodies(
        &self,
        bodies: Vec<ActBody>,
        signer: &dyn ops::Signer,
    ) -> Result<Vec<Act>, GrantsError> {
        self.append_bodies_at(bodies, signer, 0)
    }

    fn append_bodies_at(
        &self,
        bodies: Vec<ActBody>,
        signer: &dyn ops::Signer,
        minimum: u64,
    ) -> Result<Vec<Act>, GrantsError> {
        let mut acts = Vec::with_capacity(bodies.len());
        for mut body in bodies {
            if let ActBody::Concedi {
                subject,
                cell,
                seen,
                ..
            } = &mut body
            {
                let mut ids: Vec<String> = self
                    .acts()?
                    .into_iter()
                    .filter(|a| {
                        a.body.kind().is_a_grant_act() && same_key(a, subject, cell.as_deref())
                    })
                    .map(|a| a.id)
                    .collect();
                ids.sort();
                *seen = ids;
            }
            check_in_itself(&body)?;
            self.set()?.check_against(&body)?;
            let id = crate::id::new_ulid()
                .map_err(|e| GrantsError::Db(e.to_string()))?
                .to_string();
            let hlc = self.tick_at_least(minimum);
            let by = signer.device_id();
            let content = content_of(&id, &hlc, &by, &body);
            let act = Act {
                id,
                hlc,
                body,
                by,
                sig: signer.sign(content.as_bytes()),
            };
            Self::append_in(&self.conn, &act)?;
            acts.push(act);
        }
        Ok(acts)
    }

    /// Link a tool — its identity is a key pair, generated here — and write
    /// its `collega`. The label finds the tool again: a second link under
    /// the same label is the SAME tool (the stdio server restarted, the
    /// OAuth grant of the same client re-approved — the renewal is a
    /// concession, not a new identity). Another client must use a distinct label,
    /// even if a session with the old label currently holds nothing.
    ///
    /// # Errors
    /// [`GrantsError::Refused`] when the label is taken; as
    /// [`GrantRegistry::append`].
    pub fn link_tool(
        &mut self,
        label: &str,
        source: &str,
        client: Option<&str>,
        oauth_grant: Option<&str>,
        signer: &dyn ops::Signer,
    ) -> Result<ToolKey, GrantsError> {
        // Serialize the lookup and binding across independent processes.
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let actor = format!("{}{label}", super::MCP_PREFIX);
        let set = self.set()?;
        let now = set.last_ms.unwrap_or(0);
        if let Some(binding) = set.tool_of(&actor, now) {
            let row = self.tool_row(&binding.tool)?.ok_or_else(|| {
                GrantsError::Refused(format!("the label `{label}` has no local tool"))
            })?;
            if row.client.as_deref() != client || (row.source == "oauth") != client.is_some() {
                return Err(GrantsError::Refused(format!(
                    "the label `{label}` is bound to another tool; use a different label"
                )));
            }
            let existing = self
                .tool(&binding.tool)?
                .ok_or_else(|| GrantsError::Refused(format!("missing key for `{label}`")))?;
            if let Some(client) = client {
                self.conn
                    .execute(
                        "UPDATE tools SET oauth_grant = ?2, client = ?3 WHERE id = ?1",
                        rusqlite::params![existing.id, oauth_grant, client],
                    )
                    .map_err(|e| GrantsError::Db(e.to_string()))?;
            }
            tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
            return Ok(ToolKey { actor, ..existing });
        }
        let key = new_tool_key(label, source)?;
        let created = self.tick();
        self.conn
            .execute(
                "INSERT INTO tools (id, label, source, client, oauth_grant, secret, created_hlc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![
                    key.id,
                    label,
                    source,
                    client,
                    oauth_grant,
                    key.seed.to_vec(),
                    created.to_string()
                ],
            )
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        self.append_bodies(
            vec![ActBody::Collega {
                tool: key.id.clone(),
                actor: actor.clone(),
                label: label.to_string(),
                source: source.to_string(),
                oauth_grant: oauth_grant.map(str::to_string),
            }],
            signer,
        )?;
        tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(ToolKey { actor, ..key })
    }

    fn tool_row(&self, id: &str) -> Result<Option<ToolRow>, GrantsError> {
        self.conn
            .query_row(
                "SELECT id, label, source, client, oauth_grant, created_hlc FROM tools WHERE id = ?1",
                [id],
                tool_row_of,
            )
            .optional()
            .map_err(|e| GrantsError::Db(e.to_string()))
    }

    fn tool_where(
        &self,
        where_: &str,
        params: impl rusqlite::Params,
    ) -> Result<Option<ToolKey>, GrantsError> {
        let sql = format!(
            "SELECT id, label, source, secret FROM tools WHERE {where_} ORDER BY created_hlc DESC LIMIT 1"
        );
        let row: Option<(String, String, String, Vec<u8>)> = self
            .conn
            .query_row(&sql, params, |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(row.and_then(|(id, label, source, secret)| {
            let seed: [u8; 32] = secret.as_slice().try_into().ok()?;
            Some(ToolKey {
                actor: String::new(),
                id,
                label,
                source,
                seed,
            })
        }))
    }

    /// The tool by its id, with its seed (v0.7.1; the surface that shows
    /// the id at the linking).
    ///
    /// # Errors
    /// [`GrantsError::Db`] on SQL failure.
    pub fn tool(&self, id: &str) -> Result<Option<ToolKey>, GrantsError> {
        self.tool_where("id = ?1", [id])
    }

    /// Every tool of this root, without the seeds.
    ///
    /// # Errors
    /// [`GrantsError::Db`] on SQL failure.
    pub fn tools(&self) -> Result<Vec<ToolRow>, GrantsError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, label, source, client, oauth_grant, created_hlc FROM tools ORDER BY created_hlc")
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let rows = stmt
            .query_map([], tool_row_of)
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| GrantsError::Db(e.to_string()))?);
        }
        Ok(out)
    }

    /// An act arriving from another device: verified, then applied in the
    /// registry's total order. Idempotent by id. `false` when already held.
    ///
    /// # Errors
    /// [`GrantsError::BadSignature`] for a forged act or a signer that is
    /// not a live member; [`GrantsError::Refused`] for one the gate refuses
    /// in itself; [`GrantsError::Db`] on SQL failure.
    pub fn arrive(&mut self, act: &Act, members: &dyn Members) -> Result<bool, GrantsError> {
        let seen: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM acts WHERE id = ?1", [&act.id], |r| {
                r.get(0)
            })
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        if seen > 0 {
            return Ok(false);
        }
        self.verify(act, members)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        Self::append_in(&tx, act)?;
        tx.commit().map_err(|e| GrantsError::Db(e.to_string()))?;
        Ok(true)
    }

    fn verify(&self, act: &Act, members: &dyn Members) -> Result<(), GrantsError> {
        check_in_itself(&act.body)?;
        if !members.is_live(&act.by) {
            return Err(GrantsError::BadSignature(format!(
                "{} is not a live member of this root",
                act.by
            )));
        }
        let content = content_of(&act.id, &act.hlc, &act.by, &act.body);
        if !members.verifies(&act.by, content.as_bytes(), &act.sig) {
            return Err(GrantsError::BadSignature(format!("act {}", act.id)));
        }
        Ok(())
    }

    /// Every act as JSON, for the session's first exchange: each row carries
    /// the signature it was born with, so the peer validates on arrival.
    #[must_use]
    pub fn rows_json(&self) -> Vec<Value> {
        self.acts()
            .map(|acts| {
                acts.iter()
                    .map(|a| {
                        json!({
                            "id": a.id,
                            "hlc": a.hlc.to_string(),
                            "body": serde_json::to_value(&a.body).unwrap_or(Value::Null),
                            "by": a.by,
                            "sig": a.sig,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Apply the rows a session brought: each is decoded, verified and
    /// applied through [`GrantRegistry::arrive`] — the signature and the
    /// signer first, the gate second. Back comes how many were new.
    ///
    /// # Errors
    /// Whatever `arrive` rejects with; a bad row aborts the exchange.
    pub fn arrive_rows(
        &mut self,
        rows: &[Value],
        members: &dyn Members,
    ) -> Result<usize, GrantsError> {
        let mut applied = 0;
        for row in rows {
            if self.arrive(&decode_act(row)?, members)? {
                applied += 1;
            }
        }
        Ok(applied)
    }

    /// Verify the whole local chain (the audit): every act's content matches
    /// its row, and the chain links.
    ///
    /// # Errors
    /// [`GrantsError::Db`] on SQL failure; [`GrantsError::Judge`] when the
    /// chain does not verify, with the words.
    pub fn verify_chain(&self) -> Result<(), GrantsError> {
        let mut stmt = self
            .conn
            .prepare("SELECT seq, id, hlc, body_json, by_device, sig, prev_hash, hash FROM acts ORDER BY seq")
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                ))
            })
            .map_err(|e| GrantsError::Db(e.to_string()))?;
        let mut prev = "0".repeat(64);
        for row in rows {
            let (seq, id, hlc, body_json, by, sig, prev_hash, hash) =
                row.map_err(|e| GrantsError::Db(e.to_string()))?;
            if prev_hash != prev {
                return Err(GrantsError::Judge(format!(
                    "the chain breaks at seq {seq} ({id})"
                )));
            }
            let body: ActBody = serde_json::from_str(&body_json)
                .map_err(|e| GrantsError::Db(format!("{id}: {e}")))?;
            let hlc = crate::hlc::Hlc::parse(&hlc)
                .map_err(|e| GrantsError::Judge(format!("{id}: {e}")))?;
            if Self::chain_hash(
                &prev,
                &Act {
                    id: id.clone(),
                    hlc,
                    body,
                    by,
                    sig,
                },
            ) != hash
            {
                return Err(GrantsError::Judge(format!(
                    "the hash of act {id} does not match its content"
                )));
            }
            prev = hash;
        }
        Ok(())
    }
}

fn tool_row_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<ToolRow> {
    Ok(ToolRow {
        id: r.get(0)?,
        label: r.get(1)?,
        source: r.get(2)?,
        client: r.get(3)?,
        oauth_grant: r.get(4)?,
        created_hlc: r.get(5)?,
    })
}

fn same_key(a: &Act, subject: &str, cell: Option<&str>) -> bool {
    a.body.subject() == Some(subject)
        && (a.body.cell().is_none() || cell.is_none() || a.body.cell() == cell)
}

/// Decode an act from its JSON row (the wire form, here and in the session).
///
/// # Errors
/// [`GrantsError::Db`] with the words, for a row that does not read back.
pub fn decode_act(row: &Value) -> Result<Act, GrantsError> {
    let bad = |what: &str| GrantsError::Db(format!("bad act row: {what}"));
    let id = row
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("no id"))?;
    Ulid::from_string(id).map_err(|_| bad("the id is not a ULID"))?;
    let hlc = row
        .get("hlc")
        .and_then(Value::as_str)
        .and_then(|s| crate::hlc::Hlc::parse(s).ok())
        .ok_or_else(|| bad("no hlc"))?;
    let by = row
        .get("by")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("no by"))?
        .to_string();
    let sig = row
        .get("sig")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("no sig"))?
        .to_string();
    let body: ActBody =
        serde_json::from_value(row.get("body").cloned().ok_or_else(|| bad("no body"))?)
            .map_err(|e| bad(&format!("the body does not read: {e}")))?;
    Ok(Act {
        id: id.to_string(),
        hlc,
        body,
        by,
        sig,
    })
}

/// The stamp of `grants.db` — modified time and length — the cheapest thing
/// that moves when the set changes (here or by another process).
fn stamp_of(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// The judge the cells of a root hold ([`crate::Cell::set_judge`]): the
/// current version of the set, reloaded when the registry moves — at every
/// judgment one `stat`, as the signer gate of `devices.db` — and the
/// segnaposto that never goes back.
pub struct PolicyHandle {
    path: PathBuf,
    /// The stamp of the version in force, and how many times it changed: two
    /// marks of [`PolicyHandle::mark_dirty`] are the same stamp, not the
    /// same moment.
    last_stamp: Mutex<(u64, Option<(std::time::SystemTime, u64)>)>,
    current: RwLock<Arc<Policy>>,
    load: Box<dyn Fn() -> Result<Arc<Policy>, GrantsError> + Send + Sync>,
    watermark: AtomicU64,
    now: Box<dyn Fn() -> u64 + Send + Sync>,
}

impl std::fmt::Debug for PolicyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PolicyHandle")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl PolicyHandle {
    /// Build the handle over a loader (the registry behind its lock), on the
    /// system clock, and load the first version.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the first version does not build.
    pub fn new(
        path: &Path,
        load: impl Fn() -> Result<Arc<Policy>, GrantsError> + Send + Sync + 'static,
    ) -> Result<Self, GrantsError> {
        Self::with_clock(path, load, || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        })
    }

    /// The same, with the wall clock injected (the tests move it).
    ///
    /// # Errors
    /// As [`PolicyHandle::new`].
    pub fn with_clock(
        path: &Path,
        load: impl Fn() -> Result<Arc<Policy>, GrantsError> + Send + Sync + 'static,
        now: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Result<Self, GrantsError> {
        let first = load()?;
        let watermark = AtomicU64::new(first.watermark_ms());
        Ok(Self {
            path: path.to_path_buf(),
            last_stamp: Mutex::new((0, None)),
            current: RwLock::new(first),
            watermark,
            load: Box::new(load),
            now: Box::new(now),
        })
    }

    /// The handle of a shared registry.
    ///
    /// # Errors
    /// As [`PolicyHandle::new`].
    pub fn for_registry(registry: Arc<Mutex<GrantRegistry>>) -> Result<Arc<Self>, GrantsError> {
        let path = registry
            .lock()
            .map_err(|_| GrantsError::Db("grants registry lock poisoned".into()))?
            .path()
            .to_path_buf();
        let load = move || {
            registry
                .lock()
                .map_err(|_| GrantsError::Db("grants registry lock poisoned".into()))?
                .policy()
        };
        Self::new(&path, load).map(Arc::new)
    }

    /// Say the set moved (after this process appended an act): the next
    /// judgment reloads.
    pub fn mark_dirty(&self) {
        if let Ok(mut s) = self.last_stamp.lock() {
            *s = (s.0 + 1, None);
        }
    }

    /// Reload when the registry moved. One `stat`.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the new version does not build: the old
    /// one stays in force and the error reaches the write, which refuses —
    /// a judge that cannot build must never look like a door that opened.
    /// The version and its stamp change together: a failed load is tried
    /// again by the next call, a call that arrives during a load never takes
    /// the old version for the new one, and a load that ends late never
    /// puts an older version back. The registry is not asked under a lock
    /// of this handle.
    pub fn refresh(&self) -> Result<(), GrantsError> {
        let stamp = || {
            self.last_stamp
                .lock()
                .map_err(|_| GrantsError::Judge("stamp lock poisoned".into()))
        };
        loop {
            let before = *stamp()?;
            let now = stamp_of(&self.path);
            if before.1 == now {
                return Ok(());
            }
            let fresh = (self.load)()?;
            let mut last = stamp()?;
            if last.0 != before.0 {
                // another call was faster, or an act marked the set: what
                // was loaded here may be the older one
                continue;
            }
            self.watermark
                .fetch_max(fresh.watermark_ms(), Ordering::Relaxed);
            *self
                .current
                .write()
                .map_err(|_| GrantsError::Judge("policy lock poisoned".into()))? = fresh;
            *last = (before.0 + 1, now);
            return Ok(());
        }
    }

    /// The current version of the set.
    ///
    /// # Errors
    /// As [`PolicyHandle::refresh`].
    pub fn current(&self) -> Result<Arc<Policy>, GrantsError> {
        self.refresh()?;
        self.current
            .read()
            .map(|p| Arc::clone(&p))
            .map_err(|_| GrantsError::Judge("policy lock poisoned".into()))
    }

    /// The handle as the trait the cells hold.
    #[must_use]
    pub fn as_judge(self: &Arc<Self>) -> Arc<dyn Judge> {
        Arc::clone(self) as Arc<dyn Judge>
    }
}

impl Judge for PolicyHandle {
    /// The root's «now» — REFRESHED: a read is judged at the instant it is
    /// asked, and an act that arrived a moment ago counts. One `stat`.
    fn now_ms(&self) -> u64 {
        let _ = self.refresh();
        (self.now)().max(self.watermark.load(Ordering::Relaxed))
    }

    /// The judgment on the version the last [`Judge::watermark_ms`] (or
    /// [`PolicyHandle::current`]) loaded — with the words and the pointer.
    fn judge(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError> {
        self.watermark.fetch_max(now_ms, Ordering::Relaxed);
        let p = self
            .current
            .read()
            .map_err(|_| GrantsError::Judge("policy lock poisoned".into()))?;
        Arc::clone(&p).judge_with_words(actor, cell, action, now_ms)
    }

    fn era_ms(&self) -> Option<u64> {
        self.current.read().ok().and_then(|p| p.set().era_ms)
    }

    /// v0.7.0: the cell follows the registry on the version it holds now —
    /// ONE `stat` ([`PolicyHandle::current`]), and a reload when it moved —
    /// and takes the segnaposto THAT look loaded: the cell coins the HLC of
    /// its operation from it, right after, and nothing inside the write
    /// looks at the registry again (the fine fase: the segnaposto was read
    /// a second time before the HLC, and the second `stat` was on every
    /// write of every day).
    fn follow(&self, cell: &str) -> Result<Followed, GrantsError> {
        let current = self.current()?;
        let watermark_ms = self.watermark.load(Ordering::Relaxed);
        Ok(Followed {
            projection: current.projection(cell),
            watermark_ms,
        })
    }
}

/// The judgment at creation, as the cell asks it: the operation's action,
/// the cell, the actor, at the operation's HLC. `Ok(())` when it may land.
///
/// # Errors
/// [`crate::error::CellError::NotGranted`] with the words;
/// [`crate::error::CellError::Judge`] when the judge failed — an error of
/// the engine, never a refusal.
pub fn at_creation(
    judge: &dyn Judge,
    kind: OpKind,
    actor: &str,
    cell: &str,
    now_ms: u64,
) -> Result<(), crate::error::CellError> {
    match judge.judge(actor, cell, super::action_of(kind), now_ms) {
        Ok(Verdict::Refused { words, has_proponi }) => Err(not_granted(
            actor,
            cell,
            super::action_of(kind),
            words,
            has_proponi,
        )),
        Ok(_) => Ok(()),
        Err(e) => Err(crate::error::CellError::Judge(e.to_string())),
    }
}

/// The judgment of a read (v0.7.0: the reads are not operations — they are
/// judged at the moment of the reading, with the root's «now»).
///
/// # Errors
/// As [`at_creation`].
pub fn at_read(judge: &dyn Judge, actor: &str, cell: &str) -> Result<(), crate::error::CellError> {
    match judge.judge(actor, cell, Action::Leggi, judge.now_ms()) {
        Ok(Verdict::Refused { words, has_proponi }) => {
            Err(not_granted(actor, cell, Action::Leggi, words, has_proponi))
        }
        Ok(_) => Ok(()),
        Err(e) => Err(crate::error::CellError::Judge(e.to_string())),
    }
}

fn not_granted(
    actor: &str,
    cell: &str,
    action: Action,
    words: String,
    has_proponi: bool,
) -> crate::error::CellError {
    crate::error::CellError::NotGranted {
        actor: actor.to_string(),
        cell: cell.to_string(),
        action: action.english().to_string(),
        words,
        has_proponi,
    }
}
