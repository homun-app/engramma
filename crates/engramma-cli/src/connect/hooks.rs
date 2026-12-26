// SPDX-License-Identifier: Apache-2.0

//! The hooks of Claude Code in `~/.claude/settings.json`: what `connect`
//! writes for that client after its entry — the rule and the index of the
//! notes at the start of a session, a reminder when a message asks to
//! remember (`engramma hook claude-code <event>`) — and what `disconnect`
//! takes away.
//!
//! The file is the person's, and holds the hooks of every other plugin:
//! only the hooks of Engramma's move. One is Engramma's when its `command`
//! contains ` hook claude-code ` followed by one of its two events — another
//! tool may have a `hook claude-code` of its own (atuin has one): those are replaced — one per event,
//! never twice — and every other group, every other event and every other
//! key of the file stay as they are. The file is written as the files of
//! the clients are: a copy `<file>.bak` first, the whole file at once, and
//! the hooks read back before they are called written.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::detect::{Machine, tilde};
use super::entry::{Wanted, shell_word};
use super::jsonfile::{JsonFile, ReadError, kind};
use super::plan::Failure;

/// The only client `connect` writes hooks for.
pub const CLIENT: &str = "claude-code";

/// A hook of Engramma's in Claude Code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// As Claude Code names it in its settings.
    pub name: &'static str,
    /// As the command line of the hook names it.
    pub word: &'static str,
    /// When it fires, for the events that match: the ways a session starts.
    /// A session resumed keeps the context it had, and fires nothing.
    pub matcher: Option<&'static str>,
    /// Seconds before Claude Code cancels it.
    pub timeout: u64,
}

/// The two hooks, in the order they are written.
pub const EVENTS: [Event; 2] = [
    Event {
        name: "SessionStart",
        word: "session-start",
        matcher: Some("startup|clear|compact"),
        timeout: 10,
    },
    Event {
        name: "UserPromptSubmit",
        word: "user-prompt-submit",
        matcher: None,
        timeout: 5,
    },
];

/// The settings of Claude Code.
pub fn file(m: &Machine) -> Option<PathBuf> {
    m.claude_settings()
}

/// The arguments of a hook: the root of the entry, then the hook with the
/// cells of the entry — a hook and the entry always point at the same
/// memory.
fn arguments(wanted: &Wanted, event: &Event) -> Vec<String> {
    // what follows `mcp` in the entry: `--root <path>`, for a root that is not the default one
    let mut args: Vec<String> = wanted.head.iter().skip(1).cloned().collect();
    args.extend(["hook", CLIENT, event.word, "--cells"].map(String::from));
    args.push(wanted.cells.join(","));
    if let Some(key) = wanted.key_path(CLIENT) {
        args.extend(["--agent-key".to_string(), key.display().to_string()]);
    }
    args
}

/// The command line of a hook, for the shell Claude Code hands it to on
/// Unix. It ends with `|| true`: a binary older than the hooks refuses
/// `hook` with an exit 2, and on a prompt a 2 blocks.
fn command(wanted: &Wanted, event: &Event) -> String {
    let words: Vec<String> = std::iter::once(shell_word(wanted.bin.as_os_str()))
        .chain(
            arguments(wanted, event)
                .iter()
                .map(|word| shell_word(OsStr::new(word))),
        )
        .collect();
    format!("{} || true", words.join(" "))
}

/// Whether a handler is a hook of Engramma's: its `command` runs
/// ` hook claude-code <event>` with one of the events of Engramma — or, when
/// it names its arguments apart, they are those three words, one each. The
/// words ` hook claude-code ` alone are not enough: another tool may have a
/// subcommand of that name (`atuin hook claude-code`), and its hook is not
/// Engramma's to replace or to take away.
pub fn is_ours(handler: &Value) -> bool {
    let Some(command) = handler.get("command").and_then(Value::as_str) else {
        return false;
    };
    if let Some(args) = handler.get("args").and_then(Value::as_array) {
        return EVENTS.iter().any(|event| {
            args.windows(3)
                .any(|words| words == ["hook", CLIENT, event.word])
        });
    }
    EVENTS.iter().any(|event| {
        command.contains(&format!(" hook {CLIENT} {} ", event.word))
            || command.ends_with(&format!(" hook {CLIENT} {}", event.word))
    })
}

/// The handler of an event, as the settings hold it.
fn handler(wanted: &Wanted, event: &Event) -> Value {
    handler_on(cfg!(windows), wanted, event)
}

/// On Windows the shell of a hook is Git Bash or PowerShell, as the computer
/// has them, and no one line is read alike by both: there the program and
/// its arguments are named apart and Claude Code starts it with no shell in
/// between (its "exec form", from 2.1.139). No `|| true` is needed: every
/// binary for Windows knows the hooks.
fn handler_on(windows: bool, wanted: &Wanted, event: &Event) -> Value {
    if windows {
        return json!({
            "type": "command",
            "command": wanted.bin.display().to_string(),
            "args": arguments(wanted, event),
            "timeout": event.timeout,
        });
    }
    json!({
        "type": "command",
        "command": command(wanted, event),
        "timeout": event.timeout,
    })
}

/// The group of an event: its matcher, when it has one, and its handler.
fn group(wanted: &Wanted, event: &Event) -> Value {
    let mut group = Map::new();
    if let Some(matcher) = event.matcher {
        group.insert("matcher".to_string(), json!(matcher));
    }
    group.insert(
        "hooks".to_string(),
        Value::Array(vec![handler(wanted, event)]),
    );
    Value::Object(group)
}

/// The hooks of today, as the settings hold them.
pub fn hooks_of(wanted: &Wanted) -> Value {
    Value::Object(
        EVENTS
            .iter()
            .map(|event| {
                (
                    event.name.to_string(),
                    Value::Array(vec![group(wanted, event)]),
                )
            })
            .collect(),
    )
}

/// Put the hooks of today in `hooks` (an object): those of Engramma's that
/// are there go — a group left with no handler goes too — and the new ones
/// come last. `Ok(false)`: they already were the ones of today.
pub fn put(hooks: &mut Value, wanted: &Wanted) -> Result<bool, String> {
    let mut changed = false;
    for event in EVENTS.iter() {
        let groups = groups_of(hooks, event.name)?;
        if is_current(groups, wanted, event) {
            continue;
        }
        take_ours(groups);
        groups.push(group(wanted, event));
        changed = true;
    }
    Ok(changed)
}

/// Take the hooks of Engramma's out of `hooks`, from every event; a group
/// left with no handler goes, and so does an event left with no group.
/// `Ok(false)`: there were none.
pub fn take(hooks: &mut Value) -> Result<bool, String> {
    let what = kind(hooks);
    let object = hooks
        .as_object_mut()
        .ok_or_else(|| format!("`hooks` is {what}, not an object"))?;
    let events: Vec<String> = object.keys().cloned().collect();
    let mut changed = false;
    for event in events {
        let Some(groups) = object.get_mut(&event).and_then(Value::as_array_mut) else {
            let what = kind(&object[&event]);
            return Err(format!("`hooks.{event}` is {what}, not an array"));
        };
        let was = !groups.is_empty();
        if take_ours(groups) {
            changed = true;
            if was && groups.is_empty() {
                object.remove(&event);
            }
        }
    }
    Ok(changed)
}

/// The groups of an event in `hooks` — born when the event is not there
/// yet. `Err` when what sits under the event is not an array.
fn groups_of<'a>(hooks: &'a mut Value, event: &str) -> Result<&'a mut Vec<Value>, String> {
    let what = kind(hooks);
    let object = hooks
        .as_object_mut()
        .ok_or_else(|| format!("`hooks` is {what}, not an object"))?;
    let groups = object
        .entry(event)
        .or_insert_with(|| Value::Array(Vec::new()));
    match groups {
        Value::Array(groups) => Ok(groups),
        other => Err(format!("`hooks.{event}` is {}, not an array", kind(other))),
    }
}

/// Whether an event holds ONE hook of Engramma's, alone in its group, and
/// it is the one of today — wherever the group sits. Under another matcher
/// it would not fire when it should: that is not the one of today.
fn is_current(groups: &[Value], wanted: &Wanted, event: &Event) -> bool {
    let ours: Vec<(&Value, &Vec<Value>)> = groups
        .iter()
        .filter_map(|group| Some((group, group.get("hooks")?.as_array()?)))
        .filter(|(_, handlers)| handlers.iter().any(is_ours))
        .collect();
    let [(group, handlers)] = ours.as_slice() else {
        return false;
    };
    // an event that matches nothing fires whatever its group says
    let fires = event
        .matcher
        .is_none_or(|matcher| group.get("matcher").and_then(Value::as_str) == Some(matcher));
    fires && handlers.len() == 1 && handlers[0] == handler(wanted, event)
}

/// Take the hooks of Engramma's out of the groups of an event; a group
/// left with no handler goes. Back: whether anything went.
fn take_ours(groups: &mut Vec<Value>) -> bool {
    let mut changed = false;
    for at in (0..groups.len()).rev() {
        let Some(handlers) = groups[at].get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        let before = handlers.len();
        handlers.retain(|handler| !is_ours(handler));
        if handlers.len() != before {
            changed = true;
            if handlers.is_empty() {
                groups.remove(at);
            }
        }
    }
    changed
}

/// Why a file cannot be read, in the words of the files of the clients.
fn unreadable(shown: &str, e: ReadError) -> String {
    match e {
        ReadError::Io(e) => format!("{shown} cannot be read: {e}"),
        other => format!("{shown} is {other}"),
    }
}

/// The settings read as Claude Code's — and the file they are in. A file
/// that is not there is an empty document.
fn load(m: &Machine) -> Result<(JsonFile, PathBuf), String> {
    let file = file(m).ok_or_else(|| "no HOME to read in".to_string())?;
    let shown = tilde(&file, m);
    let doc = JsonFile::load(&file).map_err(|e| unreadable(&shown, e))?;
    doc.container_ok(&["hooks"])
        .map_err(|why| format!("{shown} is not Claude Code's settings: {why}"))?;
    Ok((doc, file))
}

/// What the hooks of Engramma's the settings hold run, by event.
fn ours_in(doc: &JsonFile) -> [Vec<Runs>; EVENTS.len()] {
    EVENTS.map(|event| {
        doc.get(&["hooks", event.name])
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks"))
            .filter_map(Value::as_array)
            .flatten()
            .filter(|handler| is_ours(handler))
            .map(runs)
            .collect()
    })
}

/// What a handler runs: its command and its arguments, as they are written.
type Runs = (Option<Value>, Option<Value>);

fn runs(handler: &Value) -> Runs {
    (
        handler.get("command").cloned(),
        handler.get("args").cloned(),
    )
}

/// Compare the generated commands as data. Never parse or execute shell
/// syntax from settings. A partial set of matching hooks needs no change.
pub fn incompatible(m: &Machine, wanted: &Wanted) -> Result<bool, String> {
    let (doc, _) = load(m)?;
    Ok(EVENTS.iter().zip(ours_in(&doc)).any(|(event, saved)| {
        let expected = runs(&handler(wanted, event));
        saved.iter().any(|saved| saved != &expected)
    }))
}

/// What to do by hand when connect could not write the hooks.
fn by_hand(m: &Machine, wanted: &Wanted) -> String {
    let file = file(m)
        .map(|file| tilde(&file, m))
        .unwrap_or_else(|| "the settings of Claude Code".to_string());
    let body = serde_json::to_string_pretty(&hooks_of(wanted)).unwrap_or_default();
    format!("paste this by hand under \"hooks\" in {file}:\n{body}")
}

/// The failure of a write: why, and the way by hand.
fn fail<'a>(m: &'a Machine, wanted: &'a Wanted) -> impl Fn(String) -> Failure + 'a {
    move |why| Failure {
        why,
        by_hand: Some(by_hand(m, wanted)),
    }
}

/// The folder of Claude Code, when it is not there: private, as the
/// folders of a home are.
fn make_dir(dir: &Path) -> std::io::Result<()> {
    engramma_core::private::create_dir_all(dir)
}

/// The settings with the hooks of today put in: what a write holds.
pub struct Ready {
    doc: JsonFile,
    /// The file.
    pub file: PathBuf,
    /// Whether anything moves: `false` when the hooks already are the ones
    /// of today.
    pub changed: bool,
}

/// Read the settings and put the hooks of today in them — in memory:
/// nothing is written.
pub fn ready(m: &Machine, wanted: &Wanted) -> Result<Ready, Failure> {
    let fail = fail(m, wanted);
    let (mut doc, file) = load(m).map_err(&fail)?;
    let shown = tilde(&file, m);
    let there = doc.get(&["hooks"]).is_some();
    let mut hooks = doc
        .get(&["hooks"])
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    let changed = put(&mut hooks, wanted).map_err(&fail)?;
    if changed || !there {
        doc.set(&[], "hooks", hooks)
            .map_err(|why| fail(format!("{shown} is not Claude Code's settings: {why}")))?;
    }
    Ok(Ready { doc, file, changed })
}

/// The hooks written: the file, and the copy when the file was there.
pub struct Written {
    pub file: PathBuf,
    pub backup: Option<PathBuf>,
    /// Whether anything was written: `false` when the hooks already were
    /// the ones of today.
    pub changed: bool,
}

/// Write the hooks of today in the settings, beside the others'; a client
/// is «done» only if they read back as they should.
pub fn write(m: &Machine, wanted: &Wanted) -> Result<Written, Failure> {
    let fail = fail(m, wanted);
    let ready = ready(m, wanted)?;
    let file = ready.file;
    let shown = tilde(&file, m);
    if !ready.changed {
        return Ok(Written {
            file,
            backup: None,
            changed: false,
        });
    }
    // Claude Code may never have run: its folder is born with the settings
    if let Some(dir) = file.parent() {
        make_dir(dir).map_err(|e| {
            fail(format!(
                "{shown} could not be written: {}: {e}",
                dir.display()
            ))
        })?;
    }
    let backup = ready
        .doc
        .write()
        .map_err(|e| fail(format!("{shown} could not be written: {e}")))?;
    // the proof: the hooks read back as they should
    let (back, _) = load(m).map_err(|e| fail(format!("{shown} was written, but {e}")))?;
    let read = ours_in(&back);
    for (event, read) in EVENTS.iter().zip(read) {
        if read != [runs(&handler(wanted, event))] {
            return Err(fail(format!(
                "{shown} was written, but its {} hook does not read back as it should",
                event.name
            )));
        }
    }
    Ok(Written {
        file,
        backup,
        changed: true,
    })
}

/// What a write would change in the settings: the file as it is and as it
/// would be. `Ok(None)`: nothing would move.
pub fn preview(m: &Machine, wanted: &Wanted) -> Result<Option<(String, String)>, Failure> {
    let ready = ready(m, wanted)?;
    Ok(ready.changed.then(|| {
        (
            ready.doc.original.clone().unwrap_or_default(),
            ready.doc.render(),
        )
    }))
}

/// The hooks taken away: the file, and the copy.
#[derive(Clone, Debug)]
pub struct Removed {
    pub file: PathBuf,
    pub backup: Option<PathBuf>,
}

/// Take the hooks of Engramma's out of the settings — and only those; a
/// `hooks` key left with nothing in it goes. `Ok(None)`: there were none,
/// and nothing is touched.
pub fn remove(m: &Machine) -> Result<Option<Removed>, Failure> {
    let file = file(m).ok_or_else(|| Failure {
        why: "no HOME to read in".to_string(),
        by_hand: None,
    })?;
    let shown = tilde(&file, m);
    let by_hand =
        format!("remove by hand, from {shown}, the hooks that run `engramma … hook {CLIENT} …`");
    let fail = |why: String| Failure {
        why,
        by_hand: Some(by_hand.clone()),
    };
    let (mut doc, _) = load(m).map_err(&fail)?;
    if !doc.exists() {
        return Ok(None);
    }
    let Some(mut hooks) = doc.get(&["hooks"]).cloned() else {
        return Ok(None);
    };
    if !take(&mut hooks).map_err(&fail)? {
        return Ok(None);
    }
    if hooks.as_object().is_some_and(Map::is_empty) {
        doc.remove(&[], "hooks");
    } else {
        doc.set(&[], "hooks", hooks)
            .map_err(|why| fail(format!("{shown} is not Claude Code's settings: {why}")))?;
    }
    let backup = doc
        .write()
        .map_err(|e| fail(format!("{shown} could not be written: {e}")))?;
    // the proof: no hook of Engramma's reads back
    let (back, _) = load(m).map_err(|e| fail(format!("{shown} was written, but {e}")))?;
    if ours_in(&back).iter().any(|ours| !ours.is_empty()) {
        return Err(fail(format!(
            "{shown} was written, but a hook of Engramma's still reads back in it"
        )));
    }
    Ok(Some(Removed { file, backup }))
}

/// What the settings hold today for the hooks of Engramma's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// None: no file, or no hook of ours in it.
    None,
    /// The events that hold one.
    Events(Vec<&'static str>),
    /// The file cannot be read as Claude Code's settings: why.
    Broken(String),
}

/// What the settings hold today — what `connect --status` says.
pub fn held(m: &Machine) -> Held {
    match load(m) {
        Ok((doc, _)) if !doc.exists() => Held::None,
        Ok((doc, _)) => {
            let events: Vec<&'static str> = EVENTS
                .iter()
                .zip(ours_in(&doc))
                .filter(|(_, ours)| !ours.is_empty())
                .map(|(event, _)| event.name)
                .collect();
            if events.is_empty() {
                Held::None
            } else {
                Held::Events(events)
            }
        }
        Err(why) => Held::Broken(why),
    }
}

/// The words of `--status`: whether the hooks are there.
pub fn said(m: &Machine) -> String {
    match held(m) {
        Held::None => "hooks: off".to_string(),
        Held::Events(events) if events.len() == EVENTS.len() => "hooks: on".to_string(),
        Held::Events(events) => format!("hooks: {} only", events.join(", ")),
        Held::Broken(_) => "hooks: unknown".to_string(),
    }
}

/// The JSON twin of [`held`]: `hooks` in `connect --status --json`.
pub fn json(m: &Machine) -> Value {
    let file = file(m).map(|file| file.display().to_string());
    let (events, error) = match held(m) {
        Held::None => (Vec::new(), Value::Null),
        Held::Events(events) => (events, Value::Null),
        Held::Broken(why) => (Vec::new(), json!(why)),
    };
    json!({ "file": file, "events": events, "error": error })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The entry of a memory — under a root of one's own, or the default.
    fn wanted(root: Option<&str>) -> Wanted {
        let mut head = vec!["mcp".to_string()];
        if let Some(root) = root {
            head.extend(["--root".to_string(), root.to_string()]);
        }
        Wanted {
            credential_root: None,
            bin: PathBuf::from("/bin/engramma"),
            head,
            cells: vec!["default".to_string()],
            docs_cells: Vec::new(),
            propose: true,
            distro: None,
        }
    }

    fn keys(v: &Value) -> Vec<&str> {
        v.as_object()
            .expect(/* t */ "an object")
            .keys()
            .map(String::as_str)
            .collect()
    }

    /// How many handlers of Engramma's a `hooks` object holds.
    fn ours(hooks: &Value) -> usize {
        fn walk(v: &Value, n: &mut usize) {
            match v {
                Value::String(s) if s.contains(" hook claude-code ") => *n += 1,
                Value::Array(a) => a.iter().for_each(|v| walk(v, n)),
                Value::Object(o) => o.values().for_each(|v| walk(v, n)),
                _ => {}
            }
        }
        let mut n = 0;
        walk(hooks, &mut n);
        n
    }

    #[test]
    fn the_command_of_a_hook_is_the_entry_s_own_then_the_hook() {
        assert_eq!(
            command(&wanted(None), &EVENTS[0]),
            "/bin/engramma hook claude-code session-start --cells default || true"
        );
        assert_eq!(
            command(&wanted(Some("/mem with space")), &EVENTS[1]),
            "/bin/engramma --root '/mem with space' hook claude-code user-prompt-submit \
             --cells default || true"
        );
    }

    /// On Windows no shell reads the hook: a space in the path needs no
    /// quotes, and the hook is known as Engramma's by its arguments.
    #[test]
    fn on_windows_a_hook_names_its_program_and_its_arguments_apart() {
        let mut wanted = wanted(Some(r"D:\my memory"));
        wanted.bin = PathBuf::from(r"C:\My Apps\engramma.exe");
        let handler = handler_on(true, &wanted, &EVENTS[1]);
        assert_eq!(
            handler,
            json!({
                "type": "command",
                "command": r"C:\My Apps\engramma.exe",
                "args": ["--root", r"D:\my memory", "hook", "claude-code",
                         "user-prompt-submit", "--cells", "default"],
                "timeout": 5,
            })
        );
        assert!(is_ours(&handler));
        assert!(!is_ours(
            &json!({"command": "atuin", "args": ["hook", "claude-code", "--shell"]})
        ));
        // the words inside ONE argument of another program are not a hook
        assert!(!is_ours(&json!({
            "command": "logger",
            "args": ["received hook claude-code session-start "]
        })));
        let mut hooks = json!({"UserPromptSubmit": [{"hooks": [handler]}]});
        assert_eq!(take(&mut hooks), Ok(true));
        assert_eq!(hooks, json!({}));
    }

    #[test]
    fn a_hook_is_ours_by_its_command_and_nothing_else() {
        assert!(is_ours(
            &json!({"type": "command", "command": "/x hook claude-code session-start"})
        ));
        assert!(is_ours(
            &json!({"command": "x hook claude-code user-prompt-submit --cells a || true"})
        ));
        // the words without a space around, or another client: not ours
        assert!(!is_ours(&json!({"command": "x hook claude-code"})));
        // another tool's `hook claude-code`, even with arguments: not ours
        assert!(!is_ours(&json!({"command": "atuin hook claude-code"})));
        assert!(!is_ours(
            &json!({"command": "atuin hook claude-code --shell zsh || true"})
        ));
        assert!(!is_ours(
            &json!({"command": "hook claude-code session-start"})
        ));
        assert!(!is_ours(
            &json!({"command": "/x hook claude-desktop session-start"})
        ));
        assert!(!is_ours(
            &json!({"type": "http", "url": "https://x/?q= hook claude-code "})
        ));
        assert!(!is_ours(&json!("a string")));
    }

    #[test]
    fn the_groups_are_the_shape_claude_code_reads() {
        let hooks = hooks_of(&wanted(None));
        assert_eq!(keys(&hooks), ["SessionStart", "UserPromptSubmit"]);
        assert_eq!(
            hooks["SessionStart"],
            json!([{
                "matcher": "startup|clear|compact",
                "hooks": [{"type": "command",
                           "command": "/bin/engramma hook claude-code session-start --cells default || true",
                           "timeout": 10}]
            }])
        );
        assert_eq!(
            hooks["UserPromptSubmit"],
            json!([{
                "hooks": [{"type": "command",
                           "command": "/bin/engramma hook claude-code user-prompt-submit --cells default || true",
                           "timeout": 5}]
            }])
        );
    }

    /// The others stay — the group of another plugin, a handler that sat
    /// by one of ours, an event that is not ours — and ours are one per
    /// event: the old ones go, a group left with nothing goes.
    #[test]
    fn put_leaves_the_others_and_keeps_one_of_ours_per_event() {
        let others = json!({
            "SessionStart": [
                {"matcher": "startup|clear|compact", "hooks": [{"type": "command", "command": "echo other"}]},
                {"hooks": [{"type": "command", "command": "/old/engramma hook claude-code session-start"}]},
                {"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}, {"type": "command", "command": "/old/engramma hook claude-code session-start"}]}
            ],
            "Stop": [{"hooks": [{"type": "command", "command": "echo stop"}]}]
        });
        let mut hooks = others.clone();
        assert_eq!(put(&mut hooks, &wanted(None)), Ok(true));
        let start = hooks["SessionStart"].as_array().unwrap(/* t */);
        assert_eq!(start.len(), 3, "{start:?}");
        assert_eq!(start[0], others["SessionStart"][0]);
        assert_eq!(
            start[1],
            json!({"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]})
        );
        assert_eq!(start[2], hooks_of(&wanted(None))["SessionStart"][0]);
        assert_eq!(hooks["Stop"], others["Stop"], "an event that is not ours");
        assert_eq!(
            hooks["UserPromptSubmit"],
            hooks_of(&wanted(None))["UserPromptSubmit"]
        );
        assert_eq!(ours(&hooks), 2);

        // again: the ones of today, wherever they sit — nothing moves
        assert_eq!(put(&mut hooks, &wanted(None)), Ok(false));
        let moved = hooks["SessionStart"]
            .as_array()
            .unwrap(/* t */)
            .last()
            .cloned()
            .unwrap(/* t */);
        let mut first = hooks.clone();
        let start = first["SessionStart"].as_array_mut().unwrap(/* t */);
        start.pop();
        start.insert(0, moved);
        assert_eq!(put(&mut first, &wanted(None)), Ok(false));

        // another memory: the hooks of before go, the ones of today come
        // (a root with no space in its name needs no quotes)
        assert_eq!(put(&mut hooks, &wanted(Some("/elsewhere"))), Ok(true));
        assert_eq!(ours(&hooks), 2);
        assert_eq!(
            command_of(&hooks, "SessionStart"),
            "/bin/engramma --root /elsewhere hook claude-code session-start --cells default || true"
        );
        // nothing there: the two events are born
        let mut born = json!({});
        assert_eq!(put(&mut born, &wanted(None)), Ok(true));
        assert_eq!(born, hooks_of(&wanted(None)));
    }

    fn command_of(hooks: &Value, event: &str) -> String {
        hooks[event]
            .as_array()
            .expect(/* t */ "the groups")
            .last()
            .expect(/* t */ "a group")["hooks"][0]["command"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    #[test]
    fn take_removes_ours_from_every_event_and_drops_what_it_left_empty() {
        let mut hooks = json!({
            "SessionStart": [
                {"matcher": "startup|clear|compact", "hooks": [{"type": "command", "command": "echo other"}]},
                {"hooks": [{"type": "command", "command": "x hook claude-code session-start"}]},
                {"hooks": [{"type": "command", "command": "echo hi"}, {"type": "command", "command": "x hook claude-code session-start"}]}
            ],
            "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "x hook claude-code user-prompt-submit"}]}],
            "Notification": []
        });
        assert_eq!(take(&mut hooks), Ok(true));
        assert_eq!(keys(&hooks), ["SessionStart", "Notification"]);
        assert_eq!(
            hooks["SessionStart"],
            json!([
                {"matcher": "startup|clear|compact", "hooks": [{"type": "command", "command": "echo other"}]},
                {"hooks": [{"type": "command", "command": "echo hi"}]}
            ])
        );
        assert_eq!(
            hooks["Notification"],
            json!([]),
            "an empty event of someone else's is not ours to take"
        );
        assert_eq!(take(&mut hooks), Ok(false), "none left");
    }

    #[test]
    fn an_event_that_is_not_an_array_is_refused() {
        let mut hooks = json!({"SessionStart": "nope"});
        assert_eq!(
            put(&mut hooks, &wanted(None)),
            Err("`hooks.SessionStart` is a string, not an array".to_string())
        );
        assert_eq!(
            take(&mut hooks),
            Err("`hooks.SessionStart` is a string, not an array".to_string())
        );
        let mut hooks = json!({"Stop": 7});
        assert_eq!(
            take(&mut hooks),
            Err("`hooks.Stop` is a number, not an array".to_string())
        );
    }
}
