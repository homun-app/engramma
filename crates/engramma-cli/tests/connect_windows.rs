// SPDX-License-Identifier: Apache-2.0

//! v0.7.2: `engramma connect` inside WSL reaches the apps installed on
//! Windows. The Windows side is lent by `ENGRAMMA_WINDOWS_PROFILE` and
//! `ENGRAMMA_WINDOWS_APPDATA` (inside WSL connect asks cmd.exe for it):
//! two folders of the fake computer. The entry it writes starts Engramma
//! inside WSL — `wsl.exe -d <distro> --exec <binary> mcp …` — and a file
//! an editor on Windows wrote with a BOM and `\r\n` lines keeps both.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;

use std::path::PathBuf;
use std::process::Output;

use machine::{Machine, binary, read_json, said as words};
use serde_json::Value;

struct Windows {
    m: Machine,
    profile: PathBuf,
    appdata: PathBuf,
}

impl Windows {
    fn new() -> Self {
        let m = Machine::new();
        let profile = m
            .home
            .parent()
            .expect(/* t */ "a parent")
            .join("C/People/claudio");
        let appdata = profile.join("AppData/Roaming");
        std::fs::create_dir_all(&appdata).unwrap(/* t */);
        Self {
            m,
            profile,
            appdata,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let out = self
            .m
            .cmd()
            .args(args)
            .env("ENGRAMMA_WINDOWS_PROFILE", &self.profile)
            .env("ENGRAMMA_WINDOWS_APPDATA", &self.appdata)
            .env("WSL_DISTRO_NAME", "Ubuntu")
            .output()
            .expect(/* t */ "the CLI runs");
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", words(&out));
        out
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        serde_json::from_slice(&out.stdout).expect(/* t */ "JSON")
    }
}

fn ids(v: &Value) -> Vec<String> {
    v["clients"]
        .as_array()
        .expect(/* t */ "the clients")
        .iter()
        .map(|c| c["id"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn row<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["clients"]
        .as_array()
        .expect(/* t */ "the clients")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no row for {id}: {v}"))
}

/// The entry an app on Windows gets: Engramma inside WSL, its identity its own.
fn wsl_entry(m: &Machine, actor: &str) -> Vec<String> {
    let mut args: Vec<String> = ["-d", "Ubuntu", "--exec"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    args.push(binary().display().to_string());
    args.extend(
        [
            "mcp",
            "--cells",
            "default",
            "--follow-grants",
            "--agent-key",
            &m.key(actor),
            "--actor",
            actor,
        ]
        .iter()
        .map(|s| s.to_string()),
    );
    args
}

#[test]
fn connect_reaches_the_apps_on_windows_and_starts_engramma_inside_wsl() {
    let w = Windows::new();
    // Cursor on Windows, its file written by a Windows editor: a BOM,
    // `\r\n` lines, a server of its own
    let cursor = w.profile.join(".cursor/mcp.json");
    std::fs::create_dir_all(cursor.parent().unwrap(/* t */)).unwrap(/* t */);
    std::fs::write(
        &cursor,
        "\u{feff}{\r\n  \"mcpServers\": {\r\n    \"other\": { \"command\": \"x\", \"args\": [] }\r\n  }\r\n}\r\n",
    )
    .unwrap(/* t */);
    // Claude Desktop on Windows: its folder, no file yet
    std::fs::create_dir_all(w.appdata.join("Claude")).unwrap(/* t */);

    let v = w.json(&["connect", "--yes", "--json"]);
    assert_eq!(ids(&v), ["claude-desktop-windows", "cursor-windows"]);

    let text = std::fs::read_to_string(&cursor).unwrap(/* t */);
    assert!(text.starts_with('\u{feff}'), "the BOM stays: {text:?}");
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "every line still ends with \\r\\n: {text:?}"
    );
    let doc: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap(/* t */);
    assert_eq!(
        doc["mcpServers"]["other"]["command"], "x",
        "the other server stays"
    );
    let entry = &doc["mcpServers"]["engramma"];
    assert_eq!(entry["command"], "wsl.exe");
    assert_eq!(entry["type"], "stdio");
    assert_eq!(
        serde_json::from_value::<Vec<String>>(entry["args"].clone()).unwrap(/* t */),
        wsl_entry(&w.m, "cursor-windows")
    );

    let desktop = read_json(&w.appdata.join("Claude/claude_desktop_config.json"));
    assert_eq!(desktop["mcpServers"]["engramma"]["command"], "wsl.exe");
    assert_eq!(
        serde_json::from_value::<Vec<String>>(desktop["mcpServers"]["engramma"]["args"].clone())
            .unwrap(/* t */),
        wsl_entry(&w.m, "claude-desktop-windows")
    );

    // read back: up to date, the identity its own, the binary the Linux one
    let status = w.json(&["connect", "--status", "--json"]);
    let cursor_row = row(&status, "cursor-windows");
    assert_eq!(cursor_row["identity"], "mcp:cursor-windows", "{cursor_row}");
    assert_eq!(cursor_row["binary_exists"], true, "{cursor_row}");
    let again = w.json(&["connect", "--yes", "--json"]);
    for id in ["claude-desktop-windows", "cursor-windows"] {
        assert_eq!(row(&again, id)["action"], "up-to-date", "{again}");
    }
}

#[test]
fn without_a_windows_side_the_apps_on_windows_are_not_looked_for() {
    let m = Machine::new();
    std::fs::create_dir_all(m.home.join(".cursor")).unwrap(/* t */);
    let v = m.json(&["connect", "--yes", "--json"]);
    assert_eq!(ids(&v), ["cursor"]);
    let entry = read_json(&m.home.join(".cursor/mcp.json"));
    assert_eq!(
        entry["mcpServers"]["engramma"]["command"],
        binary().display().to_string(),
        "inside Linux the binary itself"
    );
}
