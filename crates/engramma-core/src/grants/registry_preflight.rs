// SPDX-License-Identifier: Apache-2.0
//! Inspect a stopped local archive before a host creates backups or keys.
use super::{GrantRegistry, GrantsError, SCHEMA_VERSION};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

fn blocked() -> GrantsError {
    GrantsError::Refused("incomplete or unreadable archive; verify offline before opening".into())
}

fn metadata(p: &Path) -> Result<Option<std::fs::Metadata>, GrantsError> {
    match p.symlink_metadata() {
        Ok(m) if !m.is_symlink() => Ok(Some(m)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(blocked()),
    }
}

fn uri_escaped(path: &str) -> String {
    path.replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23")
}

/// A canonical Windows path as the path of a `file:` URI: `/C:/…` for a
/// drive, `////server/share/…` for a share (an empty authority, then the
/// two slashes of the share). The `\\?\` that `canonicalize` puts in front
/// goes BEFORE the escape: its question mark is not the file's.
fn windows_uri_path(path: &str) -> String {
    let (head, rest) = if let Some(share) = path.strip_prefix(r"\\?\UNC\") {
        ("////", share)
    } else {
        ("/", path.strip_prefix(r"\\?\").unwrap_or(path))
    };
    format!("{head}{}", uri_escaped(&rest.replace('\\', "/")))
}

fn immutable(path: &Path) -> Result<Connection, GrantsError> {
    // SQLite immutable mode cannot create sidecars. Use an absolute,
    // escaped URI so a filename cannot inject query parameters.
    let absolute = path.canonicalize().map_err(|_| blocked())?;
    let name = absolute.to_str().ok_or_else(blocked)?;
    let name = if cfg!(windows) {
        windows_uri_path(name)
    } else {
        uri_escaped(name)
    };
    Connection::open_with_flags(
        format!("file:{name}?immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|_| blocked())
}

// A `grants.db-journal` left by an interrupted write (a SIGKILL during a
// grant, seen on 0.8.0-beta.7) is part of the database: it is never
// deleted, renamed or copied here, only SQLite resolves it. Two states
// exist. HOT: the magic is in (the journal was synced, pages of the
// database may have been written) — the first read rolls it back. COLD:
// empty, or a header whose magic is still zero (never synced: the
// database was never touched) — every reader ignores it, so this
// connection leaves PERSIST for DELETE and SQLite removes the file under
// a RESERVED lock of its own. Before SQLite touches the archive only
// the directory listing and the journal's first bytes are judged; whether
// the database is one, and in rollback mode, is SQLite's own answer to
// the read, and the checks after the recovery can still refuse.
fn recover(db: &Path, key: &Path, journal: &Path) -> Result<(), GrantsError> {
    if !metadata(db)?.is_some_and(|m| m.is_file() && m.len() > 0)
        || !metadata(key)?.is_some_and(|m| m.is_file() && m.len() == 32)
        || !metadata(journal)?.is_some_and(|m| m.is_file())
    {
        return Err(blocked());
    }
    // The journal only: SQLite takes no lock on it. The database is never
    // opened outside SQLite here — on POSIX, closing any descriptor of a
    // file drops every lock this process holds on it, which would leave a
    // transaction open in this process unlocked.
    let mut first = Vec::new();
    std::fs::File::open(journal)
        .and_then(|file| {
            use std::io::Read as _;
            file.take(12).read_to_end(&mut first)
        })
        .map_err(|_| blocked())?;
    let magic = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
    // empty: cold. Twelve bytes: hot (the magic) or cold (still zero)
    let known =
        first.is_empty() || (first.len() == 12 && (first.starts_with(&magic) || first == [0; 12]));
    if !known {
        return Err(blocked());
    }
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|_| blocked())?;
    conn.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| blocked())?;
    // A read: a hot journal is rolled back here, and a file that is not
    // a database fails here.
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
        .map_err(|_| blocked())?;
    // Seen by that read: a database in WAL mode opens a WAL of its own,
    // and this journal is not its to resolve.
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .map_err(|_| blocked())?;
    if mode != "delete" {
        return Err(blocked());
    }
    for mode in ["PERSIST", "DELETE"] {
        conn.pragma_update(None, "journal_mode", mode)
            .map_err(|_| blocked())?;
    }
    conn.close().map_err(|_| blocked())?;
    // Still there: another process is writing, and its journal is its own.
    if metadata(journal)?.is_some() {
        return Err(blocked());
    }
    Ok(())
}

// A stopped pre-grants archive (including Homun 0.6) has no registry.
// Do not bootstrap cells that have ever followed grants, or ignore a WAL.
fn pre_grants(cells: &Path) -> Result<(), GrantsError> {
    if metadata(cells)?.is_none() {
        return Ok(());
    }
    for entry in cells.read_dir().map_err(|_| blocked())? {
        let path = entry.map_err(|_| blocked())?.path();
        if path.extension().is_none_or(|x| x != "sqlite")
            || !metadata(&path)?.is_some_and(|m| m.is_file())
        {
            return Err(blocked());
        }
        let pristine: bool = immutable(&path)?.query_row(
           "SELECT EXISTS(SELECT 1 FROM meta WHERE key='schema_version')
              AND EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='ops')
              AND NOT EXISTS(SELECT 1 FROM meta WHERE key IN ('grants_era','grants_set','grants_cell','grants_owed'))",
           [], |row| row.get(0),
        ).map_err(|_| blocked())?;
        if !pristine {
            return Err(blocked());
        }
    }
    Ok(())
}

impl GrantRegistry {
    /// Whether a local v1 registry requires offline migration. An absent root
    /// is ready for first use. Never creates a key, database or journal.
    /// This is a compatibility check, not a reservation or a cell schema check.
    ///
    /// Read-only, except in one case: a `grants.db-journal` left by an
    /// interrupted permission write. The journal is inspected first (hot:
    /// its magic is in, pages may have been written; cold: never synced,
    /// or empty), then resolved through one connection of SQLite's own:
    /// the read that opens the database rolls a hot journal back, and a
    /// cold one is removed only once SQLite has found the database in
    /// rollback mode — never a WAL, never a file that is not a database.
    /// That is the only writing; the checks below follow it and can still
    /// refuse. Any other journal, or one that survives because another
    /// process is writing, leaves the archive as it was.
    ///
    /// # Errors
    /// Refuses uncertain, retired, incomplete or unsupported archives.
    pub fn migration_required(root: &Path) -> Result<bool, GrantsError> {
        if root.as_os_str().is_empty() {
            return Err(blocked());
        }
        let Some(dir) = metadata(root)? else {
            return Ok(false);
        };
        if !dir.is_dir() {
            return Err(blocked());
        }
        for name in [".migration-pending", "grants.db-wal", "grants.db-shm"] {
            if metadata(&root.join(name))?.is_some() {
                return Err(blocked());
            }
        }
        let cells = root.join("cells");
        if metadata(&cells)?.is_some_and(|m| !m.is_dir()) {
            return Err(blocked());
        }
        let journal = root.join("grants.db-journal");
        if metadata(&journal)?.is_some() {
            recover(&root.join("grants.db"), &root.join("device.key"), &journal)?;
        }
        let path = root.join("grants.db");
        let key = metadata(&root.join("device.key"))?;
        let Some(db) = metadata(&path)? else {
            // Missing grants on a populated root must not start a new era.
            if key.is_some() || metadata(&root.join("devices.db"))?.is_some() {
                return Err(blocked());
            }
            pre_grants(&cells)?;
            return Ok(false);
        };
        if !db.is_file() || db.len() == 0 {
            return Err(blocked());
        }
        let conn = immutable(&path)?;
        let value: String = conn
            .query_row(
                "SELECT value FROM meta WHERE key='schema_version'",
                [],
                |r| r.get(0),
            )
            .map_err(|_| blocked())?;
        let version = value.parse::<i64>().map_err(|_| blocked())?;
        if version.to_string() != value || version == 2147483647 || version < 1 {
            return Err(blocked());
        }
        if version > SCHEMA_VERSION {
            return Err(GrantsError::SchemaTooNew {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        let retired: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM meta WHERE key='retired')",
                [],
                |r| r.get(0),
            )
            .map_err(|_| blocked())?;
        if retired || !key.is_some_and(|m| m.is_file() && m.len() == 32) {
            return Err(blocked());
        }
        let registry = Self {
            conn,
            path,
            now: Box::new(|| 0),
        };
        registry.verify_chain().map_err(|_| blocked())?;
        Ok(version == 1)
    }
}

/// A separate SQLite connection observes commits even from the same process.
/// Keep it alive until delivery, without holding a read transaction.
pub struct RegistryWatch {
    conn: Connection,
    version: i64,
}

fn version(conn: &Connection) -> Result<i64, GrantsError> {
    conn.query_row("PRAGMA data_version", [], |row| row.get(0))
        .map_err(|_| blocked())
}

impl RegistryWatch {
    /// Returns false on any intervening commit, busy database or I/O error.
    #[must_use]
    pub fn unchanged(&self) -> bool {
        version(&self.conn).is_ok_and(|v| v == self.version)
    }
}

impl GrantRegistry {
    /// Observe external commits during an agent read.
    ///
    /// # Errors
    /// Fails closed if a separate read connection cannot be established.
    pub fn watch_commits(&self) -> Result<RegistryWatch, GrantsError> {
        let conn = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| blocked())?;
        conn.busy_timeout(std::time::Duration::ZERO)
            .map_err(|_| blocked())?;
        let version = version(&conn)?;
        Ok(RegistryWatch { conn, version })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seen on a Windows runner: the `?` of the long form was escaped
    /// first, so the prefix never went and every archive read as blocked.
    #[test]
    fn a_windows_path_becomes_a_uri_sqlite_opens() {
        let uri = windows_uri_path;
        assert_eq!(uri(r"\\?\C:\memory\grants.db"), "/C:/memory/grants.db");
        assert_eq!(uri(r"C:\memory\grants.db"), "/C:/memory/grants.db");
        assert_eq!(uri(r"\\?\UNC\nas\you\grants.db"), "////nas/you/grants.db");
        assert_eq!(uri(r"\\?\C:\50% #1\g.db"), "/C:/50%25 %231/g.db");
    }
}
