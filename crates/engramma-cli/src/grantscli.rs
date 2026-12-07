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

/// The English names of the six actions, as the CLI speaks them (the acts
/// and the DESIGN keep the user's words: `leggi`, `proponi`, …).
pub fn action_of_word(word: &str) -> Result<Action, CliError> {
    Action::parse(word.trim()).ok_or_else(|| {
        CliError::usage(format!(
            "`{}` is not an action: read, propose, write, delete, share, manage",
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

fn grant_json(g: &engramma_core::grants::Grant, set: &Set, now: u64) -> Value {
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

fn ask_json(q: &engramma_core::grants::Ask, set: &Set) -> Value {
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

fn tool_json(t: &ToolRow, set: &Set) -> Value {
    json!({
        "id": t.id,
        "label": t.label,
        "actor": set.bindings.iter().rev().find(|b| b.tool == t.id).map(|b| b.actor.clone()),
        "source": t.source,
        "client": t.client,
        "oauth_grant": t.oauth_grant,
    })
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
            let rows: Vec<Value> = view
                .grants
                .into_iter()
                .filter(|r| {
                    cell.as_ref()
                        .is_none_or(|c| r["cell"].as_str().is_none_or(|gc| gc == c))
                })
                .filter(|r| subject.as_ref().is_none_or(|s| r["subject"] == s.wire()))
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
                for r in rows {
                    let until = r["until"]
                        .as_str()
                        .map(|u| format!(" until {u}"))
                        .unwrap_or_default();
                    println!(
                        "{} {} {} on {}{} [{}]{}",
                        if r["in_force"].as_bool().unwrap_or(false) {
                            "*"
                        } else {
                            "-"
                        },
                        plain(&r["id"]),
                        plain(&r["subject"]),
                        r["cell"].as_str().unwrap_or("*"),
                        until,
                        r["actions"]
                            .as_array()
                            .map(|a| a
                                .iter()
                                .filter_map(|x| x.as_str())
                                .collect::<Vec<_>>()
                                .join(","))
                            .unwrap_or_default(),
                        if r["in_force"].as_bool().unwrap_or(false) {
                            ""
                        } else {
                            " (not in force)"
                        },
                    );
                }
                let open = &view.queue;
                if !open.is_empty() {
                    println!("open requests:");
                    for q in open {
                        println!(
                            "  {} {} wants {} on {}",
                            plain(&q["id"]),
                            plain(&q["subject"]),
                            q["actions"]
                                .as_array()
                                .map(|a| a
                                    .iter()
                                    .filter_map(|x| x.as_str())
                                    .collect::<Vec<_>>()
                                    .join(","))
                                .unwrap_or_default(),
                            plain(&q["cell"])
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
                for t in rows {
                    println!(
                        "{} {} {} ({})",
                        plain(&t["id"]),
                        plain(&t["label"]),
                        t["actor"].as_str().unwrap_or("-"),
                        plain(&t["source"])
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
            let rows: Vec<Value> = set
                .asks
                .iter()
                .filter(|q| q.closed.is_none())
                .map(|q| ask_json(q, &set))
                .collect();
            if json_out {
                crate::print_json(&json!({ "queue": rows }));
            } else if rows.is_empty() {
                println!("no open requests");
            } else {
                for q in rows {
                    println!(
                        "{} {} wants {} on {}{}",
                        plain(&q["id"]),
                        plain(&q["subject"]),
                        q["actions"]
                            .as_array()
                            .map(|a| a
                                .iter()
                                .filter_map(|x| x.as_str())
                                .collect::<Vec<_>>()
                                .join(","))
                            .unwrap_or_default(),
                        plain(&q["cell"]),
                        q["note"]
                            .as_str()
                            .filter(|n| !n.is_empty())
                            .map(|n| format!(": {n}"))
                            .unwrap_or_default()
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
            for a in actions {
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
/// `GET /api/v1/grants`: the JSON of today, in one place for the two —
/// and the schema of that answer in the OpenAPI document (v0.7.1).
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct GrantsView {
    /// `libero` or `gestisci`: the preset the set is in.
    pub preset: &'static str,
    /// The concessions, by id.
    #[schema(value_type = Vec<Object>)]
    pub grants: Vec<Value>,
    /// The open requests.
    #[schema(value_type = Vec<Object>)]
    pub queue: Vec<Value>,
    /// The tools linked to the root.
    #[schema(value_type = Vec<Object>)]
    pub tools: Vec<Value>,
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
    let mut rows: Vec<Value> = set
        .grants
        .iter()
        .map(|g| grant_json(g, &set, now))
        .collect();
    rows.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(GrantsView {
        preset,
        grants: rows,
        queue: set
            .asks
            .iter()
            .filter(|q| q.closed.is_none())
            .map(|q| ask_json(q, &set))
            .collect(),
        tools: tools.iter().map(|t| tool_json(t, &set)).collect(),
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
}
