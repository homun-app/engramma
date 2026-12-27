// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the one request the update check makes — a `GET` to the
//! releases API of GitHub — and how its answer becomes a list of
//! [`Release`]. Nothing else: no token of the person's (an unauthenticated
//! request carries nothing of them, and sixty an hour from an address are
//! more than a check a day), a user agent that says who asks, and a list of
//! ten: the newest cover a binary that slept for months and keep the answer
//! small.
//!
//! The address is [`API`], the one of GitHub — but `ENGRAMMA_UPDATE_API_URL`
//! replaces it: **a variable the tests alone set**, to speak with a server
//! of theirs on the loopback (never GitHub from a proof; `docs/cli.md` says
//! so).

use std::time::Duration;

use serde::Deserialize;

use super::releases::{INSTALLER, OWNER, REPO, Release, sync_rules_in, version_of_tag};

/// The releases API of GitHub.
pub const API: &str = "https://api.github.com";
/// The tests alone set it: the base of the releases API they speak with
/// (`http://127.0.0.1:PORT/api/v3`).
pub const TEST_API: &str = "ENGRAMMA_UPDATE_API_URL";
/// How many releases one page asks for.
const PER_PAGE: usize = 10;
/// v0.7.1: how much of a release's notes are kept. They travel with the
/// release — into the file of the cache, which every command reads at its
/// start, and into the app — and a body can be as long as its author
/// liked.
const NOTES_MAX: usize = 64 * 1024;

/// What one request learned.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// The list as the API gives it, and the tag of the answer.
    List {
        releases: Vec<Release>,
        etag: Option<String>,
    },
    /// `304`: the list did not change since the tag that was sent.
    Unchanged,
}

/// Why nothing was learned. Never shown by the notice (offline is silence),
/// said by the commands that ask.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The API answered, and not with the list: a rate limit (403, 429), a
    /// repository it does not know (404).
    Refused(u16),
    /// No answer, none in time, or one that is not the list.
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Refused(code) => write!(f, "the releases API answered {code}"),
            Failure::Other(why) => write!(f, "{why}"),
        }
    }
}

/// The base of the API: the tests' when they set their variable, GitHub's
/// otherwise.
pub fn api_base() -> String {
    test_api().unwrap_or_else(|| API.to_string())
}

/// The base the tests set, when they did.
pub fn test_api() -> Option<String> {
    std::env::var(TEST_API)
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
}

/// The one request's address: a page of the releases, newest first.
pub fn url() -> String {
    format!(
        "{}/repos/{OWNER}/{REPO}/releases?per_page={PER_PAGE}",
        api_base()
    )
}

/// The request, and the answer. `etag` is the tag of the last answer, when
/// there was one: the API answers `304` when nothing changed.
pub fn check(etag: Option<&str>, timeout: Duration) -> Result<Answer, Failure> {
    let mut request = ureq::get(&url())
        .config()
        .timeout_global(Some(timeout))
        .user_agent(format!("engramma/{}", super::VERSION))
        .build()
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => Failure::Refused(code),
        other => Failure::Other(other.to_string()),
    })?;
    let status = response.status().as_u16();
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    if status == 304 {
        return Ok(Answer::Unchanged);
    }
    if status != 200 {
        return Err(Failure::Refused(status));
    }
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| Failure::Other(format!("the answer could not be read: {e}")))?;
    Ok(Answer::List {
        releases: parse(&text)?,
        etag,
    })
}

/// A release as the API writes it.
#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// An asset of a release as the API writes it.
#[derive(Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

/// The body of an answer as the list the update reads. A draft does not
/// count, nor a tag that spells no version; the rest keeps its machine
/// line, its notes and its installer.
pub fn parse(text: &str) -> Result<Vec<Release>, Failure> {
    let list: Vec<GhRelease> = serde_json::from_str(text)
        .map_err(|e| Failure::Other(format!("the answer is not a list of releases: {e}")))?;
    Ok(list
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let version = version_of_tag(&r.tag_name)?;
            let GhRelease {
                tag_name,
                prerelease,
                body,
                assets,
                ..
            } = r;
            Some(Release {
                version: version.to_string(),
                tag: tag_name,
                prerelease,
                sync_rules: body.as_deref().and_then(sync_rules_in),
                notes: notes_of(body),
                installer: assets
                    .into_iter()
                    .find(|a| a.name == INSTALLER)
                    .map(|a| a.browser_download_url),
            })
        })
        .collect())
}

/// v0.7.1: the notes of a release from its body: `None` when the body is
/// not there or holds nothing. Longer than [`NOTES_MAX`], they are cut
/// there — on the boundary of a character: a cut one is not a string.
fn notes_of(body: Option<String>) -> Option<String> {
    let body = body.filter(|body| !body.trim().is_empty())?;
    if body.len() <= NOTES_MAX {
        return Some(body);
    }
    let mut end = NOTES_MAX;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    Some(body[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_github_s_unless_the_tests_say_otherwise() {
        assert_eq!(
            url(),
            "https://api.github.com/repos/homun-app/engramma/releases?per_page=10"
        );
    }

    #[test]
    fn the_answer_keeps_the_line_the_installer_and_the_flag_and_drops_the_rest() {
        let text = r#"[
          { "tag_name": "v0.7.0-beta.3", "prerelease": true, "draft": false,
            "body": "What changed.\n\nsync-rules: 14\n",
            "assets": [
              { "name": "engramma-cli-aarch64-apple-darwin.tar.xz", "browser_download_url": "https://x/a.tar.xz" },
              { "name": "engramma-cli-installer.sh", "browser_download_url": "https://x/installer.sh" }
            ] },
          { "tag_name": "engramma-cli-v0.7.0", "prerelease": false,
            "assets": [ { "name": "engramma-cli-installer.sh", "browser_download_url": "https://x/old.sh" } ] },
          { "tag_name": "v0.8.0", "draft": true, "assets": [] },
          { "tag_name": "junk", "assets": [] },
          { "tag_name": "v0.7.1", "prerelease": false, "body": "", "assets": [] }
        ]"#;
        let list = parse(text).unwrap(/* t */);
        let said: Vec<(&str, bool, Option<u64>, Option<&str>)> = list
            .iter()
            .map(|r| {
                (
                    r.version.as_str(),
                    r.prerelease,
                    r.sync_rules,
                    r.installer.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                (
                    "0.7.0-beta.3",
                    true,
                    Some(14),
                    Some("https://x/installer.sh")
                ),
                ("0.7.0", false, None, Some("https://x/old.sh")),
                ("0.7.1", false, None, None),
            ]
        );
        assert_eq!(list[0].tag, "v0.7.0-beta.3");
        assert_eq!(list[0].page(), "https://x/installer.sh");
        assert_eq!(
            list[2].page(),
            format!("{}/tag/v0.7.1", super::super::releases::RELEASES)
        );
    }

    #[test]
    fn what_is_not_a_list_is_not_an_answer() {
        assert!(matches!(parse("{"), Err(Failure::Other(_))));
        assert!(matches!(
            parse(r#"[{"assets": 3}]"#),
            Err(Failure::Other(_))
        ));
        assert!(parse("[]").unwrap(/* t */).is_empty());
    }

    /// v0.7.1: the notes of a release — its `body` — travel with it: the
    /// app shows them. An empty body, or none, is no notes.
    #[test]
    fn the_notes_of_a_release_survive_the_parse() {
        let notes = "What changed.\n\nsync-rules: 999\n";
        let text = format!(
            r#"[{{ "tag_name": "v0.7.1", "body": {} }}]"#,
            serde_json::json!(notes)
        );
        let list = parse(&text).unwrap(/* t */);
        assert_eq!(list[0].notes.as_deref(), Some(notes));
        // the machine line is read where it always was — the notes do not stand in its way
        assert_eq!(list[0].sync_rules, Some(999));
        for text in [
            r#"[{"tag_name":"v0.7.1","body":""}]"#,
            r#"[{"tag_name":"v0.7.1"}]"#,
            r#"[{"tag_name":"v0.7.1","body":null}]"#,
        ] {
            assert_eq!(parse(text).unwrap(/* t */)[0].notes, None, "{text}");
        }
    }

    /// v0.7.1: the notes are kept whole up to 64 KiB, and cut there — on
    /// a boundary of a character, never in the middle of one.
    #[test]
    fn the_notes_are_cut_at_64_kib_and_never_inside_a_character() {
        let notes_of = |body: &str| -> Option<String> {
            let text = format!(
                r#"[{{ "tag_name": "v0.7.1", "body": {} }}]"#,
                serde_json::json!(body)
            );
            parse(&text).unwrap(/* t */)[0].notes.clone()
        };
        let kib64 = 64 * 1024;
        // exactly 64 KiB: whole
        let whole = "a".repeat(kib64);
        assert_eq!(notes_of(&whole).as_deref(), Some(whole.as_str()));
        // one byte more: the first 64 KiB
        let cut = notes_of(&"a".repeat(kib64 + 1)).unwrap(/* t */);
        assert_eq!(cut.len(), kib64);
        assert!(cut.bytes().all(|b| b == b'a'));
        // a two-byte character astride the cut (its bytes are 65535 and
        // 65536): the notes end before it — the character is not split
        let astride = format!("{}é{}", "a".repeat(kib64 - 1), "tail");
        assert_eq!(notes_of(&astride), Some("a".repeat(kib64 - 1)));
        // and one that ends exactly on the cut is whole
        let two = format!("{}é", "a".repeat(kib64 - 2));
        assert_eq!(notes_of(&two), Some(two.clone()));
    }
}
