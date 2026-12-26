// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the cache of the update check — `<root>/update-check.json`,
//! read at the start of a command and written when a check ends. It keeps
//! two instants and one list:
//!
//! - `checked_at`: when a check last COMPLETED. For a day after it no
//!   command asks again — the list is read from here;
//! - `attempted_at`: when a check was last STARTED, completed or not. It is
//!   written before the first byte is asked for, so a check that fails — a
//!   network that does not answer, a rate limit — is not started again by
//!   every command that follows: for an hour;
//! - `releases`: what the API said, for every binary that reads this root.
//!
//! The file is the person's alone: `0600`, written whole (a temporary in
//! the root, then `rename`). A file that cannot be read, or is not the
//! cache, is no cache: the next check starts over.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::releases::Release;

/// The name of the file, in the root.
pub const FILE: &str = "update-check.json";
/// A check a day: how long a completed one stands.
pub const DAY: u64 = 24 * 60 * 60;
/// How long a check that did not complete is left alone before another starts.
pub const HOLD: u64 = 60 * 60;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cache {
    /// When a check last completed (seconds of the Unix epoch); `None`:
    /// never.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<u64>,
    /// When a check was last started, completed or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempted_at: Option<u64>,
    /// The releases as the API last listed them.
    #[serde(default)]
    pub releases: Vec<Release>,
    /// The `ETag` of the last answer: the next request asks whether it changed
    /// (a `304` costs no quota and carries no list).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
}

impl Cache {
    /// Where the file is, in a root.
    pub fn path(root: &Path) -> PathBuf {
        root.join(FILE)
    }

    /// The cache of a root. A root without the file, a file that cannot be
    /// read or one that is not the cache: a cache as new.
    pub fn load(root: &Path) -> Self {
        std::fs::read(Self::path(root))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Whether a check completed within the day: the list is still good.
    pub fn is_fresh(&self, now: u64) -> bool {
        self.checked_at
            .is_some_and(|at| now.saturating_sub(at) < DAY)
    }

    /// Whether a check started within the hour and did not complete since:
    /// another one waits.
    pub fn on_hold(&self, now: u64) -> bool {
        !self.is_fresh(now)
            && self
                .attempted_at
                .is_some_and(|at| now.saturating_sub(at) < HOLD)
    }

    /// Write the cache: whole or nothing, `0600`. The temporary of a write
    /// that died on the way — the process was killed between the two — is
    /// taken away first: nothing stray stays in the root.
    ///
    /// # Errors
    /// When the root cannot be written to. Nothing of the file moves then.
    pub fn save(&self, root: &Path) -> io::Result<()> {
        let target = Self::path(root);
        let dir = target
            .parent()
            .ok_or_else(|| io::Error::other("a file without a folder"))?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| io::Error::other(e.to_string()))?;
        // this may be the first file of the root, before `init`: on Windows
        // an open folder with a file in it would no longer count as empty
        engramma_core::private::prepare_root(root)?;
        let tmp = dir.join(format!(".{FILE}.{}.tmp", std::process::id()));
        let stray = |name: &std::ffi::OsStr| {
            let name = name.to_string_lossy();
            name.starts_with(&format!(".{FILE}.")) && name.ends_with(".tmp")
        };
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let gone = entry.path();
            if gone != tmp && stray(&entry.file_name()) {
                let _ = std::fs::remove_file(&gone);
            }
        }
        if let Err(e) = crate::connect::jsonfile::write_whole(&tmp, &bytes, Some(0o600)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        crate::connect::jsonfile::sync_dir(dir);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder")
    }

    fn cache(checked: Option<u64>, attempted: Option<u64>) -> Cache {
        Cache {
            checked_at: checked,
            attempted_at: attempted,
            releases: Vec::new(),
            etag: None,
        }
    }

    #[test]
    fn a_completed_check_stands_a_day_and_an_aborted_one_an_hour() {
        let done = cache(Some(1_000), Some(1_000));
        assert!(done.is_fresh(1_000 + DAY - 1));
        assert!(!done.is_fresh(1_000 + DAY), "a day later it is stale");
        assert!(!done.on_hold(1_000 + DAY), "fresh, or stale: never on hold");
        // a clock that went back is not a reason to ask again
        assert!(done.is_fresh(900));
        // a check completed long ago, one started just now that did not end
        let aborted = cache(Some(1_000), Some(100_000));
        assert!(
            !aborted.is_fresh(100_010),
            "the last completed check is old"
        );
        assert!(aborted.on_hold(100_010), "started less than an hour ago");
        assert!(
            !aborted.on_hold(100_000 + HOLD),
            "an hour later it may start"
        );
        assert!(
            !Cache::default().on_hold(u64::MAX),
            "never attempted: never on hold"
        );
    }

    #[test]
    fn the_file_round_trips_is_the_person_s_alone_and_leaves_nothing_behind() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir();
        assert_eq!(Cache::load(d.path()), Cache::default(), "no file, no cache");
        let full = Cache {
            checked_at: Some(10),
            attempted_at: Some(9),
            releases: vec![Release {
                version: "0.7.0-beta.3".into(),
                tag: "v0.7.0-beta.3".into(),
                prerelease: true,
                sync_rules: Some(13),
                notes: None,
                installer: Some("https://x/i.sh".into()),
            }],
            etag: Some("W/\"abc\"".into()),
        };
        full.save(d.path()).unwrap(/* t */);
        assert_eq!(Cache::load(d.path()), full);
        let file = Cache::path(d.path());
        assert_eq!(
            std::fs::metadata(&file).unwrap(/* t */).permissions().mode() & 0o777,
            0o600
        );
        // a file written looser before is tightened by the next save
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap(/* t */);
        cache(None, Some(1)).save(d.path()).unwrap(/* t */);
        assert_eq!(
            std::fs::metadata(&file).unwrap(/* t */).permissions().mode() & 0o777,
            0o600
        );
        let names = std::fs::read_dir(d.path())
            .unwrap(/* t */)
            .map(|e| e.unwrap(/* t */).file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, [FILE], "no temporary stays");
        // the temporary of a write that died on the way is taken away by
        // the next one — and a file of another name is nobody's business
        std::fs::write(d.path().join(".update-check.json.999999.tmp"), "half").unwrap(/* t */);
        std::fs::write(d.path().join(".update-check.json"), "not a temporary").unwrap(/* t */);
        cache(None, Some(2)).save(d.path()).unwrap(/* t */);
        let mut names = std::fs::read_dir(d.path())
            .unwrap(/* t */)
            .map(|e| e.unwrap(/* t */).file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, [".update-check.json", FILE]);
    }

    #[test]
    fn what_is_not_the_cache_is_no_cache() {
        let d = dir();
        let file = Cache::path(d.path());
        std::fs::write(&file, "{ not json").unwrap(/* t */);
        assert_eq!(Cache::load(d.path()), Cache::default());
        std::fs::write(&file, "{\"releases\": \"nope\"}").unwrap(/* t */);
        assert_eq!(Cache::load(d.path()), Cache::default());
        // an older file with a key it did not know is still read
        std::fs::write(&file, "{\"checked_at\": 5, \"tomorrow\": true}").unwrap(/* t */);
        assert_eq!(Cache::load(d.path()), cache(Some(5), None));
        // a root that is not there
        assert_eq!(Cache::load(&d.path().join("nowhere")), Cache::default());
    }

    /// v0.7.1: a file written before the releases carried their notes is
    /// still the cache: a release without `notes` reads, with none.
    #[test]
    fn old_update_cache_still_reads() {
        let d = dir();
        let file = Cache::path(d.path());
        std::fs::write(
            &file,
            r#"{"checked_at": 5, "etag": "W/\"abc\"", "releases": [
                {"version": "0.7.0-beta.3", "tag": "v0.7.0-beta.3", "prerelease": true,
                 "sync_rules": 13, "installer": "https://x/i.sh"}
            ]}"#,
        )
        .unwrap(/* t */);
        let read = Cache::load(d.path());
        assert_eq!(read.checked_at, Some(5));
        assert_eq!(read.etag.as_deref(), Some("W/\"abc\""));
        assert_eq!(read.releases.len(), 1);
        assert_eq!(read.releases[0].sync_rules, Some(13));
        assert_eq!(
            read.releases[0].notes, None,
            "no notes in the file: none read"
        );
        // and one with them: they come back as they were written
        std::fs::write(
            &file,
            r#"{"releases": [{"version": "0.7.1", "tag": "v0.7.1", "prerelease": false,
                "notes": "What changed."}]}"#,
        )
        .unwrap(/* t */);
        let read = Cache::load(d.path());
        assert_eq!(read.releases[0].notes.as_deref(), Some("What changed."));
    }
}
