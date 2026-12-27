// SPDX-License-Identifier: Apache-2.0

//! `engramma self uninstall`: take Engramma away, cleanly — the assistants
//! and the hooks, the model, the memory (on an explicit, informed choice),
//! the binary and the receipt. The memory is never touched by `--yes` alone.

use std::path::{Path, PathBuf};

use crate::connect;
use crate::output::CliError;
use crate::service;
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
///
/// Every question comes first, every act after: a Ctrl-C at any question
/// leaves the computer as it was. The export, when chosen, is the first act,
/// and the memory goes only if it succeeded.
pub fn self_uninstall(cli: &crate::Cli, a: &UninstallArgs) -> Result<(), CliError> {
    let root = crate::root(cli);
    let machine = connect::Machine::from_env();
    let interactive = !a.yes && connect::stdin_is_a_terminal();

    // 0. inspect the background service (if a manager is available)
    let service_mgr = service::manager().ok();
    let service_label = service::label(&root);
    let service_state = service_mgr
        .as_ref()
        .and_then(|m| m.state(&service_label).ok())
        .unwrap_or(service::State::Absent);
    let service_installed = service_mgr
        .as_ref()
        .is_some_and(|m| service::is_installed(m.as_ref(), &service_label).unwrap_or(false));

    // 1. the app or the sync, running on this root: refuse, touch nothing.
    //    When the root is held by the background service itself (its state()
    //    pid matches serve.json), uninstall stops it below instead of refusing.
    if let Some(pid) = foreign_serve_pid(&root, service_state) {
        let lines = vec![format!(
            "engramma serve is running on this memory (pid {pid}): stop it first."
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

    // 2. the questions — nothing is touched until the last one is answered
    let plan = plan_lines(a, service_installed);
    if interactive && !ask("Uninstall Engramma?", &plan, false)? {
        return Ok(());
    }
    let remove_model = if a.keep_model {
        false
    } else if interactive {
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
    let mut delete_memory = if a.delete_memory {
        true
    } else if interactive {
        ask("Delete your memory too?", &[], false)?
    } else {
        false // `--yes` alone never deletes the memory
    };
    let mut export_to: Option<PathBuf> = None;
    if delete_memory {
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
        if interactive {
            let mut warning =
                vec!["This deletes your memory, and it cannot be undone.".to_string()];
            warning.extend(lines.iter().cloned());
            ui::warning("This deletes your memory", &warning);
            let dir = export_dir(&machine);
            let shown = connect::tilde(&dir, &machine);
            if ask(
                "Export it first?",
                &[format!("Into {shown}, one folder per cell, as Markdown.")],
                true,
            )? {
                export_to = Some(dir);
            }
            delete_memory = match ui::typed("Type delete to delete your memory", "delete")
                .map_err(uninstall_error)?
            {
                Some(word) => word,
                None => return Err(interrupted()),
            };
        } else {
            for line in &lines {
                println!("{line}");
            }
        }
    }

    // 3. the export, first of the acts: if it fails, nothing else happens
    if let Some(dir) = &export_to {
        let written = export_cells(&root, dir)?;
        let line = format!(
            "Exported {written} note{} to {}",
            if written == 1 { "" } else { "s" },
            connect::tilde(dir, &machine)
        );
        ui::step(&line, &[]);
    }

    // 3b. the background service (and on macOS and Windows, its log folder): first act after export
    let service_removed = remove_service_with(
        service_mgr.as_deref(),
        &service_label,
        service_installed,
        service::log_dir().as_deref(),
    )?;
    if service_removed {
        say(interactive, "Removed the background service");
    }

    // 3c. a memory somebody is using is found out now, while the assistants
    // still have their entries and their keys
    if delete_memory && cfg!(windows) {
        let aside = put_aside(&root)?;
        std::fs::rename(&aside, &root).map_err(|e| {
            CliError::internal(format!(
                "the memory is whole, at {}: it could not go back to {} ({e})",
                aside.display(),
                root.display()
            ))
        })?;
    }

    // 4. disconnect every assistant, whatever root its entry points at
    let other_roots = connect::other_roots(&machine, &root);
    // their lines are gathered, then told as one step on the stream of the
    // prompts — not printed between them by disconnect itself
    let mut told = Vec::new();
    let mut failed: Vec<(&str, String)> = Vec::new();
    for id in connect::client_ids() {
        match connect::disconnect_into(cli, id, &mut told) {
            Ok(()) => {}
            Err(e) if e.code == 3 => {} // not on this computer
            Err(e) => failed.push((id, e.message)),
        }
    }
    if interactive {
        let lines = disconnect_lines(&told);
        if lines.is_empty() {
            ui::step("No assistant was connected", &[]);
        } else {
            ui::step("Disconnected", &lines);
        }
        for (id, why) in &failed {
            ui::warning(
                &format!("{id} was not disconnected"),
                std::slice::from_ref(why),
            );
        }
    } else {
        for line in &told {
            println!("{line}");
        }
        for (id, why) in &failed {
            eprintln!("{id} was not disconnected: {why}");
        }
    }

    // 5. the model
    if remove_model {
        let model_root = engramma_embed::spec::model_root();
        if model_root.exists() {
            remove_tree(&model_root)?;
        }
    }

    // 6. the memory — this root alone
    let mut memory_gone = false;
    if delete_memory {
        remove_tree(&root)?;
        memory_gone = true;
    } else {
        let line = format!(
            "Your memory stays at {} — a future install finds it again.",
            connect::tilde(&root, &machine)
        );
        say(interactive, &line);
    }
    for other in &other_roots {
        say(
            interactive,
            &format!("not touched: {other} — engramma --root {other} self uninstall"),
        );
    }

    // 7. the binary and the receipt, last; when it stays, the outro still
    // says what went, and the error says why the binary did not
    let binary = remove_binary_and_receipt();

    // 8. the outro: what went, as it went
    let done = outro_line(
        service_removed,
        &failed.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        remove_model,
        memory_gone,
        binary.is_ok(),
    );
    if interactive {
        ui::outro(&done);
    } else {
        println!("{done}");
    }
    binary
}

/// Returns `Some(pid)` if a live `serve` NOT owned by the background service
/// holds `root`. When `serve.json` matches the service's own pid, returns
/// `None` so `self uninstall` stops the service itself instead of refusing.
fn foreign_serve_pid(root: &Path, service_state: service::State) -> Option<u32> {
    let serving = crate::serve::discovery::live(root)?;
    match service_state {
        service::State::Running { pid } if pid == serving.pid => None,
        _ => Some(serving.pid),
    }
}

/// Stop/uninstall the background service when installed, and remove the
/// log directory of the service (`service::log_dir`) if present. Returns
/// whether a service unit was uninstalled.
fn remove_service_with(
    mgr: Option<&dyn service::Manager>,
    label: &str,
    service_installed: bool,
    log_dir: Option<&Path>,
) -> Result<bool, CliError> {
    let mut removed = false;
    if service_installed && let Some(mgr) = mgr {
        mgr.uninstall(label)?;
        removed = true;
    }
    if let Some(dir) = log_dir {
        service::remove_dir_if_exists(dir)?;
    }
    Ok(removed)
}

/// Remove a folder, whole. On Windows a file another program holds cannot be
/// removed, and stopping there would leave half a memory: the folder is put
/// aside first.
fn remove_tree(dir: &Path) -> Result<(), CliError> {
    if !cfg!(windows) {
        return std::fs::remove_dir_all(dir)
            .map_err(|e| CliError::internal(format!("{}: {e}", dir.display())));
    }
    let aside = put_aside(dir)?;
    std::fs::remove_dir_all(&aside).map_err(|e| {
        CliError::internal(format!(
            "{} is removed in part only ({e}): remove what is left by hand",
            aside.display()
        ))
    })
}

/// Rename a folder beside itself, which Windows refuses while anything in it
/// is open: either nobody is using it, or nothing of it was touched.
fn put_aside(dir: &Path) -> Result<PathBuf, CliError> {
    let mut name = dir.as_os_str().to_os_string();
    name.push(format!(".removing-{}", std::process::id()));
    let aside = PathBuf::from(name);
    std::fs::rename(dir, &aside).map_err(|e| {
        CliError::internal(format!(
            "{} is in use, nothing in it was removed ({e}): close the assistants, then run \
             `engramma self uninstall` again",
            dir.display()
        ))
    })?;
    Ok(aside)
}

/// The final summary line: what was removed, in order.
fn outro_line(
    service_removed: bool,
    stayed: &[&str],
    remove_model: bool,
    memory_gone: bool,
    binary_removed: bool,
) -> String {
    let assistants = if stayed.is_empty() {
        "the assistants and their hooks".to_string()
    } else {
        format!("the assistants and their hooks (not {})", stayed.join(", "))
    };
    let mut gone = Vec::new();
    if service_removed {
        gone.push("the background service");
    }
    gone.push(assistants.as_str());
    if remove_model {
        gone.push("the model");
    }
    if memory_gone {
        gone.push("the memory");
    }
    if binary_removed {
        gone.push("the binary");
    }
    format!("Removed: {}", gone.join(", "))
}

/// The lines of `disconnect`, as the lines of one step: the step's title
/// already says "Disconnected", so the word goes from each line; the lines
/// under a client keep their indent, so they stay under it.
fn disconnect_lines(told: &[String]) -> Vec<String> {
    told.iter()
        .map(|line| {
            line.strip_prefix("disconnected: ")
                .unwrap_or(line)
                .to_string()
        })
        .collect()
}

/// One line: a step in the terminal, a plain line otherwise.
fn say(interactive: bool, line: &str) {
    if interactive {
        ui::step(line, &[]);
    } else {
        println!("{line}");
    }
}

/// The plan, in the lines of the one confirmation.
fn plan_lines(a: &UninstallArgs, has_service: bool) -> Vec<String> {
    let mut plan = Vec::new();
    if has_service {
        plan.push("Stop and remove the background service.".to_string());
    }
    plan.push("Disconnect every assistant and take the hooks away.".to_string());
    if !a.keep_model {
        plan.push("Remove the search model.".to_string());
    }
    if a.delete_memory {
        plan.push("Delete your memory.".to_string());
    } else {
        plan.push("Your memory stays, unless you choose otherwise.".to_string());
    }
    plan.push("Remove the binary and its install receipt.".to_string());
    plan
}

/// One question. Esc and Ctrl-C stop the whole uninstall: nothing is
/// touched before the last answer.
fn ask(prompt: &str, help: &[String], default: bool) -> Result<bool, CliError> {
    match ui::confirm(prompt, help, default) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Err(interrupted()),
        Err(e) => Err(uninstall_error(e)),
    }
}

fn interrupted() -> CliError {
    CliError::usage("nothing was touched: interrupted")
}

/// A terminal error of `self uninstall`, in its own words.
fn uninstall_error(e: ui::AskError) -> CliError {
    match e {
        ui::AskError::NoTerminal => CliError::usage("no terminal to ask on: run again with --yes"),
        ui::AskError::Interrupted => interrupted(),
        ui::AskError::Other(e) => CliError::internal(format!("the terminal: {e}")),
    }
}

/// Where the export goes: `~/engramma-export`, or `-2`, `-3`… when that
/// folder is already there — an earlier export is never written over.
fn export_dir(machine: &connect::Machine) -> PathBuf {
    let home = machine.home.clone().unwrap_or_else(|| PathBuf::from("."));
    let first = home.join("engramma-export");
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| home.join(format!("engramma-export-{n}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Export every cell of the root into `<dir>/<cell>`. Any error — a cell
/// that does not open, a note that is not written — fails the whole export,
/// so the memory is not deleted on a partial copy. Returns the notes written.
fn export_cells(root: &Path, dir: &Path) -> Result<usize, CliError> {
    let failed = |what: String| {
        CliError::internal(format!(
            "the export failed ({what}): nothing was deleted or disconnected"
        ))
    };
    let mut written = 0;
    for name in cell_names(root) {
        let path = root.join("cells").join(format!("{name}.sqlite"));
        let cell = crate::open_cell_armed(&path).map_err(|e| failed(e.message))?;
        let s = engramma_core::port::export(&cell, &dir.join(&name))
            .map_err(|e| failed(format!("{name}: {e}")))?;
        if let Some(first) = s.errors.first() {
            return Err(failed(format!("{name}: {first}")));
        }
        written += s.written;
    }
    Ok(written)
}

/// The cell names of a root, from `<root>/cells/*.sqlite`, sorted.
fn cell_names(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root.join("cells")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".sqlite").map(str::to_string)
        })
        .collect();
    names.sort();
    names
}

/// Whether another process holds `<root>/sync.lock`: asked of the lock
/// itself, on every system (`std::fs::File::try_lock`), and taken for an
/// instant when nobody does. No file: nobody. Any other failure to open it
/// or to take it is "occupied" — in doubt the memory stays.
fn sync_running(root: &Path) -> bool {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(root.join("sync.lock"));
    match file {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
        Ok(file) => match file.try_lock() {
            // free: the lock goes with the handle, at the end of the arm
            Ok(()) => false,
            // on Windows the lock is mandatory — the pid cannot be read
            // while it is held, and nobody needs it to know it is
            Err(_) => true,
        },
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
    remove_programs(&exe)?;
    if let Some(receipt) = receipt_path() {
        let _ = std::fs::remove_file(&receipt);
    }
    Ok(())
}

/// The program, or why it stays: the receipt stays with it then.
#[cfg(not(windows))]
fn remove_programs(exe: &Path) -> Result<(), CliError> {
    match std::fs::remove_file(exe) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(CliError::internal(format!(
            "the binary stays: {}: {e}",
            exe.display()
        ))),
        _ => Ok(()),
    }
}

/// On Windows the two programs, and what an update may have left. This one
/// is running: it is put aside now, and goes when it ends.
#[cfg(windows)]
fn remove_programs(exe: &Path) -> Result<(), CliError> {
    let stays = |path: &Path, e: std::io::Error| {
        CliError::internal(format!("the binary stays: {}: {e}", path.display()))
    };
    let background = exe.with_file_name(super::swap::PROGRAMS[0]);
    match super::swap::patiently(|| std::fs::remove_file(&background)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(stays(&background, e));
        }
        _ => {}
    }
    let _ = std::fs::remove_dir_all(exe.with_file_name(super::swap::STAGE));
    // out of its name first: an assistant that still runs it would keep it
    let aside = exe.with_file_name(".engramma-removed.exe");
    let _ = std::fs::remove_file(&aside);
    super::swap::rename(exe, &aside).map_err(|e| stays(exe, e))?;
    let _ = self_replace::self_delete_at(&aside);
    Ok(())
}

/// Where the release installer leaves its receipt, as axoupdater reads it
/// (0.10, `receipt.rs`): under `$XDG_CONFIG_HOME` when it is set, else
/// under the home's `.config` on Unix — and under `%LOCALAPPDATA%` on
/// Windows, where neither `$HOME` nor `.config` is looked at. The first of
/// the two that is there.
pub(super) fn receipt_path() -> Option<PathBuf> {
    let xdg = std::env::var("XDG_CONFIG_HOME").ok().map(PathBuf::from);
    let own = if cfg!(windows) {
        std::env::var("LOCALAPPDATA").ok().map(PathBuf::from)
    } else {
        crate::platform::home_dir().map(|home| home.join(".config"))
    };
    [xdg, own]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("engramma-cli").join("engramma-cli-receipt.json"))
        .find(|receipt| receipt.is_file())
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
    out.push(format!("{} on disk", size(s.bytes)));
    out
}

/// A size in words: KB under one MB, whole MB from there.
fn size(bytes: u64) -> String {
    if bytes < 1_000_000 {
        format!("{} KB", bytes.div_ceil(1_000).max(1))
    } else {
        format!("{} MB", bytes / 1_000_000)
    }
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
    for name in cell_names(root) {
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
    use super::{CellSummary, MemorySummary, disconnect_lines, summary_lines};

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

    #[test]
    fn the_disconnect_lines_lose_the_word_and_keep_their_indent() {
        let told = vec![
            "disconnected: claude-code — entry removed via `claude mcp remove`".to_string(),
            "   ✗ hooks stay: the file is not JSON".to_string(),
            "✗ cursor — not disconnected: read-only".to_string(),
        ];
        assert_eq!(
            disconnect_lines(&told),
            vec![
                "claude-code — entry removed via `claude mcp remove`",
                "   ✗ hooks stay: the file is not JSON",
                "✗ cursor — not disconnected: read-only",
            ]
        );
    }

    #[test]
    fn a_small_memory_is_not_zero_mb() {
        assert_eq!(super::size(0), "1 KB");
        assert_eq!(super::size(48_213), "49 KB");
        assert_eq!(super::size(2_400_000), "2 MB");
    }

    #[test]
    fn export_cells_writes_every_note_before_anything_goes() {
        use engramma_core::format::{At, NoteType};
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* test-only */);
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("cells")).unwrap(/* test-only */);
        let cell = engramma_core::Cell::create_unjudged(
            &root.join("cells").join("default.sqlite"),
            "default",
            "t",
        )
        .unwrap(/* test-only */);
        let note = crate::build_note(
            engramma_core::id::new_ulid().unwrap(/* test-only */),
            At(time::OffsetDateTime::now_utc()),
            "the boiler is serviced in March".into(),
            NoteType::Fact,
            None,
            Vec::new(),
            None,
            None,
            "t",
            engramma_core::Confidence::Stated,
        );
        cell.put_note(&note, "t").unwrap(/* test-only */);
        drop(cell);
        let out = tmp.path().join("engramma-export");
        let written = super::export_cells(&root, &out).unwrap(/* test-only */);
        assert_eq!(written, 1);
        let files: Vec<_> = walkdir(&out.join("default"));
        assert_eq!(files.len(), 1, "{files:?}");
        let text = std::fs::read_to_string(&files[0]).unwrap(/* test-only */);
        assert!(text.contains("the boiler is serviced in March"), "{text}");
    }

    #[test]
    fn export_cells_excludes_service_json() {
        use engramma_core::format::{At, NoteType};
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* test-only */);
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("cells")).unwrap(/* test-only */);
        let cell = engramma_core::Cell::create_unjudged(
            &root.join("cells").join("default.sqlite"),
            "default",
            "t",
        )
        .unwrap(/* test-only */);
        let note = crate::build_note(
            engramma_core::id::new_ulid().unwrap(/* test-only */),
            At(time::OffsetDateTime::now_utc()),
            "Claudio prefers tea in the morning".into(),
            NoteType::Fact,
            None,
            Vec::new(),
            None,
            None,
            "t",
            engramma_core::Confidence::Stated,
        );
        cell.put_note(&note, "t").unwrap(/* test-only */);
        drop(cell);

        crate::service::record_declined(&root).unwrap(/* test-only */);
        assert!(root.join(crate::service::PREF_FILE).exists());

        let out = tmp.path().join("engramma-export");
        let written = super::export_cells(&root, &out).unwrap(/* test-only */);
        assert_eq!(written, 1);

        let all = walk_all(&out);
        assert!(
            !all.iter().any(|p| p
                .file_name()
                .is_some_and(|n| n == crate::service::PREF_FILE)),
            "service.json must never enter the export: {all:?}"
        );
    }

    fn walk_all(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk_all(&p));
            } else {
                out.push(p);
            }
        }
        out
    }

    fn walkdir(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walkdir(&p));
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
        out
    }

    #[test]
    fn foreign_serve_pid_allows_the_service_itself_and_refuses_manual_serve() {
        use crate::serve::discovery::{self, Discovery};
        use crate::service::State;
        use std::net::{IpAddr, Ipv4Addr, TcpListener};

        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = tmp.path();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let port = listener.local_addr().unwrap(/* t */).port();
        let mine = std::process::id();
        let about = Discovery::starting(IpAddr::V4(Ipv4Addr::LOCALHOST), port, "a".repeat(64));
        discovery::write(root, &about).unwrap(/* t */);

        // When the service itself holds the root (matching pid), no refusal.
        assert_eq!(
            super::foreign_serve_pid(root, State::Running { pid: mine }),
            None
        );
        // When the service is absent, stopped, or has another pid -> refuses.
        assert_eq!(super::foreign_serve_pid(root, State::Absent), Some(mine));
        assert_eq!(super::foreign_serve_pid(root, State::Stopped), Some(mine));
        assert_eq!(
            super::foreign_serve_pid(
                root,
                State::Running {
                    pid: mine.wrapping_add(1).max(1)
                }
            ),
            Some(mine)
        );

        drop(listener);
        assert_eq!(super::foreign_serve_pid(root, State::Absent), None);
    }

    #[test]
    fn plan_and_outro_include_the_background_service_when_present() {
        let args = super::UninstallArgs {
            yes: false,
            delete_memory: false,
            keep_model: false,
        };
        let with_svc = super::plan_lines(&args, true);
        assert_eq!(with_svc[0], "Stop and remove the background service.");
        let without_svc = super::plan_lines(&args, false);
        assert!(!without_svc.iter().any(|l| l.contains("background service")));

        assert_eq!(
            super::outro_line(true, &[], true, false, true),
            "Removed: the background service, the assistants and their hooks, the model, the binary"
        );
        assert_eq!(
            super::outro_line(false, &[], true, false, true),
            "Removed: the assistants and their hooks, the model, the binary"
        );
    }

    #[test]
    fn remove_service_uninstalls_unit_and_removes_log_dir() {
        use crate::service::fake::{Call, Fake};
        use crate::service::{DEFAULT_LABEL, Manager as _, State, Unit};

        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let fake = Fake::new(tmp.path().join("services"));
        let log_dir = tmp.path().join("Library/Logs/Engramma");
        std::fs::create_dir_all(&log_dir).unwrap(/* t */);
        std::fs::write(log_dir.join("serve.log"), "serve: listening\n").unwrap(/* t */);

        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: std::path::PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: Some(log_dir.join("serve.log")),
        })
        .unwrap(/* t */);

        let removed = super::remove_service_with(Some(&fake), DEFAULT_LABEL, true, Some(&log_dir))
                .unwrap(/* t */);
        assert!(removed);
        assert_eq!(fake.state(DEFAULT_LABEL).unwrap(/* t */), State::Absent);
        assert!(!log_dir.exists(), "log dir removed with self uninstall");
        assert!(
            fake.calls()
                .iter()
                .any(|c| matches!(c, Call::Uninstall(l) if l == DEFAULT_LABEL))
        );
    }
}
