// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: `engramma self update` on Windows, without the installer
//! of the release.
//!
//! **Why not the installer.** axoupdater puts `engramma.exe` aside and only
//! then runs cargo-dist's PowerShell installer, which downloads: a computer
//! that is turned off in between is left without the command. That installer
//! compares no sha256 (the shell one does, 0.34), writes the programs one
//! over the other — a running one cannot be written over — and does not go
//! back when the second fails. Two programs are to change together here:
//! `engramma.exe` and `engramma-background.exe`.
//!
//! **What this does.** Everything that can fail comes first, in a folder of
//! its own beside the programs ([`STAGE`]): the archive, its sha256, the two
//! programs, and the new one started once to say its version. Then two
//! renames each: Windows lets a running program be renamed, not written
//! over. If one fails, those done are undone. `engramma.exe` is the last:
//! its version is what the next update looks at, so an update stopped in the
//! middle is simply run again.
//!
//! What is left open is the instant between the two renames of
//! `engramma.exe`, with nothing to wait for in between.

use std::io::{Cursor, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The programs, in the order they change.
pub(super) const PROGRAMS: [&str; 2] = ["engramma-background.exe", "engramma.exe"];
/// The folder of an update, beside the programs.
pub(super) const STAGE: &str = ".engramma-update";
/// The lock in it: one update at a time.
const LOCK: &str = "lock";
/// The start of the name a program that was replaced waits in the stage
/// with, until nobody runs it.
const OLD: &str = "old-";
/// More than a program of ours will ever be.
const LARGEST: u64 = 512 * 1024 * 1024;

/// The archive of a release for this computer. Its address is made of what
/// this binary knows and of a tag that spells a version: never of an address
/// read in the list, which may come from a file of the cache. `api` is the
/// tests' base, when they set theirs.
pub(super) fn archive_of(tag: &str, api: Option<&str>) -> Option<String> {
    use super::releases::{APP, RELEASES};
    let tag = tag.trim();
    super::releases::version_of_tag(tag)?;
    let base = api.unwrap_or(RELEASES);
    Some(format!(
        "{base}/download/{tag}/{APP}-{}-pc-windows-msvc.zip",
        std::env::consts::ARCH
    ))
}

/// The body of an address, whole.
#[cfg(windows)]
pub(super) fn fetch(url: &str) -> Result<Vec<u8>, String> {
    let mut response = ureq::get(url)
        .config()
        // the redirects too; the tests alone speak with the loopback
        .https_only(super::github::test_api().is_none())
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        // a slow line is let finish; one that stopped is not waited for ever
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .user_agent(format!("engramma/{}", super::VERSION))
        .build()
        .call()
        .map_err(|e| format!("{url}: {e}"))?;
    response
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|e| format!("{url}: {e}"))
}

/// Refuse an archive that is not the one its `.sha256` is for
/// (`<hash> *<name>`, as `sha256sum` writes it).
pub(super) fn verify(archive: &[u8], sum: &[u8]) -> Result<(), String> {
    let said = String::from_utf8_lossy(sum);
    let wanted = said.split_whitespace().next().unwrap_or_default();
    if wanted.len() != 64 || !wanted.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("the release has no readable sha256 for it".into());
    }
    let found = hex(archive);
    if !found.eq_ignore_ascii_case(wanted) {
        return Err(format!(
            "its sha256 is {found}, the release says {wanted}: not installed"
        ));
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The folder of one update, held while it lasts.
pub(super) struct Stage {
    dir: PathBuf,
    lock: Option<std::fs::File>,
    /// An old program could not go back to its place: it stays in here.
    keep: std::cell::Cell<bool>,
}

impl Stage {
    /// Open the stage beside the programs in `bin`, empty of what an update
    /// that was stopped left there.
    pub fn open(bin: &Path) -> Result<Self, String> {
        let dir = bin.join(STAGE);
        let said = |e: std::io::Error| format!("{}: {e}", dir.display());
        std::fs::create_dir_all(&dir).map_err(said)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(LOCK))
            .map_err(said)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err("another update is running: let it finish".into());
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(said(e)),
        }
        let stage = Self {
            dir,
            lock: Some(lock),
            keep: std::cell::Cell::new(false),
        };
        stage.put_back(bin)?;
        stage.sweep();
        Ok(stage)
    }

    /// A program missing from its place, whose old one waits here, goes back
    /// before anything is swept: an update was stopped between two renames,
    /// or could not undo one.
    fn put_back(&self, bin: &Path) -> Result<(), String> {
        for name in PROGRAMS {
            let place = bin.join(name);
            // the last one put aside: names are taken in order
            let Some(old) = (1..)
                .map(|n| self.old(n, name))
                .take_while(|old| old.exists())
                .last()
            else {
                continue;
            };
            if !place.exists() {
                rename(&old, &place)
                    .map_err(|e| format!("{} could not go back: {e}", place.display()))?;
            }
        }
        Ok(())
    }

    fn old(&self, n: u32, name: &str) -> PathBuf {
        self.dir.join(format!("{OLD}{n}-{name}"))
    }

    /// Take away all but the lock. What a running program is made of stays,
    /// for the next time.
    fn sweep(&self) {
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if entry.file_name() != LOCK {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// The programs out of the archive, whole and on the disk.
    pub fn unpack(&self, archive: &[u8]) -> Result<(), String> {
        let mut zip = zip::ZipArchive::new(Cursor::new(archive))
            .map_err(|e| format!("the archive cannot be read: {e}"))?;
        for name in PROGRAMS {
            let entry = zip
                .by_name(name)
                .map_err(|e| format!("{name} is not in the archive: {e}"))?;
            let mut bytes = Vec::new();
            entry
                .take(LARGEST)
                .read_to_end(&mut bytes)
                .map_err(|e| format!("{name} in the archive: {e}"))?;
            if bytes.len() as u64 == LARGEST {
                return Err(format!("{name} in the archive is too large"));
            }
            let to = self.dir.join(name);
            std::fs::File::create(&to)
                .and_then(|mut file| {
                    file.write_all(&bytes)?;
                    file.sync_all()
                })
                .map_err(|e| format!("{}: {e}", to.display()))?;
        }
        Ok(())
    }

    /// The new `engramma.exe` starts on this computer, and is the version
    /// the release says.
    #[cfg(windows)]
    pub fn answers(&self, version: &str) -> Result<(), String> {
        let new = self.dir.join(PROGRAMS[1]);
        let out = std::process::Command::new(&new)
            .arg("--version")
            .env(super::NO_CHECK, "1")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("the new engramma does not start: {e}"))?;
        let said = String::from_utf8_lossy(&out.stdout);
        if !out.status.success() || said.split_whitespace().nth(1) != Some(version) {
            return Err(format!(
                "the new engramma should be {version} and says {:?}",
                said.trim()
            ));
        }
        Ok(())
    }

    /// Put the new programs in `bin` in the place of the old ones, or leave
    /// the old ones there. Back come the old ones, where they wait.
    pub fn swap(&self, bin: &Path) -> Result<Vec<PathBuf>, String> {
        self.swap_with(bin, &mut rename)
    }

    fn swap_with(
        &self,
        bin: &Path,
        rename: &mut dyn FnMut(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<Vec<PathBuf>, String> {
        // the renames done, to be undone from the last
        let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut old = Vec::new();
        for name in PROGRAMS {
            let place = bin.join(name);
            let mut steps = Vec::new();
            if place.exists() {
                let aside = self.free(name);
                old.push(aside.clone());
                steps.push((place.clone(), aside));
            }
            steps.push((self.dir.join(name), place));
            for (from, to) in steps {
                let Err(why) = rename(&from, &to) else {
                    done.push((from, to));
                    continue;
                };
                let mut said = format!("{} could not be replaced: {why}", bin.join(name).display());
                for (from, to) in done.iter().rev() {
                    if let Err(e) = rename(to, from) {
                        self.keep.set(true);
                        said.push_str(&format!(
                            "\n  and {} could not go back to {} ({e}): move it there by hand",
                            to.display(),
                            from.display()
                        ));
                    }
                }
                return Err(said);
            }
        }
        Ok(old)
    }

    /// A name in the stage nobody has: an old program may still be running
    /// from the last one.
    fn free(&self, name: &str) -> PathBuf {
        (1..)
            .map(|n| self.old(n, name))
            .find(|path| !path.exists())
            .unwrap_or_else(|| self.dir.join(name))
    }
}

impl Drop for Stage {
    /// The folder goes, unless a program in it is still running.
    fn drop(&mut self) {
        if self.keep.get() {
            return;
        }
        self.sweep();
        drop(self.lock.take());
        let _ = std::fs::remove_file(self.dir.join(LOCK));
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// `ERROR_SHARING_VIOLATION`: another process has the file open. It is not
/// [`std::io::ErrorKind::PermissionDenied`].
const IN_USE: i32 = 32;

/// A rename that waits a moment, as [`patiently`].
pub(super) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    patiently(|| std::fs::rename(from, to))
}

/// Try again for a moment while someone looks at a program just written or
/// just run, as an antivirus does: two seconds at most, then its error.
pub(super) fn patiently(mut act: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match act() {
            Err(e)
                if (e.kind() == std::io::ErrorKind::PermissionDenied
                    || e.raw_os_error() == Some(IN_USE))
                    && tries < 20 =>
            {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

/// The receipt of the installer, brought to the version that is there now;
/// the rest of it stays.
pub(super) fn note_version(receipt: &Path, version: &str) -> Result<(), String> {
    let said = |e: String| format!("{}: {e}", receipt.display());
    let text = std::fs::read_to_string(receipt).map_err(|e| said(e.to_string()))?;
    let mut json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| said(e.to_string()))?;
    json["version"] = version.into();
    crate::service::write_atomic(receipt, &json.to_string()).map_err(|e| said(e.message))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with the two old programs, and a stage with the two new.
    fn staged() -> (tempfile::TempDir, PathBuf, Stage) {
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).unwrap(/* t */);
        for name in PROGRAMS {
            std::fs::write(bin.join(name), format!("old {name}")).unwrap(/* t */);
        }
        let stage = Stage::open(&bin).unwrap(/* t */);
        stage.unpack(&archive(&PROGRAMS)).unwrap(/* t */);
        (tmp, bin, stage)
    }

    /// A program open elsewhere for an instant is waited for; an error that
    /// no wait can mend comes back at once.
    #[test]
    fn a_program_someone_looks_at_is_waited_for() {
        for passing in [
            std::io::Error::from_raw_os_error(IN_USE),
            std::io::ErrorKind::PermissionDenied.into(),
        ] {
            let mut refusals = vec![passing];
            patiently(|| refusals.pop().map_or(Ok(()), Err)).unwrap(/* t */);
        }
        let mut calls = 0;
        let gone = patiently(|| {
            calls += 1;
            Err(std::io::ErrorKind::NotFound.into())
        });
        assert_eq!(
            gone.unwrap_err(/* t */).kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(calls, 1);
    }

    fn archive(names: &[&str]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in names {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap(/* t */);
            zip.write_all(format!("new {name}").as_bytes()).unwrap(/* t */);
        }
        zip.finish().unwrap(/* t */).into_inner()
    }

    fn all(bin: &Path, age: &str) -> bool {
        PROGRAMS.iter().all(|name| {
            std::fs::read_to_string(bin.join(name)).ok() == Some(format!("{age} {name}"))
        })
    }

    #[test]
    fn both_programs_change_and_nothing_is_left() {
        let (_tmp, bin, stage) = staged();
        assert_eq!(stage.swap(&bin).unwrap(/* t */).len(), 2);
        assert!(all(&bin, "new"));
        drop(stage);
        assert!(!bin.join(STAGE).exists(), "the stage is gone");
    }

    #[test]
    fn a_rename_that_fails_leaves_both_old_programs() {
        // four renames: whichever fails, the pair is the old one
        for failing in 0..4 {
            let (_tmp, bin, stage) = staged();
            let mut n = 0;
            let error = stage
                .swap_with(&bin, &mut |from, to| {
                    n += 1;
                    if n == failing + 1 {
                        return Err(std::io::Error::other("held"));
                    }
                    std::fs::rename(from, to)
                })
                .unwrap_err(/* t */);
            assert!(error.contains("held"), "{error}");
            assert!(!error.contains("by hand"), "{error}");
            assert!(all(&bin, "old"), "rename {failing}");
            drop(stage);
            assert!(all(&bin, "old") && !bin.join(STAGE).exists());
        }
    }

    #[test]
    fn what_could_not_go_back_is_named_and_kept() {
        let (_tmp, bin, stage) = staged();
        let mut n = 0;
        let error = stage
            .swap_with(&bin, &mut |from, to| {
                n += 1;
                // the last rename, and the first of the way back
                if n == 4 || n == 5 {
                    return Err(std::io::Error::other("held"));
                }
                std::fs::rename(from, to)
            })
            .unwrap_err(/* t */);
        assert!(error.contains("move it there by hand"), "{error}");
        drop(stage);
        let kept = std::fs::read_dir(bin.join(STAGE))
            .unwrap(/* t */)
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with("engramma.exe"));
        assert!(kept, "the old engramma.exe is not thrown away");
    }

    #[test]
    fn an_update_stopped_between_two_renames_is_taken_up_again() {
        // stopped after each rename: `mem::forget` is the process that ends
        for stopped in 1..4 {
            let (_tmp, bin, mut stage) = staged();
            let mut n = 0;
            let _ = stage.swap_with(&bin, &mut |from, to| {
                n += 1;
                if n > stopped {
                    return Err(std::io::Error::other("stopped"));
                }
                std::fs::rename(from, to)
            });
            drop(stage.lock.take());
            std::mem::forget(stage);

            let stage = Stage::open(&bin).unwrap(/* t */);
            for name in PROGRAMS {
                assert!(bin.join(name).exists(), "{name} after {stopped}");
            }
            stage.unpack(&archive(&PROGRAMS)).unwrap(/* t */);
            stage.swap(&bin).unwrap(/* t */);
            drop(stage);
            assert!(all(&bin, "new") && !bin.join(STAGE).exists());
        }
    }

    #[test]
    fn an_archive_without_one_of_the_two_changes_nothing() {
        let (_tmp, bin, stage) = staged();
        let error = stage.unpack(&archive(&["engramma.exe"])).unwrap_err(/* t */);
        assert!(error.contains("engramma-background.exe"), "{error}");
        assert!(all(&bin, "old"));
    }

    #[test]
    fn one_update_at_a_time() {
        let (_tmp, bin, stage) = staged();
        let error = Stage::open(&bin).err().unwrap(/* t */);
        assert!(error.contains("another update is running"), "{error}");
        drop(stage);
        assert!(Stage::open(&bin).is_ok());
    }

    #[test]
    fn the_sum_decides() {
        let right = hex(b"abc");
        assert!(right.starts_with("ba7816bf"), "{right}");
        assert!(verify(b"abc", format!("{right} *a.zip\n").as_bytes()).is_ok());
        assert!(verify(b"abd", format!("{right} *a.zip\n").as_bytes()).is_err());
        assert!(verify(b"abc", b"").is_err());
        assert!(verify(b"abc", b"Not Found").is_err());
    }

    #[test]
    fn the_archive_is_at_github_and_its_tag_spells_a_version() {
        assert_eq!(
            archive_of("v0.8.0-beta.8", None).unwrap(/* t */),
            format!(
                "https://github.com/homun-app/engramma/releases/download/v0.8.0-beta.8/engramma-cli-{}-pc-windows-msvc.zip",
                std::env::consts::ARCH
            )
        );
        for tag in [
            "",
            "latest",
            "v1.0.0/../../../../evil",
            "v1.0.0?x",
            "@evil.example",
        ] {
            assert_eq!(archive_of(tag, None), None, "{tag}");
        }
    }

    #[test]
    fn the_receipt_keeps_the_rest() {
        let (_tmp, bin, _stage) = staged();
        let receipt = bin.join("receipt.json");
        std::fs::write(&receipt, r#"{"version":"1.0.0","modify_path":true}"#).unwrap(/* t */);
        note_version(&receipt, "1.1.0").unwrap(/* t */);
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&receipt).unwrap(/* t */)).unwrap(/* t */);
        assert_eq!(v["version"], "1.1.0");
        assert_eq!(v["modify_path"], true);
    }
}
