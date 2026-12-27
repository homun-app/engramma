// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: the table of the MCP clients `engramma connect` knows — the
//! one place that says, for each, how it is found on the computer, where
//! its `engramma` entry is READ, how a new one is WRITTEN (the client's own
//! CLI as an argv, or the file), how it is taken away, and what to do by
//! hand when connect cannot. The argv are the ones the clients document
//! (read on 2026-12-05): they change there first, and here after.
//!
//! Written through a CLI: Claude Code, Codex, Gemini CLI, OpenCode, VS
//! Code. Written by connect, in the file: Claude Desktop, Cursor, Z Code,
//! Grok, Gemini CLI without its CLI, Codex without its CLI (v0.7.0.2: the
//! ChatGPT app reads `~/.codex/config.toml` and brings no `codex`). Read always from the files — to ask is one thing,
//! to know what is there another.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::detect::{CLAUDE_DESKTOP_MAC, Machine, WindowsDir, tilde};
use super::entry::{Entry, NAME, Wanted, shell_word};

/// How a client is found on the computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detect {
    /// Its program is in the PATH.
    Program(&'static str),
    /// Its folder is under HOME.
    Folder(&'static str),
    /// Its folder is under HOME, or its program is in the PATH.
    FolderOrProgram {
        folder: &'static str,
        program: &'static str,
    },
    /// Claude Desktop: its folder, which on Windows is one of several
    /// ([`Machine::claude_desktop`]).
    ClaudeDesktop,
    /// v0.7.2: an app on Windows, seen from WSL: its folder on the
    /// Windows side.
    Windows {
        under: WindowsDir,
        folder: &'static str,
    },
}

impl Detect {
    /// What is missing when the client is not there.
    fn missing(self) -> String {
        match self {
            Detect::Program(p) => format!("no `{p}` in the PATH"),
            Detect::Folder(f) => format!("no ~/{f}"),
            Detect::ClaudeDesktop if cfg!(windows) => {
                r"no Claude folder in %LOCALAPPDATA% or %APPDATA%".to_string()
            }
            Detect::ClaudeDesktop => format!("no ~/{CLAUDE_DESKTOP_MAC}"),
            Detect::FolderOrProgram { folder, program } => {
                format!("no ~/{folder} and no `{program}` in the PATH")
            }
            Detect::Windows { under, folder } => {
                let at = match under {
                    WindowsDir::Profile => "%USERPROFILE%",
                    WindowsDir::AppData => "%APPDATA%",
                };
                format!(
                    "no {at}\\{} on the Windows side (connect sees Windows only from inside WSL)",
                    folder.replace('/', "\\")
                )
            }
        }
    }
}

/// Who writes a NEW entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer {
    /// connect, in the file.
    File,
    /// The client's own CLI — which one, and how it is asked.
    Claude,
    Codex,
    Gemini,
    OpenCode,
    VsCode,
}

/// Where an entry lives in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Container {
    /// A path of keys in a JSON file.
    Json(&'static [&'static str]),
    /// A table of a TOML file.
    Toml(&'static str),
}

impl Container {
    /// The container as a person reads it: `mcpServers`, `mcp.servers`.
    pub fn dotted(&self) -> String {
        match self {
            Container::Json(keys) => keys.join("."),
            Container::Toml(table) => format!("[{table}]"),
        }
    }
}

/// A file where an entry can be read.
#[derive(Clone, Debug)]
pub struct Location {
    /// The file; `None` when there is no HOME to hang it from.
    pub path: Option<PathBuf>,
    /// Where in it.
    pub container: Container,
}

/// Whether the client shows an MCP elicitation form in the chat when a cell's
/// policy is `confirm`. The MCP server still decides at runtime by inspecting
/// the capability the client declares, so a wrong entry here only changes a
/// line of summary text, never behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chat {
    /// The client renders MCP elicitation forms in the chat.
    Asks,
    /// The client does not support elicitation forms: proposals wait in the Queue.
    Queue,
    /// Not verified yet: falls back to the Queue if the client declares no form support.
    Unknown,
}

/// One client of the table.
pub struct Client {
    /// The id — and the identity of its tool: `--actor <id>`.
    pub id: &'static str,
    /// The name to show.
    pub name: &'static str,
    /// How it is found.
    pub detect: Detect,
    /// Who writes a new entry.
    pub writer: Writer,
    /// The app reads its configuration at start only.
    pub restart: bool,
    /// Whether the client asks in the chat through MCP elicitation.
    pub chat: Chat,
}

/// Where a client's proposals arrive when `write` is `confirm`, for the
/// summary line in `setup`.
pub fn chat_line(c: &Client) -> &'static str {
    match c.chat {
        Chat::Asks => "asks you in the chat",
        Chat::Queue => "waits in the Queue (it can't ask in the chat)",
        Chat::Unknown => "asks in the chat if it can, otherwise the Queue",
    }
}

/// The clients, in the order they are shown: the nine of this computer,
/// then — v0.7.2, from inside WSL — the apps installed on Windows, whose
/// entry starts Engramma inside WSL. Those are written in their file by
/// connect, never through their CLI for Windows; their identity is their
/// own (`mcp:cursor-windows`), apart from a Cursor inside Linux.
pub const CLIENTS: [Client; 14] = [
    Client {
        id: "claude-code",
        name: "Claude Code",
        detect: Detect::Program("claude"),
        writer: Writer::Claude,
        restart: false,
        chat: Chat::Asks,
    },
    Client {
        id: "claude-desktop",
        name: "Claude Desktop",
        detect: Detect::ClaudeDesktop,
        writer: Writer::File,
        restart: true,
        chat: Chat::Queue,
    },
    Client {
        id: "cursor",
        name: "Cursor",
        detect: Detect::Folder(".cursor"),
        writer: Writer::File,
        restart: false,
        chat: Chat::Asks,
    },
    Client {
        id: "vscode",
        name: "VS Code",
        detect: Detect::Program("code"),
        writer: Writer::VsCode,
        restart: false,
        chat: Chat::Unknown,
    },
    Client {
        id: "codex",
        // v0.7.0.2: the ChatGPT app reads Codex's file, without the CLI
        name: "Codex / ChatGPT",
        detect: Detect::FolderOrProgram {
            folder: ".codex",
            program: "codex",
        },
        writer: Writer::Codex,
        restart: true,
        chat: Chat::Unknown,
    },
    Client {
        id: "gemini",
        name: "Gemini CLI",
        detect: Detect::FolderOrProgram {
            folder: ".gemini",
            program: "gemini",
        },
        writer: Writer::Gemini,
        restart: false,
        chat: Chat::Unknown,
    },
    Client {
        id: "opencode",
        name: "OpenCode",
        detect: Detect::Program("opencode"),
        writer: Writer::OpenCode,
        restart: false,
        chat: Chat::Unknown,
    },
    // v0.7.0.2: Z Code (Zhipu's desktop app) reads its file at start, and
    // may write it back on its way out
    Client {
        id: "zcode",
        name: "Z Code",
        detect: Detect::Folder(".zcode"),
        writer: Writer::File,
        restart: true,
        chat: Chat::Unknown,
    },
    // v0.7.0.2: Grok — the Grok Build engine, behind the desktop app. It
    // reads Cursor's and Claude Code's files too, below its own: an entry
    // of its own carries its own identity.
    Client {
        id: "grok",
        name: "Grok",
        detect: Detect::Folder(".grok"),
        writer: Writer::File,
        restart: true,
        chat: Chat::Unknown,
    },
    Client {
        id: "claude-desktop-windows",
        name: "Claude Desktop (Windows)",
        detect: Detect::Windows {
            under: WindowsDir::AppData,
            folder: "Claude",
        },
        writer: Writer::File,
        restart: true,
        chat: Chat::Queue,
    },
    Client {
        id: "cursor-windows",
        name: "Cursor (Windows)",
        detect: Detect::Windows {
            under: WindowsDir::Profile,
            folder: ".cursor",
        },
        writer: Writer::File,
        restart: false,
        chat: Chat::Asks,
    },
    Client {
        id: "vscode-windows",
        name: "VS Code (Windows)",
        detect: Detect::Windows {
            under: WindowsDir::AppData,
            folder: "Code",
        },
        writer: Writer::File,
        restart: false,
        chat: Chat::Unknown,
    },
    Client {
        id: "codex-windows",
        name: "Codex / ChatGPT (Windows)",
        detect: Detect::Windows {
            under: WindowsDir::Profile,
            folder: ".codex",
        },
        writer: Writer::File,
        restart: true,
        chat: Chat::Unknown,
    },
    Client {
        id: "gemini-windows",
        name: "Gemini CLI (Windows)",
        detect: Detect::Windows {
            under: WindowsDir::Profile,
            folder: ".gemini",
        },
        writer: Writer::File,
        restart: false,
        chat: Chat::Unknown,
    },
];

const MCP_SERVERS: &[&str] = &["mcpServers"];
const SERVERS: &[&str] = &["servers"];
const OPENCODE: &[&str] = &["mcp", "servers"];

/// VS Code's user profile, where `code --add-mcp` writes.
fn vscode_profile(m: &Machine) -> Option<PathBuf> {
    if let Some(native) = &m.native {
        Some(native.roaming.join("Code").join("User").join("mcp.json"))
    } else if cfg!(target_os = "macos") {
        m.under_home("Library/Application Support/Code/User/mcp.json")
    } else {
        m.config.as_ref().map(|c| c.join("Code/User/mcp.json"))
    }
}

/// OpenCode's global configuration: the first of these that is there is
/// the one its CLI writes too.
const OPENCODE_FILES: [&str; 4] = [
    "opencode.json",
    "opencode.jsonc",
    ".opencode/opencode.json",
    ".opencode/opencode.jsonc",
];

impl Client {
    /// The client of an id.
    pub fn with_id(id: &str) -> Option<&'static Client> {
        CLIENTS.iter().find(|c| c.id == id)
    }

    /// Every id, comma-separated: for the words.
    pub fn ids() -> String {
        CLIENTS.iter().map(|c| c.id).collect::<Vec<_>>().join(", ")
    }

    /// The program it may be found by.
    pub fn program_name(&self) -> Option<&'static str> {
        match self.detect {
            Detect::Program(p) => Some(p),
            Detect::FolderOrProgram { program, .. } => Some(program),
            Detect::Folder(_) | Detect::ClaudeDesktop | Detect::Windows { .. } => None,
        }
    }

    /// The client's CLI in the PATH — when it is the client's own. Cursor
    /// installs a `code` of its own (its CLI is a fork of VS Code's): that
    /// one is not VS Code's, and Cursor is found by its folder.
    pub fn program(&self, m: &Machine) -> Option<PathBuf> {
        let found = self.program_name().and_then(|n| m.program(n))?;
        if self.id == "vscode" && !is_vs_code_own(&found) {
            return None;
        }
        Some(found)
    }

    /// A new entry goes through the client's CLI.
    pub fn uses_cli(&self) -> bool {
        self.uses_cli_on(cfg!(windows))
    }

    /// The rule. VS Code's CLI on Windows is a `.cmd`, and takes the entry
    /// as one JSON argument: its quotes would be read twice by `cmd.exe` on
    /// the way. There connect writes the file that CLI writes.
    fn uses_cli_on(&self, windows: bool) -> bool {
        match self.writer {
            Writer::File => false,
            Writer::VsCode => !windows,
            _ => true,
        }
    }

    /// Where its entry is read, in the order to look: the first that holds
    /// one is where it is.
    pub fn locations(&self, m: &Machine) -> Vec<Location> {
        let json = |path: Option<PathBuf>, keys: &'static [&'static str]| Location {
            path,
            container: Container::Json(keys),
        };
        match self.id {
            "claude-code" => vec![json(m.claude_json(), MCP_SERVERS)],
            "claude-desktop" => vec![json(
                m.claude_desktop()
                    .or_else(|| match &m.native {
                        Some(native) => Some(native.roaming.join("Claude")),
                        None => m.under_home(CLAUDE_DESKTOP_MAC),
                    })
                    .map(|folder| folder.join("claude_desktop_config.json")),
                MCP_SERVERS,
            )],
            "cursor" => vec![json(m.under_home(".cursor/mcp.json"), MCP_SERVERS)],
            // the file `code --add-mcp` writes, and the native destination
            // of VS Code's Copilot harness: an entry made there by hand is
            // not a stranger
            "vscode" => vec![
                json(vscode_profile(m), SERVERS),
                json(
                    m.copilot.as_ref().map(|c| c.join("mcp-config.json")),
                    MCP_SERVERS,
                ),
            ],
            "codex" => vec![Location {
                path: m.codex_folder().map(|dir| dir.join("config.toml")),
                container: Container::Toml("mcp_servers"),
            }],
            "gemini" => vec![json(m.under_home(".gemini/settings.json"), MCP_SERVERS)],
            "zcode" => vec![json(m.under_home(".zcode/cli/config.json"), OPENCODE)],
            "grok" => vec![Location {
                path: m.under_home(".grok/config.toml"),
                container: Container::Toml("mcp_servers"),
            }],
            // v0.7.2: the apps on Windows, in their Windows folders
            "claude-desktop-windows" => vec![json(
                m.under_windows(WindowsDir::AppData, "Claude/claude_desktop_config.json"),
                MCP_SERVERS,
            )],
            "cursor-windows" => vec![json(
                m.under_windows(WindowsDir::Profile, ".cursor/mcp.json"),
                MCP_SERVERS,
            )],
            "vscode-windows" => vec![json(
                m.under_windows(WindowsDir::AppData, "Code/User/mcp.json"),
                SERVERS,
            )],
            "codex-windows" => vec![Location {
                path: m.under_windows(WindowsDir::Profile, ".codex/config.toml"),
                container: Container::Toml("mcp_servers"),
            }],
            "gemini-windows" => vec![json(
                m.under_windows(WindowsDir::Profile, ".gemini/settings.json"),
                MCP_SERVERS,
            )],
            "opencode" => OPENCODE_FILES
                .iter()
                .map(|f| {
                    json(
                        m.config.as_ref().map(|c| c.join("opencode").join(f)),
                        OPENCODE,
                    )
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The file a NEW entry lands in — where the copy is made before a
    /// client's CLI writes, and what the words name.
    pub fn home_file(&self, m: &Machine) -> Option<PathBuf> {
        if self.id == "opencode" {
            // the first of its files that is there, else the one its CLI
            // creates
            let candidates: Vec<PathBuf> = OPENCODE_FILES
                .iter()
                .filter_map(|f| m.config.as_ref().map(|c| c.join("opencode").join(f)))
                .collect();
            let first = candidates.first()?;
            return Some(
                candidates
                    .iter()
                    .find(|p| p.is_file())
                    .unwrap_or(first)
                    .clone(),
            );
        }
        self.locations(m).first()?.path.clone()
    }

    /// How the entry is written, for the words.
    pub fn how(&self, m: &Machine) -> String {
        match self.writer {
            Writer::Claude => "via `claude mcp add`, user scope".to_string(),
            Writer::Codex => "via `codex mcp add`".to_string(),
            Writer::Gemini => "via `gemini mcp add`, user scope".to_string(),
            Writer::OpenCode => "via `opencode mcp add --global`".to_string(),
            Writer::VsCode => "via `code --add-mcp`".to_string(),
            Writer::File => self.home_file(m).map(|p| tilde(&p, m)).unwrap_or_default(),
        }
    }

    /// The argv that adds the entry: the program comes first, then these.
    pub fn add_argv(&self, wanted: &Wanted) -> Vec<OsString> {
        let entry = wanted.entry_for(self.id);
        // VS Code takes one JSON object, as one argument
        if matches!(self.writer, Writer::VsCode) {
            return vec![
                "--add-mcp".into(),
                json!({
                    "name": NAME,
                    "type": "stdio",
                    "command": entry.command,
                    "args": entry.args,
                })
                .to_string()
                .into(),
            ];
        }
        // Gemini's parser (yargs with `populate--`) takes everything after
        // `--` as the server's args, the command included, and then misses
        // its second positional: the command goes BEFORE `--` there. An
        // older Gemini, without `populate--`, reads the same argv the same.
        if self.writer == Writer::Gemini {
            let head = ["mcp", "add", "--scope", "user", NAME];
            let mut argv: Vec<OsString> = head.iter().map(OsString::from).collect();
            argv.push(OsString::from(&entry.command));
            argv.push("--".into());
            argv.extend(entry.args.iter().map(OsString::from));
            return argv;
        }
        let head: &[&str] = match self.writer {
            Writer::Claude => &["mcp", "add", "--scope", "user", NAME, "--"],
            Writer::Codex => &["mcp", "add", NAME, "--"],
            Writer::OpenCode => &["mcp", "add", "--global", NAME, "--"],
            Writer::Gemini | Writer::VsCode | Writer::File => &[], // returned above
        };
        let mut argv: Vec<OsString> = head.iter().map(OsString::from).collect();
        argv.extend(entry.command_line());
        argv
    }

    /// The argv that takes the entry away, when the client's CLI has one
    /// (OpenCode's and VS Code's do not: the file is edited).
    pub fn remove_argv(&self) -> Option<Vec<OsString>> {
        let argv: &[&str] = match self.writer {
            Writer::Claude => &["mcp", "remove", "--scope", "user", NAME],
            Writer::Codex => &["mcp", "remove", NAME],
            Writer::Gemini => &["mcp", "remove", "--scope", "user", NAME],
            _ => return None,
        };
        Some(argv.iter().map(OsString::from).collect())
    }

    /// The entry as connect writes it in the client's file.
    pub fn file_entry(&self, entry: &Entry) -> Value {
        match self.id {
            // Cursor's, VS Code's and Z Code's documents carry the type
            "cursor" | "vscode" | "zcode" | "cursor-windows" | "vscode-windows" => json!({
                "type": "stdio",
                "command": entry.command,
                "args": entry.args,
            }),
            "opencode" => json!({
                "type": "local",
                "command": entry.command_line().iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            }),
            _ => entry.to_json(),
        }
    }

    /// The command line that does what connect would, to run by hand:
    /// `None` for a client whose file connect writes itself.
    pub fn command_by_hand(&self, wanted: &Wanted) -> Option<String> {
        if !self.uses_cli() {
            return None;
        }
        let mut words: Vec<String> = vec![self.program_name()?.to_string()];
        words.extend(self.add_argv(wanted).iter().map(|a| shell_word(a)));
        Some(words.join(" "))
    }

    /// What to do by hand when connect could not write the file itself.
    pub fn paste_by_hand(&self, m: &Machine, wanted: &Wanted, where_: Option<&Location>) -> String {
        let entry = wanted.entry_for(self.id);
        let location = where_
            .cloned()
            .or_else(|| self.locations(m).first().cloned());
        let Some(location) = location else {
            return format!("add an `engramma` server to {} by hand", self.name);
        };
        let file = location
            .path
            .map(|p| tilde(&p, m))
            .unwrap_or_else(|| "its configuration".to_string());
        if let Container::Toml(table) = location.container {
            let args = entry
                .args
                .iter()
                .map(|a| toml_string(a))
                .collect::<Vec<_>>()
                .join(", ");
            return format!(
                "paste this by hand in {file}:\n    [{table}.{NAME}]\n    command = {}\n    args = [{args}]",
                toml_string(&entry.command)
            );
        }
        let mut body = Vec::new();
        serde_json::to_writer_pretty(&mut body, &self.file_entry(&entry)).ok();
        // the first line as it is (`{`), the others under the entry
        let indented = String::from_utf8(body)
            .unwrap_or_default()
            .lines()
            .enumerate()
            .map(|(i, l)| {
                if i == 0 {
                    l.to_string()
                } else {
                    format!("      {l}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "paste this by hand under \"{}\" in {file}:\n    \"{NAME}\": {indented}",
            location.container.dotted()
        )
    }

    /// What to do by hand to take the entry away.
    pub fn remove_by_hand(
        &self,
        m: &Machine,
        file: &Path,
        container: Option<&Container>,
    ) -> String {
        let shown = tilde(file, m);
        match container {
            Some(c) => format!(
                "remove the `{NAME}` entry from under \"{}\" in {shown} by hand",
                c.dotted()
            ),
            None => format!("remove the `{NAME}` entry from {shown} by hand"),
        }
    }

    /// The words for a client that is not on this computer.
    pub fn not_here(&self, m: &Machine) -> String {
        let missing = match &m.codex {
            Some(dir) if self.id == "codex" => {
                format!("no {} and no `codex` in the PATH", tilde(dir, m))
            }
            _ => self.detect.missing(),
        };
        format!("{} is not on this computer ({missing})", self.id)
    }

    /// The name, padded, for a column of them.
    pub fn padded(&self) -> String {
        format!("{:<16}", self.name)
    }
}

/// A TOML basic string: the JSON one, which TOML reads the same.
fn toml_string(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// The first of a command line, for the words: `codex mcp add`.
pub fn command_words(program: &Path, argv: &[OsString]) -> String {
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.display().to_string());
    let head: Vec<String> = argv
        .iter()
        .take(2)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    format!("{} {}", name, head.join(" "))
}

/// Whether a `code` is VS Code's own: its real path does not go through
/// Cursor — the app on macOS (`Cursor.app/…/bin/code`), its folder on
/// Linux. Anything else that answers to `code` is taken for VS Code's.
fn is_vs_code_own(program: &Path) -> bool {
    let real = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_path_buf());
    !real
        .to_string_lossy()
        .to_ascii_lowercase()
        .contains("cursor")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine {
            home: Some(PathBuf::from("/h")),
            config: Some(PathBuf::from("/h/.config")),
            copilot: Some(PathBuf::from("/h/.copilot")),
            claude: None,
            codex: None,
            path: Vec::new(),
            windows: None,
            native: None,
        }
    }

    fn wanted() -> Wanted {
        Wanted {
            credential_root: None,
            bin: PathBuf::from("/bin/engramma"),
            head: vec!["mcp".into()],
            cells: vec!["default".into()],
            docs_cells: Vec::new(),
            propose: true,
            distro: Some("Ubuntu".into()),
        }
    }

    #[test]
    fn the_table_has_the_fourteen_in_the_order_they_are_shown() {
        let ids: Vec<&str> = CLIENTS.iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            [
                "claude-code",
                "claude-desktop",
                "cursor",
                "vscode",
                "codex",
                "gemini",
                "opencode",
                "zcode",
                "grok",
                "claude-desktop-windows",
                "cursor-windows",
                "vscode-windows",
                "codex-windows",
                "gemini-windows"
            ]
        );
        assert!(
            CLIENTS.iter().all(|c| {
                c.id.len() <= 32
                    && c.id
                        .chars()
                        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
            }),
            "an id is a label: the tool's"
        );
    }

    #[test]
    fn every_client_adds_the_same_server_with_its_own_identity() {
        let m = machine();
        let w = wanted();
        for c in &CLIENTS {
            let entry = w.entry_for(c.id);
            assert_eq!(entry.actor(), Some(format!("mcp:{}", c.id)));
            assert_eq!(entry.program(), "/bin/engramma");
            let _ = c.how(&m);
            if let Some(cmd) = c.command_by_hand(&w) {
                assert!(cmd.contains("--actor") && cmd.contains(c.id), "{cmd}");
            }
        }
        assert_eq!(
            Client::with_id("claude-code").unwrap(/* t */).add_argv(&w),
            [
                "mcp",
                "add",
                "--scope",
                "user",
                "engramma",
                "--",
                "/bin/engramma",
                "mcp",
                "--cells",
                "default",
                "--write",
                "default",
                "--follow-grants",
                "--agent-key",
                "<issued-on-connect>",
                "--actor",
                "claude-code"
            ]
            .iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
        );
        assert_eq!(
            Client::with_id("codex").unwrap(/* t */).remove_argv(),
            Some(
                ["mcp", "remove", "engramma"]
                    .iter()
                    .map(OsString::from)
                    .collect()
            )
        );
        assert_eq!(
            Client::with_id("opencode").unwrap(/* t */).remove_argv(),
            None
        );
        assert_eq!(
            Client::with_id("vscode").unwrap(/* t */).remove_argv(),
            None
        );
    }

    #[test]
    fn on_windows_vs_code_alone_loses_its_cli() {
        for c in &CLIENTS {
            let windows = c.uses_cli_on(true);
            if c.id == "vscode" {
                assert!(!windows && c.uses_cli_on(false));
            } else {
                assert_eq!(windows, c.uses_cli_on(false), "{}", c.id);
            }
        }
        let mut m = machine();
        m.native = Some(super::super::detect::NativeWindows {
            roaming: PathBuf::from("/r"),
            local: PathBuf::from("/l"),
        });
        assert_eq!(vscode_profile(&m), Some("/r/Code/User/mcp.json".into()));
    }

    #[test]
    fn a_code_of_cursors_is_not_vs_codes() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a folder");
        let inside = dir.path().join("Cursor.app/Contents/Resources/app/bin");
        std::fs::create_dir_all(&inside).unwrap(/* t */);
        std::fs::write(inside.join("code"), "#!/bin/sh\n").unwrap(/* t */);
        std::fs::set_permissions(inside.join("code"), std::fs::Permissions::from_mode(0o755))
            .unwrap(/* t */);
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap(/* t */);
        std::os::unix::fs::symlink(
            "../Cursor.app/Contents/Resources/app/bin/code",
            bin.join("code"),
        )
        .unwrap(/* t */);
        let m = Machine {
            home: None,
            config: None,
            copilot: None,
            claude: None,
            codex: None,
            path: vec![bin.clone()],
            windows: None,
            native: None,
        };
        assert_eq!(
            Client::with_id("vscode").unwrap(/* t */).program(&m),
            None,
            "that `code` is Cursor's"
        );
        // VS Code's own: a `code` that is not under Cursor
        std::fs::remove_file(bin.join("code")).unwrap(/* t */);
        std::fs::write(bin.join("code"), "#!/bin/sh\n").unwrap(/* t */);
        std::fs::set_permissions(bin.join("code"), std::fs::Permissions::from_mode(0o755))
            .unwrap(/* t */);
        assert_eq!(
            Client::with_id("vscode").unwrap(/* t */).program(&m),
            Some(bin.join("code"))
        );
    }

    #[test]
    fn the_locations_hang_from_home() {
        let m = machine();
        assert_eq!(
            Client::with_id("claude-desktop").unwrap(/* t */).locations(&m)[0].path,
            Some(PathBuf::from(
                "/h/Library/Application Support/Claude/claude_desktop_config.json"
            ))
        );
        let open = Client::with_id("opencode").unwrap(/* t */).locations(&m);
        assert_eq!(open.len(), 4);
        assert_eq!(
            open[1].path,
            Some(PathBuf::from("/h/.config/opencode/opencode.jsonc"))
        );
        assert_eq!(open[0].container, Container::Json(OPENCODE));
        assert_eq!(
            Client::with_id("vscode").unwrap(/* t */).locations(&m)[1].path,
            Some(PathBuf::from("/h/.copilot/mcp-config.json"))
        );
        assert_eq!(
            Client::with_id("codex").unwrap(/* t */).locations(&m)[0]
                .container
                .dotted(),
            "[mcp_servers]"
        );
    }

    #[test]
    fn the_apps_on_windows_hang_from_the_windows_side() {
        let mut m = machine();
        for c in CLIENTS.iter().filter(|c| c.id.ends_with("-windows")) {
            assert!(c.locations(&m).iter().all(|l| l.path.is_none()), "{}", c.id);
            assert!(!c.uses_cli(), "{}: written in the file", c.id);
        }
        m.windows = Some(crate::connect::detect::WindowsSide {
            profile: PathBuf::from("/mnt/c/People/claudio"),
            appdata: PathBuf::from("/mnt/c/People/claudio/AppData/Roaming"),
        });
        let at = |id: &str| Client::with_id(id).unwrap(/* t */).locations(&m)[0].path.clone().unwrap(/* t */);
        assert_eq!(
            at("claude-desktop-windows"),
            PathBuf::from(
                "/mnt/c/People/claudio/AppData/Roaming/Claude/claude_desktop_config.json"
            )
        );
        assert_eq!(
            at("cursor-windows"),
            PathBuf::from("/mnt/c/People/claudio/.cursor/mcp.json")
        );
        assert_eq!(
            at("vscode-windows"),
            PathBuf::from("/mnt/c/People/claudio/AppData/Roaming/Code/User/mcp.json")
        );
        assert_eq!(
            at("codex-windows"),
            PathBuf::from("/mnt/c/People/claudio/.codex/config.toml")
        );
        assert_eq!(
            at("gemini-windows"),
            PathBuf::from("/mnt/c/People/claudio/.gemini/settings.json")
        );
        let w = wanted();
        let cursor = Client::with_id("cursor-windows").unwrap(/* t */);
        let doc = cursor.file_entry(&w.entry_for(cursor.id));
        assert_eq!(doc["type"], "stdio");
        assert_eq!(doc["command"], "wsl.exe");
        assert_eq!(doc["args"][0], "-d");
        assert!(
            cursor
                .not_here(&machine())
                .contains("%USERPROFILE%\\.cursor"),
            "{}",
            cursor.not_here(&machine())
        );
    }

    #[test]
    fn the_words_by_hand_name_the_container_and_the_entry() {
        let m = machine();
        let w = wanted();
        let cursor = Client::with_id("cursor").unwrap(/* t */);
        let paste = cursor.paste_by_hand(&m, &w, None);
        assert!(
            paste.starts_with("paste this by hand under \"mcpServers\" in ~/.cursor/mcp.json:\n    \"engramma\": {\n"),
            "{paste}"
        );
        assert!(
            paste.contains("\"--actor\"") && paste.contains("\"cursor\""),
            "{paste}"
        );
        let code = Client::with_id("vscode").unwrap(/* t */).command_by_hand(&w).unwrap(/* t */);
        assert!(code.starts_with("code --add-mcp '{"), "{code}");
        assert!(code.ends_with('\''), "{code}");
    }

    #[test]
    fn chat_table_and_lines_match_each_client() {
        for c in &CLIENTS {
            let expected = match c.id {
                "claude-code" | "cursor" | "cursor-windows" => Chat::Asks,
                "claude-desktop" | "claude-desktop-windows" => Chat::Queue,
                _ => Chat::Unknown,
            };
            assert_eq!(c.chat, expected, "client {}", c.id);
        }
        assert_eq!(
            chat_line(Client::with_id("claude-code").unwrap(/* t */)),
            "asks you in the chat"
        );
        assert_eq!(
            chat_line(Client::with_id("claude-desktop").unwrap(/* t */)),
            "waits in the Queue (it can't ask in the chat)"
        );
        assert_eq!(
            chat_line(Client::with_id("codex").unwrap(/* t */)),
            "asks in the chat if it can, otherwise the Queue"
        );
    }
}
