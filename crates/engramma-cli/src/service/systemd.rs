// SPDX-License-Identifier: Apache-2.0

//! Linux systemd user service (`~/.config/systemd/user/<label>.service`).

use std::io::ErrorKind;
use std::path::PathBuf;

use super::{Manager, State, Unit, run_cmd, write_atomic};
use crate::output::CliError;

/// systemd `--user` backend for Linux.
pub struct Systemd {
    dir: PathBuf,
    run_ctl: bool,
}

impl Systemd {
    pub fn new(dir: PathBuf, run_ctl: bool) -> Self {
        Self { dir, run_ctl }
    }

    pub fn unit_name(label: &str) -> String {
        format!("{label}.service")
    }

    pub fn unit_path(&self, label: &str) -> PathBuf {
        self.dir.join(Self::unit_name(label))
    }
}

impl Manager for Systemd {
    fn install(&self, unit: &Unit) -> Result<(), CliError> {
        let path = self.unit_path(&unit.label);
        write_atomic(&path, &render_unit(unit))?;
        if !self.run_ctl {
            return Ok(());
        }
        let name = Self::unit_name(&unit.label);
        run_cmd("systemctl", &["--user", "daemon-reload"])?;
        run_cmd("systemctl", &["--user", "enable", "--now", &name])?;
        Ok(())
    }

    fn uninstall(&self, label: &str) -> Result<(), CliError> {
        let path = self.unit_path(label);
        let name = Self::unit_name(label);
        if self.run_ctl && (path.exists() || self.state(label)? != State::Absent) {
            run_cmd("systemctl", &["--user", "disable", "--now", &name])?;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(CliError::internal(format!("{}: {e}", path.display()))),
        }
        if self.run_ctl {
            run_cmd("systemctl", &["--user", "daemon-reload"])?;
        }
        Ok(())
    }

    fn start(&self, label: &str) -> Result<(), CliError> {
        if !self.unit_path(label).exists() {
            return Err(CliError::usage(format!(
                "service `{label}` is not installed"
            )));
        }
        if !self.run_ctl {
            return Ok(());
        }
        let name = Self::unit_name(label);
        run_cmd("systemctl", &["--user", "start", &name])?;
        Ok(())
    }

    fn stop(&self, label: &str) -> Result<(), CliError> {
        if !self.run_ctl {
            return Ok(());
        }
        let name = Self::unit_name(label);
        run_cmd("systemctl", &["--user", "stop", &name])?;
        Ok(())
    }

    fn state(&self, label: &str) -> Result<State, CliError> {
        let path = self.unit_path(label);
        if !self.run_ctl {
            return Ok(if path.exists() {
                State::Stopped
            } else {
                State::Absent
            });
        }
        let name = Self::unit_name(label);
        let out = run_cmd(
            "systemctl",
            &[
                "--user",
                "show",
                "-p",
                "MainPID",
                "-p",
                "ActiveState",
                &name,
            ],
        )?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        Ok(parse_systemctl_show(&stdout, path.exists()))
    }

    fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError> {
        let path = self.unit_path(label);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(None);
        };
        Ok(parse_unit_binary(&text))
    }

    fn manages_processes(&self) -> bool {
        self.run_ctl
    }
}

/// Render a systemd user service unit file.
pub fn render_unit(unit: &Unit) -> String {
    let mut parts = vec![
        systemd_quote(&unit.binary.to_string_lossy()),
        "serve".to_string(),
        "--service".to_string(),
    ];
    if let Some(root) = &unit.root {
        parts.push("--root".to_string());
        parts.push(systemd_quote(&root.to_string_lossy()));
    }
    let exec_start = parts.join(" ");
    format!(
        "[Unit]\n\
         Description=Engramma local API service\n\
         \n\
         [Service]\n\
         ExecStart={exec_start}\n\
         Restart=on-failure\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

/// Parse the output of `systemctl --user show -p MainPID -p ActiveState <unit>`.
pub(crate) fn parse_systemctl_show(stdout: &str, unit_file_exists: bool) -> State {
    let mut main_pid: u32 = 0;
    let mut active_state = "";
    for line in stdout.lines() {
        if let Some(val) = line.strip_prefix("MainPID=") {
            main_pid = val.trim().parse().unwrap_or(0);
        } else if let Some(val) = line.strip_prefix("ActiveState=") {
            active_state = val.trim();
        }
    }
    if matches!(active_state, "active" | "reloading") && main_pid > 0 {
        State::Running { pid: main_pid }
    } else if unit_file_exists {
        State::Stopped
    } else {
        State::Absent
    }
}

/// Extract the executable path (first token of `ExecStart=`) from a unit file.
pub(crate) fn parse_unit_binary(unit_text: &str) -> Option<PathBuf> {
    let line = unit_text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("ExecStart="))?;
    let mut rest = line.strip_prefix("ExecStart=")?.trim();
    // Strip optional systemd ExecStart prefixes (-, @, +, !, :).
    rest = rest.trim_start_matches(['-', '@', '+', '!', ':']);
    let token = if let Some(after_quote) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = after_quote.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        out.push(escaped);
                    }
                }
                other => out.push(other),
            }
        }
        out
    } else {
        rest.split_whitespace().next()?.to_string()
    };
    let unescaped = token.replace("%%", "%");
    (!unescaped.is_empty()).then(|| PathBuf::from(unescaped))
}

/// Quote a systemd `ExecStart=` argument: double `%` specifiers, and wrap in
/// double quotes only when whitespace or shell-like characters are present.
fn systemd_quote(arg: &str) -> String {
    let pct = arg.replace('%', "%%");
    let needs_quotes = pct.is_empty()
        || pct
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ';'));
    if !needs_quotes {
        return pct;
    }
    let mut out = String::with_capacity(pct.len() + 2);
    out.push('"');
    for ch in pct.chars() {
        match ch {
            '\\' | '"' => {
                out.push('\\');
                out.push(ch);
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir() -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder")
    }

    #[test]
    fn unit_for_default_root_has_expected_sections_and_no_root_flag() {
        let unit = Unit {
            label: "app.homun.engramma".into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        };
        let text = render_unit(&unit);
        assert!(text.contains("ExecStart=/home/claudio/.cargo/bin/engramma serve --service\n"));
        assert!(text.contains("Restart=on-failure\n"));
        assert!(text.contains("WantedBy=default.target\n"));
        assert!(!text.contains("--root"));
        assert_eq!(
            parse_unit_binary(&text),
            Some(PathBuf::from("/home/claudio/.cargo/bin/engramma"))
        );
    }

    #[test]
    fn unit_for_custom_root_quotes_paths_with_spaces_and_percent() {
        let unit = Unit {
            label: "app.homun.engramma.1234abcd".into(),
            binary: PathBuf::from("/home/claudio/my bins/100%/engramma"),
            root: Some(PathBuf::from("/home/claudio/work memory")),
            log: None,
        };
        let text = render_unit(&unit);
        assert!(text.contains(
            "ExecStart=\"/home/claudio/my bins/100%%/engramma\" serve --service --root \"/home/claudio/work memory\"\n"
        ));
        assert_eq!(
            parse_unit_binary(&text),
            Some(PathBuf::from("/home/claudio/my bins/100%/engramma"))
        );
    }

    #[test]
    fn parse_systemctl_show_handles_running_stopped_and_absent() {
        assert_eq!(
            parse_systemctl_show("MainPID=48291\nActiveState=active\n", true),
            State::Running { pid: 48291 }
        );
        assert_eq!(
            parse_systemctl_show("MainPID=0\nActiveState=inactive\n", true),
            State::Stopped
        );
        assert_eq!(
            parse_systemctl_show("MainPID=0\nActiveState=failed\n", true),
            State::Stopped
        );
        assert_eq!(
            parse_systemctl_show("MainPID=0\nActiveState=inactive\n", false),
            State::Absent
        );
    }

    #[test]
    fn systemd_file_only_mode_writes_reads_and_deletes_without_systemctl() {
        let dir = test_dir();
        let mgr = Systemd::new(dir.path().to_path_buf(), false);
        assert!(!mgr.manages_processes());

        let unit = Unit {
            label: "app.homun.engramma".into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        };

        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Absent);
        mgr.install(&unit).unwrap(/* t */);
        let file = mgr.unit_path(&unit.label);
        assert!(file.exists());
        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Stopped);
        assert_eq!(
            mgr.installed_binary(&unit.label).unwrap(/* t */),
            Some(PathBuf::from("/home/claudio/.cargo/bin/engramma"))
        );

        // start and stop are no-ops in file-only mode (never call systemctl)
        mgr.start(&unit.label).unwrap(/* t */);
        mgr.stop(&unit.label).unwrap(/* t */);

        mgr.uninstall(&unit.label).unwrap(/* t */);
        assert!(!file.exists());
        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Absent);
    }
}
