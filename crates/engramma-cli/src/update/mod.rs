// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the update check, and the notice it becomes. From the
//! installation to the use in a minute — and the knowledge, later, that a
//! version is out.
//!
//! **Where it runs.** Only where it could be said: on a terminal (stderr
//! is one), in an interactive command — never `mcp`, `sync serve`,
//! `review`, `serve`, `app`, `mailbox` or `self`, never with `--json`.
//! Where the notice could not be printed no byte is asked for: a script,
//! a client, a server never find Engramma on the network behind their
//! back.
//!
//! v0.7.1: `GET /api/v1/updates` asks out loud, as `connect --status`
//! does — when the person opens the section and the day's check is stale.
//! The notice itself still never runs in a server.
//!
//! **When it runs.** At most a completed check a day ([`cache::DAY`]); the
//! result stays in `<root>/update-check.json`, `0600`, and every command
//! after it reads the file. `ENGRAMMA_NO_UPDATE_CHECK=1`, or
//! `"update_check": false` in the root's `config.json`, turn it off.
//!
//! **How it runs.** In a process of its own, left behind by the command:
//! the same check as `engramma self update --check`, on the same root,
//! heard by nobody, ended by itself within [`TIMEOUT`]. The command waits
//! nothing for it — a network that hangs makes no command slow — and the
//! notice is said from the command after, which reads the file. (A thread
//! of the command was the design; measured against the real API, a check
//! takes three to five tenths of a second and a fast command ends in a
//! twentieth of one: the thread died with the command and the notice never
//! came. REPORT, the choices changed.)
//!
//! `engramma connect --status` and `engramma self update` ask out loud:
//! they check when the file is stale, and say.

pub mod cache;
pub mod github;
mod install;
pub mod releases;
#[cfg(any(windows, test))]
mod swap;
pub mod uninstall;

use std::io::IsTerminal as _;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use semver::Version;

use engramma_sync::protocol::PROTOCOL_VERSION;

use crate::output::CliError;
use crate::{Cli, Command, DocsAction, SyncAction};
use releases::Release;

pub use install::self_update;

/// The version of this binary — the one every check compares against,
/// whoever wrote the receipt.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a check may take, start to end.
pub const TIMEOUT: Duration = Duration::from_millis(1500);
/// Set it, and no check runs (`1`; empty, `0` and `false` leave it on).
pub const NO_CHECK: &str = "ENGRAMMA_NO_UPDATE_CHECK";
/// The key of `<root>/config.json` that turns the check off: `false`.
pub const CONFIG_KEY: &str = "update_check";

/// This binary's version.
pub fn current_version() -> Version {
    Version::parse(VERSION).expect(/* t */ "cargo writes a version it can parse")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Why the check is off, when it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Off {
    /// `ENGRAMMA_NO_UPDATE_CHECK` is set.
    Env,
    /// The root's `config.json` says `update_check: false`.
    Config(PathBuf),
}

impl Off {
    /// The words, for the JSON and for the lines that do not shorten a path.
    pub fn said(&self) -> String {
        match self {
            Off::Env => format!("{NO_CHECK} is set"),
            Off::Config(file) => format!("{} says `{CONFIG_KEY}: false`", file.display()),
        }
    }
}

/// Is the check off for this root — by the environment or by its config?
/// A `config.json` that cannot be read is not one that says no.
fn off(root: &Path) -> Option<Off> {
    if env_says_no(std::env::var_os(NO_CHECK).as_deref()) {
        return Some(Off::Env);
    }
    let file = root.join("config.json");
    config_says_no(std::fs::read_to_string(&file).ok().as_deref()).then_some(Off::Config(file))
}

/// `ENGRAMMA_NO_UPDATE_CHECK`: anything but empty, `0` and `false` says no.
fn env_says_no(value: Option<&std::ffi::OsStr>) -> bool {
    let value = value
        .map(|v| v.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    !matches!(value.trim(), "" | "0" | "false")
}

/// The text of a `config.json` says no when its `update_check` is `false`
/// and nothing else — a file that is not JSON, or a value of another kind,
/// is no word at all.
fn config_says_no(text: Option<&str>) -> bool {
    text.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .is_some_and(|v| v.get(CONFIG_KEY) == Some(&serde_json::Value::Bool(false)))
}

/// The commands that never carry the notice: the ones a program reads (an
/// MCP client over stdio or HTTP, a script with `--json`), the ones that do
/// not end — `serve` and `app`, since a server never starts a check behind
/// anybody's back, then `sync serve` and the mailbox — the review page, the
/// update itself — `connect --status`, which asks about the version in its
/// own words, and the hooks of the assistants, which a program runs at the
/// start of every session.
fn carries(cli: &Cli) -> bool {
    !cli.json
        && !matches!(
            &cli.command,
            Command::RecoverArchive { .. }
                | Command::MigrateArchive { .. }
                | Command::AgentKey { .. }
                | Command::Mcp { .. }
                | Command::Review { .. }
                | Command::Serve { .. }
                | Command::App { .. }
                | Command::Mailbox { .. }
                | Command::Self_ { .. }
                | Command::Update { .. }
                | Command::Uninstall { .. }
                | Command::Sync {
                    action: SyncAction::Serve { .. },
                }
                | Command::Connect { status: true, .. }
                | Command::Hook { .. }
                | Command::Docs {
                    action: DocsAction::ReadChild { .. },
                }
        )
}

/// What is out, in the words of the notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    /// The release a move would go to.
    pub latest: Release,
    /// The sync rules that release speaks, when they are not the ones this
    /// binary speaks.
    pub sync_rules: Option<u64>,
}

impl Words {
    /// The line of the notice, as the spec writes it.
    pub fn first_line(&self) -> String {
        format!(
            "engramma {} is out (you have {VERSION}) — run: engramma self update",
            self.latest.version
        )
    }

    /// The line under it, when the move changes the sync rules.
    pub const SYNC_LINE: &'static str = "this version changes the sync rules: update every device";

    /// What `releases` say to this binary: `None` when it is at the newest
    /// of its channel.
    pub fn about(releases: &[Release]) -> Option<Self> {
        let current = current_version();
        Some(Self {
            latest: releases::latest_for(releases, &current)?.clone(),
            sync_rules: releases::sync_rules_change(releases, &current, PROTOCOL_VERSION),
        })
    }

    /// The line of `--status`: what is out, and what the move would change.
    pub fn status_line(&self) -> String {
        let mut line = self.first_line();
        if self.sync_rules.is_some() {
            line.push_str(" · it changes the sync rules: update every device");
        }
        line
    }
}

/// The notice of a run of the command: what the file said when the command
/// began, to be said at its end. Dropping it without [`Notice::finish`]
/// says nothing.
pub struct Notice {
    /// The file's word: a release that was out is still out, and one just
    /// found is for the command after (the check left behind writes the
    /// file while this command runs).
    from_the_file: Option<Words>,
}

impl Notice {
    /// Start the check for a run of the CLI — when one applies: a terminal,
    /// a command that carries the notice, the check not off, a root to keep
    /// the file in. A fresh file, or an attempt on record, is read and not
    /// asked over; otherwise a check is left behind (see
    /// [`leave_a_check_behind`]).
    pub fn start(cli: &Cli) -> Option<Self> {
        if !carries(cli) || !std::io::stderr().is_terminal() {
            return None;
        }
        let root = crate::root(cli);
        if !root.is_dir() || off(&root).is_some() {
            return None;
        }
        let mut file = cache::Cache::load(&root);
        let from_the_file = Words::about(&file.releases);
        let at = now();
        if !file.is_fresh(at) && !file.on_hold(at) {
            // the attempt is on record BEFORE the first byte is asked for:
            // a check that fails is not restarted by every command that
            // follows
            file.attempted_at = Some(at);
            let _ = file.save(&root);
            leave_a_check_behind(&root);
        }
        Some(Self { from_the_file })
    }

    /// The end of the command: the word on stderr.
    pub fn finish(self) {
        let Some(words) = self.from_the_file else {
            return;
        };
        eprintln!("{}", words.first_line());
        if words.sync_rules.is_some() {
            eprintln!("{}", Words::SYNC_LINE);
        }
    }
}

/// Leave a check behind: `engramma self update --check` — the same check,
/// on the same root — in a process of its own, heard by nobody, in a group
/// of its own (on Windows: a group of its own too, and no window). It
/// outlives the command that left it and ends by itself within
/// [`TIMEOUT`], writing the file; so a network that hangs makes no command
/// slow, and a slow one does not lose the check. `false` when it could not
/// be started: nothing is asked then, and the attempt on record holds for
/// the hour as any other would.
fn leave_a_check_behind(root: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut command = Process::new(exe);
    command
        .args(["self", "update", "--check"])
        .env("ENGRAMMA_ROOT", root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // a group of its own: a Ctrl-C meant for the command that left it
    // does not reach the check
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    }
    match command.spawn() {
        Ok(mut child) => {
            // a thread of the command waits for it, so a command that lives
            // long (a `watch`) does not keep a process that ended
            std::thread::Builder::new()
                .name("update-reaper".into())
                .spawn(move || {
                    let _ = child.wait();
                })
                .ok();
            true
        }
        Err(_) => false,
    }
}

/// Ask, and keep the answer: the check of the commands that ask out loud.
/// A list a check completed within the day is read, not asked over (so
/// says `connect --status`, and the notice before it). `Err`: why nothing
/// was learned (the attempt is on record all the same, for an hour). A
/// root that is not there is asked too, and nothing is kept.
pub(crate) fn ask(root: &Path) -> Result<Vec<Release>, github::Failure> {
    let file = cache::Cache::load(root);
    if file.is_fresh(now()) {
        return Ok(file.releases);
    }
    ask_now(root)
}

/// Ask now, whatever the file says: `self update` installs what is out at
/// this hour, not what was out this morning.
pub(crate) fn ask_now(root: &Path) -> Result<Vec<Release>, github::Failure> {
    fn keep(file: &cache::Cache, root: &Path) {
        if root.is_dir() {
            let _ = file.save(root);
        }
    }
    let mut file = cache::Cache::load(root);
    file.attempted_at = Some(now());
    match github::check(file.etag.as_deref(), TIMEOUT) {
        Ok(github::Answer::List { releases, etag }) => {
            file.releases = releases;
            file.etag = etag;
            file.checked_at = Some(now());
            keep(&file, root);
            Ok(file.releases)
        }
        Ok(github::Answer::Unchanged) => {
            file.checked_at = Some(now());
            keep(&file, root);
            Ok(file.releases)
        }
        Err(why) => {
            keep(&file, root);
            Err(why)
        }
    }
}

/// What the version is, for `engramma connect --status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// A release is out, and this binary may move to it.
    Outdated,
    /// The newest of the channel.
    Current,
    /// The check is off, by the environment or by the config.
    Off(Off),
    /// Nothing was learned now, and no check completed within the day.
    Failed(String),
}

/// The version as `--status` says it: the state, the words when there are
/// any, and when the answer was learned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    pub words: Option<Words>,
    /// When the answer was learned (seconds of the Unix epoch).
    pub checked_at: Option<u64>,
}

impl Status {
    /// The line of `--status`: `update: …`.
    pub fn line(&self) -> String {
        let said = if let Some(words) = &self.words {
            words.status_line()
        } else {
            match &self.state {
                State::Current => format!("engramma {VERSION} is the latest"),
                State::Off(off) => format!("check off, {}", off.said()),
                State::Failed(why) => format!("could not check: {why}"),
                State::Outdated => String::new(),
            }
        };
        format!("update: {said}")
    }

    /// The JSON of `--status`: one shape, whatever was learned.
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "state": match self.state {
                State::Outdated => "outdated",
                State::Current => "current",
                State::Off(_) => "off",
                State::Failed(_) => "failed",
            },
            "current": VERSION,
            "latest": self.words.as_ref().map(|w| w.latest.version.clone()),
            "tag": self.words.as_ref().map(|w| w.latest.tag.clone()),
            "sync_rules_change": self.words.as_ref().and_then(|w| w.sync_rules),
            "checked_at": self.checked_at,
            "reason": match &self.state {
                State::Off(off) => Some(off.said()),
                State::Failed(why) => Some(why.clone()),
                _ => None,
            },
        })
    }
}

/// The version for `engramma connect --status`: read from the file when a
/// check completed within the day, asked now otherwise — unless the check is
/// off. It never waits longer than [`TIMEOUT`].
pub fn status(root: &Path) -> Status {
    if let Some(off) = off(root) {
        return Status {
            state: State::Off(off),
            words: None,
            checked_at: None,
        };
    }
    match ask(root) {
        Ok(releases) => {
            let words = Words::about(&releases);
            Status {
                state: if words.is_some() {
                    State::Outdated
                } else {
                    State::Current
                },
                words,
                checked_at: cache::Cache::load(root).checked_at,
            }
        }
        // nothing learned now: what an older check said still stands (a
        // release that was out did not come back in), and is dated as old
        Err(why) => {
            let file = cache::Cache::load(root);
            match Words::about(&file.releases) {
                Some(words) => Status {
                    state: State::Outdated,
                    words: Some(words),
                    checked_at: file.checked_at,
                },
                None => Status {
                    state: State::Failed(why.to_string()),
                    words: None,
                    checked_at: file.checked_at,
                },
            }
        }
    }
}

/// The error of a command that said everything it had to say and still
/// ends with a code of its own (`self update --check`: 10, a version is out).
pub fn exit_code(code: i32) -> CliError {
    CliError {
        code,
        message: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_that_says_no_is_heard_and_one_that_says_otherwise_is_not() {
        assert!(!config_says_no(None), "no file: nothing is off");
        assert!(config_says_no(Some(
            r#"{"embedder": {"kind": "ollama"}, "update_check": false}"#
        )));
        for text in [
            Some(r#"{"update_check": true}"#),
            Some(r#"{"update_check": "no"}"#),
            // the embedder's file is not this command's business
            Some("{ not json"),
            Some("[]"),
        ] {
            assert!(!config_says_no(text), "{text:?}");
        }
    }

    #[test]
    fn the_switch_of_the_environment_reads_one_and_zero() {
        use std::ffi::OsStr;
        for value in ["1", "TRUE", " yes "] {
            assert!(env_says_no(Some(OsStr::new(value))), "{value:?}");
        }
        for value in ["", "0", "false", "False"] {
            assert!(!env_says_no(Some(OsStr::new(value))), "{value:?}");
        }
        assert!(!env_says_no(None));
    }

    #[test]
    fn a_server_never_carries_the_notice() {
        // v0.7.1-a: `serve` and `app` do not end by themselves — a check
        // never starts behind a server's back — while a command a person
        // reads still does
        let cli = |command| Cli {
            root: None,
            cell: None,
            json: false,
            command,
        };
        for command in [
            Command::Serve {
                port: None,
                listen: None,
                service: false,
            },
            Command::App {
                port: None,
                no_open: false,
            },
        ] {
            assert!(!carries(&cli(command)));
        }
        assert!(carries(&cli(Command::Get {
            id: "01AAAAAAAAAAAAAAAAAAAAAAAA".into(),
        })));
    }

    /// A hook is read by a program — at the start of every session of an
    /// assistant, before every prompt: never a byte is asked for behind its
    /// back, and nothing is printed that is not the answer.
    #[test]
    fn a_hook_never_carries_the_notice() {
        let cli = Command::Hook {
            agent_key: None,
            client: Some("claude-code".into()),
            event: Some("session-start".into()),
            cells: vec!["default".into()],
        };
        assert!(!carries(&Cli {
            root: None,
            cell: None,
            json: false,
            command: cli,
        }));
    }

    #[test]
    fn the_line_of_the_notice_is_the_one_of_the_spec() {
        let words = Words {
            latest: Release {
                version: "0.7.1".into(),
                tag: "v0.7.1".into(),
                prerelease: false,
                sync_rules: None,
                notes: None,
                installer: None,
            },
            sync_rules: None,
        };
        assert_eq!(
            words.first_line(),
            format!("engramma 0.7.1 is out (you have {VERSION}) — run: engramma self update")
        );
        assert_eq!(words.status_line(), words.first_line());
        let changed = Words {
            sync_rules: Some(14),
            ..words.clone()
        };
        assert!(changed.status_line().ends_with("update every device"));
        assert!(!words.status_line().contains("sync rules"));
    }

    #[test]
    fn the_status_says_what_it_learned_in_one_shape() {
        let failed = Status {
            state: State::Failed("the releases API answered 403".into()),
            words: None,
            checked_at: Some(7),
        };
        assert_eq!(
            failed.line(),
            "update: could not check: the releases API answered 403"
        );
        let v = failed.json();
        assert_eq!(v["state"], "failed");
        assert_eq!(v["reason"], "the releases API answered 403");
        assert_eq!(v["latest"], serde_json::Value::Null);
        assert_eq!(v["checked_at"], serde_json::json!(7));
    }
}
