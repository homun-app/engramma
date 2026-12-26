// SPDX-License-Identifier: Apache-2.0
//! Interactive v1 upgrade for a stopped, single-machine archive.
//! Never leave a window in which a client could recreate a missing root.
use super::{Cli, CliError, Path, fs, migration};
use std::io::{IsTerminal, Write};

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) fn exchange(a: &Path, b: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both NUL-terminated paths live for the duration of this call.
    let result = unsafe {
        #[cfg(target_os = "macos")]
        {
            libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP)
        }
        #[cfg(target_os = "linux")]
        {
            libc::renameat2(
                libc::AT_FDCWD,
                a.as_ptr(),
                libc::AT_FDCWD,
                b.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(super) fn exchange(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub(crate) fn offer(cli: &Cli) -> Result<bool, CliError> {
    let path = crate::root(cli);
    let db = path.join("grants.db");
    if !db.try_exists()? {
        return Ok(false);
    }
    let root = path.canonicalize()?;
    if root.join(".migration-pending").try_exists()? {
        return Err(CliError::usage(
            "migration incomplete; recover the verified backup to a fresh root",
        ));
    }
    let db = root.join("grants.db");
    super::file(&db)?;
    // Only a hint. The cold migration rechecks the version and inventory.
    match migration::probe_version(&db)?.as_str() {
        "2" => return Ok(false),
        "1" => (),
        "2147483647" => {
            return Err(CliError::usage(
                "archive retired; use the verified new root",
            ));
        }
        _ => {
            return Err(CliError::usage(
                "unsupported or invalid registry; archive unchanged",
            ));
        }
    }
    if cli.json || !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
        return Err(CliError::usage(
            "v1 permissions registry. Run engramma app in an interactive terminal with the same root, or use migrate-archive. Nothing changed.",
        ));
    }
    if path.is_symlink() {
        return Err(CliError::usage("use a complete archive at its real path"));
    }
    if std::env::current_dir()?.starts_with(&root)
        || crate::home_root()
            .and_then(|p| p.parent()?.canonicalize().ok())
            .is_some_and(|home| home.starts_with(&root))
    {
        return Err(CliError::usage(
            "use a dedicated archive and run from outside it",
        ));
    }
    let parent = root
        .parent()
        .ok_or_else(|| CliError::usage("cannot replace filesystem root"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(parent)?.mode() & 0o022 != 0 {
            return Err(CliError::usage(
                "archive requires a private parent directory; use migrate-archive",
            ));
        }
        // A mount point cannot be exchanged with a sibling.
        if fs::metadata(&root)?.dev() != fs::metadata(parent)?.dev() {
            return Err(CliError::usage(
                "archive is a mount point; use migrate-archive",
            ));
        }
    }
    migration::stopped(&root)?;
    let cells = super::inspect(&root, "", true)?;
    let before = migration::inventory(&root)?;
    let bytes: u64 = before.values().map(|(_, n)| n).sum();
    eprintln!(
        "Memory upgrade required (v1 → v2)\nArchive: {root:?} ({} cells, {bytes} bytes)\nEngramma will verify a private backup beside this folder, then permanently retire v1 and activate v2 at the same path. The backup contains keys. Only cells, referenced originals and the suspended registry go live. Other settings and files stay in the backup. Assistant access will be suspended. Configure connections and sync again after review.\nOnly proceed on one trusted computer with clients, services, sync and automatic restarts stopped.",
        cells.len()
    );
    eprint!("Upgrade memory now? [y/N] ");
    std::io::stderr().flush()?;
    let mut reply = String::new();
    std::io::stdin().read_line(&mut reply)?;
    if !matches!(reply.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
        return Err(CliError::usage("upgrade cancelled; archive unchanged"));
    }
    if path.canonicalize()? != root || path.is_symlink() {
        return Err(CliError::usage("archive path changed"));
    }
    let work = tempfile::Builder::new()
        .prefix(".engramma-upgrade-")
        .tempdir_in(parent)?;
    // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(work.path(), fs::Permissions::from_mode(0o700))?;
    }
    // Probe the same filesystem and directory layout before any retirement.
    let a = tempfile::tempdir_in(parent)?;
    let b = tempfile::tempdir_in(work.path())?;
    exchange(a.path(), b.path())
        .map_err(|_| CliError::usage("atomic activation unavailable; use migrate-archive"))?;
    drop((a, b));
    let backup = work.path().join("backup");
    let previous = work.path().join("previous");
    eprintln!("Private backup: {backup:?}");
    // Never delete recovery material on error, including after retirement.
    let keep = work.keep();
    let result = migration::migrate(cli, &root, &previous, &backup, true, Some(&before));
    if result.is_err() {
        let _ = fs::remove_dir(&keep); // empty only
    }
    result?;
    eprintln!(
        "Memory upgraded at {root:?}. Backup: {backup:?}. Review Permissions before reconnecting assistants."
    );
    Ok(true)
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    #[test]
    fn exchange_switches_nonempty_directories_or_leaves_both_intact() {
        let home = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let root = home.path().join("archive");
        let retired = home.path().join("private/previous");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(&retired).unwrap();
        fs::write(root.join("legacy"), b"v1").unwrap();
        fs::write(retired.join("pending"), b"v2").unwrap();
        assert!(exchange(&root, &retired.join("missing")).is_err());
        assert!(root.join("legacy").exists() && retired.join("pending").exists());
        exchange(&root, &retired).unwrap();
        assert_eq!(fs::read(root.join("pending")).unwrap(), b"v2");
        assert_eq!(fs::read(retired.join("legacy")).unwrap(), b"v1");
    }
}
