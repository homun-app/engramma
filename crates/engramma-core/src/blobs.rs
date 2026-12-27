// SPDX-License-Identifier: Apache-2.0

//! Content-addressed storage for original document files (DESIGN § 3).
//!
//! Originals live under `<root>/blobs/<blake3-hex>` as immutable, read-only
//! files (`0400` on Unix). Two documents cells pointing to the same original
//! share one copy on disk; `put_blob` writes through a temporary file in the
//! same directory, `fsync`s it, marks it read-only, and atomically persists it
//! without clobbering an existing copy.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Buffer size for streaming file reads and writes (64 KiB).
const IO_BUF_LEN: usize = 64 * 1024;

/// A stored original blob, identified by its blake3 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobRef {
    /// Lowercase 64-character hexadecimal blake3 digest of the file bytes.
    pub hash: String,
    /// Size of the file in bytes.
    pub size: u64,
}

/// Errors returned by the blob store.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum BlobError {
    /// Underlying filesystem failure.
    #[error("blob io error: {0}")]
    Io(#[from] io::Error),
    /// A hash string is not a 64-character lowercase hexadecimal digest.
    #[error("invalid blob hash `{0}` (expected 64 lowercase hex characters)")]
    InvalidHash(String),
}

/// Return `<root>/blobs/<hash>`.
#[must_use]
pub fn blob_path(root: &Path, hash: &str) -> PathBuf {
    root.join("blobs").join(hash)
}

/// Whether `hash` is a valid 64-character lowercase hexadecimal blake3 digest.
#[must_use]
pub fn is_valid_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Stream `path` to compute its blake3 lowercase hex digest and byte length.
///
/// # Errors
/// [`BlobError::Io`] if `path` cannot be opened or read.
pub fn hash_file(path: &Path) -> Result<(String, u64), BlobError> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0_u8; IO_BUF_LEN];
    let mut size: u64 = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size = size.saturating_add(n as u64);
    }
    Ok((hasher.finalize().to_hex().to_string(), size))
}

/// Store the bytes at `bytes_from` under `<root>/blobs/<blake3>` atomically
/// and mark the resulting file read-only.
///
/// If a blob with the same blake3 hash already exists on disk, it is left
/// untouched and its [`BlobRef`] is returned without rewriting.
///
/// # Errors
/// [`BlobError::Io`] on any read, create, sync, chmod, or rename failure.
pub fn put_blob(root: &Path, bytes_from: &Path) -> Result<BlobRef, BlobError> {
    let (initial_hash, initial_size) = hash_file(bytes_from)?;
    let initial_dest = blob_path(root, &initial_hash);
    if fs::metadata(&initial_dest).is_ok() {
        return Ok(BlobRef {
            hash: initial_hash,
            size: initial_size,
        });
    }

    // the root is the owner's folder first — the originals are the memory
    // too; `blobs` inherits
    crate::private::prepare_root(root)?;
    let blobs_dir = root.join("blobs");
    fs::create_dir_all(&blobs_dir)?;

    let mut tmp = tempfile::NamedTempFile::new_in(&blobs_dir)?;
    let mut src = File::open(bytes_from)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0_u8; IO_BUF_LEN];
    let mut size: u64 = 0;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        tmp.as_file_mut().write_all(&buf[..n])?;
        hasher.update(&buf[..n]);
        size = size.saturating_add(n as u64);
    }
    let hash = hasher.finalize().to_hex().to_string();
    let dest = blob_path(root, &hash);

    // If the source changed between the fast-path hash and the copy and the
    // resulting hash is already stored, drop the temp file without clobbering.
    if hash != initial_hash && fs::metadata(&dest).is_ok() {
        return Ok(BlobRef { hash, size });
    }

    tmp.as_file().sync_all()?;
    set_blob_readonly(tmp.as_file())?;

    match tmp.persist_noclobber(&dest) {
        Ok(kept) => {
            keep_readonly(&kept)?;
            sync_dir(&blobs_dir);
            Ok(BlobRef { hash, size })
        }
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
            // Another writer persisted the same content concurrently: keep it.
            Ok(BlobRef { hash, size })
        }
        Err(e)
            if matches!(
                e.error.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
            ) =>
        {
            // Fallback for filesystems where hard-link / RENAME_NOREPLACE is
            // unsupported (e.g. some FUSE/WSL mounts): only rename if absent.
            if fs::metadata(&dest).is_ok() {
                return Ok(BlobRef { hash, size });
            }
            let kept = e
                .file
                .persist(&dest)
                .map_err(|pe| BlobError::Io(pe.error))?;
            keep_readonly(&kept)?;
            sync_dir(&blobs_dir);
            Ok(BlobRef { hash, size })
        }
        Err(e) => Err(BlobError::Io(e.error)),
    }
}

/// Remove every blob file in `<root>/blobs/` whose hash is not in `referenced`.
///
/// Only regular files whose name is a valid 64-character lowercase hex digest
/// are considered; temporary files (`.tmp*`) and subdirectories are left alone.
/// Returns the sorted list of removed blob hashes.
///
/// # Errors
/// [`BlobError::Io`] if `<root>/blobs/` cannot be listed or a blob cannot be
/// removed.
pub fn collect_unreferenced(
    root: &Path,
    referenced: &HashSet<String>,
) -> Result<Vec<String>, BlobError> {
    let blobs_dir = root.join("blobs");
    let entries = match fs::read_dir(&blobs_dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(BlobError::Io(e)),
    };

    let mut removed = Vec::new();
    for entry in entries {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !is_valid_hash(&name) || referenced.contains(&name) {
            continue;
        }
        let path = entry.path();
        if let Err(e) = fs::remove_file(&path) {
            if e.kind() == io::ErrorKind::PermissionDenied {
                // On platforms where unlink respects the file's read-only bit,
                // clear it and retry once.
                clear_readonly(&path);
                fs::remove_file(&path)?;
            } else {
                return Err(BlobError::Io(e));
            }
        }
        removed.push(name);
    }
    removed.sort();
    Ok(removed)
}

/// Extract the blob hash referenced by a note's `frontmatter_json`, if any.
///
/// Recognises `x-blob` stored either as a mapping containing `"hash": "<hex>"`
/// or as a plain string `"<hex>"`. Returns `Ok(None)` when no `x-blob` entry is
/// present (or when it is `null`), and `Err(reason)` if `x-blob` is present
/// with an unexpected shape.
pub(crate) fn blob_hash_from_frontmatter(frontmatter_json: &str) -> Result<Option<String>, String> {
    let root: serde_json::Value = serde_json::from_str(frontmatter_json)
        .map_err(|e| format!("unreadable frontmatter_json: {e}"))?;
    let Some(pairs) = root.get("x").and_then(serde_json::Value::as_array) else {
        return Ok(None);
    };
    for pair in pairs {
        let Some(arr) = pair.as_array() else {
            continue;
        };
        if arr.len() != 2 || arr[0].as_str() != Some("x-blob") {
            continue;
        }
        return match &arr[1] {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::String(s) => Ok(Some(s.clone())),
            serde_json::Value::Object(map) => {
                match map.get("hash").and_then(serde_json::Value::as_str) {
                    Some(h) => Ok(Some(h.to_string())),
                    None => Err("malformed `x-blob` extension (missing string `hash`)".to_string()),
                }
            }
            _ => Err("malformed `x-blob` extension (expected object or string)".to_string()),
        };
    }
    Ok(None)
}

fn set_blob_readonly(file: &File) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Private and immutable: owner read-only (0400).
        file.set_permissions(fs::Permissions::from_mode(0o400))
    }
    #[cfg(not(unix))]
    {
        let mut perms = file.metadata()?.permissions();
        perms.set_readonly(true);
        file.set_permissions(perms)
    }
}

/// On Windows `tempfile` clears every attribute of a file as it gives it
/// its name, the read-only one too: it is set again. On Unix the mode
/// travels with the file, and nothing is done.
fn keep_readonly(kept: &File) -> io::Result<()> {
    if cfg!(windows) {
        set_blob_readonly(kept)?;
    }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_readonly(false);
        let _ = fs::set_permissions(path, perms);
    }
}

fn sync_dir(dir: &Path) {
    let _ = File::open(dir).and_then(|d| d.sync_all());
}
