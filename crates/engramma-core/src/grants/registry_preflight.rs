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

fn immutable(path: &Path) -> Result<Connection, GrantsError> {
    // SQLite immutable mode cannot create sidecars. Use an absolute,
    // escaped URI so a filename cannot inject query parameters.
    let absolute = path.canonicalize().map_err(|_| blocked())?;
    let name = absolute
        .to_str()
        .ok_or_else(blocked)?
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23");
    #[cfg(windows)]
    let name = format!("/{}", name.trim_start_matches(r"\\?\").replace('\\', "/"));
    Connection::open_with_flags(
        format!("file:{name}?immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .map_err(|_| blocked())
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
        for name in [
            ".migration-pending",
            "grants.db-wal",
            "grants.db-shm",
            "grants.db-journal",
        ] {
            if metadata(&root.join(name))?.is_some() {
                return Err(blocked());
            }
        }
        let cells = root.join("cells");
        if metadata(&cells)?.is_some_and(|m| !m.is_dir()) {
            return Err(blocked());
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
