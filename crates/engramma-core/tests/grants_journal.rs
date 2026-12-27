// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: a `grants.db-journal` left by a killed permission write.
//! `migration_required` refused any journal, so Node's `preflight` and
//! `Engine.open` answered ARCHIVE_BLOCKED for good (seen on beta.7). The
//! journal belongs to the database: only SQLite resolves it. A hot one (its
//! magic was written: pages of the database may have changed) is rolled
//! back, a cold one (never synced, or empty: the database was never
//! touched) is removed, and anything else still stops without a byte
//! written.
//!
//! The journals here are real: a second SQLite connection opens a
//! transaction on a registry born from the public API, and the root is
//! copied while the transaction is open — the copy is what a SIGKILL leaves
//! behind. Only the refused shapes are made by hand.
//!
//! The recovery never opens the database with a file call: on POSIX,
//! closing any descriptor of it drops every lock this process holds on
//! it. `a_refusal_keeps_the_writers_lock` keeps a write open in this
//! process and asks a second writer, in another process, before and after
//! the refusal.

mod common;

use std::path::{Path, PathBuf};

use common::TestDevice;
use engramma_core::GrantRegistry;
use engramma_core::grants::{Act, ActBody, Action, GrantsError, policy_text};
use serde_json::Value;

const T0: u64 = 1_800_400_000_000;

/// The first 8 bytes of a rollback journal SQLite has synced.
const MAGIC: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

/// A registry born from the public API — the era, a tool and its concession
/// of `scrivi` on «p» — with the 32-byte device key beside it, and what it
/// looked like before the interrupted write.
struct Source {
    dir: tempfile::TempDir,
    grant: Act,
    acts: Vec<Value>,
    text: String,
    db: Vec<u8>,
}

fn source() -> Source {
    let dir = common::test_dir();
    let root = dir.path();
    // the core does not depend on the sync crate that writes `device.key`:
    // the same 32 bytes are written here as that file, 0600
    let seed = [0x42; 32];
    let device = TestDevice::from_seed(seed);
    let mut registry = GrantRegistry::open_with_clock(root, || T0).unwrap(/* t */);
    registry.open_the_era(&device).unwrap(/* t */);
    let tool = registry
        .link_tool("t1", "stdio", None, None, &device)
        .unwrap(/* t */);
    let grant = registry
        .append(
            ActBody::Concedi {
                subject: tool.id,
                cell: Some("p".into()),
                actions: vec![Action::Scrivi],
                until_ms: None,
                seen: vec![],
                answers: None,
                note: String::new(),
            },
            &device,
        )
        .unwrap(/* t */);
    let acts = registry.rows_json();
    let text = policy_text(&registry.set().unwrap(/* t */));
    drop(registry);
    let key = root.join("device.key");
    std::fs::write(&key, seed).unwrap(/* t */);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))
            .unwrap(/* t */);
    }
    let db = std::fs::read(root.join("grants.db")).unwrap(/* t */);
    Source {
        dir,
        grant,
        acts,
        text,
        db,
    }
}

/// A write transaction left open on `db`, the state a killed process
/// leaves. `spill` — a one-page cache and a large write — syncs the journal
/// and writes pages of the database; a small write stops before the sync.
fn interrupted(db: &Path, spill: bool) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(db).unwrap(/* t */);
    if spill {
        conn.execute_batch("PRAGMA cache_size=1").unwrap(/* t */);
    }
    conn.execute_batch("BEGIN IMMEDIATE").unwrap(/* t */);
    if spill {
        conn.execute_batch(
            "CREATE TABLE partial AS
             WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 1000)
             SELECT x, printf('%0900d', x) FROM c",
        )
        .unwrap(/* t */);
    } else {
        conn.execute_batch("CREATE TABLE partial (x)").unwrap(/* t */);
    }
    conn
}

/// The root a SIGKILL leaves: database, journal and key copied while the
/// transaction is open. Back comes the journal.
fn copy_root(from: &Path, to: &Path) -> PathBuf {
    std::fs::create_dir_all(to).unwrap(/* t */);
    for name in ["grants.db", "grants.db-journal", "device.key"] {
        std::fs::copy(from.join(name), to.join(name)).unwrap(/* t */);
    }
    to.join("grants.db-journal")
}

/// Synced: its magic is in, pages of the database may have been written.
fn assert_hot(journal: &Path) {
    let bytes = std::fs::read(journal).unwrap(/* t */);
    assert!(
        bytes.len() >= 12 && bytes.starts_with(&MAGIC),
        "not hot: {} bytes, {:02x?}…",
        bytes.len(),
        &bytes[..bytes.len().min(16)]
    );
}

/// Never synced: the header is there, its magic is still zero.
fn assert_cold(journal: &Path) {
    let bytes = std::fs::read(journal).unwrap(/* t */);
    assert!(
        bytes.len() >= 12 && bytes[..12] == [0; 12],
        "not cold: {} bytes, {:02x?}…",
        bytes.len(),
        &bytes[..bytes.len().min(16)]
    );
}

/// Every file of a root — its path, mode, bytes, and whether it is itself a
/// symlink: what «no byte changed» is checked against.
type Files = Vec<(PathBuf, u32, bool, Vec<u8>)>;

/// What a hand makes of a real root: the refused shapes.
type Damage = Box<dyn Fn(&Path)>;

fn inventory(root: &Path) -> Files {
    fn walk(root: &Path, dir: &Path, out: &mut Files) {
        for entry in std::fs::read_dir(dir).unwrap(/* t */) {
            let path = entry.unwrap(/* t */).path();
            let meta = std::fs::symlink_metadata(&path).unwrap(/* t */);
            if meta.is_dir() {
                walk(root, &path, out);
                continue;
            }
            let mode = {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    meta.permissions().mode()
                }
                #[cfg(not(unix))]
                {
                    0
                }
            };
            out.push((
                path.strip_prefix(root).unwrap(/* t */).to_path_buf(),
                mode,
                meta.file_type().is_symlink(),
                std::fs::read(&path).unwrap(/* t */),
            ));
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// The tables of a registry, read by a connection of its own.
fn tables(root: &Path) -> Vec<String> {
    let reader = rusqlite::Connection::open_with_flags(
        root.join("grants.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap(/* t */);
    let mut stmt = reader
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap(/* t */);
    let names = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap(/* t */);
    names.map(|name| name.unwrap(/* t */)).collect()
}

/// After the recovery: no journal is left, the database is `db` (the
/// interrupted write never happened, the partial table included), the
/// registry reopens with the acts and the concession of before, and a
/// second call changes no byte.
fn recovered(root: &Path, source: &Source, db: &[u8]) {
    assert!(
        !root.join("grants.db-journal").exists(),
        "no journal is left"
    );
    assert_eq!(
        std::fs::read(root.join("grants.db")).unwrap(/* t */),
        db,
        "the database of before"
    );
    let registry = GrantRegistry::open(root).unwrap(/* t */);
    registry.verify_chain().unwrap(/* t */);
    assert_eq!(registry.rows_json(), source.acts, "the acts of before");
    assert_eq!(policy_text(&registry.set().unwrap(/* t */)), source.text);
    let set = registry.set().unwrap(/* t */);
    let grant = set
        .grants
        .iter()
        .find(|g| g.id == source.grant.id)
        .expect(/* kept */ "the concession of before");
    assert!(grant.is_in_force_at(T0 + 1, Some("p")));
    drop(registry);
    assert!(!tables(root).iter().any(|t| t == "partial"));
    let before = inventory(root);
    assert!(matches!(GrantRegistry::migration_required(root), Ok(false)));
    assert_eq!(inventory(root), before, "the second call changes no byte");
}

#[test]
fn a_hot_journal_is_rolled_back() {
    let source = source();
    let writer = interrupted(&source.dir.path().join("grants.db"), true);
    let root = common::test_dir();
    let journal = copy_root(source.dir.path(), root.path());
    // what the copy is: the journal was synced, and the pages SQLite
    // spilled are in the database — a rollback is needed
    assert_hot(&journal);
    assert_ne!(
        std::fs::read(root.path().join("grants.db")).unwrap(/* t */),
        source.db,
        "the spilled pages are in the copy"
    );
    drop(writer);

    assert!(matches!(
        GrantRegistry::migration_required(root.path()),
        Ok(false)
    ));
    recovered(root.path(), &source, &source.db);
}

#[test]
fn a_cold_journal_is_removed() {
    let source = source();
    let writer = interrupted(&source.dir.path().join("grants.db"), false);
    let root = common::test_dir();
    let journal = copy_root(source.dir.path(), root.path());
    // what the copy is: the header was written, its magic was not — the
    // database was never touched
    assert_cold(&journal);
    assert_eq!(
        std::fs::read(root.path().join("grants.db")).unwrap(/* t */),
        source.db,
        "nothing was written to the database"
    );
    drop(writer);

    assert!(matches!(
        GrantRegistry::migration_required(root.path()),
        Ok(false)
    ));
    recovered(root.path(), &source, &source.db);
}

#[test]
fn an_empty_journal_is_removed() {
    let source = source();
    let db = source.dir.path().join("grants.db");
    // a writer in TRUNCATE mode leaves its journal on disk, empty, after
    // every commit: SQLite's own empty file, not one made by hand
    rusqlite::Connection::open(&db)
        .unwrap(/* t */)
        .execute_batch(
            "PRAGMA journal_mode=TRUNCATE;
             BEGIN IMMEDIATE; CREATE TABLE partial (x); DROP TABLE partial; COMMIT;",
        )
        .unwrap(/* t */);
    let committed = std::fs::read(&db).unwrap(/* t */);
    let root = common::test_dir();
    let journal = copy_root(source.dir.path(), root.path());
    assert_eq!(std::fs::metadata(&journal).unwrap(/* t */).len(), 0);

    assert!(matches!(
        GrantRegistry::migration_required(root.path()),
        Ok(false)
    ));
    recovered(root.path(), &source, &committed);
}

#[test]
fn an_uncertain_journal_stops_the_archive_untouched() {
    let source = source();
    let pristine = common::test_dir();
    let writer = interrupted(&source.dir.path().join("grants.db"), false);
    copy_root(source.dir.path(), pristine.path());
    assert_cold(&pristine.path().join("grants.db-journal"));
    drop(writer);
    // what the symlink points to: the real journal, kept whole
    #[cfg(unix)]
    let kept = pristine.path().join("grants.db-journal");

    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut cases: Vec<(&str, Damage)> = vec![
        (
            "garbage",
            Box::new(|root| {
                std::fs::write(
                    root.join("grants.db-journal"),
                    b"neither hot nor cold, and long enough",
                )
                .unwrap(/* t */);
            }),
        ),
        (
            "short, with the magic",
            Box::new(|root| {
                // 11 bytes: the magic, then a header that was never finished
                std::fs::write(root.join("grants.db-journal"), [MAGIC.as_slice(), &[0; 3]].concat())
                    .unwrap(/* t */);
            }),
        ),
        (
            "short, zero",
            Box::new(|root| {
                std::fs::write(root.join("grants.db-journal"), [0; 4]).unwrap(/* t */);
            }),
        ),
        (
            "no grants.db",
            Box::new(|root| std::fs::remove_file(root.join("grants.db")).unwrap(/* t */)),
        ),
        (
            "no device.key",
            Box::new(|root| std::fs::remove_file(root.join("device.key")).unwrap(/* t */)),
        ),
        (
            "a short device.key",
            Box::new(|root| {
                std::fs::write(root.join("device.key"), [7; 31]).unwrap(/* t */);
            }),
        ),
        (
            "a WAL beside it",
            Box::new(|root| {
                std::fs::write(root.join("grants.db-wal"), b"").unwrap(/* t */);
            }),
        ),
        (
            "a migration pending",
            Box::new(|root| {
                std::fs::write(root.join(".migration-pending"), b"").unwrap(/* t */);
            }),
        ),
        (
            "a database in WAL mode",
            Box::new(|root| {
                // header bytes 18 and 19: the write and read format versions
                let db = root.join("grants.db");
                let mut bytes = std::fs::read(&db).unwrap(/* t */);
                bytes[18] = 2;
                bytes[19] = 2;
                std::fs::write(&db, bytes).unwrap(/* t */);
            }),
        ),
        (
            "a database that is not one",
            Box::new(|root| {
                std::fs::write(
                    root.join("grants.db"),
                    b"not a database: no header, no page, no schema",
                )
                .unwrap(/* t */);
            }),
        ),
    ];
    #[cfg(unix)]
    cases.push((
        "a symlink",
        // the closure owns its target
        Box::new(move |root| {
            let journal = root.join("grants.db-journal");
            std::fs::remove_file(&journal).unwrap(/* t */);
            std::os::unix::fs::symlink(&kept, &journal).unwrap(/* t */);
        }),
    ));

    for (what, damage) in cases {
        let root = common::test_dir();
        copy_root(pristine.path(), root.path());
        damage(root.path());
        let before = inventory(root.path());
        assert!(
            matches!(
                GrantRegistry::migration_required(root.path()),
                Err(GrantsError::Refused(_))
            ),
            "{what}"
        );
        assert_eq!(inventory(root.path()), before, "{what}: not a byte changed");
    }
}

#[test]
fn a_live_writer_keeps_its_journal() {
    for spill in [false, true] {
        let source = source();
        let root = source.dir.path();
        // another writer of this root, its transaction open: its journal
        // is not a leftover, and nobody may resolve it
        let writer = interrupted(&root.join("grants.db"), spill);
        let journal = root.join("grants.db-journal");
        if spill {
            assert_hot(&journal);
        } else {
            assert_cold(&journal);
        }
        let before = inventory(root);
        assert!(
            matches!(
                GrantRegistry::migration_required(root),
                Err(GrantsError::Refused(_))
            ),
            "spill = {spill}"
        );
        assert_eq!(
            inventory(root),
            before,
            "spill = {spill}: not a byte changed"
        );
        assert!(journal.exists(), "spill = {spill}: the journal survived");

        // the writer is not the one that was interrupted
        writer.execute_batch("COMMIT").unwrap(/* t */);
        drop(writer);
        assert!(!journal.exists(), "spill = {spill}: its commit removed it");
        let registry = GrantRegistry::open(root).unwrap(/* t */);
        assert_eq!(registry.rows_json(), source.acts, "the acts of before");
        drop(registry);
        assert!(
            tables(root).iter().any(|t| t == "partial"),
            "its data is there"
        );
        assert!(matches!(GrantRegistry::migration_required(root), Ok(false)));
    }
}

/// Set only for the child `a_refusal_keeps_the_writers_lock` spawns: the
/// database `a_second_writer` tries. Without it the helper does nothing.
const SECOND_WRITER: &str = "ENGRAMMA_JOURNAL_TEST_SECOND_WRITER";

/// `a_second_writer` run on `db` by another process, and the line it
/// printed. `None` when it printed nothing: the caller fails on that, so
/// the case cannot pass without an answer.
fn second_writer(db: &Path) -> Option<String> {
    let out = std::process::Command::new(std::env::current_exe().unwrap(/* t */))
        .args(["--exact", "a_second_writer", "--nocapture"])
        .env(SECOND_WRITER, db)
        .output()
        .unwrap(/* t */);
    String::from_utf8_lossy(&out.stdout)
        .lines()
        // with one test thread libtest prints the test's name on this line
        .find(|line| line.contains("SECOND WRITER"))
        .map(str::to_owned)
}

#[test]
fn a_second_writer() {
    let Some(db) = std::env::var_os(SECOND_WRITER) else {
        return;
    };
    let conn = rusqlite::Connection::open(db).unwrap(/* t */);
    conn.busy_timeout(std::time::Duration::ZERO)
        .unwrap(/* t */);
    println!("SECOND WRITER {:?}", conn.execute_batch("BEGIN IMMEDIATE"));
}

#[test]
fn a_refusal_keeps_the_writers_lock() {
    // the child runs the helper alone, never this case again
    if std::env::var_os(SECOND_WRITER).is_some() {
        return;
    }
    for spill in [false, true] {
        let source = source();
        let root = source.dir.path();
        let db = root.join("grants.db");
        // a write open in THIS process: a refusal must not unlock it. No
        // `inventory` here: reading the database with a file call is what
        // drops the lock this case is about
        let writer = interrupted(&db, spill);
        let journal = root.join("grants.db-journal");
        if spill {
            assert_hot(&journal);
        } else {
            assert_cold(&journal);
        }
        let refused = |when: &str| {
            let Some(answer) = second_writer(&db) else {
                panic!("spill = {spill}: no second writer answered {when}")
            };
            assert!(
                answer.contains("database is locked"),
                "spill = {spill}: a second writer entered {when}: {answer}"
            );
        };

        refused("before the refusal");
        assert!(
            matches!(
                GrantRegistry::migration_required(root),
                Err(GrantsError::Refused(_))
            ),
            "spill = {spill}"
        );
        refused("after the refusal");
        assert!(journal.exists(), "spill = {spill}: the journal survived");

        // the writer refused for: its commit still lands
        writer.execute_batch("COMMIT").unwrap(/* t */);
        drop(writer);
        assert!(!journal.exists(), "spill = {spill}: its commit removed it");
        assert!(
            tables(root).iter().any(|t| t == "partial"),
            "spill = {spill}: its data is there"
        );
    }
}

#[test]
fn the_version_is_judged_once_the_journal_is_resolved() {
    for (version, legacy) in [("1", true), ("3", false)] {
        let source = source();
        let db = source.dir.path().join("grants.db");
        rusqlite::Connection::open(&db)
            .unwrap(/* t */)
            .execute(
                "UPDATE meta SET value = ?1 WHERE key='schema_version'",
                [version],
            )
            .unwrap(/* t */);
        // the file the interrupted write starts from
        let committed = std::fs::read(&db).unwrap(/* t */);
        let writer = interrupted(&db, true);
        let root = common::test_dir();
        let journal = copy_root(source.dir.path(), root.path());
        assert_hot(&journal);
        drop(writer);

        let out = GrantRegistry::migration_required(root.path());
        assert!(
            !journal.exists(),
            "v{version}: the journal was resolved first"
        );
        assert_eq!(
            std::fs::read(root.path().join("grants.db")).unwrap(/* t */),
            committed,
            "v{version}: back to the committed registry"
        );
        if legacy {
            assert!(matches!(out, Ok(true)), "a v1 registry needs its migration");
        } else {
            match out {
                Err(GrantsError::SchemaTooNew {
                    found: 3,
                    supported: 2,
                }) => {}
                other => panic!("v{version}: {other:?}"),
            }
        }
    }
}
