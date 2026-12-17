// SPDX-License-Identifier: Apache-2.0

//! `engramma setup`: the first run, guided — the memory, the assistants,
//! the search model. Each step is complete in itself: interrupted, what is
//! done stays, and a re-run says in one line what is in place.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::connect::{self, Machine, Wanted};
use crate::output::CliError;
use crate::service;
use crate::ui;
use engramma_core::cell::policy::WritePolicy;

/// `engramma setup`.
pub fn run(cli: &crate::Cli, a: &crate::SetupArgs) -> Result<(), CliError> {
    let version = env!("CARGO_PKG_VERSION");
    let interactive = !a.yes && connect::stdin_is_a_terminal();
    let machine = Machine::from_env();
    let root = crate::root(cli);

    // no terminal to ask on: the steps it would do, and nothing done
    if !a.yes && !interactive {
        println!("Your memory · {}", connect::tilde(&root, &machine));
        println!("Connect the assistants found on this computer");
        println!("Claude Code: add the two hooks");
        println!("Choose where to decide proposals");
        println!("Download the search model");
        println!("Keep Engramma running in the background");
        return Err(no_terminal());
    }

    ui::intro(&format!("Engramma {version} — set up"));

    // 1. the memory
    let root_missing = !root.is_dir();
    let count = engramma_core::Cell::open_as_is(&root.join("cells/default.sqlite"))
        .ok()
        .and_then(|c| c.note_ids().ok())
        .map_or(0, |ids| ids.len());
    ui::step(
        &format!(
            "Your memory · {} ({count} notes)",
            connect::tilde(&root, &machine)
        ),
        &[
            "Read access to default only, including future notes. Clients may use remote models."
                .into(),
            "To select other cells, use engramma connect --cells <names>.".into(),
        ],
    );

    // 2. the assistants
    let cells = vec!["default".to_string()];
    let docs_cells = Vec::new();
    let wanted = Wanted::for_cli(cli, &cells, &docs_cells, a.propose)?;
    if a.propose {
        ui::step(
            "Proposals on default",
            &["Off refuses proposals. Auto can accept without human review.".into()],
        );
    }
    let seen = connect::detect_clients(&machine);
    let report =
        match connect::assistants(cli, &wanted, &machine, &seen, &[], false, interactive, true) {
            Ok(done) => done.report,
            Err(e) if e.message.contains("left the list") => {
                // the person left the list: what is done stays, here is the way on
                ui::outro("Run engramma setup to continue.");
                return Err(e);
            }
            Err(e) => return Err(e),
        };

    if root_missing && !root.is_dir() {
        crate::init_root(cli)?;
    }
    // 3. the hooks of Claude Code, only when it is connected and they are not there
    let mut hooks_on = false;
    if report.connected("claude-code") {
        match connect::hooks::ready(&machine, &wanted) {
            Ok(ready) if ready.changed => {
                let yes = if interactive {
                    confirm(
                        "Claude Code: add the two hooks?",
                        &[
                            "At each session Claude sees your notes' index,".to_string(),
                            "and a fact to remember goes to Engramma, not to its own file memory."
                                .to_string(),
                        ],
                        false,
                    )?
                } else {
                    false
                };
                if yes {
                    connect::hooks::write(&machine, &wanted)
                        .map_err(|f| CliError::internal(f.why))?;
                }
                hooks_on = yes;
            }
            Ok(_) => hooks_on = true,
            Err(_) => {}
        }
    }

    // 4. where to decide proposals, only when setup opened `default` in step 1
    if root_missing
        && a.propose
        && connect::write_of(&root, "default").as_deref() == Some("confirm")
    {
        let choice = if interactive {
            let items = [
                ui::Choice {
                    label: "In the chat".to_string(),
                    hint: Some(
                        "the assistant asks \"Save this?\" right there (recommended)".to_string(),
                    ),
                    picked: true,
                },
                ui::Choice {
                    label: "In the Queue".to_string(),
                    hint: Some("everything waits in the app until you decide".to_string()),
                    picked: false,
                },
                ui::Choice {
                    label: "A reviewer".to_string(),
                    hint: Some("a model decides within limits you set".to_string()),
                    picked: false,
                },
            ];
            select(
                "Where do you decide what your assistants want to remember?",
                &items,
            )?
        } else {
            0
        };
        match choice {
            0 if !interactive => {
                ui::step("Decisions · confirm", &[]);
            }
            1 => {
                connect::open_cell(&root, "default", WritePolicy::Propose)?;
            }
            2 => {
                ui::step(
                    "Decisions · confirm",
                    &[
                        "Set the reviewer and its limits with: engramma policy set write=auto \
                         reviewer=…"
                            .to_string(),
                    ],
                );
            }
            _ => {}
        }
    } else {
        let write = connect::write_of(&root, "default").unwrap_or_else(|| "off".to_string());
        ui::step(&format!("Decisions · {write}"), &[]);
    }
    let write = connect::write_of(&root, "default");

    // 5. the model, when the cell has no Ready one and it is not skipped
    let mut model_ready = false;
    if !a.no_model {
        let cell = default_cell(cli)?;
        let states = cell.models().ok().unwrap_or_default();
        if states
            .iter()
            .any(|m| m.state == engramma_core::ModelState::Ready)
        {
            model_ready = true;
        } else {
            let building = states
                .iter()
                .any(|m| m.state == engramma_core::ModelState::Building);
            let mut have_model = building;
            if !building {
                // no model at all: offer the download
                let spec = engramma_embed::spec::ModelSpec::granite_97m();
                let bytes: u64 = spec.files.iter().map(|f| f.bytes).sum();
                let mb = (bytes as f64 / 1_000_000.0).round() as u64;
                let yes = if interactive {
                    confirm(
                        &format!("Download the search model? (~{mb} MB, once)"),
                        &[
                            "Without it search matches words only; with it, meaning too."
                                .to_string(),
                        ],
                        true,
                    )?
                } else {
                    true
                };
                if yes {
                    let model_root = engramma_embed::spec::model_root();
                    let total: u64 = spec.files.iter().map(|f| f.bytes).sum();
                    let mut progress = ui::progress(total, "Downloading the search model");
                    engramma_embed::pull::pull_progress(
                        &model_root,
                        &spec,
                        crate::model_base().as_deref(),
                        std::time::Duration::from_secs(600),
                        &mut |done, _| progress.set(done),
                    )
                    .map_err(|e| CliError::internal(e.to_string()))?;
                    progress.finish("search model downloaded");
                    crate::use_model(cli, &cell, &spec.id)?;
                    have_model = true;
                }
            }
            // bring the building model to Ready: embed the pending notes, so
            // the search by meaning works without a separate `engramma embed`
            if have_model {
                let total = cell.note_ids().map(|ids| ids.len()).unwrap_or(0);
                if total > 0 {
                    let mut progress = ui::progress(total as u64, "Indexing notes");
                    crate::embed_cell(cli, &cell, false, &mut |done, _| {
                        progress.set(done as u64);
                    })?;
                    progress.finish("indexed");
                } else {
                    crate::embed_cell(cli, &cell, false, &mut |_, _| {})?;
                }
                model_ready = true;
            }
        }
    }

    // 6. the background service
    let mgr = service::manager();
    let background_on = background_step(
        match &mgr {
            Ok(m) => Ok(m.as_ref()),
            Err(e) => Err(e),
        },
        &root,
        service::home_default_root().as_deref(),
        None,
        service::default_log_path(),
        interactive,
        service::INSTALL_WAIT,
    ).map_err(|e| {
        let clients = report.connected_clients().iter().map(|c|c.id).collect::<Vec<_>>().join(", ");
        if clients.is_empty(){e}else{CliError::internal(format!("Background step failed. Configured clients remain: {clients}. Review permissions with engramma grants list. {}",e.message))}
    })?;

    // 7. the summary
    let (title, lines) = summary_step(
        &report,
        hooks_on,
        model_ready,
        write.as_deref(),
        background_on,
    );
    ui::step(&title, &lines);
    ui::outro("Try: engramma app");

    Ok(())
}

/// Step 6 of `setup`: install the background user service when available and
/// accepted, or report why it is unavailable. Parameterized for unit tests.
fn background_step(
    mgr: Result<&dyn service::Manager, &CliError>,
    root: &Path,
    default_root: Option<&Path>,
    binary: Option<&Path>,
    log: Option<PathBuf>,
    interactive: bool,
    timeout: Duration,
) -> Result<bool, CliError> {
    let mgr = match mgr {
        Ok(mgr) => mgr,
        Err(e) => {
            ui::step(
                "Background · not available here",
                std::slice::from_ref(&e.message),
            );
            return Ok(false);
        }
    };
    let label = service::label_with_default(root, default_root);
    if service::is_installed(mgr, &label)? {
        ui::step("Background · on", &[]);
        return Ok(true);
    }
    // A no of before is remembered (`<root>/service.json`): `setup` does not
    // ask again, and `--yes` does not install over it — `engramma service
    // install` is the way back.
    if service::declined(root) {
        ui::step(
            "Background · off",
            &["you declined it before: engramma service install turns it on".to_string()],
        );
        return Ok(false);
    }
    let yes = if interactive {
        confirm(
            "Keep Engramma running in the background?",
            &["It starts when you log in, so the app is always one click away.".to_string()],
            true,
        )?
    } else {
        true
    };
    if !yes {
        // remembered, best effort: this run is a no all the same
        let _ = service::record_declined(root);
        return Ok(false);
    }
    let binary = match binary {
        Some(path) => path.to_path_buf(),
        None => service::current_binary()?,
    };
    let report = service::install_with(mgr, root, &binary, default_root, log, timeout)?;
    if let Some(holder) = report.held_by {
        ui::step(
            "Background · on",
            &[format!(
                "idle: the root is held by pid {holder} (stop it, then engramma app)"
            )],
        );
    } else if !interactive {
        ui::step("Background · on", &[]);
    }
    Ok(true)
}

/// The step that ends `setup`: the title and the lines under it. With no
/// assistant, it says what to install instead of «Connected 0».
fn summary_step(
    report: &connect::Report,
    hooks_on: bool,
    model_ready: bool,
    write: Option<&str>,
    background_on: bool,
) -> (String, Vec<String>) {
    let background = format!("Background: {}", if background_on { "on" } else { "off" });
    let (connected, replaced, up, _) = report.counts();
    let n = connected + replaced + up;
    if n == 0 {
        return (
            "No assistants found".to_string(),
            vec![
                "Install one, then run engramma setup again — or connect another by hand: \
                 engramma mcp --help"
                    .to_string(),
                background,
            ],
        );
    }
    let hooks = if hooks_on { "on" } else { "off" };
    let model = if model_ready {
        "ready"
    } else {
        "not downloaded"
    };
    let title = format!("Connected {n} · hooks {hooks} · model {model}");
    let mut lines = Vec::new();
    if report
        .rows
        .iter()
        .any(|r| r.identity.as_ref().is_some_and(|i| !i.asked.is_empty()))
    {
        lines.push(
            "New requests are waiting in Permissions. Review them before assistants can read."
                .into(),
        );
    }
    if report.propose && matches!(write, Some("confirm" | "propose" | "auto")) {
        let clients = report.connected_clients();
        let width = clients.iter().map(|c| c.name.len() + 1).max().unwrap_or(0);
        for client in clients {
            let line = match write {
                Some("confirm") => connect::chat_line(client),
                Some("propose") => "waits in the Queue",
                Some("auto") => "the reviewer decides; anything doubtful waits in the Queue",
                _ => continue,
            };
            lines.push(format!("{:<width$} {line}", format!("{}:", client.name)));
        }
    }
    lines.push(background);
    if let Some(restart) = report.restart_line() {
        lines.push(restart);
    }
    (title, lines)
}

/// The `default` cell, as `setup` works on it (whatever `--cell` says).
fn default_cell(cli: &crate::Cli) -> Result<engramma_core::Cell, CliError> {
    let path = crate::root(cli).join("cells").join("default.sqlite");
    crate::open_cell_armed(&path)
}

/// No terminal to ask on: the steps were printed, nothing was done.
fn no_terminal() -> CliError {
    CliError::usage(
        "no terminal to ask on, so nothing was written: run again with --yes to set up \
         with the defaults",
    )
}

/// One question of `setup`: Esc and Ctrl-C leave the run, saying how to go
/// on.
fn confirm(prompt: &str, help: &[String], default: bool) -> Result<bool, CliError> {
    match ui::confirm(prompt, help, default) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => {
            ui::outro("Run engramma setup to continue.");
            Err(CliError::usage(""))
        }
        Err(e) => Err(ask_error(e)),
    }
}

/// One single-choice question of `setup`: Esc and Ctrl-C leave the run,
/// saying how to go on.
fn select(prompt: &str, items: &[ui::Choice]) -> Result<usize, CliError> {
    match ui::select(prompt, items) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => {
            ui::outro("Run engramma setup to continue.");
            Err(CliError::usage(""))
        }
        Err(e) => Err(ask_error(e)),
    }
}

/// A terminal error of `setup`, in its own words.
fn ask_error(e: ui::AskError) -> CliError {
    match e {
        ui::AskError::NoTerminal => no_terminal(),
        ui::AskError::Interrupted => CliError::usage("nothing was written: interrupted"),
        ui::AskError::Other(e) => CliError::internal(format!("the terminal: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{background_step, summary_step};
    use crate::connect::Report;
    use crate::output::CliError;
    use crate::service;
    use crate::service::fake::{Call, Fake};
    use std::path::PathBuf;
    use std::time::Duration;

    fn empty_report() -> Report {
        Report {
            root: PathBuf::from("/h/.engramma"),
            created_root: false,
            binary: PathBuf::from("/bin/engramma"),
            cells: vec!["default".into()],
            docs_cells: Vec::new(),
            propose: true,
            dry_run: false,
            closed: Vec::new(),
            opened: Vec::new(),
            will_open: false,
            root_flag: None,
            rows: Vec::new(),
        }
    }

    /// With no assistant found, the summary says what to install instead of
    /// «Connected 0 · hooks off · model …», and still shows Background.
    #[test]
    fn with_no_assistant_the_summary_says_what_to_install() {
        let (title, lines) = summary_step(&empty_report(), false, false, Some("confirm"), false);
        assert_eq!(title, "No assistants found");
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0].contains("Install one, then run engramma setup again"),
            "{lines:?}"
        );
        assert_eq!(lines[1], "Background: off");
    }

    #[test]
    fn summary_step_with_confirm_uses_each_clients_chat_line() {
        let report = Report::with_connected_for_test(&["claude-code", "claude-desktop", "codex"]);
        let (title, lines) = summary_step(&report, true, true, Some("confirm"), true);
        assert_eq!(title, "Connected 3 · hooks on · model ready");
        assert_eq!(
            lines,
            vec![
                "Claude Code:     asks you in the chat",
                "Claude Desktop:  waits in the Queue (it can't ask in the chat)",
                "Codex / ChatGPT: asks in the chat if it can, otherwise the Queue",
                "Background: on",
                "Restart Claude Desktop, Codex / ChatGPT.",
            ]
        );
    }

    #[test]
    fn summary_step_with_propose_says_waits_in_the_queue_for_all() {
        let report = Report::with_connected_for_test(&["claude-code", "claude-desktop", "codex"]);
        let (title, lines) = summary_step(&report, true, false, Some("propose"), false);
        assert_eq!(title, "Connected 3 · hooks on · model not downloaded");
        assert_eq!(
            lines,
            vec![
                "Claude Code:     waits in the Queue",
                "Claude Desktop:  waits in the Queue",
                "Codex / ChatGPT: waits in the Queue",
                "Background: off",
                "Restart Claude Desktop, Codex / ChatGPT.",
            ]
        );
    }

    #[test]
    fn summary_step_with_auto_says_reviewer_decides_for_all() {
        let report = Report::with_connected_for_test(&["claude-code", "claude-desktop", "codex"]);
        let (title, lines) = summary_step(&report, false, true, Some("auto"), true);
        assert_eq!(title, "Connected 3 · hooks off · model ready");
        assert_eq!(
            lines,
            vec![
                "Claude Code:     the reviewer decides; anything doubtful waits in the Queue",
                "Claude Desktop:  the reviewer decides; anything doubtful waits in the Queue",
                "Codex / ChatGPT: the reviewer decides; anything doubtful waits in the Queue",
                "Background: on",
                "Restart Claude Desktop, Codex / ChatGPT.",
            ]
        );
    }

    #[test]
    fn summary_step_with_off_or_unreadable_omits_client_lines() {
        let report = Report::with_connected_for_test(&["claude-code", "claude-desktop"]);
        for write in [Some("off"), None] {
            let (title, lines) = summary_step(&report, false, false, write, false);
            assert_eq!(title, "Connected 2 · hooks off · model not downloaded");
            assert_eq!(
                lines,
                vec!["Background: off", "Restart Claude Desktop."],
                "write={write:?}"
            );
        }
    }

    #[test]
    fn background_step_installs_once_and_handles_unavailable_manager() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path().join("home/.engramma");
        let bin = dir.path().join("bin/engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        std::fs::create_dir_all(bin.parent().unwrap(/* t */)).unwrap(/* t */);
        std::fs::write(&bin, b"").unwrap(/* t */);

        // Unavailable service manager (e.g. WSL without systemd) -> returns false, no error.
        let err = CliError::usage(service::NO_MANAGER_MSG);
        let on = background_step(
            Err(&err),
            &root,
            Some(&root),
            Some(&bin),
            None,
            false,
            Duration::from_millis(50),
        )
        .unwrap(/* t */);
        assert!(!on);

        // Available manager (file-only Fake so no live server is needed): installs on --yes.
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let on1 = background_step(
            Ok(&fake),
            &root,
            Some(&root),
            Some(&bin),
            None,
            false,
            Duration::from_millis(50),
        )
        .unwrap(/* t */);
        assert!(on1);
        assert_eq!(
            fake.calls()
                .iter()
                .filter(|c| matches!(c, Call::Install(_)))
                .count(),
            1
        );

        // Re-running when already installed leaves the service alone.
        let on2 = background_step(
            Ok(&fake),
            &root,
            Some(&root),
            Some(&bin),
            None,
            false,
            Duration::from_millis(50),
        )
        .unwrap(/* t */);
        assert!(on2);
        assert_eq!(
            fake.calls()
                .iter()
                .filter(|c| matches!(c, Call::Install(_)))
                .count(),
            1,
            "second run must not reinstall"
        );
    }
}
