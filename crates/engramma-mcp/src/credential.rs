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
