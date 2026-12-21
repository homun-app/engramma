// SPDX-License-Identifier: Apache-2.0
//! Local owner commands and the stdio document adapter. The MCP client supplies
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
use engramma_mcp::local::{FolderLink, Importer, Request, item_key};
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
        /// Include Word, Excel, PowerPoint, HTML, TXT, Markdown and CSV. Requires the importdocs profile.
        #[arg(long)]
        all_formats: bool,
        /// Preapprove indexing of new external documents from this folder by this tool.
        /// Required. The assistant itself cannot confirm or edit any note.
        #[arg(long, required = true)]
        approve_indexing: bool,
        /// Allow a single attempt on this direct file. A saved receipt remains readable.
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

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Source {
    #[serde(default)]
    all_formats: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    projects: engramma_mcp::local::ProjectLinks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    assistant_name: Option<String>,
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
            all_formats,
            approve_indexing,
        } => {
            let path = config(root, id)?;
            if actor == "user"
                || !grants::is_label(actor)
                || *ttl == Some(0)
                || once.as_ref().is_some_and(|f| !valid_name(f, *all_formats))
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
                        all_formats: *all_formats,
                        projects: Default::default(),
                        assistant_name: None,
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
    engramma_mcp::run_local(
        root.clone(),
        cells,
        &[],
        actor,
        key,
        engramma_mcp::LocalOptions {
            importer: Some(Arc::new(adapter)),
            folder_lookup: Some(folder_lookup(root)),
            ..Default::default()
        },
    )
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
fn valid_name(name: &str, all_formats: bool) -> bool {
    !name.starts_with('.')
        && name.len() <= 255
        && name.trim() == name
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && engramma_docs::file_mime(Path::new(name))
            .is_some_and(|m| all_formats || m == engramma_docs::MIME_PDF)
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
        && (!s.all_formats
            || policy
                .judge_cached(&s.actor, &s.cell, grants::Action::Importadocumenti, t)
                .is_ok_and(|v| v.permits()))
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
        self.ingest(actor, cell, r, cancelled, None)
    }
}

impl Adapter {
    // The local owner never writes under an assistant's name. Pin the exact
    // grant across a batch, including the gaps between consecutive files.
    fn ingest(
        &self,
        actor: &str,
        cell: &Cell,
        r: Request,
        cancelled: &dyn Fn() -> bool,
        owner: Option<(&Source, bool)>,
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
        {
            return Err(DENIED);
        }
        let registry = GrantRegistry::open(&self.root).map_err(|_| DENIED)?;
        let load = || -> Outcome<Source> {
            if let Some((source, false)) = owner {
                return Ok(source.clone());
            }
            let s: Source = serde_json::from_reader(File::open(&self.path).map_err(|_| DENIED)?)
                .map_err(|_| DENIED)?;
            if owner.map_or_else(|| s.actor != actor, |(expected, _)| expected != &s)
                || s.cell != r.cell
            {
                return Err(DENIED);
            }
            Ok(s)
        };
        let mut source = load()?;
        if !valid_name(name, source.all_formats) || source.once.as_ref().is_some_and(|f| f != name)
        {
            return Err(DENIED);
        }
        if cell.meta().map_err(|_| DENIED)?.get("cell_id") != Some(&source.cell_id) {
            return Err(DENIED);
        }
        let item = item_key(&source.generation, name);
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
            !cancelled()
                && (owner.is_some() || permitted(p, source))
                && load().is_ok_and(|s| &s == source)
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
        let tmp = source.snapshot(
            file,
            &|| !matches!(owner, Some((_, false))) && !self.path.exists(),
            &self.root,
            limits,
            cancelled,
        )?;
        if cancelled() {
            return Err("cancelled");
        }
        if !valid(registry.policy().map_err(|_| DENIED)?.as_ref()) {
            return Err(DENIED);
        }
        let (hash, size) = blobs::hash_file(tmp.path()).map_err(|_| FAILED)?;
        let blob = blobs::BlobRef { hash, size };
        let notes = ingest::prepare_local_document(tmp.path(), name, &blob, limits)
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
                    folder: source
                        .directory
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(""),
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

/// Check source authorisation without opening a file, reserving a use or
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
    Some(if s.all_formats {
        if s.once.is_some() {
            "doconce"
        } else {
            "importdocs"
        }
    } else if s.once.is_some() {
        "pdfonce"
    } else {
        "importpdf"
    })
}

use crate::folders::{FolderBody, FolderLinkOut, FolderOut};

// Only an explicit, short display name can leave the device via MCP.
// Never fall back to the directory, even for existing or malformed records.
fn assistant_name(value: &str) -> Outcome<Option<String>> {
    let name = value.trim();
    if name.is_empty() {
        return Ok(None);
    }
    if name.chars().count() > 64
        || !name.chars().any(char::is_alphanumeric)
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_&'’()".contains(c))
    {
        return Err("invalid_assistant_name");
    }
    Ok(Some(name.to_owned()))
}

// Use the very same eligibility check as Documents. No folder path or
// source identifier crosses the MCP output boundary.
pub fn folder_lookup(root: PathBuf) -> engramma_mcp::FolderLookup {
    Arc::new(move |cell_id, id| match load_folder(&root, id, cell_id) {
        Ok(s) => FolderLink::Linked(
            s.generation,
            s.assistant_name
                .as_deref()
                .and_then(|n| assistant_name(n).ok().flatten()),
            s.projects,
        ),
        Err(DENIED) => FolderLink::Unlinked,
        Err(_) => FolderLink::Unknown,
    })
}

fn load_folder(root: &Path, id: &str, cell_id: &str) -> Outcome<Source> {
    let path = config(root, id).map_err(|_| DENIED)?;
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => (),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(DENIED),
        _ => return Err(FAILED),
    }
    let s: Source =
        serde_json::from_reader(File::open(path).map_err(storage)?).map_err(|_| FAILED)?;
    if s.cell_id != cell_id
        || s.once.is_some()
        || !s.approve_indexing
        || s.expires != u64::MAX
        || s.consumed
    {
        return Err(DENIED);
    }
    Ok(s)
}
pub(crate) fn links(
    root: &Path,
    cell: &Cell,
    memory: Option<&Cell>,
) -> Outcome<Vec<FolderLinkOut>> {
    let identity = memory.and_then(|m| m.meta().ok()?.remove("cell_id"));
    let meta = cell.meta().map_err(|_| FAILED)?;
    let cell_id = meta.get("cell_id").ok_or(FAILED)?;
    let mut links = vec![];
    for entry in fs::read_dir(root).map_err(storage)? {
        let name = entry.map_err(storage)?.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|n| n.strip_prefix("local-source-"))
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        if let Ok(s) = load_folder(root, id, cell_id) {
            links.push(FolderLinkOut {
                all_formats: s.all_formats,
                project_ids: identity
                    .as_ref()
                    .and_then(|id| s.projects.get(id))
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect(),
                assistant_name: s.assistant_name,
                source: id.into(),
                directory: s.directory.display().to_string(),
                actor: s.actor,
                generation: s.generation,
            });
        }
    }
    links.sort_by(|a, b| a.directory.cmp(&b.directory));
    Ok(links)
}

pub(crate) fn folder(
    root: &Path,
    cell: &Cell,
    name: &str,
    body: FolderBody,
    memory: &Cell,
) -> Outcome<FolderOut> {
    let mut out = FolderOut::default();
    let cell_id = cell
        .meta()
        .map_err(|_| FAILED)?
        .remove("cell_id")
        .ok_or(FAILED)?;
    let registry = GrantRegistry::open(root).map_err(|_| FAILED)?;
    let action = body.action.as_str();
    #[cfg(target_os = "macos")]
    if action == "choose" {
        // Fixed script, no user-controlled interpolation. A selection does
        // not persist permission or import anything until the explicit submit.
        let chosen = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", "POSIX path of (choose folder)"])
            .output()
            .map_err(storage)?;
        if chosen.status.success() {
            out.selected = String::from_utf8(chosen.stdout)
                .map_err(|_| DENIED)?
                .trim_end_matches(['\n', '/'])
                .to_owned();
        }
        return Ok(out);
    }
    let existing = matches!(action, "refresh" | "revoke" | "name" | "attach" | "detach");
    let id = if existing {
        body.source.ok_or(DENIED)?
    } else {
        engramma_core::id::new_ulid()
            .map_err(|_| FAILED)?
            .to_string()
            .to_ascii_lowercase()
    };
    let path = config(root, &id).map_err(|_| DENIED)?;
    let mut s = if existing {
        let s = load_folder(root, &id, &cell_id)?;
        if s.cell != name || body.preview.as_ref() != Some(&s.generation) {
            return Err(DENIED);
        }
        if matches!(action, "name" | "attach" | "detach") {
            let mut updated = s.clone();
            if action == "name" {
                updated.assistant_name =
                    assistant_name(body.assistant_name.as_deref().ok_or(DENIED)?)?;
            } else {
                if memory.kind().map_err(|_| FAILED)? != engramma_core::CellKind::Memory {
                    return Err(DENIED);
                }
                let identity = memory
                    .meta()
                    .map_err(|_| FAILED)?
                    .remove("cell_id")
                    .ok_or(DENIED)?;
                let id = ulid::Ulid::from_string(body.project_id.as_deref().ok_or(DENIED)?)
                    .map_err(|_| DENIED)?;
                if action == "attach" {
                    let note = memory.get(&id).map_err(|_| DENIED)?;
                    if note.status != engramma_core::format::Status::Active
                        || note.note_type != engramma_core::format::NoteType::Project
                    {
                        return Err(DENIED);
                    }
                    updated
                        .projects
                        .entry(identity)
                        .or_default()
                        .insert(id.to_string());
                } else if let Some(ids) = updated.projects.get_mut(&identity) {
                    ids.remove(&id.to_string());
                    if ids.is_empty() {
                        updated.projects.remove(&identity);
                    }
                }
            }
            registry
                .with_stable_policy(|_| {
                    let current = load_folder(root, &id, &cell_id)?;
                    if current != s {
                        return Err(DENIED);
                    }
                    let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(storage)?;
                    serde_json::to_writer(&mut tmp, &updated).map_err(|_| FAILED)?;
                    tmp.as_file().sync_all().map_err(storage)?;
                    tmp.persist(&path).map_err(|e| storage(e.error))?;
                    Ok(())
                })
                .map_err(|_| FAILED)??;
            return Ok(out);
        }
        if action == "revoke" {
            registry
                .with_stable_policy(|_| {
                    if load_folder(root, &id, &cell_id)? != s {
                        return Err(DENIED);
                    }
                    fs::remove_file(&path).map_err(storage)
                })
                .map_err(|_| FAILED)??;
            return Ok(out);
        }
        s
    } else {
        if !matches!(action, "preview" | "once" | "link") {
            return Err(DENIED);
        }
        let directory = PathBuf::from(body.directory.ok_or(DENIED)?);
        if !directory.is_absolute()
            || directory
                .symlink_metadata()
                .map_err(|_| DENIED)?
                .is_symlink()
        {
            return Err(DENIED);
        }
        let directory = directory.canonicalize().map_err(|_| DENIED)?;
        let base = root.canonicalize().map_err(storage)?;
        if directory.starts_with(&base) || base.starts_with(&directory) {
            return Err(DENIED);
        }
        let m = directory.metadata().map_err(|_| DENIED)?;
        if !m.is_dir() {
            return Err(DENIED);
        }
        Source {
            all_formats: body.all_formats,
            projects: Default::default(),
            assistant_name: if action == "link" {
                assistant_name(body.assistant_name.as_deref().unwrap_or_default())?
            } else {
                None
            },
            actor: "user@app".into(),
            tool: String::new(),
            cell: name.into(),
            cell_id,
            directory,
            dev: m.dev(),
            ino: m.ino(),
            expires: u64::MAX,
            once: None,
            consumed: false,
            disconnect: None,
            generation: id.clone(),
            approve_indexing: true,
        }
    };
    let check = || -> Outcome<()> {
        let m = s.directory.symlink_metadata().map_err(|_| DENIED)?;
        if !m.is_dir() || (m.dev(), m.ino()) != (s.dev, s.ino) {
            return Err("changed");
        }
        Ok(())
    };
    check()?;
    for entry in fs::read_dir(&s.directory).map_err(|_| DENIED)? {
        let entry = entry.map_err(storage)?;
        if let Ok(file) = entry.file_name().into_string()
            && valid_name(&file, s.all_formats)
            && entry.file_type().map_err(storage)?.is_file()
            && entry
                .metadata()
                .is_ok_and(|m| m.nlink() == 1 && m.dev() == s.dev && m.len() <= 20 * 1024 * 1024)
        {
            out.files.push(file);
            if out.files.len() > 1000 {
                return Err("too_many_files");
            }
        } else {
            out.skipped += 1
        }
    }
    check()?;
    out.files.sort();
    let identity = serde_json::to_vec(&(
        &s.cell_id,
        &s.directory,
        s.dev,
        s.ino,
        s.all_formats,
        &out.files,
    ))
    .map_err(|_| FAILED)?;
    out.preview = blake3::hash(&identity).to_hex().to_string();
    if action == "preview" {
        return Ok(out);
    }
    if !existing && body.preview.as_ref() != Some(&out.preview) {
        return Err("changed");
    }
    if action == "link" {
        registry
            .with_stable_policy(|p| {
                if let Some(actor) = body.actor.filter(|a| !a.is_empty()) {
                    if !grants::is_label(&actor) || actor == "user" {
                        return Err(DENIED);
                    }
                    s.actor = format!("mcp:{actor}");
                    s.tool = p.set().tool_of(&s.actor, now()).ok_or(DENIED)?.tool.clone();
                    s.disconnect = disconnect_id(p, &s.tool);
                    if !permitted(p, &s) {
                        return Err(DENIED);
                    }
                }
                if links(root, cell, None)?
                    .iter()
                    .any(|l| Path::new(&l.directory) == s.directory)
                {
                    return Err("already_linked");
                }
                let mut tmp = tempfile::NamedTempFile::new_in(root).map_err(storage)?;
                serde_json::to_writer(&mut tmp, &s).map_err(|_| FAILED)?;
                tmp.as_file().sync_all().map_err(storage)?;
                tmp.persist_noclobber(&path).map_err(|_| FAILED)?;
                Ok(())
            })
            .map_err(|_| FAILED)??;
    }
    if existing {
        for v in cell.local_versions().map_err(|_| FAILED)? {
            if v.latest && v.source == id && out.files.binary_search(&v.label).is_err() {
                out.missing.push(v.label)
            }
        }
    }
    let adapter = Adapter {
        root: root.into(),
        path,
        id: id.clone(),
    };
    for file in &out.files {
        let request = Request {
            cell: name.into(),
            request_id: engramma_core::id::new_ulid()
                .map_err(|_| FAILED)?
                .to_string(),
            input: engramma_mcp::local::Input {
                kind: "local_file".into(),
                source_id: id.clone(),
                relative_path: file.clone(),
            },
        };
        match adapter.ingest(
            "user@app",
            cell,
            request,
            &|| false,
            Some((&s, action != "once")),
        ) {
            Ok(v) => match v["status"].as_str() {
                Some("stored") => out.stored += 1,
                Some("origin_added") => out.linked += 1,
                _ => out.unchanged += 1,
            },
            Err(e) => {
                out.errors.push(format!("{file} · {e}"));
                if action != "once" && !adapter.path.exists() {
                    break;
                }
            }
        }
    }
    Ok(out)
}
