// SPDX-License-Identifier: Apache-2.0
//! Local credentials. Only the owner CLI issues them. A pathname in a
//! launcher is not a sandbox against processes with the owner's file access.
use anyhow::{Result, ensure};
use engramma_core::GrantRegistry;
use ring::rand::{SecureRandom, SystemRandom};
use std::fs;
use std::path::{Path, PathBuf};

fn directory(root: &Path) -> PathBuf {
    root.join(".agent-keys")
}

fn slot(root: &Path, label: &str) -> Result<PathBuf> {
    ensure!(
        engramma_core::grants::is_label(label),
        "invalid agent label"
    );
    Ok(directory(root).join(format!("{label}.id")))
}

fn binding(reg: &GrantRegistry, label: &str) -> Result<String> {
    let actor = format!("mcp:{label}");
    ensure!(
        reg.has_local_actor(&actor)
            .map_err(|e| anyhow::anyhow!("{e}"))?,
        "unknown local agent"
    );
    reg.set()
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .tool_of(&actor, u64::MAX)
        .map(|b| b.tool.clone())
        .ok_or_else(|| anyhow::anyhow!("unknown local agent"))
}

/// Path for a client configuration. No key is created by a preview.
pub fn path(root: &Path, label: &str) -> Option<PathBuf> {
    let index = slot(root, label).ok()?;
    let meta = index.symlink_metadata().ok()?;
    if !directory(root).symlink_metadata().ok()?.is_dir() || !meta.is_file() || meta.len() != 64 {
        return None;
    }
    let digest = fs::read_to_string(index).ok()?;
    engramma_core::blobs::is_valid_hash(&digest).then(|| directory(root).join(digest))
}

fn digest(id: &str, secret: &[u8]) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(b"engramma/local-agent/v1");
    hash.update(id.as_bytes());
    hash.update(secret);
    hash.finalize().to_hex().to_string()
}

/// A session pins the credential it started with, including across relinking.
#[derive(Clone)]
pub struct Session {
    root: PathBuf,
    label: String,
    file: PathBuf,
    id: String,
}

impl Session {
    /// Check the owner-provisioned key and the active local binding.
    pub fn authenticate(
        root: &Path,
        label: &str,
        file: &Path,
        reg: &GrantRegistry,
    ) -> Result<Self> {
        let session = Self {
            root: root.into(),
            label: label.into(),
            file: file.into(),
            id: binding(reg, label)?,
        };
        ensure!(session.valid(reg), "invalid agent credential");
        Ok(session)
    }

    pub(crate) fn valid(&self, reg: &GrantRegistry) -> bool {
        let Some(expected) = path(&self.root, &self.label) else {
            return false;
        };
        expected == self.file
            && expected
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() == 32)
            && fs::read(&expected)
                .is_ok_and(|bytes| expected == directory(&self.root).join(digest(&self.id, &bytes)))
            && binding(reg, &self.label).is_ok_and(|id| id == self.id)
    }
}

/// Issue a local key without granting any rights. Existing keys survive restarts.
pub fn issue(root: &Path, label: &str, reg: &GrantRegistry) -> Result<PathBuf> {
    use std::io::Write;
    let index = slot(root, label)?;
    let id = binding(reg, label)?;
    if let Some(file) = path(root, label) {
        Session::authenticate(root, label, &file, reg)?;
        return Ok(file);
    }
    let dir = directory(root);
    // private from birth where it is missing; what is there is not touched
    engramma_core::private::create_dir_all(&dir)?;
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "invalid credential directory"
    );
    let mut secret = [0u8; 32];
    SystemRandom::new()
        .fill(&mut secret)
        .map_err(|_| anyhow::anyhow!("random source unavailable"))?;
    let hash = digest(&id, &secret);
    let file = dir.join(&hash);
    // the key and its index are born private: nobody else is named in them
    let mut out = engramma_core::private::create_new(&file)?;
    out.write_all(&secret)?;
    out.sync_all()?;
    if let Err(e) = engramma_core::private::create_new(&index).and_then(|mut f| {
        f.write_all(hash.as_bytes())?;
        f.sync_all()
    }) {
        let _ = fs::remove_file(&file);
        return Err(e.into());
    }
    Ok(file)
}

/// Invalidate old launchers and live sessions.
pub fn revoke(root: &Path, label: &str) -> Result<()> {
    let index = slot(root, label)?;
    if !directory(root).try_exists()? {
        return Ok(());
    }
    ensure!(
        directory(root).symlink_metadata()?.is_dir(),
        "invalid credential directory"
    );
    let file = path(root, label);
    match fs::remove_file(index) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    if let Some(p) = file {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

/// Only launch parameters needed to compare a local server with a saved entry.
/// No argv, environment, key path, document names or messages.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Launch {
    pub tool: String,
    pub label: String,
    pub cells: Vec<String>,
    pub write: Vec<String>,
    pub direct: bool,
    /// Whether it also serves the cells given while it runs. Absent when it
    /// does not: the record of such a session is the one of before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_grants: bool,
    pub source: Option<String>,
    pub version: String,
    pub started: i64,
    pub instance: String,
    program_hash: String,
}

fn program_hash(path: &Path) -> String {
    blake3::hash(path.as_os_str().as_encoded_bytes())
        .to_hex()
        .to_string()
}

impl Launch {
    pub fn same_program(&self, path: &Path) -> bool {
        path.is_absolute() && self.program_hash == program_hash(path)
    }
}

/// A lock lives exactly as long as the authenticated stdio transport.
/// A copied or abandoned record cannot establish presence.
///
/// On Unix the lock is on the whole file, and advisory: the record stays
/// readable while it is held. On Windows a lock is mandatory — nobody
/// reads what is held — so there it is on ONE byte past the data
/// ([`session_lock`]). The record is the same on both.
pub(crate) struct Presence {
    path: PathBuf,
    _lock: fs::File,
}
impl Drop for Presence {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Where Windows keeps the presence of a session. There a lock is
/// mandatory: a whole file held could be read by nobody, and `observed`
/// saw no session at all. The lock is on one byte past the data — as SQLite
/// keeps its locks off the bytes it reads — so that the record stays
/// readable while it is held. Unix keeps its advisory lock on the whole
/// file, and the record is the same on both: the versions live side by
/// side.
#[cfg(windows)]
mod session_lock {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle as _;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, ERROR_LOCK_VIOLATION, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx, UnlockFileEx,
    };
    use windows_sys::Win32::System::IO::{OVERLAPPED, OVERLAPPED_0, OVERLAPPED_0_0};

    /// The byte: past any data the record holds.
    const PAST: u64 = 1 << 62;

    /// The operation, at that byte.
    fn at() -> OVERLAPPED {
        OVERLAPPED {
            Internal: 0,
            InternalHigh: 0,
            Anonymous: OVERLAPPED_0 {
                Anonymous: OVERLAPPED_0_0 {
                    Offset: PAST as u32,
                    OffsetHigh: (PAST >> 32) as u32,
                },
            },
            hEvent: ptr::null_mut(),
        }
    }

    /// The handle of the file, as the system names it.
    fn handle(file: &File) -> HANDLE {
        file.as_raw_handle()
    }

    /// Lock the byte, for this handle alone or shared: taken, or the
    /// system's refusal.
    fn lock(file: &File, alone: bool) -> io::Result<()> {
        let alone = if alone { LOCKFILE_EXCLUSIVE_LOCK } else { 0 };
        let mut at = at();
        // SAFETY: the handle is the file's, open; the byte is past the
        // data. std opens no overlapped handle, so the call answers at
        // once — and fails at once when the byte is taken, as asked.
        if unsafe {
            LockFileEx(
                handle(file),
                alone | LOCKFILE_FAIL_IMMEDIATELY,
                0,
                1,
                0,
                &mut at,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// "Somebody holds it": a lock violation — and the pending answer an
    /// overlapped handle would give, which says the same. Anything else is
    /// a real error, and proves no presence.
    fn busy(why: &io::Error) -> bool {
        why.raw_os_error()
            .and_then(|code| u32::try_from(code).ok())
            .is_some_and(|code| code == ERROR_LOCK_VIOLATION || code == ERROR_IO_PENDING)
    }

    /// Take the byte for as long as the file is open — and its duplicates:
    /// to the system they are the same file.
    pub(super) fn take(file: &File) -> io::Result<()> {
        lock(file, true)
    }

    /// Is the byte held by somebody else? When nobody holds it, it is
    /// taken and given back at once — shared, as on Unix: two who look at
    /// the same moment must not take each other for the session.
    pub(super) fn held(file: &File) -> bool {
        let mut at = at();
        let Err(why) = lock(file, false) else {
            // SAFETY: the byte was just locked through this very handle,
            // and is unlocked through the same one.
            unsafe { UnlockFileEx(handle(file), 0, 1, 0, &mut at) };
            return false;
        };
        busy(&why)
    }
}

fn proof(file: &Path, launch: &Launch) -> Option<String> {
    let key: [u8; 32] = fs::read(file).ok()?.try_into().ok()?;
    let mut mac = blake3::Hasher::new_keyed(&key);
    mac.update(b"engramma/local-presence/v1");
    mac.update(&serde_json::to_vec(launch).ok()?);
    Some(mac.finalize().to_hex().to_string())
}

impl Session {
    pub(crate) fn announce(
        &self,
        cells: Vec<String>,
        write: &[String],
        direct: bool,
        follow_grants: bool,
        source: Option<String>,
    ) -> Option<Presence> {
        use std::io::Write;
        let mut random = [0u8; 16];
        SystemRandom::new().fill(&mut random).ok()?;
        let instance = ulid::Ulid::from_bytes(random).to_string();
        let launch = Launch {
            tool: self.id.clone(),
            label: self.label.clone(),
            cells,
            write: write.to_vec(),
            direct,
            follow_grants,
            source,
            version: env!("CARGO_PKG_VERSION").into(),
            started: time::OffsetDateTime::now_utc().unix_timestamp(),
            program_hash: program_hash(&std::env::current_exe().ok()?),
            instance: instance.clone(),
        };
        let tag = proof(&self.file, &launch)?;
        let path = directory(&self.root).join(format!("session-{instance}"));
        // the record is born private, on every system
        let mut file = engramma_core::private::create_new(&path).ok()?;
        // the presence IS this lock, held until the transport ends: on Unix
        // the whole file, on Windows the one byte past the data
        #[cfg(unix)]
        file.try_lock().ok()?;
        #[cfg(windows)]
        session_lock::take(&file).ok()?;
        let guard = Presence {
            path,
            _lock: file.try_clone().ok()?,
        };
        file.write_all(&serde_json::to_vec(&(launch, tag)).ok()?)
            .ok()?;
        Some(guard)
    }
}

/// Verify both the held lock and the current credential. Unverified rows
/// must never be treated as evidence of available rights.
pub fn observed(root: &Path, reg: &GrantRegistry) -> Vec<(Launch, bool)> {
    use std::io::Read;
    let dir = directory(root);
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return vec![];
    }
    let mut rows = Vec::new();
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = item.file_name();
        let Some(instance) = name.to_str().and_then(|n| n.strip_prefix("session-")) else {
            continue;
        };
        if ulid::Ulid::from_string(instance).is_err()
            || !item.file_type().is_ok_and(|t| t.is_file())
        {
            continue;
        }
        let Ok(file) = fs::File::open(item.path()) else {
            continue;
        };
        // the session is there only while SOMEBODY HOLDS the lock on its
        // record: a lock this process can take is nobody's; a real error is
        // nobody's too — it proves no presence. On Unix the lock is on the
        // whole file, on Windows on the byte past the data (see
        // `session_lock`), so the record below is readable on both
        #[cfg(unix)]
        let held = matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock));
        #[cfg(windows)]
        let held = session_lock::held(&file);
        if !held {
            continue;
        }
        let Ok((launch, tag)) = serde_json::from_reader::<_, (Launch, String)>((&file).take(65536))
        else {
            continue;
        };
        if launch.instance != instance {
            continue;
        }
        let valid = path(root, &launch.label)
            .and_then(|key| Session::authenticate(root, &launch.label, &key, reg).ok())
            .is_some_and(|s| s.id == launch.tool && proof(&s.file, &launch).as_ref() == Some(&tag));
        rows.push((launch, valid));
    }
    rows.sort_by(|a, b| a.0.instance.cmp(&b.0.instance));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Set only for the child `a_session_holder` runs: the root, the label
    /// and the key of the session it announces. Without the root the
    /// helper does nothing.
    const ROOT: &str = "ENGRAMMA_MCP_TEST_SESSION_ROOT";
    const LABEL: &str = "ENGRAMMA_MCP_TEST_SESSION_LABEL";
    const KEY: &str = "ENGRAMMA_MCP_TEST_SESSION_KEY";
    /// How long an orphaned helper holds its session before giving up.
    const PATIENCE: std::time::Duration = std::time::Duration::from_secs(120);
    /// What the helper says once its session is announced.
    const SAID: &str = "SESSION HELD ";

    /// The helper, in the child: it announces a session on [`ROOT`] and
    /// keeps it until it is killed.
    #[test]
    fn a_session_holder() {
        let Some(root) = std::env::var_os(ROOT) else {
            return;
        };
        let root = PathBuf::from(root);
        let label = std::env::var(LABEL).expect(/* set */ "the label");
        let key = PathBuf::from(std::env::var_os(KEY).expect(/* set */ "the key"));
        let registry = GrantRegistry::open(&root).expect(/* t */ "the registry");
        let session =
            Session::authenticate(&root, &label, &key, &registry).expect(/* t */ "the key");
        let _presence = session
            .announce(vec![], &[], false, false, None)
            .expect(/* t */ "announced");
        println!("{SAID}");
        std::thread::sleep(PATIENCE);
    }

    /// v0.8.0-beta.8: `observed` sees a session that ANOTHER process holds,
    /// and stops seeing it when that process dies — the lock is the
    /// system's, nobody has to release it. On Windows it used to see
    /// nobody: the lock was on the whole file, and a lock there forbids
    /// the read.
    ///
    /// The other process is a child of this test binary, as
    /// `engramma-sync`'s `a_lock_taker` is: the child runs the helper
    /// alone, told by the environment what to announce.
    #[test]
    fn a_session_another_process_holds_is_seen_until_that_process_dies() {
        use std::io::BufRead as _;

        // the child runs the helper alone, never this case again
        if std::env::var_os(ROOT).is_some() {
            return;
        }
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder");
        let root = dir.path();
        let grants = crate::grants::Grants::open(root).expect(/* t */ "the grants");
        let label = "probe";
        {
            let mut registry = grants.registry.lock().expect(/* t */ "the registry");
            crate::grants::link_stdio_tool(
                &mut registry,
                grants.signer.as_ref(),
                label,
                &[],
                &[],
                "the test of the presence",
                "the test of the presence",
            )
            .expect(/* t */ "the tool");
        }
        let key = issue(
            root,
            label,
            &grants.registry.lock().expect(/* t */ "the registry"),
        )
        .expect(/* t */ "the key");
        // a registry of its own, as the CLI has beside the server's
        let registry = GrantRegistry::open(root).expect(/* t */ "the registry");
        assert!(
            observed(root, &registry).is_empty(),
            "nobody holds a session yet"
        );

        let mut child =
            std::process::Command::new(std::env::current_exe().expect(/* t */ "this binary"))
                .args([
                    "--exact",
                    "credential::tests::a_session_holder",
                    "--nocapture",
                ])
                .env(ROOT, root)
                .env(LABEL, label)
                .env(KEY, &key)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect(/* t */ "the child");
        let out = child.stdout.take().expect(/* piped */ "stdout");
        // the helper's word ends the reading: after it the holder is left
        // alone
        let announced = std::io::BufReader::new(out)
            .lines()
            .take_while(std::result::Result::is_ok)
            .any(|line| line.expect(/* taken */ "a line").contains(SAID));
        assert!(
            announced,
            "the child said nothing: its session was not announced"
        );

        let seen = observed(root, &registry);
        assert_eq!(seen.len(), 1, "the session the child holds");
        assert_eq!(seen[0].0.label, label, "and it is the child's");
        assert!(seen[0].1, "and it is valid");

        child.kill().expect(/* t */ "the kill");
        child.wait().expect(/* t */ "the child's end");
        // the record is still there — a killed process drops nothing: what
        // ended is the lock, and that alone is the presence
        let records = std::fs::read_dir(directory(root))
            .expect(/* t */ "the folder")
            .filter_map(std::result::Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.starts_with("session-"))
            })
            .count();
        assert_eq!(
            records, 1,
            "the record of the killed session is still there"
        );
        assert!(
            observed(root, &registry).is_empty(),
            "the lock went with the process that held it"
        );
    }
}
