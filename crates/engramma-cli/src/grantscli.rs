// SPDX-License-Identifier: Apache-2.0

//! v0.7.0: `engramma grants` — the management of the concessions from the
//! command line (DESIGN § 8.7). The CLI is a HUMAN surface: it may widen and
//! restrict, as the binding may, with the same rule of `decide()` in
//! `docs/node.md` — the act is the person's, signed by the device the
//! person is at. It never grants `manage` nor `share`: no act does.
//!
//! Here too lives what every surface of the CLI does with a root: open its
//! grants registry (an older root gets it — and its era, the basic
//! concession of «personale libero» — at the first access) and install the
//! judge on the cells it opens.

use std::path::Path;
use std::sync::{Arc, Mutex};

use engramma_core::grants::Judge as _;
use engramma_core::grants::{Act, ActBody, Action, Scope, Set};
use engramma_core::{Cell, GrantRegistry, PolicyHandle, Subject, ToolKey, ToolRow};
use engramma_sync::arrival::DeviceSigner;
use engramma_sync::device::DeviceKey;
use serde_json::{Value, json};

use crate::output::CliError;

/// The grants registry of a root, with its judge and the device that signs.
pub struct RootGrants {
    /// The registry behind its lock.
    pub registry: Arc<Mutex<GrantRegistry>>,
    /// The judge the cells hold.
    pub handle: Arc<PolicyHandle>,
    /// This device, the signer of the acts.
    pub signer: Arc<DeviceSigner>,
}

/// Open the grants registry of a data-root — creating it, and its era (the
/// basic concession of «personale libero») when the root has none — with the
/// judge the cells hold, and the factory that opens the root's cells under
/// it (v0.7.0, tappa 3: every cell the CLI opens goes through it).
///
/// # Errors
/// [`CliError::internal`] when the registry or the judge cannot be built.
pub fn open_root_grants(root: &Path, key: &DeviceKey) -> Result<RootGrants, CliError> {
    let signer = Arc::new(DeviceSigner::new(key));
    let grants =
        engramma_core::RootGrants::open(root, signer.as_ref()).map_err(CliError::from_registry)?;
    Ok(RootGrants {
        registry: grants.registry,
        handle: grants.handle,
        signer,
    })
}

impl RootGrants {
    /// The factory of this root's cells: the cells the CLI opens, under the
    /// root's judge.
    ///
    /// # Errors
    /// [`CliError`] as the open of a cell, when the root's registry cannot
    /// be read.
    pub fn open_cell(&self, root: &Path, path: &Path) -> Result<Cell, CliError> {
        let judge = self.handle.as_judge();
        engramma_core::RootCells::new(root, judge)
            .open(path)
            .map_err(|e| crate::open_cell_error(path, e))
    }
}

impl CliError {
    /// The registry's own refusals are usage errors (the words say what to
    /// change); everything else is internal.
    pub fn from_registry(e: engramma_core::GrantsError) -> Self {
        use engramma_core::GrantsError as E;
        match e {
            E::Refused(w) => CliError::usage(w),
            E::SchemaTooNew { found, supported } => CliError::schema_too_new(format!(
                "the grants registry is newer than this binary (version {found}, \
                 this binary supports up to {supported}): upgrade Engramma first"
            )),
            other => CliError::internal(other.to_string()),
        }
    }
}

// v0.7.0 (tappa 3): the arming of the judge is the factory's
// (`engramma_core::RootCells::open`, reached through `RootGrants::open_cell`)
// — the point per surface that `arm_judge` was is gone, and with it the
// place to forget it.

/// v0.7.0: `oauth approve` is also the linking — the grant becomes a tool
/// with its concessions (`engramma_mcp::grants::link_grant`: `leggi` on the
/// cells, `proponi` with the scope, until the grant's absolute expiry).
/// Back comes the tool.
///
/// # Errors
/// When the registry refuses or cannot be written.
pub fn link_oauth_grant(
    root: &Path,
    grant: &engramma_mcp::oauth::Grant,
) -> Result<ToolKey, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let linked = {
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        engramma_mcp::grants::link_grant(
            grant,
            &mut reg,
            grants.signer.as_ref(),
            "approved from the CLI",
        )
        .map_err(|e| CliError::internal(e.to_string()))?
    };
    grants.handle.mark_dirty();
    Ok(linked.tool)
}

/// v0.7.0: `oauth revoke` takes the concessions away from the tools of the
/// grants that die — one gesture («revoca e ricollegamento»). Back come the
/// tools it touched.
///
/// # Errors
/// When the registry cannot be read or written.
pub fn revoke_oauth_tools(root: &Path, dying: &[String]) -> Result<Vec<String>, CliError> {
    if dying.is_empty() {
        return Ok(Vec::new());
    }
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let touched = {
        let mut reg = grants
            .registry
            .lock()
            .map_err(|_| CliError::internal("grants lock poisoned"))?;
        let tools = reg.tools().map_err(CliError::from_registry)?;
        let mut touched = Vec::new();
        for t in tools {
            let dies = t
                .oauth_grant
                .as_deref()
                .is_some_and(|g| dying.iter().any(|d| d == g));
            if !dies {
                continue;
            }
            reg.append(
                ActBody::Revoca {
                    subject: t.id.clone(),
                    cell: None,
                    grant: None,
                    note: "revoked with its OAuth grant".to_string(),
                },
                grants.signer.as_ref(),
            )
            .map_err(CliError::from_registry)?;
            touched.push(t.id);
        }
        touched
    };
    grants.handle.mark_dirty();
    Ok(touched)
}

/// The English names of the actions, as the CLI speaks them (the acts
/// and the DESIGN keep the user's words: `leggi`, `proponi`, …).
pub fn action_of_word(word: &str) -> Result<Action, CliError> {
    Action::parse(word.trim()).ok_or_else(|| {
        CliError::usage(format!(
            "`{}` is not an action: read, propose, write, delete, share, manage, add, update, importpdf, importdocs, readonce, trash, createcell",
            word.trim()
        ))
    })
}

pub fn word_of_action(a: Action) -> &'static str {
    a.english()
}

fn actions_of_words(words: &[String]) -> Result<Vec<Action>, CliError> {
    let mut out = Vec::new();
    for w in words
        .iter()
        .flat_map(|w| w.split(','))
        .filter(|w| !w.trim().is_empty())
    {
        let a = action_of_word(w)?;
        if a == Action::Gestisci || a == Action::Condividi {
            return Err(CliError::usage(format!(
                "`{}` is the owner's alone: no act gives it to an agent",
                word_of_action(a)
            )));
        }
        if !out.contains(&a) {
            out.push(a);
        }
    }
    if out.is_empty() {
        return Err(CliError::usage(
            "at least one action: read, propose, write, delete",
        ));
    }
    out.sort();
    Ok(out)
}

/// The milliseconds of now, as the registry reads a set — the one clock
/// of this module and of the API's grants.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `--until`, and the `until` of a restriction over the API:
/// `YYYY-MM-DD` (the end of that day, UTC), `+30d`, `+12h`, `never` —
/// `None` for `never`, and for nothing.
pub(crate) fn parse_until(s: &str) -> Result<Option<u64>, CliError> {
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("never") {
        return Ok(None);
    }
    let now = now_ms();
    if let Some(rel) = s.strip_prefix('+') {
        let (n, unit) = rel.split_at(rel.len().saturating_sub(1));
        let n: u64 = n
            .trim()
            .parse()
            .map_err(|_| CliError::usage(format!("`{s}` is not a duration (`+30d`, `+12h`)")))?;
        let ms = match unit {
            "d" | "D" => n.checked_mul(86_400_000),
            "h" | "H" => n.checked_mul(3_600_000),
            _ => None,
        }
        .ok_or_else(|| CliError::usage(format!("`{s}` is not a duration (`+30d`, `+12h`)")))?;
        return Ok(Some(now.saturating_add(ms)));
    }
    let date = time::Date::parse(s, &time::format_description::well_known::Iso8601::DATE).map_err(
        |_| {
            CliError::usage(format!(
                "`{s}` is not a date (YYYY-MM-DD), a duration (+30d) or never"
            ))
        },
    )?;
    let end =
        u64::try_from(date.midnight().as_utc().unix_timestamp()).unwrap_or(0) * 1000 + 86_400_000;
    Ok(Some(end))
}

/// The subject the person named: a tool by id or by the label it was linked
/// under, a host actor by its label, or every host actor.
fn subject_of(args: &SubjectArgs, set: &Set) -> Result<Subject, CliError> {
    let named = [
        args.tool.as_ref().map(|_| "tool"),
        args.host.as_ref().map(|_| "host"),
        args.all_hosts.then_some("all-hosts"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    if named.len() != 1 {
        return Err(CliError::usage(
            "name ONE subject: `--tool <label|tool:id>`, `--host <label>` or `--all-hosts`",
        ));
    }
    if let Some(t) = &args.tool {
        if let Some(id) = t.strip_prefix("tool:") {
            if !engramma_core::grants::is_tool_id(t) {
                return Err(CliError::usage(format!(
                    "`{t}` is not a tool id (`tool:<64 hex digits>`)"
                )));
            }
            return Ok(Subject::Tool(id.to_string()));
        }
        let actor = format!("mcp:{}", t.trim());
        return match set.tool_of(&actor, set.last_ms.unwrap_or(u64::MAX)) {
            Some(b) => Ok(Subject::Tool(
                b.tool.strip_prefix("tool:").unwrap_or_default().to_string(),
            )),
            None => Err(CliError::not_found(format!(
                "no tool is linked under the label `{}` (see `engramma grants tools`)",
                t.trim()
            ))),
        };
    }
    if args.all_hosts {
        return Ok(Subject::HostAll);
    }
    let label = args.host.as_deref().unwrap_or_default().trim();
    if !engramma_core::grants::is_host_label(label) {
        return Err(CliError::usage(format!(
            "`{label}` is not a host actor's label (a tool is `--tool`, a person needs no concession)"
        )));
    }
    Ok(Subject::Host(label.to_string()))
}

/// The three ways of naming a subject.
#[derive(clap::Args, Default)]
pub struct SubjectArgs {
    /// A tool, by the label it was linked under or by its id
    #[arg(long, conflicts_with_all = ["host", "all_hosts"], global = true)]
    pub tool: Option<String>,
    /// A host actor, by its label (`homun:bot-7`)
    #[arg(long, conflicts_with = "all_hosts")]
    pub host: Option<String>,
    /// Every host actor: the basic concession
    #[arg(long, global = true)]
    pub all_hosts: bool,
}

fn cell_ok(cell: Option<&String>) -> Result<Option<String>, CliError> {
    cell.map(|c| {
        if engramma_core::grants::is_cell_name(c) {
            Ok(c.clone())
        } else {
            Err(CliError::usage(format!("`{c}` is not a cell name")))
        }
    })
    .transpose()
}

/// A JSON string as a person reads it (serde's `Display` quotes it).
fn plain(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn iso(ms: u64) -> String {
    engramma_core::grants::iso(ms)
}

fn subject_json(s: &Subject, set: &Set) -> (String, Option<String>) {
    match s {
        Subject::Tool(id) => {
            let actor = set
                .bindings
                .iter()
                .rev()
                .find(|b| b.tool.strip_prefix("tool:") == Some(id.as_str()))
                .map(|b| b.actor.clone());
            (format!("tool:{id}"), actor)
        }
        Subject::HostAll => ("host:*".to_string(), None),
        Subject::Host(label) => (label.clone(), None),
    }
}

/// v0.7.1: one concession as `grants list --json` prints it, and as the
/// app reads it (`GET /api/v1/grants`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct GrantOut {
    /// The concession's id: a ULID.
    pub id: String,
    /// Who holds it, as the registry writes a subject: `tool:<id>`,
    /// `host:*`, or the label of a host actor.
    pub subject: String,
    /// The actor the tool signs with (`mcp:<label>`), for a tool's
    /// concession whose tool is bound; `null` otherwise.
    pub actor: Option<String>,
    /// The cell it is on; `null` for every cell.
    pub cell: Option<String>,
    /// The actions in force now, as the CLI names them (`read`, `propose`,
    /// `write`, `delete`); empty when none is.
    pub actions: Vec<String>,
    /// Whether a tract is in force now.
    pub in_force: bool,
    /// The tracts the restrictions cut it into, from the first: none when
    /// the concession was ended before it began.
    pub tracts: Vec<TractOut>,
    /// The request it answers, when it does.
    pub answers: Option<String>,
    /// The note of its `concedi`.
    pub note: String,
}

/// v0.7.1: one tract of a concession — in force from `from` until
/// `until`, with its actions, on its cells.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct TractOut {
    /// From when: RFC 3339, at the millisecond.
    pub from: String,
    /// Until when; `null` for ever.
    pub until: Option<String>,
    /// The actions of the tract, as the CLI names them.
    pub actions: Vec<String>,
    /// The cells it covers.
    pub cells: TractCells,
}

/// The word of the list for every cell.
const EVERY_CELL: &str = "*";

// v0.7.1: the cells a tract covers, as the list prints them: `*` for
// every cell; a cell's name for one; `{ "except": [...] }` for every cell
// but these. Two shapes on the wire, so an untagged enum — and under
// `untagged` serde prints a unit variant as `null`, where the document
// types it an object: `Named` carries a word instead. The word of the
// list for every cell and a cell's name are one variant, so the document
// says `string` once: a `oneOf` is «exactly one», and two branches of
// `string` would refuse every string.
/// The cells a tract covers: `*` for every cell, a cell's name for one,
/// or every cell but these (`{ "except": [...] }`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(untagged)]
pub(crate) enum TractCells {
    /// One cell by its name — or every cell, by the word of the list (`*`).
    #[schema(example = "*")]
    Named(String),
    /// Every cell but these.
    AllExcept {
        /// The cells it does not cover.
        except: Vec<String>,
    },
}

/// v0.7.1: how a request was closed — `granted`, by a concession that
/// answers it; `denied`, by a refusal. Nothing while it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ClosedOut {
    /// A concession answers it.
    Granted,
    /// A refusal closed it.
    Denied,
}

/// v0.7.1: one request as `grants queue --json` prints it, and as the app
/// reads it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct AskOut {
    /// The request's id: a ULID.
    pub id: String,
    /// Who asks, as the registry writes a subject.
    pub subject: String,
    /// The cell it is on.
    pub cell: String,
    /// What it asks, as the CLI names the actions.
    pub actions: Vec<String>,
    /// Until when it asks it; `null` for ever.
    pub until: Option<String>,
    /// Why.
    pub note: String,
    /// When it was asked: RFC 3339, at the millisecond.
    pub at: String,
    /// How it was closed; `null` while it waits.
    pub closed: Option<ClosedOut>,
}

/// v0.7.1: one tool linked to the root as `grants tools --json` prints it,
/// and as the app reads it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct ToolOut {
    /// The tool's id: `tool:<hex>`.
    pub id: String,
    /// The label it was linked under.
    pub label: String,
    /// The actor it signs with (`mcp:<label>`), when it is bound;
    /// `null` otherwise.
    pub actor: Option<String>,
    /// How it was linked: `manual`, `oauth`, `stdio`.
    pub source: String,
    /// The OAuth client it was approved for, when it was.
    pub client: Option<String>,
    /// The OAuth grant it came from, when it did.
    pub oauth_grant: Option<String>,
}

/// v0.7.1: the actions in the words of the user.
fn words_of(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .map(|a| word_of_action(*a).to_string())
        .collect()
}

// Keep the signed tracts intact while reporting remaining local actions.
// Missing or unreadable local state cannot establish an unused grant.
fn exhausted(root: &Path, g: &engramma_core::grants::Grant, now: u64) -> Option<Action> {
    let a = g.single_action(now)?;
    let name = g.cell.as_ref()?;
    let path = root.join("cells").join(format!("{name}.sqlite"));
    (!matches!(
        engramma_core::Cell::open_as_is(&path).and_then(|db| db.spent(g.use_id())),
        Ok(false)
    ))
    .then_some(a)
}

/// v0.7.1: a concession as a row of the view — what `grants list --json`
/// writes and what the app reads.
fn grant_row(g: &engramma_core::grants::Grant, set: &Set, now: u64) -> GrantOut {
    let (subject, actor) = subject_json(&g.subject, set);
    GrantOut {
        id: g.id.clone(),
        subject,
        actor,
        cell: g.cell.clone(),
        actions: words_of(g.actions_at(now, g.cell.as_deref()).unwrap_or_default()),
        in_force: g.is_in_force_at(now, g.cell.as_deref()),
        tracts: g
            .segments
            .iter()
            .map(|s| TractOut {
                from: iso(s.start),
                until: s.end.map(iso),
                actions: words_of(&s.actions),
                cells: match &s.scope {
                    Scope::All => TractCells::Named(EVERY_CELL.into()),
                    Scope::AllExcept(except) => TractCells::AllExcept {
                        except: except.iter().cloned().collect(),
                    },
                    Scope::Only(c) => TractCells::Named(c.clone()),
                },
            })
            .collect(),
        answers: g.answers.clone(),
        note: g.note.clone(),
    }
}

/// v0.7.1: a request as a row of the queue — what `grants queue --json`
/// writes, and what the app reads.
fn ask_row(q: &engramma_core::grants::Ask, set: &Set) -> AskOut {
    let (subject, _) = subject_json(&q.subject, set);
    AskOut {
        id: q.id.clone(),
        subject,
        cell: q.cell.clone(),
        actions: words_of(&q.actions),
        until: q.until_ms.map(iso),
        note: q.note.clone(),
        at: iso(q.at_ms),
        closed: q.closed.map(|granted| {
            if granted {
                ClosedOut::Granted
            } else {
                ClosedOut::Denied
            }
        }),
    }
}

/// v0.7.1: a tool as a row of the list — what `grants tools --json`
/// writes, and what the app reads.
fn tool_row(t: &ToolRow, set: &Set) -> ToolOut {
    ToolOut {
        id: t.id.clone(),
        label: t.label.clone(),
        actor: set
            .bindings
            .iter()
            .rev()
            .find(|b| b.tool == t.id)
            .map(|b| b.actor.clone()),
        source: t.source.clone(),
        client: t.client.clone(),
        oauth_grant: t.oauth_grant.clone(),
    }
}

/// `engramma grants …`
///
/// # Errors
/// [`CliError`] for every refusal; `NOT_GRANTED` has its own exit code.
pub fn grants_run(cli: &crate::Cli, action: &crate::GrantsAction) -> Result<(), CliError> {
    use crate::GrantsAction as A;
    let root = crate::root(cli);
    let key = DeviceKey::load_or_create(&root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(&root, &key)?;
    let set = set_of(&grants)?;
    let now = now_ms();
    let json_out = cli.json;
    match action {
        A::Profile(plan) => plan.run(&root, &grants, json_out),
        A::List { on, subject } => {
            let cell = cell_ok(on.as_ref())?;
            let named = subject.tool.is_some() || subject.host.is_some() || subject.all_hosts;
            let subject = if named {
                Some(subject_of(subject, &set)?)
            } else {
                None
            };
            // v0.7.1: the view is the app's too (`GET /api/v1/grants`):
            // the filters of the CLI act on its rows
            let view = grants_view(&root, now)?;
            let rows: Vec<GrantOut> = view
                .grants
                .into_iter()
                .filter(|r| {
                    cell.as_ref()
                        .is_none_or(|c| r.cell.as_deref().is_none_or(|gc| gc == c))
                })
                .filter(|r| subject.as_ref().is_none_or(|s| r.subject == s.wire()))
                .collect();
            if json_out {
                crate::print_json(&json!({
                    "preset": view.preset,
                    "grants": rows,
                    "queue": view.queue,
                }));
            } else {
                println!(
                    "preset: {}",
                    if set.is_libero_at(now) {
                        "libero (host actors hold the basic concession)"
                    } else {
                        "gestisci i permessi (nothing implicit)"
                    }
                );
                if rows.is_empty() {
                    println!("no concessions");
                }
                for r in &rows {
                    // no end on the line: the row carries none (its tracts
                    // do), and the line never said it
                    println!(
                        "{} {} {} on {} [{}]{}",
                        if r.in_force { "*" } else { "-" },
                        r.id,
                        r.subject,
                        r.cell.as_deref().unwrap_or("*"),
                        r.actions.join(","),
                        if r.in_force { "" } else { " (not in force)" },
                    );
                }
                let open = &view.queue;
                if !open.is_empty() {
                    println!("open requests:");
                    for q in open {
                        println!(
                            "  {} {} wants {} on {}",
                            q.id,
                            q.subject,
                            q.actions.join(","),
                            q.cell
                        );
                    }
                }
            }
            Ok(())
        }
        A::Tools => {
            // v0.7.1: the same reading the app's `GET /api/v1/grants` answers
            let rows = grants_view(&root, now)?.tools;
            if json_out {
                crate::print_json(&json!({ "tools": rows }));
            } else if rows.is_empty() {
                println!("no tools linked");
            } else {
                for t in &rows {
                    println!(
                        "{} {} {} ({})",
                        t.id,
                        t.label,
                        t.actor.as_deref().unwrap_or("-"),
                        t.source
                    );
                }
            }
            Ok(())
        }
        A::Tool {
            action: crate::GrantsToolAction::Add { label },
        } => {
            let label = label.trim();
            let key = grants
                .registry
                .lock()
                .map_err(|_| CliError::internal("grants lock poisoned"))?
                .link_tool(label, "manual", None, None, grants.signer.as_ref())
                .map_err(CliError::from_registry)?;
            grants.handle.mark_dirty();
            if json_out {
                crate::print_json(&json!({ "id": key.id, "actor": key.actor, "label": key.label }));
            } else {
                println!("linked {} as {} ({})", key.label, key.actor, key.id);
            }
            Ok(())
        }
        A::Concede {
            subject,
            on,
            actions,
            until,
            note,
        } => {
            let subject = subject_of(subject, &set)?;
            let cell = cell_ok(on.as_ref())?;
            let actions = actions_of_words(actions)?;
            let until_ms = parse_until(until.as_deref().unwrap_or("never"))?;
            let act = append(
                &grants,
                ActBody::Concedi {
                    subject: subject.wire(),
                    cell,
                    actions,
                    until_ms,
                    seen: vec![],
                    answers: None,
                    note: note.clone().unwrap_or_default(),
                },
            )?;
            report_act(&act, &set, json_out, "granted")
        }
        A::Restrict {
            grant,
            actions,
            until,
            note,
        } => {
            // v0.7.1: the act is the app's too (`POST /grants/{id}/restrict`)
            let value = restrict(&root, grant, actions, until.as_deref(), note.as_deref())?;
            report(&value, json_out)
        }
        A::Revoke {
            target,
            on,
            note,
            subject,
        } => {
            let cell = cell_ok(on.as_ref())?;
            // a concession by its id, or everything a subject holds (on a cell)
            let id = target.as_deref().map(str::trim).filter(|id| {
                ulid::Ulid::from_string(id).is_ok() && set.grants.iter().any(|g| g.id == *id)
            });
            // v0.7.1: by its id the act is the app's too (`POST /grants/{id}/revoke`)
            if let Some(id) = id {
                let value = revoke(&root, id, note.as_deref())?;
                return report(&value, json_out);
            }
            if let Some(unknown) = target.as_deref()
                && ulid::Ulid::from_string(unknown.trim()).is_ok()
            {
                // a well-formed id that is not in the set: not found
                return Err(CliError::not_found(format!(
                    "no concession `{}` in this root (see `engramma grants list`)",
                    unknown.trim()
                )));
            }
            let subject = subject_of(subject, &set)?;
            let act = append(
                &grants,
                ActBody::Revoca {
                    subject: subject.wire(),
                    cell,
                    grant: None,
                    note: note.clone().unwrap_or_default(),
                },
            )?;
            report_act(&act, &set, json_out, "revoked")
        }
        A::Request {
            subject,
            on,
            actions,
            until,
            note,
        } => {
            let subject = subject_of(subject, &set)?;
            let cell =
                cell_ok(Some(on))?.ok_or_else(|| CliError::usage("a request names one cell"))?;
            let actions = actions_of_words(actions)?;
            let until_ms = parse_until(until.as_deref().unwrap_or("never"))?;
            let act = append(
                &grants,
                ActBody::Richiedi {
                    subject: subject.wire(),
                    cell,
                    actions,
                    until_ms,
                    note: note.clone().unwrap_or_default(),
                },
            )?;
            report_act(&act, &set, json_out, "requested")
        }
        A::Queue => {
            let rows: Vec<AskOut> = set
                .asks
                .iter()
                .filter(|q| q.closed.is_none())
                .map(|q| ask_row(q, &set))
                .collect();
            if json_out {
                crate::print_json(&json!({ "queue": rows }));
            } else if rows.is_empty() {
                println!("no open requests");
            } else {
                for q in rows {
                    let note = if q.note.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", q.note)
                    };
                    println!(
                        "{} {} wants {} on {}{}",
                        q.id,
                        q.subject,
                        q.actions.join(","),
                        q.cell,
                        note
                    );
                }
            }
            Ok(())
        }
        A::Deny { request, note } => {
            // v0.7.1: the act is the app's too (`POST /asks/{id}/deny`)
            let value = deny_ask(&root, request, note.as_deref())?;
            report(&value, json_out)
        }
        A::Answer {
            request,
            until,
            note,
        } => {
            // v0.7.1: the act is the app's too (`POST /asks/{id}/approve`)
            let value = approve_ask(&root, request, until.as_deref(), note.as_deref())?;
            report(&value, json_out)
        }
        A::Explain {
            actor,
            cell,
            actions,
        } => {
            let actions = if actions.is_empty() {
                Action::ALL.to_vec()
            } else {
                actions
                    .iter()
                    .map(|w| action_of_word(w))
                    .collect::<Result<Vec<_>, _>>()?
            };
            let policy = grants.handle.current().map_err(CliError::from_registry)?;
            let now = grants.handle.now_ms();
            // v0.7.0 (the fine fase): `user:x` looks like a person and is
            // not one — the judge answers for an agent, and the answer says
            // so. A write with that label is refused as a usage error with
            // the three forms; here nothing is written, and the person
            // reads why every row is an agent's
            let said = looks_like_a_person(actor).then(|| {
                format!(
                    "`{actor}` is not of the human class (the forms are `user`, \
                     `<something>:user`, `user@<something>`): it is an agent"
                )
            });
            let mut rows = Vec::new();
            let active = policy
                .set()
                .subject_of(actor, now)
                .map(|who| policy.set().in_force_at(&who, Some(cell), now))
                .unwrap_or_default();
            for a in actions {
                if active.iter().any(|g| g.single_action(now) == Some(a))
                    && !active.iter().any(|g| {
                        g.actions_at(now, Some(cell))
                            .is_some_and(|aa| aa.contains(&a))
                            && exhausted(&root, g, now) != Some(a)
                    })
                {
                    rows.push(json!({"action":a.english(),"allowed":false,"words":"single use spent or unavailable"}));
                    continue;
                }
                match policy.judge_with_words(actor, cell, a, now) {
                    Ok(v) => rows.push(json!({
                        "action": word_of_action(a),
                        "allowed": v.permits(),
                        "words": match &v {
                            engramma_core::Verdict::Refused { words, has_proponi } => {
                                let mut w = words.clone();
                                if *has_proponi { w.push_str(" (you hold `proponi` on the cell: use `propose`)"); }
                                w
                            }
                            _ => String::new(),
                        },
                    })),
                    Err(e) => return Err(CliError::internal(e.to_string())),
                }
            }
            if json_out {
                crate::print_json(&json!({
                    "actor": actor,
                    "cell": cell,
                    "at": iso(now),
                    "answers": rows,
                    "note": said,
                }));
            } else {
                if let Some(line) = &said {
                    println!("{line}");
                }
                for r in rows {
                    println!(
                        "{} {}",
                        if r["allowed"].as_bool().unwrap_or(false) {
                            "allow"
                        } else {
                            "deny"
                        },
                        plain(&r["action"])
                    );
                }
            }
            Ok(())
        }
    }
}

fn append(grants: &RootGrants, body: ActBody) -> Result<Act, CliError> {
    let act = grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))?
        .append(body, grants.signer.as_ref())
        .map_err(CliError::from_registry)?;
    grants.handle.mark_dirty();
    Ok(act)
}

// ---------------------------------------------------------------------------
// v0.7.1: what does the work, for the CLI and for the app alike
// ---------------------------------------------------------------------------

/// The registry of a root behind its lock: a lock a thread died holding
/// is an internal error.
fn locked(grants: &RootGrants) -> Result<std::sync::MutexGuard<'_, GrantRegistry>, CliError> {
    grants
        .registry
        .lock()
        .map_err(|_| CliError::internal("grants lock poisoned"))
}

/// The set of the registry, read under its lock and let go at once — no
/// lock is held while an act is written.
fn set_of(grants: &RootGrants) -> Result<Set, CliError> {
    locked(grants)?.set().map_err(CliError::from_registry)
}

/// The grants of a root as a look shows them — `grants list --json` and
/// `GET /api/v1/grants`: the typed rows of today, in one place for the
/// two — and the schema of that answer in the OpenAPI document (v0.7.1).
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct GrantsView {
    /// `libero` or `gestisci`: the preset the set is in.
    pub preset: &'static str,
    /// The concessions, by id — each as `grants list --json` writes it.
    pub grants: Vec<GrantOut>,
    /// The open requests, each as `grants queue --json` writes it.
    pub queue: Vec<AskOut>,
    /// The tools linked to the root, each as `grants tools --json` writes it.
    pub tools: Vec<ToolOut>,
    /// Person-only local inspection. Never included in CLI output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<crate::connect::access::Inspection>,
}

/// v0.7.1: the view of the grants of a root at `now` (ms) — the reading
/// of `grants list`, of `grants tools` and of the app's grants page.
///
/// # Errors
///
/// As [`open_root_grants`], and when the registry cannot be read.
pub(crate) fn grants_view(root: &Path, now: u64) -> Result<GrantsView, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let (set, tools) = {
        let registry = locked(&grants)?;
        (
            registry.set().map_err(CliError::from_registry)?,
            registry.tools().map_err(CliError::from_registry)?,
        )
    };
    let preset = if set.is_libero_at(now) {
        "libero"
    } else {
        "gestisci"
    };
    let mut rows: Vec<GrantOut> = set
        .grants
        .iter()
        .map(|g| {
            let mut row = grant_row(g, &set, now);
            if let Some(a) = exhausted(root, g, now) {
                row.actions.retain(|s| s != a.english());
                row.in_force = !row.actions.is_empty();
            }
            row
        })
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(GrantsView {
        preset,
        grants: rows,
        queue: set
            .asks
            .iter()
            .filter(|q| q.closed.is_none())
            .map(|q| ask_row(q, &set))
            .collect(),
        tools: tools.iter().map(|t| tool_row(t, &set)).collect(),
        access: None,
    })
}

/// v0.7.1: an act as JSON — its own facts, as `--json` prints them and as
/// the API answers them: `{ id, kind, subject, cell, actions, until_ms,
/// at, by }`. The subject is read off `set` (the actor a tool is bound
/// to), as the list reads it.
pub(crate) fn act_json(act: &Act, set: &Set) -> Value {
    let subject = act.body.subject().map(|s| {
        subject_json(
            &Subject::parse(s).unwrap_or(Subject::Host(s.to_string())),
            set,
        )
        .0
    });
    json!({
        "id": act.id,
        "kind": act.body.kind().as_str(),
        "subject": subject,
        "cell": act.body.cell(),
        "actions": match &act.body {
            ActBody::Concedi { actions, .. } | ActBody::Restringi { actions, .. } | ActBody::Richiedi { actions, .. } => {
                actions.iter().map(|a| word_of_action(*a)).collect::<Vec<_>>()
            }
            _ => Vec::new(),
        },
        "until_ms": match &act.body {
            ActBody::Concedi { until_ms, .. } | ActBody::Restringi { until_ms, .. } | ActBody::Richiedi { until_ms, .. } => *until_ms,
            _ => None,
        },
        "at": iso(act.ms()),
        "by": act.by,
    })
}

/// The act with the word of what was done leading — the object the CLI
/// prints with `--json`, and the API's answer to a write.
fn done(act: &Act, set: &Set, what: &str) -> Value {
    let facts = act_json(act, set);
    let Value::Object(facts) = facts else {
        return facts;
    };
    let mut out = serde_json::Map::new();
    out.insert("done".into(), json!(what));
    out.extend(facts);
    Value::Object(out)
}

/// What the CLI says of an act that was written: with `--json` the act
/// whole, else one line.
fn report(value: &Value, json_out: bool) -> Result<(), CliError> {
    if json_out {
        crate::print_json(value);
    } else {
        println!(
            "{}: act {} ({}) at {}",
            plain(&value["done"]),
            plain(&value["id"]),
            plain(&value["kind"]),
            plain(&value["at"])
        );
    }
    Ok(())
}

/// v0.7.1: narrow a concession by its id, as `grants restrict` does and as
/// the app asks: `actions` empty moves the expiry alone; `until` is the
/// CLI's word for it (`YYYY-MM-DD`, `+30d`, `+12h`, `never`). Never wider:
/// what the concession does not hold is refused, before anything is
/// written. Back comes the act as JSON, `done: "restricted"`.
///
/// # Errors
///
/// [`CliError`]: the concession is not there (3), a word is not an action
/// or a date (2), the registry refuses or cannot be written.
pub(crate) fn restrict(
    root: &Path,
    grant: &str,
    actions: &[String],
    until: Option<&str>,
    note: Option<&str>,
) -> Result<Value, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let set = set_of(&grants)?;
    let g = find_grant(&set, grant)?;
    let actions = if actions.is_empty() {
        vec![]
    } else {
        actions_of_words(actions)?
    };
    let until_ms = parse_until(until.unwrap_or("never"))?;
    let act = append(
        &grants,
        ActBody::Restringi {
            subject: g.subject.wire(),
            cell: g.cell.clone(),
            grant: Some(g.id.clone()),
            actions,
            until_ms,
            note: note.unwrap_or_default().to_string(),
        },
    )?;
    Ok(done(&act, &set, "restricted"))
}

/// v0.7.1: end a concession by its id — the by-id way of `grants revoke`,
/// and the app's. Back comes the act as JSON, `done: "revoked"`.
///
/// # Errors
///
/// [`CliError`]: the concession is not there (3); the registry refuses or
/// cannot be written.
pub(crate) fn revoke(root: &Path, grant: &str, note: Option<&str>) -> Result<Value, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let set = set_of(&grants)?;
    let g = find_grant(&set, grant)?;
    let act = append(
        &grants,
        ActBody::Revoca {
            subject: g.subject.wire(),
            cell: g.cell.clone(),
            grant: Some(g.id.clone()),
            note: note.unwrap_or_default().to_string(),
        },
    )?;
    Ok(done(&act, &set, "revoked"))
}

/// v0.7.1: grant what a request asked, as `grants answer` does — the
/// request closes. `until` left out is the request's own end: exactly
/// what was asked. A request already closed is refused. Back comes the
/// act as JSON, `done: "granted"`.
///
/// # Errors
///
/// [`CliError`]: the request is not there (3) or is closed (2); a date
/// that is not one (2); the registry refuses or cannot be written.
pub(crate) fn approve_ask(
    root: &Path,
    ask: &str,
    until: Option<&str>,
    note: Option<&str>,
) -> Result<Value, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let set = set_of(&grants)?;
    let q = find_ask(&set, ask)?;
    if q.closed.is_some() {
        return Err(CliError::usage(format!(
            "the request {} is already closed",
            q.id
        )));
    }
    let until_ms = match parse_until(until.unwrap_or("never"))? {
        Some(u) => Some(u),
        None => q.until_ms,
    };
    let act = append(
        &grants,
        ActBody::Concedi {
            subject: q.subject.wire(),
            cell: Some(q.cell.clone()),
            actions: q.actions.clone(),
            until_ms,
            seen: vec![],
            answers: Some(q.id.clone()),
            note: note.unwrap_or_default().to_string(),
        },
    )?;
    Ok(done(&act, &set, "granted"))
}

/// v0.7.1: say no to a request, as `grants deny` does — the queue closes
/// it. Back comes the act as JSON, `done: "denied"`.
///
/// # Errors
///
/// [`CliError`]: the request is not there (3); the registry refuses or
/// cannot be written.
pub(crate) fn deny_ask(root: &Path, ask: &str, note: Option<&str>) -> Result<Value, CliError> {
    let key = DeviceKey::load_or_create(root).map_err(|e| CliError::internal(e.to_string()))?;
    let grants = open_root_grants(root, &key)?;
    let set = set_of(&grants)?;
    let q = find_ask(&set, ask)?;
    let act = append(
        &grants,
        ActBody::Nega {
            grant: q.id.clone(),
            note: note.unwrap_or_default().to_string(),
        },
    )?;
    Ok(done(&act, &set, "denied"))
}

/// v0.7.0: a label that starts with `user:` and is not a person — the
/// gate of the surfaces refuses it with the three forms of the human class
/// (`user`, `<something>:user`, `user@<something>`); to the judge it is an
/// agent like any other, and `explain` says so instead of answering in
/// silence.
fn looks_like_a_person(actor: &str) -> bool {
    actor.starts_with("user:")
        && engramma_core::cell::conflicts::classify_actor(actor)
            == engramma_core::cell::conflicts::ActorClass::Agent
}

fn find_grant(set: &Set, id: &str) -> Result<engramma_core::grants::Grant, CliError> {
    set.grants
        .iter()
        .find(|g| g.id == id.trim())
        .cloned()
        .ok_or_else(|| {
            CliError::not_found(format!(
                "no concession `{}` in this root (see `engramma grants list`)",
                id.trim()
            ))
        })
}

fn find_ask(set: &Set, id: &str) -> Result<engramma_core::grants::Ask, CliError> {
    set.asks
        .iter()
        .find(|q| q.id == id.trim())
        .cloned()
        .ok_or_else(|| {
            CliError::not_found(format!(
                "no request `{}` in this root (see `engramma grants queue`)",
                id.trim()
            ))
        })
}

fn report_act(act: &Act, set: &Set, json_out: bool, what: &str) -> Result<(), CliError> {
    report(&done(act, set, what), json_out)
}

/// v0.7.0 (DESIGN § 8.7): the cells the CLI opens are judged from then on.
/// The CLI writes as `user@cli` — the owner, who holds everything — so no
/// command of the CLI can meet `NOT_GRANTED` on its own road, and a CLI
/// that forgot `set_judge` in `arm_judge` stayed green on the whole suite.
/// The proof asks the arming directly, on the CLI's own road
/// (`open_cell_armed`): the hand of an agent that holds nothing is refused
/// on a cell the CLI opened.
#[cfg(test)]
mod tests {
    use super::*;
    use engramma_core::CellError;
    use engramma_core::format::{At, Note, NoteType};
    use engramma_core::{Confidence, Status};
    use time::OffsetDateTime;

    fn note(body: &str) -> Note {
        let now = At(OffsetDateTime::now_utc());
        Note {
            id: engramma_core::id::new_ulid().expect(/* t */ "an id"),
            note_type: NoteType::Fact,
            title: None,
            body: body.to_string(),
            tags: vec![],
            scope: None,
            lang: None,
            source: "test".into(),
            confidence: Confidence::Stated,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now,
            updated_at: now,
            extensions: vec![],
        }
    }

    // ---- v0.7.1: the typed rows of the grants view ----

    /// What `print_json` writes: the value, pretty, and the line's end.
    fn printed(value: &impl serde::Serialize) -> String {
        format!("{}\n", serde_json::to_string_pretty(value).unwrap(/* t */))
    }

    /// The concession as `grants list --json` wrote it the day before the
    /// rows were typed — its `json!`, verbatim: the oracle of `grant_row`.
    fn grant_json_before(g: &engramma_core::grants::Grant, set: &Set, now: u64) -> Value {
        let (subject, actor) = subject_json(&g.subject, set);
        json!({
            "id": g.id,
            "subject": subject,
            "actor": actor,
            "cell": g.cell,
            "actions": g.actions_at(now, g.cell.as_deref()).map(|a| a.iter().map(|x| word_of_action(*x)).collect::<Vec<_>>()).unwrap_or_default(),
            "in_force": g.is_in_force_at(now, g.cell.as_deref()),
            "tracts": g.segments.iter().map(|s| json!({
                "from": iso(s.start),
                "until": s.end.map(iso),
                "actions": s.actions.iter().map(|a| word_of_action(*a)).collect::<Vec<_>>(),
                "cells": match &s.scope {
                    Scope::All => json!("*"),
                    Scope::AllExcept(except) => json!({ "except": except }),
                    Scope::Only(c) => json!(c),
                },
            })).collect::<Vec<_>>(),
            "answers": g.answers,
            "note": g.note,
        })
    }

    /// The request as `grants queue --json` wrote it — its `json!`, verbatim.
    fn ask_json_before(q: &engramma_core::grants::Ask, set: &Set) -> Value {
        let (subject, _) = subject_json(&q.subject, set);
        json!({
            "id": q.id,
            "subject": subject,
            "cell": q.cell,
            "actions": q.actions.iter().map(|a| word_of_action(*a)).collect::<Vec<_>>(),
            "until": q.until_ms.map(iso),
            "note": q.note,
            "at": iso(q.at_ms),
            "closed": match q.closed {
                None => Value::Null,
                Some(true) => json!("granted"),
                Some(false) => json!("denied"),
            },
        })
    }

    /// The tool as `grants tools --json` wrote it — its `json!`, verbatim.
    fn tool_json_before(t: &ToolRow, set: &Set) -> Value {
        json!({
            "id": t.id,
            "label": t.label,
            "actor": set.bindings.iter().rev().find(|b| b.tool == t.id).map(|b| b.actor.clone()),
            "source": t.source,
            "client": t.client,
            "oauth_grant": t.oauth_grant,
        })
    }

    /// v0.7.1: the three rows of the grants view are structs now, and each
    /// prints what its `json!` printed — the same keys, in the same order,
    /// byte for byte: every way a tract names its cells, a concession in
    /// force and one nothing built any more, a request that waits and the
    /// two ways one closes, a tool bound and one that is not.
    ///
    /// This is a MIGRATION guard, not furniture: the `*_json_before` below
    /// are the implementation of the day before, verbatim. The day a row
    /// changes on purpose, this goes with it — its `json!` is replaced by
    /// the literal of that day (the instants are fixed, so literals are
    /// exact), or the test is dropped; it is never edited in lockstep with
    /// the row, which would compare the implementation with its copy.
    #[test]
    fn the_grants_rows_print_the_json_they_always_did() {
        use engramma_core::grants::{Binding, Grant, Segment};
        use std::collections::BTreeSet;

        let set = Set {
            bindings: vec![Binding {
                tool: "tool:aa11".into(),
                actor: "mcp:claude".into(),
                label: "claude".into(),
                start: 0,
            }],
            ..Set::default()
        };
        let hour = 3_600_000_u64;
        let (start, cut, end) = (
            1_700_000_000_000_u64,
            1_700_000_000_000 + 24 * hour,
            1_700_000_000_000 + 48 * hour,
        );
        // an hour in: the first tract of each concession is the one in force
        let now = start + hour;
        let tract = |start: u64, end: Option<u64>, actions: &[Action], scope: Scope| Segment {
            start,
            end,
            actions: actions.to_vec(),
            scope,
        };
        // every host actor, on every cell, then on one, then on every cell
        // but two
        let everywhere = Grant {
            id: "01M96HRA5HXVPK04EKHPX9ZKP1".into(),
            subject: Subject::HostAll,
            cell: None,
            segments: vec![
                tract(
                    start,
                    Some(cut),
                    &[
                        Action::Leggi,
                        Action::Proponi,
                        Action::Scrivi,
                        Action::Cancella,
                    ],
                    Scope::All,
                ),
                tract(
                    cut,
                    Some(end),
                    &[Action::Leggi],
                    Scope::Only("default".into()),
                ),
                tract(
                    end,
                    None,
                    &[Action::Scrivi],
                    Scope::AllExcept(BTreeSet::from([
                        "default".to_string(),
                        "lavoro".to_string(),
                    ])),
                ),
            ],
            answers: None,
            note: "the preset".into(),
            until_ms: None,
        };
        // a tool's, on a cell, for a while: it answers a request
        let on_cell = Grant {
            id: "01M96HRA5HXVPK04EKHPX9ZKP2".into(),
            subject: Subject::Tool("aa11".into()),
            cell: Some("default".into()),
            segments: vec![tract(
                start,
                Some(cut),
                &[Action::Leggi, Action::Scrivi],
                Scope::Only("default".into()),
            )],
            answers: Some("01M96HRA5HXVPK04EKHPX9ZKP5".into()),
            note: "for the weekly import".into(),
            until_ms: Some(cut),
        };
        // revoked before it began: no tract, nothing in force
        let nothing = Grant {
            id: "01M96HRA5HXVPK04EKHPX9ZKP3".into(),
            subject: Subject::Host("homun:story".into()),
            cell: Some("lavoro".into()),
            segments: vec![],
            answers: None,
            note: String::new(),
            until_ms: None,
        };
        for (grant, said) in [
            (&everywhere, "everywhere"),
            (&on_cell, "on a cell"),
            (&nothing, "nothing left"),
        ] {
            assert_eq!(
                printed(&grant_row(grant, &set, now)),
                printed(&grant_json_before(grant, &set, now)),
                "a concession, {said}: byte for byte"
            );
        }
        // and by hand, so the eye sees the three ways a tract names its cells
        let row = serde_json::to_value(grant_row(&everywhere, &set, now)).unwrap(/* t */);
        assert_eq!(row["tracts"][0]["cells"], json!("*"), "every cell: {row}");
        assert_eq!(row["tracts"][1]["cells"], json!("default"), "{row}");
        assert_eq!(
            row["tracts"][2]["cells"],
            json!({ "except": ["default", "lavoro"] }),
            "every cell but these: {row}"
        );
        assert_eq!(
            (
                row["actions"].clone(),
                row["in_force"].clone(),
                row["actor"].clone()
            ),
            (
                json!(["read", "propose", "write", "delete"]),
                json!(true),
                Value::Null
            ),
            "in force an hour in, on every cell: {row}"
        );
        let row = serde_json::to_value(grant_row(&on_cell, &set, now)).unwrap(/* t */);
        assert_eq!(
            (
                row["actions"].clone(),
                row["in_force"].clone(),
                row["actor"].clone(),
                row["answers"].clone()
            ),
            (
                json!(["read", "write"]),
                json!(true),
                json!("mcp:claude"),
                json!("01M96HRA5HXVPK04EKHPX9ZKP5")
            ),
            "the tool's concession, bound to its actor, answering a request: {row}"
        );
        let gone = serde_json::to_value(grant_row(&nothing, &set, now)).unwrap(/* t */);
        assert_eq!(
            (
                gone["actions"].clone(),
                gone["in_force"].clone(),
                gone["tracts"].clone()
            ),
            (json!([]), json!(false), json!([])),
            "{gone}"
        );

        // a request that waits, one a concession closed, one a refusal did
        let asked = engramma_core::grants::Ask {
            id: "01M96HRA5HXVPK04EKHPX9ZKP5".into(),
            subject: Subject::Tool("aa11".into()),
            cell: "default".into(),
            actions: vec![Action::Cancella],
            until_ms: Some(cut),
            note: "the spring cleaning".into(),
            at_ms: start,
            closed: None,
        };
        let denied = engramma_core::grants::Ask {
            id: "01M96HRA5HXVPK04EKHPX9ZKP6".into(),
            subject: Subject::Host("homun:story".into()),
            cell: "lavoro".into(),
            actions: vec![Action::Scrivi, Action::Leggi],
            until_ms: None,
            note: String::new(),
            at_ms: start,
            closed: Some(false),
        };
        let granted = engramma_core::grants::Ask {
            closed: Some(true),
            ..denied.clone()
        };
        for (request, said) in [
            (&asked, "waiting"),
            (&granted, "granted"),
            (&denied, "denied"),
        ] {
            assert_eq!(
                printed(&ask_row(request, &set)),
                printed(&ask_json_before(request, &set)),
                "a request, {said}: byte for byte"
            );
        }
        let row = serde_json::to_value(ask_row(&denied, &set)).unwrap(/* t */);
        assert_eq!(
            (row["closed"].clone(), row["until"].clone()),
            (json!("denied"), Value::Null),
            "{row}"
        );

        // a tool bound to an actor, and one nobody bound
        let bound = ToolRow {
            id: "tool:aa11".into(),
            label: "claude".into(),
            source: "manual".into(),
            client: None,
            oauth_grant: None,
            created_hlc: String::new(),
        };
        let unbound = ToolRow {
            id: "tool:bb22".into(),
            label: "codex".into(),
            source: "oauth".into(),
            client: Some("cli_01M96".into()),
            oauth_grant: Some("01M96HRA5HXVPK04EKHPX9ZKP7".into()),
            created_hlc: String::new(),
        };
        for (tool, said) in [(&bound, "bound"), (&unbound, "unbound")] {
            assert_eq!(
                printed(&tool_row(tool, &set)),
                printed(&tool_json_before(tool, &set)),
                "a tool, {said}: byte for byte"
            );
        }
        let row = serde_json::to_value(tool_row(&unbound, &set)).unwrap(/* t */);
        assert_eq!(
            (
                row["actor"].clone(),
                row["source"].clone(),
                row["client"].clone()
            ),
            (Value::Null, json!("oauth"), json!("cli_01M96")),
            "{row}"
        );

        // and the view whole: its four keys, in their order, as the three
        // commands print them — `grants list --json` writes three of them
        let view = GrantsView {
            preset: "libero",
            grants: vec![grant_row(&everywhere, &set, now)],
            queue: vec![ask_row(&asked, &set)],
            tools: vec![tool_row(&bound, &set)],
            access: None,
        };
        assert_eq!(
            serde_json::to_value(&view).unwrap(/* t */)
                .as_object()
                .unwrap(/* t */)
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["preset", "grants", "queue", "tools"],
            "the view keeps its keys"
        );
    }

    #[test]
    fn the_cells_the_cli_opens_are_judged_from_then_on() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        let key = DeviceKey::load_or_create(root).expect(/* t */ "the device key");
        let grants = open_root_grants(root, &key).expect(/* t */ "the grants of a new root");
        // the person revokes the host's basic concession: «gestisci i
        // permessi» — nothing of the host holds anything from now on
        grants
            .registry
            .lock()
            .expect(/* t */ "the registry lock")
            .append(
                ActBody::Revoca {
                    subject: "host:*".to_string(),
                    cell: None,
                    grant: None,
                    note: String::new(),
                },
                grants.signer.as_ref(),
            )
            .expect(/* t */ "the revocation");
        drop(grants);
        // the cell exists, as every cell the CLI opens does
        let path = root.join("cells").join("mem.sqlite");
        std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
        {
            Cell::create_unjudged(&path, "mem", "user@cli").expect(/* t */ "the cell");
        }
        // the CLI's own road: `open_cell` is `open_cell_armed`
        let cell = crate::open_cell_armed(&path).expect(/* t */ "the open");
        let err = cell
            .put_note(&note("dall'agente"), "homun:story")
            .expect_err(/* t */ "not granted");
        assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
        // and the person, through the same cell, writes
        cell.put_note(&note("dalla persona"), "user@cli")
            .expect(/* t */ "the person writes");
    }

    /// v0.8.0-beta.8: a device key that cannot be read is no way past the
    /// judge. The cell stays shut and the key is named.
    #[test]
    fn a_device_key_that_cannot_be_read_never_opens_the_cell_unjudged() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder");
        let root = dir.path();
        let path = root.join("cells").join("mem.sqlite");
        std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
        drop(Cell::create_unjudged(&path, "mem", "user@cli").expect(/* t */ "the cell"));
        // a folder where the key goes: it is there, and nobody reads it
        std::fs::create_dir(root.join("device.key")).unwrap(/* t */);
        let why = crate::open_cell_armed(&path)
            .err()
            .expect(/* t */ "refused");
        assert!(why.message.contains("device key"), "{}", why.message);
    }
}
