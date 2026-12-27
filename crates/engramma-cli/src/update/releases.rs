// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: what the releases look like to the update check — the model,
//! and the three questions asked of it. Pure: no file, no network, no clock;
//! the proofs feed it lists of their own.
//!
//! **The channel.** GitHub has no channels: a release is a prerelease or it
//! is not. The rule is the one of npm's `latest` and `next` — a binary on a
//! prerelease follows the prereleases, a binary on a stable version is
//! offered stable versions only. While only `-beta` versions exist everybody
//! is on a prerelease, and the prereleases are followed (choice 8 of the
//! spec); the day a stable one lands, nobody is dragged on to the next beta.
//!
//! **The installer.** A release counts only when it carries the installer
//! cargo-dist builds for this system ([`INSTALLER`]): the
//! notice never announces what `engramma self update` could not install —
//! the rule axoupdater keeps on its own side.
//!
//! **The sync rules.** A release that changes them says so in its notes, on
//! a line a machine reads (`sync-rules: <n>`, docs/fasi.md): the notice
//! compares it with the protocol this binary speaks.

use semver::Version;
use serde::{Deserialize, Serialize};

/// The package the release installer installs — the name on its receipt and
/// the first words of the installer's own name.
pub const APP: &str = "engramma-cli";
/// Where the releases are.
pub const OWNER: &str = "homun-app";
/// The repository the releases belong to.
pub const REPO: &str = "engramma";
/// The installer cargo-dist builds for this system in every release: the
/// shell one, the PowerShell one on Windows.
pub const INSTALLER: &str = if cfg!(windows) {
    "engramma-cli-installer.ps1"
} else {
    "engramma-cli-installer.sh"
};
/// The page of a release, for a person.
pub const RELEASES: &str = "https://github.com/homun-app/engramma/releases";

/// One release, as far as the update cares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// `0.7.0-beta.3`, as the tag spells it.
    pub version: String,
    /// `v0.7.0-beta.3`.
    pub tag: String,
    /// What GitHub was told when the release was published.
    pub prerelease: bool,
    /// The `sync-rules` line of the notes, when the notes carry one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_rules: Option<u64>,
    /// v0.7.1: the notes of the release, as GitHub holds them (`body`) —
    /// what the app shows of a version that is out. `None` when the
    /// release has none; cut to 64 KiB where the API is read. A file of
    /// the cache written before this field has no `notes`: it reads all
    /// the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Where the installer of this release downloads from, when the
    /// release has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installer: Option<String>,
}

impl Release {
    /// The version, when the tag spelled one.
    pub fn semver(&self) -> Option<Version> {
        Version::parse(&self.version).ok()
    }

    /// A prerelease by GitHub's word or by its own number: `0.8.0` published
    /// as a prerelease is one, and so is `0.8.0-beta.1` published as a
    /// stable one by mistake.
    pub fn is_a_prerelease(&self) -> bool {
        self.prerelease || self.semver().is_some_and(|v| is_prerelease(&v))
    }

    /// Where a person takes it: the installer when the release has one, else
    /// the page of the release.
    pub fn page(&self) -> String {
        self.installer
            .clone()
            .unwrap_or_else(|| format!("{RELEASES}/tag/{}", self.tag))
    }
}

/// Whether a version is a prerelease: `0.7.0-beta.3` is, `0.7.0` is not.
pub fn is_prerelease(v: &Version) -> bool {
    !v.pre.is_empty()
}

/// The version a tag names: `v0.7.0-beta.3`, `0.7.0-beta.3`, or the one
/// cargo-dist prefixes with the package (`engramma-cli-v0.7.0`).
pub fn version_of_tag(tag: &str) -> Option<Version> {
    let tag = tag.trim();
    let with_package = format!("{APP}-v");
    let bare = tag
        .strip_prefix(&with_package)
        .or_else(|| tag.strip_prefix(APP).and_then(|r| r.strip_prefix('-')))
        .unwrap_or(tag);
    Version::parse(bare.strip_prefix('v').unwrap_or(bare)).ok()
}

/// The `sync-rules: <n>` line of release notes, when there is one: the whole
/// line, as `docs/fasi.md` asks every release to carry it.
pub fn sync_rules_in(notes: &str) -> Option<u64> {
    notes.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("sync-rules:")?;
        rest.trim().parse().ok()
    })
}

/// The release a binary at `current` may move to — the newest of its
/// channel that is newer than `current` and carries the installer — or
/// `None`: the binary is at the newest there is.
pub fn latest_for<'a>(releases: &'a [Release], current: &Version) -> Option<&'a Release> {
    let follows_betas = is_prerelease(current);
    releases
        .iter()
        .filter(|r| r.installer.is_some())
        .filter_map(|r| r.semver().map(|v| (v, r)))
        .filter(|(v, r)| v > current && (follows_betas || !r.is_a_prerelease()))
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, r)| r)
}

/// The sync rules a move to the newest release would change to, when it
/// would: a release newer than `current` declares, on its machine line, a
/// protocol other than the one this binary speaks. Conservative on purpose —
/// a release without the line, between two that have it, does not hide the
/// change — because the cost of a wrong silence is devices that stop
/// talking to each other.
pub fn sync_rules_change(releases: &[Release], current: &Version, protocol: u64) -> Option<u64> {
    releases
        .iter()
        .filter(|r| r.semver().is_some_and(|v| v > *current))
        .find_map(|r| r.sync_rules.filter(|n| *n != protocol))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, prerelease: bool, installer: bool) -> Release {
        Release {
            version: version.into(),
            tag: format!("v{version}"),
            prerelease,
            sync_rules: None,
            notes: None,
            installer: installer.then(|| format!("https://x/{version}/installer.sh")),
        }
    }

    fn v(s: &str) -> Version {
        Version::parse(s).expect(/* t */ "a version")
    }

    #[test]
    fn a_tag_names_its_version_whichever_way_it_is_written() {
        assert_eq!(version_of_tag("v0.7.0-beta.3"), Some(v("0.7.0-beta.3")));
        assert_eq!(version_of_tag("0.7.0-beta.3"), Some(v("0.7.0-beta.3")));
        assert_eq!(version_of_tag("engramma-cli-v0.7.0"), Some(v("0.7.0")));
        assert_eq!(version_of_tag("nightly-2026-12-05"), None);
        assert_eq!(version_of_tag("vNext"), None);
    }

    #[test]
    fn a_beta_follows_the_betas_and_a_stable_only_the_stable_ones() {
        let releases = [
            release("0.7.0-beta.2", true, true),
            release("0.7.0-beta.3", true, true),
            release("0.8.0-beta.1", true, true),
            release("0.7.0", false, true),
            // a backport published later is not «the newest»
            release("0.6.25", false, true),
        ];
        let newest_beta = release("0.8.0-beta.1", true, true);
        assert_eq!(
            latest_for(&releases, &v("0.7.0-beta.3")),
            Some(&newest_beta)
        );
        let stable = release("0.7.0", false, true);
        assert_eq!(latest_for(&releases, &v("0.6.24")), Some(&stable));
        // a stable binary is never offered a beta
        assert_eq!(latest_for(&releases, &v("0.7.0")), None);
        assert_eq!(latest_for(&releases, &v("0.9.0")), None);
        // the newest there is
        assert_eq!(
            latest_for(&releases, &v("0.8.0-beta.1")),
            None,
            "at the newest: nothing is out"
        );
    }

    #[test]
    fn a_release_without_installer_does_not_count_and_a_stable_number_can_be_a_prerelease() {
        let releases = [
            release("0.7.1", false, false),
            release("0.7.0", false, true),
            // published as a stable, numbered like a beta: not for a stable binary
            Release {
                prerelease: false,
                ..release("0.9.0-beta.1", false, true)
            },
        ];
        assert_eq!(
            latest_for(&releases, &v("0.6.24")),
            Some(&releases[1]),
            "0.7.1 has no installer: it is not offered"
        );
        assert_eq!(latest_for(&releases, &v("0.7.0")), None);
    }

    #[test]
    fn the_sync_rules_line_is_read_whole_and_nowhere_else() {
        assert_eq!(sync_rules_in("A release.\n\nsync-rules: 14\n"), Some(14));
        assert_eq!(sync_rules_in("sync-rules:13\r\nmore"), Some(13));
        assert_eq!(sync_rules_in("  sync-rules:  12  \n"), Some(12));
        assert_eq!(sync_rules_in("no line here"), None);
        assert_eq!(
            sync_rules_in("the sync-rules: 14 line is prose"),
            None,
            "the line starts with the words"
        );
        assert_eq!(sync_rules_in("sync-rules: 14 (ALPN sync/14)"), None);
    }

    #[test]
    fn a_change_of_the_sync_rules_is_the_number_a_newer_release_declares() {
        let rules = |version: &str, n: Option<u64>| Release {
            sync_rules: n,
            ..release(version, false, true)
        };
        let same = [rules("0.7.1", Some(13)), rules("0.7.2", Some(13))];
        assert_eq!(sync_rules_change(&same, &v("0.7.0"), 13), None);
        let changed = [rules("0.7.1", Some(13)), rules("0.7.2", Some(14))];
        assert_eq!(sync_rules_change(&changed, &v("0.7.0"), 13), Some(14));
        // a release without the line does not hide the change of the one before
        let silent = [rules("0.7.1", Some(14)), rules("0.7.2", None)];
        assert_eq!(sync_rules_change(&silent, &v("0.7.0"), 13), Some(14));
        // what is not newer than the binary does not count
        assert_eq!(sync_rules_change(&changed, &v("0.7.1"), 13), Some(14));
        assert_eq!(sync_rules_change(&changed, &v("0.7.2"), 13), None);
    }
}
