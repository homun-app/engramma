// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: the folder a person hands over (`src/delivery.rs`,
//! included here: the binary's own unit tests do not compile on Windows
//! yet). What is refused is refused on every system; what only Windows has
//! — junctions, short names, hidden files, a writer that shuts others out —
//! has its own tests.

use std::fs;
use std::io::Read as _;
use std::path::Path;

#[path = "../src/delivery.rs"]
mod delivery;

use delivery::{Folder, Identity, Refusal, available, facts};

fn stage() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect("a fresh folder")
}

fn denied(folder: &Folder, name: &str) {
    assert_eq!(
        folder.file(name).map(|_| ()),
        Err(Refusal::Denied),
        "{name}"
    );
    assert_eq!(folder.look(name), None, "{name}");
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) {
    std::os::unix::fs::symlink(to, at).expect("a link");
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) {
    if to.is_dir() {
        std::os::windows::fs::symlink_dir(to, at).expect("a link");
    } else {
        std::os::windows::fs::symlink_file(to, at).expect("a link");
    }
}

#[test]
fn a_file_of_the_folder_is_read_and_nothing_else_is() {
    let dir = stage();
    let at = dir.path().join("handed");
    fs::create_dir(&at).expect("folder");
    fs::write(at.join("march.pdf"), "march").expect("file");
    fs::write(at.join("perché è così.txt"), "accents").expect("file");
    fs::write(dir.path().join("outside.pdf"), "outside").expect("file");
    fs::create_dir(at.join("inner.pdf")).expect("folder");
    fs::write(at.join("inner.pdf").join("deep.pdf"), "deep").expect("file");
    link(&dir.path().join("outside.pdf"), &at.join("link.pdf"));
    fs::write(at.join("one.pdf"), "two names").expect("file");
    fs::hard_link(at.join("one.pdf"), at.join("two.pdf")).expect("a second name");

    let folder = Folder::open(&at).expect("the folder");
    let mut text = String::new();
    folder
        .file("march.pdf")
        .expect("march")
        .read_to_string(&mut text)
        .expect("read");
    assert_eq!(text, "march");
    assert_eq!(folder.look("march.pdf"), Some(5));
    assert!(folder.file("perché è così.txt").is_ok());
    for name in [
        "",
        ".",
        "..",
        "../outside.pdf",
        "..\\outside.pdf",
        "inner.pdf",
        "inner.pdf/deep.pdf",
        "inner.pdf\\deep.pdf",
        "march.pdf:stream",
        "march.pdf\0",
        "missing.pdf",
        "link.pdf",
        "one.pdf",
        "two.pdf",
        at.join("march.pdf").to_str().expect("utf-8"),
    ] {
        denied(&folder, name);
    }
}

#[test]
fn a_link_to_a_folder_is_not_the_folder() {
    let dir = stage();
    let at = dir.path().join("handed");
    fs::create_dir(&at).expect("folder");
    link(&at, &dir.path().join("link"));
    assert!(Folder::open(&dir.path().join("link")).is_err());
    fs::write(dir.path().join("file"), "").expect("file");
    assert!(Folder::open(&dir.path().join("file")).is_err());
    assert!(Folder::open(&dir.path().join("missing")).is_err());
}

#[test]
fn another_folder_under_the_same_path_is_another_folder() {
    let dir = stage();
    let at = dir.path().join("handed");
    fs::create_dir(&at).expect("folder");
    fs::write(at.join("a.txt"), "first").expect("file");
    let first = Folder::open(&at).expect("the folder");
    assert_eq!(
        first.identity(),
        Folder::open(&at).expect("again").identity()
    );
    fs::rename(&at, dir.path().join("moved")).expect("moved away");
    fs::create_dir(&at).expect("another");
    fs::write(at.join("a.txt"), "second").expect("file");
    let second = Folder::open(&at).expect("the other");
    assert_ne!(first.identity(), second.identity());
    assert!(first.identity().same_volume(&second.identity()));
    // the one held open is still the one of before
    let mut text = String::new();
    first
        .file("a.txt")
        .expect("a")
        .read_to_string(&mut text)
        .expect("read");
    assert_eq!(text, "first");
}

#[test]
fn what_is_written_while_it_is_open_shows() {
    let dir = stage();
    let path = dir.path().join("a.txt");
    fs::write(&path, "one").expect("file");
    let file = fs::File::open(&path).expect("open");
    let before = facts(&file).expect("facts");
    assert!(before.regular && before.links == 1 && before.len == 3);
    assert_eq!(before, facts(&file).expect("facts"));
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(&path, "two").expect("written");
    assert_ne!(before.stamp, facts(&file).expect("facts").stamp);
}

#[test]
fn an_identity_saved_before_windows_is_read_and_written_the_same() {
    let old = r#"{"dev":16777234,"ino":42}"#;
    let id: Identity = serde_json::from_str(old).expect("read");
    assert_eq!(serde_json::to_string(&id).expect("written"), old);
    let wide = r#"{"dev":1,"ino":2,"ino_high":3}"#;
    let id: Identity = serde_json::from_str(wide).expect("read");
    assert_eq!(serde_json::to_string(&id).expect("written"), wide);
}

#[test]
fn the_room_left_is_told() {
    let dir = stage();
    assert!(available(dir.path()).expect("the room") > 0);
    assert!(available(&dir.path().join("missing")).is_err());
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::process::Command;

    fn run(program: &str, args: &[&str]) {
        let out = Command::new(program).args(args).output().expect(program);
        assert!(out.status.success(), "{program} {args:?}: {out:?}");
    }

    #[test]
    fn a_junction_is_a_link() {
        let dir = stage();
        let at = dir.path().join("handed");
        fs::create_dir(&at).expect("folder");
        let junction = dir.path().join("junction");
        run(
            "cmd.exe",
            &[
                "/c",
                "mklink",
                "/J",
                junction.to_str().expect("utf-8"),
                at.to_str().expect("utf-8"),
            ],
        );
        assert!(Folder::open(&junction).is_err());
        let above = Folder::open(dir.path()).expect("the folder");
        denied(&above, "junction");
        // a file that is a link is refused for being one, even to a file of
        // the same folder
        fs::write(dir.path().join("a.txt"), "x").expect("file");
        link(&dir.path().join("a.txt"), &dir.path().join("link.txt"));
        assert!(above.file("a.txt").is_ok());
        denied(&above, "link.txt");
    }

    #[test]
    fn a_file_answers_only_to_its_own_name() {
        let dir = stage();
        fs::write(dir.path().join("a long march report.pdf"), "x").expect("file");
        let folder = Folder::open(dir.path()).expect("the folder");
        denied(&folder, "A LONG MARCH REPORT.PDF");
        denied(&folder, "a long march report.pdf.");
        denied(&folder, "a long march report.pdf ");
        // the short form, where the volume makes one
        let path: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(
            dir.path().join("a long march report.pdf").as_os_str(),
        )
        .chain([0])
        .collect();
        let mut short = [0_u16; 1024];
        // SAFETY: the path ends with a NUL and the buffer is as long as said.
        let length = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
                path.as_ptr(),
                short.as_mut_ptr(),
                1024,
            )
        } as usize;
        let short = std::ffi::OsString::from_wide(&short[..length]);
        let short = Path::new(&short).file_name().expect("a name").to_str();
        let short = short.expect("utf-8");
        println!("short name: {short}");
        if short != "a long march report.pdf" {
            denied(&folder, short);
        }
        assert!(folder.file("a long march report.pdf").is_ok());
    }

    #[test]
    fn a_hidden_file_is_not_offered() {
        let dir = stage();
        let path = dir.path().join("~$report.docx");
        fs::write(&path, "the lock of an editor").expect("file");
        let folder = Folder::open(dir.path()).expect("the folder");
        assert!(folder.file("~$report.docx").is_ok());
        run("attrib.exe", &["+H", path.to_str().expect("utf-8")]);
        denied(&folder, "~$report.docx");
    }

    #[test]
    fn a_file_being_written_is_busy_and_one_being_read_is_not_written() {
        let dir = stage();
        let path = dir.path().join("a.txt");
        fs::write(&path, "one").expect("file");
        let folder = Folder::open(dir.path()).expect("the folder");
        let writer = fs::File::options().append(true).open(&path).expect("open");
        assert_eq!(folder.file("a.txt").map(|_| ()), Err(Refusal::Busy));
        // it is in the list all the same: it is a file of the folder
        assert_eq!(folder.look("a.txt"), Some(3));
        drop(writer);

        let mut reading = folder.file("a.txt").expect("free again");
        assert!(fs::File::options().append(true).open(&path).is_err());
        // an editor that saves by putting a new file in its place may
        fs::write(dir.path().join("new"), "two").expect("file");
        fs::rename(dir.path().join("new"), &path).expect("replaced");
        let mut text = String::new();
        reading.read_to_string(&mut text).expect("read");
        assert_eq!(text, "one");
        // a program that shares with nobody
        let _alone = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .expect("alone");
        assert_eq!(folder.file("a.txt").map(|_| ()), Err(Refusal::Busy));
    }

    #[test]
    fn a_mark_on_a_file_is_not_a_write() {
        let dir = stage();
        let path = dir.path().join("a.txt");
        fs::write(&path, "one").expect("file");
        let folder = Folder::open(dir.path()).expect("the folder");
        let file = folder.file("a.txt").expect("a");
        let before = facts(&file).expect("facts");
        std::thread::sleep(std::time::Duration::from_millis(50));
        run("attrib.exe", &["+A", "+R", path.to_str().expect("utf-8")]);
        assert_eq!(before, facts(&file).expect("facts"));
        drop(file);
        run("attrib.exe", &["-R", path.to_str().expect("utf-8")]);
    }

    /// Only the right to read, as a folder shared with this account has.
    #[test]
    fn a_folder_one_may_only_read_is_enough() {
        let dir = stage();
        let at = dir.path().join("handed");
        fs::create_dir(&at).expect("folder");
        fs::write(at.join("a.txt"), "one").expect("file");
        let who = Command::new("whoami.exe").output().expect("whoami").stdout;
        let who = String::from_utf8(who).expect("utf-8");
        let path = at.to_str().expect("utf-8");
        let grant = format!("{}:(OI)(CI)(R)", who.trim());
        // on the folder alone: the file inherits it. Given to the file too,
        // the flags of a folder would leave it with no right at all
        run("icacls.exe", &[path, "/inheritance:r", "/grant:r", &grant]);
        // Administrators and SYSTEM, by their numbers: the account of a
        // runner is an administrator, and would have everything
        let others = ["*S-1-5-32-544", "*S-1-5-18"];
        run("icacls.exe", &[path, "/remove:g", others[0], others[1]]);
        let any_program = fs::read_to_string(at.join("a.txt"));
        let written = fs::write(at.join("b.txt"), "two");
        let folder = Folder::open(&at).map(|f| f.file("a.txt").map(|_| ()));
        run("icacls.exe", &[path, "/reset", "/T"]);
        assert_eq!(any_program.expect("any program reads it"), "one");
        assert!(written.is_err(), "the folder is not read-only");
        assert_eq!(folder.expect("the folder"), Ok(()));
    }

    #[test]
    fn the_root_of_a_drive_is_a_folder() {
        let dir = stage();
        let whole = dir.path().canonicalize().expect("the long form");
        let root = whole.ancestors().last().expect("a root");
        let root = Folder::open(root).expect("the root");
        let inner = Folder::open(dir.path()).expect("the folder");
        assert!(root.identity().same_volume(&inner.identity()));
        assert_ne!(root.identity(), inner.identity());
    }

    /// A USB stick: its root has no number, and a new folder can take the
    /// place, on the disk, of one that was deleted. `windows.yml` makes the
    /// drive and names it.
    #[test]
    fn a_fat_drive_tells_its_folders_apart() {
        let Some(root) = std::env::var_os("ENGRAMMA_TEST_FAT") else {
            println!("no FAT drive given: not tried");
            return;
        };
        let root = Path::new(&root);
        fs::write(root.join("a.txt"), "one").expect("file");
        let whole = Folder::open(root).expect("the root");
        assert!(whole.file("a.txt").is_ok());
        assert_eq!(whole.look("a.txt"), Some(3));

        let at = root.join("handed");
        fs::create_dir(&at).expect("folder");
        fs::write(at.join("a.txt"), "two").expect("file");
        let first = Folder::open(&at).expect("the folder");
        assert!(first.file("a.txt").is_ok());
        let known = first.identity();
        assert_ne!(known, whole.identity());
        assert_eq!(known, Folder::open(&at).expect("again").identity());
        drop(first);
        fs::remove_dir_all(&at).expect("deleted");
        std::thread::sleep(std::time::Duration::from_millis(100));
        fs::create_dir(&at).expect("another");
        assert_ne!(known, Folder::open(&at).expect("the other").identity());
        assert!(available(root).expect("the room") > 0);
    }

    #[test]
    fn a_path_longer_than_260_characters_is_a_folder_too() {
        let dir = stage();
        let mut at = dir.path().canonicalize().expect("the long form");
        for _ in 0..6 {
            at.push("a folder with a name of about fifty characters, more");
        }
        fs::create_dir_all(&at).expect("folders");
        fs::write(at.join("a.txt"), "deep").expect("file");
        let folder = Folder::open(&at).expect("the folder");
        assert!(folder.file("a.txt").is_ok());
        assert!(available(&at).expect("the room") > 0);
    }
}
