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
    let mut builder = fs::DirBuilder::new();
    // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&dir)?;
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
    let mut key = fs::OpenOptions::new();
    key.write(true).create_new(true);
    // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        key.mode(0o600);
    }
    let mut out = key.open(&file)?;
    out.write_all(&secret)?;
    out.sync_all()?;
    if let Err(e) = key.open(index).and_then(|mut f| {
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
pub(crate) struct Presence {
    path: PathBuf,
    _lock: fs::File,
}
impl Drop for Presence {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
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
            source,
            version: env!("CARGO_PKG_VERSION").into(),
            started: time::OffsetDateTime::now_utc().unix_timestamp(),
            program_hash: program_hash(&std::env::current_exe().ok()?),
            instance: instance.clone(),
        };
        let tag = proof(&self.file, &launch)?;
        let path = directory(&self.root).join(format!("session-{instance}"));
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path).ok()?;
        file.try_lock().ok()?;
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
        if !matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock)) {
            continue;
        }
        // WINDOWS-SESSION: a held lock forbids the read; stage 2 moves the lock off the data.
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
