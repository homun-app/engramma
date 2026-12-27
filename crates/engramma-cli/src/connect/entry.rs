// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the `engramma` entry a client holds — the command and its
//! arguments, read back from whatever shape the client writes — and the
//! entry connect writes today. The identity of an entry is the `--actor`
//! it carries; an entry without one is from before the v0.7.0.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::output::CliError;

/// The key of the entry in every client.
pub const NAME: &str = "engramma";

/// The flag of an entry whose server serves the cells given while it runs.
pub const FOLLOW: &str = "--follow-grants";

/// The server, as a client is told to start it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The program the client starts.
    pub command: String,
    /// What it is started with.
    pub args: Vec<String>,
}

impl Entry {
    /// From the JSON shape the clients share — `command` a string, `args`
    /// a list — or the one OpenCode uses, `command` as the whole command
    /// line. `None` when the value is not a local server's entry (a remote
    /// one has a `url`).
    pub fn from_json(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let strings = |v: &Value| -> Option<Vec<String>> {
            v.as_array()?
                .iter()
                .map(|a| a.as_str().map(str::to_string))
                .collect()
        };
        match (obj.get("command"), obj.get("args")) {
            (Some(Value::String(command)), None) => Some(Self {
                command: command.clone(),
                args: Vec::new(),
            }),
            (Some(Value::String(command)), Some(args)) => Some(Self {
                command: command.clone(),
                args: strings(args)?,
            }),
            (Some(command @ Value::Array(_)), None) => {
                let mut parts = strings(command)?;
                let command = parts.first()?.clone();
                Some(Self {
                    command,
                    args: parts.split_off(1),
                })
            }
            _ => None,
        }
    }

    /// The shape every client reads: `command` and `args`.
    pub fn to_json(&self) -> Value {
        json!({ "command": self.command, "args": self.args })
    }

    /// The command line, as an argv: one argument each.
    pub fn command_line(&self) -> Vec<OsString> {
        std::iter::once(&self.command)
            .chain(self.args.iter())
            .map(OsString::from)
            .collect()
    }

    /// The identity the entry carries: the label of its `--actor`, as the
    /// operations name it (`mcp:<label>`). `None`: an entry of before.
    pub fn actor(&self) -> Option<String> {
        self.value_of("--actor")
            .map(|label| format!("{}{label}", engramma_core::grants::MCP_PREFIX))
    }

    /// The value of a flag of the arguments, `--flag value` or
    /// `--flag=value`.
    pub(super) fn value_of(&self, flag: &str) -> Option<String> {
        let mut it = self.args.iter();
        let inline = format!("{flag}=");
        while let Some(a) = it.next() {
            if a == flag {
                return it.next().cloned();
            }
            if let Some(v) = a.strip_prefix(&inline) {
                return Some(v.to_string());
            }
        }
        None
    }

    /// Whether its server follows the grants of its identity.
    pub fn follows(&self) -> bool {
        self.args.iter().any(|a| a == FOLLOW)
    }

    /// v0.7.1: the root this entry points at — the one its `--root`
    /// names, else the default one, which the client's own environment
    /// decides when it starts (`engramma mcp` given no root). Absolute
    /// and clean, as connect writes a root ([`super::detect::absolute`]).
    pub fn root(&self) -> PathBuf {
        super::detect::absolute(
            &self
                .value_of("--root")
                .map(PathBuf::from)
                .unwrap_or_else(crate::default_root),
        )
    }

    /// The program the entry runs: its command — or, for an app on
    /// Windows that starts Engramma inside WSL (`wsl.exe … --exec <bin>
    /// …`), the Linux binary after `--exec`.
    pub fn program(&self) -> &str {
        if is_wsl_exe(&self.command)
            && let Some(i) = self.args.iter().position(|a| a == "--exec")
            && let Some(bin) = self.args.get(i + 1)
        {
            return bin;
        }
        &self.command
    }

    /// Whether the program the entry names is still on the disk.
    pub fn binary_exists(&self) -> bool {
        Path::new(self.program()).exists()
    }

    /// For a person: the command line as one would type it. Only to show —
    /// a client's CLI gets the argv, never this string.
    pub fn show(&self) -> String {
        self.command_line()
            .iter()
            .map(|a| shell_word(a))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `wsl.exe`, as a Windows app names it: bare, or with its folder.
fn is_wsl_exe(command: &str) -> bool {
    let name = command.rsplit(['\\', '/']).next().unwrap_or(command);
    name.eq_ignore_ascii_case("wsl.exe") || name.eq_ignore_ascii_case("wsl")
}

/// The id of an app installed on Windows, seen from WSL.
pub fn on_windows(client: &str) -> bool {
    client.ends_with("-windows")
}

/// One argument as a shell would take it: quoted when it carries a space
/// or a character a shell reads (the `Application Support` of a path).
pub fn shell_word(a: &OsStr) -> String {
    let s = a.to_string_lossy();
    if cfg!(windows) {
        return windows_word(&s);
    }
    let plain = !s.is_empty()
        && s.chars().all(|c| {
            c.is_alphanumeric()
                || matches!(c, '/' | '.' | '-' | '_' | ':' | '=' | ',' | '@' | '+' | '%')
        });
    if plain {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// The same for the shells of Windows. Double quotes are read alike by
/// PowerShell and `cmd.exe`; what PowerShell would still read inside them
/// goes in single ones. A comma alone makes a list in PowerShell: quoted.
fn windows_word(s: &str) -> String {
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '\\' | '/' | '.' | '-' | '_' | ':' | '='));
    if plain {
        s.to_string()
    } else if s.contains(['"', '$', '`']) {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        format!("\"{s}\"")
    }
}

/// The entry connect writes today, for the cells and the binary of this
/// run: the same for every client, but for the `--actor`.
#[derive(Clone, Debug)]
pub struct Wanted {
    /// Resolve once from the CLI. Synthetic command templates have no
    /// credential store and never inspect the developer's default root.
    pub(super) credential_root: Option<PathBuf>,
    /// The binary: `current_exe()`, canonical — absolute in every
    /// configuration, whatever folder the client starts it from.
    pub bin: PathBuf,
    /// What follows the binary before the cells: `mcp`, and `--root <path>`
    /// when the root is not the default one (a client does not inherit
    /// this shell's `ENGRAMMA_ROOT`).
    pub head: Vec<String>,
    /// The memory cells the assistants read (and propose to, when `propose`).
    pub cells: Vec<String>,
    /// The documents cells exposed read-only (never added to `--write`, never
    /// granted `propose` or `write`).
    pub docs_cells: Vec<String>,
    /// Whether they may propose on `cells` (`--write`): never `write`.
    pub propose: bool,
    /// v0.7.2: the WSL distribution this runs in — an app on Windows
    /// starts Engramma in it (`wsl.exe -d <distro>`). `None`: the default
    /// distribution.
    pub distro: Option<String>,
}

impl Wanted {
    /// Of this run: the binary, the root the CLI was given, the memory cells
    /// and any read-only documents cells.
    pub fn for_cli(
        cli: &crate::Cli,
        cells: &[String],
        docs_cells: &[String],
        propose: bool,
    ) -> Result<Self, CliError> {
        let exe = std::env::current_exe()
            .map_err(|e| CliError::internal(format!("where the binary is: {e}")))?;
        let bin = crate::platform::real_path(&exe)
            .map_err(|e| CliError::internal(format!("{}: {e}", exe.display())))?;
        let mut head = vec!["mcp".to_string()];
        if cli.root.is_some() || std::env::var_os("ENGRAMMA_ROOT").is_some() {
            let root = super::detect::absolute(&crate::root(cli));
            head.extend(["--root".to_string(), root.display().to_string()]);
        }
        let mut dedup_docs = Vec::new();
        for d in docs_cells {
            if !dedup_docs.contains(d) {
                dedup_docs.push(d.clone());
            }
        }
        let memory_cells: Vec<String> = cells
            .iter()
            .filter(|c| !dedup_docs.contains(c))
            .cloned()
            .collect();
        Ok(Self {
            credential_root: Some(super::detect::absolute(&crate::root(cli))),
            bin,
            head,
            cells: memory_cells,
            docs_cells: dedup_docs,
            propose,
            distro: std::env::var("WSL_DISTRO_NAME")
                .ok()
                .filter(|d| !d.trim().is_empty()),
        })
    }

    /// All exposed cells passed to `--cells` (memory cells first, followed by
    /// read-only documents cells).
    pub fn all_cells(&self) -> Vec<String> {
        let mut out = self.cells.clone();
        for d in &self.docs_cells {
            if !out.contains(d) {
                out.push(d.clone());
            }
        }
        out
    }

    pub fn key_path(&self, client: &str) -> Option<PathBuf> {
        engramma_mcp::credential::path(self.credential_root.as_deref()?, client)
    }

    /// The entry for a client: its identity is the last argument.
    pub fn entry_for(&self, client: &str) -> Entry {
        let mut args = self.head.clone();
        let all = self.all_cells().join(",");
        args.extend(["--cells".to_string(), all]);
        let write = self.write_cells();
        if !write.is_empty() {
            args.extend(["--write".to_string(), write.join(",")]);
        }
        // the memories the person gives this assistant later are there with
        // no restart: what it may do is the registry's word
        args.push(FOLLOW.to_string());
        let key = self
            .key_path(client)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<issued-on-connect>".into());
        args.extend(["--agent-key".into(), key]);
        args.extend(["--actor".to_string(), client.to_string()]);
        if on_windows(client) {
            // an app on Windows starts Engramma inside WSL: `--exec`, no
            // shell in between — nothing but JSON-RPC on the line
            let mut wsl = Vec::new();
            if let Some(d) = &self.distro {
                wsl.extend(["-d".to_string(), d.clone()]);
            }
            wsl.extend(["--exec".to_string(), self.bin.display().to_string()]);
            wsl.extend(args);
            return Entry {
                command: "wsl.exe".to_string(),
                args: wsl,
            };
        }
        Entry {
            command: self.bin.display().to_string(),
            args,
        }
    }

    /// The cells the assistants may propose on: memory cells only when
    /// `propose` is true; documents cells are ALWAYS read-only.
    pub fn write_cells(&self) -> Vec<String> {
        if self.propose {
            self.cells.clone()
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_reads_back_from_every_shape_the_clients_write() {
        let plain = Entry::from_json(&json!({"type": "stdio", "command": "/bin/engramma", "args": ["mcp", "--cells", "default"], "env": {}})).unwrap(/* t */);
        assert_eq!(plain.command, "/bin/engramma");
        assert_eq!(plain.args, ["mcp", "--cells", "default"]);
        assert_eq!(plain.actor(), None, "an entry of before");
        let bare = Entry::from_json(&json!({"command": "/bin/engramma"})).unwrap(/* t */);
        assert!(bare.args.is_empty());
        let line = Entry::from_json(&json!({"type": "local", "command": ["/bin/engramma", "mcp", "--actor=x"]})).unwrap(/* t */);
        assert_eq!(line.command, "/bin/engramma");
        assert_eq!(line.actor(), Some("mcp:x".to_string()), "the inline form");
        assert!(
            Entry::from_json(&json!({"type": "http", "url": "https://example.net/mcp"})).is_none(),
            "a remote entry is not a command"
        );
        assert!(Entry::from_json(&json!({"command": "/bin/engramma", "args": "mcp"})).is_none());
        assert!(Entry::from_json(&json!("a string")).is_none());
    }

    #[test]
    fn the_identity_is_the_actor_the_arguments_carry() {
        let e = Entry {
            command: "/bin/engramma".into(),
            args: ["mcp", "--cells", "a,b", "--write", "a", "--actor", "cursor"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
        };
        assert_eq!(e.actor(), Some("mcp:cursor".to_string()));
        assert_eq!(e.command_line().len(), 8, "the command and seven arguments");
    }

    #[test]
    fn an_entry_names_its_root_or_takes_the_default_one() {
        let of = |args: &[&str]| Entry {
            command: "/bin/engramma".into(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
        };
        // the root its `--root` names, written as connect writes one: absolute and clean
        assert_eq!(
            of(&["mcp", "--root", "/srv/./demo/root", "--actor=x"]).root(),
            PathBuf::from("/srv/demo/root")
        );
        assert_eq!(
            of(&["mcp", "--root=/srv/demo/root", "--actor=x"]).root(),
            PathBuf::from("/srv/demo/root")
        );
        // no `--root`: the default one, wherever this process would start
        assert_eq!(
            of(&["mcp", "--actor=x"]).root(),
            crate::connect::detect::absolute(&crate::default_root())
        );
    }

    #[test]
    fn an_app_on_windows_starts_engramma_inside_wsl() {
        let w = Wanted {
            credential_root: None,
            bin: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            head: vec!["mcp".into()],
            cells: vec!["default".into()],
            docs_cells: Vec::new(),
            propose: true,
            distro: Some("Ubuntu".into()),
        };
        let e = w.entry_for("cursor-windows");
        assert_eq!(e.command, "wsl.exe");
        assert_eq!(
            e.args,
            [
                "-d",
                "Ubuntu",
                "--exec",
                "/home/claudio/.cargo/bin/engramma",
                "mcp",
                "--cells",
                "default",
                "--write",
                "default",
                "--follow-grants",
                "--agent-key",
                "<issued-on-connect>",
                "--actor",
                "cursor-windows"
            ]
        );
        assert_eq!(e.actor(), Some("mcp:cursor-windows".to_string()));
        assert_eq!(e.program(), "/home/claudio/.cargo/bin/engramma");
        // the default distribution: no -d
        let e = Wanted {
            distro: None,
            ..w.clone()
        }
        .entry_for("cursor-windows");
        assert_eq!(e.args[0], "--exec");
        // an app inside WSL runs the binary itself
        assert_eq!(
            w.entry_for("cursor").command,
            "/home/claudio/.cargo/bin/engramma"
        );
        // a wsl.exe named with its folder, and one without --exec
        let full = Entry {
            command: "C:\\Windows\\System32\\wsl.exe".into(),
            args: vec!["--exec".into(), "/bin/engramma".into(), "mcp".into()],
        };
        assert_eq!(full.program(), "/bin/engramma");
        let shell = Entry {
            command: "wsl.exe".into(),
            args: vec!["engramma".into(), "mcp".into()],
        };
        assert_eq!(shell.program(), "wsl.exe");
    }

    #[test]
    fn a_word_of_windows_is_one_both_its_shells_read() {
        assert_eq!(
            windows_word(r"C:\Apps\engramma.exe"),
            r"C:\Apps\engramma.exe"
        );
        assert_eq!(windows_word(r"C:\My Apps\e.exe"), r#""C:\My Apps\e.exe""#);
        assert_eq!(windows_word("default,work"), "\"default,work\"");
        assert_eq!(windows_word("it's $5"), "'it''s $5'");
        assert_eq!(windows_word(""), "\"\"");
    }

    #[test]
    fn a_shell_word_is_quoted_only_when_it_needs_it() {
        assert_eq!(shell_word(OsStr::new("/bin/engramma")), "/bin/engramma");
        assert_eq!(shell_word(OsStr::new("--cells")), "--cells");
        assert_eq!(
            shell_word(OsStr::new("Application Support")),
            "'Application Support'"
        );
        assert_eq!(shell_word(OsStr::new("it's")), "'it'\\''s'");
        assert_eq!(shell_word(OsStr::new("")), "''");
    }
}
