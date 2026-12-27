// SPDX-License-Identifier: Apache-2.0

//! `engramma self uninstall` — what it takes away and what it leaves, and
//! the two aliases. Every proof runs on the fake machine of `connect`, with
//! the binary COPIED into a fake `CARGO_HOME` and a receipt that names it:
//! the real `~/.cargo`, the real `~/.config` and the real memory are never
//! touched.

mod common;
#[path = "common/connect_machine.rs"]
mod machine;
#[path = "common/update_server.rs"]
mod server;

use std::path::{Path, PathBuf};
use std::process::Stdio;

use machine::{Fake, Machine, binary, read_json, said as words};
use serde_json::json;

/// Copy the binary into a fake `~/.cargo/bin` and write a receipt that
/// names it. Back come the two paths.
fn installed(m: &Machine) -> (PathBuf, PathBuf) {
    let bin_dir = m.home.join(".cargo").join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap(/* t */);
    let copied = bin_dir.join("engramma");
    std::fs::copy(binary(), &copied).unwrap(/* t */);
    let receipt = m.home.join(".config").join("engramma-cli");
    std::fs::create_dir_all(&receipt).unwrap(/* t */);
    let receipt = receipt.join("engramma-cli-receipt.json");
    std::fs::write(
        &receipt,
        serde_json::to_string_pretty(&json!({
            "binaries": ["engramma"],
            "cdylibs": [],
            "install_prefix": m.home.join(".cargo").display().to_string(),
            "provider": {"source": "cargo-dist", "version": "0.34.0"},
            "source": {"app_name": "engramma-cli", "name": "engramma", "owner": "homun-app",
                       "release_type": "github"},
            "version": "0.8.0-beta.1",
            "modify_path": false,
        }))
        .unwrap(/* t */),
    )
    .unwrap(/* t */);
    (copied, receipt)
}

/// The installed binary, run with the fake computer.
fn run_installed(m: &Machine, copied: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(copied)
        .env("HOME", &m.home)
        .env("PATH", &m.bin)
        .env("TMPDIR", &m.tmp)
        .env("ENGRAMMA_SERVICE_DIR", &m.service_dir)
        .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
        .env_remove("CI")
        .env_remove("ENGRAMMA_ROOT")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("COPILOT_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env_remove("ENGRAMMA_MODEL_DIR")
        .env("ENGRAMMA_WINDOWS_PROFILE", "")
        .env_remove("ENGRAMMA_WINDOWS_APPDATA")
        .env_remove("WSL_DISTRO_NAME")
        .stdin(Stdio::null())
        .args(args)
        .output()
        .expect(/* t */ "the copied binary runs")
}

/// A machine with Claude Code and Cursor connected, and a note in the memory.
/// Back the note's id.
fn staged(m: &Machine) -> String {
    m.fake("claude", Fake::Claude);
    m.folder(".cursor");
    m.ok(&["connect", "--hooks", "--propose", "--yes"]);
    let body = m._dir.path().join("note.md");
    std::fs::write(&body, "a note").unwrap(/* t */);
    let out = m.ok(&[
        "add",
        "--source",
        "me",
        "--confidence",
        "stated",
        body.to_str().unwrap(/* t */),
    ]);
    let said = words(&out);
    said.split_whitespace()
        .last()
        .expect(/* t */ "the note id")
        .to_string()
}

#[test]
fn uninstall_yes_keeps_the_memory() {
    let m = Machine::new();
    let note = staged(&m);
    // a fake model, to be removed
    let model = m.home.join(".cache/engramma/models/fake");
    std::fs::create_dir_all(&model).unwrap(/* t */);
    std::fs::write(model.join("m.bin"), "x").unwrap(/* t */);
    let (copied, receipt) = installed(&m);

    let out = run_installed(&m, &copied, &["self", "uninstall", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));

    // the clients are disconnected, the hooks gone
    assert!(!m.home.join(".claude.json").exists(), "Claude Code's entry");
    let settings = m.home.join(".claude/settings.json");
    assert!(
        settings.exists() && read_json(&settings).get("hooks").is_none(),
        "the hooks: {}",
        std::fs::read_to_string(&settings).unwrap_or_default()
    );
    assert!(
        read_json(&m.home.join(".cursor/mcp.json"))["mcpServers"]
            .get("engramma")
            .is_none(),
        "Cursor's entry"
    );
    // the model went
    assert!(!m.home.join(".cache/engramma/models").exists(), "the model");
    // the binary and the receipt went
    assert!(!copied.exists(), "the binary");
    assert!(!receipt.exists(), "the receipt");
    // the memory stays, with its note
    let root = m.home.join(".engramma");
    assert!(
        root.join("cells/default.sqlite").exists(),
        "the memory stays"
    );
    let note = m.json(&["get", &note]);
    assert!(note["body"].as_str().is_some(), "the note stays: {note}");
}

#[test]
fn uninstall_yes_with_delete_memory_needs_no_prompt_but_says_what() {
    let m = Machine::new();
    staged(&m);
    let (copied, _receipt) = installed(&m);

    let out = run_installed(
        &m,
        &copied,
        &["self", "uninstall", "--yes", "--delete-memory"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    assert!(!m.home.join(".engramma").exists(), "the memory is deleted");
    let said = words(&out);
    assert!(said.contains("default") && said.contains("note"), "{said}");
}

#[test]
fn uninstall_refuses_while_the_app_is_running() {
    let m = Machine::new();
    staged(&m);
    let (copied, receipt) = installed(&m);
    // a live serve.json: our pid, a port that answers
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
    let port = listener.local_addr().unwrap(/* t */).port();
    let serve = m.home.join(".engramma").join("serve.json");
    std::fs::write(
        &serve,
        serde_json::to_string(&json!({
            "listen": "127.0.0.1",
            "port": port,
            "pid": std::process::id(),
            "started_at": "2026-12-11T00:00:00Z",
            "mint_secret": "0".repeat(64),
        }))
        .unwrap(/* t */),
    )
    .unwrap(/* t */);

    let out = run_installed(&m, &copied, &["self", "uninstall", "--yes"]);
    assert_ne!(out.status.code(), Some(0), "{}", words(&out));
    // nothing changed
    assert!(copied.exists(), "the binary stays");
    assert!(receipt.exists(), "the receipt stays");
    assert!(m.home.join(".claude.json").exists(), "the entry stays");
    assert!(
        m.home.join(".engramma/cells/default.sqlite").exists(),
        "the memory stays"
    );
}

#[test]
fn uninstall_without_receipt_leaves_the_binary() {
    let m = Machine::new();
    staged(&m);
    // no receipt: the binary is copied, but nothing says it is installed
    let bin_dir = m.home.join(".cargo").join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap(/* t */);
    let copied = bin_dir.join("engramma");
    std::fs::copy(binary(), &copied).unwrap(/* t */);

    let out = run_installed(&m, &copied, &["self", "uninstall", "--yes"]);
    assert_eq!(out.status.code(), Some(3), "{}", words(&out));
    assert!(copied.exists(), "the binary stays");
    assert!(!m.home.join(".claude.json").exists(), "the entry is gone");
}

#[test]
fn uninstall_touches_one_root_only() {
    let m = Machine::new();
    staged(&m);
    // a second root, with its own memory and a Cursor entry pointing at it
    let other = m._dir.path().join("other root");
    m.ok(&["--root", other.to_str().unwrap(/* t */), "init"]);
    m.ok(&[
        "--root",
        other.to_str().unwrap(/* t */),
        "connect",
        "--yes",
        "--client",
        "cursor",
    ]);
    let (copied, _receipt) = installed(&m);

    let out = run_installed(&m, &copied, &["self", "uninstall", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    // the default root's memory stays, the other one is untouched
    assert!(m.home.join(".engramma").exists());
    assert!(
        other.join("cells/default.sqlite").exists(),
        "the other root stays"
    );
    let said = words(&out);
    assert!(said.contains("not touched"), "{said}");
    assert!(said.contains("other root"), "{said}");
}

#[test]
fn the_aliases_run_the_self_commands() {
    let m = Machine::new();
    m.ok(&["init"]);
    // `uninstall --yes` is `self uninstall --yes`
    let alias = m.run(&["uninstall", "--yes"]);
    let self_ = m.run(&["self", "uninstall", "--yes"]);
    assert_eq!(alias.status.code(), self_.status.code(), "uninstall alias");
    // Exercise both spellings against the same local response. Two live
    // GitHub requests can return different statuses during a release.
    let server = server::Server::start(server::Mode::List(vec![server::Release::new(&format!(
        "v{}",
        env!("CARGO_PKG_VERSION")
    ))]));
    let alias = m.update_run(&server.api(), &["update", "--check"], &[]);
    let self_ = m.update_run(&server.api(), &["self", "update", "--check"], &[]);
    assert_eq!(alias.status.code(), Some(0), "update alias");
    assert_eq!(alias.status.code(), self_.status.code(), "update alias");
    assert_eq!(alias.stdout, self_.stdout, "update output");
    // neither appears in `--help`
    let help = words(&m.ok(&["--help"]));
    assert!(
        !help.lines().any(|l| l.trim_start().starts_with("update ")),
        "{help}"
    );
    assert!(
        !help
            .lines()
            .any(|l| l.trim_start().starts_with("uninstall ")),
        "{help}"
    );
}

#[test]
fn uninstall_removes_background_service_and_macos_logs_while_service_uninstall_keeps_logs() {
    let m = Machine::new();
    staged(&m);
    m.ok(&["service", "install"]);
    let unit = m.service_unit("app.homun.engramma");
    assert!(unit.exists(), "service unit installed");

    // Simulate macOS log folder under the fake HOME.
    let log_dir = m.home.join("Library/Logs/Engramma");
    std::fs::create_dir_all(&log_dir).unwrap(/* t */);
    std::fs::write(log_dir.join("serve.log"), "serve: listening\n").unwrap(/* t */);

    // `service uninstall` removes the unit file and leaves the log folder (C4).
    m.ok(&["service", "uninstall"]);
    assert!(!unit.exists(), "service uninstall removed unit");
    assert!(log_dir.exists(), "service uninstall leaves logs intact");

    // Reinstall the service, then run `self uninstall --yes`.
    m.ok(&["service", "install"]);
    assert!(unit.exists(), "service unit reinstalled");
    let (copied, receipt) = installed(&m);

    let out = run_installed(&m, &copied, &["self", "uninstall", "--yes"]);
    assert_eq!(out.status.code(), Some(0), "{}", words(&out));
    let said = words(&out);
    assert!(
        said.contains("Removed the background service"),
        "step printed: {said}"
    );
    assert!(
        said.contains("Removed: the background service, the assistants and their hooks"),
        "outro names the background service: {said}"
    );
    assert!(!unit.exists(), "self uninstall removed service unit");
    if cfg!(target_os = "macos") {
        assert!(!log_dir.exists(), "self uninstall removed macOS log folder");
    }
    assert!(!copied.exists(), "binary removed");
    assert!(!receipt.exists(), "receipt removed");
}
