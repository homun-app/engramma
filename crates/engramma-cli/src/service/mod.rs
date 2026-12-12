// SPDX-License-Identifier: Apache-2.0

//! Background user service for `engramma serve` (macOS launchd, Linux systemd).
//!
//! This module is the only place in the codebase that knows about launchd and
//! systemd. Tests substitute [`Fake`] behind [`Manager`], and integration tests
//! point `ENGRAMMA_SERVICE_DIR` at a temporary folder so that [`Launchd`] and
//! [`Systemd`] only read, write, and delete unit files without ever invoking
//! `launchctl` or `systemctl`.

pub mod launchd;
pub mod systemd;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::output::CliError;

/// Base service label for the default data root (`~/.engramma`).
pub const DEFAULT_LABEL: &str = "app.homun.engramma";

/// Environment variable that relocates service unit files and disables
/// `launchctl`/`systemctl` invocations (for tests).
pub const SERVICE_DIR_ENV: &str = "ENGRAMMA_SERVICE_DIR";

/// Error returned on systems without a user service manager (e.g. WSL without
/// systemd).
pub const NO_MANAGER_MSG: &str = "no service manager here: keep Engramma open with engramma app";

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

/// Platform-neutral interface over launchd, systemd, and the test fake.
pub trait Manager {
    /// Write the service unit file, enable it, and start it.
    fn install(&self, unit: &Unit) -> Result<(), CliError>;
    /// Stop the service, disable it, and remove its unit file.
    fn uninstall(&self, label: &str) -> Result<(), CliError>;
    /// Start an already-installed service.
    #[allow(dead_code)] // Called in Tappa 3 (`app`, `self update`).
    fn start(&self, label: &str) -> Result<(), CliError>;
    /// Stop a running service without removing its unit file.
    #[allow(dead_code)] // Called in Tappa 3 (`app`, `self update`, `self uninstall`).
    fn stop(&self, label: &str) -> Result<(), CliError>;
    /// Current state of the service.
    fn state(&self, label: &str) -> Result<State, CliError>;

    /// The executable path configured in the installed service unit, if present.
    #[allow(dead_code)] // Called by `service status` (Compito 7).
    fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError>;

    /// Whether this manager spawns/tracks real OS processes (`false` when
    /// `ENGRAMMA_SERVICE_DIR` is set and only unit files are touched).
    #[allow(dead_code)] // Called by `service install`/`status` (Compito 7).
    fn manages_processes(&self) -> bool {
        true
    }
}

/// Choose the service manager for this operating system.
///
/// When `ENGRAMMA_SERVICE_DIR` is set (and non-empty), the returned manager
/// writes and removes files in that directory and never invokes `launchctl` or
/// `systemctl`. On Linux without systemd (`/run/systemd/system` missing, such
/// as WSL without systemd) and without `ENGRAMMA_SERVICE_DIR`, returns a usage
/// error pointing to `engramma app`.
#[allow(dead_code)] // Called by `service` commands (Compito 7).
pub fn manager() -> Result<Box<dyn Manager>, CliError> {
    let env_dir = std::env::var_os(SERVICE_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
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
        _ => Err(CliError::usage(NO_MANAGER_MSG)),
    }
}

/// Service label for a data root: `app.homun.engramma` for `~/.engramma`, or
/// `app.homun.engramma.<8 lowercase hex chars of SHA-256(canonical path)>` for
/// any other root.
#[allow(dead_code)] // Called by `service` commands (Compito 7).
pub fn label(root: &Path) -> String {
    label_with_default(root, home_default_root().as_deref())
}

/// Whether `root` resolves to the user's default `~/.engramma` directory
/// (ignoring shell-only `ENGRAMMA_ROOT`, which a background service does not
/// inherit).
#[allow(dead_code)] // Called by `service` commands (Compito 7).
pub(crate) fn is_default_root(root: &Path) -> bool {
    let Some(default) = home_default_root() else {
        return false;
    };
    canonical_or_abs(root) == canonical_or_abs(&default)
}

/// Default macOS launchd log file path (`~/Library/Logs/Engramma/serve.log`).
#[allow(dead_code)] // Called by `service install` (Compito 7).
pub(crate) fn default_log_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join("Library/Logs/Engramma/serve.log"))
}

fn home_default_root() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|h| PathBuf::from(h).join(".engramma"))
}

fn label_with_default(root: &Path, default_root: Option<&Path>) -> String {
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

fn short_sha256(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    let digest = ring::digest::digest(&ring::digest::SHA256, path.as_os_str().as_bytes());
    let b = digest.as_ref();
    format!("{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3])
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

    /// Test-only [`Manager`] that records every call and writes unit files
    /// inside a temporary directory, never touching launchd or systemd.
    pub struct Fake {
        dir: PathBuf,
        calls: Mutex<Vec<Call>>,
        running: Mutex<HashMap<String, u32>>,
        pid_on_start: Option<u32>,
        manages: bool,
    }

    impl Fake {
        pub fn new(dir: PathBuf) -> Self {
            Self {
                dir,
                calls: Mutex::new(Vec::new()),
                running: Mutex::new(HashMap::new()),
                pid_on_start: Some(std::process::id()),
                manages: true,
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
            Ok(())
        }

        fn stop(&self, label: &str) -> Result<(), CliError> {
            self.calls
                .lock()
                .unwrap(/* t */)
                .push(Call::Stop(label.to_string()));
            self.running.lock().unwrap(/* t */).remove(label);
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
}
