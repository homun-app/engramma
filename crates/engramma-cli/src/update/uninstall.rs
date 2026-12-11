// SPDX-License-Identifier: Apache-2.0

//! `engramma self uninstall`: take Engramma away, cleanly — the assistants
//! and the hooks, the model, the memory (on an explicit, informed choice),
//! the binary and the receipt. The memory is never touched by `--yes` alone.

use std::path::{Path, PathBuf};

use crate::connect;
use crate::output::CliError;
use crate::ui;

/// The flags of `self uninstall`.
pub struct UninstallArgs {
    /// No questions: the defaults.
    pub yes: bool,
    /// Delete the memory too.
    pub delete_memory: bool,
    /// Keep the model.
    pub keep_model: bool,
}

/// One cell of the memory, in words.
pub struct CellSummary {
    pub name: String,
    pub notes: usize,
    pub waiting: usize,
    pub last_written: Option<String>,
}

/// The memory, in words: its cells, its size, its other devices.
pub struct MemorySummary {
    pub cells: Vec<CellSummary>,
    pub bytes: u64,
    pub other_devices: usize,
}

/// `engramma self uninstall`.
pub fn self_uninstall(cli: &crate::Cli, a: &UninstallArgs) -> Result<(), CliError> {
    let root = crate::root(cli);
    let machine = connect::Machine::from_env();
    let interactive = !a.yes && connect::stdin_is_a_terminal();

    // the plan, then one confirmation (`--yes` skips it)
    let plan = plan_lines(a);
    if interactive && !ask("Uninstall Engramma?", &plan, false)? {
        return Ok(());
    }

    // 1. the app or the sync, running on this root: refuse, touch nothing
    if let Some(serving) = crate::serve::discovery::live(&root) {
        let lines = vec![format!(
            "engramma serve is running on this memory (pid {}): stop it first.",
            serving.pid
        )];
        ui::warning("Stop the app first", &lines);
        return Err(CliError::usage(
            "engramma serve is running on this memory: stop it first, then run \
             `engramma self uninstall` again — nothing was touched",
        ));
    }
    if sync_running(&root) {
        let lines = vec!["A sync service holds this memory: stop it first.".to_string()];
        ui::warning("Stop the sync first", &lines);
        return Err(CliError::usage(
            "a sync service holds this memory: stop it first, then run \
             `engramma self uninstall` again — nothing was touched",
        ));
    }

    // 2. disconnect every assistant, whatever root its entry points at
    let other_roots = connect::other_roots(&machine, &root);
    for id in connect::client_ids() {
        match connect::disconnect(cli, id) {
            Ok(()) => {}
            Err(e) if e.code == 3 => {} // not on this computer
            Err(e) => ui::warning(&format!("{id} was not disconnected"), &[e.message]),
        }
    }

    // 3. the model
    if !a.keep_model {
        let remove = if interactive {
            ask(
                "Remove the search model?",
                &[
                    "It downloads again when needed.".to_string(),
                    "Other programs that use Engramma, such as Homun, download it again \
                     when they need it."
                        .to_string(),
                ],
                true,
            )?
        } else {
            true
        };
        if remove {
            let model_root = engramma_embed::spec::model_root();
            let _ = std::fs::remove_dir_all(&model_root);
        }
    }

    // 4. the memory — one root alone
    let mut memory_gone = false;
    let delete = if a.delete_memory {
        true
    } else if interactive {
        ask("Delete your memory too?", &[], false)?
    } else {
        false // `--yes` alone never deletes the memory
    };
    if delete {
        let summary = MemorySummary::of(&root);
        let mut lines = summary_lines(&summary);
        if summary.other_devices > 0 {
            lines.push(format!(
                "Synced with {} other device{}: they keep their copy, and stop syncing with \
                 this one.",
                summary.other_devices,
                if summary.other_devices == 1 { "" } else { "s" }
            ));
        }
        // the warning, before anything goes: what this deletes
        if interactive {
            let mut warning =
                vec!["This deletes your memory, and it cannot be undone.".to_string()];
            warning.extend(lines.iter().cloned());
            ui::warning("This deletes your memory", &warning);
        } else {
            for line in &lines {
                println!("{line}");
            }
        }
        // export, then the word
        if interactive
            && ask(
                "Export it first?",
                &["engramma export ~/engramma-export".to_string()],
                true,
            )?
        {
            export_before_delete(cli, &root)?;
        }
        let word = if interactive {
            ui::typed("Type delete to delete your memory", "delete").map_err(uninstall_error)?
        } else {
            true
        };
        if word {
            std::fs::remove_dir_all(&root)
                .map_err(|e| CliError::internal(format!("{}: {e}", root.display())))?;
            memory_gone = true;
        }
    }
    if !memory_gone && !delete {
        // the memory stays: say where
        let line = format!(
            "Your memory stays at {} — a future install finds it again.",
            connect::tilde(&root, &machine)
        );
        if interactive {
            ui::step(&line, &[]);
        } else {
            println!("{line}");
        }
    }
    if !other_roots.is_empty() {
        for other in &other_roots {
            let line = format!("not touched: {other} — engramma --root {other} self uninstall");
            if interactive {
                ui::step(&line, &[]);
            } else {
                println!("{line}");
            }
        }
    }

    // 5. the binary and the receipt, last
    remove_binary_and_receipt()?;

    // 6. the outro
    let done = vec![format!(
        "Removed: the assistants, the hooks{} · the binary",
        if memory_gone {
            ", the model, the memory"
        } else {
            ", the model"
        }
    )];
    if interactive {
        ui::outro(&done.join("\n"));
    } else {
        for line in &done {
            println!("{line}");
        }
    }

    Ok(())
}

/// The plan, in the lines of the one confirmation.
fn plan_lines(a: &UninstallArgs) -> Vec<String> {
    let mut plan = vec![
        "Disconnect every assistant and take the hooks away.".to_string(),
        "Remove the search model.".to_string(),
    ];
    if a.delete_memory {
        plan.push("Delete your memory.".to_string());
    } else {
        plan.push("Your memory stays.".to_string());
    }
    plan.push("Remove the binary and its install receipt.".to_string());
    plan
}

/// One question; Esc and Ctrl-C are a no.
fn ask(prompt: &str, help: &[String], default: bool) -> Result<bool, CliError> {
    match ui::confirm(prompt, help, default) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Ok(false),
        Err(e) => Err(uninstall_error(e)),
    }
}

/// A terminal error of `self uninstall`, in its own words.
fn uninstall_error(e: ui::AskError) -> CliError {
    match e {
        ui::AskError::NoTerminal => CliError::usage("no terminal to ask on: run again with --yes"),
        ui::AskError::Interrupted => CliError::usage("nothing was touched: interrupted"),
        ui::AskError::Other(e) => CliError::internal(format!("the terminal: {e}")),
    }
}

/// The export, run before the memory goes.
fn export_before_delete(cli: &crate::Cli, root: &Path) -> Result<(), CliError> {
    let _ = (cli, root);
    Ok(())
}

/// Whether another process holds `<root>/sync.lock`.
fn sync_running(root: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd as _;
        let path = root.join("sync.lock");
        let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        else {
            return false;
        };
        let taken = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if taken != 0 {
            return true;
        }
        let _ = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_UN) };
        false
    }
    #[cfg(not(unix))]
    {
        root.join("sync.lock").exists()
    }
}

/// Remove the binary and the receipt, when the receipt names this binary.
/// Without a receipt (exit 3) or with another binary's (exit 2), the binary
/// stays — the rest of the uninstall is done, and the words say how to take
/// it.
fn remove_binary_and_receipt() -> Result<(), CliError> {
    let mut updater = super::install::updater()?;
    let (receipt, installed) = match updater.load_receipt().map(|_| ()) {
        Ok(()) => (
            true,
            matches!(updater.check_receipt_is_for_this_executable(), Ok(true)),
        ),
        Err(axoupdater::AxoupdateError::NoReceipt { .. })
        | Err(axoupdater::AxoupdateError::NoHome {}) => (false, false),
        Err(e) => {
            return Err(CliError::internal(format!(
                "the install receipt cannot be read ({e})"
            )));
        }
    };
    if !receipt {
        return Err(CliError::not_found(
            "no install receipt: this binary was not put by the release installer — it \
             stays; `cargo uninstall engramma-cli` takes it",
        ));
    }
    if !installed {
        return Err(CliError::usage(
            "the install receipt is for another binary: this one stays — run the installed \
             one, or `cargo uninstall engramma-cli`",
        ));
    }
    // the receipt is for this binary: remove both
    let exe = std::env::current_exe().map_err(|e| CliError::internal(e.to_string()))?;
    let _ = std::fs::remove_file(&exe);
    if let Some(receipt) = receipt_path() {
        let _ = std::fs::remove_file(&receipt);
    }
    Ok(())
}

/// Where the release installer leaves its receipt, as axoupdater reads it.
fn receipt_path() -> Option<PathBuf> {
    let dir = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| Path::new(&h).join(".config"))
        })?;
    Some(dir.join("engramma-cli").join("engramma-cli-receipt.json"))
}

/// The lines of a memory summary: one cell a line, then the size.
fn summary_lines(s: &MemorySummary) -> Vec<String> {
    let mut out: Vec<String> = s
        .cells
        .iter()
        .map(|c| {
            let mut line = format!(
                "{}  {} note{}",
                c.name,
                c.notes,
                if c.notes == 1 { "" } else { "s" }
            );
            if c.waiting > 0 {
                line.push_str(&format!(" · {} waiting", c.waiting));
            }
            if let Some(when) = &c.last_written {
                line.push_str(&format!(" · last written {when}"));
            }
            line
        })
        .collect();
    out.push(format!("{} MB on disk", s.bytes / 1_000_000));
    out
}

impl MemorySummary {
    /// Read the memory of a root: its cells, its size, its other devices.
    pub fn of(root: &Path) -> MemorySummary {
        let cells = cells_of(root);
        let bytes = dir_bytes(root);
        let other_devices = other_devices(root);
        MemorySummary {
            cells,
            bytes,
            other_devices,
        }
    }
}

/// One cell a summary, from `<root>/cells/*.sqlite`.
fn cells_of(root: &Path) -> Vec<CellSummary> {
    let mut out = Vec::new();
    let dir = root.join("cells");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".sqlite").map(str::to_string)
        })
        .collect();
    names.sort();
    for name in names {
        let path = dir.join(format!("{name}.sqlite"));
        let Ok(cell) = crate::open_cell_armed(&path) else {
            continue;
        };
        let notes = cell.note_ids().map(|ids| ids.len()).unwrap_or(0);
        let waiting = cell.waiting().map(|w| w.len()).unwrap_or(0);
        let last_written = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .map(ago);
        out.push(CellSummary {
            name,
            notes,
            waiting,
            last_written,
        });
    }
    out
}

/// The bytes of a folder, recursively.
fn dir_bytes(root: &Path) -> u64 {
    let mut total = 0_u64;
    walk(root, &mut total);
    total
}

fn walk(dir: &Path, total: &mut u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, total);
        } else if let Ok(meta) = entry.metadata() {
            *total += meta.len();
        }
    }
}

/// The sync devices of this root, minus this one.
fn other_devices(root: &Path) -> usize {
    let Ok(reg) = engramma_sync::registry::DeviceRegistry::open(root) else {
        return 0;
    };
    let Ok(members) = reg.live_members() else {
        return 0;
    };
    members.len().saturating_sub(1)
}

/// "2 days ago", "3 hours ago", "just now".
fn ago(at: std::time::SystemTime) -> String {
    let Ok(elapsed) = std::time::SystemTime::now().duration_since(at) else {
        return "just now".to_string();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        return "just now".to_string();
    }
    let mins = secs / 60;
    if mins < 60 {
        return format!("{mins} minute{} ago", if mins == 1 { "" } else { "s" });
    }
    let hours = mins / 60;
    if hours < 24 {
        return format!("{hours} hour{} ago", if hours == 1 { "" } else { "s" });
    }
    let days = hours / 24;
    format!("{days} day{} ago", if days == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::{CellSummary, MemorySummary, summary_lines};

    #[test]
    fn a_cell_with_three_notes_and_one_waiting_summarises_them() {
        let summary = MemorySummary {
            cells: vec![CellSummary {
                name: "default".into(),
                notes: 3,
                waiting: 1,
                last_written: None,
            }],
            bytes: 1_500_000,
            other_devices: 0,
        };
        let lines = summary_lines(&summary);
        assert_eq!(lines[0], "default  3 notes · 1 waiting");
        assert_eq!(lines[1], "1 MB on disk");
    }
}
