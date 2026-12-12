// SPDX-License-Identifier: Apache-2.0

//! `engramma setup`: the first run, guided — the memory, the assistants,
//! the search model. Each step is complete in itself: interrupted, what is
//! done stays, and a re-run says in one line what is in place.

use crate::connect::{self, Machine, Wanted};
use crate::output::CliError;
use crate::ui;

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
        println!("Download the search model");
        return Err(no_terminal());
    }

    ui::intro(&format!("Engramma {version} — set up"));

    // 1. the memory
    let root_missing = !root.is_dir();
    if root_missing {
        crate::init_root(cli)?;
        connect::open_cell(
            &root,
            "default",
            engramma_core::cell::policy::WritePolicy::Confirm,
        )?;
        ui::step(
            &format!("Your memory · {}  (new)", connect::tilde(&root, &machine)),
            &[
                "Notes live here, on this computer.".to_string(),
                "Assistants read them and propose new ones; you decide what stays.".to_string(),
            ],
        );
    } else {
        let n = default_cell(cli)
            .map(|c| c.note_ids().map(|ids| ids.len()).unwrap_or(0))
            .unwrap_or(0);
        ui::step(
            &format!(
                "Your memory · {}  ({n} notes)",
                connect::tilde(&root, &machine)
            ),
            &[],
        );
    }

    // 2. the assistants
    let cells = vec!["default".to_string()];
    let wanted = Wanted::for_cli(cli, &cells, true)?;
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
                        true,
                    )?
                } else {
                    true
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

    // 4. the model, when the cell has no Ready one and it is not skipped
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

    // 5. the summary
    let (title, lines) = summary_step(&report, hooks_on, model_ready);
    ui::step(&title, &lines);
    ui::outro("Try: engramma app");

    Ok(())
}

/// The step that ends `setup`: the title and the lines under it. With no
/// assistant, it says what to install instead of «Connected 0».
fn summary_step(
    report: &connect::Report,
    hooks_on: bool,
    model_ready: bool,
) -> (String, Vec<String>) {
    let (connected, replaced, up, _) = report.counts();
    let n = connected + replaced + up;
    if n == 0 {
        return (
            "No assistants found".to_string(),
            vec![
                "Install one, then run engramma setup again — or connect another by hand: \
                 engramma mcp --help"
                    .to_string(),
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
    use super::summary_step;
    use crate::connect::Report;
    use std::path::PathBuf;

    fn empty_report() -> Report {
        Report {
            root: PathBuf::from("/h/.engramma"),
            created_root: false,
            binary: PathBuf::from("/bin/engramma"),
            cells: vec!["default".into()],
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
    /// «Connected 0 · hooks off · model …».
    #[test]
    fn with_no_assistant_the_summary_says_what_to_install() {
        let (title, lines) = summary_step(&empty_report(), false, false);
        assert_eq!(title, "No assistants found");
        assert_eq!(lines.len(), 1);
        assert!(
            lines[0].contains("Install one, then run engramma setup again"),
            "{lines:?}"
        );
    }
}
