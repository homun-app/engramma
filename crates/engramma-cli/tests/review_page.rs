// SPDX-License-Identifier: Apache-2.0

//! v0.5 (P5): the local review page — every security point with its test,
//! then the human flows. The server is the real binary, spoken to over
//! loopback HTTP; the hostile-Host case uses raw TCP (a client library may
//! refuse to send a lying Host header, which is exactly the point).

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};

use engramma_core::cell::proposals::{
    DecisionAction, DecisionInput, ProposalInput, ProposalMode, ProposalsFilter, ProposeContext,
};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, Confidence, Status};

fn note(body: &str) -> Note {
    let t = At(time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */));
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "mcp:claude".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: t,
        updated_at: t,
        extensions: vec![],
    }
}

struct Server {
    child: Child,
    url: String,
    token: String,
    port: u16,
    #[allow(dead_code)]
    dir: Option<tempfile::TempDir>,
    root: std::path::PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The no-redirect agent every raw assertion shares. It goes straight to
/// the loopback server — a proxy of the environment would otherwise be
/// handed the token of the entry address — and waits for no answer
/// longer than 10 s: a server that takes a request and never answers it
/// must fail the suite, not hang it.
fn still() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        // 4xx/5xx arrive as plain responses: every guard has its own test
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        .build()
        .new_agent()
}

fn start() -> Server {
    let dir = common::test_dir();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap(/* t */);
    let mut s = start_at(&root, None);
    s.dir = Some(dir);
    s
}

/// A free loopback port (bound to 0, read, released — best effort).
fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
    l.local_addr().unwrap(/* t */).port()
}

/// Start `engramma review` on a prepared root, on this port (None: any).
/// The caller owns the root's directory: here it only stays alive.
fn start_at(root: &std::path::Path, port: Option<u16>) -> Server {
    let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .arg("--root")
        .arg(root)
        .args(["init"])
        .output()
        .unwrap(/* t */);
    assert!(out.status.success());
    // v0.7.0 (tappa 3): the tool that proposes here holds `propose`
    common::link_claude(root);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_engramma"));
    cmd.arg("--root").arg(root).args(["review"]);
    if let Some(p) = port {
        cmd.args(["--port", &p.to_string()]);
    }
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(/* t */);
    // the first line carries the address with the token
    let line = {
        let stdout = child.stdout.as_mut().unwrap(/* t */);
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap(/* t */);
        line
    };
    let url = line
        .trim()
        .strip_prefix("review: ")
        .unwrap_or_else(|| panic!("unexpected banner: {line}"))
        .to_string();
    let token = url.split("token=").nth(1).unwrap_or_default().to_string();
    let port: u16 = url
        .trim_start_matches("http://127.0.0.1:")
        .split('/')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or_default();
    Server {
        child,
        url,
        token,
        port,
        dir: None,
        root: root.to_path_buf(),
    }
}

impl Server {
    fn cell(&self) -> Cell {
        Cell::open_unjudged(&self.root.join("cells/default.sqlite")).unwrap(/* t */)
    }

    fn propose(&self, body: &str) -> ulid::Ulid {
        let cell = self.cell();
        cell.set_policy(serde_json::json!({ "write": "propose" }), "test")
            .unwrap(/* t */);
        let out = cell
            .propose(
                &ProposalInput {
                    note: note(body),
                    mode: ProposalMode::New,
                    client: Some("claude".into()),
                    reason: Some("l'utente l'ha detto".into()),
                },
                "mcp:claude",
                &ProposeContext::default(),
            )
            .unwrap(/* t */);
        out.id.unwrap(/* t */)
    }

    /// A client that already entered: the cookie travels on every request
    /// by hand (no reliance on the client library's cookie behavior). Its
    /// agent is made as `still`: straight to the loopback, never for good.
    fn client(&self) -> Client {
        let agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(std::time::Duration::from_secs(10)))
            .build()
            .new_agent();
        let r = agent
            .get(&format!("http://127.0.0.1:{}/enter?token={}", self.port, self.token))
            .call()
            .unwrap(/* t */);
        assert_eq!(r.status().as_u16(), 303);
        Client {
            agent,
            cookie: format!("engramma_review_{}={}", self.port, self.token),
            port: self.port,
        }
    }
}

fn csrf_of_form(html: &str, action: &str) -> String {
    let form = html
        .split("<form")
        .find(|f| f.contains(action))
        .unwrap_or_default();
    form.split("name=\"csrf\" value=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
        .to_string()
}

/// One raw HTTP exchange over TCP, for headers a client would not send.
fn raw(port: u16, request: &str) -> (u16, Vec<String>, String) {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap(/* t */);
    stream.write_all(request.as_bytes()).unwrap(/* t */);
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).to_string();
    let status: u16 = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let headers: Vec<String> = head.lines().skip(1).map(str::to_string).collect();
    (status, headers, body.to_string())
}

// ---------------------------------------------------------------------------
// the security contract, point by point
// ---------------------------------------------------------------------------

#[test]
fn the_address_is_loopback_and_the_token_gates_everything() {
    let s = start();
    assert!(s.url.starts_with("http://127.0.0.1:"), "{}", s.url);
    assert_eq!(s.token.len(), 64, "256 random bits, hex");

    // without the cookie: 401, on every page
    for path in ["/queue", "/notes", "/decisions", "/policy"] {
        let r = still()
            .get(&format!("http://127.0.0.1:{}{path}", s.port))
            .call()
            .unwrap(/* t */);
        assert_eq!(r.status().as_u16(), 401, "{path}");
    }
    // a wrong token does not enter
    let r = still()
        .get(&format!(
            "http://127.0.0.1:{}/enter?token={}",
            s.port,
            "0".repeat(64)
        ))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 401);

    // the right token: 303 to a clean address, HttpOnly SameSite=Strict cookie
    let r = still()
        .get(&format!("http://127.0.0.1:{}/enter?token={}", s.port, s.token))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    assert_eq!(
        r.headers().get("set-cookie").and_then(|v| v.to_str().ok()),
        Some(
            format!(
                "engramma_review_{}={}; Path=/; HttpOnly; SameSite=Strict",
                s.port, s.token
            )
            .as_str()
        )
    );
    assert_eq!(
        r.headers().get("location").and_then(|v| v.to_str().ok()),
        Some("/queue")
    );

    // with the cookie, the pages answer
    let client = s.client();
    let r = client.get("/queue").unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 200);
}

#[test]
fn the_session_token_is_compared_in_constant_time() {
    // v0.5.2 (P0): a plain `==`/`!=` on the token leaks its length and its
    // prefix byte by byte. The comparison must go through blake3 (both
    // sides hashed, then the fixed digests compared) — the source scan is
    // the test: there is no honest timing test, but the pattern cannot
    // come back unnoticed.
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/review.rs"))
        .unwrap(/* t */);
    assert!(!src.contains("== self.token"), "no plain equality in guard");
    assert!(
        !src.contains("== review.token") && !src.contains("!= review.token"),
        "no plain equality in entra"
    );
    assert!(
        src.matches("same_secret(").count() >= 3,
        "the constant-time helper exists and both paths use it"
    );
    // v0.7.1-a: the token a form sent back is a presented secret too — the
    // CSRF comparison goes through the helper as well, never through a
    // plain equality
    assert!(
        !src.contains("form_csrf != Some(") && !src.contains("form_csrf == Some("),
        "no plain equality on the CSRF token of a form"
    );
    assert!(
        src.contains("same_secret(sent, &csrf_of("),
        "the CSRF token of a form is compared through the constant-time helper"
    );
    assert!(
        src.matches("same_secret(").count() >= 4,
        "the constant-time helper exists and every path uses it, the CSRF one included"
    );
    // and the behavior is unchanged: the wrong token still does not enter
    let s = start();
    let r = still()
        .get(&format!(
            "http://127.0.0.1:{}/enter?token={}",
            s.port,
            "0".repeat(64)
        ))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 401);
    let client = s.client();
    assert_eq!(client.get("/queue").unwrap(/* t */).status().as_u16(), 200);
}

#[test]
fn two_review_servers_on_different_ports_never_share_the_cookie() {
    // v0.5.2 (P0): the cookie's NAME carries the port, so the token of one
    // `engramma review` never travels to another one open at the same time
    // (nor to anything else on that host).
    let dir = common::test_dir();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap(/* t */);
    let a = start_at(&root, Some(free_port()));
    let b = start_at(&root, Some(free_port()));
    assert_ne!(a.port, b.port);

    // entering A sets a cookie named after A's port
    let r = still()
        .get(&format!("http://127.0.0.1:{}/enter?token={}", a.port, a.token))
        .call()
        .unwrap(/* t */);
    let set = r
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    assert!(
        set.starts_with(&format!("engramma_review_{}=", a.port)),
        "A's cookie is port-scoped: {set}"
    );

    // A's token under B's cookie name does not enter B: the two sessions
    // are separate secrets on separate names
    let r = still()
        .get(&format!("http://127.0.0.1:{}/queue", b.port))
        .header("Cookie", format!("engramma_review_{}={}", b.port, a.token))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 401, "B does not know A's token");
    // and the old, port-less name is simply ignored
    let r = still()
        .get(&format!("http://127.0.0.1:{}/queue", b.port))
        .header("Cookie", format!("engramma_review={}", b.token))
        .call()
        .unwrap(/* t */);
    assert_eq!(
        r.status().as_u16(),
        401,
        "the port-less name no longer exists"
    );
}

#[test]
fn a_lying_host_is_refused() {
    let s = start();
    let _client = s.client();
    // DNS rebinding: the browser sends the attacker's own Host
    let (status, _, _) = raw(
        s.port,
        &format!(
            "GET /queue HTTP/1.1\r\nHost: evil.example:{port}\r\nConnection: close\r\n\r\n",
            port = s.port
        ),
    );
    assert_eq!(status, 403, "the Host must be the loopback one");
    // with the cookie but the wrong host: still 403 (checked before the cookie)
    let cookie = format!("engramma_review_{}={}", s.port, s.token);
    let (status, _, _) = raw(
        s.port,
        &format!(
            "GET /queue HTTP/1.1\r\nHost: evil.example:{port}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n",
            port = s.port
        ),
    );
    assert_eq!(status, 403);
}

#[test]
fn every_post_wants_the_origin_and_the_csrf_token() {
    let s = start();
    let id = s.propose("Fabio va in barca a vela.");
    let client = s.client();

    // scrape the REAL token of the form under test (every form has its own)
    let queue_html = client.body("/queue");
    let csrf = csrf_of_form(&queue_html, &format!("/queue/{id}/reject"));
    assert!(!csrf.is_empty(), "the form carries its token");

    let no_origin = format!("http://127.0.0.1:{}/queue/{id}/reject", s.port);
    let bad_csrf = "0".repeat(32);
    let cases: [(&str, &str, &str, u16, &str); 4] = [
        // (origin, csrf, reason, expected, why)
        ("", csrf.as_str(), "no", 403, "without Origin"),
        (
            "https://evil.example",
            csrf.as_str(),
            "no",
            403,
            "foreign Origin",
        ),
        ("mine", bad_csrf.as_str(), "no", 403, "forged CSRF"),
        (
            "mine",
            csrf.as_str(),
            "not true",
            303,
            "the page's own token",
        ),
    ];
    for (origin, token, reason, want, why) in cases {
        let mut req = client
            .agent
            .post(&no_origin)
            .header("Cookie", &client.cookie);
        req = if origin.is_empty() {
            req
        } else if origin == "mine" {
            req.header("Origin", format!("http://127.0.0.1:{}", s.port))
        } else {
            req.header("Origin", origin)
        };
        let r = req.send_form(vec![("csrf", token), ("reason", reason)])
                .unwrap(/* t */);
        assert_eq!(r.status().as_u16(), want, "{why}");
    }
    assert_eq!(s.cell().get(&id).unwrap(/* t */).status, Status::Deleted);
}

#[test]
fn the_headers_close_the_page() {
    let s = start();
    let client = s.client();
    for path in ["/queue", "/notes", "/decisions", "/policy", "/style.css"] {
        let r = client.get(path).unwrap(/* t */);
        assert!(
            r.headers().contains_key("content-security-policy"),
            "{path}"
        );
        let csp = r
            .headers()
            .get("content-security-policy")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(csp.contains("default-src 'none'"), "{path}: {csp}");
        assert!(csp.contains("style-src 'self'"), "{path}: {csp}");
        assert!(csp.contains("form-action 'self'"), "{path}: {csp}");
        assert!(csp.contains("frame-ancestors 'none'"), "{path}: {csp}");
        assert!(csp.contains("base-uri 'none'"), "{path}: {csp}");
        assert!(
            r.headers()
                .get("x-content-type-options")
                .is_some_and(|v| v == "nosniff")
        );
        assert!(
            r.headers()
                .get("referrer-policy")
                .is_some_and(|v| v == "no-referrer")
        );
    }
}

#[test]
fn hostile_proposal_text_is_shown_as_text() {
    let s = start();
    let hostile = "<script>alert(1)</script> e \"'><img src=x onerror=alert(2)> e \
                   [click](javascript:alert(3)) e Fabio nuota.";
    let id = s.propose(hostile);
    let client = s.client();
    let html = client.body("/queue");
    assert!(
        html.contains("&lt;script&gt;"),
        "escaped: no raw script tag"
    );
    assert!(!html.contains("<script>alert"), "never a live tag");
    assert!(!html.contains("<img src=x"), "never a live img");
    assert!(!html.contains("href=\"javascript:"), "never a live link");
    // the text is all there, readable
    assert!(html.contains("alert(3)"), "the content is visible as text");
    // the note page escapes too
    let html = client.body(&format!("/notes/{id}"));
    assert!(html.contains("&lt;script&gt;"));
}

// ---------------------------------------------------------------------------
// the human flows
// ---------------------------------------------------------------------------

/// An entered client: the agent plus the session cookie, with the
/// origin-ready GET/POST helpers the flows need.
struct Client {
    agent: ureq::Agent,
    cookie: String,
    port: u16,
}

impl Client {
    fn get(&self, path: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        self.agent
            .get(&format!("http://127.0.0.1:{}{path}", self.port))
            .header("Cookie", &self.cookie)
            .call()
    }
    fn post(
        &self,
        path: &str,
        form: &[(&str, &str)],
    ) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
        self.agent
            .post(&format!("http://127.0.0.1:{}{path}", self.port))
            .header("Cookie", &self.cookie)
            .header("Origin", &format!("http://127.0.0.1:{}", self.port))
            .send_form(form.to_vec())
    }
    fn body(&self, path: &str) -> String {
        let mut r = self.get(path).unwrap(/* t */);
        r.body_mut().read_to_string().unwrap(/* t */)
    }
}

#[test]
fn the_queue_flows_accept_with_edit_and_reject() {
    let s = start();
    let a = s.propose("Fabio sciaga.");
    let b = s.propose("Fabio vende la casa.");
    let client = s.client();

    // accept with an edited text
    let html = client.body("/queue");
    let csrf = csrf_of_form(&html, &format!("/queue/{a}/accept"));
    let r = client
        .post(
            &format!("/queue/{a}/accept"),
            &[("csrf", csrf.as_str()), ("text", "Fabio sciaga in Dolomiti.")],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    let n = s.cell().get(&a).unwrap(/* t */);
    assert_eq!(n.status, Status::Active);
    assert_eq!(n.body, "Fabio sciaga in Dolomiti.");

    // reject keeps the text under the tombstone, and the queue empties
    let html = client.body("/queue");
    let csrf = csrf_of_form(&html, &format!("/queue/{b}/reject"));
    let r = client
        .post(
            &format!("/queue/{b}/reject"),
            &[("csrf", csrf.as_str()), ("reason", "falso")],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    let n = s.cell().get(&b).unwrap(/* t */);
    assert_eq!(n.status, Status::Deleted);
    assert_eq!(n.body, "Fabio vende la casa.");
}

#[test]
fn the_decisions_page_reverts_single_and_bulk() {
    let s = start();
    let a = s.propose("Fabio parla inglese.");
    let b = s.propose("Fabio parla francese.");
    let cell = s.cell();
    for id in [&a, &b] {
        // the reviewer's decision is the ENGINE's hand (v0.7.0): a surface
        // never declares `reviewer:<x>`
        cell.decide_as_the_engine_for_test(
            id,
            &DecisionInput {
                action: DecisionAction::Accept { edited: None },
                reason: Some("ok".into()),
                review: None,
            },
            "reviewer:bravo",
        )
        .unwrap(/* t */);
    }
    let client = s.client();

    // the registry names the reviewer and the metadata
    let html = client.body("/decisions");
    assert!(html.contains("reviewer:bravo"), "{html}");

    // the single revert (the route takes the DECISION op id)
    let decision_a = cell
        .decisions(&Default::default())
        .unwrap(/* t */)
        .iter()
        .find(|d| d.proposal == a)
        .unwrap(/* t */)
        .op_id
        .to_string();
    let csrf = csrf_of_form(&html, &format!("/decisions/revert/{decision_a}"));
    let r = client
        .post(
            &format!("/decisions/revert/{decision_a}"),
            &[("csrf", csrf.as_str()), ("", "")],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    assert_eq!(cell.get(&a).unwrap(/* t */).status, Status::Quarantined);

    // the bulk: preview first (dry), then the confirmation applies
    let html = client.body("/decisions");
    let csrf = csrf_of_form(&html, "/decisions/bulk");
    // step 1: the preview lands on the decisions page as a block
    let r = client
        .post(
            "/decisions/bulk",
            &[("csrf", csrf.as_str()), ("by", "reviewer:bravo"), ("since", ""), ("until", "")],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    let to = r
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    // the block travels in the server: the address carries nothing
    let html = client.body(&to);
    assert!(html.contains("Preview"), "{html}");
    assert!(html.contains("Confirm: revert"), "{html}");
    // nothing applied yet
    assert_eq!(cell.get(&b).unwrap(/* t */).status, Status::Active);
    // step 2: the confirmation (its form is the one carrying `confirm`)
    let csrf = html
        .split("<form")
        .find(|f| f.contains("/decisions/bulk") && f.contains("confirm"))
        .and_then(|f| {
            f.split("name=\"csrf\" value=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
        })
        .unwrap_or_default()
        .to_string();
    assert!(!csrf.is_empty(), "the confirmation form carries its token");
    let r = client
        .post(
            "/decisions/bulk",
            &[
                ("csrf", csrf.as_str()),
                ("by", "reviewer:bravo"),
                ("since", ""),
                ("until", ""),
                ("confirm", "1"),
            ],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    assert_eq!(cell.get(&b).unwrap(/* t */).status, Status::Quarantined);
}

// v0.6.19 (the site capture, S13): the decisions page copied the
// `anteprima` query parameter into its HTML as it came — whatever markup
// a URL carried became part of the page. The page now shows only what the
// server built itself (a block left by a POST, its values escaped where
// it was built): markup in a URL shows nothing, markup typed in a form
// comes out escaped.
#[test]
fn the_decisions_page_never_renders_markup_from_a_url() {
    let s = start();
    let client = s.client();

    // the old way in: markup in the URL. Nothing of it shows.
    let html = client.body("/decisions?anteprima=%3Cb%3Ebold%3C%2Fb%3E");
    assert!(!html.contains("<b>"), "no live tag from a URL: {html}");
    assert!(!html.contains("bold"), "nothing from a URL shows: {html}");

    // the way a visitor goes: the bulk form, with markup in its fields.
    // The preview comes back with the value escaped, and shows once.
    let html = client.body("/decisions");
    let csrf = csrf_of_form(&html, "/decisions/bulk");
    let r = client
        .post(
            "/decisions/bulk",
            &[
                ("csrf", csrf.as_str()),
                ("by", "<b>bold</b>"),
                ("since", ""),
                ("until", ""),
            ],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    let html = client.body("/decisions");
    assert!(
        html.contains("value=\"&lt;b&gt;bold&lt;/b&gt;\""),
        "the value comes out escaped: {html}"
    );
    assert!(!html.contains("<b>"), "never a live tag: {html}");
    assert!(
        html.contains("<h3>Preview</h3>"),
        "the server's own block still renders as markup: {html}"
    );
    let again = client.body("/decisions");
    assert!(
        !again.contains("<h3>Preview</h3>"),
        "the block shows once: {again}"
    );
}

// v0.6.19: the page's addresses are in English. The beta's ones answer 308
// — for good, a bookmark must not break — and carry what the new address
// needs: the id of a note, the token of the entry. The beta's form routes
// are gone instead: the forms are served by this same binary, in English,
// and a stale tab must get a 404, never a silent accept.
#[test]
fn the_beta_addresses_redirect_for_good() {
    let s = start();
    let location = |r: &ureq::http::Response<ureq::Body>| {
        r.headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    // no cookie: the redirect does not ask who is asking (the page it
    // lands on does)
    for (old, new) in [
        ("/coda", "/queue"),
        ("/note", "/notes"),
        ("/decisioni", "/decisions"),
        ("/politica", "/policy"),
        ("/stile.css", "/style.css"),
    ] {
        let r = still()
            .get(&format!("http://127.0.0.1:{}{old}", s.port))
            .call()
            .unwrap(/* t */);
        assert_eq!(r.status().as_u16(), 308, "{old}");
        assert_eq!(location(&r).as_deref(), Some(new), "{old}");
    }
    // a note keeps its address, under the new route
    let id = s.propose("A proposal at the old address.");
    let r = still()
        .get(&format!("http://127.0.0.1:{}/note/{id}", s.port))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 308, "the old note route");
    assert_eq!(
        location(&r).as_deref(),
        Some(format!("/notes/{id}").as_str())
    );
    // the entry: the token rides along to the new address
    let r = still()
        .get(&format!(
            "http://127.0.0.1:{}/entra?token={}",
            s.port, s.token
        ))
        .call()
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 308, "the old entry");
    assert_eq!(
        location(&r).as_deref(),
        Some(format!("/enter?token={}", s.token).as_str())
    );

    // the beta's forms: no route listens any more
    let client = s.client();
    for path in [
        format!("/coda/{id}/accetta"),
        format!("/coda/{id}/rifiuta"),
        format!("/note/{id}/ripristina"),
        "/decisioni/blocco".to_string(),
        "/decisioni/annulla/01AAAAAAAAAAAAAAAAAAAAAAAA".to_string(),
    ] {
        let r = client
            .post(
                &path,
                &[("csrf", "x"), ("testo", "edited"), ("motivo", "why")],
            )
            .unwrap(/* t */);
        assert_eq!(r.status().as_u16(), 404, "{path}");
    }
    let rows = s
        .cell()
        .proposals(&ProposalsFilter::default())
        .unwrap(/* t */);
    assert!(
        rows.iter().any(|r| r.id == id && r.state.in_queue()),
        "the proposal still waits: nothing went through an old form"
    );

    // and what the redirect lands on is the English page
    let html = client.body("/queue");
    assert!(html.contains("<html lang=\"en\">"), "{html}");
    assert!(html.contains("<h1>Queue</h1>"), "{html}");
}

#[test]
fn the_note_page_shows_history_diff_and_restores() {
    let s = start();
    let id = s.propose("Fabio corre la maratona.");
    let cell = s.cell();
    cell.decide(
        &id,
        &DecisionInput {
            action: DecisionAction::Accept { edited: None },
            reason: None,
            review: None,
        },
        "user@review",
    )
    .unwrap(/* t */);
    cell.patch_note(
        &id,
        &engramma_core::NotePatch {
            body: Some("Fabio corre la mezza maratona.".into()),
            ..Default::default()
        },
        "cli",
    )
    .unwrap(/* t */);

    let client = s.client();
    let html = client.body(&format!("/notes/{id}"));
    // the story and the diff
    assert!(html.contains("proposed by mcp:claude"), "{html}");
    assert!(html.contains("decided by"), "{html}");
    assert!(html.contains("diff-del"), "{html}");
    assert!(html.contains("Fabio corre la maratona."), "{html}");
    assert!(html.contains("Fabio corre la mezza maratona."), "{html}");

    // restore the first version
    let csrf = csrf_of_form(&html, &format!("/notes/{id}/restore"));
    // the first restore form on the page belongs to v1
    let version = html
        .split("<h3>v")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_default()
        .to_string();
    let r = client
        .post(
            &format!("/notes/{id}/restore"),
            &[("csrf", csrf.as_str()), ("version", version.as_str())],
        )
        .unwrap(/* t */);
    assert_eq!(r.status().as_u16(), 303);
    assert_eq!(
        cell.get(&id).unwrap(/* t */).body,
        "Fabio corre la maratona."
    );
}

#[test]
fn the_policy_page_is_read_only() {
    let s = start();
    s.cell()
        .set_policy(serde_json::json!({ "write": "propose" }), "test")
        .unwrap(/* t */);
    let client = s.client();
    let html = client.body("/policy");
    assert!(html.contains("write"), "{html}");
    assert!(html.contains("read-only"), "{html}");
    assert!(!html.contains("<form"), "no forms on the policy page");
    // and there is no POST route to it
    let r = client.post("/policy", &[("write", "auto")]).unwrap(/* t */);
    let code = r.status().as_u16();
    assert!(
        code == 404 || code == 405,
        "no route listens for a policy POST: got {code}"
    );
}
