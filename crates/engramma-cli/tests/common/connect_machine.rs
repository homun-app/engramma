// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the stage of the `connect` proofs — a fake HOME and a fake PATH,
//! so no proof ever reads, let alone calls, the real `claude`, `codex`,
//! `code`, `gemini` or `opencode` of the machine the suite runs on. The
//! client CLIs are shell scripts that log their argv (NUL-separated, one
//! invocation per line) and write the file the real one would, in the
//! shape `connect` reads back: a client is «done» only if its entry reads
//! back as it should, so the fakes have to keep their word.
//!
//! The HOME carries a space in its name: a path is one argument or none —
//! `Application Support` has one too.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;

/// The binary under proof.
pub const BIN: &str = env!("CARGO_BIN_EXE_engramma");

/// A fake computer: `…/engramma-test-XXXX/home with space`, a `bin` that is
/// the whole PATH, a `logs` folder, a `tmp` for whatever a run puts in a
/// temporary folder (the updater's download: nothing lands in the real one).
pub struct Machine {
    pub _dir: tempfile::TempDir,
    pub home: PathBuf,
    pub bin: PathBuf,
    pub logs: PathBuf,
    pub tmp: PathBuf,
    pub service_dir: PathBuf,
}

/// What a fake CLI answers.
#[derive(Clone, Copy)]
pub enum Fake {
    /// `claude mcp add --scope user <name> -- …` → `~/.claude.json`
    Claude,
    /// `codex mcp add <name> -- …` → `~/.codex/config.toml`
    Codex,
    /// `code --add-mcp '<json>'` → the user profile's `mcp.json`
    Code,
    /// `gemini mcp add --scope user <name> -- …` → `~/.gemini/settings.json`
    Gemini,
    /// `opencode mcp add --global <name> -- …` → `~/.config/opencode/opencode.json`
    OpenCode,
    /// Logs, then exits 1 with a line on stderr
    Broken,
    /// Logs, then sleeps: a CLI that never ends
    Hanging,
}

/// The file `code --add-mcp` writes: the user profile's `mcp.json`.
pub fn vscode_user_file(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Code/User/mcp.json")
    } else {
        home.join(".config/Code/User/mcp.json")
    }
}

/// The binary as `connect` writes it: canonical, absolute.
pub fn binary() -> PathBuf {
    std::fs::canonicalize(BIN).expect(/* t */ "the binary")
}

impl Machine {
    pub fn new() -> Self {
        let dir = crate::common::test_dir();
        let home = dir.path().join("home with space");
        let bin = dir.path().join("bin");
        let logs = dir.path().join("logs");
        let tmp = dir.path().join("tmp");
        let service_dir = dir.path().join("service-dir");
        for p in [&home, &bin, &logs, &tmp, &service_dir] {
            std::fs::create_dir_all(p).unwrap(/* t */);
        }
        Self {
            _dir: dir,
            home,
            bin,
            logs,
            tmp,
            service_dir,
        }
    }

    /// Expected unit file path inside the isolated `service_dir`.
    pub fn service_unit(&self, label: &str) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.service_dir.join(format!("{label}.plist"))
        } else {
            self.service_dir.join(format!("{label}.service"))
        }
    }

    /// A fake CLI in the fake PATH.
    pub fn fake(&self, name: &str, fake: Fake) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = self.bin.join(name);
        std::fs::write(&path, script(self, name, fake)).unwrap(/* t */);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap(/* t */);
        path
    }

    /// The client's folder exists on this computer.
    pub fn folder(&self, relative: &str) -> PathBuf {
        let p = self.home.join(relative);
        std::fs::create_dir_all(&p).unwrap(/* t */);
        p
    }

    /// The command, under the fake HOME and the fake PATH, without a
    /// terminal (stdin is `/dev/null`), and **with the update check off**
    /// (v0.7.0.1): a proof that does not ask for the check never finds the
    /// network — the ones that do use [`Machine::update_cmd`].
    pub fn cmd(&self) -> Command {
        let mut cmd = self.base();
        cmd.env("ENGRAMMA_NO_UPDATE_CHECK", "1");
        cmd
    }

    /// The command with the update check speaking with `api` — the base of a
    /// releases API on the loopback (`common/update_server.rs`) — and its
    /// switch unset: the notice runs where a terminal is.
    pub fn update_cmd(&self, api: &str) -> Command {
        let mut cmd = self.base();
        cmd.env("ENGRAMMA_UPDATE_API_URL", api);
        cmd
    }

    /// A run of [`Machine::update_cmd`], with more environment on it.
    pub fn update_run(&self, api: &str, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = self.update_cmd(api);
        cmd.args(args);
        for (name, value) in env {
            cmd.env(name, value);
        }
        cmd.output().expect(/* t */ "the CLI runs")
    }

    /// Its `--json` twin, parsed: a run that must exit 0.
    pub fn update_json(&self, api: &str, args: &[&str], env: &[(&str, &str)]) -> Value {
        let mut all = args.to_vec();
        if !all.contains(&"--json") {
            all.push("--json");
        }
        let out = self.update_run(api, &all, env);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{all:?}`\nstdout: {}\nstderr: {}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("`{all:?}`: not JSON: {e}\n{}", out.stdout_lossy()))
    }

    fn base(&self) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.env("HOME", &self.home)
            .env("PATH", &self.bin)
            .env("TMPDIR", &self.tmp)
            .env("ENGRAMMA_SERVICE_DIR", &self.service_dir)
            .env_remove("CI")
            .env_remove("ENGRAMMA_ROOT")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("COPILOT_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            // `self uninstall` removes the models: never the real ones
            .env_remove("ENGRAMMA_MODEL_DIR")
            // v0.7.2: no Windows side, even when the suite runs inside WSL
            .env("ENGRAMMA_WINDOWS_PROFILE", "")
            .env_remove("ENGRAMMA_WINDOWS_APPDATA")
            .env_remove("WSL_DISTRO_NAME")
            .stdin(Stdio::null());
        cmd
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.cmd()
            .args(args)
            .output()
            .expect(/* t */ "the CLI runs")
    }

    /// A run that must exit 0.
    pub fn ok(&self, args: &[&str]) -> Output {
        let out = self.run(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{args:?}`\nstdout: {}\nstderr: {}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        out
    }

    /// The `--json` twin of a run that must exit 0.
    pub fn json(&self, args: &[&str]) -> Value {
        let mut all = args.to_vec();
        if !all.contains(&"--json") {
            all.push("--json");
        }
        let out = self.run(&all);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{all:?}`\nstdout: {}\nstderr: {}",
            out.stdout_lossy(),
            out.stderr_lossy()
        );
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("`{all:?}`: not JSON: {e}\n{}", out.stdout_lossy()))
    }

    /// Every invocation of a fake CLI, as the argv it received. The fakes
    /// end their arguments with a NUL of their own: it is not one.
    pub fn args_of(&self, name: &str) -> Vec<Vec<String>> {
        let bytes = std::fs::read(self.logs.join(format!("{name}.args"))).unwrap_or_default();
        bytes
            .split(|b| *b == b'\n')
            .filter(|record| !record.is_empty())
            .map(|record| {
                let mut argv: Vec<String> = record
                    .split(|b| *b == 0)
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect();
                if argv.last().is_some_and(String::is_empty) {
                    argv.pop();
                }
                argv
            })
            .collect()
    }

    /// The names in a folder, sorted.
    pub fn names_in(&self, dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect(/* t */ "the folder")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn quote_sh(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The script of a fake CLI. `@…@` are filled per machine: the rest is
/// POSIX sh, with absolute paths (the PATH holds the fakes alone).
fn script(m: &Machine, name: &str, fake: Fake) -> String {
    // no `format!` here: the bodies are full of braces of their own
    let head = r#"#!/bin/sh
LOG=@LOG@
printf '%s\0' "$@" >> "$LOG"
printf '\n' >> "$LOG"
"#
    .replace(
        "@LOG@",
        &quote_sh(&m.logs.join(format!("{name}.args")).to_string_lossy()),
    );
    // the entry after `--`: the last word before it is the server's name
    let after_dash = r#"
    while [ $# -gt 0 ] && [ "$1" != "--" ]; do name=$1; shift; done
    shift
"#;
    let json_array = r#"
    list="["
    for a in "$@"; do list="$list\"$a\","; done
    list="${list%,}]"
"#;
    let body = match fake {
        Fake::Claude => {
            r#"
"mcp add")@AFTER_DASH@    command=$1; shift@JSON_ARRAY@
    /bin/mkdir -p "$HOME"
    printf '{"mcpServers":{"%s":{"type":"stdio","command":"%s","args":%s,"env":{}}}}\n' "$name" "$command" "$list" > "$HOME/.claude.json"
    echo "Added stdio MCP server $name (user scope) to config"
    ;;
"mcp remove")
    /bin/rm -f "$HOME/.claude.json"
    ;;
"#
        }
        Fake::Codex => {
            r#"
"mcp add")@AFTER_DASH@    command=$1; shift@JSON_ARRAY@
    /bin/mkdir -p "$HOME/.codex"
    printf '[mcp_servers.%s]\ncommand = "%s"\nargs = %s\n' "$name" "$command" "$list" > "$HOME/.codex/config.toml"
    ;;
"mcp remove")
    /bin/rm -f "$HOME/.codex/config.toml"
    ;;
"#
        }
        Fake::Gemini => {
            // the parser of today's Gemini (yargs with `populate--`): the
            // two positionals, name and command, come BEFORE `--`; what
            // follows it is the server's args. One positional short is the
            // error the real CLI gives, and exit 1.
            r#"
"mcp add")
    shift 2
    n=0
    while [ $# -gt 0 ] && [ "$1" != "--" ]; do
        case "$1" in
        --scope|-s) shift 2; continue ;;
        esac
        n=$((n + 1))
        if [ $n -eq 1 ]; then name=$1; else command=$1; fi
        shift
    done
    if [ $n -lt 2 ]; then
        echo "Not enough non-option arguments: got $n, need at least 2" >&2
        exit 1
    fi
    [ "$1" = "--" ] && shift@JSON_ARRAY@
    /bin/mkdir -p "$HOME/.gemini"
    printf '{"mcpServers":{"%s":{"command":"%s","args":%s,"env":{}}}}\n' "$name" "$command" "$list" > "$HOME/.gemini/settings.json"
    ;;
"mcp remove")
    /bin/rm -f "$HOME/.gemini/settings.json"
    ;;
"#
        }
        Fake::OpenCode => {
            r#"
"mcp add")@AFTER_DASH@@JSON_ARRAY@
    /bin/mkdir -p "$HOME/.config/opencode"
    printf '{"$schema":"https://opencode.ai/config.json","mcp":{"servers":{"%s":{"type":"local","command":%s}}}}\n' "$name" "$list" > "$HOME/.config/opencode/opencode.json"
    ;;
"#
        }
        Fake::Code => {
            let file = vscode_user_file(&m.home);
            return format!(
                "{head}{}",
                r#"case "$1" in
  --add-mcp)
    name=$(printf '%s' "$2" | /usr/bin/sed -n 's/.*"name":"\([^"]*\)".*/\1/p')
    entry=$(printf '%s' "$2" | /usr/bin/sed 's/"name":"[^"]*",//')
    /bin/mkdir -p @DIR@
    printf '{"servers":{"%s":%s}}\n' "$name" "$entry" > @FILE@
    ;;
esac
exit 0
"#
                .replace(
                    "@DIR@",
                    &quote_sh(&file.parent().unwrap_or(Path::new("/")).to_string_lossy())
                )
                .replace("@FILE@", &quote_sh(&file.to_string_lossy()))
            );
        }
        Fake::Broken => {
            r#"echo "codex: the config could not be written" >&2
exit 1
"#
        }
        Fake::Hanging => {
            // absolute: the fake PATH holds the fakes alone
            r#"/bin/sleep 60
"#
        }
    };
    let body = if matches!(fake, Fake::Broken | Fake::Hanging) {
        body.to_string()
    } else {
        format!(
            "case \"$1 $2\" in\n{}esac\nexit 0\n",
            body.replace("@AFTER_DASH@", after_dash)
                .replace("@JSON_ARRAY@", json_array)
        )
    };
    format!("{head}{body}")
}

pub trait Lossy {
    fn stdout_lossy(&self) -> String;
    fn stderr_lossy(&self) -> String;
}

impl Lossy for Output {
    fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// What a run said, both streams.
pub fn said(out: &Output) -> String {
    format!("{}{}", out.stdout_lossy(), out.stderr_lossy())
}

/// A JSON file as text, parsed.
pub fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect(/* t */ "the file"))
        .unwrap_or_else(|e| panic!("{}: not JSON: {e}", path.display()))
}

/// The keys of a JSON object, in the order they are written.
pub fn keys(v: &Value) -> Vec<String> {
    v.as_object()
        .expect(/* t */ "an object")
        .keys()
        .cloned()
        .collect()
}

impl Machine {
    pub fn key(&self, label: &str) -> String {
        crate::common::key_path(&self.home.join(".engramma"), label)
    }
}
