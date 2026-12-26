// SPDX-License-Identifier: Apache-2.0

//! What `engramma` and `engramma-background` must agree on: the names of the two objects they meet at, the variable that hands
//! one of them to `serve`, and where the log is.

use std::path::PathBuf;

/// The variable that names, for `serve`, the event that asks it to stop.
pub const STOP_ENV: &str = "ENGRAMMA_STOP_EVENT";

/// The event that asks the background program and its `serve` to stop. It
/// exists as long as either of them does.
///
/// `Global\`: the person may ask from another session of theirs (over SSH).
/// `name` is made of where the memory is, so two people never meet, and one
/// memory has one background program.
pub fn stop_event(name: &str) -> String {
    format!(r"Global\{name}.stop")
}

/// The job `serve` runs in: it is there as long as the background program
/// is, and the one process in it is `serve`.
pub fn job(name: &str) -> String {
    format!(r"Global\{name}.job")
}

/// Where the background server writes what it says.
pub fn log_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("Engramma").join("Logs"))
}

/// A name as the wide calls of Windows take it: UTF-16, closed by a zero.
#[cfg(windows)]
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
