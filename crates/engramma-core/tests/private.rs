// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: the files that hold keys are their owner's and nobody
//! else's (`engramma_core::private`). On Unix the proof is the mode, read
//! from the file. On Windows it is the access list, read by `icacls` from
//! inside the test — never by the code under test — in a folder the test
//! first opens to Everybody: there the control comes first (an ordinary
//! file of that folder IS open), or a refusal would prove nothing.

use std::io::Write as _;
use std::path::Path;

use engramma_core::private;

/// A test folder with OUR name (the shared stage's lesson: a killed run's
/// leftovers are tellable from every other process's).
fn folder() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* t */ "a fresh folder")
}

/// A file that is there is never rewritten: `create_new` answers
/// `AlreadyExists`, and the content is as it was.
#[test]
fn a_file_that_is_there_is_never_rewritten() {
    let dir = folder();
    let path = dir.path().join("device.key");
    private::create_new(&path)
        .expect(/* t */ "born")
        .write_all(b"the first seed")
        .expect(/* t */ "written");
    let why = private::create_new(&path).expect_err(/* t */ "it is there");
    assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists, "{why}");
    assert_eq!(
        std::fs::read(&path).expect(/* t */ "read"),
        b"the first seed"
    );
}

#[cfg(unix)]
mod on_unix {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    use super::*;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path)
            .expect(/* t */ "the metadata")
            .permissions()
            .mode()
            & 0o777
    }

    fn made(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .expect(/* t */ "the mode");
    }

    /// When the status of `path` changed last: a `chmod` moves it, a read
    /// does not.
    fn status_time(path: &Path) -> (i64, i64) {
        let meta = std::fs::metadata(path).expect(/* t */ "the metadata");
        (meta.ctime(), meta.ctime_nsec())
    }

    #[test]
    fn a_file_born_private_is_0600_whatever_came_before() {
        let dir = folder();
        let path = dir.path().join("device.key");
        private::create_new(&path)
            .expect(/* t */ "born")
            .write_all(b"a 32-byte seed")
            .expect(/* t */ "written");
        assert_eq!(mode(&path), 0o600, "no bit for group or others");
    }

    #[test]
    fn a_folder_born_private_is_0700_and_the_ones_there_stay_as_they_are() {
        let dir = folder();
        // an ancestor made the ordinary way keeps its mode
        let loose = dir.path().join("loose");
        std::fs::create_dir(&loose).expect(/* t */ "the folder");
        made(&loose, 0o755);
        let deep = loose.join("a").join("b");
        private::create_dir_all(&deep).expect(/* t */ "born");
        assert!(deep.is_dir());
        assert_eq!(mode(&deep), 0o700);
        assert_eq!(mode(&loose.join("a")), 0o700);
        assert_eq!(mode(&loose), 0o755, "a folder that is there is not touched");
    }

    #[test]
    fn tightening_writes_nothing_on_what_is_private_and_closes_what_is_loose() {
        let dir = folder();
        let file = dir.path().join("grants.db");
        std::fs::write(&file, b"the registry").expect(/* t */ "written");
        made(&file, 0o644);
        private::tighten_file(&file).expect(/* t */ "tightened");
        assert_eq!(mode(&file), 0o600, "a loose file is closed");
        // private already: nothing is written — the time of the last
        // change of its status does not move
        let changed = status_time(&file);
        private::tighten_file(&file).expect(/* t */ "tightened");
        assert_eq!(
            status_time(&file),
            changed,
            "nothing was written on a private file"
        );
        let stage = dir.path().join("stage");
        std::fs::create_dir(&stage).expect(/* t */ "the folder");
        made(&stage, 0o755);
        private::tighten_dir(&stage).expect(/* t */ "tightened");
        assert_eq!(mode(&stage), 0o700, "and a loose folder");
    }

    /// On Unix `prepare_root` IS `create_dir_all`: the mode of a root that
    /// is there does not change — not even to close it.
    #[test]
    fn prepare_root_leaves_the_mode_of_a_root_that_is_there() {
        let dir = folder();
        let root = dir.path().join("memory");
        std::fs::create_dir_all(&root).expect(/* t */ "the root");
        for before in [0o777, 0o755, 0o700] {
            made(&root, before);
            private::prepare_root(&root).expect(/* t */ "prepared");
            assert_eq!(mode(&root), before, "the mode of a root that is there");
        }
        // and one that is missing is born, as `create_dir_all` makes it
        let born = dir.path().join("born");
        private::prepare_root(&born).expect(/* t */ "prepared");
        assert!(born.is_dir());
    }
}

#[cfg(windows)]
mod on_windows {
    use std::process::Command;

    use super::*;

    /// The account "Everybody", by its SID: never by its name, which
    /// changes with the language of Windows. To `icacls` a SID is written
    /// with a `*` before it.
    const EVERYBODY: &str = "*S-1-1-0";

    /// Let every account read `folder` and what will be born in it.
    fn open_to_everybody(folder: &Path) {
        grant(folder, "(OI)(CI)R");
    }

    fn grant(folder: &Path, what: &str) {
        let grant = format!("{EVERYBODY}:{what}");
        let out = Command::new("icacls")
            .arg(folder)
            .args(["/grant", grant.as_str()])
            .output()
            .expect(/* t */ "icacls");
        assert!(
            out.status.success(),
            "icacls could not open {}: {}{}",
            folder.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A folder open to Everybody, in a folder of this test.
    fn open_folder(inside: &Path) -> std::path::PathBuf {
        let open = inside.join("open");
        std::fs::create_dir(&open).expect(/* t */ "the folder");
        open_to_everybody(&open);
        open
    }

    /// The access lists of one test, read by `icacls` — never by the code
    /// under test. `icacls <path> /save <file>` writes a list as SDDL,
    /// where an account is its SID or the abbreviation of a well-known one
    /// (`WD` is Everybody): never a name.
    struct Lists {
        saved: std::path::PathBuf,
    }

    impl Lists {
        fn in_folder(inside: &Path) -> Self {
            Self {
                saved: inside.join("lists.txt"),
            }
        }

        /// The list of `path` as `icacls` saved it.
        fn sddl(&self, path: &Path) -> String {
            let out = Command::new("icacls")
                .arg(path)
                .arg("/save")
                .arg(&self.saved)
                .output()
                .expect(/* t */ "icacls");
            assert!(
                out.status.success(),
                "icacls could not read {}: {}{}",
                path.display(),
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let bytes = std::fs::read(&self.saved).expect(/* t */ "the saved list");
            std::fs::remove_file(&self.saved).expect(/* t */ "the saved list goes");
            // UTF-16, with or without its mark, or the code page of the
            // console: an SDDL is ASCII, so what is left without the zeros
            // is its text
            let text: String = bytes
                .iter()
                .filter(|byte| byte.is_ascii() && **byte != 0)
                .map(|byte| char::from(*byte))
                .collect();
            assert!(
                text.contains("D:") && text.contains('('),
                "icacls saved no list this reader understands: {text:?}"
            );
            text
        }

        /// Does the list of `path` name Everybody, or one of the other
        /// groups every account is in (Authenticated Users, Users)?
        fn everybody(&self, path: &Path) -> bool {
            let sddl = self.sddl(path);
            [";;;WD)", ";;;AU)", ";;;BU)"]
                .iter()
                .any(|group| sddl.contains(group))
        }
    }

    #[test]
    fn in_a_folder_anybody_can_read_an_ordinary_file_is_open_and_a_private_one_is_not() {
        let dir = folder();
        let open = open_folder(dir.path());
        let lists = Lists::in_folder(dir.path());
        // the control: a file made the ordinary way inherits, and
        // Everybody reads it — or this reader reads nothing
        let ordinary = open.join("ordinary.txt");
        std::fs::write(&ordinary, b"anyone").expect(/* t */ "written");
        assert!(
            lists.everybody(&ordinary),
            "the control: an ordinary file of an open folder is open"
        );
        let kept = open.join("device.key");
        private::create_new(&kept)
            .expect(/* t */ "born")
            .write_all(b"a 32-byte seed")
            .expect(/* t */ "written");
        assert!(
            !lists.everybody(&kept),
            "a file of `create_new` names Everybody"
        );
    }

    #[test]
    fn a_folder_tightened_takes_everybody_off_what_is_already_inside() {
        let dir = folder();
        let open = open_folder(dir.path());
        let lists = Lists::in_folder(dir.path());
        // a child that inherited
        let child = open.join("child");
        std::fs::write(&child, b"inherited").expect(/* t */ "written");
        assert!(lists.everybody(&child), "the control: the child inherited");
        private::tighten_dir(&open).expect(/* t */ "tightened");
        assert!(!lists.everybody(&open), "the folder is private");
        assert!(
            !lists.everybody(&child),
            "and the child that inherited is too"
        );
    }

    /// The four cases of `prepare_root`: missing (born private), private
    /// (untouched), open and empty or already the root of a memory
    /// (tightened), open and holding other things (refused, and its list
    /// is the same after as before).
    #[test]
    fn prepare_root_makes_a_root_private_and_leaves_what_it_must_not_touch() {
        let dir = folder();
        let open = open_folder(dir.path());
        let lists = Lists::in_folder(dir.path());
        assert!(lists.everybody(&open), "the control: the folder is open");

        // 1. missing: born private, whoever may read its parent
        let born = open.join("memory");
        private::prepare_root(&born).expect(/* t */ "prepared");
        assert!(born.is_dir());
        assert!(!lists.everybody(&born), "a root that is born is private");

        // 2. there and private: nothing is written
        let before = lists.sddl(&born);
        private::prepare_root(&born).expect(/* t */ "prepared");
        assert_eq!(lists.sddl(&born), before, "a private root is not touched");

        // 3. there, open, and empty
        let empty = open.join("empty");
        std::fs::create_dir(&empty).expect(/* t */ "the folder");
        assert!(
            lists.everybody(&empty),
            "the control: an empty folder of an open one is open"
        );
        private::prepare_root(&empty).expect(/* t */ "prepared");
        assert!(!lists.everybody(&empty), "an empty folder is made private");

        // 3. again: there, open, and already the root of a memory — its
        // device key is in it — with other files beside
        let memory = open.join("memory-with-keys");
        std::fs::create_dir(&memory).expect(/* t */ "the folder");
        std::fs::write(memory.join("device.key"), b"a 32-byte seed").expect(/* t */ "written");
        std::fs::write(memory.join("other.txt"), b"something else").expect(/* t */ "written");
        assert!(lists.everybody(&memory), "the control: the root is open");
        private::prepare_root(&memory).expect(/* t */ "prepared");
        assert!(
            !lists.everybody(&memory),
            "the root of a memory is made private"
        );
        assert!(
            !lists.everybody(&memory.join("device.key")),
            "and what is in it, and inherited"
        );
        assert!(memory.join("other.txt").is_file(), "and nothing is removed");

        // 4. there, open, and holding other things: refused, and nothing
        // is touched
        let theirs = open.join("theirs");
        std::fs::create_dir(&theirs).expect(/* t */ "the folder");
        std::fs::write(theirs.join("notes.txt"), b"somebody's notes")
            .expect(/* t */ "written");
        let before = lists.sddl(&theirs);
        let why = private::prepare_root(&theirs).expect_err(/* t */ "refused");
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");
        assert!(
            why.to_string()
                .contains("other accounts of this computer can open this folder"),
            "said in words: {why}"
        );
        assert_eq!(
            lists.sddl(&theirs),
            before,
            "the list is the same after as before"
        );
        assert!(theirs.join("notes.txt").is_file(), "and nothing is removed");
    }

    /// A list of its own, on a file that came from elsewhere, survives the
    /// restriction of the folder: the files that hold keys, and the journal
    /// SQLite would open again, are tightened one by one — in a root that is
    /// private already too.
    #[test]
    fn a_key_or_a_journal_open_on_its_own_is_closed_with_the_root() {
        let dir = folder();
        let lists = Lists::in_folder(dir.path());
        let root = dir.path().join("memory");
        private::prepare_root(&root).expect(/* t */ "prepared");
        for inside in [".agent-keys", "cells"] {
            std::fs::create_dir(root.join(inside)).expect(/* t */ "the folder");
        }
        let names = [
            "device.key",
            "grants.db-journal",
            "oauth.db-wal",
            "devices.db",
            ".agent-keys/one",
            "cells/personal.sqlite",
        ];
        for name in names {
            let path = root.join(name);
            std::fs::write(&path, b"a key").expect(/* t */ "written");
            grant(&path, "R");
            assert!(lists.everybody(&path), "the control: {name} is open");
        }
        private::prepare_root(&root).expect(/* t */ "prepared");
        for name in names {
            assert!(!lists.everybody(&root.join(name)), "{name} is still open");
        }
    }

    /// Anybody's folder may hold something called `cells`: it is not the
    /// root of a memory for that, and is not touched.
    #[test]
    fn a_name_alone_does_not_make_a_folder_a_memory() {
        let dir = folder();
        let open = open_folder(dir.path());
        let lists = Lists::in_folder(dir.path());
        std::fs::write(open.join("cells"), b"a sheet").expect(/* t */ "written");
        let before = lists.sddl(&open);
        let why = private::prepare_root(&open).expect_err(/* t */ "refused");
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied, "{why}");
        std::fs::remove_file(open.join("cells")).expect(/* t */ "removed");
        std::fs::create_dir(open.join("cells")).expect(/* t */ "the folder");
        private::prepare_root(&open).expect_err(/* t */ "refused: no cell inside");
        assert_eq!(lists.sddl(&open), before, "nothing was touched");
    }

    /// The registry opens in a folder anybody can read — and leaves it
    /// private: its file, and a file made afterwards in the root, as the
    /// journal will be (on Windows SQLite gives the journal the list of
    /// the FOLDER).
    #[test]
    fn the_registry_opens_in_an_open_folder_and_leaves_it_private() {
        let dir = folder();
        let open = open_folder(dir.path());
        let lists = Lists::in_folder(dir.path());
        assert!(lists.everybody(&open), "the control: the folder is open");
        let registry =
            engramma_core::GrantRegistry::open(&open).expect(/* t */ "the registry");
        // closed before the list is read: `icacls` must be able to open it
        drop(registry);
        assert!(!lists.everybody(&open), "the root is private");
        assert!(
            !lists.everybody(&open.join("grants.db")),
            "the registry is private"
        );
        // what SQLite will make beside it inherits the folder: so must an
        // ordinary file made now
        let later = open.join("later");
        std::fs::write(&later, b"made afterwards").expect(/* t */ "written");
        assert!(
            !lists.everybody(&later),
            "a file made afterwards inherits a private list"
        );
        // and the journal itself, while a write is open
        let conn = rusqlite::Connection::open(open.join("grants.db")).expect(/* t */ "opened");
        conn.execute_batch(
            "BEGIN IMMEDIATE; CREATE TABLE probe (x); INSERT INTO probe VALUES (1);",
        )
        .expect(/* t */ "a write under way");
        let journal = open.join("grants.db-journal");
        assert!(journal.is_file(), "the control: SQLite has its journal");
        assert!(!lists.everybody(&journal), "the journal is private");
        conn.execute_batch("ROLLBACK").expect(/* t */ "undone");
    }
}
