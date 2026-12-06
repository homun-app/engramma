// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: what `connect` says — the lines a person reads and the stable
//! JSON, from one model. English, as every surface.

use std::path::PathBuf;

use serde_json::{Value, json};

use super::clients::Client;
use super::detect::{Machine, tilde};
use super::entry::{Entry, NAME, shell_word};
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
    pub propose: bool,
    pub dry_run: bool,
    /// The cells whose policy refuses proposals (`write: off`), when the
    /// assistants may propose: connect changes the policy of a root it
    /// creates, and of a root that was there only on a «yes».
    pub closed: Vec<String>,
    /// The cells connect opened to proposals (`write: propose`) in this run.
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
        }
        out.extend(self.memory_lines());
        out
    }

    /// What the assistants may do — seen before anything is written.
    pub fn memory_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.push(format!("Memory: {}", self.cells.join(", ")));
        if self.propose {
            out.push(
                "Assistants may read it and propose notes, which wait for your decision; they \
                 never write."
                    .to_string(),
            );
        } else {
            out.push("Assistants may read it; they cannot propose or write.".to_string());
        }
        let actions = if self.propose {
            "write"
        } else {
            "propose,write"
        };
        let on = if self.cells.len() == 1 {
            self.cells[0].clone()
        } else {
            "<cell>".to_string()
        };
        out.push(format!(
            "To give more: engramma grants concede --tool <id> --on {on} --actions {actions}"
        ));
        out.extend(self.closed_lines());
        out
    }

    /// The entries connect would replace, old → new — before the question
    /// that replaces them.
    pub fn replace_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for r in self
            .rows
            .iter()
            .filter(|r| r.selected && r.action == Action::Replace)
        {
            out.push(format!(
                "  {}now: {}",
                r.client.padded(),
                r.before
                    .as_deref()
                    .unwrap_or("(something else under the name)")
            ));
            out.push(format!("      new: {}", r.after.show()));
        }
        out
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
                "{} takes proposals now (policy write: propose) — every proposal waits for you; \
                 `{}` closes it.",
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
                "Would open {cells} to proposals (policy write: propose): connect creates the \
                 data root, and every proposal waits for you."
            ));
        } else {
            out.push(refuses_line(self.root_flag.as_deref(), &self.closed));
        }
        out
    }

    /// The summary after the run: what was found, a line a client, then
    /// the count.
    pub fn summary_lines(&self, m: &Machine) -> Vec<String> {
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
        out.extend(self.closed_lines());
        out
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

    fn count_line(&self) -> String {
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
                json!({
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
                })
            })
            .collect();
        let policy: serde_json::Map<String, Value> = self
            .closed
            .iter()
            .map(|c| (c.clone(), json!("off")))
            .chain(self.opened.iter().map(|c| (c.clone(), json!("propose"))))
            .collect();
        json!({
            "root": self.root.display().to_string(),
            "created_root": self.created_root,
            "binary": self.binary.display().to_string(),
            "cells": self.cells,
            "propose": self.propose,
            "dry_run": self.dry_run,
            "policy": policy,
            "opened": self.opened,
            "clients": clients,
        })
    }
}
