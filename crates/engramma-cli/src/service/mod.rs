// SPDX-License-Identifier: Apache-2.0

//! Background user service for `engramma serve` (macOS launchd, Linux systemd,
//! the `Run` key of the person on Windows).
//!
//! This module is the only place in the codebase that knows about launchd,
//! systemd and the `Run` key. Tests substitute [`Fake`] behind [`Manager`], and integration tests
//! point `ENGRAMMA_SERVICE_DIR` at a temporary folder so that they
//! only read, write, and delete unit files without ever invoking `launchctl`
//! or `systemctl`, or touching the registry.

// launchd is macOS's, and asks the system for a uid: it has no reason to
// be in a binary that does not run there.
#[cfg(unix)]
pub mod launchd;
// Windows's; elsewhere its pure half is compiled for its proofs
#[cfg(any(windows, test))]
pub mod logon;
pub mod systemd;

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::output::CliError;
use crate::serve::discovery;

/// Per-root preference file remembering whether the user declined the
/// background service on this computer (`<root>/service.json`).
pub(crate) const PREF_FILE: &str = "service.json";

/// Prompt shown when offering to install the background user service.
pub(crate) const OFFER_PROMPT: &str = "Keep Engramma running in the background?";

/// Help line under [`OFFER_PROMPT`].
pub(crate) const OFFER_HELP: &str = "It starts when you log in, so the app is always one click away. engramma service uninstall takes it away.";

/// Stderr prefix printed when `engramma app` serves in the foreground terminal.
pub(crate) const FOREGROUND_BASE: &str = "Serving in this terminal: closing it stops the app.";

/// Stderr line printed by `engramma app` when serving in the terminal while a
/// service manager is available.
pub(crate) const FOREGROUND_HINT: &str = "Serving in this terminal: closing it stops the app. Run engramma service install to keep it in the background.";

/// Stderr hint printed by non-interactive `engramma self update` when no
/// background service is installed and none was declined.
pub(crate) const SELF_UPDATE_HINT: &str =
    "Run engramma service install to keep Engramma running in the background.";

/// Base service label for the default data root (`~/.engramma`).
pub const DEFAULT_LABEL: &str = "app.homun.engramma";

/// Environment variable that relocates service unit files and disables
/// `launchctl`/`systemctl` invocations (for tests).
pub const SERVICE_DIR_ENV: &str = "ENGRAMMA_SERVICE_DIR";

/// Error returned on systems without a user service manager (e.g. WSL without
/// systemd).
pub const NO_MANAGER_MSG: &str = "no service manager here: keep Engramma open with engramma app";

/// Said where Windows itself was told not to start the service.
const OFF_AT_LOGIN: &str = "warning: Windows does not start it when you sign in: turn engramma-background on in Settings > Apps > Startup";

/// Warning printed when the service points to a binary inside a `target/` build
/// directory.
pub const BUILD_BINARY_WARNING: &str =
    "this binary is a build: the service stops working if it moves";

/// How long `service install` and `app` wait for `serve.json` to become live
/// after starting or restarting the service. Longer on Windows, where the
/// antivirus reads a program whole the first time it starts.
pub(crate) const INSTALL_WAIT: Duration = Duration::from_secs(if cfg!(windows) { 15 } else { 5 });
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Description of the background service unit to install.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub label: String,
    pub binary: PathBuf,
    pub root: Option<PathBuf>,
    pub log: Option<PathBuf>,
}

/// Observed state of a user service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Absent,
    Stopped,
    Running { pid: u32 },
}

/// Platform-neutral interface over launchd, systemd, the `Run` key, and the
/// test fake.
pub trait Manager {
    /// Whether `unit` can be installed, asked before the one of before is
    /// taken away: a refusal leaves that one as it was.
    fn check(&self, _unit: &Unit) -> Result<(), CliError> {
        Ok(())
    }
    /// Write the service unit file, enable it, and start it.
    fn install(&self, unit: &Unit) -> Result<(), CliError>;
    /// Stop the service, disable it, and remove its unit file.
    fn uninstall(&self, label: &str) -> Result<(), CliError>;
    /// Start an already-installed service.
    fn start(&self, label: &str) -> Result<(), CliError>;
    /// Stop a running service without removing its unit file.
    fn stop(&self, label: &str) -> Result<(), CliError>;
    /// Current state of the service.
    fn state(&self, label: &str) -> Result<State, CliError>;

    /// The executable path configured in the installed service unit, if present.
    fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError>;

    /// Whether this manager spawns/tracks real OS processes (`false` when
    /// `ENGRAMMA_SERVICE_DIR` is set and only unit files are touched).
    fn manages_processes(&self) -> bool {
        true
    }

    /// Whether the person told the system, in its own settings, not to start
    /// the service when they log in. Only Windows keeps such a choice apart
    /// from the service itself.
    fn off_at_login(&self, _label: &str) -> bool {
        false
    }
}

/// Choose the service manager for this operating system.
///
/// When `ENGRAMMA_SERVICE_DIR` is set (and non-empty), the returned manager
/// writes and removes files in that directory and never invokes `launchctl` or
/// `systemctl`. On Linux without systemd (`/run/systemd/system` missing, such
/// as WSL without systemd) and without `ENGRAMMA_SERVICE_DIR`, returns a usage
/// error pointing to `engramma app`.
pub fn manager() -> Result<Box<dyn Manager>, CliError> {
    let env_dir = std::env::var_os(SERVICE_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let home = crate::platform::home_dir();
    let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let has_systemd = Path::new("/run/systemd/system").is_dir();
    manager_for(
        std::env::consts::OS,
        env_dir,
        has_systemd,
        home.as_deref(),
        xdg_config.as_deref(),
    )
}

fn manager_for(
    os: &str,
    service_dir: Option<PathBuf>,
    has_systemd: bool,
    home: Option<&Path>,
    xdg_config: Option<&Path>,
) -> Result<Box<dyn Manager>, CliError> {
    match os {
        // macOS's manager; off Unix nobody asks for it
        #[cfg(unix)]
        "macos" => {
            let (dir, run_ctl) = match service_dir {
                Some(dir) => (dir, false),
                None => {
                    let home = home.ok_or_else(|| {
                        CliError::internal("HOME is not set: cannot find ~/Library/LaunchAgents")
                    })?;
                    (home.join("Library/LaunchAgents"), true)
                }
            };
            Ok(Box::new(launchd::Launchd::new(dir, run_ctl)))
        }
        "linux" => {
            let (dir, run_ctl) = match service_dir {
                Some(dir) => (dir, false),
                None => {
                    if !has_systemd {
                        return Err(CliError::usage(NO_MANAGER_MSG));
                    }
                    let config = xdg_config
                        .map(PathBuf::from)
                        .or_else(|| home.map(|h| h.join(".config")))
                        .ok_or_else(|| {
                            CliError::internal(
                                "HOME is not set: cannot find ~/.config/systemd/user",
                            )
                        })?;
                    (config.join("systemd/user"), true)
                }
            };
            Ok(Box::new(systemd::Systemd::new(dir, run_ctl)))
        }
        #[cfg(any(windows, test))]
        "windows" => Ok(Box::new(logon::Logon::new(service_dir))),
        _ => Err(CliError::usage(NO_MANAGER_MSG)),
    }
}

/// Service label for a data root: `app.homun.engramma` for `~/.engramma`, or
/// `app.homun.engramma.<8 lowercase hex chars of SHA-256(canonical path)>` for
/// any other root.
pub fn label(root: &Path) -> String {
    label_with_default(root, home_default_root().as_deref())
}

/// Default log directory of the service: `~/Library/Logs/Engramma` on macOS,
/// `%LOCALAPPDATA%\Engramma\Logs` on Windows, `None` on Linux (its logs live
/// in the systemd journal).
pub(crate) fn log_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return engramma_background::log_dir();
    #[cfg(not(windows))]
    if cfg!(target_os = "macos") {
        crate::platform::home_dir().map(|home| home.join("Library/Logs/Engramma"))
    } else {
        None
    }
}

/// `serve.log` in [`log_dir`], where there is one.
pub(crate) fn default_log_path() -> Option<PathBuf> {
    log_dir().map(|d| d.join("serve.log"))
}

/// Remove `dir` recursively if it exists, returning `true` when it was present.
pub(crate) fn remove_dir_if_exists(dir: &Path) -> Result<bool, CliError> {
    if !dir.exists() {
        return Ok(false);
    }
    std::fs::remove_dir_all(dir)
        .map_err(|e| CliError::internal(format!("{}: {e}", dir.display())))?;
    Ok(true)
}

/// Canonical path of the currently running `engramma` binary (on Windows see
/// `logon::steady_binary`).
pub(crate) fn current_binary() -> Result<PathBuf, CliError> {
    let exe = std::env::current_exe()
        .map_err(|e| CliError::internal(format!("where the binary is: {e}")))?;
    #[cfg(windows)]
    return logon::steady_binary(&exe)
        .map_err(|e| CliError::internal(format!("{}: {e}", exe.display())));
    #[cfg(not(windows))]
    std::fs::canonicalize(&exe).map_err(|e| CliError::internal(format!("{}: {e}", exe.display())))
}

/// Whether a service unit is installed for `label`.
pub(crate) fn is_installed(mgr: &dyn Manager, label: &str) -> Result<bool, CliError> {
    Ok(mgr.state(label)? != State::Absent || mgr.installed_binary(label)?.is_some())
}

/// Human-facing hint for where to inspect service logs.
pub(crate) fn log_hint(label: &str) -> String {
    if cfg!(target_os = "macos") {
        "check ~/Library/Logs/Engramma/serve.log".to_string()
    } else if cfg!(windows) {
        r"check %LOCALAPPDATA%\Engramma\Logs\serve.log".to_string()
    } else {
        format!("check `journalctl --user -u {label}.service`")
    }
}

/// Whether `path` lies inside a Cargo `target/` directory.
pub fn is_build_binary(path: &Path) -> bool {
    path.parent().is_some_and(|dir| {
        dir.components()
            .any(|c| matches!(c, Component::Normal(name) if name == "target"))
    })
}

// ---------------------------------------------------------------------------
// CLI commands: install, uninstall, status
// ---------------------------------------------------------------------------

/// Result of `engramma service install`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallReport {
    pub label: String,
    pub root: PathBuf,
    pub binary: PathBuf,
    pub running: bool,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub held_by: Option<u32>,
    pub build_binary: bool,
    pub off_at_login: bool,
}

impl InstallReport {
    pub fn format_human(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(pid) = self.pid {
            lines.push(format!("service: running · {} · pid {pid}", self.label));
        } else if let Some(holder) = self.held_by {
            lines.push(format!(
                "service: installed · {} · idle: the root is held by pid {holder} (stop it, then engramma app)",
                self.label
            ));
        } else {
            lines.push(format!("service: installed · {}", self.label));
        }
        if self.build_binary {
            lines.push(format!("warning: {BUILD_BINARY_WARNING}"));
        }
        if self.off_at_login {
            lines.push(OFF_AT_LOGIN.to_string());
        }
        lines
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut json = serde_json::json!({
            "label": self.label,
            "root": self.root.display().to_string(),
            "binary": self.binary.display().to_string(),
            "installed": true,
            "running": self.running,
            "pid": self.pid,
            "port": self.port,
            "held_by": self.held_by,
            "build_binary": self.build_binary,
        });
        say_off_at_login(&mut json, self.off_at_login);
        json
    }
}

/// The key is there on Windows alone, and there always.
fn say_off_at_login(json: &mut serde_json::Value, off: bool) {
    if cfg!(windows) {
        json["off_at_login"] = off.into();
    }
}

/// Result of `engramma service uninstall`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UninstallReport {
    pub label: String,
    pub root: PathBuf,
    pub uninstalled: bool,
    pub was_installed: bool,
}

impl UninstallReport {
    pub fn format_human(&self) -> Vec<String> {
        if self.was_installed {
            vec![format!("service: uninstalled · {}", self.label)]
        } else {
            vec!["service: not installed".to_string()]
        }
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "label": self.label,
            "root": self.root.display().to_string(),
            "uninstalled": self.uninstalled,
            "was_installed": self.was_installed,
        })
    }
}

/// Result of `engramma service status`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusReport {
    pub label: String,
    pub root: PathBuf,
    pub installed: bool,
    pub state: State,
    pub pid: Option<u32>,
    pub port: Option<u16>,
    pub held_by: Option<u32>,
    pub binary: Option<PathBuf>,
    pub binary_exists: Option<bool>,
    pub build_binary: bool,
    pub running_version: Option<String>,
    pub binary_version: String,
    pub version_mismatch: bool,
    pub off_at_login: bool,
}

impl StatusReport {
    pub fn state_str(&self) -> &'static str {
        match self.state {
            State::Absent => "absent",
            State::Stopped => "stopped",
            State::Running { .. } => "running",
        }
    }

    pub fn format_human(&self) -> Vec<String> {
        if !self.installed {
            return vec![format!("service: not installed ({})", self.label)];
        }
        let mut lines = vec![format!("service: installed ({})", self.label)];
        match (self.pid, self.port) {
            (Some(pid), Some(port)) => {
                lines.push(format!("state: running · pid {pid} · port {port}"));
            }
            (Some(pid), None) => {
                lines.push(format!("state: running · pid {pid}"));
            }
            _ => {
                lines.push("state: stopped".to_string());
            }
        }
        if let Some(holder) = self.held_by {
            lines.push(format!(
                "the root is held by pid {holder}, not by the service"
            ));
        }
        if let Some(bin) = &self.binary {
            let exists = self.binary_exists.unwrap_or(false);
            lines.push(format!(
                "binary: {} ({})",
                bin.display(),
                if exists { "exists" } else { "missing" }
            ));
            if !exists {
                lines.push(
                    "warning: binary gone: run `engramma service install` to update the service"
                        .to_string(),
                );
            }
        }
        if self.build_binary {
            lines.push(format!("warning: {BUILD_BINARY_WARNING}"));
        }
        if self.off_at_login {
            lines.push(OFF_AT_LOGIN.to_string());
        }
        if matches!(self.state, State::Running { .. }) {
            let running = self.running_version.as_deref().unwrap_or("unknown");
            lines.push(format!(
                "version: {running} (binary: {})",
                self.binary_version
            ));
            if self.version_mismatch {
                lines.push(format!(
                    "the service runs {running}, the binary is {}: engramma app restarts it",
                    self.binary_version
                ));
            }
        } else {
            lines.push(format!(
                "version: stopped (binary: {})",
                self.binary_version
            ));
        }
        lines
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut json = serde_json::json!({
            "label": self.label,
            "root": self.root.display().to_string(),
            "installed": self.installed,
            "state": self.state_str(),
            "pid": self.pid,
            "port": self.port,
            "held_by": self.held_by,
            "binary": self.binary.as_ref().map(|p| p.display().to_string()),
            "binary_exists": self.binary_exists,
            "build_binary": self.build_binary,
            "running_version": self.running_version,
            "binary_version": self.binary_version,
            "version_mismatch": self.version_mismatch,
        });
        say_off_at_login(&mut json, self.off_at_login);
        json
    }
}

/// Core logic of `engramma service install`, parameterized for testing.
pub fn install_with(
    mgr: &dyn Manager,
    root: &Path,
    binary: &Path,
    default_root: Option<&Path>,
    log: Option<PathBuf>,
    timeout: Duration,
) -> Result<InstallReport, CliError> {
    let canonical_root = canonical_or_abs(root);
    let is_default = default_root.is_some_and(|d| canonical_root == canonical_or_abs(d));
    let label = label_with_default(root, default_root);
    let unit = Unit {
        label: label.clone(),
        binary: binary.to_path_buf(),
        root: (!is_default).then_some(canonical_root),
        log,
    };

    mgr.check(&unit)?;
    if is_installed(mgr, &label)? {
        mgr.uninstall(&label)?;
    }
    mgr.install(&unit)?;

    let (running, pid, port, held_by) = if mgr.manages_processes() {
        match wait_for_service(mgr, &label, root, timeout)? {
            WaitOutcome::Running(d) => (true, Some(d.pid), Some(d.port), None),
            WaitOutcome::HeldBy(holder) => (false, None, None, Some(holder)),
            WaitOutcome::TimedOut => {
                let hint = log_hint(&label);
                return Err(CliError::internal(format!(
                    "service `{label}` was installed, but `serve.json` did not respond within {} s ({hint})",
                    timeout.as_secs()
                )));
            }
        }
    } else {
        // File-only mode (`ENGRAMMA_SERVICE_DIR`): no process is spawned.
        let held_by = discovery::live(root).map(|d| d.pid);
        (false, None, None, held_by)
    };

    // The remembered choice follows the service: installed, the no of before
    // is forgotten. A preference, not a promise — when the file cannot go,
    // the service is installed all the same (and an installed service is
    // looked at before any remembered no).
    let _ = clear_declined(root);

    Ok(InstallReport {
        off_at_login: mgr.off_at_login(&label),
        label,
        root: root.to_path_buf(),
        binary: binary.to_path_buf(),
        running,
        pid,
        port,
        held_by,
        build_binary: is_build_binary(binary),
    })
}

/// Core logic of `engramma service uninstall`, parameterized for testing.
pub fn uninstall_with(
    mgr: &dyn Manager,
    root: &Path,
    default_root: Option<&Path>,
) -> Result<UninstallReport, CliError> {
    let label = label_with_default(root, default_root);
    let was_installed =
        mgr.state(&label)? != State::Absent || mgr.installed_binary(&label)?.is_some();
    if !was_installed {
        return Ok(UninstallReport {
            label,
            root: root.to_path_buf(),
            uninstalled: false,
            was_installed: false,
        });
    }
    mgr.uninstall(&label)?;
    // Who removes it chose: remembered, so nobody asks again. Best effort —
    // the service is gone all the same.
    let _ = record_declined(root);
    Ok(UninstallReport {
        label,
        root: root.to_path_buf(),
        uninstalled: true,
        was_installed: true,
    })
}

/// Core logic of `engramma service status`, parameterized for testing.
pub fn status_with(
    mgr: &dyn Manager,
    root: &Path,
    default_root: Option<&Path>,
    binary_version: &str,
) -> Result<StatusReport, CliError> {
    let label = label_with_default(root, default_root);
    let mgr_state = mgr.state(&label)?;
    let binary = mgr.installed_binary(&label)?;
    let installed = mgr_state != State::Absent || binary.is_some();
    let live = discovery::live(root);

    let (state, pid, port, held_by, running_version, has_live_discovery) = if !installed {
        (State::Absent, None, None, None, None, false)
    } else if mgr.manages_processes() {
        match mgr_state {
            State::Running { pid } => match live {
                Some(d) if d.pid == pid => (
                    State::Running { pid },
                    Some(pid),
                    Some(d.port),
                    None,
                    d.version,
                    true,
                ),
                Some(d) => (
                    State::Running { pid },
                    Some(pid),
                    None,
                    Some(d.pid),
                    None,
                    false,
                ),
                None => (State::Running { pid }, Some(pid), None, None, None, false),
            },
            State::Stopped | State::Absent => {
                (State::Stopped, None, None, live.map(|d| d.pid), None, false)
            }
        }
    } else {
        // File-only mode (`ENGRAMMA_SERVICE_DIR`): launchctl/systemctl is not
        // queried, so a live `serve.json` on this root reflects the running state.
        match live {
            Some(d) => (
                State::Running { pid: d.pid },
                Some(d.pid),
                Some(d.port),
                None,
                d.version,
                true,
            ),
            None => (State::Stopped, None, None, None, None, false),
        }
    };

    let binary_exists = binary.as_ref().map(|p| p.exists());
    let build_binary = binary.as_deref().is_some_and(is_build_binary);
    let version_mismatch = has_live_discovery && running_version.as_deref() != Some(binary_version);

    Ok(StatusReport {
        off_at_login: installed && mgr.off_at_login(&label),
        label,
        root: root.to_path_buf(),
        installed,
        state,
        pid,
        port,
        held_by,
        binary,
        binary_exists,
        build_binary,
        running_version,
        binary_version: binary_version.to_string(),
        version_mismatch,
    })
}

/// Outcome of polling for the service's own `serve.json` after start/install.
pub(crate) enum WaitOutcome {
    Running(discovery::Discovery),
    HeldBy(u32),
    TimedOut,
}

/// Poll until `serve.json` is live with a pid matching `mgr.state(label)`.
///
/// If a live `serve.json` belongs to another process (pid does not match
/// `state()`), returns [`WaitOutcome::HeldBy`] instead of claiming that
/// process as the service.
pub(crate) fn wait_for_service(
    mgr: &dyn Manager,
    label: &str,
    root: &Path,
    timeout: Duration,
) -> Result<WaitOutcome, CliError> {
    let deadline = Instant::now() + timeout;
    loop {
        let live = discovery::live(root);
        let state = mgr.state(label)?;
        match (state, live) {
            (State::Running { pid }, Some(found)) if found.pid == pid => {
                return Ok(WaitOutcome::Running(found));
            }
            (State::Stopped | State::Absent, Some(found)) => {
                return Ok(WaitOutcome::HeldBy(found.pid));
            }
            (State::Running { .. }, Some(found)) => {
                if Instant::now() >= deadline {
                    return Ok(WaitOutcome::HeldBy(found.pid));
                }
            }
            (_, None) => {
                if Instant::now() >= deadline {
                    return Ok(WaitOutcome::TimedOut);
                }
            }
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// `engramma service install`.
pub fn cmd_install(cli: &crate::Cli) -> Result<(), CliError> {
    let mgr = manager()?;
    let root = crate::root(cli);
    let binary = current_binary()?;
    let report = install_with(
        mgr.as_ref(),
        &root,
        &binary,
        home_default_root().as_deref(),
        default_log_path(),
        INSTALL_WAIT,
    )?;
    if cli.json {
        crate::print_json(&report.to_json());
    } else {
        for line in report.format_human() {
            println!("{line}");
        }
    }
    Ok(())
}

/// `engramma service uninstall`.
pub fn cmd_uninstall(cli: &crate::Cli) -> Result<(), CliError> {
    let mgr = manager()?;
    let root = crate::root(cli);
    let report = uninstall_with(mgr.as_ref(), &root, home_default_root().as_deref())?;
    if cli.json {
        crate::print_json(&report.to_json());
    } else {
        for line in report.format_human() {
            println!("{line}");
        }
    }
    Ok(())
}

/// `engramma service status`.
pub fn cmd_status(cli: &crate::Cli) -> Result<(), CliError> {
    let mgr = manager()?;
    let root = crate::root(cli);
    let report = status_with(
        mgr.as_ref(),
        &root,
        home_default_root().as_deref(),
        crate::update::VERSION,
    )?;
    if cli.json {
        crate::print_json(&report.to_json());
    } else {
        for line in report.format_human() {
            println!("{line}");
        }
    }
    Ok(())
}

pub(crate) fn home_default_root() -> Option<PathBuf> {
    crate::platform::home_dir().map(|home| home.join(".engramma"))
}

pub(crate) fn label_with_default(root: &Path, default_root: Option<&Path>) -> String {
    let canonical = canonical_or_abs(root);
    if let Some(default) = default_root
        && canonical == canonical_or_abs(default)
    {
        return DEFAULT_LABEL.to_string();
    }
    format!("{DEFAULT_LABEL}.{}", short_sha256(&canonical))
}

/// Canonical path when it exists; otherwise canonicalize the nearest existing
/// ancestor and append the remaining suffix (handles non-existent roots under
/// symlinked parents such as `/var` -> `/private/var` on macOS).
pub(crate) fn canonical_or_abs(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    path.ancestors()
        .find_map(|a| std::fs::canonicalize(a).ok().map(|c| (a, c)))
        .map(|(a, c)| c.join(path.strip_prefix(a).unwrap_or(Path::new(""))))
        .unwrap_or_else(|| crate::connect::absolute(path))
}

/// The first four bytes of the SHA-256 of a path, as eight hex characters.
/// Hashed are the bytes of the path as the system encodes it — on Unix the
/// very ones `OsStrExt::as_bytes` gave before (`as_encoded_bytes` is that
/// encoding there), so the name of a service already installed does not
/// move; on Windows the WTF-8 bytes of the path.
fn short_sha256(path: &Path) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, path.as_os_str().as_encoded_bytes());
    let b = digest.as_ref();
    format!("{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3])
}

#[derive(Debug, Serialize, Deserialize)]
struct ServicePref {
    background: String,
    #[serde(default)]
    at: String,
}

/// Whether the user previously declined (or uninstalled) the background
/// service for `root`.
///
/// A missing, unreadable, malformed, or unrecognized `<root>/service.json`
/// counts as "no choice yet" (`false`) and never fails.
pub(crate) fn declined(root: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join(PREF_FILE)) else {
        return false;
    };
    serde_json::from_str::<ServicePref>(&text).is_ok_and(|pref| pref.background == "declined")
}

/// Record in `<root>/service.json` that the user declined the background
/// service on this computer.
pub(crate) fn record_declined(root: &Path) -> Result<(), CliError> {
    let at = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("RFC 3339 writes an instant of UTC");
    let pref = ServicePref {
        background: "declined".to_string(),
        at,
    };
    let json = serde_json::to_string(&pref)
        .map_err(|e| CliError::internal(format!("serialize {PREF_FILE}: {e}")))?;
    write_atomic(&root.join(PREF_FILE), &json)
}

/// Remove `<root>/service.json` if present (called when a service is installed).
pub(crate) fn clear_declined(root: &Path) -> Result<(), CliError> {
    let path = root.join(PREF_FILE);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CliError::internal(format!("{}: {e}", path.display()))),
    }
}

/// Whether stdin and stderr are both connected to a terminal and `--json` was
/// not passed.
pub(crate) fn terminal_interactive(json: bool) -> bool {
    use std::io::IsTerminal as _;
    !json && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Environment conditions where the background service should not be offered
/// automatically. Filled once via [`Where::probe`] in production code and
/// constructed by hand in tests so no test reads the real `CI` variable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Where {
    pub is_root: bool,
    pub in_ci: bool,
    pub in_container: bool,
}

impl Where {
    /// Probe the current process environment once.
    pub(crate) fn probe() -> Self {
        // Windows has no uid 0 to be
        #[cfg(unix)]
        // SAFETY: `geteuid` has no preconditions and cannot fail.
        let is_root = unsafe { libc::geteuid() == 0 };
        #[cfg(not(unix))]
        let is_root = false;
        let in_ci = std::env::var_os("CI").is_some_and(|v| !v.is_empty());
        let in_container =
            Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists();
        Self {
            is_root,
            in_ci,
            in_container,
        }
    }

    pub(crate) fn not_here_reason(&self) -> Option<&'static str> {
        if self.is_root {
            Some("running as root")
        } else if self.in_ci {
            Some("CI is set")
        } else if self.in_container {
            Some("inside a container")
        } else {
            None
        }
    }
}

/// Outcome of offering to install the background user service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    Installed(InstallReport),
    AlreadyInstalled,
    Declined,
    NotHere(String),
    Hinted,
}

/// Offer to install the background user service from a single entry point
/// (`app`, `self update`), parameterized so tests can substitute [`Fake`] and
/// a hand-built [`Where`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn offer(
    mgr: Result<&dyn Manager, &CliError>,
    root: &Path,
    default_root: Option<&Path>,
    binary: &Path,
    log: Option<PathBuf>,
    timeout: Duration,
    interactive: bool,
    where_: Where,
) -> Result<Offer, CliError> {
    offer_with(
        mgr,
        root,
        default_root,
        binary,
        log,
        timeout,
        interactive,
        where_,
        crate::ui::confirm,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn offer_with<F>(
    mgr: Result<&dyn Manager, &CliError>,
    root: &Path,
    default_root: Option<&Path>,
    binary: &Path,
    log: Option<PathBuf>,
    timeout: Duration,
    interactive: bool,
    where_: Where,
    confirm: F,
) -> Result<Offer, CliError>
where
    F: FnOnce(&str, &[String], bool) -> Result<Option<bool>, crate::ui::AskError>,
{
    // 1. No service manager (e.g. WSL without systemd) -> NotHere(message).
    //    Nothing is written.
    let mgr = match mgr {
        Ok(mgr) => mgr,
        Err(e) => return Ok(Offer::NotHere(e.message.clone())),
    };

    // 2. `!mgr.manages_processes()` (file-only `ENGRAMMA_SERVICE_DIR`) behaves
    //    like a real manager for everything except waiting (`install_with`
    //    already skips waiting when `!manages_processes()`).

    // 3. Service already installed -> AlreadyInstalled.
    let label = label_with_default(root, default_root);
    if is_installed(mgr, &label)? {
        return Ok(Offer::AlreadyInstalled);
    }

    // 4. Previously declined -> Declined. Never asks again.
    if declined(root) {
        return Ok(Offer::Declined);
    }

    // 5. Environment where a background service must not be offered
    //    automatically (root, CI, container) -> NotHere(reason).
    if let Some(why) = where_.not_here_reason() {
        return Ok(Offer::NotHere(why.to_string()));
    }

    // 6. Not interactive -> Hinted: caller prints one line on stderr; nothing
    //    installed or written.
    if !interactive {
        return Ok(Offer::Hinted);
    }

    // 7. Interactive -> confirm with default yes.
    let help = [OFFER_HELP.to_string()];
    match confirm(OFFER_PROMPT, &help, true) {
        Ok(Some(true)) => {
            let report = install_with(mgr, root, binary, default_root, log, timeout)?;
            let _ = clear_declined(root);
            Ok(Offer::Installed(report))
        }
        Ok(Some(false)) => {
            // remembered, best effort: this run is a no all the same
            let _ = record_declined(root);
            Ok(Offer::Declined)
        }
        Ok(None) | Err(crate::ui::AskError::Interrupted) => Ok(Offer::Declined),
        Err(crate::ui::AskError::NoTerminal) => Ok(Offer::Hinted),
        Err(crate::ui::AskError::Other(e)) => Err(CliError::internal(format!("the terminal: {e}"))),
    }
}

/// Write a unit file atomically via a temporary sibling in the same directory.
pub(crate) fn write_atomic(path: &Path, contents: &str) -> Result<(), CliError> {
    let parent = path
        .parent()
        .ok_or_else(|| CliError::internal(format!("{}: no parent directory", path.display())))?;
    std::fs::create_dir_all(parent)
        .map_err(|e| CliError::internal(format!("{}: {e}", parent.display())))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("service");
    let tmp = parent.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, contents)
        .map_err(|e| CliError::internal(format!("{}: {e}", tmp.display())))?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(CliError::internal(format!("{}: {e}", path.display())));
    }
    Ok(())
}

/// Execute an external command and return its raw output, turning a spawn
/// error into a [`CliError`] that names the command.
pub(crate) fn exec_cmd(program: &str, args: &[&str]) -> Result<Output, CliError> {
    let cmd_str = format_cmd(program, args);
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| CliError::internal(format!("`{cmd_str}` failed to start: {e}")))
}

/// Execute an external command and require exit code 0; any failure becomes a
/// [`CliError`] carrying the command and its stderr.
pub(crate) fn run_cmd(program: &str, args: &[&str]) -> Result<Output, CliError> {
    let out = exec_cmd(program, args)?;
    if !out.status.success() {
        return Err(cmd_failed(program, args, &out));
    }
    Ok(out)
}

pub(crate) fn cmd_failed(program: &str, args: &[&str], out: &Output) -> CliError {
    let cmd_str = format_cmd(program, args);
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let detail = if stderr.is_empty() {
        format!("exited with {}", out.status)
    } else {
        stderr
    };
    CliError::internal(format!("`{cmd_str}` failed: {detail}"))
}

fn format_cmd(program: &str, args: &[&str]) -> String {
    if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    }
}

#[cfg(test)]
pub(crate) mod fake {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    use serde::{Deserialize, Serialize};

    use super::{Manager, State, Unit, write_atomic};
    use crate::output::CliError;

    /// Recorded call against [`Fake`].
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Call {
        Install(Unit),
        Uninstall(String),
        Start(String),
        Stop(String),
        State(String),
    }

    #[derive(Serialize, Deserialize)]
    struct StoredUnit {
        label: String,
        binary: PathBuf,
        root: Option<PathBuf>,
        log: Option<PathBuf>,
    }

    type Hook = Box<dyn Fn(&str) + Send + Sync>;

    /// Test-only [`Manager`] that records every call and writes unit files
    /// inside a temporary directory, never touching launchd or systemd.
    pub struct Fake {
        dir: PathBuf,
        calls: Mutex<Vec<Call>>,
        running: Mutex<HashMap<String, u32>>,
        pid_on_start: Option<u32>,
        manages: bool,
        on_install: Option<Hook>,
        on_start: Option<Hook>,
        on_stop: Option<Hook>,
    }

    impl Fake {
        pub fn new(dir: PathBuf) -> Self {
            Self {
                dir,
                calls: Mutex::new(Vec::new()),
                running: Mutex::new(HashMap::new()),
                pid_on_start: Some(std::process::id()),
                manages: true,
                on_install: None,
                on_start: None,
                on_stop: None,
            }
        }

        #[allow(dead_code)]
        pub fn with_pid(mut self, pid: Option<u32>) -> Self {
            self.pid_on_start = pid;
            self
        }

        #[allow(dead_code)]
        pub fn with_manages_processes(mut self, manages: bool) -> Self {
            self.manages = manages;
            self
        }

        #[allow(dead_code)]
        pub fn with_on_install<F>(mut self, f: F) -> Self
        where
            F: Fn(&str) + Send + Sync + 'static,
        {
            self.on_install = Some(Box::new(f));
            self
        }

        #[allow(dead_code)]
        pub fn with_on_start<F>(mut self, f: F) -> Self
        where
            F: Fn(&str) + Send + Sync + 'static,
        {
            self.on_start = Some(Box::new(f));
            self
        }

        #[allow(dead_code)]
        pub fn with_on_stop<F>(mut self, f: F) -> Self
        where
            F: Fn(&str) + Send + Sync + 'static,
        {
            self.on_stop = Some(Box::new(f));
            self
        }

        pub fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap(/* t */).clone()
        }

        pub fn file_path(&self, label: &str) -> PathBuf {
            self.dir.join(format!("{label}.fake.json"))
        }

        #[allow(dead_code)]
        pub fn set_running(&self, label: &str, pid: Option<u32>) {
            let mut running = self.running.lock().unwrap(/* t */);
            match pid {
                Some(p) => {
                    running.insert(label.to_string(), p);
                }
                None => {
                    running.remove(label);
                }
            }
        }

        #[allow(dead_code)]
        pub fn dir(&self) -> &Path {
            &self.dir
        }
    }

    impl Manager for Fake {
        fn install(&self, unit: &Unit) -> Result<(), CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::Install(unit.clone()));
            let stored = StoredUnit {
                label: unit.label.clone(),
                binary: unit.binary.clone(),
                root: unit.root.clone(),
                log: unit.log.clone(),
            };
            let json = serde_json::to_string_pretty(&stored)
                .map_err(|e| CliError::internal(e.to_string()))?;
            write_atomic(&self.file_path(&unit.label), &json)?;
            if let Some(pid) = self.pid_on_start {
                self.running
                    .lock()
                    .unwrap(/* t */)
                    .insert(unit.label.clone(), pid);
            }
            if let Some(hook) = &self.on_install {
                hook(&unit.label);
            }
            Ok(())
        }

        fn uninstall(&self, label: &str) -> Result<(), CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::Uninstall(label.to_string()));
            self.running.lock().unwrap(/* t */).remove(label);
            let path = self.file_path(label);
            match std::fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(CliError::internal(format!("{}: {e}", path.display()))),
            }
        }

        fn start(&self, label: &str) -> Result<(), CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::Start(label.to_string()));
            if !self.file_path(label).exists() {
                return Err(CliError::usage(format!(
                    "service `{label}` is not installed"
                )));
            }
            if let Some(pid) = self.pid_on_start {
                self.running
                    .lock()
                    .unwrap(/* t */)
                    .insert(label.to_string(), pid);
            }
            if let Some(hook) = &self.on_start {
                hook(label);
            }
            Ok(())
        }

        fn stop(&self, label: &str) -> Result<(), CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::Stop(label.to_string()));
            self.running.lock().unwrap(/* t */).remove(label);
            if let Some(hook) = &self.on_stop {
                hook(label);
            }
            Ok(())
        }

        fn state(&self, label: &str) -> Result<State, CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::State(label.to_string()));
            if let Some(&pid) = self.running.lock().unwrap(/* t */).get(label) {
                return Ok(State::Running { pid });
            }
            if self.file_path(label).exists() {
                Ok(State::Stopped)
            } else {
                Ok(State::Absent)
            }
        }

        fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError> {
            let path = self.file_path(label);
            let Ok(text) = std::fs::read_to_string(&path) else {
                return Ok(None);
            };
            let stored: StoredUnit = serde_json::from_str(&text)
                .map_err(|e| CliError::internal(format!("{}: {e}", path.display())))?;
            Ok(Some(stored.binary))
        }

        fn manages_processes(&self) -> bool {
            self.manages
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Call, Fake};
    use super::*;

    fn test_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder")
    }

    #[test]
    fn label_uses_default_for_default_root_and_sha256_prefix_otherwise() {
        let dir = test_dir();
        let home = dir.path().join("home");
        let default = home.join(".engramma");
        let other = home.join("work-memory");
        std::fs::create_dir_all(&default).unwrap(/* t */);
        std::fs::create_dir_all(&other).unwrap(/* t */);

        // Default root (existing or via a non-existent child? exact default root)
        assert_eq!(label_with_default(&default, Some(&default)), DEFAULT_LABEL);

        // Symlink to the default root resolves to the same default label
        let link_default = dir.path().join("default-link");
        std::os::unix::fs::symlink(&default, &link_default).unwrap(/* t */);
        assert_eq!(
            label_with_default(&link_default, Some(&default)),
            DEFAULT_LABEL
        );

        // Non-default root: app.homun.engramma.<8 lowercase hex>
        let other_label = label_with_default(&other, Some(&default));
        let suffix = other_label
            .strip_prefix("app.homun.engramma.")
            .expect(/* t */ "suffixed label");
        assert_eq!(suffix.len(), 8, "8 hex chars: {other_label}");
        assert!(
            suffix
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "lowercase hex: {other_label}"
        );

        // Symlink to the same non-default root produces the exact same label
        let link_other = dir.path().join("other-link");
        std::os::unix::fs::symlink(&other, &link_other).unwrap(/* t */);
        assert_eq!(label_with_default(&link_other, Some(&default)), other_label);

        // A second distinct root produces a different hash
        let third = home.join("notes-memory");
        std::fs::create_dir_all(&third).unwrap(/* t */);
        assert_ne!(label_with_default(&third, Some(&default)), other_label);

        // Public label() on a temp path outside ~/.engramma matches
        assert_eq!(label(&other), other_label);
    }

    #[test]
    fn manager_selection_handles_macos_linux_and_missing_systemd() {
        let dir = test_dir();
        let home = dir.path().join("home");

        // macOS with ENGRAMMA_SERVICE_DIR: file-only mode
        let mac = manager_for("macos", Some(dir.path().to_path_buf()), false, None, None)
            .expect(/* t */ "macos with service dir");
        assert!(!mac.manages_processes());

        // Linux with ENGRAMMA_SERVICE_DIR: file-only mode even without /run/systemd/system
        let lin_dry = manager_for("linux", Some(dir.path().to_path_buf()), false, None, None)
            .expect(/* t */ "linux with service dir");
        assert!(!lin_dry.manages_processes());

        // Linux without /run/systemd/system (e.g. WSL without systemd): usage error
        let err = manager_for("linux", None, false, Some(&home), None)
            .err()
            .expect(/* t */ "linux without systemd fails");
        assert_eq!(err.code, 2, "usage error");
        assert_eq!(err.message, NO_MANAGER_MSG);

        // Linux with /run/systemd/system: real systemd manager
        let lin = manager_for("linux", None, true, Some(&home), None)
            .expect(/* t */ "linux with systemd");
        assert!(lin.manages_processes());

        // Windows: the person's own Run key, or files with ENGRAMMA_SERVICE_DIR
        for dir in [None, Some(dir.path().to_path_buf())] {
            let real = dir.is_none();
            let win = manager_for("windows", dir, false, Some(&home), None)
                .expect(/* t */ "windows has a service");
            assert_eq!(win.manages_processes(), real);
        }

        // Unknown OS: same usage error
        let other = manager_for("freebsd", None, false, Some(&home), None)
            .err()
            .expect(/* t */ "unsupported os");
        assert_eq!(other.code, 2);
        assert_eq!(other.message, NO_MANAGER_MSG);
    }

    #[test]
    fn external_command_failure_becomes_cli_error_with_command_and_stderr() {
        let err = run_cmd("sh", &["-c", "echo 'boom on stderr' >&2; exit 7"]).unwrap_err();
        assert_eq!(err.code, 4);
        assert!(err.message.contains("sh -c"), "{}", err.message);
        assert!(err.message.contains("boom on stderr"), "{}", err.message);

        let missing = run_cmd("/nonexistent/engramma-no-such-bin", &["arg"]).unwrap_err();
        assert_eq!(missing.code, 4);
        assert!(
            missing
                .message
                .contains("/nonexistent/engramma-no-such-bin"),
            "{}",
            missing.message
        );
    }

    #[test]
    fn fake_manager_records_calls_and_writes_files() {
        let dir = test_dir();
        let fake = Fake::new(dir.path().to_path_buf()).with_pid(Some(4242));
        let unit = Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        };

        assert_eq!(fake.state(DEFAULT_LABEL).unwrap(/* t */), State::Absent);
        assert_eq!(fake.installed_binary(DEFAULT_LABEL).unwrap(/* t */), None);

        fake.install(&unit).unwrap(/* t */);
        assert!(fake.file_path(DEFAULT_LABEL).exists());
        assert_eq!(
            fake.state(DEFAULT_LABEL).unwrap(/* t */),
            State::Running { pid: 4242 }
        );
        assert_eq!(
            fake.installed_binary(DEFAULT_LABEL).unwrap(/* t */),
            Some(PathBuf::from("/home/claudio/.cargo/bin/engramma"))
        );

        fake.stop(DEFAULT_LABEL).unwrap(/* t */);
        assert_eq!(fake.state(DEFAULT_LABEL).unwrap(/* t */), State::Stopped);

        fake.start(DEFAULT_LABEL).unwrap(/* t */);
        assert_eq!(
            fake.state(DEFAULT_LABEL).unwrap(/* t */),
            State::Running { pid: 4242 }
        );

        fake.uninstall(DEFAULT_LABEL).unwrap(/* t */);
        assert!(!fake.file_path(DEFAULT_LABEL).exists());
        assert_eq!(fake.state(DEFAULT_LABEL).unwrap(/* t */), State::Absent);

        assert_eq!(
            fake.calls(),
            vec![
                Call::State(DEFAULT_LABEL.into()),
                Call::Install(unit),
                Call::State(DEFAULT_LABEL.into()),
                Call::Stop(DEFAULT_LABEL.into()),
                Call::State(DEFAULT_LABEL.into()),
                Call::Start(DEFAULT_LABEL.into()),
                Call::State(DEFAULT_LABEL.into()),
                Call::Uninstall(DEFAULT_LABEL.into()),
                Call::State(DEFAULT_LABEL.into()),
            ]
        );
    }

    #[test]
    fn is_build_binary_detects_target_directory_only() {
        assert!(is_build_binary(Path::new(
            "/home/claudio/engramma/target/debug/engramma"
        )));
        assert!(is_build_binary(Path::new(
            "/home/claudio/engramma/target/release/engramma"
        )));
        assert!(!is_build_binary(Path::new(
            "/home/claudio/.cargo/bin/engramma"
        )));
        assert!(!is_build_binary(Path::new(
            "/home/claudio/my-target/bin/engramma"
        )));
    }

    /// The suffix of a label is the SHA-256 of the path's own bytes — the
    /// ones the services already installed were named by. The values are
    /// the digest of those bytes, computed apart from this code.
    #[test]
    fn the_short_hash_is_of_the_path_bytes() {
        assert_eq!(
            short_sha256(Path::new("/home/claudio/.engramma")),
            "6e326b81"
        );
        assert_eq!(
            short_sha256(Path::new("/home/claudio/memorie/lavoro")),
            "f0675a5c"
        );
        // a name outside ASCII: its bytes, not its characters
        assert_eq!(short_sha256(Path::new("/tmp/à")), "5428ce48");
    }

    /// Write a live `serve.json` pointing at `listener`'s port and this process.
    fn write_live_discovery(
        root: &Path,
        listener: &std::net::TcpListener,
        version: Option<&str>,
    ) -> u16 {
        let port = listener.local_addr().unwrap(/* t */).port();
        let about = discovery::Discovery {
            version: version.map(str::to_string),
            ..discovery::Discovery::starting(
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                port,
                "a".repeat(64),
            )
        };
        discovery::write(root, &about).unwrap(/* t */);
        port
    }

    #[test]
    fn install_reinstalls_existing_waits_for_live_and_warns_on_build_binary() {
        let dir = test_dir();
        let root = dir.path().join("home/.engramma");
        let svc_dir = dir.path().join("services");
        let bin = dir.path().join("target/debug/engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        std::fs::create_dir_all(bin.parent().unwrap(/* t */)).unwrap(/* t */);
        std::fs::write(&bin, b"").unwrap(/* t */);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let port = write_live_discovery(&root, &listener, Some("0.7.5"));

        let fake = Fake::new(svc_dir);
        let first = install_with(
            &fake,
            &root,
            &bin,
            Some(&root),
            None,
            Duration::from_millis(200),
        )
        .unwrap(/* t */);
        assert_eq!(first.label, DEFAULT_LABEL);
        assert!(first.running);
        assert_eq!(first.pid, Some(std::process::id()));
        assert_eq!(first.port, Some(port));
        assert!(first.build_binary);
        assert_eq!(
            first.format_human(),
            vec![
                format!(
                    "service: running · {DEFAULT_LABEL} · pid {}",
                    std::process::id()
                ),
                format!("warning: {BUILD_BINARY_WARNING}"),
            ]
        );

        // Installing a second time uninstalls first, then installs again.
        let _second = install_with(
            &fake,
            &root,
            &bin,
            Some(&root),
            None,
            Duration::from_millis(200),
        )
        .unwrap(/* t */);
        let calls = fake.calls();
        let uninstalls = calls
            .iter()
            .filter(|c| matches!(c, Call::Uninstall(_)))
            .count();
        let installs = calls
            .iter()
            .filter(|c| matches!(c, Call::Install(_)))
            .count();
        assert_eq!(uninstalls, 1, "reinstall calls uninstall once: {calls:?}");
        assert_eq!(installs, 2, "install called twice: {calls:?}");

        drop(listener);
    }

    #[test]
    fn install_errors_when_serve_json_does_not_respond_in_time() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services"));
        let err = install_with(
            &fake,
            &root,
            Path::new("/home/claudio/.cargo/bin/engramma"),
            Some(&root),
            None,
            Duration::from_millis(50),
        )
        .unwrap_err();
        assert_eq!(err.code, 4);
        assert!(err.message.contains("serve.json"), "{}", err.message);
    }

    #[test]
    fn uninstall_reports_not_installed_cleanly_and_removes_when_present() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services"));

        let absent = uninstall_with(&fake, &root, Some(&root)).unwrap(/* t */);
        assert!(!absent.was_installed);
        assert!(!absent.uninstalled);
        assert_eq!(absent.format_human(), vec!["service: not installed"]);

        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        })
        .unwrap(/* t */);
        let removed = uninstall_with(&fake, &root, Some(&root)).unwrap(/* t */);
        assert!(removed.was_installed);
        assert!(removed.uninstalled);
        assert_eq!(
            removed.format_human(),
            vec![format!("service: uninstalled · {DEFAULT_LABEL}")]
        );
        assert_eq!(fake.state(DEFAULT_LABEL).unwrap(/* t */), State::Absent);
    }

    #[test]
    fn status_covers_absent_stopped_running_mismatch_legacy_and_missing_binary() {
        let dir = test_dir();
        let root = dir.path().join("home/.engramma");
        let bin = dir.path().join("bin/engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        std::fs::create_dir_all(bin.parent().unwrap(/* t */)).unwrap(/* t */);
        std::fs::write(&bin, b"").unwrap(/* t */);

        let fake = Fake::new(dir.path().join("services"));

        // 1. Not installed
        let s0 = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(!s0.installed);
        assert_eq!(s0.state, State::Absent);
        assert_eq!(
            s0.format_human(),
            vec![format!("service: not installed ({DEFAULT_LABEL})")]
        );
        assert_eq!(s0.to_json()["installed"], false);
        assert_eq!(s0.to_json()["state"], "absent");

        // 2. Installed & running, matching version
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let port = write_live_discovery(&root, &listener, Some("0.7.5"));
        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: bin.clone(),
            root: None,
            log: None,
        })
        .unwrap(/* t */);

        let s1 = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(s1.installed);
        assert_eq!(
            s1.state,
            State::Running {
                pid: std::process::id()
            }
        );
        assert_eq!(s1.port, Some(port));
        assert_eq!(s1.binary_exists, Some(true));
        assert!(!s1.version_mismatch);
        let lines1 = s1.format_human().join("\n");
        assert!(lines1.contains(&format!(
            "running · pid {} · port {port}",
            std::process::id()
        )));
        assert!(lines1.contains("(exists)"));
        assert!(!lines1.contains("engramma app restarts it"));

        // 3. Version mismatch (service runs 0.7.4, binary is 0.7.5)
        write_live_discovery(&root, &listener, Some("0.7.4"));
        let s2 = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(s2.version_mismatch);
        assert_eq!(s2.running_version.as_deref(), Some("0.7.4"));
        let lines2 = s2.format_human().join("\n");
        assert!(
            lines2
                .contains("the service runs 0.7.4, the binary is 0.7.5: engramma app restarts it"),
            "{lines2}"
        );
        assert_eq!(s2.to_json()["version_mismatch"], true);

        // 4. Legacy 5-key serve.json (v0.7.4, no `version` key) -> unknown
        write_live_discovery(&root, &listener, None);
        let s3 = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(s3.version_mismatch);
        assert_eq!(s3.running_version, None);
        let lines3 = s3.format_human().join("\n");
        assert!(
            lines3.contains("version: unknown (binary: 0.7.5)"),
            "{lines3}"
        );
        assert!(
            lines3.contains(
                "the service runs unknown, the binary is 0.7.5: engramma app restarts it"
            ),
            "{lines3}"
        );
        assert_eq!(s3.to_json()["running_version"], serde_json::Value::Null);

        // 5. Stopped and binary gone on disk (listener dropped first -> no holder)
        drop(listener);
        fake.stop(DEFAULT_LABEL).unwrap(/* t */);
        std::fs::remove_file(&bin).unwrap(/* t */);
        let s4 = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(s4.installed);
        assert_eq!(s4.state, State::Stopped);
        assert_eq!(s4.held_by, None);
        assert_eq!(s4.binary_exists, Some(false));
        let lines4 = s4.format_human().join("\n");
        assert!(lines4.contains("state: stopped"), "{lines4}");
        assert!(lines4.contains("(missing)"), "{lines4}");
        assert!(lines4.contains("binary gone"), "{lines4}");
        assert!(!lines4.contains("held by pid"), "{lines4}");
        assert_eq!(s4.to_json()["held_by"], serde_json::Value::Null);
    }

    #[test]
    fn install_and_status_do_not_claim_a_foreign_serve_holding_the_root() {
        let dir = test_dir();
        let root = dir.path().join("home/.engramma");
        let bin = dir.path().join("bin/engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        std::fs::create_dir_all(bin.parent().unwrap(/* t */)).unwrap(/* t */);
        std::fs::write(&bin, b"").unwrap(/* t */);

        // Another live `serve` process (represented by this process + open listener)
        // already holds `root` via `serve.json`.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let _port = write_live_discovery(&root, &listener, Some("0.7.5"));
        let holder = std::process::id();

        // Case 1: Fake reports State::Stopped (the service saw the holder and exited 0).
        let fake = Fake::new(dir.path().join("services")).with_pid(None);
        let report = install_with(
            &fake,
            &root,
            &bin,
            Some(&root),
            None,
            Duration::from_millis(200),
        )
        .unwrap(/* t */);
        assert!(!report.running);
        assert_eq!(report.pid, None);
        assert_eq!(report.port, None);
        assert_eq!(report.held_by, Some(holder));
        assert_eq!(
            report.format_human(),
            vec![format!(
                "service: installed · {DEFAULT_LABEL} · idle: the root is held by pid {holder} (stop it, then engramma app)"
            )]
        );
        let j = report.to_json();
        assert_eq!(j["running"], false);
        assert_eq!(j["pid"], serde_json::Value::Null);
        assert_eq!(j["held_by"], holder);

        let status = status_with(&fake, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert!(status.installed);
        assert_eq!(status.state, State::Stopped);
        assert_eq!(status.pid, None);
        assert_eq!(status.port, None);
        assert_eq!(status.held_by, Some(holder));
        assert!(!status.version_mismatch);
        let status_lines = status.format_human();
        assert!(
            status_lines.iter().any(|l| l == "state: stopped"),
            "{status_lines:?}"
        );
        assert!(
            status_lines
                .iter()
                .any(|l| l == &format!("the root is held by pid {holder}, not by the service")),
            "{status_lines:?}"
        );
        let sj = status.to_json();
        assert_eq!(sj["state"], "stopped");
        assert_eq!(sj["held_by"], holder);

        // Case 2: Service state has a different pid from `serve.json` — still never claims holder.
        let other_pid = holder.wrapping_add(1).max(1);
        let fake_other = Fake::new(dir.path().join("services-other")).with_pid(Some(other_pid));
        let report2 = install_with(
            &fake_other,
            &root,
            &bin,
            Some(&root),
            None,
            Duration::from_millis(120),
        )
        .unwrap(/* t */);
        assert!(!report2.running);
        assert_eq!(report2.pid, None);
        assert_eq!(report2.held_by, Some(holder));

        let status2 = status_with(&fake_other, &root, Some(&root), "0.7.5").unwrap(/* t */);
        assert_eq!(status2.held_by, Some(holder));
        assert_eq!(status2.port, None);
        assert_eq!(status2.to_json()["held_by"], holder);

        drop(listener);
    }

    #[test]
    fn declined_preference_roundtrip_and_broken_files() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let pref = root.join(PREF_FILE);

        // Missing file -> not declined.
        assert!(!declined(&root));

        // Recording writes {"background":"declined","at":"<RFC 3339>"} atomically.
        record_declined(&root).unwrap(/* t */);
        assert!(declined(&root));
        let text = std::fs::read_to_string(&pref).unwrap(/* t */);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap(/* t */);
        assert_eq!(v["background"], "declined");
        let at = v["at"].as_str().expect(/* t */ "at timestamp");
        let parsed = OffsetDateTime::parse(at, &Rfc3339)
            .unwrap_or_else(|e| panic!("`at` is not RFC 3339 ({e}): {at}"));
        assert_eq!(parsed.offset(), time::UtcOffset::UTC);
        assert_eq!(v.as_object().unwrap(/* t */).len(), 2);

        // Clearing removes the file and succeeds when already absent.
        clear_declined(&root).unwrap(/* t */);
        assert!(!pref.exists());
        assert!(!declined(&root));
        clear_declined(&root).unwrap(/* t */);

        // Broken JSON, empty file, wrong types, or unknown values -> not declined.
        for bad in [
            "",
            "{ broken json",
            "[]",
            "null",
            r#"{"at":"2026-12-12T00:00:00Z"}"#,
            r#"{"background":"unknown","at":"2026-12-12T00:00:00Z"}"#,
            r#"{"background":true,"at":"2026-12-12T00:00:00Z"}"#,
        ] {
            std::fs::write(&pref, bad).unwrap(/* t */);
            assert!(
                !declined(&root),
                "bad service.json must not count as declined: {bad}"
            );
        }

        // Even a directory at service.json does not break declined().
        std::fs::remove_file(&pref).unwrap(/* t */);
        std::fs::create_dir(&pref).unwrap(/* t */);
        assert!(!declined(&root));
    }

    #[test]
    fn uninstall_records_declined_only_when_installed_and_install_clears_it() {
        let dir = test_dir();
        let root = dir.path().join("home/.engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        // Uninstalling when nothing is installed does NOT record a decline.
        let absent = uninstall_with(&fake, &root, Some(&root)).unwrap(/* t */);
        assert!(!absent.was_installed);
        assert!(!declined(&root));
        assert!(!root.join(PREF_FILE).exists());

        // Install, then uninstall -> records declined.
        install_with(&fake, &root, bin, Some(&root), None, Duration::from_millis(50))
            .unwrap(/* t */);
        assert!(!declined(&root));

        let removed = uninstall_with(&fake, &root, Some(&root)).unwrap(/* t */);
        assert!(removed.was_installed);
        assert!(declined(&root));
        assert!(root.join(PREF_FILE).exists());

        // Re-installing clears the recorded decline.
        install_with(&fake, &root, bin, Some(&root), None, Duration::from_millis(50))
            .unwrap(/* t */);
        assert!(!declined(&root));
        assert!(!root.join(PREF_FILE).exists());
    }

    fn normal_where() -> Where {
        Where {
            is_root: false,
            in_ci: false,
            in_container: false,
        }
    }

    fn must_not_ask(
        _prompt: &str,
        _help: &[String],
        _default: bool,
    ) -> Result<Option<bool>, crate::ui::AskError> {
        panic!("offer must not prompt in this rule");
    }

    #[test]
    fn offer_rule1_no_manager_returns_not_here_and_writes_nothing() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let err = CliError::usage(NO_MANAGER_MSG);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let res = offer_with(
            Err(&err),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            true,
            normal_where(),
            must_not_ask,
        )
        .unwrap(/* t */);
        assert_eq!(res, Offer::NotHere(NO_MANAGER_MSG.to_string()));
        assert!(!root.join(PREF_FILE).exists());
    }

    #[test]
    fn offer_rule2_file_only_manager_installs_without_waiting() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            true,
            normal_where(),
            |_, _, _| Ok(Some(true)),
        )
        .unwrap(/* t */);
        match res {
            Offer::Installed(report) => {
                assert_eq!(report.label, DEFAULT_LABEL);
                assert!(
                    !report.running,
                    "file-only mode does not wait for serve.json"
                );
            }
            other => panic!("expected Installed, got {other:?}"),
        }
        assert!(fake.file_path(DEFAULT_LABEL).exists());
    }

    #[test]
    fn offer_rule3_already_installed_returns_already_installed_without_asking() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");
        install_with(&fake, &root, bin, Some(&root), None, Duration::from_millis(50))
            .unwrap(/* t */);

        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            true,
            normal_where(),
            must_not_ask,
        )
        .unwrap(/* t */);
        assert_eq!(res, Offer::AlreadyInstalled);
        assert_eq!(
            fake.calls()
                .iter()
                .filter(|c| matches!(c, Call::Install(_)))
                .count(),
            1
        );
    }

    #[test]
    fn offer_rule4_previously_declined_returns_declined_without_asking() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        record_declined(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            true,
            normal_where(),
            must_not_ask,
        )
        .unwrap(/* t */);
        assert_eq!(res, Offer::Declined);
        assert!(!fake.calls().iter().any(|c| matches!(c, Call::Install(_))));
    }

    #[test]
    fn offer_rule5_root_ci_and_container_return_not_here_without_asking() {
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");
        let cases = [
            (
                Where {
                    is_root: true,
                    in_ci: false,
                    in_container: false,
                },
                "root",
            ),
            (
                Where {
                    is_root: false,
                    in_ci: true,
                    in_container: false,
                },
                "CI",
            ),
            (
                Where {
                    is_root: false,
                    in_ci: false,
                    in_container: true,
                },
                "container",
            ),
        ];

        for (where_, needle) in cases {
            let dir = test_dir();
            let root = dir.path().join("root");
            std::fs::create_dir_all(&root).unwrap(/* t */);
            let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);

            let res = offer_with(
                Ok(&fake),
                &root,
                Some(&root),
                bin,
                None,
                Duration::from_millis(50),
                true,
                where_,
                must_not_ask,
            )
            .unwrap(/* t */);
            match res {
                Offer::NotHere(why) => {
                    assert!(
                        why.contains(needle),
                        "expected `{needle}` in reason, got `{why}`"
                    );
                }
                other => panic!("expected NotHere for {where_:?}, got {other:?}"),
            }
            assert!(!fake.calls().iter().any(|c| matches!(c, Call::Install(_))));
            assert!(!root.join(PREF_FILE).exists());
        }
    }

    #[test]
    fn offer_rule6_non_interactive_returns_hinted_and_writes_nothing() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            false,
            normal_where(),
            must_not_ask,
        )
        .unwrap(/* t */);
        assert_eq!(res, Offer::Hinted);
        assert!(!fake.calls().iter().any(|c| matches!(c, Call::Install(_))));
        assert!(!root.join(PREF_FILE).exists());
    }

    #[test]
    fn offer_rule7_interactive_yes_installs_and_clears_pref() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        // A stale/unrecognized service.json does not count as declined and is
        // cleared when the user accepts.
        let pref = root.join(PREF_FILE);
        std::fs::write(&pref, r#"{"background":"other","at":"2026-12-12T00:00:00Z"}"#)
            .unwrap(/* t */);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let root_for_hook = root.clone();
        let port = listener.local_addr().unwrap(/* t */).port();
        let fake = Fake::new(dir.path().join("services")).with_on_install(move |_| {
            let about = discovery::Discovery::starting(
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                port,
                "a".repeat(64),
            );
            discovery::write(&root_for_hook, &about).unwrap(/* t */);
        });
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let mut seen_prompt = None;
        let mut seen_help = None;
        let mut seen_default = None;
        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(500),
            true,
            normal_where(),
            |prompt, help, default| {
                seen_prompt = Some(prompt.to_string());
                seen_help = Some(help.to_vec());
                seen_default = Some(default);
                Ok(Some(true))
            },
        )
        .unwrap(/* t */);

        assert_eq!(seen_prompt.as_deref(), Some(OFFER_PROMPT));
        assert_eq!(seen_help.as_deref(), Some(&[OFFER_HELP.to_string()][..]));
        assert_eq!(seen_default, Some(true));
        match res {
            Offer::Installed(report) => {
                assert_eq!(report.label, DEFAULT_LABEL);
                assert!(report.running);
                assert_eq!(report.port, Some(port));
            }
            other => panic!("expected Installed, got {other:?}"),
        }
        assert!(!pref.exists(), "accepting clears any leftover service.json");
        assert!(!declined(&root));
        drop(listener);
    }

    #[test]
    fn offer_rule7_interactive_no_writes_declined() {
        let dir = test_dir();
        let root = dir.path().join("root");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
        let bin = Path::new("/home/claudio/.cargo/bin/engramma");

        let res = offer_with(
            Ok(&fake),
            &root,
            Some(&root),
            bin,
            None,
            Duration::from_millis(50),
            true,
            normal_where(),
            |_, _, _| Ok(Some(false)),
        )
        .unwrap(/* t */);
        assert_eq!(res, Offer::Declined);
        assert!(declined(&root), "answering no writes service.json");
        assert!(!fake.calls().iter().any(|c| matches!(c, Call::Install(_))));
    }

    #[test]
    fn offer_rule7_interactive_ctrl_c_or_esc_does_not_write_declined() {
        for response in [Ok(None), Err(crate::ui::AskError::Interrupted)] {
            let dir = test_dir();
            let root = dir.path().join("root");
            std::fs::create_dir_all(&root).unwrap(/* t */);
            let fake = Fake::new(dir.path().join("services")).with_manages_processes(false);
            let bin = Path::new("/home/claudio/.cargo/bin/engramma");

            let res = offer_with(
                Ok(&fake),
                &root,
                Some(&root),
                bin,
                None,
                Duration::from_millis(50),
                true,
                normal_where(),
                |_, _, _| response,
            )
            .unwrap(/* t */);
            assert_eq!(res, Offer::Declined);
            assert!(
                !root.join(PREF_FILE).exists(),
                "Ctrl-C / Esc must not write service.json"
            );
            assert!(!declined(&root));
            assert!(!fake.calls().iter().any(|c| matches!(c, Call::Install(_))));
        }
    }
}
