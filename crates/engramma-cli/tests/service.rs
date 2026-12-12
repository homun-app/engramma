// SPDX-License-Identifier: Apache-2.0

//! Integration tests for `engramma service install | uninstall | status`.
//!
//! Every test runs under a temporary fake `HOME` and sets
//! `ENGRAMMA_SERVICE_DIR` to a temporary directory so that `launchctl` and
//! `systemctl` are never invoked and real user files are never touched.

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_engramma");
const DEADLINE: Duration = Duration::from_secs(20);

struct Stage {
    _dir: tempfile::TempDir,
    home: PathBuf,
    service_dir: PathBuf,
}

impl Stage {
    fn new() -> Self {
        let dir = common::test_dir();
        let home = dir.path().join("home");
        let service_dir = dir.path().join("service-dir");
        std::fs::create_dir_all(&home).unwrap(/* t */);
        std::fs::create_dir_all(&service_dir).unwrap(/* t */);
        Self {
            _dir: dir,
            home,
            service_dir,
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.env("HOME", &self.home)
            .env("ENGRAMMA_SERVICE_DIR", &self.service_dir)
            .env("ENGRAMMA_NO_UPDATE_CHECK", "1")
            .env_remove("CI")
            .env_remove("ENGRAMMA_ROOT")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("ENGRAMMA_MODEL_DIR")
            .args(args);
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().expect(/* t */ "engramma runs")
    }

    fn unit_file(&self, label: &str) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.service_dir.join(format!("{label}.plist"))
        } else {
            self.service_dir.join(format!("{label}.service"))
        }
    }
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("not JSON ({e}): {}", stdout(out)))
}

#[test]
fn service_install_status_and_uninstall_for_default_root() {
    let stage = Stage::new();

    // 1. Not installed yet: status and uninstall both exit 0 cleanly
    let status0 = stage.run(&["service", "status"]);
    assert_eq!(status0.status.code(), Some(0), "{}", stderr(&status0));
    assert_eq!(
        stdout(&status0).trim(),
        "service: not installed (app.homun.engramma)"
    );

    let status0_json = stage.run(&["service", "status", "--json"]);
    assert_eq!(status0_json.status.code(), Some(0));
    let v0 = json(&status0_json);
    assert_eq!(v0["label"], "app.homun.engramma");
    assert_eq!(v0["installed"], false);
    assert_eq!(v0["state"], "absent");
    assert_eq!(v0["binary"], Value::Null);
    assert_eq!(v0["binary_exists"], Value::Null);

    let un0 = stage.run(&["service", "uninstall"]);
    assert_eq!(un0.status.code(), Some(0), "{}", stderr(&un0));
    assert_eq!(stdout(&un0).trim(), "service: not installed");

    // 2. Install for default root (~/.engramma)
    let inst = stage.run(&["service", "install"]);
    assert_eq!(inst.status.code(), Some(0), "{}", stderr(&inst));
    let inst_out = stdout(&inst);
    assert!(inst_out.contains("app.homun.engramma"), "{inst_out}");
    // The test binary is compiled under `target/`, so the build warning appears.
    assert!(
        inst_out.contains("this binary is a build: the service stops working if it moves"),
        "{inst_out}"
    );

    let unit_path = stage.unit_file("app.homun.engramma");
    assert!(
        unit_path.exists(),
        "unit file written at {}",
        unit_path.display()
    );
    let content = std::fs::read_to_string(&unit_path).unwrap(/* t */);
    let canonical_bin = std::fs::canonicalize(BIN).unwrap(/* t */);
    assert!(
        content.contains(&canonical_bin.to_string_lossy().into_owned()),
        "unit points to canonical binary: {content}"
    );
    assert!(content.contains("--service"), "{content}");
    assert!(
        !content.contains("--root"),
        "default root omits --root: {content}"
    );
    if cfg!(target_os = "macos") {
        assert!(content.contains("<key>Label</key>\n  <string>app.homun.engramma</string>"));
        assert!(content.contains("<key>RunAtLoad</key>\n  <true/>"));
        assert!(content.contains("<key>SuccessfulExit</key>\n    <false/>"));
        assert!(content.contains("Library/Logs/Engramma/serve.log"));
    } else {
        assert!(content.contains("Restart=on-failure"));
        assert!(content.contains("WantedBy=default.target"));
    }

    // 3. Status while stopped (ENGRAMMA_SERVICE_DIR does not launch a process)
    let status1 = stage.run(&["service", "status"]);
    assert_eq!(status1.status.code(), Some(0), "{}", stderr(&status1));
    let s1 = stdout(&status1);
    assert!(
        s1.contains("service: installed (app.homun.engramma)"),
        "{s1}"
    );
    assert!(s1.contains("state: stopped"), "{s1}");
    assert!(s1.contains("(exists)"), "{s1}");
    assert!(
        s1.contains("this binary is a build: the service stops working if it moves"),
        "{s1}"
    );

    let status1_json = stage.run(&["service", "status", "--json"]);
    assert_eq!(status1_json.status.code(), Some(0));
    let v1 = json(&status1_json);
    assert_eq!(v1["installed"], true);
    assert_eq!(v1["state"], "stopped");
    assert_eq!(v1["binary"], canonical_bin.display().to_string());
    assert_eq!(v1["binary_exists"], true);
    assert_eq!(v1["build_binary"], true);
    assert_eq!(v1["binary_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(v1["version_mismatch"], false);

    // 4. Reinstall succeeds cleanly
    let reinst = stage.run(&["service", "install"]);
    assert_eq!(reinst.status.code(), Some(0), "{}", stderr(&reinst));
    assert!(unit_path.exists());

    // 5. Uninstall removes the file
    let un1 = stage.run(&["service", "uninstall"]);
    assert_eq!(un1.status.code(), Some(0), "{}", stderr(&un1));
    assert!(
        stdout(&un1).contains("service: uninstalled · app.homun.engramma"),
        "{}",
        stdout(&un1)
    );
    assert!(!unit_path.exists(), "unit file removed");
}

#[test]
fn service_install_for_custom_root_uses_hashed_label_and_root_arg() {
    let stage = Stage::new();
    let custom_root = stage.home.join("work-memory");
    std::fs::create_dir_all(&custom_root).unwrap(/* t */);
    let root_str = custom_root.to_str().unwrap(/* t */);

    let inst = stage.run(&["--root", root_str, "service", "install", "--json"]);
    assert_eq!(inst.status.code(), Some(0), "{}", stderr(&inst));
    let v = json(&inst);
    let label = v["label"].as_str().unwrap(/* t */).to_string();
    let suffix = label
        .strip_prefix("app.homun.engramma.")
        .unwrap_or_else(|| panic!("expected hashed label, got {label}"));
    assert_eq!(suffix.len(), 8);
    assert!(
        suffix
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    );

    let unit_path = stage.unit_file(&label);
    assert!(unit_path.exists(), "hashed unit file written");
    let content = std::fs::read_to_string(&unit_path).unwrap(/* t */);
    let canonical_root = std::fs::canonicalize(&custom_root).unwrap(/* t */);
    assert!(content.contains("--root"), "{content}");
    assert!(
        content.contains(&canonical_root.to_string_lossy().into_owned()),
        "{content}"
    );

    let un = stage.run(&["--root", root_str, "service", "uninstall"]);
    assert_eq!(un.status.code(), Some(0), "{}", stderr(&un));
    assert!(!unit_path.exists());
}

#[test]
fn service_status_reads_live_serve_mismatch_and_legacy_five_key_file() {
    let stage = Stage::new();
    let root = stage.home.join(".engramma");

    // Initialize default root and install service unit (file-only)
    let init = stage.run(&["init"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let inst = stage.run(&["service", "install"]);
    assert_eq!(inst.status.code(), Some(0), "{}", stderr(&inst));

    // Start a real `serve --service` process on this root
    let mut child = ChildGuard(
        stage
            .cmd(&["serve", "--service"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect(/* t */ "serve --service spawns"),
    );
    let child_pid = child.0.id();
    let stdout_pipe = child.0.stdout.take().unwrap(/* t */);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout_pipe).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let banner = rx.recv_timeout(DEADLINE).expect(/* t */ "service banner");
    assert!(
        banner.starts_with("serve: listening on http://127.0.0.1:")
            && banner.ends_with(" (service)"),
        "{banner}"
    );

    let serve_json_path: PathBuf = Path::new(&root).join("serve.json");
    let serve_json: Value =
        serde_json::from_slice(&std::fs::read(&serve_json_path).unwrap(/* t */)).unwrap(/* t */);
    let port = serve_json["port"].as_u64().unwrap(/* t */);

    // 1. Matching version
    let st_ok = stage.run(&["service", "status"]);
    assert_eq!(st_ok.status.code(), Some(0), "{}", stderr(&st_ok));
    let out_ok = stdout(&st_ok);
    assert!(
        out_ok.contains(&format!("state: running · pid {child_pid} · port {port}")),
        "{out_ok}"
    );
    assert!(
        !out_ok.contains("engramma app restarts it"),
        "versions match: {out_ok}"
    );

    let st_ok_json = json(&stage.run(&["service", "status", "--json"]));
    assert_eq!(st_ok_json["state"], "running");
    assert_eq!(st_ok_json["pid"], child_pid);
    assert_eq!(st_ok_json["port"], port);
    assert_eq!(st_ok_json["running_version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(st_ok_json["version_mismatch"], false);

    // 2. Version mismatch: rewrite serve.json with an older version
    let mut older = serve_json.clone();
    older["version"] = Value::String("0.7.4".to_string());
    std::fs::write(&serve_json_path, older.to_string()).unwrap(/* t */);

    let st_diff = stage.run(&["service", "status"]);
    assert_eq!(st_diff.status.code(), Some(0), "{}", stderr(&st_diff));
    let out_diff = stdout(&st_diff);
    let current = env!("CARGO_PKG_VERSION");
    assert!(
        out_diff.contains(&format!(
            "the service runs 0.7.4, the binary is {current}: engramma app restarts it"
        )),
        "{out_diff}"
    );
    let st_diff_json = json(&stage.run(&["service", "status", "--json"]));
    assert_eq!(st_diff_json["running_version"], "0.7.4");
    assert_eq!(st_diff_json["version_mismatch"], true);

    // 3. Legacy v0.7.4 serve.json (5 keys, no `version`) -> unknown, no error
    let mut legacy = serve_json;
    legacy.as_object_mut().unwrap(/* t */).remove("version");
    assert_eq!(legacy.as_object().unwrap(/* t */).len(), 5);
    std::fs::write(&serve_json_path, legacy.to_string()).unwrap(/* t */);

    let st_legacy = stage.run(&["service", "status"]);
    assert_eq!(st_legacy.status.code(), Some(0), "{}", stderr(&st_legacy));
    let out_legacy = stdout(&st_legacy);
    assert!(
        out_legacy.contains(&format!("version: unknown (binary: {current})")),
        "{out_legacy}"
    );
    assert!(
        out_legacy.contains(&format!(
            "the service runs unknown, the binary is {current}: engramma app restarts it"
        )),
        "{out_legacy}"
    );
    let st_legacy_json = json(&stage.run(&["service", "status", "--json"]));
    assert_eq!(st_legacy_json["running_version"], Value::Null);
    assert_eq!(st_legacy_json["version_mismatch"], true);

    // Clean stop via SIGTERM
    // SAFETY: child_pid is a live child of this test process.
    assert_eq!(unsafe { libc::kill(child_pid as i32, libc::SIGTERM) }, 0);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.0.try_wait().unwrap(/* t */) {
            assert_eq!(status.code(), Some(0));
            break;
        }
        assert!(Instant::now() < deadline, "serve --service did not stop");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn service_uninstall_records_declined_and_service_install_clears_it() {
    let stage = Stage::new();
    let pref = stage.home.join(".engramma/service.json");

    // Uninstalling when nothing is installed does not write service.json.
    let un0 = stage.run(&["service", "uninstall"]);
    assert_eq!(un0.status.code(), Some(0), "{}", stderr(&un0));
    assert!(!pref.exists(), "no decline recorded when nothing installed");

    // Install, then uninstall -> writes service.json with background=declined.
    let inst1 = stage.run(&["service", "install"]);
    assert_eq!(inst1.status.code(), Some(0), "{}", stderr(&inst1));
    assert!(!pref.exists());

    let un1 = stage.run(&["service", "uninstall"]);
    assert_eq!(un1.status.code(), Some(0), "{}", stderr(&un1));
    assert!(
        pref.exists(),
        "uninstall of installed service writes service.json"
    );
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&pref).unwrap(/* t */)).unwrap(/* t */);
    assert_eq!(v["background"], "declined");
    assert!(v["at"].as_str().is_some_and(|s| !s.is_empty()), "{v}");

    // Installing again clears service.json.
    let inst2 = stage.run(&["service", "install"]);
    assert_eq!(inst2.status.code(), Some(0), "{}", stderr(&inst2));
    assert!(!pref.exists(), "service install clears service.json");
}
