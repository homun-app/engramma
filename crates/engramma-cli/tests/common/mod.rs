// SPDX-License-Identifier: Apache-2.0

//! v0.6.13 (M4): the shared test stage — a folder with OUR name, so a
//! killed run's leftovers can be told from every other process's and
//! swept (the eight `.tmp*` of the 22nd of November were attributable
//! to no one). The same help the core's suite already has.

#![allow(dead_code)]

/// A test folder named `engramma-test-*`.
pub fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "a fresh folder")
}

/// Sweep the STALE test folders a killed run left behind: ours by
/// name, older than six hours. A fresh folder survives (another test
/// of this run may hold it), and a foreign folder is never touched.
pub fn sweep_stale_test_dirs() -> usize {
    let tmp = std::env::temp_dir();
    let threshold = std::time::Duration::from_secs(6 * 3600);
    let now = std::time::SystemTime::now();
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return 0;
    };
    let mut swept = 0;
    for e in entries.flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("engramma-test-") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&p) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let modified = meta.modified().unwrap_or(now);
        if now.duration_since(modified).unwrap_or_default() <= threshold {
            continue;
        }
        if std::fs::remove_dir_all(&p).is_ok() {
            swept += 1;
        }
    }
    swept
}

// ---------------------------------------------------------------------------
// v0.6.18 (F4): a fake OpenAI-compatible embeddings endpoint
// ---------------------------------------------------------------------------

/// A fake `POST /v1/embeddings` server on the loopback: one tiny thread,
/// deterministic vectors, and a fixed synonym map — so a question with no
/// word in common with the note still points at its meaning. The vectors
/// are bags of words over 8 dimensions; `impiegato`/`impiego`/`impiega`
/// map onto `lavora`.
pub struct FakeEmbedder {
    pub port: u16,
    /// How many requests it got.
    pub asked: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Drop for FakeEmbedder {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn fake_embedder_server() -> FakeEmbedder {
    use std::sync::atomic::{AtomicBool, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* test-only */);
    let port = listener.local_addr().unwrap(/* test-only */).port();
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let asked2 = asked.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).ok();
        while !stop2.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    // macOS: a socket accepted from a NON-blocking listener
                    // inherits the flag — a read before the client's bytes
                    // arrive would return WouldBlock, which answer_one
                    // would read as EOF, and the client would see the peer
                    // disconnect instead of its embeddings
                    stream.set_nonblocking(false).ok();
                    stream
                        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                        .ok();
                    asked2.fetch_add(1, Ordering::Relaxed);
                    answer_one(&mut stream);
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
    });
    FakeEmbedder { port, asked, stop }
}

fn answer_one(stream: &mut std::net::TcpStream) {
    use std::io::{Read as _, Write as _};
    let mut data = Vec::new();
    let mut buf = [0_u8; 4096];
    let head_end = loop {
        let n = stream.read(&mut buf).unwrap_or(0);
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let content_length: usize = head
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            if name.trim().eq_ignore_ascii_case("content-length") {
                value.trim().parse().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    let body_start = head_end + 4;
    while data.len() < body_start + content_length {
        let n = stream.read(&mut buf).unwrap_or(0);
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
    }
    let body = String::from_utf8_lossy(&data[body_start..]).into_owned();
    let answer = embeddings_answer(&body);
    let http = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
        answer.len()
    );
    let _ = stream.write_all(http.as_bytes());
    let _ = stream.flush();
}

fn embeddings_answer(body: &str) -> String {
    let parsed: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::Value::Null);
    let inputs = parsed
        .get("input")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let data: Vec<serde_json::Value> = inputs
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let text = v.as_str().unwrap_or_default();
            serde_json::json!({ "index": i, "embedding": fake_vector(text) })
        })
        .collect();
    serde_json::json!({ "object": "list", "data": data }).to_string()
}

fn fake_vector(text: &str) -> Vec<f32> {
    let mut v = [0.0_f32; 8];
    for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let word = synonym(word);
        if word.chars().count() < 2 {
            continue;
        }
        let h = word.bytes().fold(5381_u64, |h, b| {
            h.wrapping_mul(33).wrapping_add(u64::from(b))
        });
        v[(h % 8) as usize] += 1.0;
    }
    let mut out = v.to_vec();
    if out.iter().all(|x| *x == 0.0) {
        out.fill(1.0); // an empty text still points somewhere
    }
    let norm = out.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    for x in &mut out {
        *x /= norm;
    }
    out
}

fn synonym(word: &str) -> &str {
    let lower = word.to_lowercase();
    if matches!(lower.as_str(), "impiegato" | "impiego" | "impiega") {
        "lavora"
    } else {
        word
    }
}

/// v0.7.0 (tappa 3): link the tools `claude` and `altro` (`mcp:claude`,
/// `mcp:altro`) and grant them `propose` on `default`, as a person does
/// from the CLI. The fixtures propose as `mcp:claude` through a BARE cell
/// (the tests' road): the proposal lands unjudged there, and the replay
/// under the judge — every CLI process — judges it at its HLC: without
/// the concession the proposal would be held there, and the queue would
/// be empty.
pub fn link_claude(root: &std::path::Path) {
    for args in [
        &["grants", "tool", "add", "claude"][..],
        &[
            "grants",
            "concede",
            "--tool",
            "claude",
            "--on",
            "default",
            "--actions",
            "propose",
        ][..],
        &["grants", "tool", "add", "altro"][..],
        &[
            "grants",
            "concede",
            "--tool",
            "altro",
            "--on",
            "default",
            "--actions",
            "propose",
        ][..],
    ] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(root)
            .args(args)
            .output()
            .expect(/* test-only */ "the CLI runs");
        assert!(
            out.status.success(),
            "`{args:?}`: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

// ---------------------------------------------------------------------------
// v0.7.1: the loopback agent of the suites
// ---------------------------------------------------------------------------

/// The one loopback agent of the suites — a fresh one per call, for a
/// server of ours on `127.0.0.1`. Four settings, each there for a reason:
///
/// - **no proxy** — a proxy named by the environment (`HTTP_PROXY`,
///   `ALL_PROXY`…) would otherwise be handed what these requests carry:
///   the token of an entry address, a session cookie, a bearer;
/// - **a 10 s limit on the whole request** — a server that takes a
///   request and never answers it must fail the suite, not hang it;
/// - **no redirect followed** — the binaries answer 3xx on purpose (the
///   way in is a 303), and a redirect followed silently would hide the
///   very thing under test;
/// - **no status turned into an error** — they answer 4xx on purpose too:
///   every guard has its own test, and reads the refusal as it comes.
pub fn loopback_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent()
}

// ---------------------------------------------------------------------------
// v0.7.1: the interface of the app, inside the binary — or not
// ---------------------------------------------------------------------------

/// v0.7.1: whether THIS binary carries the interface of the app. It is the
/// truth `engramma app` and the server branch on (`serve::ui::available()`,
/// which a binary exports nothing of): the build script bakes
/// `ENGRAMMA_APP_UI` — `1` or `0` — from the same table of files it baked
/// into the binary, and the integration tests of the package read it. A
/// binary built without `app/dist/` carries none (`cargo build` alone);
/// one built after `npm run build` in `app/` carries it — as the release
/// does. The value is always there: anything else means the build script's
/// env does not reach the tests, and the suites say so rather than assume.
pub fn carries_the_interface() -> bool {
    match option_env!("ENGRAMMA_APP_UI") {
        Some("1") => true,
        Some("0") => false,
        other => {
            panic!("ENGRAMMA_APP_UI is {other:?}: the build script's env does not reach this test")
        }
    }
}

/// Explicit owner provisioning before a synthetic MCP session. Launching
/// the server itself must never create or renew these permissions.
pub fn provision(
    root: &std::path::Path,
    label: &str,
    cells: &str,
    write: &str,
) -> std::path::PathBuf {
    use engramma_mcp::{
        credential,
        grants::{Grants, link_stdio_tool},
    };
    let g = Grants::open(root).unwrap();
    let mut reg = g.registry.lock().unwrap();
    let list = |s: &str| {
        s.split(',')
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    if !reg.has_local_actor(&format!("mcp:{label}")).unwrap() {
        link_stdio_tool(
            &mut reg,
            g.signer.as_ref(),
            label,
            &list(cells),
            &list(write),
            "owner fixture",
            "fixture request",
        )
        .unwrap();
    }
    credential::issue(root, label, &reg).unwrap()
}

pub fn key_path(root: &std::path::Path, label: &str) -> String {
    let key = engramma_mcp::credential::path(root, label).unwrap();
    assert!(key.is_file());
    key.display().to_string()
}

#[cfg(test)]
mod sweep_gate {
    /// v0.6.13 (M4): the sweeper rides at the start of the suite —
    /// whatever a killed run left behind goes, before the new folders
    /// multiply.
    #[test]
    fn stale_test_dirs_are_swept_at_suite_start() {
        super::sweep_stale_test_dirs();
    }
}
