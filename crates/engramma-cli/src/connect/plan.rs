// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the plan of `connect` — what is there, what would be done —
//! and its execution. Read first: the entry a client holds, or why it
//! cannot be read. Then the act, through the client's CLI or in the file,
//! and the proof of it: a client is «done» only if its entry reads back as
//! it should.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::clients::{Client, Container, Detect, Location, Writer, command_words};
use super::detect::{Machine, tilde};
use super::entry::{Entry, NAME, Wanted, shell_word};
use super::jsonfile::{JsonFile, ReadError, kind, sibling};
use super::tomlfile::TomlFile;
use crate::contained::{Contained, Limits};

/// What a client holds today.
#[derive(Clone, Debug)]
pub enum Current {
    /// No entry: nothing to replace.
    Missing,
    /// The entry as it is — `None` when something else sits under the name
    /// (a remote server) — and where.
    Found {
        entry: Option<Entry>,
        raw: Value,
        at: PathBuf,
        container: Container,
    },
    /// A file connect cannot read as the client's: it will not touch it.
    Broken { at: Option<PathBuf>, why: String },
}

impl Current {
    /// The entry, when it is a local server's.
    pub fn entry(&self) -> Option<&Entry> {
        match self {
            Current::Found { entry, .. } => entry.as_ref(),
            _ => None,
        }
    }

    /// The entry as the words show it — the local server's, or what sits
    /// under the name.
    pub fn show(&self) -> Option<String> {
        match self {
            Current::Found { entry: Some(e), .. } => Some(e.show()),
            Current::Found { raw, .. } => Some(raw.to_string()),
            _ => None,
        }
    }

    /// Where it is, when it is somewhere.
    pub fn at(&self) -> Option<&Path> {
        match self {
            Current::Found { at, .. } | Current::Broken { at: Some(at), .. } => Some(at),
            _ => None,
        }
    }

    /// Whether there is an entry.
    pub fn is_there(&self) -> bool {
        matches!(self, Current::Found { .. })
    }

    /// The entry for the JSON: the local server's command and arguments,
    /// or what sits under the name.
    pub fn json(&self) -> Option<Value> {
        match self {
            Current::Found { entry: Some(e), .. } => Some(e.to_json()),
            Current::Found { raw, .. } => Some(raw.clone()),
            _ => None,
        }
    }
}

/// A client on this computer, with what it holds.
pub struct Seen {
    pub client: &'static Client,
    /// Its CLI, when it is in the PATH.
    pub program: Option<PathBuf>,
    pub current: Current,
    /// Where else an `engramma` entry of this client hides — and wins
    /// over the one `connect` writes (Claude Code: the local scope of a
    /// project, which is what its command writes without `--scope user`).
    /// Said, never touched: `connect` changes what is its own.
    pub shadows: Vec<String>,
}

/// What connect would do with a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Write the entry: there is none.
    Connect,
    /// Write the entry over another: shown old → new, on a yes.
    Replace,
    /// The entry is the one connect writes today.
    UpToDate,
    /// Write nothing: the file is not one connect can rewrite.
    Refuse,
}

impl Seen {
    pub fn action(&self, wanted: &Wanted) -> Action {
        match &self.current {
            Current::Found { entry: Some(e), .. } if *e == wanted.entry_for(self.client.id) => {
                Action::UpToDate
            }
            Current::Found { .. } => Action::Replace,
            Current::Missing => Action::Connect,
            // the CLI of a client writes a file connect cannot read (the
            // configuration of OpenCode is often JSONC): it is asked to,
            // and what it answers is said
            Current::Broken { .. } if self.client.uses_cli() => Action::Connect,
            Current::Broken { .. } => Action::Refuse,
        }
    }

    /// How the entry is written, for the words: the client's CLI when it
    /// is there to run, else the file.
    pub fn how(&self, m: &Machine) -> String {
        if self.client.uses_cli() && self.program.is_some() {
            return self.client.how(m);
        }
        self.current
            .at()
            .map(ToOwned::to_owned)
            .or_else(|| self.client.home_file(m))
            .map(|p| tilde(&p, m))
            .unwrap_or_else(|| self.client.how(m))
    }
}

/// The client, if it is on this computer, with what it holds.
pub fn see(client: &'static Client, m: &Machine) -> Option<Seen> {
    let program = client.program(m);
    let there = match client.detect {
        Detect::Program(_) => program.is_some(),
        Detect::Folder(folder) => m.folder(folder).is_some(),
        Detect::FolderOrProgram { folder, .. } => program.is_some() || m.folder(folder).is_some(),
        Detect::Windows { under, folder } => m.windows_folder(under, folder).is_some(),
    };
    if !there {
        return None;
    }
    Some(Seen {
        client,
        program,
        current: read_current(client, m),
        shadows: shadows(client, m),
    })
}

/// Where else an `engramma` entry hides and wins: Claude Code keeps the
/// local scope of every project in `~/.claude.json`, under the project's
/// folder — and a definition there beats the one of the user scope. The
/// projects whose entry is there, as a person writes their folder.
fn shadows(client: &Client, m: &Machine) -> Vec<String> {
    if client.id != "claude-code" {
        return Vec::new();
    }
    let Some(path) = m.under_home(".claude.json") else {
        return Vec::new();
    };
    let Ok(doc) = JsonFile::load(&path) else {
        return Vec::new();
    };
    let Some(projects) = doc.get(&["projects"]).and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut found: Vec<String> = projects
        .iter()
        .filter(|(_, v)| v.get("mcpServers").is_some_and(|s| s.get(NAME).is_some()))
        .map(|(folder, _)| tilde(Path::new(folder), m))
        .collect();
    found.sort();
    found
}

/// What the client holds: the first of its files that holds the entry
/// wins; a file that cannot be read is said, unless a later one holds the
/// entry after all.
pub fn read_current(client: &Client, m: &Machine) -> Current {
    let mut broken: Option<Current> = None;
    for loc in client.locations(m) {
        let Some(path) = &loc.path else {
            continue;
        };
        match read_location(&loc, &tilde(path, m)) {
            Ok(None) => {}
            Ok(Some((entry, raw))) => {
                return Current::Found {
                    entry,
                    raw,
                    at: path.clone(),
                    container: loc.container,
                };
            }
            Err(why) => {
                if broken.is_none() {
                    broken = Some(Current::Broken {
                        at: Some(path.clone()),
                        why,
                    });
                }
            }
        }
    }
    broken.unwrap_or(Current::Missing)
}

/// `Ok(None)`: the file is there and holds no entry. `shown` is the path as
/// a person writes it.
fn read_location(loc: &Location, shown: &str) -> Result<Option<(Option<Entry>, Value)>, String> {
    let path = loc.path.as_deref().unwrap_or(Path::new(""));
    match &loc.container {
        Container::Json(keys) => {
            let doc = JsonFile::load(path).map_err(|e| match e {
                ReadError::Io(e) => format!("{shown} cannot be read: {e}"),
                other => format!("{shown} is {other}"),
            })?;
            doc.container_ok(keys)
                .map_err(|why| format!("{shown} is not the client's configuration: {why}"))?;
            Ok(doc
                .get(keys)
                .and_then(|c| c.get(NAME))
                .map(|raw| (Entry::from_json(raw), raw.clone())))
        }
        Container::Toml(table) => {
            let bytes = match std::fs::read(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(format!("{shown} cannot be read: {e}")),
                Ok(b) => b,
            };
            let text = String::from_utf8(bytes).map_err(|_| format!("{shown} is not UTF-8"))?;
            let value: Value =
                toml::from_str(&text).map_err(|e| format!("{shown} is not valid TOML ({e})"))?;
            if !value.is_object() {
                return Err(format!(
                    "{shown} is not the client's configuration: its top level is {}, not an object",
                    kind(&value)
                ));
            }
            Ok(value
                .get(table)
                .and_then(|t| t.get(NAME))
                .map(|raw| (Entry::from_json(raw), raw.clone())))
        }
    }
}

/// An entry written: how, where, the copy, and whether it reads back.
#[derive(Clone, Debug)]
pub struct Written {
    /// The words: `via \`claude mcp add\`, user scope`, or the file.
    pub how: String,
    /// The file the entry is in.
    pub file: PathBuf,
    /// The copy, when the file was there.
    pub backup: Option<PathBuf>,
    /// Whether it wrote over another entry.
    pub replaced: bool,
    /// Whether connect could read the entry back (a file that is not plain
    /// JSON stays the CLI's word).
    pub verified: bool,
    /// Why it could not be verified, when it could not.
    pub note: Option<String>,
}

impl Written {
    /// Whether the client's CLI wrote it.
    pub fn via_cli(&self) -> bool {
        self.how.starts_with("via `")
    }
}

/// An entry not written: why, and the way by hand.
#[derive(Clone, Debug)]
pub struct Failure {
    pub why: String,
    pub by_hand: Option<String>,
}

/// Write the entry for a client: through its CLI when there is one to run,
/// else in the file. A client is «done» only if the entry reads back.
///
/// On Windows nothing is written, and no client's CLI is run: the way by
/// hand is the whole answer.
pub fn write(seen: &Seen, m: &Machine, wanted: &Wanted) -> Result<Written, Failure> {
    let client = seen.client;
    let entry = wanted.entry_for(client.id);
    let found = match &seen.current {
        Current::Found { at, container, .. } => Some(Location {
            path: Some(at.clone()),
            container: container.clone(),
        }),
        _ => None,
    };
    if cfg!(windows) {
        return Err(refused_on_windows(seen, m, wanted, found));
    }
    let cli = if client.uses_cli() {
        seen.program.as_deref()
    } else {
        None
    };
    let by_hand = if client.uses_cli() {
        client.command_by_hand(wanted)
    } else {
        None
    };
    match (cli, &found) {
        // a new entry: the CLI adds it
        (Some(program), None) => via_cli(seen, m, wanted, program, false, by_hand),
        // over another: the CLI removes it, then adds — unless it is one
        // that overwrites by itself (OpenCode)
        (Some(program), Some(_))
            if client.remove_argv().is_some() || matches!(client.writer, Writer::OpenCode) =>
        {
            via_cli(seen, m, wanted, program, true, by_hand)
        }
        // the files, and what a CLI cannot do (VS Code has no remove; an
        // entry of Gemini's without its CLI; a native file of VS Code's)
        _ => {
            let loc = found.or_else(|| client.locations(m).first().cloned());
            via_file(seen, m, wanted, &entry, loc)
        }
    }
}

/// Windows: the configuration of a client is not written yet — not in the
/// file by connect, not through the client's CLI. No CLI of the client is
/// run, and none of its files is written or copied; the entry is the whole
/// answer: the command of its CLI when it has one, and what to paste by
/// hand where the entry goes.
fn refused_on_windows(
    seen: &Seen,
    m: &Machine,
    wanted: &Wanted,
    found: Option<Location>,
) -> Failure {
    let client = seen.client;
    let where_ = found.or_else(|| client.locations(m).first().cloned());
    let paste = client.paste_by_hand(m, wanted, where_.as_ref());
    let by_hand = match client.command_by_hand(wanted) {
        Some(command) => format!("run `{command}` by hand — or {paste}"),
        None => paste,
    };
    Failure {
        why: not_on_windows(client.name),
        by_hand: Some(by_hand),
    }
}

/// Why nothing of a client is written on Windows: the words of every door
/// that would — the entry put in ([`write`]), the entry taken away
/// ([`remove`]), and the hooks of Claude Code, both ways.
pub(super) fn not_on_windows(client: &str) -> String {
    format!(
        "connect does not write the configuration of {client} on Windows yet — no file of the \
         client was touched"
    )
}

fn via_cli(
    seen: &Seen,
    m: &Machine,
    wanted: &Wanted,
    program: &Path,
    replacing: bool,
    by_hand: Option<String>,
) -> Result<Written, Failure> {
    let client = seen.client;
    let fail = |why: String| Failure {
        why,
        by_hand: by_hand.clone(),
    };
    // the copy comes first, also when the client's CLI is the one writing
    let backup = copy_before(client, m).map_err(&fail)?;
    let removing = replacing.then(|| client.remove_argv()).flatten();
    if let Some(argv) = &removing {
        run(program, argv, by_hand.as_deref())?;
    }
    let argv = client.add_argv(wanted);
    run(program, &argv, by_hand.as_deref())?;
    let file = client
        .home_file(m)
        .ok_or_else(|| fail("no HOME to write in".to_string()))?;
    let how = client.how(m);
    // the proof: the entry reads back as it should
    let back = read_current(client, m);
    let wanted_entry = wanted.entry_for(client.id);
    let (verified, note) = if matches!(&back, Current::Found { entry: Some(e), .. } if *e == wanted_entry)
    {
        (true, None)
    } else if let Current::Broken { why, .. } = &back {
        // the CLI said it wrote; the file is one connect cannot read, to
        // prove it — said, not hidden
        (
            false,
            Some(format!("written by its CLI; not verified: {why}")),
        )
    } else {
        let words = command_words(program, &argv);
        return Err(fail(if back.is_there() {
            format!(
                "`{words}` exited well, but the entry reads back different: {}",
                back.show().unwrap_or_default()
            )
        } else {
            format!(
                "`{words}` exited well, but no `engramma` entry is in {}",
                tilde(&file, m)
            )
        }));
    };
    Ok(Written {
        how,
        file,
        backup,
        replaced: replacing,
        verified,
        note,
    })
}

fn via_file(
    seen: &Seen,
    m: &Machine,
    wanted: &Wanted,
    entry: &Entry,
    loc: Option<Location>,
) -> Result<Written, Failure> {
    let client = seen.client;
    let Some(path) = loc.as_ref().and_then(|l| l.path.clone()) else {
        return Err(Failure {
            why: "no HOME to write in".to_string(),
            by_hand: Some(format!(
                "add an `engramma` server to {} by hand",
                client.name
            )),
        });
    };
    let loc = loc.unwrap_or_else(|| Location {
        path: Some(path.clone()),
        container: Container::Json(&[]),
    });
    let shown = tilde(&path, m);
    let by_hand = Some(client.paste_by_hand(m, wanted, Some(&loc)));
    let fail = |why: String| Failure {
        why,
        by_hand: by_hand.clone(),
    };
    let backup = match loc.container {
        Container::Json(keys) => {
            let mut doc = JsonFile::load(&path).map_err(|e| fail(format!("{shown} {e}")))?;
            doc.set(keys, NAME, client.file_entry(entry))
                .map_err(|why| fail(format!("{shown} is not the client's configuration: {why}")))?;
            doc.write()
        }
        // v0.7.0.2: Codex without its CLI (the ChatGPT app), Grok
        Container::Toml(table) => {
            let mut doc = TomlFile::load(&path).map_err(|e| fail(format!("{shown} {e}")))?;
            doc.set(table, NAME, entry)
                .map_err(|why| fail(format!("{shown} is not the client's configuration: {why}")))?;
            doc.write()
        }
    }
    .map_err(|e| fail(format!("{shown} could not be written: {e}")))?;
    Ok(Written {
        how: shown,
        file: path,
        backup,
        replaced: seen.current.is_there(),
        verified: true,
        note: None,
    })
}

/// The copy of a client's file, before its CLI writes: `<file>.bak`.
fn copy_before(client: &Client, m: &Machine) -> Result<Option<PathBuf>, String> {
    let Some(file) = client.home_file(m) else {
        return Ok(None);
    };
    if !file.exists() {
        return Ok(None);
    }
    let backup = sibling(&file, ".bak");
    std::fs::copy(&file, &backup)
        .map(|_| Some(backup))
        .map_err(|e| format!("{} could not be copied first: {e}", tilde(&file, m)))
}

/// How long a client's CLI may take before connect gives up on it — a
/// third party's program, on a computer that may be busy or offline.
/// `ENGRAMMA_CONNECT_CLI_TIMEOUT_MS` shortens it: the tests alone read it.
fn cli_timeout() -> Duration {
    std::env::var("ENGRAMMA_CONNECT_CLI_TIMEOUT_MS")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(Duration::from_secs(120))
}

/// What a CLI says on one of its pipes: the beginning is kept, the rest is
/// read and let go. What it left running may hold the pipe open for as long
/// as it lives, so the end of the pipe is never waited for without a limit.
struct Said {
    kept: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

impl Said {
    const KEPT: usize = 64 * 1024;

    fn by(pipe: Option<impl Read + Send + 'static>) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let into = Arc::clone(&kept);
        let reader = std::thread::spawn(move || {
            let Some(mut pipe) = pipe else { return };
            let mut chunk = [0_u8; 4096];
            while let Ok(n) = pipe.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut into = into.lock().unwrap_or_else(PoisonError::into_inner);
                let room = Self::KEPT.saturating_sub(into.len()).min(n);
                into.extend_from_slice(&chunk[..room]);
            }
        });
        Self { kept, reader }
    }

    /// Its words, once the CLI has ended: all of them, or those of the
    /// first two seconds.
    fn text(&self) -> String {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !self.reader.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&kept).into_owned()
    }
}

/// Run the CLI of a client with an argv — never a string for a shell —
/// and never forever: past the timeout it is killed and said.
fn run(program: &Path, argv: &[OsString], by_hand: Option<&str>) -> Result<(), Failure> {
    let words = command_words(program, argv);
    let fail = |why: String| Failure {
        why,
        by_hand: by_hand.map(str::to_string),
    };
    let mut command = Command::new(program);
    command
        .args(argv)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // contained: a CLI that hangs is stopped with whatever it started
    let mut held = Contained::spawn(&mut command, Limits::default())
        .map_err(|e| fail(format!("cannot run `{words}`: {e}")))?;
    // the pipes are drained as they fill, or a CLI that talks a lot would
    // wait for a reader that only comes when it ends
    let out = Said::by(held.child().stdout.take());
    let err = Said::by(held.child().stderr.take());
    let timeout = cli_timeout();
    let deadline = Instant::now() + timeout;
    let status = loop {
        match held.child().try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    held.stop();
                    let shown = if timeout.as_secs() > 0 {
                        format!("{} s", timeout.as_secs())
                    } else {
                        format!("{} ms", timeout.as_millis())
                    };
                    return Err(fail(format!(
                        "`{words}` did not end within {shown}: stopped — \
                         run it by hand, or connect this client again"
                    )));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(fail(format!("`{words}`: {e}"))),
        }
    };
    // it ended by itself: what it left running is its own
    held.release();
    if status.success() {
        return Ok(());
    }
    let code = status
        .code()
        .map(|c| format!("code {c}"))
        .unwrap_or_else(|| "a signal".to_string());
    let mut said = err.text();
    if said.trim().is_empty() {
        said = out.text();
    }
    let said: String = said
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ")
        .chars()
        .take(400)
        .collect();
    Err(fail(format!("`{words}` exited with {code}: {said}")))
}

/// An entry taken away: how, where, the copy.
#[derive(Clone, Debug)]
pub struct Removed {
    pub how: String,
    pub file: PathBuf,
    pub backup: Option<PathBuf>,
}

/// Take the entry of a client away — by its CLI when it has a remove, else
/// from the file. `Ok(None)`: there was no entry.
///
/// On Windows nothing is taken away, as nothing is written ([`write`]):
/// the way by hand is the whole answer.
pub fn remove(seen: &Seen, m: &Machine) -> Result<Option<Removed>, Failure> {
    let client = seen.client;
    match &seen.current {
        Current::Missing => Ok(None),
        Current::Broken { at, why } => Err(Failure {
            why: format!("{why}: the entry stays"),
            by_hand: at.as_ref().map(|p| client.remove_by_hand(m, p, None)),
        }),
        Current::Found { at, container, .. } => {
            // through the CLI, when there is one that removes
            if let (Some(program), Some(argv)) = (seen.program.as_deref(), client.remove_argv()) {
                let by_hand = Some(format!(
                    "{} {}",
                    program.display(),
                    argv.iter()
                        .map(|a| shell_word(a))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
                let fail = |why: String| Failure {
                    why,
                    by_hand: by_hand.clone(),
                };
                if cfg!(windows) {
                    return Err(fail(not_on_windows(client.name)));
                }
                let backup = copy_before(client, m).map_err(&fail)?;
                run(program, &argv, by_hand.as_deref())?;
                if read_current(client, m).entry().is_some() {
                    return Err(fail(format!(
                        "`{}` exited well, but the entry is still there",
                        command_words(program, &argv)
                    )));
                }
                return Ok(Some(Removed {
                    how: format!("via `{}`", command_words(program, &argv)),
                    file: client.home_file(m).unwrap_or_else(|| at.clone()),
                    backup,
                }));
            }
            // the file
            let shown = tilde(at, m);
            let by_hand = client.remove_by_hand(m, at, Some(container));
            let fail = |why: String| Failure {
                why,
                by_hand: Some(by_hand.clone()),
            };
            if cfg!(windows) {
                return Err(fail(not_on_windows(client.name)));
            }
            let backup = match container {
                Container::Json(keys) => {
                    let mut doc = JsonFile::load(at).map_err(|e| fail(format!("{shown} {e}")))?;
                    doc.remove(keys, NAME);
                    doc.write()
                }
                Container::Toml(table) => {
                    let mut doc = TomlFile::load(at).map_err(|e| fail(format!("{shown} {e}")))?;
                    doc.remove(table, NAME);
                    doc.write()
                }
            }
            .map_err(|e| fail(format!("{shown} could not be written: {e}")))?;
            Ok(Some(Removed {
                how: shown,
                file: at.clone(),
                backup,
            }))
        }
    }
}

/// The diff of a text and its tomorrow, in the shape `diff -u` writes: a
/// hunk header, then the lines — a space before the ones that stay, `-`
/// and `+` around the ones that move — with two lines of context. For the
/// configuration files of clients, which are short: past a few thousand
/// lines the tomorrow is shown whole.
pub fn unified(before: &str, after: &str, name: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let mut out = format!("--- {name}\n+++ {name}\n");
    if a.len().saturating_mul(b.len()) > 4_000_000 {
        return format!("{out}@@ the file is long; with engramma:\n{after}");
    }
    let mut table = vec![vec![0_usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            table[i][j] = if a[i] == b[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut ops: Vec<(u8, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            ops.push((b' ', a[i]));
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            ops.push((b'-', a[i]));
            i += 1;
        } else {
            ops.push((b'+', b[j]));
            j += 1;
        }
    }
    for line in &a[i..] {
        ops.push((b'-', line));
    }
    for line in &b[j..] {
        ops.push((b'+', line));
    }
    // the hunks: the changed lines, with two of context, merged
    const CONTEXT: usize = 2;
    let mut hunks: Vec<(usize, usize)> = Vec::new();
    for (k, (mark, _)) in ops.iter().enumerate() {
        if *mark == b' ' {
            continue;
        }
        let from = k.saturating_sub(CONTEXT);
        let to = (k + CONTEXT + 1).min(ops.len());
        match hunks.last_mut() {
            Some(last) if from <= last.1 => last.1 = to,
            _ => hunks.push((from, to)),
        }
    }
    let mut old = 1_usize;
    let mut new = 1_usize;
    let mut at = 0;
    for (from, to) in hunks {
        for (mark, _) in &ops[at..from] {
            match mark {
                b'+' => new += 1,
                b'-' => old += 1,
                _ => {
                    old += 1;
                    new += 1;
                }
            }
        }
        let (mut old_n, mut new_n) = (0_usize, 0_usize);
        for (mark, _) in &ops[from..to] {
            match mark {
                b'+' => new_n += 1,
                b'-' => old_n += 1,
                _ => {
                    old_n += 1;
                    new_n += 1;
                }
            }
        }
        out.push_str(&format!("@@ -{old},{old_n} +{new},{new_n} @@\n"));
        for (mark, line) in &ops[from..to] {
            // as `diff -u` writes them: the mark where the space of the
            // lines that stay is, the line as it is after it
            out.push(char::from(*mark));
            out.push_str(line);
            out.push('\n');
        }
        old += old_n;
        new += new_n;
        at = to;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows writes nothing: the refusal carries the WHOLE way by hand —
    /// the command of the client's CLI when it has one, and the block to
    /// paste where the entry goes. Proven here for the shape of the answer.
    #[test]
    fn the_refusal_of_windows_carries_the_way_by_hand_whole() {
        let m = Machine {
            home: Some(PathBuf::from("/home/you")),
            config: Some(PathBuf::from("/home/you/.config")),
            copilot: Some(PathBuf::from("/home/you/.copilot")),
            path: Vec::new(),
            windows: None,
        };
        let wanted = Wanted {
            credential_root: None,
            bin: PathBuf::from("/usr/local/bin/engramma"),
            head: vec!["mcp".into()],
            cells: vec!["default".into()],
            docs_cells: vec![],
            propose: false,
            distro: None,
        };
        let seen = |client: &'static Client| Seen {
            client,
            program: None,
            current: Current::Missing,
            shadows: Vec::new(),
        };

        // written through its CLI: the command, then the block
        let claude = refused_on_windows(
            &seen(Client::with_id("claude-code").expect(/* t */ "claude-code")),
            &m,
            &wanted,
            None,
        );
        assert!(claude.why.contains("Windows"), "{}", claude.why);
        let by_hand = claude.by_hand.expect(/* whole */ "the way by hand");
        assert!(
            by_hand.starts_with("run `claude mcp add --scope user engramma"),
            "{by_hand}"
        );
        assert!(
            by_hand.contains("paste this by hand under \"mcpServers\" in ~/.claude.json"),
            "{by_hand}"
        );

        // written in its file: the block alone, the entry in it
        let cursor = refused_on_windows(
            &seen(Client::with_id("cursor").expect(/* t */ "cursor")),
            &m,
            &wanted,
            None,
        );
        let by_hand = cursor.by_hand.expect(/* whole */ "the way by hand");
        assert!(
            by_hand.starts_with("paste this by hand under \"mcpServers\" in ~/.cursor/mcp.json"),
            "{by_hand}"
        );
        assert!(by_hand.contains("\"engramma\""), "{by_hand}");
        assert!(by_hand.contains("/usr/local/bin/engramma"), "{by_hand}");
    }

    #[test]
    fn the_diff_shows_what_moves_with_two_lines_of_context() {
        let before = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 3,\n  \"d\": 4\n}\n";
        let after = "{\n  \"a\": 1,\n  \"b\": 2,\n  \"c\": 33,\n  \"d\": 4,\n  \"e\": 5\n}\n";
        assert_eq!(
            unified(before, after, "f"),
            "--- f\n+++ f\n@@ -2,5 +2,6 @@\n   \"a\": 1,\n   \"b\": 2,\n-  \"c\": 3,\n-  \"d\": 4\n+  \"c\": 33,\n+  \"d\": 4,\n+  \"e\": 5\n }\n"
        );
    }

    #[test]
    fn the_same_text_has_no_hunk_and_a_new_file_is_all_plus() {
        assert_eq!(unified("a\nb\n", "a\nb\n", "f"), "--- f\n+++ f\n");
        assert_eq!(
            unified("", "{\n}\n", "f"),
            "--- f\n+++ f\n@@ -1,0 +1,2 @@\n+{\n+}\n"
        );
    }

    #[test]
    fn two_far_changes_are_two_hunks() {
        let before = "a\nb\nc\nd\ne\nf\ng\n";
        let after = "A\nb\nc\nd\ne\nf\nG\n";
        let diff = unified(before, after, "f");
        assert_eq!(diff.matches("@@ -").count(), 2, "{diff}");
        assert!(diff.contains("@@ -1,3 +1,3 @@\n-a\n+A\n b\n c\n"), "{diff}");
        assert!(diff.contains("@@ -5,3 +5,3 @@\n e\n f\n-g\n+G\n"), "{diff}");
    }
}
