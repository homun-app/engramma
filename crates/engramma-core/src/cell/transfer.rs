// SPDX-License-Identifier: Apache-2.0

//! A whole cell that changes computer: a copy of its file taken while the
//! cell is open ([`Cell::copy_to`]), and the way such a copy takes the place
//! of a cell nobody has written in yet ([`Cell::replace_untouched`]).
//!
//! Unlike `port::export`, nothing is left behind: the log, the versions, the
//! queue and the decisions travel with the notes, for the file IS the cell.

use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::{Cell, GraphDirt, configure};
use crate::error::CellError;
use crate::hlc::Hlc;

/// How long a copy waits for who is writing: the busy timeout of a cell.
const PATIENCE: Duration = Duration::from_secs(10);

/// Run one step of a backup, waiting for a writer of another process.
fn step(backup: &Backup<'_, '_>, pages: std::ffi::c_int) -> Result<StepResult, CellError> {
    let started = Instant::now();
    loop {
        match backup.step(pages)? {
            StepResult::Busy | StepResult::Locked if started.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(20));
            }
            StepResult::Busy | StepResult::Locked => {
                return Err(CellError::Conflict(
                    "another program is writing in this memory: try again in a moment".into(),
                ));
            }
            done => return Ok(done),
        }
    }
}

/// Nothing but the birth of the cell and its policy is in the log, and the
/// cell is not one that other devices hold.
fn untouched(conn: &Connection) -> Result<bool, CellError> {
    let written: i64 = conn.query_row(
        "SELECT COUNT(*) FROM ops WHERE kind NOT IN ('init', 'set_policy')",
        [],
        |r| r.get(0),
    )?;
    let shared: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'sync_shared'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(written == 0 && shared.is_none())
}

impl Cell {
    /// Copy this cell, as it stands, into the new file `dest`. The cell may
    /// be open and in use: what is copied is one consistent state. `dest` is
    /// one file, with no WAL beside it.
    ///
    /// # Errors
    /// [`CellError::Conflict`] when another process does not stop writing;
    /// [`CellError::Db`] on SQL failure.
    pub fn copy_to(&self, dest: &Path) -> Result<(), CellError> {
        let inner = self.lock()?;
        let mut copy = Connection::open(dest)?;
        {
            let backup = Backup::new(&inner.conn, &mut copy)?;
            step(&backup, -1)?;
        }
        drop(inner);
        copy.pragma_update(None, "journal_mode", "DELETE")?;
        copy.close().map_err(|(_, e)| CellError::from(e))
    }

    /// Whether nobody has written in this cell yet: no note was ever put in
    /// it, no proposal made, and no other device holds it. A cell whose
    /// notes were all deleted is NOT untouched: it has a history.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn untouched(&self) -> Result<bool, CellError> {
        untouched(&self.lock()?.conn)
    }

    /// The living notes a person would count: passages are parts of their
    /// document, and are not counted.
    ///
    /// # Errors
    /// [`CellError::Db`] on SQL failure.
    pub fn living_count(&self) -> Result<u64, CellError> {
        let n: i64 = self.lock()?.conn.query_row(
            "SELECT COUNT(*) FROM notes WHERE status != 'deleted' AND type != 'passage'",
            [],
            |r| r.get(0),
        )?;
        Ok(n.unsigned_abs())
    }

    /// Put the cell of the file `source` in the place of this one, which has
    /// to be untouched ([`Cell::untouched`]). Every clone of this cell, and
    /// every other process that has it open, sees the new content from its
    /// next read; the judge and the signer armed here stay.
    ///
    /// The look and the writing are one act: the write lock of the file is
    /// taken first, so a note another process writes meanwhile is either
    /// seen — and nothing is replaced — or waits for the end.
    ///
    /// # Errors
    /// [`CellError::Conflict`] when somebody has written in this cell, or
    /// does not stop writing; [`CellError::Db`] on SQL failure. Nothing is
    /// replaced then.
    pub fn replace_untouched(&self, source: &Path) -> Result<(), CellError> {
        let poisoned = |_| CellError::Db("write lock poisoned".into());
        let _embedding = self.embed_lock.lock().map_err(poisoned)?;
        let _writing = self.write_lock.lock().map_err(poisoned)?;
        let source = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut inner = self.lock()?;
        let name = inner.cell_name.clone();
        {
            let backup = Backup::new(&source, &mut inner.conn)?;
            // no page yet: this takes the write lock of the destination
            step(&backup, 0)?;
            // the connection is the backup's until it ends: a second one
            // looks, and with the lock held what it sees cannot change
            let look = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            if !untouched(&look)? {
                return Err(CellError::Conflict(format!(
                    "the memory `{name}` is not empty: nothing was replaced"
                )));
            }
            step(&backup, -1)?;
        }
        // a connection that knows nothing of what was there, and no cache of it
        let fresh = Connection::open(&self.path)?;
        configure(&fresh)?;
        inner.conn = fresh;
        inner.index = None;
        inner.progress = None;
        inner.graph = None;
        inner.graph_dirt = GraphDirt::default();
        inner.lang_hist = None;
        inner.lang_hist_dirty = false;
        inner.query_cache.clear();
        let hlc: Option<String> = inner
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'hlc'", [], |r| r.get(0))
            .optional()?;
        if let Some(hlc) = hlc.and_then(|s| Hlc::parse(&s).ok()) {
            inner.clock.restore(&hlc);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::format::{Note, ParseMode, parse};
    use crate::{Cell, CellError};

    fn note(n: u32, body: &str) -> Note {
        let id = ulid::Ulid::from_parts(1_700_000_000_000 + u64::from(n), u128::from(n));
        let text = format!(
            "---\nid: {id}\ntype: fact\ntitle: {body}\ncreated_at: 2026-01-01T00:00:00Z\n\
             updated_at: 2026-01-01T00:00:00Z\nsource: user\nconfidence: stated\nstatus: active\n\
             ---\n{body}\n"
        );
        parse(&text, ParseMode::Import).unwrap(/* t */).note
    }

    #[test]
    fn a_copy_takes_the_place_of_an_untouched_cell_with_its_history() {
        let dir = tempfile::Builder::new().prefix("engramma-test-").tempdir().unwrap(/* t */);
        let old = Cell::create_unjudged(&dir.path().join("a.sqlite"), "a", "user").unwrap(/* t */);
        let n = note(1, "uno");
        old.put_note(&n, "user").unwrap(/* t */);
        let patch = crate::cell::NotePatch {
            body: Some("uno, riscritto".into()),
            ..Default::default()
        };
        old.patch_note(&n.id, &patch, "user").unwrap(/* t */);
        let copy = dir.path().join("copy.sqlite");
        old.copy_to(&copy).unwrap(/* t */);

        let new = Cell::create_unjudged(&dir.path().join("b.sqlite"), "b", "user").unwrap(/* t */);
        // a second process, as the assistants are: its own connection
        let other = Cell::open_unjudged(&dir.path().join("b.sqlite")).unwrap(/* t */);
        assert!(new.untouched().unwrap(/* t */));
        new.replace_untouched(&copy).unwrap(/* t */);

        for cell in [&new, &other] {
            assert_eq!(
                cell.state_digest().unwrap(/* t */),
                old.state_digest().unwrap(/* t */)
            );
            // the version the patch left behind
            assert_eq!(cell.history(&n.id).unwrap(/* t */).len(), 1);
            assert!(!cell.untouched().unwrap(/* t */));
        }
        // it goes on from there, on both
        new.put_note(&note(4, "due"), "user").unwrap(/* t */);
        other.put_note(&note(5, "tre"), "user").unwrap(/* t */);
        assert_eq!(new.living_count().unwrap(/* t */), 3);
        assert!(new.verify().unwrap(/* t */).ok());
    }

    #[test]
    fn a_cell_somebody_wrote_in_is_never_replaced() {
        let dir = tempfile::Builder::new().prefix("engramma-test-").tempdir().unwrap(/* t */);
        let old = Cell::create_unjudged(&dir.path().join("a.sqlite"), "a", "user").unwrap(/* t */);
        old.put_note(&note(1, "uno"), "user").unwrap(/* t */);
        let copy = dir.path().join("copy.sqlite");
        old.copy_to(&copy).unwrap(/* t */);

        let new = Cell::create_unjudged(&dir.path().join("b.sqlite"), "b", "user").unwrap(/* t */);
        let other = Cell::open_unjudged(&dir.path().join("b.sqlite")).unwrap(/* t */);
        let mine = note(2, "mia");
        other.put_note(&mine, "user").unwrap(/* t */);
        other.delete_note(&mine.id, "user").unwrap(/* t */);
        let before = new.state_digest().unwrap(/* t */);
        assert!(matches!(
            new.replace_untouched(&copy),
            Err(CellError::Conflict(_))
        ));
        assert_eq!(new.state_digest().unwrap(/* t */), before);
        new.put_note(&note(3, "dopo"), "user").unwrap(/* t */);
        assert!(new.verify().unwrap(/* t */).ok());
    }
}
