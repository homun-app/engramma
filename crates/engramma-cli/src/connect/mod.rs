// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma connect` — find the MCP clients on this computer
//! and connect them, each with its own identity of tool (the concessions of
//! the v0.7.0). From the installation to the use in a minute.
//!
//! The order is the point, because the anti-goal is to touch a client's
//! configuration without saying so, or to give a tool more than the person
//! saw:
//!
//! 1. **read** — what is there (`plan::see`): nothing is written, and
//!    nothing is written until the person says yes;
//! 2. **the plan** — every client with what would be done; on a terminal,
//!    the list to tick, then one question; with `--yes`, no question;
//!    without a terminal and without `--yes`, the plan and exit 2;
//! 3. **identity** — reserve the label with no new rights before client setup.
//! 4. **the entries** — through the client's CLI or in its file, and each
//!    reads back before new rights are committed for that client;
//! 5. **the summary** — what was done, how, where the copy is, what the
//!    assistants may do, and whether an app wants a restart.
//!
//! Claude Code has more than an entry: two hooks, in `~/.claude/settings.json`,
//! that keep Engramma in front of its own memory (`hooks.rs`). They are
//! written right after its entry — never without it, never with
//! `--no-hooks` — in the same surgical way, and asked for on their own
//! when the entry is already the one of today.
//!
//! `connect --status` reads and says; `disconnect <client>` takes the entry
//! away and revokes what the tool holds.

pub(crate) mod access;
mod clients;
mod detect;
pub(crate) use detect::{absolute, executable_in};
mod entry;
pub(crate) mod hooks;
pub(crate) mod identity;
// v0.7.0.1: the root's own `config.json` is written the same way (`model
// use`, main.rs)
pub(crate) mod jsonfile;
mod plan;
#[cfg(windows)]
mod replace;
mod report;
mod tomlfile;

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use crate::grantscli::{self, RootGrants};
use crate::output::CliError;
use crate::ui::{self, AskError};
pub(crate) use clients::chat_line;
use clients::{CLIENTS, Client, Container};
// v0.7.1: the app's assistants route reads the computer through the same machine
pub(crate) use detect::Machine;
pub(crate) use detect::{stdin_is_a_terminal, tilde};
use entry::{Entry, NAME, shell_word};
// the engine of `setup` (and the hooks step) read these
pub(crate) use entry::Wanted;
pub(crate) use plan::Seen;
use plan::{Action, Current, Failure};
pub(crate) use report::Report;
use report::{Hooks, NotDone, Outcome, Row, shadow_lines};

/// The flags of `connect`.
pub struct ConnectArgs<'a> {
    /// `--client a,b`: only these.
    pub client: &'a [String],
    /// `--cells c,d`: the memory the assistants read (the `default` cell).
    pub cells: &'a [String],
    /// No `--write` in the entry: the assistants only read.
    pub no_propose: bool,
    /// Only the entry: no hooks in the assistants that have them.
    pub no_hooks: bool,
    pub hooks: bool,
    /// No question.
    pub yes: bool,
    /// Show what would be done; write nothing.
    pub dry_run: bool,
    /// Say what is connected; write nothing.
    pub status: bool,
}

/// The list of a comma-separated flag, without the empty words.
fn list(words: &[String]) -> Vec<String> {
    words
        .iter()
        .flat_map(|w| w.split(','))
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The grants of a root, created as every command of the CLI creates them.
fn open_grants(root: &Path) -> Result<RootGrants, CliError> {
    let key = engramma_sync::device::DeviceKey::load_or_create(root)
        .map_err(|e| CliError::internal(e.to_string()))?;
    grantscli::open_root_grants(root, &key)
}

/// The cells whose policy refuses proposals — read as an audit reads, and
/// a cell that is not born yet is born closed (`write: off` is the
/// default). connect opens them on a root it creates, and on a root that
/// was there only on the person's «yes» (DESIGN § 8.5: the policy changes
/// only from the CLI, signed `user@cli`).
fn closed_cells(root: &Path, cells: &[String]) -> Vec<String> {
    cells
        .iter()
        .filter(|c| {
            let path = root.join("cells").join(format!("{c}.sqlite"));
            if !path.exists() {
                return true;
            }
            engramma_core::Cell::open_as_is(&path)
                .and_then(|cell| cell.policy_of())
                .is_ok_and(|p| p.write == engramma_core::cell::policy::WritePolicy::Off)
        })
        .cloned()
        .collect()
}

/// A cell's `write`, read as an audit reads: `None` when the cell is not
/// there or not readable.
pub(crate) fn write_of(root: &Path, cell: &str) -> Option<String> {
    let path = root.join("cells").join(format!("{cell}.sqlite"));
    if !path.exists() {
        return None;
    }
    engramma_core::Cell::open_as_is(&path)
        .and_then(|cell| cell.policy_of())
        .ok()
        .map(|p| p.write.as_str().to_string())
}

/// Open a cell to proposals with `write` (`Propose` or `Confirm` only):
/// its policy with that `write` on top, signed `user@cli`, the rest of the
/// policy kept. Any other [`WritePolicy`] is an internal error.
pub(crate) fn open_cell(
    root: &Path,
    cell: &str,
    write: engramma_core::cell::policy::WritePolicy,
) -> Result<(), CliError> {
    use engramma_core::cell::policy::WritePolicy;
    if !matches!(write, WritePolicy::Propose | WritePolicy::Confirm) {
        return Err(CliError::internal(format!(
            "open_cell only takes propose or confirm, not `{}`",
            write.as_str()
        )));
    }
    let path = root.join("cells").join(format!("{cell}.sqlite"));
    let cell = crate::open_cell_armed(&path)?;
    let mut doc = cell
        .policy()
        .map_err(CliError::from)?
        .unwrap_or_else(|| json!({}));
    doc["write"] = json!(write.as_str());
    engramma_core::cell::policy::Policy::parse(&doc).map_err(CliError::from)?;
    cell.set_policy(doc, crate::USER_AT_CLI)?;
    Ok(())
}

/// Discover every existing `Documents` cell in `root`, sorted by name.
/// Opens cells read-only (`Cell::open_as_is`) and never creates a root or key.
pub(crate) fn document_cells(root: &Path) -> Vec<String> {
    let dir = root.join("cells");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| engramma_core::snapshot_of(n).is_some())
        {
            continue;
        }
        if p.extension().is_some_and(|e| e == "sqlite")
            && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            && engramma_core::Cell::open_as_is(&p)
                .and_then(|c| c.kind())
                .is_ok_and(|k| k == engramma_core::CellKind::Documents)
        {
            names.push(stem.to_string());
        }
    }
    names.sort();
    names
}

/// `engramma connect`.
pub fn run(cli: &crate::Cli, a: &ConnectArgs) -> Result<(), CliError> {
    let root = crate::root(cli);
    let (memory_cells, docs_cells) = if a.cells.is_empty() {
        (vec!["default".to_string()], Vec::new())
    } else {
        let requested = list(a.cells);
        let mut mem = Vec::new();
        let mut docs = Vec::new();
        for c in requested {
            let p = root.join("cells").join(format!("{c}.sqlite"));
            let is_docs = p.is_file()
                && engramma_core::Cell::open_as_is(&p)
                    .and_then(|cell| cell.kind())
                    .is_ok_and(|k| k == engramma_core::CellKind::Documents);
            if is_docs {
                if !docs.contains(&c) {
                    docs.push(c);
                }
            } else if !mem.contains(&c) {
                mem.push(c);
            }
        }
        (mem, docs)
    };
    if memory_cells.is_empty() && docs_cells.is_empty() {
        return Err(CliError::usage("`--cells` wants at least one cell"));
    }
    for c in memory_cells.iter().chain(docs_cells.iter()) {
        if !engramma_core::grants::is_cell_name(c) {
            return Err(CliError::usage(format!(
                "`{c}` is not a cell name (use lowercase letters, digits, - and _)"
            )));
        }
    }
    let wanted = Wanted::for_cli(cli, &memory_cells, &docs_cells, !a.no_propose)?;
    let machine = Machine::from_env();

    // 1. read
    let mut seen: Vec<Seen> = CLIENTS
        .iter()
        .filter_map(|c| plan::see(c, &machine))
        .collect();
    let named = list(a.client);
    for id in &named {
        if Client::with_id(id).is_none() {
            return Err(CliError::usage(format!(
                "unknown client `{id}`: the ids are {}",
                Client::ids()
            )));
        }
    }
    for id in &named {
        if !seen.iter().any(|s| s.client.id == *id) {
            return Err(CliError::usage(
                Client::with_id(id)
                    .unwrap_or(&CLIENTS[0])
                    .not_here(&machine),
            ));
        }
    }
    if !named.is_empty() {
        seen.retain(|s| named.iter().any(|id| id == s.client.id));
    }
    if a.status {
        return status(cli, &machine, &wanted, &seen);
    }
    if seen.is_empty() {
        let report = Report {
            root: root.clone(),
            created_root: false,
            binary: wanted.bin.clone(),
            cells: wanted.all_cells(),
            docs_cells: wanted.docs_cells.clone(),
            propose: wanted.propose,
            dry_run: a.dry_run,
            closed: Vec::new(),
            opened: Vec::new(),
            will_open: false,
            root_flag: None,
            rows: Vec::new(),
        };
        if cli.json {
            crate::print_json(&report.json());
        } else {
            println!("Found no assistant on this computer.");
            println!(
                "Connect looks for: {}.",
                CLIENTS
                    .iter()
                    // the apps on Windows are looked for only from inside WSL
                    .filter(|c| machine.windows.is_some() || !entry::on_windows(c.id))
                    .map(|c| c.name)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            println!(
                "Another MCP client connects by hand: `engramma mcp --help` says the flags, \
                 docs/mcp.md the configuration."
            );
        }
        return Ok(());
    }

    // 2. the plan
    let root_missing = !root.is_dir();
    for c in wanted.all_cells() {
        let there = root.join("cells").join(format!("{c}.sqlite")).is_file();
        if there || (c == "default" && root_missing) {
            continue;
        }
        return Err(CliError::usage(format!(
            "cell `{c}` does not exist in {} (no cell is born from a connection: \
             `engramma cell create {c}` makes it)",
            tilde(&root, &machine)
        )));
    }
    let interactive = !cli.json && !a.yes && !a.dry_run && detect::stdin_is_a_terminal();

    // the plan, for the dry run, the no-terminal run and the memory step
    let plan = plan_report(
        cli,
        &wanted,
        &machine,
        &seen,
        a.dry_run,
        a.no_hooks,
        !a.hooks && !a.no_hooks,
    );
    if a.dry_run {
        if cli.json {
            crate::print_json(&plan.report.json());
        } else {
            for line in plan.report.plan_lines(&machine) {
                println!("{line}");
            }
            for row in &plan.report.rows {
                for line in &row.preview {
                    println!("{line}");
                }
            }
            println!("Dry run: nothing was written.");
        }
        return Ok(());
    }
    if !a.yes && !interactive {
        // no terminal to ask on (or --json): the plan, and nothing written
        if cli.json {
            crate::print_json(&plan.report.json());
        } else {
            for line in plan.report.plan_lines(&machine) {
                println!("{line}");
            }
        }
        return Err(no_terminal());
    }

    // the memory, before the list
    if interactive {
        memory_step(&machine, &plan.report, plan.root_missing);
    }

    let Assistants {
        report,
        created_root,
    } = assistants(
        cli,
        &wanted,
        &machine,
        &seen,
        &named,
        a.no_hooks,
        interactive,
        !a.hooks && !a.no_hooks,
    )?;

    // 5. the summary
    if cli.json {
        crate::print_json(&report.json());
    } else if interactive {
        // the cliclack summary: a line a client, who to restart (the memory
        // and the list were said before the write)
        if !report.opened.is_empty() {
            ui::step(
                "Proposals on",
                &[
                    "each assistant asks you in the chat; one that can't leaves it in the Queue"
                        .to_string(),
                ],
            );
        } else if report.propose && !report.closed.is_empty() {
            ui::warning(
                &report::refuses_line(report.root_flag.as_deref(), &report.closed),
                &[],
            );
        }
        ui::step(&report.summary_title(), &report.summary_lines(&machine));
        if let Some(restart) = report.restart_line() {
            ui::outro(&restart);
        }
    } else {
        // `--yes`: the flat lines of today, byte for byte
        if created_root {
            println!(
                "The data root {} was not there: created it as `engramma init` does.",
                tilde(&root, &machine)
            );
        }
        for line in report.flat_summary_lines(&machine) {
            println!("{line}");
        }
    }
    let (_, _, _, not) = report.counts();
    if not > 0 {
        let asked = report.rows.iter().filter(|r| r.selected).count();
        return Err(CliError::internal(format!(
            "{not} of {asked} not connected (the lines above say why)"
        )));
    }
    Ok(())
}

/// The plan before anything is asked or written: the report, and the state
/// the engine and the summaries work from.
struct Plan {
    report: Report,
    chosen: Vec<usize>,
    closed: Vec<String>,
    root_missing: bool,
    root_flag: Option<String>,
}

fn plan_report(
    cli: &crate::Cli,
    wanted: &Wanted,
    machine: &Machine,
    seen: &[Seen],
    dry_run: bool,
    no_hooks: bool,
    defer_hooks: bool,
) -> Plan {
    let root = crate::root(cli);
    let root_missing = !root.is_dir();
    let chosen: Vec<usize> = (0..seen.len())
        .filter(|&i| seen[i].action(wanted) != Action::UpToDate)
        .collect();
    // the cells that refuse proposals are said in every run: the policy is
    // the person's, and connect never changes it (only writable memory cells)
    let write_cells = wanted.write_cells();
    let closed = if !write_cells.is_empty() {
        closed_cells(&root, &write_cells)
    } else {
        Vec::new()
    };
    let root_flag = cli.root.as_ref().map(|r| r.display().to_string());
    // a root connect creates is opened to proposals: nobody chose a policy
    let will_open = root_missing && wanted.propose;
    let mut report = planned_report(
        &root,
        machine,
        wanted,
        seen,
        &chosen,
        dry_run,
        no_hooks,
        defer_hooks,
    );
    report.closed = closed.clone();
    report.will_open = will_open;
    report.root_flag = root_flag.clone();
    Plan {
        report,
        chosen,
        closed,
        root_missing,
        root_flag,
    }
}

/// The memory step `connect` shows before the list: the title and the
/// permission lines.
fn memory_step(machine: &Machine, report: &Report, root_missing: bool) {
    let title = if root_missing {
        format!("Your memory · {}  (new)", tilde(&report.root, machine))
    } else {
        format!("Your memory · {}", tilde(&report.root, machine))
    };
    let mut lines = if root_missing {
        vec![
            "Notes live here, on this computer.".to_string(),
            "Choose which assistants can read them.".to_string(),
        ]
    } else {
        Vec::new()
    };
    lines.extend(report.memory_help());
    lines.push("Removing cells or proposals restricts existing sessions of this identity.".into());
    ui::step(&title, &lines);
}

/// The clients found on this computer, as `connect` and `setup` read them.
pub(crate) fn detect_clients(machine: &Machine) -> Vec<Seen> {
    CLIENTS
        .iter()
        .filter_map(|c| plan::see(c, machine))
        .collect()
}

/// Every client id, in the order of the table — for `self uninstall`, which
/// disconnects them all.
pub(crate) fn client_ids() -> Vec<&'static str> {
    CLIENTS.iter().map(|c| c.id).collect()
}

/// The roots the connected entries point at, other than `root` — for
/// `self uninstall`'s «not touched» lines.
pub(crate) fn other_roots(machine: &Machine, root: &Path) -> Vec<String> {
    let mut roots: Vec<String> = detect_clients(machine)
        .iter()
        .filter_map(|s| s.current.entry())
        .map(|e| e.root())
        .filter(|r| *r != detect::absolute(root))
        .map(|r| r.display().to_string())
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

/// What the shared engine brings back: the report, and whether the root was
/// born in this run.
pub(crate) struct Assistants {
    pub report: Report,
    pub created_root: bool,
}

/// The engine `connect` and `setup` drive: plan, ask (in a terminal) or
/// take `--yes`, write the entries and verify them. It does not say the
/// memory nor the summary — the callers differ there. `defer_hooks` leaves
/// the hooks of Claude Code to the caller (`setup` asks on its own).
#[allow(clippy::too_many_arguments)]
pub(crate) fn assistants(
    cli: &crate::Cli,
    wanted: &Wanted,
    machine: &Machine,
    seen: &[Seen],
    named: &[String],
    no_hooks: bool,
    interactive: bool,
    defer_hooks: bool,
) -> Result<Assistants, CliError> {
    let Plan {
        mut report,
        mut chosen,
        closed,
        root_missing,
        root_flag,
    } = plan_report(cli, wanted, machine, seen, false, no_hooks, defer_hooks);
    let root = crate::root(cli);
    let will_open = root_missing && wanted.propose;
    let mut declined = BTreeSet::new();

    if interactive
        && report
            .rows
            .iter()
            .any(|row| matches!(row.hooks, Some(Hooks::Stale { .. })))
    {
        ui::warning("Claude Code has incompatible Engramma hooks.", &[
            "Reconfiguring Claude Code removes them. Choose --hooks to enable the index for the new settings.".into(),
        ]);
    }
    if interactive {
        // the assistants: the already-connected step, then the list.
        // Submitting the list is the confirmation.
        if named.is_empty() {
            match ask_list(seen, wanted) {
                Ok(Some(picked)) => {
                    chosen = picked;
                    report = planned_report(
                        &root,
                        machine,
                        wanted,
                        seen,
                        &chosen,
                        false,
                        no_hooks,
                        defer_hooks,
                    );
                    report.closed = closed.clone();
                    report.will_open = will_open;
                    report.root_flag = root_flag.clone();
                }
                Ok(None) => return Err(CliError::usage("nothing was written: you left the list")),
                Err(AskError::NoTerminal) => {
                    // stdin is a terminal, stderr is not: the list cannot be drawn
                    for line in report.plan_lines(machine) {
                        println!("{line}");
                    }
                    return Err(no_terminal());
                }
                Err(e) => return Err(e.into()),
            }
        }
        // the questions that ask a different thing than the list: the
        // hooks of an entry that is already there, a replacement
        if chosen.is_empty() {
            if !defer_hooks && let Some(file) = report.hooks_to_write() {
                let name = Client::with_id(hooks::CLIENT).map_or(hooks::CLIENT, |c| c.name);
                let help = report.hooks_lines(machine);
                if !ask(
                    &format!("Write the hooks of {name} in {}?", tilde(&file, machine)),
                    &help,
                    true,
                )? {
                    report.leave_the_hooks();
                }
            }
        } else {
            for &i in &chosen {
                if seen[i].action(wanted) == Action::Replace {
                    let mut help = vec![
                        format!(
                            "now: {}",
                            seen[i]
                                .current
                                .show()
                                .unwrap_or_else(|| "(something else under the name)".to_string())
                        ),
                        format!("new: {}", wanted.entry_for(seen[i].client.id).show()),
                    ];
                    if seen[i].current.entry().is_some_and(|e| !e.follows()) {
                        help.push(
                            "From now on it uses every memory you give it, with no restart: \
                             review with `engramma grants list`."
                                .to_string(),
                        );
                    }
                    let actor = format!("mcp:{}", seen[i].client.id);
                    let more = identity::read_beyond(&root, &actor, &wanted.all_cells())?;
                    if !more.is_empty() {
                        help.push(format!(
                            "It already has permissions on, and uses: {}",
                            more.join(", ")
                        ));
                    }
                    if !ask(
                        &format!("Replace the `{NAME}` entry of {}?", seen[i].client.name),
                        &help,
                        false,
                    )? {
                        declined.insert(i);
                    }
                }
            }
        }
    }
    // an entry that is not written takes no hooks with it
    for (i, row) in report.rows.iter_mut().enumerate() {
        let selected = chosen.contains(&i) && !declined.contains(&i);
        let up_to_date = seen[i].action(wanted) == Action::UpToDate;
        if !selected && !up_to_date && row.hooks.is_some() {
            row.hooks = Some(Hooks::Off {
                file: None,
                backup: None,
            });
        }
    }
    if interactive && !named.is_empty() && chosen.iter().any(|i| !declined.contains(i)) {
        let mut help = report.memory_help();
        help.push(
            "Removing a cell or proposals also restricts open sessions of this identity.".into(),
        );
        if !ask("Apply these permissions?", &help, false)? {
            return Err(CliError::usage("nothing was written: permission declined"));
        }
    }

    // the root, now that something is written
    let writing = chosen.iter().any(|&i| !declined.contains(&i));
    let created_root = if root_missing && writing {
        crate::init_root(cli)?;
        true
    } else {
        false
    };
    let grants = if writing || root.join("grants.db").exists() {
        Some(open_grants(&root)?)
    } else {
        None
    };
    let all_cells = wanted.all_cells();
    // the entries
    for (i, s) in seen.iter().enumerate() {
        let action = s.action(wanted);
        let selected = chosen.contains(&i) && !declined.contains(&i);
        let pending = if selected
            && action != Action::Refuse
            && let Some(g) = &grants
        {
            let previous = s
                .current
                .entry()
                .filter(|e| {
                    // the same memory, however this run spells its root
                    points_at(e, &root) == EntryRoot::Served
                        && e.actor() == Some(format!("mcp:{}", s.client.id))
                })
                .and_then(|e| e.value_of("--cells"))
                .map(|v| list(&[v]))
                .unwrap_or_default();
            // Unattended discovery is not consent for a default cell.
            let explicit = interactive
                || matches!(&cli.command,crate::Command::Connect{cells,..} if !named.is_empty() && !cells.is_empty());
            let existing_key = wanted.key_path(s.client.id);
            let same_launcher = existing_key.as_ref().is_some_and(|k| {
                s.current
                    .entry()
                    .and_then(|e| e.value_of("--agent-key"))
                    .as_deref()
                    == k.to_str()
            });
            if !explicit && !same_launcher {
                let reg = g
                    .registry
                    .lock()
                    .map_err(|_| CliError::internal("registry locked"))?;
                let set = reg.set().map_err(CliError::from_registry)?;
                if let Some(binding) = set.tool_of(&format!("mcp:{}", s.client.id), u64::MAX)
                    && set.grants.iter().any(|grant| {
                        grant.subject.wire() == binding.tool
                            && grant.segments.iter().any(|s| {
                                s.end
                                    .is_none_or(|end| end > set.last_ms.unwrap_or_default())
                            })
                    })
                {
                    return Err(CliError::usage(format!(
                        "Review existing permissions for {}. Run connect with explicit --client and --cells to replace its launcher.",
                        s.client.id
                    )));
                }
            }
            // nor is it consent for the other memories of an entry that was
            // limited to its cells: the new one serves them too
            if !explicit && s.current.entry().is_some_and(|e| !e.follows()) {
                let reg = g
                    .registry
                    .lock()
                    .map_err(|_| CliError::internal("registry locked"))?;
                let set = reg.set().map_err(CliError::from_registry)?;
                let more = identity::beyond(&set, &format!("mcp:{}", s.client.id), &previous);
                if !more.is_empty() {
                    return Err(CliError::usage(format!(
                        "{} would start to use other memories it has permissions on: {}. Review them, then run connect with explicit --client and --cells.",
                        s.client.id,
                        more.join(", ")
                    )));
                }
            }
            let pending = identity::prepare(g, s.client.id, wanted, &previous, explicit)?;
            let reg = g
                .registry
                .lock()
                .map_err(|_| CliError::internal("registry locked"))?;
            engramma_mcp::credential::issue(&root, s.client.id, &reg)
                .map_err(|e| CliError::internal(e.to_string()))?;
            Some((g, pending))
        } else {
            None
        };
        let action = s.action(wanted);
        // Recheck after issuing the credential. An old SessionStart can
        // still read the previous root even if replacing the entry fails.
        if s.client.id == hooks::CLIENT
            && (selected || action == Action::UpToDate)
            && action != Action::Refuse
            && (defer_hooks || no_hooks || action == Action::Replace)
        {
            let stale = hooks::incompatible(machine, wanted).map_err(|why| {
                CliError::usage(format!(
                    "Cannot verify Claude Code hooks. Entry unchanged. {why}"
                ))
            })?;
            if defer_hooks {
                report.rows[i].hooks = None;
            }
            if stale || no_hooks {
                let removed = hooks::remove(machine).map_err(|failure| {
                    CliError::usage(format!(
                        "Cannot remove Claude Code hooks. Entry unchanged. {}",
                        failure.why
                    ))
                })?;
                if let Some(removed) = removed {
                    if defer_hooks || no_hooks {
                        report.rows[i].hooks = Some(Hooks::Off {
                            file: Some(removed.file),
                            backup: removed.backup,
                        });
                    }
                    if stale {
                        eprintln!(
                            "Removed incompatible Engramma hooks before switching Claude Code. Restart Claude Code to reload settings."
                        );
                    }
                }
            }
        }
        let outcome = if action == Action::UpToDate {
            Outcome::UpToDate
        } else if !chosen.contains(&i) {
            Outcome::NotSelected
        } else if declined.contains(&i) {
            Outcome::LeftAlone
        } else if action == Action::Refuse {
            // a file connect cannot rewrite: said, with the block to paste
            Outcome::NotDone {
                kind: NotDone::Refused,
                why: match &s.current {
                    Current::Broken { why, .. } => why.clone(),
                    _ => String::new(),
                },
                by_hand: Some(s.client.paste_by_hand(machine, wanted, None)),
            }
        } else {
            match plan::write(s, machine, wanted) {
                Ok(w) => Outcome::Done(w),
                Err(Failure { why, by_hand }) => Outcome::NotDone {
                    kind: NotDone::Failed,
                    why,
                    by_hand,
                },
            }
        };
        if selected {
            report.rows[i].after = wanted.entry_for(s.client.id);
        }
        report.rows[i].selected = selected;
        report.rows[i].outcome = outcome;
        // rights follow the proof: on the CLI's word alone nothing is given
        let pending = pending.and_then(|(g, pending)| match &mut report.rows[i].outcome {
            Outcome::Done(w) if !w.verified => {
                let (pending, held) = pending.without_giving();
                if !held.is_empty() {
                    let note = w.note.get_or_insert_default();
                    note.push_str("; no access given: check the entry, then run");
                    for (cell, actions) in held {
                        let actions: Vec<&str> = actions.iter().map(|a| a.english()).collect();
                        note.push_str(&format!(
                            " `{} grants concede --tool {} --on {cell} --actions {}`",
                            plan::engramma_by_hand(wanted),
                            s.client.id,
                            actions.join(",")
                        ));
                    }
                }
                Some((g, pending))
            }
            Outcome::Done(_) | Outcome::UpToDate => Some((g, pending)),
            _ => None,
        });
        if let Some((g, pending)) = pending {
            report.rows[i].identity = Some(pending.finish(g).map_err(|e| {
                CliError::internal(format!(
                    "{} entry configured, check permissions: {}",
                    s.client.id, e.message
                ))
            })?);
        } else if let Some((actor, follows)) = s
            .current
            .entry()
            .and_then(|e| Some((e.actor()?, e.follows())))
            && let Some(holds) = identity::read_holds(&root, &actor, &all_cells, follows)?
        {
            report.rows[i].identity = Some(identity::Identity {
                actor,
                holds,
                asked: Vec::new(),
            });
        }
    }
    // the hooks of Claude Code: after its entry, and only with it
    for row in &mut report.rows {
        let Some(hooks) = row.hooks.take() else {
            continue;
        };
        let entry_ok = matches!(row.outcome, Outcome::Done(_) | Outcome::UpToDate);
        // A failed entry write must still report a completed removal.
        if !entry_ok && !matches!(hooks, Hooks::Off { file: Some(_), .. }) {
            row.hooks = Some(Hooks::Off {
                file: None,
                backup: None,
            });
            continue;
        }
        row.hooks = Some(match hooks {
            // `--no-hooks` is also the way to take them away: none is left
            Hooks::Off { file: None, .. } => match hooks::remove(machine) {
                Ok(Some(removed)) => Hooks::Off {
                    file: Some(removed.file),
                    backup: removed.backup,
                },
                Ok(None) => Hooks::Off {
                    file: None,
                    backup: None,
                },
                Err(f) => Hooks::NotDone {
                    why: format!("they stay: {}", f.why),
                    by_hand: f.by_hand,
                },
            },
            // asked for, and not answered no: written
            Hooks::Planned { .. } => match hooks::write(machine, wanted) {
                Ok(written) if written.changed => Hooks::Done {
                    file: written.file,
                    backup: written.backup,
                },
                Ok(written) => Hooks::UpToDate { file: written.file },
                Err(f) => Hooks::NotDone {
                    why: f.why,
                    by_hand: f.by_hand,
                },
            },
            // already the ones of today, left alone on a no, or not
            // written for a reason the plan already said
            other => other,
        });
    }
    let mut opened = Vec::new();
    if created_root
        && wanted.propose
        && report
            .rows
            .iter()
            .any(|r| matches!(r.outcome, Outcome::Done(_)))
    {
        for c in closed_cells(&root, &wanted.write_cells()) {
            open_cell(&root, &c, engramma_core::cell::policy::WritePolicy::Confirm)?;
            opened.push(c);
        }
    }
    report.created_root = created_root;
    report.will_open = false;
    report.closed = closed.into_iter().filter(|c| !opened.contains(c)).collect();
    report.opened = opened;
    report.root_flag = root_flag;

    Ok(Assistants {
        report,
        created_root,
    })
}

/// The report before anything is written: the plan.
#[allow(clippy::too_many_arguments)]
fn planned_report(
    root: &Path,
    m: &Machine,
    wanted: &Wanted,
    seen: &[Seen],
    chosen: &[usize],
    dry_run: bool,
    no_hooks: bool,
    defer_hooks: bool,
) -> Report {
    let rows = seen
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let action = s.action(wanted);
            let hooks = hooks_plan(m, wanted, s, no_hooks, defer_hooks);
            let selected = chosen.contains(&i) && action != Action::UpToDate;
            let outcome = if !selected {
                if action == Action::UpToDate {
                    Outcome::UpToDate
                } else {
                    Outcome::NotSelected
                }
            } else if action == Action::Refuse {
                Outcome::NotDone {
                    kind: NotDone::Refused,
                    why: match &s.current {
                        Current::Broken { why, .. } => why.clone(),
                        _ => String::new(),
                    },
                    by_hand: Some(s.client.paste_by_hand(m, wanted, None)),
                }
            } else {
                Outcome::Planned
            };
            Row {
                client: s.client,
                action,
                selected,
                outcome,
                before: s.current.show(),
                before_json: s.current.json(),
                after: wanted.entry_for(s.client.id),
                identity: None,
                at: s.current.at().map(ToOwned::to_owned),
                how: s.how(m),
                shadows: s.shadows.clone(),
                preview: if dry_run {
                    let mut lines = preview(s, m, wanted);
                    lines.extend(hooks_preview(m, wanted, &hooks));
                    lines
                } else {
                    Vec::new()
                },
                hooks,
            }
        })
        .collect();
    Report {
        root: root.to_path_buf(),
        created_root: false,
        binary: wanted.bin.clone(),
        cells: wanted.all_cells(),
        docs_cells: wanted.docs_cells.clone(),
        propose: wanted.propose,
        dry_run,
        closed: Vec::new(),
        opened: Vec::new(),
        will_open: false,
        root_flag: None,
        rows,
    }
}

/// What connect does with the hooks of Claude Code for a client: only
/// that client has any, never with `--no-hooks`, and only when its entry
/// is written — or already is the one of today. `defer_hooks` leaves them
/// to the caller (`setup` asks on its own). `None` for every other client.
fn hooks_plan(
    m: &Machine,
    wanted: &Wanted,
    s: &Seen,
    no_hooks: bool,
    defer_hooks: bool,
) -> Option<Hooks> {
    if s.client.id != hooks::CLIENT {
        return None;
    }
    if defer_hooks {
        // setup asks about installation separately. Preview removal even
        // when there is no request to install new hooks.
        return match hooks::incompatible(m, wanted) {
            Ok(true) => hooks::file(m).map(|file| Hooks::Stale { file }),
            Ok(false) => None,
            Err(why) => Some(Hooks::NotDone { why, by_hand: None }),
        };
    }
    if no_hooks {
        return Some(Hooks::Off {
            file: None,
            backup: None,
        });
    }
    if !matches!(
        s.action(wanted),
        Action::Connect | Action::Replace | Action::UpToDate
    ) {
        // the entry will not be written: the hooks do not come without it
        return Some(Hooks::Off {
            file: None,
            backup: None,
        });
    }
    Some(match hooks::ready(m, wanted) {
        Ok(ready) if ready.changed => Hooks::Planned { file: ready.file },
        Ok(ready) => Hooks::UpToDate { file: ready.file },
        Err(f) => Hooks::NotDone {
            why: f.why,
            by_hand: f.by_hand,
        },
    })
}

/// What a dry run would do with the hooks of Claude Code: the file it
/// would write, and the diff that would land in it.
fn hooks_preview(m: &Machine, wanted: &Wanted, hooks: &Option<Hooks>) -> Vec<String> {
    let Some(Hooks::Planned { file }) = hooks else {
        return Vec::new();
    };
    let Ok(Some((before, after))) = hooks::preview(m, wanted) else {
        return Vec::new();
    };
    let shown = tilde(file, m);
    let mut out = vec![format!("  would write: {shown}")];
    for line in plan::unified(&before, &after, &shown).lines() {
        out.push(format!("  {line}"));
    }
    out
}

/// What a dry run would do for a client: the command, or the diff.
fn preview(s: &Seen, m: &Machine, wanted: &Wanted) -> Vec<String> {
    if s.action(wanted) == Action::Refuse {
        return Vec::new();
    }
    if let (true, Some(program)) = (s.client.uses_cli(), s.program.as_deref()) {
        let mut out = Vec::new();
        if s.action(wanted) == Action::Replace
            && let Some(argv) = s.client.remove_argv()
        {
            out.push(format!(
                "  would run first: {} {}",
                program.display(),
                argv.iter()
                    .map(|a| shell_word(a))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        out.push(format!(
            "  would run: {}",
            s.client.command_by_hand(wanted).unwrap_or_default()
        ));
        return out;
    }
    let (path, container) = match &s.current {
        Current::Found { at, container, .. } => (Some(at.clone()), Some(container.clone())),
        _ => s
            .client
            .locations(m)
            .first()
            .map(|l| (l.path.clone(), Some(l.container.clone())))
            .unwrap_or((None, None)),
    };
    let (Some(path), Some(container)) = (path, container) else {
        return Vec::new();
    };
    let entry = wanted.entry_for(s.client.id);
    let (before, after) = match container {
        Container::Json(keys) => {
            let Ok(mut doc) = jsonfile::JsonFile::load(&path) else {
                return Vec::new();
            };
            if doc.set(keys, NAME, s.client.file_entry(&entry)).is_err() {
                return Vec::new();
            }
            (doc.original.clone().unwrap_or_default(), doc.render())
        }
        Container::Toml(table) => {
            let Ok(mut doc) = tomlfile::TomlFile::load(&path) else {
                return Vec::new();
            };
            if doc.set(table, NAME, &entry).is_err() {
                return Vec::new();
            }
            (doc.original.clone().unwrap_or_default(), doc.render())
        }
    };
    let mut out = vec![format!("  would write: {}", tilde(&path, m))];
    for line in plan::unified(&before, &after, &tilde(&path, m)).lines() {
        out.push(format!("  {line}"));
    }
    out
}

/// The error of a run that could not ask: the plan was printed, nothing
/// was written.
fn no_terminal() -> CliError {
    CliError::usage(
        "no terminal to ask on, so nothing was written: run again with --yes to connect them \
         all, or choose with --client a,b",
    )
}

impl From<AskError> for CliError {
    fn from(e: AskError) -> Self {
        match e {
            AskError::NoTerminal => no_terminal(),
            AskError::Interrupted => CliError::usage("nothing was written: interrupted"),
            AskError::Other(e) => CliError::internal(format!("the terminal: {e}")),
        }
    }
}

/// The list to tick and the assistants already in place, split: the
/// already-connected ones sit in a step before the list, never in it.
fn choices(seen: &[Seen], wanted: &Wanted) -> (Vec<ui::Choice>, Vec<String>) {
    let mut to_pick = Vec::new();
    let mut already = Vec::new();
    for s in seen {
        match s.action(wanted) {
            Action::UpToDate => already.push(s.client.name.to_string()),
            action => {
                let hint = match action {
                    Action::Refuse => Some("its file is not plain JSON".to_string()),
                    _ if s.client.restart => Some("restart it after".to_string()),
                    _ => None,
                };
                to_pick.push(ui::Choice {
                    label: s.client.name.to_string(),
                    hint,
                    picked: true,
                });
            }
        }
    }
    (to_pick, already)
}

/// The assistants: the already-connected step, then the list to tick.
/// `Ok(None)`: the person left the list. The indices are into `seen`.
fn ask_list(seen: &[Seen], wanted: &Wanted) -> Result<Option<Vec<usize>>, AskError> {
    let (items, already) = choices(seen, wanted);
    if !already.is_empty() {
        ui::step("Already connected", &[already.join(", ")]);
    }
    if items.is_empty() {
        // everything is in place: nothing to tick
        return Ok(Some(Vec::new()));
    }
    let pickable: Vec<usize> = (0..seen.len())
        .filter(|&i| seen[i].action(wanted) != Action::UpToDate)
        .collect();
    match ui::multiselect("Which assistants should use your memory?", &items)? {
        Some(picked) => Ok(Some(picked.into_iter().map(|p| pickable[p]).collect())),
        None => Ok(None),
    }
}

/// One question, with a default, and the lines that explain it under the
/// prompt. Esc and Ctrl-C are a no.
fn ask(prompt: &str, help: &[String], default: bool) -> Result<bool, AskError> {
    match ui::confirm(prompt, help, default)? {
        Some(answer) => Ok(answer),
        None => Ok(false),
    }
}

/// v0.7.1: one client as `connect --status --json` tells of it — and as
/// the app reads it (`GET /assistants`): the same thirteen fields, from
/// the same reading, and from the app's route alone a fourteenth, `root`.
/// The schema of that answer is in the OpenAPI document.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct StatusRow {
    /// The client's id (`cursor`).
    pub id: &'static str,
    /// Its name (`Cursor`).
    pub name: &'static str,
    /// Whether an `engramma` entry is there.
    pub connected: bool,
    /// The identity the entry signs with (`mcp:<label>`): `None` for an
    /// entry of before the identities, or without one.
    pub identity: Option<String>,
    /// An entry of before 0.7.0: it carries no `--actor`.
    pub anonymous: bool,
    /// Whether the binary the entry starts is there; `None` without an
    /// entry.
    pub binary_exists: Option<bool>,
    /// The entry as the client holds it.
    pub entry: Option<serde_json::Value>,
    /// The file the entry is in.
    pub file: Option<String>,
    /// `cli` or `file`: how connect writes this client.
    pub via: &'static str,
    /// In words: where the entry is, or which CLI writes it.
    pub how: String,
    /// What the tool holds on each cell; `None` when there is no registry
    /// to ask, and for an entry without an identity.
    pub grants: Option<identity::Holds>,
    /// Why the file cannot be read, when it cannot.
    pub error: Option<String>,
    /// Where else an entry of this client hides.
    pub also_in: Vec<String>,
    /// v0.7.1: whether the root the entry points at is the one the server
    /// asked serves — `served` — or another one, `another`. The app's
    /// route alone fills it, and only for a client that holds an entry:
    /// `connect --status --json` never carries it (the terminal knows its
    /// own root), nor does a row without an entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<EntryRoot>,
}

/// v0.7.1: whether the root an entry points at is the one `serve` serves.
/// It is how the app tells the assistants of THIS memory from those of
/// another root on the same computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EntryRoot {
    /// The root the server serves: the assistant speaks to this memory.
    Served,
    /// Another root: the assistant speaks to another memory.
    Another,
}

/// v0.7.1: whether the root `entry` points at is `served`, the root of
/// the server asked ([`Entry::root`]). The rule of the app's assistants:
/// an entry is of a root through its `--root`, and without one through
/// the default root; the two are compared as connect writes a root —
/// absolute, clean — and canonicalised when both are there, so that a
/// root reached through a symlink (`/var` is `/private/var` on macOS) is
/// the root it is. A path that is not there is compared as it is written,
/// and nothing fails.
pub(crate) fn points_at(entry: &Entry, served: &Path) -> EntryRoot {
    let (named, served) = (entry.root(), detect::absolute(served));
    let same = match (
        std::fs::canonicalize(&named),
        std::fs::canonicalize(&served),
    ) {
        (Ok(named), Ok(served)) => named == served,
        _ => named == served,
    };
    if same {
        EntryRoot::Served
    } else {
        EntryRoot::Another
    }
}

/// v0.7.1: the rows of `connect --status --json` for every client on this
/// computer — the reading the app's assistants route answers — each with
/// `root`: whether the client's entry points at `root`, the root the
/// server asked serves. It reads: no CLI runs, no root is born.
///
/// # Errors
///
/// [`CliError`] when the registry of the root cannot be read.
pub(crate) fn status_rows(
    m: &Machine,
    root: &Path,
    cells: &[String],
) -> Result<Vec<StatusRow>, CliError> {
    let seen: Vec<Seen> = CLIENTS.iter().filter_map(|c| plan::see(c, m)).collect();
    Ok(status_of(&seen, m, root, cells, Some(root))?
        .into_iter()
        .map(|(row, _)| row)
        .collect())
}

/// v0.7.1: the status of the clients `connect` found — for each, its row
/// and the lines the terminal says of it — from one reading. `served` is
/// the root of the server asked: given, every row that holds an entry
/// says whether the entry points at it; the terminal passes `None`, and
/// its rows say nothing of roots.
fn status_of(
    seen: &[Seen],
    m: &Machine,
    root: &Path,
    cells: &[String],
    served: Option<&Path>,
) -> Result<Vec<(StatusRow, Vec<String>)>, CliError> {
    let mut out = Vec::new();
    for s in seen {
        let entry = s.current.entry();
        let actor = entry.and_then(|e| e.actor());
        let anonymous = entry.is_some() && actor.is_none();
        let holds = match &actor {
            Some(actor) => {
                identity::read_holds(root, actor, cells, entry.is_some_and(|e| e.follows()))?
            }
            None => None,
        };
        let gone = entry
            .filter(|e| !e.binary_exists())
            .map(|e| e.program().to_string());
        let (error, unreadable) = match &s.current {
            Current::Broken { why, .. } => (Some(why.clone()), true),
            _ => (None, false),
        };
        let via = if s.client.uses_cli() && s.program.is_some() {
            "cli"
        } else {
            "file"
        };
        let row = StatusRow {
            id: s.client.id,
            name: s.client.name,
            connected: s.current.is_there(),
            identity: actor.clone(),
            anonymous,
            binary_exists: entry.map(Entry::binary_exists),
            entry: entry.map(Entry::to_json),
            file: s.current.at().map(|p| p.display().to_string()),
            via,
            how: s.how(m),
            grants: holds.clone(),
            error: error.clone(),
            also_in: s.shadows.clone(),
            // the root of the entry against the root served: the app's
            // question, and only the app's route asks it
            root: served.and_then(|served| entry.map(|entry| points_at(entry, served))),
        };
        let name = s.client.padded();
        let mark = if unreadable || gone.is_some() {
            "✗"
        } else if s.current.is_there() {
            "✓"
        } else {
            "·"
        };
        let mut words = Vec::new();
        if s.current.is_there() {
            words.push(if anonymous {
                "anonymous (before 0.7.0)".to_string()
            } else {
                actor.clone().unwrap_or_default()
            });
            if let Some(holds) = &holds {
                words.push(identity::summary(holds));
            }
            if entry.is_some_and(|e| e.value_of("--agent-key").is_none()) {
                words.push("no agent key · review permissions and run connect again".to_string());
            }
            if let Some(gone) = &gone {
                words.push(format!(
                    "binary gone: {gone} — run `engramma connect --client {}`",
                    s.client.id
                ));
            } else {
                words.push(s.how(m));
            }
        } else if let Some(why) = &error {
            words.push(format!("not connected · not readable: {why}"));
        } else {
            words.push("not connected".to_string());
        }
        // Claude Code alone has hooks of Engramma's in its settings: said
        // connected or not — they may be there without the entry
        if s.client.id == hooks::CLIENT {
            words.push(hooks::said(m));
        }
        let mut lines = vec![format!("{mark} {name}{}", words.join(" · "))];
        lines.extend(shadow_lines(
            s.client.name,
            &s.shadows,
            &format!(
                "{} mcp remove {NAME}",
                s.client.program_name().unwrap_or("claude")
            ),
        ));
        out.push((row, lines));
    }
    Ok(out)
}

/// `engramma connect --status`: what is connected, with which identity,
/// whether the entry still points at a binary, what the tool holds.
fn status(cli: &crate::Cli, m: &Machine, wanted: &Wanted, seen: &[Seen]) -> Result<(), CliError> {
    let root = crate::root(cli);
    let version = env!("CARGO_PKG_VERSION");
    let all_cells = wanted.all_cells();
    // v0.7.1: the rows are the app's too — one reading for the two; the
    // terminal says nothing of the root an entry points at
    let told = status_of(seen, m, &root, &all_cells, None)?;
    let mut lines = Vec::new();
    let mut rows = Vec::with_capacity(told.len());
    for (row, said) in &told {
        rows.push(serde_json::to_value(row).map_err(|e| CliError::internal(e.to_string()))?);
        lines.extend(said.iter().cloned());
    }
    // v0.7.0.1: the version — from the file of the update check when a check
    // completed within the day, asked now otherwise (update.rs). It never
    // makes a root.
    let update = super::update::status(&root);
    // the cells' `write`: a cell that refuses proposals is said, or the
    // assistants would look connected and be refused (memory cells only;
    // documents cells are read-only by design)
    let policy: serde_json::Map<String, serde_json::Value> = wanted
        .cells
        .iter()
        .filter_map(|c| write_of(&root, c).map(|w| (c.clone(), json!(w))))
        .collect();
    let closed: Vec<String> = policy
        .iter()
        .filter(|(_, w)| w.as_str() == Some("off"))
        .map(|(c, _)| c.clone())
        .collect();
    if !closed.is_empty()
        && seen.iter().any(|s| {
            s.current
                .entry()
                .is_some_and(|e| e.value_of("--write").is_some())
        })
    {
        lines.push(report::refuses_line(
            cli.root
                .as_ref()
                .map(|r| r.display().to_string())
                .as_deref(),
            &closed,
        ));
    }
    if cli.json {
        let mut said = json!({
            "version": version,
            "binary": wanted.bin.display().to_string(),
            "root": root.display().to_string(),
            "cells": all_cells,
            "docs_cells": wanted.docs_cells,
            "update": update.json(),
            "policy": policy,
            "clients": rows,
        });
        // the hooks of Claude Code: under their own key, and only where
        // Claude Code is — the row is the app's, and does not change
        if told.iter().any(|(row, _)| row.id == hooks::CLIENT) {
            said["hooks"] = hooks::json(m);
        }
        crate::print_json(&said);
        return Ok(());
    }
    let update_line = match &update.state {
        super::update::State::Off(super::update::Off::Config(file)) => format!(
            "update: check off, {} says `update_check: false`",
            tilde(file, m)
        ),
        _ => update.line(),
    };
    println!("engramma {version} at {}", tilde(&wanted.bin, m));
    println!(
        "root: {} · memory: {} · {}",
        if root.is_dir() {
            tilde(&root, m)
        } else {
            "none (connect creates it)".to_string()
        },
        all_cells.join(", "),
        update_line
    );
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

/// `engramma disconnect <client>`: the entry goes — by the client's CLI
/// when it has a remove, else from the file — and what its tool holds is
/// revoked, whatever went with the entry.
pub fn disconnect(cli: &crate::Cli, client: &str) -> Result<(), CliError> {
    let mut lines = Vec::new();
    let done = disconnect_into(cli, client, &mut lines);
    for line in &lines {
        println!("{line}");
    }
    done
}

/// What `disconnect` does, with its human lines pushed to `out` instead of
/// printed: `self uninstall` shows them as one step of its own, on the
/// stream of its prompts. The JSON is printed as it goes, as before.
pub fn disconnect_into(
    cli: &crate::Cli,
    client: &str,
    out: &mut Vec<String>,
) -> Result<(), CliError> {
    let Some(c) = Client::with_id(client) else {
        return Err(CliError::usage(format!(
            "unknown client `{client}`: the ids are {}",
            Client::ids()
        )));
    };
    let machine = Machine::from_env();
    let root = crate::root(cli);
    // the concessions die all the same: an entry that stays must not work
    let revoked = if root.join("grants.db").exists() {
        let grants = open_grants(&root)?;
        let revoked = identity::revoke(&grants, c.id)?;
        engramma_mcp::credential::revoke(&root, c.id)
            .map_err(|e| CliError::internal(e.to_string()))?;
        Some(revoked)
    } else {
        None
    };
    // a client that left the computer may have left its files
    let seen = plan::see(c, &machine).or_else(|| plan::left_behind(c, &machine));
    let Some(seen) = seen else {
        if revoked == Some(identity::Revoked::Yes) {
            if cli.json {
                crate::print_json(&json!({"client":client,"entry":"absent","grants":"revoked"}));
            } else {
                out.push(format!(
                    "disconnected: {client} — client absent, grants revoked"
                ));
            }
            return Ok(());
        }
        return Err(CliError::not_found(c.not_here(&machine)));
    };
    // Revoke first. Even a hung or missing client cannot extend access.
    let removed = plan::remove(&seen, &machine);
    // the hooks of Claude Code go with its entry — and only those of
    // Engramma's; a client that has none says nothing of them
    let hooks_gone = (c.id == hooks::CLIENT).then(|| hooks::remove(&machine));
    let grants_word = match revoked {
        Some(identity::Revoked::Yes) => "revoked",
        Some(identity::Revoked::Nothing) => "held nothing",
        None => "nothing to revoke",
    };
    let actor = format!("mcp:{client}");
    // what became of the hooks: a word for the line, more for the JSON,
    // and a line of their own when they stay
    let hooks_told = hooks_gone.as_ref().map(|gone| match gone {
        Ok(Some(r)) => HooksGone::Removed(r.clone()),
        Ok(None) => HooksGone::Absent,
        Err(f) => HooksGone::Stayed(f.clone()),
    });
    let hooks_stay = matches!(hooks_told, Some(HooksGone::Stayed(_)));
    let hooks_said = |said: &mut Value| {
        if let Some(gone) = &hooks_told {
            gone.said(said);
        }
    };
    let hooks_line = |line: &mut String| {
        if let Some(HooksGone::Removed(r)) = &hooks_told {
            line.push_str(&format!(
                " · hooks removed from {}",
                tilde(&r.file, &machine)
            ));
            if let Some(b) = &r.backup {
                line.push_str(&format!(" (backup: {})", tilde(b, &machine)));
            }
        } else if let Some(HooksGone::Absent) = &hooks_told {
            line.push_str(" · no hooks found");
        }
    };
    let hooks_stay_lines = || -> Vec<String> {
        match &hooks_told {
            Some(HooksGone::Stayed(f)) => {
                let mut out = vec![format!("   ✗ hooks stay: {}", f.why)];
                out.extend(f.by_hand.iter().map(|by_hand| format!("   {by_hand}")));
                out
            }
            _ => Vec::new(),
        }
    };
    match &removed {
        Ok(Some(r)) => {
            let how = if r.how.starts_with("via `") {
                format!("entry removed {}", r.how)
            } else {
                format!("entry removed from {}", r.how)
            };
            let line = format!("disconnected: {client} — {how}");
            if cli.json {
                let mut said = json!({
                    "client": client,
                    "entry": "removed",
                    "how": r.how,
                    "file": r.file.display().to_string(),
                    "backup": r.backup.as_ref().map(|b| b.display().to_string()),
                    "grants": grants_word,
                    "error": serde_json::Value::Null,
                });
                hooks_said(&mut said);
                crate::print_json(&said);
            } else {
                let mut line = line;
                if let Some(b) = &r.backup {
                    line.push_str(&format!(" (backup: {})", tilde(b, &machine)));
                }
                hooks_line(&mut line);
                out.push(format!("{line} · concessions of {actor} {grants_word}"));
                out.extend(hooks_stay_lines());
            }
            if hooks_stay {
                return Err(CliError::internal(format!(
                    "{client} was not disconnected whole: its hooks stay (the lines above say why)"
                )));
            }
            Ok(())
        }
        Ok(None) => {
            if cli.json {
                let mut said = json!({
                    "client": client,
                    "entry": "absent",
                    "grants": grants_word,
                });
                hooks_said(&mut said);
                crate::print_json(&said);
            } else {
                let mut line = format!(
                    "disconnected: {client} — no entry found · concessions of {actor} {grants_word}"
                );
                hooks_line(&mut line);
                out.push(line);
                out.extend(hooks_stay_lines());
            }
            if hooks_stay {
                return Err(CliError::internal(format!(
                    "{client} was not disconnected whole: its hooks stay (the lines above say why)"
                )));
            }
            Ok(())
        }
        Err(f) => {
            if cli.json {
                let mut said = json!({
                    "client": client,
                    "entry": "failed",
                    "grants": grants_word,
                    "error": f.why,
                    "by_hand": f.by_hand,
                });
                hooks_said(&mut said);
                crate::print_json(&said);
            } else {
                out.push(format!(
                    "✗ {client} — not disconnected: {} · concessions of {actor} {grants_word}",
                    f.why
                ));
                if let Some(by_hand) = &f.by_hand {
                    out.push(format!("   {by_hand}"));
                }
                out.extend(hooks_stay_lines());
            }
            Err(CliError::internal(format!(
                "{client} was not disconnected (the line above says why)"
            )))
        }
    }
}

/// What became of the hooks of Claude Code in a `disconnect`.
enum HooksGone {
    /// Taken away: where, and the copy.
    Removed(hooks::Removed),
    /// There were none.
    Absent,
    /// They stay — the file is not one connect can rewrite.
    Stayed(Failure),
}

impl HooksGone {
    /// The word of the JSON, and the rest: only for the client whose
    /// hooks they are, so the JSON of every other client is the one of
    /// always.
    fn said(&self, said: &mut Value) {
        let (word, file, backup, error, by_hand) = match self {
            HooksGone::Removed(r) => (
                "removed",
                Some(r.file.display().to_string()),
                r.backup.as_ref().map(|b| b.display().to_string()),
                None,
                None,
            ),
            HooksGone::Absent => ("absent", None, None, None, None),
            HooksGone::Stayed(f) => ("failed", None, None, Some(f.why.clone()), f.by_hand.clone()),
        };
        said["hooks"] = json!(word);
        said["hooks_file"] = json!(file);
        said["hooks_backup"] = json!(backup);
        said["hooks_error"] = json!(error);
        said["hooks_by_hand"] = json!(by_hand);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry that names a root, or names none.
    fn entry(root: Option<&str>) -> Entry {
        let mut args = vec!["mcp".to_string()];
        if let Some(root) = root {
            args.extend(["--root".to_string(), root.to_string()]);
        }
        Entry {
            command: "/bin/engramma".into(),
            args,
        }
    }

    /// v0.7.1: an entry is of the root served when the root it names is
    /// that root — the same folder under another name (a symlink) is the
    /// same root; a root that is not there is compared as it is written;
    /// and an entry that names no root points at the default one.
    #[test]
    fn an_entry_points_at_the_root_served_or_at_another() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let said = |path: &Path| path.to_str().unwrap(/* t */).to_string();
        let served = dir.path().join("root");
        std::fs::create_dir_all(&served).unwrap(/* t */);
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&served, &alias).unwrap(/* t */);

        assert_eq!(
            points_at(&entry(Some(&said(&served))), &served),
            EntryRoot::Served
        );
        // the same folder through a symlink, on either side
        assert_eq!(
            points_at(&entry(Some(&said(&alias))), &served),
            EntryRoot::Served
        );
        assert_eq!(
            points_at(&entry(Some(&said(&served))), &alias),
            EntryRoot::Served
        );
        // a root written with a `.` in it is the root it names
        let dotted = format!("{}/./root", dir.path().display());
        assert_eq!(points_at(&entry(Some(&dotted)), &served), EntryRoot::Served);
        // another root, there or gone
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap(/* t */);
        assert_eq!(
            points_at(&entry(Some(&said(&other))), &served),
            EntryRoot::Another
        );
        let gone = dir.path().join("gone");
        assert_eq!(
            points_at(&entry(Some(&said(&gone))), &served),
            EntryRoot::Another
        );
        // a root that is not there on either side is compared as written:
        // the same words are the same root
        assert_eq!(
            points_at(&entry(Some(&said(&gone))), &gone),
            EntryRoot::Served
        );

        // an entry that names no root points at the default one
        let default = crate::default_root();
        assert_eq!(entry(None).root(), default);
        assert_eq!(points_at(&entry(None), &default), EntryRoot::Served);
    }

    /// The choices split the list to tick from the already-connected: three
    /// clients, one of them in place, come back as two choices and one name.
    #[test]
    fn choices_split_the_list_from_the_already_connected() {
        let w = Wanted {
            credential_root: None,
            bin: std::path::PathBuf::from("/bin/engramma"),
            head: vec!["mcp".into()],
            cells: vec!["default".into()],
            docs_cells: Vec::new(),
            propose: true,
            distro: None,
        };
        let in_place = |id: &'static str| Current::Found {
            entry: Some(w.entry_for(id)),
            raw: json!({}),
            at: std::path::PathBuf::from("/tmp/entry.json"),
            container: Container::Json(&["mcpServers"]),
        };
        let seen = vec![
            Seen {
                client: Client::with_id("claude-code").unwrap(),
                program: None,
                current: Current::Missing,
                shadows: Vec::new(),
            },
            Seen {
                client: Client::with_id("cursor").unwrap(),
                program: None,
                current: Current::Missing,
                shadows: Vec::new(),
            },
            Seen {
                client: Client::with_id("zcode").unwrap(),
                program: None,
                current: in_place("zcode"),
                shadows: Vec::new(),
            },
        ];
        let (to_pick, already) = choices(&seen, &w);
        assert_eq!(already, ["Z Code"], "already connected, on its own");
        let labels: Vec<&str> = to_pick.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Claude Code", "Cursor"]);
        assert!(
            to_pick.iter().all(|c| c.picked),
            "what is to do starts checked"
        );
    }

    /// `open_cell` only accepts `Propose` or `Confirm`: any other `WritePolicy`
    /// is an internal error, and valid values preserve the rest of the policy.
    #[test]
    fn open_cell_only_accepts_propose_or_confirm() {
        use engramma_core::cell::policy::WritePolicy;

        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path();
        let cells_dir = root.join("cells");
        std::fs::create_dir_all(&cells_dir).unwrap(/* t */);
        let cell_path = cells_dir.join("default.sqlite");
        let cell = engramma_core::Cell::create_unjudged(&cell_path, "default", "test")
            .unwrap(/* t */);
        cell.set_policy(json!({"write": "off", "min_confidence": 0.9}), "test")
            .unwrap(/* t */);
        drop(cell);

        for forbidden in [WritePolicy::Off, WritePolicy::Auto] {
            let err = open_cell(root, "default", forbidden).unwrap_err(/* t */);
            assert_eq!(err.code, 4, "internal error expected: {err}");
        }

        open_cell(root, "default", WritePolicy::Confirm).unwrap(/* t */);
        let cell = engramma_core::Cell::open_as_is(&cell_path).unwrap(/* t */);
        let p = cell.policy_of().unwrap(/* t */);
        assert_eq!(p.write, WritePolicy::Confirm);
        assert!((p.min_confidence - 0.9).abs() < f64::EPSILON);
        drop(cell);

        open_cell(root, "default", WritePolicy::Propose).unwrap(/* t */);
        let cell = engramma_core::Cell::open_as_is(&cell_path).unwrap(/* t */);
        assert_eq!(cell.policy_of().unwrap(/* t */).write, WritePolicy::Propose);
    }
}
