// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: what `connect` says — the lines a person reads and the stable
//! JSON, from one model. English, as every surface.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::clients::Client;
use super::detect::{Machine, tilde};
use super::entry::{Entry, NAME, shell_word};
use super::hooks;
use super::identity::Identity;
use super::plan::{Action, Written};

/// Why an entry was not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotDone {
    /// connect tried, and it did not go.
    Failed,
    /// connect would not: the file is not one it can rewrite.
    Refused,
}

/// How a client ended — or what would be done with it.
pub enum Outcome {
    /// Nothing written: the plan only (a dry run, no terminal).
    Planned,
    Done(Written),
    /// The entry is the one connect writes today.
    UpToDate,
    NotDone {
        kind: NotDone,
        why: String,
        by_hand: Option<String>,
    },
    /// Its replacement was declined.
    LeftAlone,
    /// Unchecked in the list.
    NotSelected,
}

impl Outcome {
    /// The word of the JSON.
    pub fn result(&self) -> &'static str {
        match self {
            Outcome::Planned => "planned",
            Outcome::Done(_) => "done",
            Outcome::UpToDate => "up-to-date",
            Outcome::NotDone {
                kind: NotDone::Failed,
                ..
            } => "failed",
            Outcome::NotDone {
                kind: NotDone::Refused,
                ..
            } => "refused",
            Outcome::LeftAlone => "left-alone",
            Outcome::NotSelected => "not-selected",
        }
    }

    fn not_done(&self) -> Option<(&'static str, &str, Option<&str>)> {
        match self {
            Outcome::NotDone { kind, why, by_hand } => Some((
                match kind {
                    NotDone::Failed => "not connected",
                    NotDone::Refused => "not touched",
                },
                why,
                by_hand.as_deref(),
            )),
            _ => None,
        }
    }
}

/// The hooks of Claude Code in `~/.claude/settings.json` — what connect
/// did with them, or would. Only that client has any.
#[derive(Clone, Debug)]
pub enum Hooks {
    /// Would be written in this run: the entry is, or they are not the
    /// ones of today.
    Planned { file: PathBuf },
    /// A saved command targets another launch configuration.
    Stale { file: PathBuf },
    /// Already the ones connect writes today: nothing to do.
    UpToDate { file: PathBuf },
    /// Not written, and why — with the way by hand.
    NotDone {
        why: String,
        by_hand: Option<String>,
    },
    /// Written: where, and the copy when the file was there.
    Done {
        file: PathBuf,
        backup: Option<PathBuf>,
    },
    /// Their own question was answered no: the file stays as it is.
    LeftAlone,
    /// None is left — `--no-hooks`: where they were taken from, when some
    /// were. Nothing is asked of them either when the entry is not
    /// written: the hooks do not come without it.
    Off {
        file: Option<PathBuf>,
        backup: Option<PathBuf>,
    },
}

impl Hooks {
    /// The word of the JSON.
    fn result(&self) -> &'static str {
        match self {
            Hooks::Planned { .. } => "planned",
            Hooks::Stale { .. } => "remove-incompatible",
            Hooks::UpToDate { .. } => "up-to-date",
            Hooks::NotDone { .. } => "failed",
            Hooks::Done { .. } => "written",
            Hooks::LeftAlone => "left-alone",
            Hooks::Off { .. } => "off",
        }
    }

    /// Whether they would be written in this run.
    pub fn to_write(&self) -> bool {
        matches!(self, Hooks::Planned { .. })
    }
}

/// One client of the report.
pub struct Row {
    pub client: &'static Client,
    /// What connect would do.
    pub action: Action,
    /// Whether the person asked for it (or `--yes` did).
    pub selected: bool,
    pub outcome: Outcome,
    /// The entry as it is, for the words; `None` when there is none.
    pub before: Option<String>,
    /// The entry as it is, for the JSON: the local server's command and
    /// arguments, or what sits under the name.
    pub before_json: Option<Value>,
    /// The entry connect writes.
    pub after: Entry,
    /// The tool and what it holds, when there is a root to ask.
    pub identity: Option<Identity>,
    /// Where the entry is, when it is somewhere.
    pub at: Option<PathBuf>,
    /// How the entry is written, for the words.
    pub how: String,
    /// The projects where another `engramma` entry of this client hides
    /// and wins over the one connect writes.
    pub shadows: Vec<String>,
    /// A dry run's own lines: the command that would run, the diff that
    /// would land.
    pub preview: Vec<String>,
    /// The hooks of Claude Code; `None` for every other client.
    pub hooks: Option<Hooks>,
}

impl Row {
    /// `connect`, `replace`, `up-to-date`, `refuse`.
    pub fn action_word(&self) -> &'static str {
        match self.action {
            Action::Connect => "connect",
            Action::Replace => "replace",
            Action::UpToDate => "up-to-date",
            Action::Refuse => "refuse",
        }
    }

    /// The lines of the hooks of Claude Code, under its own: in the plan
    /// (`plan`), or in the summary after the run.
    fn hooks_lines(&self, m: &Machine, plan: bool) -> Vec<String> {
        let Some(hooks) = &self.hooks else {
            return Vec::new();
        };
        let events: Vec<&str> = hooks::EVENTS.iter().map(|event| event.name).collect();
        match hooks {
            Hooks::Stale { file } => vec![format!(
                "    Incompatible Engramma hooks in {} will be removed before switching. Use --hooks to enable them for the new configuration.",
                tilde(file, m)
            )],
            Hooks::Planned { file } => vec![format!(
                "    hooks: {} to write in {} — in force from the next session of {}",
                events.join(", "),
                tilde(file, m),
                self.client.name
            )],
            Hooks::Done { file, backup } if !plan => vec![format!(
                "  hooks: {} written in {}{} — in force from the next session of {}",
                events.join(", "),
                tilde(file, m),
                backup
                    .as_ref()
                    .map(|b| format!(" (backup: {})", tilde(b, m)))
                    .unwrap_or_default(),
                self.client.name
            )],
            Hooks::NotDone { why, by_hand } if !plan => {
                let mut out = vec![format!("  ✗ hooks not written: {why}")];
                out.extend(
                    by_hand
                        .iter()
                        .flat_map(|by_hand| by_hand.lines())
                        .map(|line| format!("    {line}")),
                );
                out
            }
            Hooks::LeftAlone if !plan => vec!["  hooks left as they were".to_string()],
            Hooks::Off {
                file: Some(file),
                backup,
            } if !plan => vec![format!(
                "  hooks removed from {}{} (off until you choose `--hooks`)",
                tilde(file, m),
                backup
                    .as_ref()
                    .map(|b| format!(" (backup: {})", tilde(b, m)))
                    .unwrap_or_default()
            )],
            // nothing to say: the hooks are as they should be, were not
            // asked for, or are only planned — and the plan said it
            _ => Vec::new(),
        }
    }
}

/// The entries of a client that hide elsewhere and win there: said under
/// the client's line, with the way to take them away.
pub fn shadow_lines(name: &str, shadows: &[String], remove: &str) -> Vec<String> {
    if shadows.is_empty() {
        return Vec::new();
    }
    let one = shadows.len() == 1;
    let mut out = vec![format!(
        "  ⚠ {name}: {} other project{} hold{} an `engramma` entry of {} own (local scope) — \
         there {} win{} over this one. In each, `{remove}`:",
        shadows.len(),
        if one { "" } else { "s" },
        if one { "s" } else { "" },
        if one { "its" } else { "their" },
        if one { "it" } else { "they" },
        if one { "s" } else { "" },
    )];
    out.extend(shadows.iter().map(|p| format!("      {p}")));
    out
}

/// The command that sets a cell's `write`, as the person would type it:
/// `default` is the cell `policy` takes without `--cell`.
pub fn policy_command(root_flag: Option<&str>, cell: &str, write: &str) -> String {
    let root = root_flag
        .map(|r| format!(" --root {}", shell_word(std::ffi::OsStr::new(r))))
        .unwrap_or_default();
    if cell == "default" {
        format!("engramma{root} policy set write={write}")
    } else {
        format!("engramma{root} policy set --cell {cell} write={write}")
    }
}

/// The line of the cells that refuse proposals, with what opens them.
pub fn refuses_line(root_flag: Option<&str>, closed: &[String]) -> String {
    let it = if closed.len() == 1 { "it" } else { "them" };
    let opens: Vec<String> = closed
        .iter()
        .map(|c| policy_command(root_flag, c, "propose"))
        .collect();
    format!(
        "{} refuses proposals (policy write: off): `{}` opens {it} — every proposal then waits \
         for you.",
        closed.join(", "),
        opens.join("; ")
    )
}

/// The whole run.
pub struct Report {
    pub root: PathBuf,
    /// The root was not there: connect made it, as `init` does.
    pub created_root: bool,
    pub binary: PathBuf,
    pub cells: Vec<String>,
    /// Documents cells added read-only (never propose/write).
    pub docs_cells: Vec<String>,
    pub propose: bool,
    pub dry_run: bool,
    /// The cells whose policy refuses proposals (`write: off`), when the
    /// assistants may propose: connect changes the policy of a root it
    /// creates, and of a root that was there only on a «yes».
    pub closed: Vec<String>,
    /// The cells connect opened to proposals (`write: confirm`) in this run.
    pub opened: Vec<String>,
    /// The plan of a run that creates the root: it would open `closed`.
    pub will_open: bool,
    /// `--root <dir>` when the run was given one: the commands it says
    /// must find the same root.
    pub root_flag: Option<String>,
    pub rows: Vec<Row>,
}

impl Report {
    /// The listing: what was found, and what would be done.
    pub fn plan_lines(&self, m: &Machine) -> Vec<String> {
        let n = self.rows.len();
        let mut out = vec![format!(
            "Found {n} assistant{} on this computer:",
            if n == 1 { "" } else { "s" }
        )];
        for row in &self.rows {
            let name = row.client.padded();
            match row.action {
                Action::UpToDate => out.push(format!("  {name}already connected · up to date")),
                Action::Connect => {
                    out.push(format!("  {name}{:<11}{}", "connect", row.how));
                    if let Some((_, why, _)) = row.outcome.not_done() {
                        out.push(format!("    {why}"));
                    }
                }
                Action::Replace => {
                    out.push(format!(
                        "  {name}{:<11}{}",
                        "replace",
                        row.at.as_deref().map(|p| tilde(p, m)).unwrap_or_default()
                    ));
                    out.push(format!(
                        "    now: {}",
                        row.before
                            .as_deref()
                            .unwrap_or("(something else under the name)")
                    ));
                    out.push(format!("    new: {}", row.after.show()));
                }
                Action::Refuse => {
                    if let Some((_, why, _)) = row.outcome.not_done() {
                        out.push(format!("  {name}{:<11}{why}", "not touched"));
                    }
                }
            }
            out.extend(row.hooks_lines(m, true));
        }
        out.extend(self.memory_lines());
        out
    }

    /// What the assistants may do — seen before anything is written. The
    /// plan's «would open» and the summary's «takes proposals now»/«refuses»
    /// ride at the end ([`Self::closed_lines`]).
    pub fn memory_lines(&self) -> Vec<String> {
        let mut out = self.memory_help();
        out.extend(self.closed_lines());
        out
    }

    /// The memory, without the plan's «would open» and the summary's
    /// «takes proposals now»/«refuses»: the words that explain the one
    /// question of the interactive run.
    pub fn memory_help(&self) -> Vec<String> {
        let memory_cells: Vec<&str> = self
            .cells
            .iter()
            .filter(|c| !self.docs_cells.contains(c))
            .map(String::as_str)
            .collect();
        let shown_memory = if memory_cells.is_empty() {
            self.cells.join(", ")
        } else {
            memory_cells.join(", ")
        };
        let mut out = vec![format!("Memory: {shown_memory}")];
        if !self.docs_cells.is_empty() {
            out.push(format!(
                "Documents (read-only): {}",
                self.docs_cells.join(", ")
            ));
        }
        out.push("Includes future content and potentially complete text. Clients may send it to remote models. Access lasts until revoked.".into());
        if self.propose {
            out.push(
                "Assistants may propose notes. Off refuses them. Auto can accept without human review."
                    .to_string(),
            );
        } else {
            out.push(
                "Assistants may read it; they cannot propose or write unless you allow it later."
                    .to_string(),
            );
        }
        out.push("An existing identity keeps its restrictions. Review effective grants in Permissions or with engramma grants list.".into());
        if self.propose {
            for name in &self.cells {
                if self.docs_cells.contains(name) {
                    continue;
                }
                let path = self.root.join("cells").join(format!("{name}.sqlite"));
                if path.exists()
                    && let Ok(policy) =
                        engramma_core::Cell::open_as_is(&path).and_then(|c| c.policy_of())
                {
                    let reviewer = policy
                        .reviewer
                        .map_or(String::new(), |v| format!(" (reviewer {v})"));
                    out.push(format!("{name}: {}{reviewer}", policy.write.as_str()));
                }
            }
        }
        out
    }

    /// The hooks connect would write — said before the question that
    /// covers them, like the memory and the replacements.
    pub fn hooks_lines(&self, m: &Machine) -> Vec<String> {
        self.rows
            .iter()
            .filter(|row| row.hooks.as_ref().is_some_and(Hooks::to_write))
            .flat_map(|row| row.hooks_lines(m, true).into_iter())
            .map(|line| line.trim_start().to_string())
            .collect()
    }

    /// The hooks connect would write: none, or the ones of a client.
    pub fn hooks_to_write(&self) -> Option<PathBuf> {
        self.rows.iter().find_map(|row| match &row.hooks {
            Some(Hooks::Planned { file }) => Some(file.clone()),
            _ => None,
        })
    }

    /// The hooks were asked for on their own and the answer was no: they
    /// stay as they are.
    pub fn leave_the_hooks(&mut self) {
        for row in &mut self.rows {
            if row.hooks.as_ref().is_some_and(Hooks::to_write) {
                row.hooks = Some(Hooks::LeftAlone);
            }
        }
    }

    /// The cells that refuse proposals, and what opens them; the cells
    /// opened in this run, and what closes them.
    fn closed_lines(&self) -> Vec<String> {
        if !self.propose {
            return Vec::new();
        }
        let mut out = Vec::new();
        if !self.opened.is_empty() {
            let closes: Vec<String> = self
                .opened
                .iter()
                .map(|c| policy_command(self.root_flag.as_deref(), c, "off"))
                .collect();
            out.push(format!(
                "{} takes proposals now, asked in the chat (policy write: confirm) — every \
                 proposal waits for you; `{}` closes it.",
                self.opened.join(", "),
                closes.join("; ")
            ));
        }
        if self.closed.is_empty() {
            return out;
        }
        let cells = self.closed.join(", ");
        if self.will_open {
            out.push(format!(
                "Would open {cells} to proposals (policy write: confirm): connect creates the \
                 data root."
            ));
            out.push("each assistant asks you in the chat, or leaves it in the Queue".to_string());
        } else {
            out.push(refuses_line(self.root_flag.as_deref(), &self.closed));
        }
        out
    }

    /// The summary after the run, as the flat lines of today: what was
    /// found, a line a client, then the count. The non-interactive paths
    /// (`--yes`, `--json` twin) keep it byte for byte.
    pub fn flat_summary_lines(&self, m: &Machine) -> Vec<String> {
        let n = self.rows.len();
        let mut out = vec![format!(
            "Found {n} assistant{} on this computer:",
            if n == 1 { "" } else { "s" }
        )];
        for row in &self.rows {
            let name = row.client.padded();
            match &row.outcome {
                Outcome::NotSelected => out.push(format!("• {name}left alone (not selected)")),
                Outcome::LeftAlone => out.push(format!("• {name}left as it was")),
                Outcome::UpToDate => out.push(format!("• {name}already connected · up to date")),
                Outcome::Planned => {}
                Outcome::Done(w) => {
                    let how = if w.replaced {
                        if w.via_cli() {
                            format!("entry replaced {}", w.how)
                        } else {
                            format!("entry replaced in {}", w.how)
                        }
                    } else {
                        w.how.clone()
                    };
                    let mut line = format!("✓ {name}{how}");
                    if let Some(b) = &w.backup {
                        line.push_str(&format!(" (backup: {})", tilde(b, m)));
                    }
                    if row.client.restart {
                        line.push_str(&format!(" · restart {}", row.client.name));
                    }
                    if let Some(asked) = row
                        .identity
                        .as_ref()
                        .map(|i| i.asked.as_slice())
                        .filter(|a| !a.is_empty())
                    {
                        // «gestisci i permessi»: the tool asked, nothing was granted
                        line.push_str(&format!(
                            " · asked to read{} on {asked}: answer it with `engramma grants \
                             queue`",
                            if self.propose { " and propose" } else { "" },
                            asked = asked.join(", ")
                        ));
                    }
                    if let Some(note) = &w.note {
                        line.push_str(&format!(" — {note}"));
                    }
                    out.push(line);
                }
                Outcome::NotDone { .. } => {
                    let Some((what, why, by_hand)) = row.outcome.not_done() else {
                        continue;
                    };
                    out.push(format!("✗ {name}{what}: {why}"));
                    let by_hand = by_hand.unwrap_or_default().to_string();
                    if row.client.uses_cli() {
                        for line in by_hand.lines() {
                            out.push(format!("   by hand: {line}"));
                        }
                    } else {
                        for line in by_hand.lines() {
                            out.push(format!("   {line}"));
                        }
                    }
                }
            }
            out.extend(row.hooks_lines(m, false));
            // the entries of this client that hide elsewhere, and win there
            if !row.shadows.is_empty() {
                out.extend(shadow_lines(
                    row.client.name,
                    &row.shadows,
                    &format!(
                        "{} mcp remove {NAME}",
                        row.client.program_name().unwrap_or("claude")
                    ),
                ));
            }
        }
        out.push(self.count_line());
        if !self.docs_cells.is_empty() {
            out.push(format!(
                "Documents (read-only): {}",
                self.docs_cells.join(", ")
            ));
        }
        out.extend(self.closed_lines());
        out
    }

    /// The summary of the interactive run, one line a client — the ✓ and ✗
    /// of [`Self::flat_summary_lines`], without the «Found …» head, with a
    /// failure's reason under its name and its «by hand» on a line of its
    /// own, so a long error cannot break the layout.
    pub fn summary_lines(&self, m: &Machine) -> Vec<String> {
        let mut out = Vec::new();
        for row in &self.rows {
            match &row.outcome {
                Outcome::NotSelected => {
                    out.push(format!("· {} — left alone (not selected)", row.client.name))
                }
                Outcome::LeftAlone => {
                    out.push(format!("· {} — left as it was", row.client.name));
                }
                Outcome::UpToDate => out.push(format!(
                    "✓ {} — already connected · up to date",
                    row.client.name
                )),
                Outcome::Planned => {}
                Outcome::Done(w) => {
                    let how = if w.replaced {
                        if w.via_cli() {
                            format!("entry replaced {}", w.how)
                        } else {
                            format!("entry replaced in {}", w.how)
                        }
                    } else {
                        w.how.clone()
                    };
                    let mut line = format!("✓ {} — {how}", row.client.name);
                    if let Some(b) = &w.backup {
                        line.push_str(&format!(" (backup: {})", tilde(b, m)));
                    }
                    if let Some(note) = &w.note {
                        line.push_str(&format!(" — {note}"));
                    }
                    out.push(line);
                    if let Some(asked) = row
                        .identity
                        .as_ref()
                        .map(|i| i.asked.as_slice())
                        .filter(|a| !a.is_empty())
                    {
                        out.push(format!(
                            "   asked to read{} on {}: answer it with `engramma grants queue`",
                            if self.propose { " and propose" } else { "" },
                            asked.join(", ")
                        ));
                    }
                }
                Outcome::NotDone { .. } => {
                    let Some((what, why, by_hand)) = row.outcome.not_done() else {
                        continue;
                    };
                    // the name alone, then the reason, then the way by hand
                    // on a line of its own: a long error cannot break the
                    // layout
                    out.push(format!("✗ {}", row.client.name));
                    out.push(format!("   {what}: {why}"));
                    if let Some(by_hand) = by_hand {
                        if row.client.uses_cli() {
                            for line in by_hand.lines() {
                                out.push(format!("   by hand: {line}"));
                            }
                        } else {
                            // the block already says «paste this by hand …»
                            for line in by_hand.lines() {
                                out.push(format!("   {line}"));
                            }
                        }
                    }
                }
            }
            out.extend(row.hooks_lines(m, false));
            // the entries of this client that hide elsewhere, and win there
            if !row.shadows.is_empty() {
                out.extend(shadow_lines(
                    row.client.name,
                    &row.shadows,
                    &format!(
                        "{} mcp remove {NAME}",
                        row.client.program_name().unwrap_or("claude")
                    ),
                ));
            }
        }
        if !self.docs_cells.is_empty() {
            out.push(format!(
                "Documents (read-only): {}",
                self.docs_cells.join(", ")
            ));
        }
        out
    }

    /// The clients to restart, in one line of the outro: `None` when none.
    pub fn restart_line(&self) -> Option<String> {
        let names: Vec<&str> = self
            .rows
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Done(_)) && r.client.restart)
            .map(|r| r.client.name)
            .collect();
        if names.is_empty() {
            None
        } else {
            Some(format!("Restart {}.", names.join(", ")))
        }
    }

    /// Whether `client` ended the run connected — its entry is written, or
    /// already was the one of today.
    pub fn connected(&self, client: &str) -> bool {
        self.rows.iter().any(|r| {
            r.client.id == client && matches!(r.outcome, Outcome::Done(_) | Outcome::UpToDate)
        })
    }

    /// The clients that ended the run connected — written, or already up to
    /// date — in the order of the table.
    pub fn connected_clients(&self) -> Vec<&'static Client> {
        self.rows
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Done(_) | Outcome::UpToDate))
            .map(|r| r.client)
            .collect()
    }

    /// The count: connected, replaced, already up to date, not connected.
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let mut counts = (0, 0, 0, 0);
        for row in &self.rows {
            match &row.outcome {
                Outcome::Done(w) if w.replaced => counts.1 += 1,
                Outcome::Done(_) => counts.0 += 1,
                Outcome::UpToDate => counts.2 += 1,
                Outcome::NotDone { .. } => counts.3 += 1,
                Outcome::LeftAlone | Outcome::NotSelected | Outcome::Planned => {}
            }
        }
        counts
    }

    pub fn count_line(&self) -> String {
        let (connected, replaced, up, not) = self.counts();
        let mut parts = vec![format!("Connected {connected}")];
        if replaced > 0 {
            parts.push(format!("replaced {replaced}"));
        }
        parts.push(format!("{up} already up to date"));
        if not > 0 {
            parts.push(format!("{not} not connected"));
        }
        parts.join(" · ")
    }

    /// The title of the interactive summary: the counts, without the parts
    /// that are zero («Connected 2», not «Connected 2 · 0 already up to
    /// date»).
    pub fn summary_title(&self) -> String {
        let (connected, replaced, up, not) = self.counts();
        let mut parts = vec![format!("Connected {connected}")];
        if replaced > 0 {
            parts.push(format!("replaced {replaced}"));
        }
        if up > 0 {
            parts.push(format!("{up} already up to date"));
        }
        if not > 0 {
            parts.push(format!("{not} not connected"));
        }
        parts.join(" · ")
    }

    /// The stable JSON of the run (`docs/cli.md`).
    pub fn json(&self) -> Value {
        let clients: Vec<Value> = self
            .rows
            .iter()
            .map(|row| {
                let (via, file, backup, replaced, verified, note) = match &row.outcome {
                    Outcome::Done(w) => (
                        if w.via_cli() { "cli" } else { "file" },
                        Some(w.file.display().to_string()),
                        w.backup.as_ref().map(|b| b.display().to_string()),
                        w.replaced,
                        Some(w.verified),
                        w.note.clone(),
                    ),
                    _ => (
                        if row.client.uses_cli() { "cli" } else { "file" },
                        row.at.as_ref().map(|p| p.display().to_string()),
                        None,
                        false,
                        None,
                        None,
                    ),
                };
                let (error, by_hand) = match &row.outcome {
                    Outcome::NotDone { why, by_hand, .. } => (Some(why.clone()), by_hand.clone()),
                    _ => (None, None),
                };
                let mut value = json!({
                    "id": row.client.id,
                    "name": row.client.name,
                    "selected": row.selected,
                    "action": row.action_word(),
                    "result": row.outcome.result(),
                    "via": via,
                    "file": file,
                    "backup": backup,
                    "replaced": replaced,
                    "verified": verified,
                    "note": note,
                    "before": row.before_json,
                    "after": row.after.to_json(),
                    "identity": row.identity.as_ref().map(|i| i.actor.clone()),
                    "grants": row.identity.as_ref().map(|i| i.holds.clone()),
                    "asked": row.identity.as_ref().map(|i| i.asked.clone()),
                    "also_in": row.shadows,
                    "restart": row.client.restart,
                    "error": error,
                    "by_hand": by_hand,
                });
                // the hooks of Claude Code: said for it alone, so the JSON
                // of every other client is the one of always
                if let Some(hooks) = &row.hooks {
                    let shown = |file: &PathBuf| file.display().to_string();
                    let (file, backup, error, by_hand) = match hooks {
                        Hooks::Stale { file }
                        | Hooks::Planned { file }
                        | Hooks::UpToDate { file } => (Some(shown(file)), None, None, None),
                        Hooks::Done { file, backup } => {
                            (Some(shown(file)), backup.as_ref().map(shown), None, None)
                        }
                        Hooks::NotDone { why, by_hand } => {
                            (None, None, Some(why.clone()), by_hand.clone())
                        }
                        Hooks::LeftAlone => (None, None, None, None),
                        Hooks::Off { file, backup } => (
                            file.as_ref().map(shown),
                            backup.as_ref().map(shown),
                            None,
                            None,
                        ),
                    };
                    value["hooks"] = json!({
                        "result": hooks.result(),
                        "file": file,
                        "backup": backup,
                        "error": error,
                        "by_hand": by_hand,
                    });
                }
                value
            })
            .collect();
        let policy: serde_json::Map<String, Value> = self
            .closed
            .iter()
            .map(|c| (c.clone(), json!("off")))
            .chain(self.opened.iter().map(|c| (c.clone(), json!("confirm"))))
            .collect();
        json!({
            "root": self.root.display().to_string(),
            "created_root": self.created_root,
            "binary": self.binary.display().to_string(),
            "cells": self.cells,
            "docs_cells": self.docs_cells,
            "propose": self.propose,
            "dry_run": self.dry_run,
            "policy": policy,
            "opened": self.opened,
            "clients": clients,
        })
    }
}

#[cfg(test)]
impl Report {
    /// A minimal report with the named clients connected, for unit tests.
    pub(crate) fn with_connected_for_test(ids: &[&str]) -> Self {
        let rows = ids
            .iter()
            .map(|id| {
                let client = Client::with_id(id).expect(/* t */ "known test client id");
                Row {
                    client,
                    action: Action::Connect,
                    selected: true,
                    outcome: Outcome::Done(Written {
                        how: String::new(),
                        file: PathBuf::from("/tmp/entry.json"),
                        backup: None,
                        replaced: false,
                        verified: true,
                        note: None,
                    }),
                    before: None,
                    before_json: None,
                    after: Entry {
                        command: "/bin/engramma".into(),
                        args: Vec::new(),
                    },
                    identity: None,
                    at: None,
                    how: String::new(),
                    shadows: Vec::new(),
                    preview: Vec::new(),
                    hooks: None,
                }
            })
            .collect();
        Self {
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
            rows,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine {
            home: Some(PathBuf::from("/h")),
            config: None,
            copilot: None,
            claude: None,
            codex: None,
            path: Vec::new(),
            windows: None,
            native: None,
        }
    }

    /// A client that connected: the outcome of a [`super::plan::write`].
    fn done_row(client: &'static Client, how: &str) -> Row {
        Row {
            client,
            action: Action::Connect,
            selected: true,
            outcome: Outcome::Done(Written {
                how: how.to_string(),
                file: PathBuf::from("/tmp/entry.json"),
                backup: None,
                replaced: false,
                verified: true,
                note: None,
            }),
            before: None,
            before_json: None,
            after: Entry {
                command: "/bin/engramma".into(),
                args: Vec::new(),
            },
            identity: None,
            at: None,
            how: String::new(),
            shadows: Vec::new(),
            preview: Vec::new(),
            hooks: None,
        }
    }

    /// Three connected, one failed with an error long enough to have broken
    /// the old one-line layout: the failed name on a line of its own, the
    /// reason under it, the «by hand» on a line of its own, and no «Found».
    #[test]
    fn the_summary_puts_the_reason_under_the_failed_name_and_by_hand_alone() {
        let m = machine();
        let report = Report {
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
            rows: vec![
                done_row(Client::with_id("claude-code").unwrap(), "via `claude mcp add`, user scope"),
                done_row(Client::with_id("cursor").unwrap(), "~/.cursor/mcp.json"),
                done_row(Client::with_id("codex").unwrap(), "via `codex mcp add`"),
                Row {
                    client: Client::with_id("gemini").unwrap(),
                    action: Action::Connect,
                    selected: true,
                    outcome: Outcome::NotDone {
                        kind: NotDone::Failed,
                        why: "`gemini mcp add` exited with code 1: a very long error that \
                              would have broken the old layout".to_string(),
                        by_hand: Some(
                            "gemini mcp add --scope user engramma -- /bin/engramma mcp --actor gemini"
                                .to_string(),
                        ),
                    },
                    before: None,
                    before_json: None,
                    after: Entry {
                        command: "/bin/engramma".into(),
                        args: Vec::new(),
                    },
                    identity: None,
                    at: None,
                    how: String::new(),
                    shadows: Vec::new(),
                    preview: Vec::new(),
                    hooks: None,
                },
            ],
        };

        let lines = report.summary_lines(&m);
        // three connected, on a line each
        assert!(
            lines.iter().any(|l| l.starts_with("✓ Claude Code")),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.starts_with("✓ Cursor")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.starts_with("✓ Codex / ChatGPT")),
            "{lines:?}"
        );
        // the failed name alone, the reason under it
        let failed = lines
            .iter()
            .position(|l| l == "✗ Gemini CLI")
            .unwrap_or_else(|| panic!("the failed name on its own line: {lines:?}"));
        assert!(
            lines[failed + 1].contains("not connected")
                && lines[failed + 1].contains("exited with code 1"),
            "the reason under the name: {lines:?}"
        );
        // the «by hand» command on a line of its own
        assert!(
            lines
                .iter()
                .any(|l| l.contains("by hand: gemini mcp add --scope user engramma")),
            "{lines:?}"
        );
        // no «Found» anywhere
        assert!(lines.iter().all(|l| !l.contains("Found")), "{lines:?}");
    }

    /// The title of the interactive summary says no zero: «Connected 2»,
    /// not «Connected 2 · 0 already up to date».
    #[test]
    fn the_summary_title_says_no_zero_parts() {
        let report = Report {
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
            rows: vec![
                done_row(
                    Client::with_id("claude-code").unwrap(),
                    "via `claude mcp add`, user scope",
                ),
                done_row(Client::with_id("cursor").unwrap(), "~/.cursor/mcp.json"),
            ],
        };
        assert_eq!(report.summary_title(), "Connected 2");
    }
}
