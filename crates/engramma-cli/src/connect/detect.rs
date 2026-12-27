// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the machine `connect` looks at — the home ([`crate::platform::home_dir`]),
//! the `PATH`, the terminal — read from the environment, so a proof can
//! lend a fake one (`tests/common/connect_machine.rs`). Nothing here writes.

use std::io::IsTerminal as _;
use std::path::{Component, Path, PathBuf};

/// Where the clients live on this computer.
#[derive(Clone, Debug)]
pub struct Machine {
    /// The home, when there is one (`$HOME` on Unix, `%USERPROFILE%` on
    /// Windows — [`crate::platform::home_dir`]): the folders of the
    /// clients hang from it.
    pub home: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME` or `~/.config`: where OpenCode, and VS Code on
    /// Linux, keep their configuration.
    pub config: Option<PathBuf>,
    /// `$COPILOT_HOME` or `~/.copilot`: the native destination of VS Code's
    /// Copilot harness.
    pub copilot: Option<PathBuf>,
    /// `$CLAUDE_CONFIG_DIR`, when it is set: Claude Code then keeps its
    /// configuration and its settings in it, and none under HOME.
    pub claude: Option<PathBuf>,
    /// `$CODEX_HOME`, when it is set: Codex's folder, in place of `~/.codex`.
    pub codex: Option<PathBuf>,
    /// The directories of the `PATH`, in order.
    pub path: Vec<PathBuf>,
    /// v0.7.2: inside WSL, the Windows side — where the apps installed on
    /// Windows keep their configuration. `None` outside WSL, or when it
    /// cannot be read.
    pub windows: Option<WindowsSide>,
    /// Where the apps of this computer keep their settings, on Windows.
    pub native: Option<NativeWindows>,
}

/// The folders of the Windows user, as WSL reaches them (`/mnt/c/…`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsSide {
    /// `%USERPROFILE%`: Cursor, Codex, Gemini CLI keep their folder here.
    pub profile: PathBuf,
    /// `%APPDATA%`: Claude Desktop and VS Code keep theirs here.
    pub appdata: PathBuf,
}

impl WindowsSide {
    /// `ENGRAMMA_WINDOWS_PROFILE` and `ENGRAMMA_WINDOWS_APPDATA` when both
    /// are set (an unusual mount, and the proofs) — the first set and empty
    /// says there is none; else, inside WSL, asked of Windows itself.
    fn from_env() -> Option<Self> {
        // on Windows itself the apps are this computer's: seen twice, one
        // file would have two writers
        if cfg!(windows) {
            return None;
        }
        // set and empty: no Windows side, even inside WSL (the proofs)
        if std::env::var_os("ENGRAMMA_WINDOWS_PROFILE").is_some_and(|p| p.is_empty()) {
            return None;
        }
        let given = |name: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        if let (Some(profile), Some(appdata)) = (
            given("ENGRAMMA_WINDOWS_PROFILE"),
            given("ENGRAMMA_WINDOWS_APPDATA"),
        ) {
            return Some(Self { profile, appdata });
        }
        crate::platform::wsl()?;
        Self::ask_windows()
    }

    /// `cmd.exe` says the two folders as Windows writes them; `wslpath`
    /// turns each into the path WSL mounts it at (`/mnt/c` is the default,
    /// `/etc/wsl.conf` may move it). Started from `/mnt/c`: from a Linux
    /// folder cmd.exe warns that it cannot work in a UNC path.
    fn ask_windows() -> Option<Self> {
        let cmd = ["cmd.exe", "/mnt/c/Windows/System32/cmd.exe"]
            .into_iter()
            .find_map(|c| {
                std::process::Command::new(c)
                    .args(["/d", "/c", "echo %USERPROFILE%&echo %APPDATA%"])
                    .current_dir("/mnt/c")
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
            })?;
        let (profile, appdata) = windows_folders(&String::from_utf8_lossy(&cmd.stdout))?;
        let linux = |windows: &str| -> Option<PathBuf> {
            let out = std::process::Command::new("wslpath")
                .args(["-u", windows])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())?;
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (!path.is_empty()).then(|| PathBuf::from(path))
        };
        Some(Self {
            profile: linux(&profile)?,
            appdata: linux(&appdata)?,
        })
    }
}

/// The two lines `cmd.exe` printed — `\r\n` ends them — as two Windows
/// paths. A variable cmd.exe did not know comes back as written
/// (`%APPDATA%`): then there is nothing to go by.
fn windows_folders(out: &str) -> Option<(String, String)> {
    let mut lines = out.lines().map(str::trim).filter(|l| !l.is_empty());
    let profile = lines.next()?.to_string();
    let appdata = lines.next()?.to_string();
    let real = |p: &str| p.len() > 2 && p.as_bytes()[1] == b':' && !p.contains('%');
    (real(&profile) && real(&appdata)).then_some((profile, appdata))
}

impl Machine {
    pub fn from_env() -> Self {
        Self {
            windows: WindowsSide::from_env(),
            ..Self::local_files()
        }
    }

    /// Reading permissions must not run WSL helpers or client programs.
    pub(super) fn local_files() -> Self {
        let home = crate::platform::home_dir();
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|c| c.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(".config")));
        let copilot = std::env::var_os("COPILOT_HOME")
            .map(PathBuf::from)
            .filter(|c| c.is_absolute())
            .or_else(|| home.as_ref().map(|h| h.join(".copilot")));
        // the CLIs of the two inherit these, and take a relative one from
        // the current folder: read otherwise, the file copied and proven
        // would not be the one they write
        let told = |variable: &str| {
            std::env::var_os(variable)
                .filter(|dir| !dir.is_empty())
                .map(|dir| absolute(Path::new(&dir)))
        };
        let path = std::env::var_os("PATH")
            .map(|p| {
                std::env::split_paths(&p)
                    // on Windows an empty or relative folder is no place to
                    // take a program from: it is whatever the current one is
                    .filter(|dir| !cfg!(windows) || dir.is_absolute())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            home,
            config,
            copilot,
            claude: told("CLAUDE_CONFIG_DIR"),
            codex: told("CODEX_HOME"),
            path,
            windows: None,
            native: NativeWindows::from_env(),
        }
    }

    /// Claude Code's configuration, where its MCP servers are.
    pub fn claude_json(&self) -> Option<PathBuf> {
        match &self.claude {
            Some(dir) => Some(dir.join(".claude.json")),
            None => self.under_home(".claude.json"),
        }
    }

    /// Claude Code's settings, where its hooks are.
    pub fn claude_settings(&self) -> Option<PathBuf> {
        match &self.claude {
            Some(dir) => Some(dir.join("settings.json")),
            None => self.under_home(".claude/settings.json"),
        }
    }

    /// The folder of Codex, whether it is there or not.
    pub fn codex_folder(&self) -> Option<PathBuf> {
        self.codex.clone().or_else(|| self.under_home(".codex"))
    }

    /// The folder Claude Desktop keeps its configuration in, when the app is
    /// on this computer. On Windows see [`claude_desktop_in`].
    pub fn claude_desktop(&self) -> Option<PathBuf> {
        match &self.native {
            Some(native) => claude_desktop_in(native),
            None => self.folder(CLAUDE_DESKTOP_MAC),
        }
    }

    /// v0.7.2: a folder of the Windows side, when it is there.
    pub fn windows_folder(&self, under: WindowsDir, relative: &str) -> Option<PathBuf> {
        let p = self.under_windows(under, relative)?;
        p.is_dir().then_some(p)
    }

    /// A path of the Windows side, whether it is there or not.
    pub fn under_windows(&self, under: WindowsDir, relative: &str) -> Option<PathBuf> {
        let side = self.windows.as_ref()?;
        Some(match under {
            WindowsDir::Profile => side.profile.join(relative),
            WindowsDir::AppData => side.appdata.join(relative),
        })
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

/// v0.8.0-beta.8: the two folders the apps of THIS computer keep their
/// settings under, when it is a Windows one and Engramma runs on it
/// natively. Not the Windows side seen from WSL ([`WindowsSide`]): there
/// the apps start Engramma through `wsl.exe`, here they start it as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeWindows {
    /// `%APPDATA%`.
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%`.
    pub local: PathBuf,
}

impl NativeWindows {
    /// The two variables, or where Windows puts the two folders in a
    /// profile that names neither. `None` on every other system.
    fn from_env() -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        let folder = |variable: &str, usual: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| Some(crate::platform::home_dir()?.join("AppData").join(usual)))
        };
        Some(Self {
            roaming: folder("APPDATA", "Roaming")?,
            local: folder("LOCALAPPDATA", "Local")?,
        })
    }
}

/// Where Claude Desktop keeps its configuration on macOS, under HOME.
pub const CLAUDE_DESKTOP_MAC: &str = "Library/Application Support/Claude";

/// The packages Claude Desktop is installed as on Windows.
const CLAUDE_PACKAGES: [&str; 2] = ["Claude_pzs8sxrjxfjjc", "AnthropicPBC.Claude_fnn82j28hfe8t"];

/// The folder Claude Desktop reads on Windows. The packaged app (the
/// installer of today) does not read `%APPDATA%\Claude`, whatever its own
/// "Edit Config" opens: it keeps its files in
/// `%LOCALAPPDATA%\Claude-Data\<package>`, and before that in the private
/// copy the system gave the package
/// (github.com/anthropics/claude-code/issues/26073). The first of these that
/// is there is the one the app moved to last; an entry left in an older one
/// is not read by the app, and connect does not take it for a live one.
fn claude_desktop_in(native: &NativeWindows) -> Option<PathBuf> {
    let moved = CLAUDE_PACKAGES
        .iter()
        .map(|package| native.local.join("Claude-Data").join(package));
    let packaged = CLAUDE_PACKAGES.iter().map(|package| {
        native
            .local
            .join("Packages")
            .join(package)
            .join("LocalCache")
            .join("Roaming")
            .join("Claude")
    });
    moved
        .chain(packaged)
        .chain(std::iter::once(native.roaming.join("Claude")))
        // one that cannot be looked at is not passed over for an older one:
        // the write into it says why
        .find(|folder| folder.try_exists().unwrap_or(true))
}

/// Which folder of the Windows user a path hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowsDir {
    Profile,
    AppData,
}

/// How a program ends its name: on Windows one of three — the `.cmd` is
/// what npm installs, beside a file with no extension that only a Unix shell
/// can run — and nothing elsewhere.
const PROGRAM_ENDS: &[&str] = if cfg!(windows) {
    &[".exe", ".cmd", ".bat"]
} else {
    &[""]
};

/// The first `name` in the directories that is a file one can run.
pub fn executable_in(path: &[PathBuf], name: &str) -> Option<PathBuf> {
    program_in(path, name, PROGRAM_ENDS)
}

/// The search, folder by folder: in each, the ends in their order.
fn program_in(path: &[PathBuf], name: &str, ends: &[&str]) -> Option<PathBuf> {
    path.iter()
        .flat_map(|dir| ends.iter().map(move |end| dir.join(format!("{name}{end}"))))
        .find(|p| is_executable(p))
}

/// Whether a path is a program one can run. On Unix: a file with a run
/// bit. On Windows every file counts: what makes one runnable there is its
/// extension, which the search asked for ([`PROGRAM_ENDS`]).
fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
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
        if cfg!(windows) {
            return format!(r"~\{}", rest.display()).replace('/', r"\");
        }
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
            claude: None,
            codex: None,
            path: Vec::new(),
            windows: None,
            native: None,
        }
    }

    /// What the app of today left behind — the private copy of the package,
    /// `%APPDATA%\Claude` — is not what it reads.
    #[test]
    fn claude_desktop_on_windows_is_where_the_app_moved_last() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder");
        let native = NativeWindows {
            roaming: dir.path().join("Roaming"),
            local: dir.path().join("Local"),
        };
        let mut m = machine();
        m.native = Some(native.clone());
        assert_eq!(m.claude_desktop(), None, "no app");
        let packaged = "Packages/Claude_pzs8sxrjxfjjc/LocalCache/Roaming/Claude";
        for folder in [
            native.roaming.join("Claude"),
            native.local.join(packaged),
            native.local.join("Claude-Data/Claude_pzs8sxrjxfjjc"),
        ] {
            std::fs::create_dir_all(&folder).unwrap(/* t */);
            assert_eq!(m.claude_desktop(), Some(folder));
        }
    }

    /// npm leaves `codex` (a script for a Unix shell) and `codex.cmd` side by
    /// side: on Windows only the second one runs.
    #[test]
    fn a_program_of_windows_is_found_by_its_extension() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder");
        let ends = [".exe", ".cmd", ".bat"];
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap(/* t */)).unwrap(/* t */);
            std::fs::write(&path, "").unwrap(/* t */);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .unwrap(/* t */);
            }
            path
        };
        let path = [dir.path().join("npm"), dir.path().join("native")];
        file("npm/codex");
        assert_eq!(program_in(&path, "codex", &ends), None);
        let native = file("native/codex.exe");
        assert_eq!(program_in(&path, "codex", &ends), Some(native));
        let shim = file("npm/codex.cmd");
        assert_eq!(
            program_in(&path, "codex", &ends),
            Some(shim),
            "the order of the PATH comes before the one of the extensions"
        );
    }

    #[test]
    fn the_windows_folders_are_the_two_lines_cmd_printed() {
        assert_eq!(
            windows_folders("C:\\Users\\Claudio\r\nC:\\Users\\Claudio\\AppData\\Roaming\r\n"),
            Some((
                "C:\\Users\\Claudio".to_string(),
                "C:\\Users\\Claudio\\AppData\\Roaming".to_string()
            ))
        );
        // a variable cmd.exe did not know is written back as it was
        assert_eq!(windows_folders("C:\\Users\\Claudio\r\n%APPDATA%\r\n"), None);
        assert_eq!(windows_folders("C:\\Users\\Claudio\r\n"), None);
        assert_eq!(windows_folders(""), None);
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
