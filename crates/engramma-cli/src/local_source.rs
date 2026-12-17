// SPDX-License-Identifier: Apache-2.0
//! Local owner commands and the stdio PDF adapter. The MCP client supplies
//! neither the directory nor the actor. Source changes share the grants gate.
use crate::{
    docs::{ReadLimits, ingest},
    output::CliError,
};
use engramma_core::{
    Cell, GrantRegistry, blobs,
    cell::local_import::LocalImport,
    grants::{self, Policy},
};
use engramma_mcp::local::{Importer, Request};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(clap::Subcommand)]
pub enum Action {
    /// Authorise one existing tool and documents cell. Does not confer read or write.
    Allow {
        id: String,
        actor: String,
        cell: String,
        directory: PathBuf,
        /// Preapprove indexing of new external PDFs from this folder by this tool.
        /// Required. The assistant itself cannot confirm or edit any note.
        #[arg(long, required = true)]
        approve_indexing: bool,
        /// Allow a single attempt on this direct PDF. A saved receipt remains readable.
        #[arg(long)]
        once: Option<String>,
        /// Legacy scripts can still request an expiry. Otherwise valid until revoked.
        #[arg(long, hide = true)]
        ttl: Option<u32>,
    },
    /// Stop new imports and receipt retries. Retain the saved documents.
    Revoke { id: String },
    /// Display local provenance in one documents cell
    Origins { cell: String },
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Source {
    actor: String,
    tool: String,
    cell: String,
    cell_id: String,
    directory: PathBuf,
    dev: u64,
    ino: u64,
    expires: u64,
    #[serde(default)]
    once: Option<String>,
    #[serde(default)]
    consumed: bool,
    #[serde(default)]
    disconnect: Option<String>,
    generation: String,
    approve_indexing: bool,
}
fn now() -> u64 {
    time::OffsetDateTime::now_utc()
        .unix_timestamp_nanos()
        .max(0)
        .div_euclid(1_000_000) as u64
}
fn config(root: &Path, id: &str) -> Result<PathBuf, CliError> {
    if !grants::is_label(id) {
        return Err(CliError::usage("invalid source identifier"));
    }
    Ok(root.join(format!("local-source-{id}.json")))
}

pub fn manage(root: &Path, action: &Action) -> Result<(), CliError> {
    let registry =
        GrantRegistry::open(root).map_err(|_| CliError::internal("registry unavailable"))?;
    match action {
        Action::Origins { cell } => {
            let db = ingest::open_existing_docs_cell(root, cell)?;
            println!("{}", Value::Array(db.local_origins()?));
            Ok(())
        }
        Action::Revoke { id } => {
            let path = config(root, id)?;
            registry
                .with_stable_policy(|_| fs::remove_file(path))
                .map_err(|_| CliError::internal("registry unavailable"))??;
            Ok(())
        }
        Action::Allow {
            id,
            actor,
            cell,
            directory,
            ttl,
            once,
            approve_indexing,
        } => {
            let path = config(root, id)?;
            if actor == "user"
                || !grants::is_label(actor)
                || *ttl == Some(0)
                || once.as_ref().is_some_and(|f| !valid_name(f))
                || !grants::is_cell_name(cell)
            {
                return Err(CliError::usage("invalid permission"));
            }
            let cell_id = ingest::open_existing_docs_cell(root, cell)?
                .meta()?
                .remove("cell_id")
                .ok_or_else(|| CliError::internal("missing cell identity"))?;
            let directory = directory.canonicalize()?;
            let meta = directory.metadata()?;
            if !meta.is_dir()
                || directory.starts_with(root.canonicalize()?)
                || root.canonicalize()?.starts_with(&directory)
            {
                return Err(CliError::usage("choose a separate delivery folder"));
            }
            let actor = format!("mcp:{actor}");
            registry
                .with_stable_policy(|p| {
                    let binding = p
                        .set()
                        .tool_of(&actor, now())
                        .ok_or_else(|| CliError::usage("link the tool first"))?;
                    let source = Source {
                        once: once.clone(),
                        consumed: false,
                        disconnect: disconnect_id(p, &binding.tool),
                        actor,
                        tool: binding.tool.clone(),
                        cell: cell.clone(),
                        cell_id,
                        directory,
                        dev: meta.dev(),
                        ino: meta.ino(),
                        expires: ttl.map_or(u64::MAX, |secs| now() + u64::from(secs) * 1000),
                        approve_indexing: *approve_indexing,
                        generation: engramma_core::id::new_ulid()?.to_string(),
                    };
                    let mut tmp = tempfile::NamedTempFile::new_in(root)?;
                    serde_json::to_writer(&mut tmp, &source)
                        .map_err(|_| CliError::internal("invalid source"))?;
                    tmp.as_file().sync_all()?;
                    tmp.persist_noclobber(path).map_err(|_| {
                        CliError::usage(
                            "cannot save permission, revoke any previous permission first",
                        )
                    })?;
                    Ok(())
                })
                .map_err(|_| CliError::internal("registry unavailable"))?
        }
    }
}

struct Adapter {
    root: PathBuf,
    id: String,
    path: PathBuf,
}
pub fn run(
    root: PathBuf,
    id: &str,
    cells: &[String],
    actor: Option<&str>,
    key: &Path,
) -> Result<(), CliError> {
    let adapter = Adapter {
        path: config(&root, id)?,
        root: root.clone(),
        id: id.to_owned(),
    };
    engramma_mcp::run_with_import(root, cells, &[], actor, key, Some(Arc::new(adapter)))
        .map_err(|_| CliError::internal("cannot start local importer"))
}

type Outcome<T> = Result<T, &'static str>;
const DENIED: &str = "access_denied";
const FAILED: &str = "storage_failed";
fn storage(e: std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::StorageFull {
        "no_space"
    } else {
        FAILED
    }
}
fn valid_name(name: &str) -> bool {
    !name.starts_with('.')
        && name.len() <= 255
        && name.trim() == name
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && name.to_ascii_lowercase().ends_with(".pdf")
}

// A label and its key can be reused after disconnect. A new profile must
// never silently reactivate the old directory capability.
fn disconnect_id(policy: &Policy, tool: &str) -> Option<String> {
    policy.acts().iter().rev().find(|a| {
        matches!(&a.body, grants::ActBody::Revoca{subject,cell:None,grant:None,..} if subject==tool)
    }).map(|a|a.id.clone())
}
fn permitted(policy: &Policy, s: &Source) -> bool {
    let t = now();
    s.approve_indexing
        && s.disconnect == disconnect_id(policy, &s.tool)
        && t < s.expires
        && policy
            .set()
            .tool_of(&s.actor, t)
            .is_some_and(|b| b.tool == s.tool)
        && [grants::Action::Leggi, grants::Action::Importapdf]
            .iter()
            .all(|a| {
                policy
                    .judge_cached(&s.actor, &s.cell, *a, t)
                    .is_ok_and(|v| v.permits())
            })
}
fn verified(root: &Path, hash: &str) -> bool {
    blobs::hash_file(&blobs::blob_path(root, hash)).is_ok_and(|(actual, _)| actual == hash)
}

// Include the source snapshot, the blob copy and headroom for SQLite/WAL.
// This is a conservative admission check, not a reservation on the volume.
fn require_space(root: &Path, bytes: u64) -> Outcome<()> {
    check_capacity(root, 2 * u128::from(bytes))
}

pub(crate) fn check_capacity(root: &Path, bytes: u128) -> Outcome<()> {
    let dir = File::open(root).map_err(storage)?;
    let mut stats = std::mem::MaybeUninit::uninit();
    // SAFETY: dir stays open and fstatvfs initializes stats on success.
    let available = unsafe {
        if libc::fstatvfs(dir.as_raw_fd(), stats.as_mut_ptr()) != 0 {
            return Err(FAILED);
        }
        let s = stats.assume_init();
        u128::from(s.f_bavail) * u128::from(s.f_frsize)
    };
    if available < bytes + 64 * 1024 * 1024 {
        return Err("no_space");
    }
    Ok(())
}

impl Source {
    fn open(&self, name: &str) -> Outcome<File> {
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(&self.directory)
            .map_err(|_| DENIED)?;
        let m = dir.metadata().map_err(|_| DENIED)?;
        if (m.dev(), m.ino()) != (self.dev, self.ino) {
            return Err(DENIED);
        }
        let filename = std::ffi::CString::new(name).map_err(|_| DENIED)?;
        // SAFETY: the live directory descriptor and NUL-terminated single
        // component outlive openat. Only take ownership of a successful fd.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                filename.as_ptr(),
                libc::O_RDONLY
                    | libc::O_CLOEXEC
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_NOCTTY,
            )
        };
        if fd < 0 {
            return Err(DENIED);
        }
        // SAFETY: the fresh descriptor has no other owner.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    fn snapshot(
        &self,
        mut file: File,
        revoked: &dyn Fn() -> bool,
        root: &Path,
        limits: ReadLimits,
        cancelled: &dyn Fn() -> bool,
    ) -> Outcome<tempfile::NamedTempFile> {
        let before = file.metadata().map_err(|_| DENIED)?;
        if !before.is_file() || before.nlink() != 1 || before.dev() != self.dev {
            return Err(DENIED);
        }
        if before.len() > limits.max_file_bytes {
            return Err("limit");
        }
        require_space(root, limits.max_file_bytes)?;
        let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(storage)?;
        let mut buf = [0u8; 65536];
        let mut total = 0;
        loop {
            if cancelled() {
                return Err("cancelled");
            }
            if now() >= self.expires || revoked() {
                return Err(DENIED);
            }
            let n = file.read(&mut buf).map_err(|_| "changed")?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > limits.max_file_bytes {
                return Err("limit");
            }
            tmp.write_all(&buf[..n]).map_err(storage)?;
        }
        let after = file.metadata().map_err(|_| "changed")?;
        if total != before.len()
            || total != after.len()
            || after.nlink() != 1
            || (before.ctime(), before.ctime_nsec()) != (after.ctime(), after.ctime_nsec())
        {
            return Err("changed");
        }
        Ok(tmp)
    }
}

impl Importer for Adapter {
    fn source_id(&self) -> &str {
        &self.id
    }
    fn import(
        &self,
        actor: &str,
        cell: &Cell,
        r: Request,
        cancelled: &dyn Fn() -> bool,
    ) -> Outcome<Value> {
        let name = &r.input.relative_path;
        if r.input.source_id != self.id
            || r.input.kind != "local_file"
            || r.request_id.is_empty()
            || r.request_id.len() > 96
            || !r
                .request_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
            || !valid_name(name)
        {
            return Err(DENIED);
        }
        let registry = GrantRegistry::open(&self.root).map_err(|_| DENIED)?;
        let load = || -> Outcome<Source> {
            let s: Source = serde_json::from_reader(File::open(&self.path).map_err(|_| DENIED)?)
                .map_err(|_| DENIED)?;
            if s.actor != actor || s.cell != r.cell {
                return Err(DENIED);
            }
            Ok(s)
        };
        let mut source = load()?;
        if source.once.as_ref().is_some_and(|f| f != name) {
            return Err(DENIED);
        }
        if cell.meta().map_err(|_| DENIED)?.get("cell_id") != Some(&source.cell_id) {
            return Err(DENIED);
        }
        let item = blake3::hash(format!("{}\0{name}", source.generation).as_bytes())
            .to_hex()
            .to_string();
        let replay = || -> Outcome<Option<Value>> {
            let saved = cell
                .local_receipt(actor, &r.request_id, &item)
                .map_err(|_| "conflict")?;
            match saved {
                Some((v, hash)) if verified(&self.root, &hash) => Ok(Some(v)),
                Some(_) => Err("original_missing"),
                None => Ok(None),
            }
        };
        let valid_source = |p: &Policy, source: &Source| {
            !cancelled() && permitted(p, source) && load().is_ok_and(|s| &s == source)
        };
        // Keep only one isolated reader in flight per archive. Revocation
        // does not acquire this lock, and can proceed during copy and parsing.
        let worker = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join(".import.lock"))
            .map_err(storage)?;
        worker.try_lock().map_err(|_| "busy")?;
        enum Start {
            Replay(Value),
            Copy(File),
        }
        let start = registry
            .with_stable_policy(|p| {
                if !valid_source(p, &source) {
                    return Err(DENIED);
                }
                let result = replay()?;
                if !valid_source(p, &source) {
                    return Err(DENIED);
                }
                match result {
                    Some(receipt) => Ok(Start::Replay(receipt)),
                    None if source.consumed => Err(DENIED),
                    None => {
                        let file = source.open(name)?;
                        if source.once.is_some() {
                            source.consumed = true;
                            let mut tmp =
                                tempfile::NamedTempFile::new_in(&self.root).map_err(storage)?;
                            serde_json::to_writer(&mut tmp, &source).map_err(|_| FAILED)?;
                            tmp.as_file().sync_all().map_err(storage)?;
                            tmp.persist(&self.path).map_err(|e| storage(e.error))?;
                        }
                        Ok(Start::Copy(file))
                    }
                }
            })
            .map_err(|_| DENIED)??;
        let valid = |p: &Policy| valid_source(p, &source);
        let file = match start {
            Start::Replay(receipt) => return Ok(receipt),
            Start::Copy(file) => file,
        };
        let mut limits = ReadLimits::default();
        limits.max_file_bytes = limits.max_file_bytes.min(20 * 1024 * 1024);
        let tmp = source.snapshot(file, &|| !self.path.exists(), &self.root, limits, cancelled)?;
        if cancelled() {
            return Err("cancelled");
        }
        if !valid(registry.policy().map_err(|_| DENIED)?.as_ref()) {
            return Err(DENIED);
        }
        let (hash, size) = blobs::hash_file(tmp.path()).map_err(|_| FAILED)?;
        let blob = blobs::BlobRef { hash, size };
        let notes = ingest::prepare_local_pdf(tmp.path(), name, &blob, limits)
            .map_err(|_| "reader_failed")?;
        let _reservation = ingest::reserve_blobs(&self.root).map_err(|_| FAILED)?;
        registry
            .with_stable_policy(|p| {
                if !valid(p) {
                    return Err(DENIED);
                }
                require_space(&self.root, blob.size)?;
                let path = blobs::blob_path(&self.root, &blob.hash);
                let fresh = !path.try_exists().map_err(storage)?;
                blobs::put_blob(&self.root, tmp.path()).map_err(|_| FAILED)?;
                if !verified(&self.root, &blob.hash) {
                    return Err("original_missing");
                }
                let input = LocalImport {
                    source: &self.id,
                    item: &item,
                    label: name,
                    request: &r.request_id,
                    cell: &r.cell,
                    hash: &blob.hash,
                    valid: &|| valid(p),
                };
                if cell.import_local(&notes, actor, &input).is_err() {
                    if fresh
                        && ingest::referenced_blobs_across_root(&self.root)
                            .is_ok_and(|refs| !refs.contains(&blob.hash))
                    {
                        let _ = fs::remove_file(path);
                    }
                    return Err(if valid(p) { FAILED } else { DENIED });
                }
                if !valid(p) {
                    return Err(DENIED);
                }
                replay()?.ok_or(FAILED)
            })
            .map_err(|_| DENIED)?
    }
}

/// Check source authorisation without opening a PDF, reserving a use or
/// accessing the external directory. File availability is checked at import.
pub(crate) fn availability(
    root: &Path,
    p: &Policy,
    actor: &str,
    cell: &Cell,
    name: &str,
    id: &str,
) -> Option<&'static str> {
    let file = config(root, id).ok()?;
    let meta = file.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 65536 {
        return None;
    }
    let s: Source = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    if s.actor != actor
        || s.cell != name
        || s.consumed
        || !permitted(p, &s)
        || cell.meta().ok()?.get("cell_id") != Some(&s.cell_id)
    {
        return Some("blocked");
    }
    Some(if s.once.is_some() {
        "pdfonce"
    } else {
        "importpdf"
    })
}
