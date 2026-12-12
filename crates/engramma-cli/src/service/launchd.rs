// SPDX-License-Identifier: Apache-2.0

//! macOS launchd user agent (`~/Library/LaunchAgents/<label>.plist`).

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{Manager, State, Unit, cmd_failed, exec_cmd, run_cmd, write_atomic};
use crate::output::CliError;

/// How long to wait after `launchctl bootout` for launchd to release the job
/// before returning (avoids the macOS error-5 race on immediate `bootstrap`).
const BOOTOUT_WAIT: Duration = Duration::from_secs(2);

/// launchd backend for macOS user agents.
pub struct Launchd {
    dir: PathBuf,
    run_ctl: bool,
}

impl Launchd {
    pub fn new(dir: PathBuf, run_ctl: bool) -> Self {
        Self { dir, run_ctl }
    }

    pub fn plist_path(&self, label: &str) -> PathBuf {
        self.dir.join(format!("{label}.plist"))
    }

    fn uid() -> u32 {
        // SAFETY: `geteuid` has no preconditions and cannot fail.
        unsafe { libc::geteuid() }
    }

    fn domain() -> String {
        format!("gui/{}", Self::uid())
    }

    fn target(label: &str) -> String {
        format!("gui/{}/{label}", Self::uid())
    }

    fn is_loaded(&self, label: &str) -> Result<bool, CliError> {
        let target = Self::target(label);
        let out = exec_cmd("launchctl", &["print", &target])?;
        Ok(out.status.success())
    }

    fn bootout_if_loaded(&self, label: &str) -> Result<(), CliError> {
        if !self.is_loaded(label)? {
            return Ok(());
        }
        let target = Self::target(label);
        let out = exec_cmd("launchctl", &["bootout", &target])?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            // Exit 3 / 113 ("No such process" / "Could not find specified
            // service"): the job already exited between `print` and `bootout`.
            let gone = matches!(out.status.code(), Some(3 | 113))
                || stderr.contains("No such process")
                || stderr.contains("Could not find");
            if !gone {
                return Err(cmd_failed("launchctl", &["bootout", &target], &out));
            }
        }
        // Wait briefly for launchd to drop the service from the domain so an
        // immediate `bootstrap` (reinstall / restart) does not hit EIO.
        let deadline = Instant::now() + BOOTOUT_WAIT;
        while Instant::now() < deadline {
            if !self.is_loaded(label)? {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

impl Manager for Launchd {
    fn install(&self, unit: &Unit) -> Result<(), CliError> {
        if self.run_ctl
            && let Some(log) = &unit.log
            && let Some(parent) = log.parent()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| CliError::internal(format!("{}: {e}", parent.display())))?;
        }
        let path = self.plist_path(&unit.label);
        write_atomic(&path, &render_plist(unit))?;
        if !self.run_ctl {
            return Ok(());
        }
        let domain = Self::domain();
        let path_str = path.to_string_lossy();
        run_cmd("launchctl", &["bootstrap", &domain, &path_str])?;
        Ok(())
    }

    fn uninstall(&self, label: &str) -> Result<(), CliError> {
        if self.run_ctl {
            self.bootout_if_loaded(label)?;
        }
        let path = self.plist_path(label);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(CliError::internal(format!("{}: {e}", path.display()))),
        }
    }

    fn start(&self, label: &str) -> Result<(), CliError> {
        let path = self.plist_path(label);
        if !path.exists() {
            return Err(CliError::usage(format!(
                "service `{label}` is not installed"
            )));
        }
        if !self.run_ctl {
            return Ok(());
        }
        if self.is_loaded(label)? {
            let target = Self::target(label);
            run_cmd("launchctl", &["kickstart", &target])?;
        } else {
            let domain = Self::domain();
            let path_str = path.to_string_lossy();
            run_cmd("launchctl", &["bootstrap", &domain, &path_str])?;
        }
        Ok(())
    }

    fn stop(&self, label: &str) -> Result<(), CliError> {
        if !self.run_ctl {
            return Ok(());
        }
        self.bootout_if_loaded(label)
    }

    fn state(&self, label: &str) -> Result<State, CliError> {
        let path = self.plist_path(label);
        if !self.run_ctl {
            return Ok(if path.exists() {
                State::Stopped
            } else {
                State::Absent
            });
        }
        let target = Self::target(label);
        let out = exec_cmd("launchctl", &["print", &target])?;
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            Ok(parse_launchctl_print(&stdout))
        } else if path.exists() {
            Ok(State::Stopped)
        } else {
            Ok(State::Absent)
        }
    }

    fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError> {
        let path = self.plist_path(label);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(None);
        };
        Ok(parse_plist_binary(&text))
    }

    fn manages_processes(&self) -> bool {
        self.run_ctl
    }
}

/// Render the XML property list for a macOS LaunchAgent.
pub fn render_plist(unit: &Unit) -> String {
    let mut args = vec![
        unit.binary.to_string_lossy().into_owned(),
        "serve".to_string(),
        "--service".to_string(),
    ];
    if let Some(root) = &unit.root {
        args.push("--root".to_string());
        args.push(root.to_string_lossy().into_owned());
    }

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
    );
    out.push_str("<plist version=\"1.0\">\n");
    out.push_str("<dict>\n");
    out.push_str("  <key>Label</key>\n");
    out.push_str(&format!("  <string>{}</string>\n", xml_escape(&unit.label)));
    out.push_str("  <key>ProgramArguments</key>\n");
    out.push_str("  <array>\n");
    for arg in &args {
        out.push_str(&format!("    <string>{}</string>\n", xml_escape(arg)));
    }
    out.push_str("  </array>\n");
    out.push_str("  <key>RunAtLoad</key>\n");
    out.push_str("  <true/>\n");
    out.push_str("  <key>KeepAlive</key>\n");
    out.push_str("  <dict>\n");
    out.push_str("    <key>SuccessfulExit</key>\n");
    out.push_str("    <false/>\n");
    out.push_str("  </dict>\n");
    if let Some(log) = &unit.log {
        let escaped = xml_escape(&log.to_string_lossy());
        out.push_str("  <key>StandardOutPath</key>\n");
        out.push_str(&format!("  <string>{escaped}</string>\n"));
        out.push_str("  <key>StandardErrorPath</key>\n");
        out.push_str(&format!("  <string>{escaped}</string>\n"));
    }
    out.push_str("</dict>\n");
    out.push_str("</plist>\n");
    out
}

/// Extract the executable path (first entry of `ProgramArguments`) from a plist.
pub(crate) fn parse_plist_binary(plist: &str) -> Option<PathBuf> {
    let after_key = plist.split("<key>ProgramArguments</key>").nth(1)?;
    let after_array = after_key.split("<array>").nth(1)?;
    let array_body = after_array.split("</array>").next()?;
    let after_open = array_body.split("<string>").nth(1)?;
    let raw = after_open.split("</string>").next()?;
    let unescaped = xml_unescape(raw);
    (!unescaped.is_empty()).then(|| PathBuf::from(unescaped))
}

/// Parse the stdout of `launchctl print gui/<uid>/<label>` into a [`State`].
pub(crate) fn parse_launchctl_print(stdout: &str) -> State {
    let mut depth: usize = 0;
    let mut saw_brace = false;
    let mut pid: Option<u32> = None;
    let mut running_state: Option<bool> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        let at_top = (saw_brace && depth == 1) || (!saw_brace && depth == 0);
        if at_top {
            if let Some(rest) = trimmed.strip_prefix("pid =") {
                if let Ok(n) = rest.trim().parse::<u32>()
                    && n > 0
                {
                    pid = Some(n);
                }
            } else if let Some(rest) = trimmed.strip_prefix("state =") {
                running_state = Some(rest.trim() == "running");
            }
        }
        for ch in trimmed.chars() {
            match ch {
                '{' => {
                    saw_brace = true;
                    depth += 1;
                }
                '}' => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
        }
    }

    if running_state == Some(false) {
        return State::Stopped;
    }
    match pid {
        Some(pid) => State::Running { pid },
        None => State::Stopped,
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn xml_unescape(text: &str) -> String {
    // Decode `&amp;` last so `&amp;lt;` becomes `&lt;` rather than `<`.
    text.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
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
    fn plist_for_default_root_has_expected_keys_and_no_root_flag() {
        let unit = Unit {
            label: "app.homun.engramma".into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: Some(PathBuf::from(
                "/home/claudio/Library/Logs/Engramma/serve.log",
            )),
        };
        let xml = render_plist(&unit);
        assert!(xml.contains("<key>Label</key>\n  <string>app.homun.engramma</string>"));
        assert!(xml.contains("<string>/home/claudio/.cargo/bin/engramma</string>"));
        assert!(xml.contains("<string>serve</string>"));
        assert!(xml.contains("<string>--service</string>"));
        assert!(!xml.contains("<string>--root</string>"));
        assert!(xml.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(xml.contains(
            "<key>KeepAlive</key>\n  <dict>\n    <key>SuccessfulExit</key>\n    <false/>\n  </dict>"
        ));
        assert!(xml.contains(
            "<key>StandardOutPath</key>\n  <string>/home/claudio/Library/Logs/Engramma/serve.log</string>"
        ));
        assert!(xml.contains(
            "<key>StandardErrorPath</key>\n  <string>/home/claudio/Library/Logs/Engramma/serve.log</string>"
        ));
        assert_eq!(
            parse_plist_binary(&xml),
            Some(PathBuf::from("/home/claudio/.cargo/bin/engramma"))
        );
    }

    #[test]
    fn plist_for_custom_root_includes_root_flag_and_escapes_xml() {
        let unit = Unit {
            label: "app.homun.engramma.1234abcd".into(),
            binary: PathBuf::from("/home/claudio/my & bins/engramma"),
            root: Some(PathBuf::from("/home/claudio/memories/work <1>")),
            log: Some(PathBuf::from(
                "/home/claudio/Library/Logs/Engramma/serve.log",
            )),
        };
        let xml = render_plist(&unit);
        assert!(xml.contains("<string>/home/claudio/my &amp; bins/engramma</string>"));
        assert!(xml.contains("<string>--root</string>"));
        assert!(xml.contains("<string>/home/claudio/memories/work &lt;1&gt;</string>"));
        assert_eq!(
            parse_plist_binary(&xml),
            Some(PathBuf::from("/home/claudio/my & bins/engramma"))
        );
    }

    #[test]
    fn parse_launchctl_print_handles_running_stopped_and_nested_blocks() {
        let running = "\
gui/501/app.homun.engramma = {
\tactive count = 1
\tpath = /home/claudio/Library/LaunchAgents/app.homun.engramma.plist
\tstate = running
\tpid = 48291
\tmach = {
\t\tpid = 99999
\t}
}
";
        assert_eq!(
            parse_launchctl_print(running),
            State::Running { pid: 48291 }
        );

        let stopped = "\
gui/501/app.homun.engramma = {
\tactive count = 0
\tstate = not running
\tlast exit code = 0
\tnested = {
\t\tpid = 12345
\t}
}
";
        assert_eq!(parse_launchctl_print(stopped), State::Stopped);

        let waiting = "\
gui/501/app.homun.engramma = {
\tactive count = 0
\tstate = waiting
}
";
        assert_eq!(parse_launchctl_print(waiting), State::Stopped);
    }

    #[test]
    fn launchd_file_only_mode_writes_reads_and_deletes_without_launchctl() {
        let dir = test_dir();
        let mgr = Launchd::new(dir.path().to_path_buf(), false);
        assert!(!mgr.manages_processes());

        let unit = Unit {
            label: "app.homun.engramma".into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: Some(PathBuf::from(
                "/home/claudio/Library/Logs/Engramma/serve.log",
            )),
        };

        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Absent);
        mgr.install(&unit).unwrap(/* t */);
        let plist = mgr.plist_path(&unit.label);
        assert!(plist.exists());
        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Stopped);
        assert_eq!(
            mgr.installed_binary(&unit.label).unwrap(/* t */),
            Some(PathBuf::from("/home/claudio/.cargo/bin/engramma"))
        );

        // start and stop are no-ops in file-only mode (never call launchctl)
        mgr.start(&unit.label).unwrap(/* t */);
        mgr.stop(&unit.label).unwrap(/* t */);

        mgr.uninstall(&unit.label).unwrap(/* t */);
        assert!(!plist.exists());
        assert_eq!(mgr.state(&unit.label).unwrap(/* t */), State::Absent);
    }
}
