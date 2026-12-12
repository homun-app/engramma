// SPDX-License-Identifier: Apache-2.0

//! The one place that knows cliclack: the prompts and the steps of
//! `connect`, `setup` and `self uninstall`. Everything here writes to
//! **stderr**, as the prompts of today did; stdout stays for the results.
//!
//! cliclack writes through `console` (already in the tree), which honours
//! `NO_COLOR`, `CLICOLOR=0`, `TERM=dumb` and a redirected output by itself:
//! nothing here toggles colours. `Esc` and `Ctrl-C` come back from cliclack
//! as one `io::ErrorKind::Interrupted` — every question turns it into
//! `Ok(None)` (or `Ok(false)` for [`typed`]), never a panic, and cliclack
//! puts the terminal back before it returns.

use std::io::ErrorKind;

use console::{Emoji, Term, style};

/// The bar of the steps and warnings (`│`, `|` without colours).
fn bar() -> console::StyledObject<Emoji<'static, 'static>> {
    style(Emoji("│", "|")).bright().black()
}

/// What went wrong with a question.
#[derive(Debug)]
pub enum AskError {
    /// The prompt cannot be drawn where it should (no terminal).
    NoTerminal,
    /// A Ctrl-C or an Esc. The questions map it to `Ok(None)` themselves;
    /// this variant stays for whoever wants to tell the two apart.
    Interrupted,
    /// Anything else.
    Other(String),
}

impl AskError {
    /// A `std::io::Error` of cliclack, as this module's words.
    fn from_io(e: std::io::Error) -> AskError {
        match e.kind() {
            ErrorKind::NotConnected => AskError::NoTerminal,
            ErrorKind::Interrupted => AskError::Interrupted,
            _ => AskError::Other(e.to_string()),
        }
    }
}

/// One choice of a [`multiselect`] or [`select`].
pub struct Choice {
    /// The name the person reads.
    pub label: String,
    /// The hint on the right, when the choice is the one under the cursor:
    /// «restart it after», «its file is not plain JSON», nothing.
    pub hint: Option<String>,
    /// Whether it starts checked.
    pub picked: bool,
}

/// The header of a prompt sequence: `┌  <title>`.
// v0.7.4: `setup` and `self uninstall` open with it — the tappe after this
// one — so nothing calls it yet.
#[allow(dead_code)]
pub fn intro(title: &str) {
    let _ = cliclack::intro(title);
}

/// A step that is done: the title, and the lines that explain it under it.
/// A step without lines prints no empty bar.
pub fn step(title: &str, lines: &[String]) {
    let mut text = format!("{}  {title}\n", style(Emoji("◇", "o")).green());
    for line in lines {
        text.push_str(&format!("{}  {line}\n", bar()));
    }
    if !lines.is_empty() {
        // the connecting bar, before the step that follows
        text.push_str(&format!("{}\n", bar()));
    }
    let _ = Term::stderr().write_str(&text);
}

/// A warning: the title, and the lines that explain it under it. A warning
/// without lines prints no empty bar.
pub fn warning(title: &str, lines: &[String]) {
    let mut text = format!("{}  {title}\n", style(Emoji("▲", "!")).yellow());
    for line in lines {
        text.push_str(&format!("{}  {line}\n", bar()));
    }
    if !lines.is_empty() {
        text.push_str(&format!("{}\n", bar()));
    }
    let _ = Term::stderr().write_str(&text);
}

/// The footer of a prompt sequence: `└  <line>`.
pub fn outro(line: &str) {
    if !line.is_empty() {
        let _ = cliclack::outro(line);
    }
}

/// The list to tick. The header says the keys. `Ok(None)`: the person left
/// it (Esc or Ctrl-C).
pub fn multiselect(prompt: &str, items: &[Choice]) -> Result<Option<Vec<usize>>, AskError> {
    let header = format!("{prompt}  space: pick · enter: confirm");
    let mut select = cliclack::multiselect(header);
    for (i, item) in items.iter().enumerate() {
        select = select.item(i, &item.label, item.hint.as_deref().unwrap_or(""));
    }
    let initial: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, c)| c.picked)
        .map(|(i, _)| i)
        .collect();
    select = select.initial_values(initial).required(false);
    match select.interact() {
        Ok(picked) => Ok(Some(picked)),
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
        Err(e) => Err(AskError::from_io(e)),
    }
}

/// One choice from a list. `Ok(None)`: the person left it (Esc or Ctrl-C).
pub fn select(prompt: &str, items: &[Choice]) -> Result<Option<usize>, AskError> {
    let mut select = cliclack::select(prompt);
    for (i, item) in items.iter().enumerate() {
        select = select.item(i, &item.label, item.hint.as_deref().unwrap_or(""));
    }
    if let Some(initial) = items.iter().position(|c| c.picked) {
        select = select.initial_value(initial);
    }
    match select.interact() {
        Ok(picked) => Ok(Some(picked)),
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
        Err(e) => Err(AskError::from_io(e)),
    }
}

/// One question, with a default. `help` are the lines that explain the
/// question, under the prompt. `Ok(None)`: Esc or Ctrl-C.
pub fn confirm(prompt: &str, help: &[String], default: bool) -> Result<Option<bool>, AskError> {
    let mut text = prompt.to_string();
    for line in help {
        text.push('\n');
        text.push_str(line);
    }
    let mut confirm = cliclack::confirm(text).initial_value(default);
    match confirm.interact() {
        Ok(answer) => Ok(Some(answer)),
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
        Err(e) => Err(AskError::from_io(e)),
    }
}

/// A download: `total` and the `done` of [`Progress::set`] are bytes, shown
/// in MiB by cliclack's download bar.
// v0.7.4: the model step of `setup` is the one download — the tappa after
// this one.
#[allow(dead_code)]
pub fn progress(total: u64, label: &str) -> Progress {
    let bar = cliclack::progress_bar(total).with_download_template();
    bar.start(label);
    Progress { bar }
}

/// A bar of [`progress`], kept between its starts and its end.
#[allow(dead_code)]
pub struct Progress {
    bar: cliclack::ProgressBar,
}

impl Progress {
    /// Move the bar to `done` bytes.
    #[allow(dead_code)]
    pub fn set(&mut self, done: u64) {
        self.bar.set_position(done);
    }

    /// The bar is done: `line` is the word that stays in its place.
    #[allow(dead_code)]
    pub fn finish(self, line: &str) {
        self.bar.stop(line);
    }
}

/// Ask for a word, typed in full. `Ok(Some(true))` only when the person
/// wrote exactly `word` (spaces at the ends ignored, case matters);
/// `Ok(Some(false))` for anything else they wrote; `Ok(None)` for Esc and
/// Ctrl-C, as [`confirm`] does.
pub fn typed(prompt: &str, word: &str) -> Result<Option<bool>, AskError> {
    let mut input = cliclack::input(prompt);
    match input.interact::<String>() {
        Ok(answer) => Ok(Some(same_word(&answer, word))),
        Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
        Err(e) => Err(AskError::from_io(e)),
    }
}

/// Whether `typed` is exactly `word`: the spaces at the two ends do not
/// count, the case does (`Delete` is not `delete`).
#[allow(dead_code)]
fn same_word(typed: &str, word: &str) -> bool {
    typed.trim() == word
}

#[cfg(test)]
mod tests {
    use super::same_word;

    #[test]
    fn the_word_must_match_exactly() {
        assert!(same_word("delete", "delete"));
        assert!(same_word("  delete  ", "delete"), "the ends do not count");
        assert!(same_word("delete\r\n", "delete"));
        assert!(!same_word("Delete", "delete"), "the case matters");
        assert!(!same_word("", "delete"));
        assert!(!same_word("delet", "delete"));
        assert!(!same_word("delete everything", "delete"));
    }
}
