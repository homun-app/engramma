// SPDX-License-Identifier: Apache-2.0
//! Stopped, trusted local archives only. Keep the two copies independent.
//! No backup file is at its live root name (including config and device keys).
use super::{Cli, CliError, Path, PathBuf, blobs, fs};
use engramma_core::{GrantRegistry, GrantsError};
use engramma_sync::{arrival::DeviceSigner, device::DeviceKey};
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

const MANIFEST: &str = "engramma-backup-v1.json";
const PREFIX: &str = "saved-";
pub(super) type Inventory = BTreeMap<PathBuf, (String, u64)>;

fn sql(e: rusqlite::Error) -> CliError {
    CliError::usage(format!("archive database: {e}"))
}

fn readonly(path: &Path) -> Result<Connection, CliError> {
    super::cold(path)?;
    immutable(path)
}

fn immutable(path: &Path) -> Result<Connection, CliError> {
    // Cold snapshots only. A plain read-only connection can create -wal
    // and -shm even on an otherwise clean SQLite file.
    let mut uri =
        reqwest::Url::from_file_path(path).map_err(|_| CliError::usage("invalid database path"))?;
    uri.set_query(Some("immutable=1"));
    Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(sql)
}

pub(super) fn integrity(path: &Path) -> Result<(), CliError> {
    let result: String = readonly(path)?
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(sql)?;
    if result != "ok" {
        return Err(CliError::usage(format!(
            "damaged database: {}",
            path.display()
        )));
    }
    Ok(())
}

fn version(path: &Path) -> Result<String, CliError> {
    super::cold(path)?;
    probe_version(path)
}

pub(super) fn probe_version(path: &Path) -> Result<String, CliError> {
    immutable(path)?
        .query_row(
            "SELECT value FROM meta WHERE key='schema_version'",
            [],
            |r| r.get(0),
        )
        .map_err(sql)
}

// Called only on a private staging copy. Never upgrade the input in place.
pub(super) fn upgrade_copy(path: &Path) -> Result<(), CliError> {
    integrity(path)?;
    match version(path)?.as_str() {
        "1" => {
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
                .map_err(sql)?
                .execute(
                    "UPDATE meta SET value='2' WHERE key='schema_version' AND value='1'",
                    [],
                )
                .map_err(sql)?;
        }
        "2" => (),
        _ => return Err(CliError::usage("unsupported or retired registry")),
    }
    Ok(())
}

fn hash(p: &Path) -> Result<(String, u64), CliError> {
    blobs::hash_file(p).map_err(|e| CliError::internal(e.to_string()))
}

pub(super) fn copy_checked(src: &Path, dst: &Path) -> Result<(), CliError> {
    fs::copy(src, dst)?;
    if hash(src)? != hash(dst)? {
        return Err(CliError::usage("copy differs from its source"));
    }
    Ok(())
}

pub(super) fn inventory(root: &Path) -> Result<Inventory, CliError> {
    scan(root, None)
}

// When holding SQLite's POSIX lock we must not open and close its file
// through another descriptor. The core checks that file under lock.
fn scan(root: &Path, locked: Option<&Inventory>) -> Result<Inventory, CliError> {
    let mut files = Inventory::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            let rel = path
                .strip_prefix(root)
                .map_err(|_| CliError::usage("unexpected path"))?;
            let name = rel
                .to_str()
                .ok_or_else(|| CliError::usage("non-UTF8 archive path"))?;
            let meta = path.symlink_metadata()?;
            if meta.is_dir() {
                files.insert(rel.to_owned(), (String::new(), 0));
                dirs.push(path);
            } else if meta.is_file() {
                #[cfg(unix)]
                let links = meta.nlink();
                #[cfg(windows)]
                let links = crate::delivery::facts(&fs::File::open(&path)?)?.links;
                if links != 1 {
                    return Err(CliError::usage("hard links cannot be migrated"));
                }
                let empty_pair = matches!(
                    rel.parent().and_then(Path::to_str),
                    Some("cells" | "saved-cells")
                ) && matches!(
                    rel.extension().and_then(|e| e.to_str()),
                    Some("sqlite-wal" | "sqlite-shm")
                ) && super::empty_cell_wal(&path.with_extension("sqlite"));
                if !empty_pair
                    && ["-wal", "-shm", "-journal"]
                        .iter()
                        .any(|ext| name.ends_with(ext))
                {
                    return Err(CliError::usage(
                        "close all services and checkpoint the archive first",
                    ));
                }
                let stamp = if let Some(expected) = locked.filter(|_| rel == Path::new("grants.db"))
                {
                    expected
                        .get(rel)
                        .cloned()
                        .ok_or_else(|| CliError::usage("missing registry"))?
                } else {
                    hash(&path)?
                };
                files.insert(rel.to_owned(), stamp);
            } else {
                return Err(CliError::usage(
                    "links and special files cannot be migrated",
                ));
            }
        }
    }
    Ok(files)
}

fn saved(rel: &Path) -> PathBuf {
    PathBuf::from(format!("{PREFIX}{}", rel.display()))
}

fn check(actual: &Inventory, expected: &Inventory) -> Result<(), CliError> {
    if actual != expected {
        return Err(CliError::usage(
            "archive changed or copy verification failed; do not retire source",
        ));
    }
    Ok(())
}

pub(super) fn backup_prefix(root: &Path) -> Result<&'static str, CliError> {
    let manifest = root.join(MANIFEST);
    if !manifest.try_exists()? {
        return Ok("");
    }
    super::file(&manifest)?;
    let expected: Inventory = serde_json::from_reader(fs::File::open(&manifest)?)
        .map_err(|_| CliError::usage("invalid backup manifest"))?;
    let mut actual = inventory(root)?;
    actual.remove(Path::new(MANIFEST));
    check(&actual, &expected)?;
    Ok(PREFIX)
}

fn backup(src: &Path, dest: &Path, files: &Inventory) -> Result<(), CliError> {
    let mut encoded = Inventory::new();
    for (rel, stamp) in files {
        let target = dest.join(saved(rel));
        if stamp.0.is_empty() {
            fs::create_dir(&target)?;
        } else {
            fs::copy(src.join(rel), &target)?;
        }
        encoded.insert(saved(rel), stamp.clone());
    }
    fs::write(
        dest.join(MANIFEST),
        serde_json::to_vec(&encoded).map_err(|e| CliError::internal(e.to_string()))?,
    )?;
    check(&inventory_without_manifest(dest)?, &encoded)?;
    backup_prefix(dest)?;
    Ok(())
}

fn inventory_without_manifest(root: &Path) -> Result<Inventory, CliError> {
    let mut files = inventory(root)?;
    files.remove(Path::new(MANIFEST));
    Ok(files)
}

// lsof exits 1 both on an empty selection and on errors. Include our own
// known open directory as a positive control. macOS also returns 1 when
// only some of the paths selected by +D have an open descriptor.
pub(super) fn stopped(src: &Path) -> Result<(), CliError> {
    if !cfg!(unix) {
        return Err(CliError::usage(
            "cannot verify stopped archive on this platform",
        ));
    }
    let _control = fs::File::open(src)?;
    let lsof = ["/usr/sbin/lsof", "/usr/bin/lsof"]
        .into_iter()
        .find(|p| Path::new(p).is_file())
        .ok_or_else(|| CliError::usage("cannot verify stopped archive: system lsof required"))?;
    let out = std::process::Command::new(lsof)
        .args(["-nP", "-Fp", "+D"])
        .arg(src)
        .env_clear()
        .output()?;
    let own = format!("p{}", std::process::id());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut owners = stdout.lines().filter(|s| s.starts_with('p'));
    if !matches!(out.status.code(), Some(0 | 1))
        || !out.stderr.is_empty()
        || owners.next() != Some(&own)
        || owners.next().is_some()
    {
        return Err(CliError::usage(
            "archive open or closure uncertain; stop clients, hooks, services and automatic restarts",
        ));
    }
    Ok(())
}

fn fresh(path: &Path) -> Result<PathBuf, CliError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let dst = parent.join(
        path.file_name()
            .ok_or_else(|| CliError::usage("choose a new directory"))?,
    );
    if dst.try_exists()? || dst.is_symlink() {
        return Err(CliError::usage("destination already exists"));
    }
    Ok(dst)
}

fn stage(dest: &Path) -> Result<tempfile::TempDir, CliError> {
    let tmp = tempfile::Builder::new().prefix(".migrate-").tempdir_in(
        dest.parent()
            .ok_or_else(|| CliError::usage("invalid destination"))?,
    )?;
    // the stage holds a whole memory, keys included: it is the owner's
    // alone before anything is written in it
    engramma_core::private::tighten_dir(tmp.path())?;
    Ok(tmp)
}

fn flush(root: &Path, files: &Inventory) -> Result<(), CliError> {
    for rel in files.keys().rev() {
        fs::File::open(root.join(rel))?.sync_all()?;
    }
    fs::File::open(root)?.sync_all()?;
    Ok(())
}

fn publish(tmp: tempfile::TempDir, dst: &Path) -> Result<(), CliError> {
    fresh(dst)?;
    fs::rename(tmp.path(), dst)?;
    let _ = tmp.keep();
    fs::File::open(
        dst.parent()
            .ok_or_else(|| CliError::usage("invalid destination"))?,
    )?
    .sync_all()?;
    Ok(())
}

pub fn run(cli: &Cli, source: &Path, backup_path: &Path, apply: bool) -> Result<(), CliError> {
    let dest = cli
        .root
        .as_deref()
        .ok_or_else(|| CliError::usage("choose a new --root"))?;
    migrate(cli, source, dest, backup_path, apply, None)
}

pub(super) fn migrate(
    cli: &Cli,
    source: &Path,
    destination: &Path,
    backup_path: &Path,
    apply: bool,
    accepted: Option<&Inventory>,
) -> Result<(), CliError> {
    let src = source.canonicalize()?;
    let dest = fresh(destination)?;
    let bak = fresh(backup_path)?;
    if dest.starts_with(&src) || bak.starts_with(&src) || dest == bak {
        return Err(CliError::usage(
            "choose separate new paths outside the source",
        ));
    }
    let cells = super::inspect(&src, "", true)?;
    let db = src.join("grants.db");
    if apply {
        stopped(&src)?;
    }
    let files = inventory(&src)?;
    if let Some(expected) = accepted {
        check(&files, expected)?;
    }
    if version(&db)? != "1" {
        return Err(CliError::usage("migration requires an active v1 registry"));
    }
    let bytes: u64 = files.values().map(|v| v.1).sum();
    let key: [u8; 32] = fs::read(src.join("device.key"))?
        .try_into()
        .map_err(|_| CliError::usage("invalid device key"))?;
    let signer = DeviceSigner::new(&DeviceKey::from_seed(key));
    if apply {
        let copy = stage(&bak)?;
        let new = stage(&dest)?;
        let volume = |root: &Path| crate::delivery::Folder::open(root).map(|f| f.identity());
        let same = volume(copy.path())?.same_volume(&volume(new.path())?);
        let needed = u128::from(bytes);
        let capacity = |root: &Path, size| {
            crate::local_source::check_capacity(root, size)
                .map_err(|e| CliError::usage(format!("migration capacity check failed: {e}")))
        };
        capacity(copy.path(), if same { 2 * needed } else { needed })?;
        if !same {
            capacity(new.path(), needed)?;
        }
        backup(&src, copy.path(), &files)?;
        let review = super::restore(copy.path(), PREFIX, new.path(), &cells)?;
        integrity(&new.path().join("grants.db"))?;
        for cell in &cells {
            integrity(&new.path().join("cells").join(format!("{cell}.sqlite")))?;
        }
        fs::write(
            new.path().join(".migration-pending"),
            b"Offline migration incomplete",
        )?;
        let stored = inventory(copy.path())?;
        let restored = inventory(new.path())?;
        flush(copy.path(), &stored)?;
        flush(new.path(), &restored)?;
        stopped(&src)?;
        check(&inventory(&src)?, &files)?;
        publish(copy, &bak)?;
        publish(new, &dest)?;

        let expected = files
            .get(Path::new("grants.db"))
            .ok_or_else(|| CliError::usage("missing registry"))?;
        GrantRegistry::retire_legacy(&src, &expected.0, &signer, || {
            let verify = || -> Result<(), CliError> {
                stopped(&src)?;
                check(&scan(&src, Some(&files))?, &files)?;
                check(&inventory(&bak)?, &stored)?;
                check(&inventory(&dest)?, &restored)?;
                stopped(&src)
            };
            verify().map_err(|e| {
                GrantsError::Refused(format!(
                    "{e}. Source not retired. Destination blocked. Retry with fresh paths."
                ))
            })
        })
        .map_err(CliError::from_registry)?;
        let active = if accepted.is_some() {
            super::upgrade::exchange(&src, &dest).map_err(|e| CliError::internal(format!(
                "v1 retired; activation failed ({e}). Recover the verified backup {bak:?} to a fresh root.")))?;
            for dir in [src.parent(), dest.parent()].into_iter().flatten() {
                fs::File::open(dir)?.sync_all()?;
            }
            &src
        } else {
            &dest
        };
        fs::remove_file(active.join(".migration-pending")).map_err(|_| CliError::internal("source retired; destination still blocked, recover the verified backup to a fresh root"))?;
        fs::File::open(active)?.sync_all()?;
        if !cli.json {
            println!(
                "Source retired. Backup verified. New archive ready offline, access suspended. Previous agents: {}.",
                review.agents.join(", ")
            );
        }
    } else if !cli.json {
        println!(
            "{} → {}\nPrivate backup: {}\nCells: {}\nSource: {bytes} bytes. Allow room for two copies plus overhead. Backup includes secrets.\nNothing written. Close all clients and disable automatic restarts. Repeat with --apply-and-retire to verify both copies and permanently retire the source. External client settings stay unchanged.",
            src.display(),
            dest.display(),
            bak.display(),
            cells.join(", ")
        );
    }
    if cli.json {
        crate::print_json(
            &serde_json::json!({"source":src,"root":dest,"backup":bak,"source_bytes":bytes,"cells":cells,"retired":apply,"verified":apply}),
        );
    }
    Ok(())
}
