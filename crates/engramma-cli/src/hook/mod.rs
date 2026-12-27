// SPDX-License-Identifier: Apache-2.0

//! `engramma hook claude-code <event>`: the two hooks Claude Code runs to
//! keep Engramma in front of its own memory.
//!
//! - `session-start` answers the rule ([`RULE`]) and, under it, the index
//!   of the active notes ([`index`]): the notes of the project first, then
//!   the most recent ones. The memory is in the context from the first
//!   prompt, as the file memory of Claude Code is.
//! - `user-prompt-submit` answers a reminder ([`REMINDER`]) when the message
//!   asks to remember ([`remember`]), and nothing when it does not. The
//!   reminder is conditional: it may be read in an instruction about the
//!   work, and then Claude has to let it go.
//!
//! The event arrives on stdin as Claude Code writes it; the answer goes to
//! stdout as Claude Code reads it, one JSON object:
//! `{"hookSpecificOutput":{"hookEventName":…,"additionalContext":…}}`.
//!
//! **The hook never blocks Claude Code.** Whatever is wrong — no root, no
//! registry, a cell that cannot be read, a stdin that is not the event, a
//! client or an event it does not know — the exit is 0 (on
//! `UserPromptSubmit` an exit 2 blocks the prompt): the rule alone for
//! `session-start`, nothing for `user-prompt-submit`, and one line on stderr
//! says why. And it never writes: no registry and no device key are born
//! from it, the cells open as the MCP server opens them, and nothing is
//! appended to their logs.

pub(crate) mod index;
pub(crate) mod remember;

use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use engramma_core::grants::Judge as _;
use engramma_core::{Cell, CellError, GrantRegistry, PolicyHandle};

/// The only client of the hooks.
const CLIENT: &str = "claude-code";

/// The rule of `session-start`: where a fact to remember goes.
pub const RULE: &str = "\
Engramma is this user's shared memory, across assistants and people (MCP server `engramma`).
- When the user asks you to remember a fact about people, projects, dates, decisions or preferences, propose it to Engramma with `memory_propose`. Do NOT write it to your own file memory: that is only for your working notes about code and how to work.
- To correct a fact listed below, propose with `supersedes` set to its id.
- Before answering about the user's facts, look at the index below; use `memory_search` for anything not in it.";

/// The reminder of `user-prompt-submit`. It is CONDITIONAL — a phrase that
/// asks to remember can be read in an instruction about the work — so a
/// false one costs a line Claude ignores, not a proposal.
const REMINDER: &str = "If the user is asking you to remember a fact for later, propose it to Engramma with memory_propose (server engramma), not to your file memory. If it is only an instruction for the current task, ignore this note.";

/// How what went wrong begins, on stderr.
const SAID: &str = "engramma hook:";

/// `engramma hook <client> <event>`: the answer on stdout, and the exit 0
/// ALWAYS — on `UserPromptSubmit` an exit 2 blocks the prompt. An error of
/// use (a client or an event the hook does not know, or none named) is one
/// line on stderr, and nothing on stdout — save the rule alone for
/// `session-start`, so that a session is never left without it.
pub fn run(
    cli: &crate::Cli,
    client: Option<&str>,
    event: Option<&str>,
    cells: &[String],
    authenticated: bool,
) {
    let event = match asked(client, event) {
        Ok(event) => event,
        Err(why) => {
            eprintln!("{SAID} {why}");
            if event == Some(SESSION_START) {
                emit(Event::SessionStart, RULE);
            }
            return;
        }
    };
    let read = match read_stdin() {
        Ok(text) => Input::parse(&text),
        Err(why) => Err(why),
    };
    let input = read.as_ref().map_err(String::as_str);
    let (context, wrong) = match event {
        Event::SessionStart if !authenticated => (
            Some(RULE.to_string()),
            vec!["missing or invalid agent key".into()],
        ),
        Event::SessionStart => {
            let (context, wrong) = session_start(&crate::root(cli), cells, input);
            (Some(context), wrong)
        }
        Event::UserPromptSubmit => user_prompt_submit(input),
    };
    if let Some(context) = &context {
        emit(event, context);
    }
    if !wrong.is_empty() {
        eprintln!("{SAID} {}", wrong.join("; "));
    }
}

/// The event the command names — or why the command is misused: a client
/// that is not the one the hook speaks for, an event it does not know, or
/// nothing named at all.
fn asked(client: Option<&str>, event: Option<&str>) -> Result<Event, String> {
    let not_ours = match client {
        None => Some(format!("no client was named: `hook {CLIENT} <event>`")),
        Some(other) if other != CLIENT => Some(format!(
            "`hook` speaks for `{CLIENT}` only, not for `{other}`"
        )),
        Some(_) => None,
    };
    match (Event::parse(event), not_ours) {
        (Some(event), None) => Ok(event),
        (_, Some(why)) => Err(why),
        (None, None) => Err(match event {
            None => "no event was named: `session-start` or `user-prompt-submit`".to_string(),
            Some(unknown) => {
                format!("unknown hook event `{unknown}`: `session-start` or `user-prompt-submit`")
            }
        }),
    }
}

/// The two events of Claude Code the hook answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// The rule and the index.
    SessionStart,
    /// The reminder, when the message asks to remember.
    UserPromptSubmit,
}

/// `session-start`, as `connect` writes it on the command line of the hook.
const SESSION_START: &str = "session-start";

/// `user-prompt-submit`, as `connect` writes it on the command line of the hook.
const USER_PROMPT_SUBMIT: &str = "user-prompt-submit";

impl Event {
    /// The event as `connect` writes it in the hooks of Claude Code.
    fn parse(word: Option<&str>) -> Option<Self> {
        match word {
            Some(SESSION_START) => Some(Self::SessionStart),
            Some(USER_PROMPT_SUBMIT) => Some(Self::UserPromptSubmit),
            _ => None,
        }
    }

    /// The name Claude Code expects back.
    fn name(self) -> &'static str {
        match self {
            Self::SessionStart => "SessionStart",
            Self::UserPromptSubmit => "UserPromptSubmit",
        }
    }
}

/// What the hook reads of the event: the folder Claude Code works in, the
/// message. Everything else in the JSON is ignored, and a field of another
/// kind is like one that is not there.
#[derive(Debug, Default, PartialEq, Eq)]
struct Input {
    cwd: Option<String>,
    prompt: Option<String>,
}

impl Input {
    /// The event from the JSON on stdin: whatever is not a JSON object is
    /// no event.
    fn parse(text: &str) -> Result<Self, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("not a JSON event: {e}"))?;
        let Some(event) = value.as_object() else {
            return Err("not a JSON object".to_string());
        };
        let text_of = |key: &str| {
            event
                .get(key)
                .and_then(serde_json::Value::as_str)
                .filter(|text| !text.trim().is_empty())
                .map(str::to_string)
        };
        Ok(Self {
            cwd: text_of("cwd"),
            prompt: text_of("prompt"),
        })
    }

    /// The folder Claude Code works in: the one of the event, else the one
    /// of the process.
    fn folder(&self) -> PathBuf {
        match &self.cwd {
            Some(cwd) => PathBuf::from(cwd),
            None => std::env::current_dir().unwrap_or_default(),
        }
    }
}

/// The event on stdin, as text.
fn read_stdin() -> Result<String, String> {
    let mut text = String::new();
    match std::io::stdin().read_to_string(&mut text) {
        Ok(_) => Ok(text),
        Err(e) => Err(format!("stdin cannot be read: {e}")),
    }
}

/// `session-start`: the context for Claude Code, and what went wrong. With
/// no event on stdin the rule comes alone: nothing says where Claude Code
/// works, and the hook reads nothing else.
fn session_start(
    root: &Path,
    cells: &[String],
    input: Result<&Input, &str>,
) -> (String, Vec<String>) {
    let folder = match input {
        Ok(input) => input.folder(),
        Err(why) => return (RULE.to_string(), vec![format!("no event on stdin: {why}")]),
    };
    let mut wrong = Vec::new();
    let index = match open_cells(root, &cells_of(cells)) {
        Ok(opened) => {
            wrong.extend(opened.left_out);
            let projects = index::project_names(&folder);
            index::build_index(&opened.cells, &projects, index::IndexLimits::default())
        }
        Err(why) => {
            wrong.push(why);
            index::Index::default()
        }
    };
    // no line to show: the rule stands alone
    let context = if index.is_empty() {
        RULE.to_string()
    } else {
        format!("{RULE}\n\n{}", index::render(&index))
    };
    (context, wrong)
}

/// `user-prompt-submit`: the reminder when the message asks to remember,
/// nothing when it does not. The memory is never opened.
fn user_prompt_submit(input: Result<&Input, &str>) -> (Option<String>, Vec<String>) {
    match input {
        Ok(Input {
            prompt: Some(prompt),
            ..
        }) if remember::asks_to_remember(prompt) => (Some(REMINDER.to_string()), Vec::new()),
        Ok(_) => (None, Vec::new()),
        Err(why) => (None, vec![format!("no event on stdin: {why}")]),
    }
}

/// The cells of `--cells`, the `default` one without the flag. A list named
/// empty is one of no cell — an entry of documents alone — and opens nothing.
fn cells_of(cells: &[String]) -> Vec<String> {
    if cells.is_empty() {
        return vec!["default".to_string()];
    }
    cells
        .iter()
        .flat_map(|cells| cells.split(','))
        .map(str::trim)
        .filter(|cell| !cell.is_empty())
        .map(str::to_string)
        .collect()
}

/// The cells the actor may read, opened as the MCP server opens them.
#[derive(Default)]
struct Opened {
    cells: Vec<(String, Cell)>,
    /// The cells that stay out, each with why.
    left_out: Vec<String>,
}

impl Opened {
    /// Whether a cell was asked for already: it is not opened twice.
    fn asked_for(&self, name: &str) -> bool {
        let said = format!("cell `{name}` ");
        self.cells.iter().any(|(known, _)| known == name)
            || self.left_out.iter().any(|why| why.starts_with(&said))
    }
}

/// Open the cells `names` of `root` that the client's tool may READ — the
/// rule of the server: the concessions of the registry at this instant, and
/// a judge that cannot answer closes the list. The cells open as the server
/// opens them, and each is asked for its notes at once: one that cannot be
/// opened, or does not answer, stays out — said.
///
/// `Err` says why nothing could be opened. Nothing is born: a root without
/// a registry has none after, no device key is created, no era is opened.
fn open_cells(root: &Path, names: &[String]) -> Result<Opened, String> {
    if !root.is_dir() {
        return Err(format!(
            "no data root at {}, nothing was indexed",
            root.display()
        ));
    }
    if !root.join("grants.db").exists() {
        return Err(format!(
            "no grants registry in {}: the concessions cannot be read, nothing was indexed",
            root.display()
        ));
    }
    let registry = GrantRegistry::open(root)
        .map_err(|e| format!("the grants registry cannot be read: {e}"))?;
    let actor = format!("{}{CLIENT}", engramma_core::grants::MCP_PREFIX);
    registry
        .has_local_actor(&actor)
        .map_err(|e| format!("{e}"))?;
    let judge = PolicyHandle::for_registry(Arc::new(Mutex::new(registry)))
        .map_err(|e| format!("the grants judge cannot be built: {e}"))?;
    let factory = engramma_core::RootCells::new(root, judge.as_judge());
    let mut opened = Opened::default();
    for name in names {
        if opened.asked_for(name) {
            continue;
        }
        let said = |why: String| format!("cell `{name}` {why}");
        if !engramma_core::grants::is_cell_name(name) {
            opened
                .left_out
                .push(said("is not a cell name: it stays out".to_string()));
            continue;
        }
        // a judge that cannot answer closes the list
        let may_read = match judge.current() {
            Ok(policy) => policy
                .may_read(&actor, name, judge.now_ms())
                .unwrap_or(false),
            Err(e) => {
                opened.left_out.push(said(format!(
                    "stays out: the grants judge could not answer ({e})"
                )));
                continue;
            }
        };
        if !may_read {
            opened
                .left_out
                .push(said(format!("stays out: `{actor}` may not read it")));
            continue;
        }
        let path = root.join("cells").join(format!("{name}.sqlite"));
        if !path.is_file() {
            opened
                .left_out
                .push(said(format!("is not in {}", root.display())));
            continue;
        }
        // opened as the server opens it, and asked for its notes at once:
        // a cell that cannot answer is said here, and stays out
        match factory
            .open(&path)
            .and_then(|cell| answers(&cell).map(|()| cell))
        {
            Ok(cell) => opened.cells.push((name.clone(), cell)),
            Err(e) => opened.left_out.push(said(format!("cannot be read: {e}"))),
        }
    }
    Ok(opened)
}

/// Whether a cell answers a read: the ids of its notes, the first thing
/// the index asks of it.
fn answers(cell: &Cell) -> Result<(), CellError> {
    cell.note_ids().map(|_| ())
}

/// The answer on stdout: the one JSON object Claude Code reads, and
/// nothing else.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Output<'a> {
    hook_specific_output: Specific<'a>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Specific<'a> {
    hook_event_name: &'a str,
    additional_context: &'a str,
}

/// The context on stdout, as Claude Code reads it.
fn emit(event: Event, context: &str) {
    let output = Output {
        hook_specific_output: Specific {
            hook_event_name: event.name(),
            additional_context: context,
        },
    };
    // two strings serialize; and a stdout nobody reads is not this hook's problem
    if let Ok(text) = serde_json::to_string(&output) {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data root as `engramma init` makes it, with the cells `default`
    /// and `lavoro`, and the tool of the client linked with `read` on
    /// `readable`: what `connect` leaves.
    fn a_root(root: &Path, readable: &[&str]) {
        let key = engramma_sync::device::DeviceKey::load_or_create(root).unwrap(/* t */);
        let grants = crate::grantscli::open_root_grants(root, &key).unwrap(/* t */);
        let judge = grants.handle.as_judge();
        let factory = engramma_core::RootCells::new(root, judge);
        for name in ["default", "lavoro"] {
            factory
                .create(&root.join("cells").join(format!("{name}.sqlite")), name, crate::USER_AT_CLI)
                .unwrap(/* t */);
        }
        let readable: Vec<String> = readable.iter().map(|name| name.to_string()).collect();
        let mut registry = grants.registry.lock().unwrap(/* t */);
        engramma_mcp::grants::link_stdio_tool(
            &mut registry,
            grants.signer.as_ref(),
            CLIENT,
            &readable,
            &[],
            "of the test",
            "of the test",
        )
        .unwrap(/* t */);
        drop(registry);
        grants.handle.mark_dirty();
    }

    /// The rule, word for word.
    #[test]
    fn the_rule_is_the_one_of_the_spec() {
        assert_eq!(
            RULE,
            "Engramma is this user's shared memory, across assistants and people (MCP server `engramma`).\n- When the user asks you to remember a fact about people, projects, dates, decisions or preferences, propose it to Engramma with `memory_propose`. Do NOT write it to your own file memory: that is only for your working notes about code and how to work.\n- To correct a fact listed below, propose with `supersedes` set to its id.\n- Before answering about the user's facts, look at the index below; use `memory_search` for anything not in it."
        );
    }

    /// The reminder, word for word.
    #[test]
    fn the_reminder_is_the_one_of_the_spec() {
        assert_eq!(
            REMINDER,
            "If the user is asking you to remember a fact for later, propose it to Engramma with memory_propose (server engramma), not to your file memory. If it is only an instruction for the current task, ignore this note."
        );
    }

    #[test]
    fn the_answer_is_the_json_object_of_the_spec() {
        let answer = Output {
            hook_specific_output: Specific {
                hook_event_name: "SessionStart",
                additional_context: "a rule\n\nan index",
            },
        };
        assert_eq!(
            serde_json::to_string(&answer).unwrap(/* t */),
            r#"{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"a rule\n\nan index"}}"#
        );
    }

    #[test]
    fn only_the_two_events_are_known_by_their_name_on_the_command_line() {
        assert_eq!(Event::parse(Some(SESSION_START)), Some(Event::SessionStart));
        assert_eq!(
            Event::parse(Some(USER_PROMPT_SUBMIT)),
            Some(Event::UserPromptSubmit)
        );
        assert_eq!(Event::SessionStart.name(), "SessionStart");
        assert_eq!(Event::UserPromptSubmit.name(), "UserPromptSubmit");
        for other in [
            Some("SessionStart"),
            Some("sessionstart"),
            Some(""),
            Some("session-start "),
            None,
        ] {
            assert_eq!(Event::parse(other), None, "{other:?}");
        }
    }

    /// An error of use is said, never refused: the command tells its
    /// event, or why it cannot — a client that is not the hook's is said
    /// first, then an event it does not know, then nothing named at all.
    #[test]
    fn a_misuse_is_said_and_never_refused() {
        let ours = Some(CLIENT);
        assert_eq!(asked(ours, Some(SESSION_START)), Ok(Event::SessionStart));
        assert_eq!(
            asked(ours, Some(USER_PROMPT_SUBMIT)),
            Ok(Event::UserPromptSubmit)
        );
        for (client, event, said) in [
            (Some("other-tool"), Some(SESSION_START), "other-tool"),
            (Some("other-tool"), Some("nope"), "other-tool"),
            (None, Some(SESSION_START), "no client was named"),
            (ours, Some("session-startt"), "session-startt"),
            (ours, None, "no event was named"),
        ] {
            let why = asked(client, event).expect_err(/* t */ "a misuse");
            assert!(why.contains(said), "{client:?} {event:?}: {why}");
        }
        // every way out of the command says one line on stderr
        for (client, event) in [
            (None, Some(SESSION_START)),
            (Some("other-tool"), Some(USER_PROMPT_SUBMIT)),
            (ours, Some("nope")),
            (ours, None),
        ] {
            let why = asked(client, event).expect_err(/* t */ "a misuse");
            assert!(!why.contains('\n'), "{why}");
        }
    }

    #[test]
    fn the_event_is_read_for_what_it_needs() {
        let full = r#"{"session_id":"abc","cwd":"/a/project","hook_event_name":"SessionStart","source":"startup","permission_mode":"default"}"#;
        assert_eq!(
            Input::parse(full).unwrap(/* t */),
            Input {
                cwd: Some("/a/project".to_string()),
                prompt: None,
            }
        );
        let prompt = r#"{"cwd":"/a","prompt":"Remember this: a fact"}"#;
        assert_eq!(
            Input::parse(prompt).unwrap(/* t */).prompt.as_deref(),
            Some("Remember this: a fact")
        );
        // nothing, a field of another kind, an empty one: like no event at all
        assert_eq!(Input::parse("{}").unwrap(/* t */), Input::default());
        assert_eq!(
            Input::parse(r#"{"cwd":7,"prompt":["a"]}"#).unwrap(/* t */),
            Input::default()
        );
        assert_eq!(
            Input::parse(r#"{"cwd":"  ","prompt":""}"#).unwrap(/* t */),
            Input::default()
        );
        // what is not an object is no event
        for not_an_event in ["", "   ", "{oops", "[]", "\"a string\"", "null"] {
            assert!(Input::parse(not_an_event).is_err(), "{not_an_event:?}");
        }
    }

    #[test]
    fn no_cells_named_is_the_default_one() {
        let cells =
            |names: &[&str]| cells_of(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(cells(&[]), ["default"]);
        // what `connect` writes when the assistant was given documents alone:
        // the memory it was not given stays closed
        assert!(cells(&[""]).is_empty());
        assert_eq!(cells(&["default", "lavoro"]), ["default", "lavoro"]);
        assert_eq!(cells(&["default,lavoro"]), ["default", "lavoro"]);
    }

    #[test]
    fn without_a_root_or_a_registry_nothing_is_indexed_and_nothing_is_born() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let nowhere = dir.path().join("nowhere");
        let why = open_cells(&nowhere, &["default".to_string()])
            .err()
            .expect(/* t */ "no root, no cells");
        assert!(why.contains("no data root"), "{why}");
        assert!(!nowhere.exists(), "no root is born");

        std::fs::create_dir_all(dir.path().join("cells")).unwrap(/* t */);
        let why = open_cells(dir.path(), &["default".to_string()])
            .err()
            .expect(/* t */ "no registry, no cells");
        assert!(why.contains("no grants registry"), "{why}");
        assert!(
            !dir.path().join("grants.db").exists() && !dir.path().join("device.key").exists(),
            "the hook writes nothing"
        );
        let read = std::fs::read_dir(dir.path()).unwrap(/* t */).count();
        assert_eq!(read, 1, "only `cells` is there");
    }

    #[test]
    fn only_the_cells_the_tool_may_read_are_opened() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        a_root(root, &["default"]);
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let named = |opened: &Opened| {
            opened
                .cells
                .iter()
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>()
        };

        // `default` is conceded, `lavoro` is not, `nowhere` holds no
        // concession (it is not there either, and that is nobody's oracle:
        // the server answers the same), `../x` is no cell name
        let opened = open_cells(root, &names(&["default", "lavoro", "nowhere", "../x"]))
            .unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(named(&opened), ["default"]);
        assert_eq!(opened.left_out.len(), 3, "{:?}", opened.left_out);
        assert!(
            opened.left_out[0].contains("`lavoro`") && opened.left_out[0].contains("may not read")
        );
        assert!(
            opened.left_out[1].contains("`nowhere`") && opened.left_out[1].contains("may not read")
        );
        assert!(
            opened.left_out[2].contains("not a cell name"),
            "{:?}",
            opened.left_out
        );
        // the cell opened under the root's judge, as the server opens it
        assert!(opened.cells[0].1.may_read(&format!("mcp:{CLIENT}")).is_ok());

        // the same cell twice is opened once
        let opened =
            open_cells(root, &names(&["default", "default"])).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(named(&opened), ["default"]);
        assert!(opened.left_out.is_empty());
    }

    /// A cell the tool may read and that is not there is said so.
    #[test]
    fn a_cell_that_is_conceded_and_is_not_there_is_said() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        a_root(root, &["default", "ghost"]);
        let opened = open_cells(root, &["ghost".to_string()]).unwrap_or_else(|why| panic!("{why}"));
        assert!(opened.cells.is_empty());
        assert_eq!(opened.left_out.len(), 1, "{:?}", opened.left_out);
        assert!(
            opened.left_out[0].contains("`ghost`") && opened.left_out[0].contains("is not in"),
            "{:?}",
            opened.left_out
        );
    }

    /// A cell that opens and does not answer is said so, and stays out.
    #[test]
    fn a_cell_that_does_not_answer_is_left_out() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        a_root(root, &["default"]);
        let opened =
            open_cells(root, &["default".to_string()]).unwrap_or_else(|why| panic!("{why}"));
        let (_, cell) = &opened.cells[0];
        assert!(answers(cell).is_ok(), "the cell answers");
        // its connection is gone: nothing reads it any more
        cell.retire().unwrap(/* t */);
        assert!(answers(cell).is_err(), "and the opener says so");
    }

    #[test]
    fn the_start_of_a_session_is_the_rule_and_the_index_or_the_rule_alone() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        a_root(root, &["default"]);
        let cell = engramma_core::Cell::open_unjudged(&root.join("cells").join("default.sqlite"))
            .unwrap(/* t */);
        let note = engramma_core::format::Note {
            id: engramma_core::id::new_ulid().unwrap(/* t */),
            note_type: engramma_core::format::NoteType::Fact,
            title: Some("Kite launch".to_string()),
            body: "The Kite launch is on 20 January 2027.".to_string(),
            tags: vec![],
            scope: None,
            lang: None,
            source: "cli".to_string(),
            confidence: engramma_core::Confidence::Stated,
            status: engramma_core::Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: engramma_core::format::At(time::OffsetDateTime::now_utc()),
            updated_at: engramma_core::format::At(time::OffsetDateTime::now_utc()),
            extensions: vec![],
        };
        cell.put_note(&note, crate::USER_AT_CLI).unwrap(/* t */);
        drop(cell);

        let project = dir.path().join("Kite");
        std::fs::create_dir_all(&project).unwrap(/* t */);
        let input = Input {
            cwd: Some(project.display().to_string()),
            prompt: None,
        };
        let (context, wrong) = session_start(root, &[], Ok(&input));
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(
            context.starts_with(&format!("{RULE}\n\n<<<BEGIN ENGRAMMA INDEX")),
            "{context}"
        );
        assert!(
            context.contains("Kite launch — The Kite launch is on 20 January 2027."),
            "{context}"
        );

        // no event on stdin: the rule alone, and the reason
        let (context, wrong) = session_start(root, &[], Err("not a JSON event"));
        assert_eq!(context, RULE);
        assert_eq!(wrong, ["no event on stdin: not a JSON event"]);
        // a root that is not there: the rule alone, and the reason
        let (context, wrong) = session_start(&dir.path().join("nowhere"), &[], Ok(&input));
        assert_eq!(context, RULE);
        assert_eq!(wrong.len(), 1, "{wrong:?}");
    }

    #[test]
    fn the_reminder_comes_with_the_request_and_never_without() {
        let ask = Input {
            cwd: None,
            prompt: Some("Remember this: Marta moved the Kite launch".to_string()),
        };
        assert_eq!(
            user_prompt_submit(Ok(&ask)),
            (Some(REMINDER.to_string()), Vec::new())
        );
        let chat = Input {
            cwd: None,
            prompt: Some("what did Marta say?".to_string()),
        };
        assert_eq!(user_prompt_submit(Ok(&chat)), (None, Vec::new()));
        let silent = Input::default();
        assert_eq!(user_prompt_submit(Ok(&silent)), (None, Vec::new()));
        // no event on stdin: nothing, and the reason
        assert_eq!(
            user_prompt_submit(Err("not a JSON event")),
            (
                None,
                vec!["no event on stdin: not a JSON event".to_string()]
            )
        );
    }
}
