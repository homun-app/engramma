// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the machine `connect` looks at — `HOME`, the `PATH`, the
//! terminal — read from the environment, so a proof can lend a fake one
//! (`tests/common/connect_machine.rs`). Nothing here writes.

use std::io::IsTerminal as _;
use std::path::{Component, Path, PathBuf};

/// Where the clients live on this computer.
#[derive(Clone, Debug)]
pub struct Machine {
    /// `$HOME`, when there is one: the folders of the clients hang from it.
    pub home: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME` or `~/.config`: where OpenCode, and VS Code on
    /// Linux, keep their configuration.
    pub config: Option<PathBuf>,
    /// `$COPILOT_HOME` or `~/.copilot`: the native destination of VS Code's
    /// Copilot harness.
    pub copilot: Option<PathBuf>,
    /// The directories of the `PATH`, in order.
    pub path: Vec<PathBuf>,
}

impl Machine {
    pub fn from_env() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| !h.as_os_str().is_empty());
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|c| c.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(".config")));
        let copilot = std::env::var_os("COPILOT_HOME")
            .map(PathBuf::from)
            .filter(|c| c.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(".copilot")));
        let path = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        Self {
            home,
            config,
            copilot,
            path,
        }
    }

    /// The executable `name` in the PATH: the first file one can run.
    pub fn program(&self, name: &str) -> Option<PathBuf> {
        executable_in(&self.path, name)
    }

    /// The folder `relative` under HOME, when it is there.
    pub fn folder(&self, relative: &str) -> Option<PathBuf> {
        let p = self.under_home(relative)?;
        p.is_dir().then_some(p)
    }

    /// A path under HOME, whether it is there or not.
    pub fn under_home(&self, relative: &str) -> Option<PathBuf> {
        self.home.as_ref().map(|h| h.join(relative))
    }
}

/// The first `name` in the directories that is a file one can run.
pub fn executable_in(path: &[PathBuf], name: &str) -> Option<PathBuf> {
    path.iter()
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Is stdin a terminal? Only then does connect ask; without one it prints
/// the plan and writes nothing.
pub fn stdin_is_a_terminal() -> bool {
    std::io::stdin().is_terminal()
}

/// The path as a person writes it: `~/…` under HOME.
pub fn tilde(path: &Path, machine: &Machine) -> String {
    if let Some(home) = &machine.home
        && let Ok(rest) = path.strip_prefix(home)
        && !rest.as_os_str().is_empty()
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

/// `path`, absolute: as it is when it already is, else joined to the
/// current folder. A clean path — no `.` to repeat — but not a canonical
/// one: the person's root may be reached through a symlink, and stays so.
pub fn absolute(path: &Path) -> PathBuf {
    let clean: PathBuf = path
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str())
        .collect();
    if clean.is_absolute() {
        clean
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&clean))
            .unwrap_or(clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine {
            home: Some(PathBuf::from("/home/you")),
            config: Some(PathBuf::from("/home/you/.config")),
            copilot: Some(PathBuf::from("/home/you/.copilot")),
            path: Vec::new(),
        }
    }

    #[test]
    fn a_path_under_home_is_written_with_a_tilde() {
        let m = machine();
        assert_eq!(
            tilde(Path::new("/home/you/.cursor/mcp.json"), &m),
            "~/.cursor/mcp.json"
        );
        // a folder whose name merely starts like HOME is not under it
        assert_eq!(tilde(Path::new("/home/yourself/x"), &m), "/home/yourself/x");
        assert_eq!(tilde(Path::new("/home/you"), &m), "/home/you");
    }

    #[test]
    fn a_relative_path_becomes_absolute_without_being_resolved() {
        let abs = absolute(Path::new("./demo/./root"));
        assert!(abs.is_absolute());
        assert!(abs.display().to_string().ends_with("demo/root"), "{abs:?}");
    }

    #[test]
    fn a_program_is_found_only_when_it_can_run() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder");
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::write(dir.path().join("tool"), "#!/bin/sh\n").unwrap(/* t */);
        std::fs::write(dir.path().join("silent"), "#!/bin/sh\n").unwrap(/* t */);
        std::fs::set_permissions(dir.path().join("tool"), std::fs::Permissions::from_mode(0o755))
            .unwrap(/* t */);
        let path = vec![dir.path().to_path_buf()];
        assert_eq!(executable_in(&path, "tool"), Some(dir.path().join("tool")));
        assert_eq!(
            executable_in(&path, "silent"),
            None,
            "no run bit, no program"
        );
        assert_eq!(executable_in(&path, "nope"), None);
    }
}
