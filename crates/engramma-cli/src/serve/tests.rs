// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the session of the person, through the real Router in process
//! (`tower::ServiceExt::oneshot`): nothing is bound, the `Host`, the
//! `Origin` and the cookie carry the port the state names. The cell is a
//! real one, in a folder of the test's — the tests of the memory routes
//! fill it through the state itself, before anything is asked.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use engramma_core::cell::proposals::{ProposalInput, ProposalMode, ProposeContext};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::search::Query as SearchQuery;
use engramma_core::{Cell, Confidence, Status};
use serde_json::Value;
use tower::ServiceExt;
use ulid::Ulid;

use super::session::Sessions;
use super::testkit::test_dir;
use super::{State, loopback_only, router, ui};

/// The port the state names: nothing binds it, every header quotes it.
const PORT: u16 = 41_723;

/// What the device is called, as the start of `serve` will name it.
const LABEL: &str = "Claudio's laptop";

/// The mint secret of the state: what `POST /mint` answers to.
const MINT: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The address the state names: the base of every way in it hands out.
const BASE: &str = "http://127.0.0.1:41723";

/// The closed CSP of the API: the review page's, plus what the app loads
/// from here and from nowhere else.
const CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

/// v0.7.1-a: a decision on a proposal — a complete write with every
/// guard, on an id that is no proposal. Before the route existed what it
/// met was the router's own 404 ("no such route"); now it is the route's
/// own ("no such proposal"), read off the engine's listing.
const DECISION: &str = "/api/v1/cells/default/proposals/01AAAAAAAAAAAAAAAAAAAAAAAA/decision";

/// v0.7.1: where the routes of the memory live, on the cell the state holds.
const API: &str = "/api/v1/cells/default";

/// The shape of every error, as a value to compare with.
fn shape(code: &str, message: &str) -> (String, String) {
    (code.to_string(), message.to_string())
}

/// An answer as the tests read it.
struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }

    /// The body as JSON.
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.body))
    }

    /// The error the body carries: the one shape, `{"error":{"code":…,
    /// "message":…}}`, and nothing else.
    fn error(&self) -> (String, String) {
        let value = self.json();
        let error = &value["error"];
        assert!(
            value
                .as_object()
                .is_some_and(|o| o.len() == 1 && o.contains_key("error"))
                && error.as_object().is_some_and(|o| o.len() == 2
                    && o.contains_key("code")
                    && o.contains_key("message")),
            "the one shape, {{error:{{code,message}}}}: {value}"
        );
        (
            error["code"].as_str().unwrap(/* t */).to_string(),
            error["message"].as_str().unwrap(/* t */).to_string(),
        )
    }
}

/// A fresh server: nothing is bound, and its cell is a real one, empty.
/// Its state stays at hand, to mint entry tokens as `engramma app` does.
#[derive(Clone)]
struct Server {
    router: Router,
    state: Arc<State>,
    /// The folder of the cell: it has to live as long as the server.
    _dir: Arc<tempfile::TempDir>,
}

impl Server {
    fn fresh() -> Self {
        Self::build(None, super::embed::IDLE_RELEASE_TIMEOUT)
    }

    fn with_embedder(loader: super::embed::EmbedderLoader) -> Self {
        Self::build(Some(loader), super::embed::IDLE_RELEASE_TIMEOUT)
    }

    fn with_embedder_and_idle_timeout(
        loader: super::embed::EmbedderLoader,
        idle_timeout: std::time::Duration,
    ) -> Self {
        Self::build(Some(loader), idle_timeout)
    }

    fn build(
        loader: Option<super::embed::EmbedderLoader>,
        idle_timeout: std::time::Duration,
    ) -> Self {
        let dir = test_dir();
        let cell = Cell::create_unjudged(&dir.path().join("default.sqlite"), "default", "test")
            .unwrap(/* t */);
        let root = dir.path().to_path_buf();
        let embed = match loader {
            Some(loader) => super::embed::BackgroundEmbed::with_loader_and_idle_timeout(
                root.clone(),
                cell.clone(),
                loader,
                idle_timeout,
            ),
            None => super::embed::BackgroundEmbed::new(root.clone(), cell.clone()),
        };
        let state = Arc::new(State {
            sessions: Sessions::new(),
            port: PORT,
            label: LABEL.to_string(),
            mint_secret: MINT.to_string(),
            base: BASE.to_string(),
            cell,
            cell_name: "default".to_string(),
            docs_cells: std::sync::Mutex::new(std::collections::HashMap::new()),
            transfer: std::sync::Mutex::default(),
            root,
            embed,
        });
        Self {
            router: router(state.clone()),
            state,
            _dir: Arc::new(dir),
        }
    }

    /// A fresh entry token.
    fn token(&self) -> String {
        self.state.sessions.issue_entry()
    }

    /// The cell the server serves: the tests fill it from here.
    fn cell(&self) -> &Cell {
        &self.state.cell
    }

    /// A request as the browser sends it to our own host — unless the
    /// headers name another one — with an empty body.
    fn request(&self, method: Method, target: &str, headers: &[(&str, String)]) -> Request<Body> {
        self.request_with(method, target, headers, "")
    }

    /// The same, with a body of its own.
    fn request_with(
        &self,
        method: Method,
        target: &str,
        headers: &[(&str, String)],
        body: &str,
    ) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(target);
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("host"))
        {
            builder = builder.header(header::HOST, format!("127.0.0.1:{PORT}"));
        }
        for (name, value) in headers {
            builder = builder.header(*name, value.as_str());
        }
        builder.body(Body::from(body.to_string())).unwrap(/* t */)
    }

    /// A request goes through the router.
    async fn call(&self, req: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(req).await.unwrap(/* t */);
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(/* t */);
        Answer {
            status,
            headers,
            body: String::from_utf8_lossy(&body).into_owned(),
        }
    }

    /// One request to the server, as it is given: nobody's cookie is added.
    async fn send(&self, method: Method, target: &str, headers: &[(&str, String)]) -> Answer {
        let req = self.request(method, target, headers);
        self.call(req).await
    }

    /// The same, with a body of its own.
    async fn send_body(
        &self,
        method: Method,
        target: &str,
        headers: &[(&str, String)],
        body: &str,
    ) -> Answer {
        let req = self.request_with(method, target, headers, body);
        self.call(req).await
    }
}

/// Someone who came in through an entry token: their cookie, and the CSRF
/// token every write of theirs repeats.
struct Client {
    server: Server,
    cookie: String,
    csrf: String,
}

impl Client {
    /// Come in through a fresh token; the cookie is the one the server set.
    async fn enter(server: Server) -> Self {
        let target = format!("/enter?token={}", server.token());
        let answer = server.send(Method::GET, &target, &[]).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
        let name = format!("engramma_app_{PORT}=");
        let secret = answer
            .header("set-cookie")
            .unwrap(/* t */)
            .strip_prefix(&name)
            .and_then(|rest| rest.split(';').next())
            .unwrap(/* t */);
        let client = Self {
            server,
            cookie: format!("{name}{secret}"),
            csrf: String::new(),
        };
        // the session route hands over the token every write repeats
        let answer = client.read("/api/v1/session").await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let csrf = answer.json()["csrf"].as_str().unwrap(/* t */).to_string();
        Self { csrf, ..client }
    }

    /// A read by this person.
    async fn read(&self, path: &str) -> Answer {
        self.send(Method::GET, path, &[]).await
    }

    /// A request by this person: their cookie, and what else is given.
    async fn send(&self, method: Method, target: &str, headers: &[(&str, String)]) -> Answer {
        self.send_body(method, target, headers, "").await
    }

    /// The same, with a body of its own.
    async fn send_body(
        &self,
        method: Method,
        target: &str,
        headers: &[(&str, String)],
        body: &str,
    ) -> Answer {
        let mut all = vec![("cookie", self.cookie.clone())];
        all.extend(headers.iter().cloned());
        self.server.send_body(method, target, &all, body).await
    }

    /// What a write needs besides the cookie: the request's own `Origin`,
    /// the CSRF token of this session, and JSON.
    fn write_headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("origin", format!("http://127.0.0.1:{PORT}")),
            ("x-engramma-csrf", self.csrf.clone()),
            ("content-type", "application/json".to_string()),
        ]
    }
}

// ---------------------------------------------------------------------------
// the way in
// ---------------------------------------------------------------------------

#[tokio::test]
async fn entry_token_works_once() {
    let server = Server::fresh();
    let token = server.token();

    // the first time: the way of the review page — a redirect that leaves
    // the token behind, and the cookie that replaces it
    let first = server
        .send(Method::GET, &format!("/enter?token={token}"), &[])
        .await;
    assert_eq!(first.status, StatusCode::SEE_OTHER, "{}", first.body);
    assert_eq!(first.header("location"), Some("/"));
    let set = first.header("set-cookie").unwrap(/* t */).to_string();
    let name = format!("engramma_app_{PORT}=");
    let secret = set
        .strip_prefix(&name)
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_default();
    assert_eq!(
        set,
        format!("{name}{secret}; HttpOnly; SameSite=Strict; Path=/"),
        "these attributes, in this order, and no other"
    );
    assert_eq!(
        first.headers.get_all(header::SET_COOKIE).iter().count(),
        1,
        "one cookie, and one only"
    );
    assert_eq!(secret.len(), 64, "256 bits, hex");
    assert_ne!(secret, token, "the cookie carries a fresh secret");
    // the answer that sets the cookie is closed like every other, and never stored
    assert_eq!(first.header("content-security-policy"), Some(CSP));
    assert_eq!(first.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(first.header("cache-control"), Some("no-store"));

    // the cookie opens the API
    let answer = server
        .send(
            Method::GET,
            "/api/v1/capabilities",
            &[("cookie", format!("{name}{secret}"))],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);

    // the second time: the token is spent, and the answer says where another comes from
    let second = server
        .send(Method::GET, &format!("/enter?token={token}"), &[])
        .await;
    assert_eq!(second.status, StatusCode::UNAUTHORIZED, "{}", second.body);
    assert!(second.body.contains("engramma app"), "{}", second.body);
    assert_eq!(second.header("set-cookie"), None);
    assert_eq!(
        second.error(),
        shape(
            "UNAUTHORIZED",
            "Unknown or used token: run engramma app again"
        )
    );

    // no query, no token: no way in
    let none = server.send(Method::GET, "/enter", &[]).await;
    assert_eq!(none.status, StatusCode::UNAUTHORIZED, "{}", none.body);
    assert_eq!(none.header("set-cookie"), None);

    // and the token need not be the first thing in the query
    let token = server.token();
    let target = format!("/enter?x=1&token={token}");
    let later = server.send(Method::GET, &target, &[]).await;
    assert_eq!(later.status, StatusCode::SEE_OTHER, "{}", later.body);
    let again = server.send(Method::GET, &target, &[]).await;
    assert_eq!(again.status, StatusCode::UNAUTHORIZED, "{}", again.body);
}

// ---------------------------------------------------------------------------
// being in, or not
// ---------------------------------------------------------------------------

#[tokio::test]
async fn the_session_says_who_acts_and_what_to_repeat() {
    let client = Client::enter(Server::fresh()).await;
    let answer = client.read("/api/v1/session").await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let value = answer.json();
    assert_eq!(value["actor"], "user@app", "{value}");
    let csrf = value["csrf"].as_str().unwrap(/* t */);
    assert_eq!(csrf.len(), 32, "{value}");
    assert_eq!(
        value.as_object().map(|o| o.len()),
        Some(2),
        "the CSRF token and the actor, and nothing else: {value}"
    );
}

#[tokio::test]
async fn no_cookie_no_api() {
    let server = Server::fresh();
    let forged = "0".repeat(64);
    let cases: [(&str, Vec<(&str, String)>); 3] = [
        ("without a cookie", vec![]),
        (
            "with a forged cookie",
            vec![("cookie", format!("engramma_app_{PORT}={forged}"))],
        ),
        (
            "under another port's name",
            vec![("cookie", format!("engramma_app_1={forged}"))],
        ),
    ];
    // every path of the API asks first — the nest's own boundary included
    for (why, headers) in cases {
        for path in [
            "/api/v1/capabilities",
            "/api/v1/no-such-route",
            "/api/v1",
            "/api/v1/",
        ] {
            let answer = server.send(Method::GET, path, &headers).await;
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{why}: {path}: {}",
                answer.body
            );
            assert_eq!(answer.error().0, "UNAUTHORIZED", "{why}: {path}");
        }
    }

    // a name that only starts like ours is not ours: worth nothing alone,
    // and ignored next to the right one
    let client = Client::enter(server).await;
    let look_alike = format!("engramma_app_{PORT}0=x");
    let answer = client
        .server
        .send(
            Method::GET,
            "/api/v1/capabilities",
            &[("cookie", look_alike.clone())],
        )
        .await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{}", answer.body);
    let answer = client
        .server
        .send(
            Method::GET,
            "/api/v1/capabilities",
            &[("cookie", format!("{look_alike}; {}", client.cookie))],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
}

#[tokio::test]
async fn foreign_host_is_refused() {
    let client = Client::enter(Server::fresh()).await;
    // DNS rebinding: the browser sends the attacker's own Host, cookie and all
    let answer = client
        .send(
            Method::GET,
            "/api/v1/capabilities",
            &[("host", format!("attacker.example:{PORT}"))],
        )
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.body);
    assert_eq!(answer.error(), shape("FORBIDDEN", "Unacceptable Host"));

    // and no Host at all is no better
    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/capabilities")
        .header(header::COOKIE, client.cookie.clone())
        .body(Body::empty())
        .unwrap(/* t */);
    assert!(req.headers().get(header::HOST).is_none());
    let answer = client.server.call(req).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.body);
    assert_eq!(answer.error(), shape("FORBIDDEN", "Unacceptable Host"));

    // our own three names pass, with the same cookie
    for host in [
        format!("127.0.0.1:{PORT}"),
        format!("localhost:{PORT}"),
        format!("[::1]:{PORT}"),
    ] {
        let answer = client
            .send(
                Method::GET,
                "/api/v1/capabilities",
                &[("host", host.clone())],
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{host}: {}", answer.body);
    }
}

// ---------------------------------------------------------------------------
// writes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn writes_need_origin_csrf_and_json() {
    let client = Client::enter(Server::fresh()).await;
    // a CSRF token is worth something only with the session it was made for
    let other = Client::enter(client.server.clone()).await;

    // each case has everything a write needs, but one thing wrong
    let full = client.write_headers();
    let without = |gone: &str| {
        full.iter()
            .filter(|(name, _)| *name != gone)
            .cloned()
            .collect::<Vec<_>>()
    };
    let otherwise = |name: &str, value: &str| {
        full.iter()
            .map(|(n, v)| {
                (
                    *n,
                    if *n == name {
                        value.to_string()
                    } else {
                        v.clone()
                    },
                )
            })
            .collect::<Vec<_>>()
    };
    let refused = [
        (
            "without Origin",
            without("origin"),
            "Missing or foreign Origin",
        ),
        (
            "with a foreign Origin",
            otherwise("origin", "http://evil.example"),
            "Missing or foreign Origin",
        ),
        (
            "with the Origin of another loopback name",
            otherwise("origin", &format!("http://localhost:{PORT}")),
            "Missing or foreign Origin",
        ),
        (
            "without the CSRF header",
            without("x-engramma-csrf"),
            "Invalid CSRF token",
        ),
        (
            "with a forged CSRF header",
            otherwise("x-engramma-csrf", "00000000000000000000000000000000"),
            "Invalid CSRF token",
        ),
        (
            "with the CSRF token of another session",
            otherwise("x-engramma-csrf", &other.csrf),
            "Invalid CSRF token",
        ),
        (
            "not as JSON",
            otherwise("content-type", "text/plain"),
            "A write takes a JSON body",
        ),
    ];
    for (why, headers, said) in refused {
        let answer = client.send(Method::POST, DECISION, &headers).await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "{why}: {}",
            answer.body
        );
        assert_eq!(answer.error(), shape("FORBIDDEN", said), "{why}");
    }
}

#[tokio::test]
async fn a_complete_write_reaches_the_engine() {
    let client = Client::enter(Server::fresh()).await;
    // the guard steps aside, and the answer is the route's own — here
    // that the id is no proposal at all, read off the engine's listing.
    // Never 401, never 403, never the router's "no such route"
    let refused = client
        .send_body(
            Method::POST,
            DECISION,
            &client.write_headers(),
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND, "{}", refused.body);
    assert_eq!(
        refused.error(),
        shape("NOT_FOUND", "no such proposal"),
        "{}",
        refused.body
    );

    // every loopback name goes with its own origin
    for host in [
        format!("127.0.0.1:{PORT}"),
        format!("localhost:{PORT}"),
        format!("[::1]:{PORT}"),
    ] {
        let headers = vec![
            ("host", host.clone()),
            ("origin", format!("http://{host}")),
            ("x-engramma-csrf", client.csrf.clone()),
            ("content-type", "application/json".to_string()),
        ];
        let answer = client
            .send_body(Method::POST, DECISION, &headers, r#"{"decision":"accept"}"#)
            .await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "{host}: {}",
            answer.body
        );
    }

    // of the content type, the essence is what counts: not the case, not the parameters
    for content_type in ["Application/JSON", "application/json; charset=utf-8"] {
        let mut headers = client.write_headers();
        headers.retain(|(name, _)| *name != "content-type");
        headers.push(("content-type", content_type.to_string()));
        let answer = client
            .send_body(Method::POST, DECISION, &headers, r#"{"decision":"accept"}"#)
            .await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "{content_type}: {}",
            answer.body
        );
    }
}

// ---------------------------------------------------------------------------
// every answer
// ---------------------------------------------------------------------------

#[tokio::test]
async fn every_response_carries_the_closed_headers() {
    let client = Client::enter(Server::fresh()).await;
    let ok = client.read("/api/v1/capabilities").await;
    let unauthorized = client
        .server
        .send(Method::GET, "/api/v1/capabilities", &[])
        .await;
    // a path that is not one, outside the API. Where the binary carries
    // the interface (v0.7.1) a stranger is answered the 401 there first —
    // nothing of the interface, not even that a path is missing — so the
    // 404 is asked for a file that is not there, in session
    let not_found = if ui::available() {
        client.read("/no-such-file.txt").await
    } else {
        client.server.send(Method::GET, "/no-such-route", &[]).await
    };
    // the one answer the router does not make: the fence's own
    let refused = client
        .send(
            Method::GET,
            "/api/v1/capabilities",
            &[("host", format!("attacker.example:{PORT}"))],
        )
        .await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    assert_eq!(unauthorized.status, StatusCode::UNAUTHORIZED);
    assert_eq!(not_found.status, StatusCode::NOT_FOUND);
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    for (what, answer) in [
        ("the 200", &ok),
        ("the 401", &unauthorized),
        ("the 404", &not_found),
        ("the 403 of the fence", &refused),
    ] {
        assert_eq!(
            answer.header("content-security-policy"),
            Some(CSP),
            "{what}"
        );
        assert_eq!(
            answer.header("x-content-type-options"),
            Some("nosniff"),
            "{what}"
        );
        assert_eq!(
            answer.header("referrer-policy"),
            Some("no-referrer"),
            "{what}"
        );
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "{what}"
        );
    }
}

#[tokio::test]
async fn what_a_session_can_travel_through_is_never_stored() {
    let client = Client::enter(Server::fresh()).await;

    // the fence's own refusal, cookie and all: an answer under the API
    // like any other
    let foreign_host = ("host", format!("attacker.example:{PORT}"));
    let refused = client
        .send(
            Method::GET,
            "/api/v1/capabilities",
            std::slice::from_ref(&foreign_host),
        )
        .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
    assert_eq!(refused.error(), shape("FORBIDDEN", "Unacceptable Host"));

    // under the API, whatever the answer is
    for answer in [
        client.read("/api/v1/capabilities").await,
        client.read("/api/v1/no-such-route").await,
        client
            .server
            .send(Method::GET, "/api/v1/capabilities", &[])
            .await,
        client
            .server
            .send(Method::GET, "/api/v1/capabilities", &[foreign_host])
            .await,
        refused,
    ] {
        assert_eq!(
            answer.header("cache-control"),
            Some("no-store"),
            "{} {}",
            answer.status,
            answer.body
        );
    }

    // the way in, both ways it goes: the cookie, and the refusal
    let target = format!("/enter?token={}", client.server.token());
    let let_in = client.server.send(Method::GET, &target, &[]).await;
    assert_eq!(let_in.status, StatusCode::SEE_OTHER, "{}", let_in.body);
    assert_eq!(let_in.header("cache-control"), Some("no-store"));
    let spent = client.server.send(Method::GET, &target, &[]).await;
    assert_eq!(spent.status, StatusCode::UNAUTHORIZED, "{}", spent.body);
    assert_eq!(spent.header("cache-control"), Some("no-store"));

    // and the mint: the way in it hands out travels in the URL, like
    // the entry's — its answer, whichever it is, is never stored
    let mint = client.server.send(Method::GET, "/mint", &[]).await;
    assert_eq!(mint.status, StatusCode::METHOD_NOT_ALLOWED, "{}", mint.body);
    assert_eq!(
        mint.error(),
        shape("NOT_FOUND", "no such route for this method")
    );
    assert_eq!(mint.header("cache-control"), Some("no-store"));

    // a page that does not exist owes nothing: nobody is in, nothing travels
    let plain = client.server.send(Method::GET, "/no-such-route", &[]).await;
    // v0.7.1: with the interface inside the binary a stranger is answered
    // the 401 there first, for the same reason
    let expected = if ui::available() {
        StatusCode::UNAUTHORIZED
    } else {
        StatusCode::NOT_FOUND
    };
    assert_eq!(plain.status, expected, "{}", plain.body);
    assert_eq!(plain.header("cache-control"), None);
}

#[tokio::test]
async fn errors_have_one_shape() {
    let client = Client::enter(Server::fresh()).await;

    // a route that exists, called with a method it does not take. Outside
    // the API that is all there is to say; under it the person has to be
    // in first
    for (target, status, code, said) in [
        (
            "/enter",
            StatusCode::METHOD_NOT_ALLOWED,
            "NOT_FOUND",
            "no such route for this method",
        ),
        (
            "/api/v1/session",
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "No session: open the address that engramma app prints",
        ),
        (
            "/api/v1/capabilities",
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "No session: open the address that engramma app prints",
        ),
    ] {
        let answer = client.server.send(Method::POST, target, &[]).await;
        assert_eq!(
            answer.status, status,
            "a stranger on {target}: {}",
            answer.body
        );
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "a stranger on {target}"
        );
        assert_eq!(answer.error(), shape(code, said), "a stranger on {target}");
    }
    // the same in the hand of the person: a complete write on a route that
    // takes only reads
    for target in ["/enter", "/api/v1/session", "/api/v1/capabilities"] {
        let answer = client
            .send(Method::POST, target, &client.write_headers())
            .await;
        assert_eq!(
            answer.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{target}: {}",
            answer.body
        );
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "{target}"
        );
        assert_eq!(
            answer.error(),
            shape("NOT_FOUND", "no such route for this method"),
            "{target}"
        );
    }

    // an unknown path: under the API once the person is in — the nest's
    // own boundary included — and outside it without asking
    for target in ["/api/v1/no-such-route", "/api/v1", "/api/v1/"] {
        let answer = client.read(target).await;
        assert_eq!(
            answer.status,
            StatusCode::NOT_FOUND,
            "{target}: {}",
            answer.body
        );
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "{target}"
        );
        assert_eq!(
            answer.error(),
            shape("NOT_FOUND", "no such route"),
            "{target}"
        );
    }
    let plain = client.server.send(Method::GET, "/no-such-route", &[]).await;
    if ui::available() {
        // v0.7.1: with the interface inside the binary a stranger hears
        // the 401 of the gate first — nothing of the interface, not even
        // that a path is missing — and in session the 404 is for a file
        // that is not there
        assert_eq!(plain.status, StatusCode::UNAUTHORIZED, "{}", plain.body);
        assert_eq!(plain.header("content-type"), Some("application/json"));
        assert_eq!(
            plain.error(),
            shape(
                "UNAUTHORIZED",
                "No session: open the address that engramma app prints"
            )
        );
        let missing = client.read("/no-such-file.txt").await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.body);
        assert_eq!(missing.header("content-type"), Some("application/json"));
        assert_eq!(missing.error(), shape("NOT_FOUND", "no such route"));
    } else {
        assert_eq!(plain.status, StatusCode::NOT_FOUND, "{}", plain.body);
        assert_eq!(plain.header("content-type"), Some("application/json"));
        assert_eq!(plain.error(), shape("NOT_FOUND", "no such route"));
    }
}

#[tokio::test]
async fn capabilities_say_what_this_server_serves() {
    let client = Client::enter(Server::fresh()).await;
    let answer = client.read("/api/v1/capabilities").await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(
        answer.json(),
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "cell": "default",
            "documents_cells": [],
            "sections": ["memory", "documents", "grants", "devices", "updates", "settings"],
            "connection": { "id": "local", "label": LABEL },
        })
    );
}

// ---------------------------------------------------------------------------
// the addresses
// ---------------------------------------------------------------------------

/// v0.7.1-a: the addresses `serve` accepts are exactly the ones its fence
/// answers to — an address the fence refuses would start a server that
/// refuses everything.
#[test]
fn the_addresses_serve_accepts_are_the_ones_the_fence_answers() {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    for ip in [
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ] {
        assert_eq!(loopback_only(Some(ip)), Ok(ip), "{ip}");
        let host = SocketAddr::new(ip, PORT).to_string();
        assert!(
            super::session::host_is_local(&host, PORT),
            "the fence answers to {host}"
        );
    }
    for address in ["127.0.0.2", "::", "0.0.0.0", "192.0.2.1"] {
        let ip: IpAddr = address.parse().unwrap(/* t */);
        let refused = loopback_only(Some(ip)).unwrap_err();
        assert!(
            refused.contains("loopback") && refused.contains(address),
            "{refused}"
        );
        let host = SocketAddr::new(ip, PORT).to_string();
        assert!(
            !super::session::host_is_local(&host, PORT),
            "and the fence does not answer to {host}"
        );
    }
    // nothing asked: 127.0.0.1
    assert_eq!(loopback_only(None), Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)));
}

// ---------------------------------------------------------------------------
// v0.7.1: the memory and its decisions
// ---------------------------------------------------------------------------

/// A note of these tests: a fact, born now, written by the CLI.
fn note(body: &str, tags: &[&str]) -> Note {
    let now = At(time::OffsetDateTime::now_utc());
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        scope: None,
        lang: Some(Lang::En),
        source: "cli".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![],
    }
}

/// Write a note on the server's cell; back comes its id.
fn put(server: &Server, note: &Note) -> Ulid {
    server.cell().put_note(note, "test").unwrap(/* t */);
    note.id
}

/// A page of the notes list, as the person reads it.
async fn page(client: &Client, query: &str) -> Value {
    client.read(&format!("{API}/notes{query}")).await.json()
}

/// Queue a proposal on the server's cell, as an assistant does.
fn propose(server: &Server, body: &str) -> Ulid {
    server
        .cell()
        .set_policy(serde_json::json!({ "write": "propose" }), "test")
        .unwrap(/* t */);
    server
        .cell()
        .propose(
            &ProposalInput {
                note: note(body, &[]),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            "mcp:claude",
            &ProposeContext::default(),
        )
        .unwrap(/* t */)
        .id
        .unwrap(/* t */)
}

/// The ids of the notes of a listing or of a timeline, in their order.
fn ids(value: &Value) -> Vec<String> {
    value["notes"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|note| note["id"].as_str().unwrap(/* t */).to_string())
        .collect()
}

#[tokio::test]
async fn a_stranger_never_hears_of_a_cell() {
    let server = Server::fresh();
    propose(&server, "Claudio skis in the Dolomites.");
    // without a session every path is the same 401 — the server's own
    // cell and any other name alike: a stranger learns neither which
    // cells are there nor which route exists, and `Person` runs FIRST
    let reads = [
        "overview",
        "islands",
        "proposals",
        "notes",
        "notes/01AAAAAAAAAAAAAAAAAAAAAAAA",
        "search?q=x",
        "neighbors?entity=Claudio",
        "timeline?entity=Claudio",
        "tags",
        "decisions",
    ];
    let writes = [
        "notes/01AAAAAAAAAAAAAAAAAAAAAAAA/restore",
        "proposals/01AAAAAAAAAAAAAAAAAAAAAAAA/decision",
        "decisions/01AAAAAAAAAAAAAAAAAAAAAAAA/revert",
        "decisions/revert",
    ];
    for path in reads.iter().chain(writes.iter()) {
        for cell in ["default", "ricette"] {
            for method in [Method::GET, Method::POST] {
                let answer = server
                    .send(method.clone(), &format!("/api/v1/cells/{cell}/{path}"), &[])
                    .await;
                assert_eq!(
                    answer.status,
                    StatusCode::UNAUTHORIZED,
                    "{method} {cell}/{path}: {}",
                    answer.body
                );
                assert_eq!(answer.error().0, "UNAUTHORIZED", "{method} {cell}/{path}");
            }
        }
    }

    // in session: the server's cell answers, and another name is simply
    // not there — on the reads…
    let client = Client::enter(server.clone()).await;
    let missing = reads
        .iter()
        .find(|path| path.starts_with("notes/"))
        .copied()
        .unwrap(/* t */);
    for path in reads.iter().filter(|path| **path != missing) {
        let answer = client.read(&format!("{API}/{path}")).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}: {}", answer.body);
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let other = client.read(&format!("/api/v1/cells/ricette/{path}")).await;
        assert_eq!(
            other.status,
            StatusCode::NOT_FOUND,
            "{path}: {}",
            other.body
        );
        assert_eq!(other.error(), shape("NOT_FOUND", "no such cell"), "{path}");
    }
    // (the one path that names a note the cell has not: 404 here, "no such
    // cell" under another name — the cell comes first)
    let here = client.read(&format!("{API}/{missing}")).await;
    assert_eq!(here.status, StatusCode::NOT_FOUND, "{}", here.body);
    assert_ne!(here.error().1, "no such cell");
    let other = client
        .read(&format!("/api/v1/cells/ricette/{missing}"))
        .await;
    assert_eq!(other.error(), shape("NOT_FOUND", "no such cell"));
    // …and on the writes: the guards of a write, then the 404
    for path in writes {
        let path = format!("/api/v1/cells/ricette/{path}");
        let bare = client.send(Method::POST, &path, &[]).await;
        assert_eq!(bare.status, StatusCode::FORBIDDEN, "{path}: {}", bare.body);
        assert_eq!(
            bare.error(),
            shape("FORBIDDEN", "Missing or foreign Origin")
        );
        let full = client
            .send_body(Method::POST, &path, &client.write_headers(), "{}")
            .await;
        assert_eq!(full.status, StatusCode::NOT_FOUND, "{path}: {}", full.body);
        assert_eq!(full.error(), shape("NOT_FOUND", "no such cell"), "{path}");
    }
}

#[tokio::test]
async fn a_malformed_body_is_a_bad_request() {
    let client = Client::enter(Server::fresh()).await;
    let headers = client.write_headers();
    let restore = format!("{API}/notes/01AAAAAAAAAAAAAAAAAAAAAAAA/restore");
    let parsed_from = "Failed to parse the request body as JSON";
    let read_as = "Failed to deserialize the JSON body into the target type";

    // a body cut in the middle of a string
    let answer = client
        .send_body(Method::POST, DECISION, &headers, "{\"decision\": ")
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    let (code, message) = answer.error();
    assert_eq!(code, "BAD_REQUEST");
    // axum names the field it was reading, then the parser's own words
    assert!(message.starts_with(parsed_from), "{message}");
    assert!(message.contains("decision: EOF while parsing"), "{message}");

    // no body at all
    let answer = client.send(Method::POST, DECISION, &headers).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.body);
    let message = answer.error().1;
    assert!(message.starts_with(parsed_from), "{message}");

    // a body of the wrong shape: a string where a number is wanted, a
    // field that is not there, something that is no object
    for (body, wanted) in [
        (r#"{"version":"x"}"#, "version:"),
        (r#"{}"#, "missing field `version`"),
        ("\"hello\"", ""),
    ] {
        let answer = client
            .send_body(Method::POST, &restore, &headers, body)
            .await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{body}: {}",
            answer.body
        );
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let (code, message) = answer.error();
        assert_eq!(code, "BAD_REQUEST", "{body}");
        assert!(message.starts_with(read_as), "{body}: {message}");
        assert!(message.contains(wanted), "{body}: {message}");
    }

    // a whole body goes on — to the engine, which says the note is not there
    let answer = client
        .send_body(Method::POST, &restore, &headers, r#"{"version":1}"#)
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    assert_eq!(answer.error().0, "NOT_FOUND");
}

#[tokio::test]
async fn a_bad_query_is_a_bad_request() {
    let client = Client::enter(Server::fresh()).await;
    for (path, said) in [
        (format!("{API}/islands?limit=abc"), "limit"),
        (format!("{API}/islands?limit=201"), "limit"),
        (format!("{API}/notes?limit=abc"), "limit"),
        (format!("{API}/notes?limit=0"), "limit"),
        (format!("{API}/notes?limit=201"), "limit"),
        (format!("{API}/notes?cursor=zzz"), "cursor"),
        (format!("{API}/notes?since=soon"), "since"),
        (format!("{API}/notes?until=2026-13-40"), "until"),
        (format!("{API}/search"), "q"),
        (format!("{API}/search?q=%20"), "q"),
        (format!("{API}/search?q=x&limit=0"), "limit"),
        (format!("{API}/search?q=x&limit=101"), "limit"),
        (format!("{API}/search?q=x&at=soon"), "at"),
        (format!("{API}/search?q=x&at=2026-01-01"), "at"),
        (format!("{API}/neighbors"), "entity"),
        (format!("{API}/neighbors?entity=Claudio&depth=9"), "depth"),
        (format!("{API}/neighbors?entity=Claudio&depth=0"), "depth"),
        (format!("{API}/timeline"), "entity"),
        (format!("{API}/overview?since=soon"), "since"),
        (format!("{API}/overview?since=2026-02-30"), "since"),
        (format!("{API}/decisions?since=soon"), "since"),
        (format!("{API}/decisions?until=soon"), "until"),
    ] {
        let answer = client.read(&path).await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{path}: {}",
            answer.body
        );
        assert_eq!(answer.header("content-type"), Some("application/json"));
        let (code, message) = answer.error();
        assert_eq!(code, "BAD_REQUEST", "{path}");
        assert!(message.contains(said), "{path}: {message}");
    }

    // and the same routes, asked well, answer
    let today = time::OffsetDateTime::now_utc().date();
    let yesterday = today - time::Duration::days(1);
    for path in [
        format!("{API}/islands?limit=0"),
        format!("{API}/notes?limit=1"),
        format!("{API}/notes?since={today}"),
        format!("{API}/notes?until={yesterday}"),
        format!("{API}/search?q=x&at=2026-01-01T00:00:00Z&limit=1"),
        format!("{API}/neighbors?entity=Claudio&depth=3"),
        format!("{API}/overview?since={yesterday}"),
        format!("{API}/decisions?since={yesterday}&until={today}"),
    ] {
        let answer = client.read(&path).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}: {}", answer.body);
    }
}

#[tokio::test]
async fn a_query_the_engine_cannot_use_is_a_bad_request() {
    let server = Server::fresh();
    put(&server, &note("Claudio lives in Milan.", &[]));
    let client = Client::enter(server.clone()).await;
    // what the engine says of a text made of punctuation alone
    let said = server
        .cell()
        .search(&SearchQuery::text("!!!"))
        .expect_err(/* t */ "the engine refuses a text with no usable term")
        .to_string();
    assert!(!said.is_empty());
    // the route says the same, as the client's error — not as a 500
    let answer = client.read(&format!("{API}/search?q=%21%21%21")).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.body);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.error(), shape("BAD_REQUEST", &said));
    // the same text with a word in it is a search
    let answer = client
        .read(&format!("{API}/search?q=%21%21%21%20Milan"))
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(
        answer.json()["hits"].as_array().unwrap(/* t */).len(),
        1,
        "{}",
        answer.body
    );
}

#[tokio::test]
async fn the_notes_list_shows_what_the_overview_counts() {
    let server = Server::fresh();
    let milan = put(&server, &note("Claudio lives in Milan.", &["places"]));
    let lake = put(&server, &note("Gaia rows on the lake.", &["sport"]));
    // a proposal waits in the queue: a note in quarantine, which the home
    // does not count
    let queued = propose(&server, "Claudio runs at dawn.");
    let client = Client::enter(server.clone()).await;

    // the list and the home agree: the two living notes, and no more
    let listed = client.read(&format!("{API}/notes")).await.json();
    assert_eq!(
        ids(&listed),
        [milan, lake].map(|id| id.to_string()),
        "{listed}"
    );
    assert_eq!(listed["next_cursor"], Value::Null, "{listed}");
    let overview = client.read(&format!("{API}/overview")).await.json();
    assert_eq!(overview["notes_total"], 2, "{overview}");
    // whatever way the list is asked
    let all = client.read(&format!("{API}/notes?limit=200")).await.json();
    assert_eq!(ids(&all).len(), 2, "{all}");
    let today = time::OffsetDateTime::now_utc().date();
    let fresh = client
        .read(&format!("{API}/notes?since={today}"))
        .await
        .json();
    assert_eq!(ids(&fresh).len(), 2, "{fresh}");
    // the proposal is not lost: the queue lists it, and by id it reads
    let queue = client.read(&format!("{API}/proposals")).await.json();
    let waiting = queue["proposals"].as_array().unwrap(/* t */);
    assert_eq!(waiting.len(), 1, "{queue}");
    assert_eq!(waiting[0]["id"], queued.to_string(), "{queue}");
    let own = client.read(&format!("{API}/notes/{queued}")).await.json();
    assert_eq!(own["note"]["status"], "quarantined", "{own}");
}

#[tokio::test]
async fn every_refusal_of_the_memory_has_one_shape() {
    let server = Server::fresh();
    put(&server, &note("Claudio lives in Milan.", &["places"]));
    let queued = propose(&server, "Gaia rows on the lake.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();
    let mut refused = Vec::new();

    // 401: nobody in
    refused.push(
        client
            .server
            .send(Method::GET, &format!("{API}/notes"), &[])
            .await,
    );
    // 403: a write without the CSRF header
    let mut no_csrf = headers.clone();
    no_csrf.retain(|(name, _)| *name != "x-engramma-csrf");
    refused.push(client.send(Method::POST, DECISION, &no_csrf).await);
    // 404: another cell; a note that is not there; a path that is not one
    refused.push(client.read("/api/v1/cells/ricette/notes").await);
    refused.push(
        client
            .read(&format!("{API}/notes/01AAAAAAAAAAAAAAAAAAAAAAAA"))
            .await,
    );
    refused.push(client.read("/api/v1/no-such-route").await);
    refused.push(client.read(&format!("{API}/notes/zz")).await);
    // 400: a query; a body; a word that is no decision
    refused.push(client.read(&format!("{API}/islands?limit=abc")).await);
    refused.push(
        client
            .send_body(Method::POST, DECISION, &headers, "{")
            .await,
    );
    refused.push(
        client
            .send_body(Method::POST, DECISION, &headers, r#"{"decision":"maybe"}"#)
            .await,
    );
    // 405: PUT is not a supported notes operation
    refused.push(
        client
            .send(Method::PUT, &format!("{API}/notes"), &headers)
            .await,
    );

    // every one of them: the one shape, as JSON, closed like every answer
    for answer in &refused {
        assert_ne!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(
            answer.header("content-type"),
            Some("application/json"),
            "{}",
            answer.body
        );
        let (code, _) = answer.error();
        assert_eq!(
            code,
            match answer.status {
                StatusCode::UNAUTHORIZED => "UNAUTHORIZED",
                StatusCode::FORBIDDEN => "FORBIDDEN",
                StatusCode::NOT_FOUND => "NOT_FOUND",
                StatusCode::BAD_REQUEST => "BAD_REQUEST",
                StatusCode::METHOD_NOT_ALLOWED => "NOT_FOUND",
                other => panic!("a status nobody planned: {other}"),
            },
            "{}",
            answer.body
        );
        for (name, value) in [
            ("content-security-policy", CSP),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "no-referrer"),
            ("cache-control", "no-store"),
        ] {
            assert_eq!(
                answer.header(name),
                Some(value),
                "{} {}",
                answer.status,
                answer.body
            );
        }
    }
    for status in [
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_FOUND,
        StatusCode::BAD_REQUEST,
        StatusCode::METHOD_NOT_ALLOWED,
    ] {
        assert!(
            refused.iter().any(|answer| answer.status == status),
            "no answer with {status}: a refusal was not tried"
        );
    }

    // 409: the engine's. The first decision goes through, the second on
    // the same proposal is refused — and the first one moved the note
    let path = format!("{API}/proposals/{queued}/decision");
    let first = client
        .send_body(Method::POST, &path, &headers, r#"{"decision":"accept"}"#)
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let twice = client
        .send_body(Method::POST, &path, &headers, r#"{"decision":"reject"}"#)
        .await;
    assert_eq!(twice.status, StatusCode::CONFLICT, "{}", twice.body);
    assert_eq!(twice.error().0, "CONFLICT", "{}", twice.body);
    assert_eq!(
        server.cell().get(&queued).unwrap(/* t */).status,
        Status::Active
    );
}

#[tokio::test]
async fn the_notes_list_walks_the_ids_and_its_cursor() {
    let server = Server::fresh();
    let rome = put(&server, &note("Claudio lived in Rome.", &["places"]));
    let milan = put(
        &server,
        &note("[[Claudio]] lives in Milan.", &["places", "cities"]),
    );
    let gaia = put(&server, &note("Gaia Rows on the lake.", &["sport"]));
    // a note born yesterday
    let mut old = note("Claudio lived in Naples long ago.", &["places"]);
    old.created_at = At(time::OffsetDateTime::now_utc() - time::Duration::days(1));
    let old = put(&server, &old);
    // a tombstone is no note of the list; nor is a proposal — it waits in
    // quarantine, and the queue lists it
    let gone = put(&server, &note("Gaia sailed away.", &[]));
    server.cell().delete_note(&gone, "test").unwrap(/* t */);
    let proposal = propose(&server, "Claudio runs at dawn.");
    let client = Client::enter(server.clone()).await;

    // pages of two, in the order of the ids: the cursor is the last id of
    // a page, and the next page starts after it. Four notes are listed
    // here: a page is the last one when nothing follows it
    let first = page(&client, "?limit=2").await;
    assert_eq!(ids(&first), [rome, milan].map(|id| id.to_string()));
    assert_eq!(first["next_cursor"], milan.to_string(), "{first}");
    let second = page(&client, &format!("?limit=2&cursor={milan}")).await;
    assert_eq!(ids(&second), [gaia, old].map(|id| id.to_string()));
    assert_eq!(second["next_cursor"], Value::Null, "{second}");
    // a smaller last page, and a cursor past everything: no cursor either
    let last = page(&client, &format!("?limit=2&cursor={gaia}")).await;
    assert_eq!(ids(&last), [old.to_string()], "{last}");
    assert_eq!(last["next_cursor"], Value::Null, "{last}");
    let end = page(&client, &format!("?cursor={old}")).await;
    assert_eq!(end["notes"], serde_json::json!([]));
    assert_eq!(end["next_cursor"], Value::Null);
    // the proposal is in none of it: it is the queue's to list, and by
    // id it reads all the same
    assert!(
        !ids(&page(&client, "?limit=200").await).contains(&proposal.to_string()),
        "the queue's, not the list's"
    );
    let own = client.read(&format!("{API}/notes/{proposal}")).await.json();
    assert_eq!(own["note"]["status"], "quarantined", "{own}");

    // the filters, on what the notes are
    assert_eq!(
        ids(&page(&client, "?tag=places").await),
        [rome, milan, old].map(|id| id.to_string())
    );
    assert!(ids(&page(&client, "?type=note").await).is_empty());
    assert_eq!(ids(&page(&client, "?type=fact&limit=200").await).len(), 4);
    // who wrote it: the notes of the list are the person's own here, and
    // the assistant's text waits in the queue
    assert_eq!(ids(&page(&client, "?actor=cli").await).len(), 4);
    assert!(ids(&page(&client, "?actor=mcp:claude").await).is_empty());
    // a text: anywhere in the title or the body, whatever the case
    assert!(ids(&page(&client, "?q=LAKES").await).is_empty());
    assert_eq!(ids(&page(&client, "?q=lakE").await), [gaia.to_string()]);
    assert!(ids(&page(&client, "?q=dawn").await).is_empty());
    // when: the day a note was born, from its midnight to its last second
    let today = time::OffsetDateTime::now_utc().date();
    let yesterday = today - time::Duration::days(1);
    assert_eq!(
        ids(&page(&client, &format!("?since={today}")).await).len(),
        3
    );
    assert_eq!(
        ids(&page(&client, &format!("?until={yesterday}")).await),
        [old.to_string()]
    );
    // a cursor that is not an id
    let answer = client.read(&format!("{API}/notes?cursor=zzz")).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn neighbors_are_cut_at_forty_steps_a_depth() {
    let server = Server::fresh();
    // a person who knows forty-five people
    let mut body = String::from("Knows the whole team.\n\n## Relations\n");
    for i in 0..45 {
        body.push_str(&format!("- knows:: [[mate{i:02}]]\n"));
    }
    let mut claudio = note(&body, &[]);
    claudio.note_type = NoteType::Person;
    claudio.title = Some("Claudio".into());
    put(&server, &claudio);
    // and one who knows two
    let mut gaia = note(
        "Rows with two.\n\n## Relations\n- rows_with:: [[Turin]]\n- rows_with:: [[Rome]]",
        &[],
    );
    gaia.note_type = NoteType::Person;
    gaia.title = Some("Gaia".into());
    put(&server, &gaia);
    let client = Client::enter(server).await;

    // forty steps a depth: what is left out is counted, by depth
    let value = client
        .read(&format!("{API}/neighbors?entity=Claudio"))
        .await
        .json();
    assert_eq!(value["entity"], "Claudio");
    assert_eq!(value["depth"], 1);
    let steps = value["steps"].as_array().unwrap(/* t */);
    assert_eq!(steps.len(), 40, "{value}");
    assert!(steps.iter().all(|step| step["depth"] == 1));
    assert!(
        steps.iter().any(|step| step["entity"] == "mate00"
            && step["rel"] == "knows"
            && step["direction"] == "->"
            && step["note_id"] == claudio.id.to_string()),
        "{value}"
    );
    assert_eq!(
        value["more"],
        serde_json::json!([{ "depth": 1, "omitted": 5 }]),
        "{value}"
    );
    // at two steps the cut is per depth: the first stays as it was
    let value = client
        .read(&format!("{API}/neighbors?entity=Claudio&depth=2"))
        .await
        .json();
    assert_eq!(value["depth"], 2);
    let steps = value["steps"].as_array().unwrap(/* t */);
    assert_eq!(steps.iter().filter(|step| step["depth"] == 1).count(), 40);
    assert!(steps.iter().any(|step| step["depth"] == 2), "{value}");
    assert_eq!(
        value["more"].as_array().unwrap(/* t */).iter().find(|more| more["depth"] == 1)
            .unwrap(/* t */)["omitted"],
        5,
        "{value}"
    );

    // a graph that fits says nothing is missing
    let value = client
        .read(&format!("{API}/neighbors?entity=Gaia"))
        .await
        .json();
    let steps = value["steps"].as_array().unwrap(/* t */);
    assert_eq!(steps.len(), 2, "{value}");
    assert!(
        steps
            .iter()
            .all(|step| step["rel"] == "rows_with" && step["depth"] == 1)
    );
    assert!(value.get("more").is_none(), "{value}");
}

// ---------------------------------------------------------------------------
// v0.7.1: what a step says, and what a decision says
// ---------------------------------------------------------------------------

/// v0.7.1: a step of the walk says where it starts (`from`) and names the
/// note that declares it (`title`) — what the map needs to draw an edge
/// from its source, and to name a node two steps out. The walk here:
/// Claudio knows Gaia; Gaia lives in Milan; a manual edge from Gaia cites
/// a fact with a title of its own; a fact with no title mentions Gaia;
/// another manual edge is declared by no note.
#[tokio::test]
async fn neighbors_say_where_a_step_starts_and_what_declares_it() {
    use engramma_core::cell::EdgeInput;
    let server = Server::fresh();
    let mut claudio = note(
        "Skis in the Dolomites.\n\n## Relations\n- knows:: [[Gaia]]",
        &[],
    );
    claudio.note_type = NoteType::Person;
    claudio.title = Some("Claudio".into());
    let claudio = put(&server, &claudio);
    let mut gaia = note(
        "Rows on the lake.\n\n## Relations\n- lives_in:: [[Milan]]",
        &[],
    );
    gaia.note_type = NoteType::Person;
    gaia.title = Some("Gaia".into());
    let gaia = put(&server, &gaia);
    let mut fact = note("The move.", &[]);
    fact.title = Some("Gaia moved to the Orione project".into());
    let fact = put(&server, &fact);
    let untitled = put(&server, &note("[[Gaia]] rows every day.", &[]));
    let manual = |rel: &str, dst: &str, note_id: Option<Ulid>| {
        server
            .cell()
            .link(
                &EdgeInput {
                    src: "Gaia".into(),
                    rel: rel.into(),
                    dst: dst.into(),
                    note_id,
                    valid_from: None,
                    valid_to: None,
                    confidence: Confidence::Stated,
                },
                "test",
            )
            .unwrap(/* t */);
    };
    manual("moved_on", "Orione", Some(fact));
    manual("part_of", "Team", None);
    let client = Client::enter(server).await;

    let value = client
        .read(&format!("{API}/neighbors?entity=Claudio&depth=2"))
        .await
        .json();
    let steps = value["steps"].as_array().unwrap(/* t */).clone();
    let step = |depth: u8, entity: &str, rel: &str| {
        steps
            .iter()
            .find(|step| step["depth"] == depth && step["entity"] == entity && step["rel"] == rel)
            .unwrap_or_else(|| panic!("no step to {entity} by {rel} at {depth}: {value}"))
            .clone()
    };

    // the first depth starts from the entity asked for; the note that
    // declares the step is named by its title
    let knows = step(1, "Gaia", "knows");
    assert_eq!(
        (knows["from"].clone(), knows["direction"].clone()),
        (serde_json::json!("Claudio"), serde_json::json!("->")),
        "{knows}"
    );
    assert_eq!(knows["note_id"], claudio.to_string(), "{knows}");
    assert_eq!(knows["title"], "Claudio", "{knows}");

    // the second depth starts from an entity the first depth reached
    let reached: Vec<String> = steps
        .iter()
        .filter(|step| step["depth"] == 1)
        .map(|step| step["entity"].as_str().unwrap(/* t */).to_string())
        .collect();
    for step in steps.iter().filter(|step| step["depth"] == 2) {
        assert!(
            reached.contains(&step["from"].as_str().unwrap(/* t */).to_string()),
            "a step of the second depth starts from the first: {step} among {reached:?}"
        );
    }
    let milan = step(2, "Milan", "lives_in");
    assert_eq!(
        (
            milan["from"].clone(),
            milan["note_id"].clone(),
            milan["title"].clone()
        ),
        (
            serde_json::json!("Gaia"),
            serde_json::json!(gaia.to_string()),
            serde_json::json!("Gaia")
        ),
        "{milan}"
    );
    // a person's name is its title; a cited fact, by the title it carries
    let orione = step(2, "Orione", "moved_on");
    assert_eq!(
        (orione["from"].clone(), orione["title"].clone()),
        (
            serde_json::json!("Gaia"),
            serde_json::json!("Gaia moved to the Orione project")
        ),
        "{orione}"
    );
    assert_eq!(orione["note_id"], fact.to_string(), "{orione}");
    // and a step that comes back to the start names where it starts
    let back = step(2, "Claudio", "knows");
    assert_eq!(
        (back["from"].clone(), back["title"].clone()),
        (serde_json::json!("Gaia"), serde_json::json!("Claudio")),
        "{back}"
    );

    // a note with no title: the step is there, and says no title
    let mentioned = steps
        .iter()
        .find(|step| step["note_id"] == untitled.to_string())
        .unwrap_or_else(|| panic!("the note that mentions Gaia declares a step: {value}"));
    assert_eq!(mentioned["title"], Value::Null, "{mentioned}");
    // and a manual edge is declared by no note: no note, no title
    let manual = step(2, "Team", "part_of");
    assert_eq!(
        (manual["note_id"].clone(), manual["title"].clone()),
        (Value::Null, Value::Null),
        "{manual}"
    );

    // every step carries both, and nothing more than the walk says
    for step in &steps {
        assert!(
            step["from"].is_string() && step.get("title").is_some(),
            "{step}"
        );
    }
    assert_eq!(
        keys_of(&steps[0]),
        [
            "depth",
            "entity",
            "from",
            "rel",
            "direction",
            "note_id",
            "title",
            "valid_from",
            "valid_to"
        ],
        "{}",
        steps[0]
    );
}

/// The keys of an object, in the order they are written.
fn keys_of(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .expect(/* t */ "an object")
        .keys()
        .map(String::as_str)
        .collect()
}

/// v0.7.1: a decision of the registry says which operation reverted it —
/// `null` while it stands, the op of the revert once it was cancelled:
/// the registry's own `reverted_by`, as the engine keeps it.
#[tokio::test]
async fn a_decision_says_which_operation_reverted_it() {
    let server = Server::fresh();
    let queued = propose(&server, "Claudio runs at dawn.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();
    let registry = || format!("{API}/decisions");
    let row = |answer: &Answer| -> Value {
        let rows = answer.json()["decisions"].as_array().unwrap(/* t */).clone();
        assert_eq!(rows.len(), 1, "one decision: {rows:?}");
        rows[0].clone()
    };

    // an active decision: nobody reverted it
    let decided = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{queued}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(decided.status, StatusCode::OK, "{}", decided.body);
    let op = decided.json()["op"].as_str().unwrap(/* t */).to_string();
    let active = row(&client.read(&registry()).await);
    assert_eq!(active["op_id"], op, "{active}");
    assert_eq!(active["state"], "active", "{active}");
    assert_eq!(active["reverted_by"], Value::Null, "{active}");

    // reverted: by the operation that reverted it
    let reverted = client
        .send_body(
            Method::POST,
            &format!("{API}/decisions/{op}/revert"),
            &headers,
            r#"{"reason":"a change of mind"}"#,
        )
        .await;
    assert_eq!(reverted.status, StatusCode::OK, "{}", reverted.body);
    let cancelled = row(&client.read(&registry()).await);
    assert_eq!(cancelled["state"], "reverted", "{cancelled}");
    let by = cancelled["reverted_by"]
        .as_str()
        .unwrap_or_else(|| panic!("{cancelled}"));
    assert_ne!(by, op, "the revert is an operation of its own: {cancelled}");
    assert!(Ulid::from_string(by).is_ok(), "a ULID, whole: {by}");
    // the registry's own word: the engine keeps the op of the revert
    let kept = server
        .cell()
        .decisions(&engramma_core::cell::proposals::DecisionsFilter::default())
        .unwrap(/* t */)
        .into_iter()
        .next()
        .expect(/* t */ "the one decision");
    assert_eq!(
        kept.reverted_by.map(|id| id.to_string()).as_deref(),
        Some(by)
    );
    // and it is the revert's operation, the only one on the cell
    let reverts: Vec<String> = server
        .cell()
        .ops()
        .unwrap(/* t */)
        .into_iter()
        .filter(|op| op.kind.as_str() == "revert_decision")
        .map(|op| op.op_id.to_string())
        .collect();
    assert_eq!(reverts, [by.to_string()], "{reverts:?}");
    assert_eq!(
        keys_of(&cancelled),
        [
            "op_id",
            "proposal",
            "target",
            "decision",
            "actor",
            "decided_at",
            "reason",
            "review",
            "state",
            "reverted_by",
            "title",
        ],
        "{cancelled}"
    );
}

/// v0.7.1: the devices, the policy and the models answer what the typed
/// structs write — the structs the CLI prints its own JSON through. The
/// answer of each route is the serialization of `device_rows`,
/// `policy_json`, of the stored document read as `PolicyDoc` (what
/// `policy set --json` prints), and of `model_rows`, on the same root and
/// the same cell: no key is lost between the struct and the wire, and
/// none is added.
#[tokio::test]
async fn the_typed_routes_answer_what_the_typed_structs_write() {
    use engramma_core::cell::policy::Policy;
    let server = Server::fresh();
    let root = server.state.root.clone();
    // a device list, as `devices init` makes one
    {
        use engramma_sync::device::DeviceKey;
        use engramma_sync::registry::DeviceRegistry;
        let key = DeviceKey::load_or_create(&root).unwrap(/* t */);
        DeviceRegistry::open(&root)
            .unwrap(/* t */)
            .create_first(&key, "laptop")
            .unwrap(/* t */);
    }
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    // the devices: the rows of the list, and no sync — the cell is not shared
    let devices = client.read("/api/v1/devices").await.json();
    assert_eq!(
        devices,
        serde_json::json!({
            "devices": crate::device_rows(&root).unwrap(/* t */),
            "sync": serde_json::Value::Null,
        }),
        "{devices}"
    );

    // the policy as the engine reads it, typed
    let shown = client.read(&format!("{API}/policy")).await.json();
    assert_eq!(
        shown,
        serde_json::json!({
            "cell": "default",
            "set": false,
            "policy": crate::policy_json(&server.cell().policy_of().unwrap(/* t */)),
        }),
        "{shown}"
    );
    // the policy as it stands after a write: the stored document, typed —
    // only the fields it holds
    let written = client
        .send_body(
            Method::PUT,
            &format!("{API}/policy"),
            &headers,
            r#"{"max_auto_per_hour":5,"reviewer":"bravo","write":"auto"}"#,
        )
        .await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.body);
    let stored = server.cell().policy().unwrap(/* t */).expect(/* t */ "set");
    let parsed = Policy::parse(&stored).unwrap(/* t */);
    assert_eq!(
        written.json(),
        serde_json::json!({
            "policy": crate::policy_doc(&stored).unwrap(/* t */),
            "warnings": crate::policy_warning(&root, &parsed).into_iter().collect::<Vec<_>>(),
        }),
        "{}",
        written.body
    );
    let answered = written.json();
    let held: Vec<&str> = answered["policy"]
        .as_object()
        .unwrap(/* t */)
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        held,
        ["write", "reviewer", "max_auto_per_hour"],
        "the three fields the body gave, and only those, in the order of the fields"
    );

    // the models: the rows of the model root of this computer, with the
    // state the cell gives each
    let models = client.read("/api/v1/models").await.json();
    let model_root = engramma_embed::spec::model_root();
    let states = server.cell().models().unwrap(/* t */);
    let (rows, warnings) = crate::model_rows(&model_root, &states);
    assert_eq!(
        models,
        serde_json::json!({
            "builtin": engramma_embed::ModelSpec::builtin_models().into_iter().map(|m|m.id).collect::<Vec<_>>(),
            "model_root": model_root.display().to_string(),
            "models": rows,
            "warnings": warnings,
        }),
        "{models}"
    );
}

// ---------------------------------------------------------------------------
// background vectors after app writes
// ---------------------------------------------------------------------------

/// Poll `check` every 5 ms up to 5 s (never a long fixed sleep).
async fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !check() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for: {what}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Deterministic 8-dim fake embedder for `serve` tests: hashes each text so
/// different bodies produce measurably different vectors, and counts passes.
struct FakeServeEmbedder {
    id: &'static str,
    calls: Arc<std::sync::atomic::AtomicUsize>,
    fail: bool,
    drops: Option<Arc<std::sync::atomic::AtomicUsize>>,
    /// Optional one-shot gate on an `embed()` call: signals `entered`,
    /// then waits for `release` so tests can observe an in-flight pass.
    gate: std::sync::Mutex<
        Option<(
            std::sync::mpsc::SyncSender<()>,
            std::sync::mpsc::Receiver<()>,
        )>,
    >,
}

impl Drop for FakeServeEmbedder {
    fn drop(&mut self) {
        if let Some(drops) = &self.drops {
            drops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

impl FakeServeEmbedder {
    fn new(id: &'static str) -> (Arc<Self>, Arc<std::sync::atomic::AtomicUsize>) {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let embedder = Arc::new(Self {
            id,
            calls: Arc::clone(&calls),
            fail: false,
            drops: None,
            gate: std::sync::Mutex::new(None),
        });
        (embedder, calls)
    }

    fn failing(id: &'static str) -> (Arc<Self>, Arc<std::sync::atomic::AtomicUsize>) {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let embedder = Arc::new(Self {
            id,
            calls: Arc::clone(&calls),
            fail: true,
            drops: None,
            gate: std::sync::Mutex::new(None),
        });
        (embedder, calls)
    }

    fn gated(
        id: &'static str,
    ) -> (
        Arc<Self>,
        Arc<std::sync::atomic::AtomicUsize>,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::SyncSender<()>,
    ) {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
        let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
        let embedder = Arc::new(Self {
            id,
            calls: Arc::clone(&calls),
            fail: false,
            drops: None,
            gate: std::sync::Mutex::new(Some((entered_tx, release_rx))),
        });
        (embedder, calls, entered_rx, release_tx)
    }

    fn vector_for(text: &str) -> Vec<f32> {
        let mut v = vec![0.0_f32; 8];
        for (i, b) in text.bytes().enumerate() {
            v[i % 8] += f32::from(b);
        }
        engramma_core::embed::l2_normalize(&mut v);
        v
    }
}

impl engramma_core::embed::Embedder for FakeServeEmbedder {
    fn model_id(&self) -> &str {
        self.id
    }

    fn dim(&self) -> usize {
        8
    }

    fn max_tokens(&self) -> usize {
        8_192
    }

    fn embed(
        &self,
        texts: &[&str],
        _kind: engramma_core::TextKind,
    ) -> Result<Vec<Vec<f32>>, engramma_core::EmbedError> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let gate = self.gate.lock().unwrap(/* t */).take();
        if let Some((entered_tx, release_rx)) = gate {
            let _ = entered_tx.send(());
            let _ = release_rx.recv_timeout(std::time::Duration::from_secs(5));
        }
        if self.fail {
            return Err(engramma_core::EmbedError::Remote(
                "simulated embed failure".into(),
            ));
        }
        Ok(texts.iter().map(|t| Self::vector_for(t)).collect())
    }
}

fn counting_loader(
    embedder: Arc<dyn engramma_core::embed::Embedder>,
) -> (
    super::embed::EmbedderLoader,
    Arc<std::sync::atomic::AtomicUsize>,
) {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let loads_ref = Arc::clone(&loads);
    let loader: super::embed::EmbedderLoader = Arc::new(move |_| {
        loads_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(Arc::clone(&embedder)))
    });
    (loader, loads)
}

fn stored_note_hash(cell: &Cell, model: &str, id: &Ulid) -> Option<String> {
    cell.debug_column(&format!(
        "SELECT note_hash FROM note_vectors WHERE model = '{model}' AND note_id = '{id}' AND chunk = 0"
    ))
    .unwrap(/* t */)
    .into_iter()
    .next()
}

fn stored_vector_hex(cell: &Cell, model: &str, id: &Ulid) -> Option<String> {
    cell.debug_column(&format!(
        "SELECT hex(vec) FROM note_vectors WHERE model = '{model}' AND note_id = '{id}' AND chunk = 0"
    ))
    .unwrap(/* t */)
    .into_iter()
    .next()
}

fn vector_count(cell: &Cell, model: &str) -> usize {
    cell.debug_column(&format!(
        "SELECT CAST(COUNT(*) AS TEXT) FROM note_vectors WHERE model = '{model}' AND chunk = 0"
    ))
    .unwrap(/* t */)
    .first()
    .and_then(|s| s.parse().ok())
    .unwrap_or(0)
}

#[tokio::test]
async fn decide_accept_and_edit_embed_in_background() {
    let (fake, _calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let accepted_id = propose(&server, "Claudio lives in Milan.");
    let edited_id = propose(&server, "Gaia works in Rome.");
    assert_eq!(
        loads.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "embedder stays unloaded before any write"
    );

    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    // Plain accept: gets the vector of the original text.
    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{accepted_id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let expected_accept_hash =
        engramma_core::embed::note_hash("fake@1", None, "Claudio lives in Milan.");
    wait_until("accepted note vector", || {
        stored_note_hash(server.cell(), "fake@1", &accepted_id).as_deref()
            == Some(expected_accept_hash.as_str())
    })
    .await;
    let expected_accept_vec: String =
        engramma_core::embed::encode_vec(&FakeServeEmbedder::vector_for("Claudio lives in Milan."))
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
    assert_eq!(
        stored_vector_hex(server.cell(), "fake@1", &accepted_id).as_deref(),
        Some(expected_accept_vec.as_str())
    );

    // Accept with edit: gets the vector of the NEW text.
    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{edited_id}/decision"),
            &headers,
            r#"{"decision":"edit","text":"Gaia works in Turin."}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let expected_edit_hash =
        engramma_core::embed::note_hash("fake@1", None, "Gaia works in Turin.");
    wait_until("edited note vector", || {
        stored_note_hash(server.cell(), "fake@1", &edited_id).as_deref()
            == Some(expected_edit_hash.as_str())
    })
    .await;
    let expected_edit_vec: String =
        engramma_core::embed::encode_vec(&FakeServeEmbedder::vector_for("Gaia works in Turin."))
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
    assert_eq!(
        stored_vector_hex(server.cell(), "fake@1", &edited_id).as_deref(),
        Some(expected_edit_vec.as_str())
    );
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test]
async fn decide_reject_starts_no_embedding_pass() {
    let (fake, calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let id = propose(&server, "Orion has three moons.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{id}/decision"),
            &headers,
            r#"{"decision":"reject","reason":"not true"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    // Give the runtime a couple of ticks to prove nothing was spawned.
    tokio::task::yield_now().await;
    assert!(server.state.embed.is_idle());
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(vector_count(server.cell(), "fake@1"), 0);
}

#[tokio::test]
async fn restore_and_reverted_rejection_get_their_vectors() {
    let (fake, calls) = FakeServeEmbedder::new("fake@1");
    let (loader, _loads) = counting_loader(fake.clone());
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    // 1. Restore: a note edited from v1 to v2 and already embedded at v2 gets
    //    re-embedded with v1's text after POST .../restore.
    let v1_body = "Claudio prefers tea.";
    let v2_body = "Claudio prefers coffee.";
    let restored_id = put(&server, &note(v1_body, &[]));
    server
        .cell()
        .patch_note(
            &restored_id,
            &engramma_core::NotePatch {
                body: Some(v2_body.into()),
                ..Default::default()
            },
            "test",
        )
        .unwrap(/* t */);
    server.cell().embed_pending(fake.as_ref(), 512).unwrap(/* t */);
    let v2_hash = engramma_core::embed::note_hash("fake@1", None, v2_body);
    assert_eq!(
        stored_note_hash(server.cell(), "fake@1", &restored_id).as_deref(),
        Some(v2_hash.as_str())
    );

    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();
    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/notes/{restored_id}/restore"),
            &headers,
            r#"{"version":1}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let v1_hash = engramma_core::embed::note_hash("fake@1", None, v1_body);
    wait_until("restored note vector", || {
        stored_note_hash(server.cell(), "fake@1", &restored_id).as_deref() == Some(v1_hash.as_str())
    })
    .await;

    // 2. Revert of a rejection via revert_one: the rejected note (tombstone,
    //    no vector) returns to living and gets its vector.
    let rejected_id = propose(&server, "Gaia plays cello.");
    let dec = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{rejected_id}/decision"),
            &headers,
            r#"{"decision":"reject"}"#,
        )
        .await;
    assert_eq!(dec.status, StatusCode::OK, "{}", dec.body);
    let op = dec.json()["op"].as_str().unwrap(/* t */).to_string();
    assert!(stored_note_hash(server.cell(), "fake@1", &rejected_id).is_none());

    let rev = client
        .send_body(
            Method::POST,
            &format!("{API}/decisions/{op}/revert"),
            &headers,
            r#"{"reason":"undo reject"}"#,
        )
        .await;
    assert_eq!(rev.status, StatusCode::OK, "{}", rev.body);
    let rej_hash = engramma_core::embed::note_hash("fake@1", None, "Gaia plays cello.");
    wait_until("reverted rejection vector", || {
        stored_note_hash(server.cell(), "fake@1", &rejected_id).as_deref()
            == Some(rej_hash.as_str())
    })
    .await;

    // 3. Bulk revert: dry_run triggers nothing; real revert embeds the note.
    let bulk_id = propose(&server, "Orion sails at dawn.");
    let dec2 = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{bulk_id}/decision"),
            &headers,
            r#"{"decision":"reject"}"#,
        )
        .await;
    assert_eq!(dec2.status, StatusCode::OK, "{}", dec2.body);
    assert!(stored_note_hash(server.cell(), "fake@1", &bulk_id).is_none());

    let calls_before_dry = calls.load(std::sync::atomic::Ordering::SeqCst);
    let dry = client
        .send_body(
            Method::POST,
            &format!("{API}/decisions/revert"),
            &headers,
            r#"{"by":"user@app","dry_run":true}"#,
        )
        .await;
    assert_eq!(dry.status, StatusCode::OK, "{}", dry.body);
    tokio::task::yield_now().await;
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        calls_before_dry,
        "dry_run must not start embedding"
    );

    let real = client
        .send_body(
            Method::POST,
            &format!("{API}/decisions/revert"),
            &headers,
            r#"{"by":"user@app","dry_run":false}"#,
        )
        .await;
    assert_eq!(real.status, StatusCode::OK, "{}", real.body);
    let bulk_hash = engramma_core::embed::note_hash("fake@1", None, "Orion sails at dawn.");
    wait_until("bulk reverted note vector", || {
        stored_note_hash(server.cell(), "fake@1", &bulk_id).as_deref() == Some(bulk_hash.as_str())
    })
    .await;
}

#[tokio::test]
async fn twenty_decides_coalesce_into_at_most_two_passes_without_blocking() {
    let (fake, calls, entered_rx, release_tx) = FakeServeEmbedder::gated("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let ids: Vec<Ulid> = (0..20)
        .map(|i| propose(&server, &format!("Claudio note number {i}.")))
        .collect();
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    // First decide returns 200 immediately without waiting for embedding.
    let first = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{}/decision", ids[0]),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);

    // Wait until pass 1 is actively inside Embedder::embed().
    tokio::task::spawn_blocking(move || {
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect(/* t */ "pass 1 entered embed()")
    })
    .await
    .unwrap(/* t */);

    // While pass 1 is held in flight, send the other 19 decides in a row:
    // none of them may block on the running embed pass.
    for id in &ids[1..] {
        let res = client
            .send_body(
                Method::POST,
                &format!("{API}/proposals/{id}/decision"),
                &headers,
                r#"{"decision":"accept"}"#,
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    }

    // Release pass 1; pass 2 should embed the remaining 19 notes in one go.
    release_tx.send(()).unwrap(/* t */);

    wait_until("all 20 notes embedded", || {
        vector_count(server.cell(), "fake@1") == 20 && server.state.embed.is_idle()
    })
    .await;

    let total_passes = calls.load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        total_passes <= 2,
        "20 decides must coalesce into at most 2 embed passes, got {total_passes}"
    );
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    for (i, id) in ids.iter().enumerate() {
        let want =
            engramma_core::embed::note_hash("fake@1", None, &format!("Claudio note number {i}."));
        assert_eq!(
            stored_note_hash(server.cell(), "fake@1", id).as_deref(),
            Some(want.as_str())
        );
    }
}

#[tokio::test]
async fn failing_embedder_never_fails_the_decision() {
    let (fake, calls) = FakeServeEmbedder::failing("fake@1");
    let (loader, _loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let id = propose(&server, "Gaia reads at night.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.json()["decision"], "accepted");

    wait_until("failing pass attempted and finished", || {
        calls.load(std::sync::atomic::Ordering::SeqCst) == 1 && server.state.embed.is_idle()
    })
    .await;

    assert_eq!(
        server.cell().get(&id).unwrap(/* t */).status,
        Status::Active
    );
    assert_eq!(vector_count(server.cell(), "fake@1"), 0);
}

#[tokio::test]
async fn mismatched_embedder_model_writes_no_vectors_and_no_error() {
    let (fake, calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    // Cell expects a different model than the configured embedder.
    server.cell().add_model("other@2", 8).unwrap(/* t */);

    let id = propose(&server, "Claudio cooks pasta.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);

    wait_until("mismatched pass checked and finished", || {
        loads.load(std::sync::atomic::Ordering::SeqCst) == 1 && server.state.embed.is_idle()
    })
    .await;

    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(vector_count(server.cell(), "other@2"), 0);
    assert_eq!(vector_count(server.cell(), "fake@1"), 0);
}

#[tokio::test]
async fn missing_config_json_loads_nothing_and_returns_ok() {
    let server = Server::fresh();
    server.cell().add_model("fake@1", 8).unwrap(/* t */);
    let id = propose(&server, "Orion rises in winter.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);

    wait_until("missing config cached", || {
        server.state.embed.is_initialized() && server.state.embed.is_idle()
    })
    .await;

    assert_eq!(
        server.cell().get(&id).unwrap(/* t */).status,
        Status::Active
    );
    assert_eq!(vector_count(server.cell(), "fake@1"), 0);
}

#[tokio::test]
async fn startup_catches_up_pending_notes_in_background() {
    let (fake, calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let a = put(&server, &note("Claudio lives in Milan.", &[]));
    let b = put(&server, &note("Gaia works in Turin.", &[]));
    let c = put(&server, &note("Orion rises in winter.", &[]));
    assert_eq!(vector_count(server.cell(), "fake@1"), 0);
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 0);

    server.state.embed.schedule_startup();

    wait_until("startup catch-up embeds all 3 pending notes", || {
        vector_count(server.cell(), "fake@1") == 3 && server.state.embed.is_idle()
    })
    .await;

    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(server.cell().pending_embeddings().unwrap(/* t */), 0);
    for (id, body) in [
        (a, "Claudio lives in Milan."),
        (b, "Gaia works in Turin."),
        (c, "Orion rises in winter."),
    ] {
        let want = engramma_core::embed::note_hash("fake@1", None, body);
        assert_eq!(
            stored_note_hash(server.cell(), "fake@1", &id).as_deref(),
            Some(want.as_str())
        );
    }
    let models = server.cell().models().unwrap(/* t */);
    assert_eq!(models[0].state, engramma_core::ModelState::Ready);
}

#[tokio::test]
async fn startup_without_pending_notes_never_loads_embedder() {
    let (fake, calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake.clone());
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    put(&server, &note("Claudio already has a vector.", &[]));
    put(&server, &note("Gaia already has a vector.", &[]));
    // Pre-embed before startup so nothing waits.
    server.cell().embed_pending(fake.as_ref(), 512).unwrap(/* t */);
    calls.store(0, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(server.cell().pending_embeddings().unwrap(/* t */), 0);

    // `schedule_startup` flips `running = true` synchronously before spawning,
    // so waiting for `is_idle()` guarantees the startup check ran to completion.
    server.state.embed.schedule_startup();
    wait_until("startup check finished", || server.state.embed.is_idle()).await;

    assert_eq!(
        loads.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "embedder must NOT be loaded at startup when nothing is pending"
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(!server.state.embed.is_initialized());
}

#[tokio::test]
async fn idle_embedder_is_released_and_reloaded_on_next_decide() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let loads_ref = Arc::clone(&loads);
    let drops_ref = Arc::clone(&drops);
    let calls_ref = Arc::clone(&calls);
    let loader: super::embed::EmbedderLoader = Arc::new(move |_| {
        loads_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(Arc::new(FakeServeEmbedder {
            id: "fake@1",
            calls: Arc::clone(&calls_ref),
            fail: false,
            drops: Some(Arc::clone(&drops_ref)),
            gate: std::sync::Mutex::new(None),
        })))
    });
    let server =
        Server::with_embedder_and_idle_timeout(loader, std::time::Duration::from_millis(80));
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let first_id = propose(&server, "Claudio visits Genoa.");
    let second_id = propose(&server, "Gaia paints Orion.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    // First decide loads the embedder and embeds note 1.
    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{first_id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let first_hash = engramma_core::embed::note_hash("fake@1", None, "Claudio visits Genoa.");
    wait_until("first note embedded", || {
        stored_note_hash(server.cell(), "fake@1", &first_id).as_deref() == Some(first_hash.as_str())
    })
    .await;
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);

    // After the shortened idle timeout, the embedder slot is empty and dropped.
    wait_until("embedder released after idle timeout", || {
        !server.state.embed.is_loaded() && drops.load(std::sync::atomic::Ordering::SeqCst) == 1
    })
    .await;

    // A decide after the release reloads the embedder and embeds note 2.
    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{second_id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    // The first pass already embedded note 2 too (pending work counts every
    // living note, the queued proposal included), so its hash alone says
    // nothing about the reload: wait for the reload itself, which the
    // decide schedules in the background.
    let second_hash = engramma_core::embed::note_hash("fake@1", None, "Gaia paints Orion.");
    wait_until("second note embedded after reload", || {
        loads.load(std::sync::atomic::Ordering::SeqCst) == 2
            && stored_note_hash(server.cell(), "fake@1", &second_id).as_deref()
                == Some(second_hash.as_str())
    })
    .await;
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 2);

    // And it releases again once idle.
    wait_until("reloaded embedder released after idle timeout", || {
        !server.state.embed.is_loaded() && drops.load(std::sync::atomic::Ordering::SeqCst) == 2
    })
    .await;
}

#[tokio::test]
async fn twenty_sequential_decides_within_idle_window_reuse_the_loaded_embedder() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let loads_ref = Arc::clone(&loads);
    let drops_ref = Arc::clone(&drops);
    let calls_ref = Arc::clone(&calls);
    let loader: super::embed::EmbedderLoader = Arc::new(move |_| {
        loads_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(Arc::new(FakeServeEmbedder {
            id: "fake@1",
            calls: Arc::clone(&calls_ref),
            fail: false,
            drops: Some(Arc::clone(&drops_ref)),
            gate: std::sync::Mutex::new(None),
        })))
    });
    // Uses the real 60-second idle window: 20 sequential passes inside it must
    // reuse the single loaded embedder without unloading and reloading.
    let server = Server::with_embedder(loader);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let ids: Vec<Ulid> = (0..20)
        .map(|i| propose(&server, &format!("Orion sequential fact {i}.")))
        .collect();
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    for (i, id) in ids.iter().enumerate() {
        let res = client
            .send_body(
                Method::POST,
                &format!("{API}/proposals/{id}/decision"),
                &headers,
                r#"{"decision":"accept"}"#,
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.body);
        let want =
            engramma_core::embed::note_hash("fake@1", None, &format!("Orion sequential fact {i}."));
        wait_until("sequential note embedded", || {
            stored_note_hash(server.cell(), "fake@1", id).as_deref() == Some(want.as_str())
                && server.state.embed.is_idle()
        })
        .await;
    }

    assert_eq!(vector_count(server.cell(), "fake@1"), 20);
    assert_eq!(
        loads.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "20 passes within the idle window must load the model only once"
    );
    assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(server.state.embed.is_loaded());
}

#[tokio::test]
async fn idle_timer_never_unloads_embedder_while_a_pass_is_in_flight() {
    let loads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
    let gate_holder = Arc::new(std::sync::Mutex::new(Some((entered_tx, release_rx))));
    let loads_ref = Arc::clone(&loads);
    let drops_ref = Arc::clone(&drops);
    let calls_ref = Arc::clone(&calls);
    let gate_ref = Arc::clone(&gate_holder);
    let loader: super::embed::EmbedderLoader = Arc::new(move |_| {
        loads_ref.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Some(Arc::new(FakeServeEmbedder {
            id: "fake@1",
            calls: Arc::clone(&calls_ref),
            fail: false,
            drops: Some(Arc::clone(&drops_ref)),
            gate: std::sync::Mutex::new(gate_ref.lock().unwrap(/* t */).take()),
        })))
    });
    let idle = std::time::Duration::from_millis(50);
    let server = Server::with_embedder_and_idle_timeout(loader, idle);
    server.cell().add_model("fake@1", 8).unwrap(/* t */);

    let id = propose(&server, "Claudio stays on course.");
    let client = Client::enter(server.clone()).await;
    let headers = client.write_headers();

    let res = client
        .send_body(
            Method::POST,
            &format!("{API}/proposals/{id}/decision"),
            &headers,
            r#"{"decision":"accept"}"#,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);

    // Wait until the pass is actively inside embed().
    tokio::task::spawn_blocking(move || {
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect(/* t */ "pass entered embed()")
    })
    .await
    .unwrap(/* t */);

    // Hold the pass open well beyond the 50ms idle timeout: the model must
    // stay loaded and untouched while in use.
    tokio::time::sleep(std::time::Duration::from_millis(160)).await;
    assert!(server.state.embed.is_loaded());
    assert_eq!(drops.load(std::sync::atomic::Ordering::SeqCst), 0);

    // Release the pass: note gets its vector, and only afterwards does the
    // idle timer unload the embedder.
    release_tx.send(()).unwrap(/* t */);
    let want = engramma_core::embed::note_hash("fake@1", None, "Claudio stays on course.");
    wait_until("gated note embedded", || {
        stored_note_hash(server.cell(), "fake@1", &id).as_deref() == Some(want.as_str())
    })
    .await;
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);

    wait_until("embedder released after gated pass finishes", || {
        !server.state.embed.is_loaded() && drops.load(std::sync::atomic::Ordering::SeqCst) == 1
    })
    .await;
}

// ---------------------------------------------------------------------------
// stage 4.1: documents cells, sandboxed originals, upload guards, merged search
// ---------------------------------------------------------------------------

fn create_docs_cell_in(root: &std::path::Path, name: &str) -> Cell {
    let dir = root.join("cells");
    std::fs::create_dir_all(&dir).unwrap(/* t */);
    Cell::create_documents(&dir.join(format!("{name}.sqlite")), name, "user@cli").unwrap(/* t */)
}

fn seed_html_document(
    root: &std::path::Path,
    docs: &Cell,
    title: &str,
    html: &[u8],
    body_en: &str,
    body_fr: &str,
) -> (Ulid, Ulid, Ulid, String) {
    let tmp = root.join("seed-doc.html");
    std::fs::write(&tmp, html).unwrap(/* t */);
    let blob = engramma_core::blobs::put_blob(root, &tmp).unwrap(/* t */);
    let _ = std::fs::remove_file(&tmp);

    let now = At(time::OffsetDateTime::now_utc());
    let doc_id = engramma_core::id::new_ulid().unwrap(/* t */);
    let p1_id = engramma_core::id::new_ulid().unwrap(/* t */);
    let p2_id = engramma_core::id::new_ulid().unwrap(/* t */);

    let doc = Note {
        id: doc_id,
        note_type: NoteType::Document,
        title: Some(title.to_string()),
        body: "Pages: 2\nPassages: 2\n".to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: format!("file:{title}"),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![
            (
                "x-blob".into(),
                engramma_core::format::yaml::YamlValue::Map(vec![
                    (
                        "hash".into(),
                        engramma_core::format::yaml::YamlValue::Str(blob.hash.clone()),
                    ),
                    (
                        "mime".into(),
                        engramma_core::format::yaml::YamlValue::Str("text/html".into()),
                    ),
                    (
                        "size".into(),
                        engramma_core::format::yaml::YamlValue::Int(blob.size as i64),
                    ),
                    (
                        "pages".into(),
                        engramma_core::format::yaml::YamlValue::Int(2),
                    ),
                ]),
            ),
            (
                "x-reader".into(),
                engramma_core::format::yaml::YamlValue::Str("html-reader@1".into()),
            ),
            (
                "x-added-from".into(),
                engramma_core::format::yaml::YamlValue::Str("file".into()),
            ),
        ],
    };

    let make_passage =
        |id: Ulid, order: i64, page: i64, section: &str, text: &str, lang: Lang| Note {
            id,
            note_type: NoteType::Passage,
            title: None,
            body: format!("{text}\n\n## Relations\n- part_of:: [[{title}]]\n"),
            tags: vec![],
            scope: None,
            lang: Some(lang),
            source: format!("file:{title}"),
            confidence: Confidence::External,
            status: Status::Active,
            valid_from: None,
            valid_to: None,
            supersedes: vec![],
            created_at: now,
            updated_at: now,
            extensions: vec![
                (
                    "x-document".into(),
                    engramma_core::format::yaml::YamlValue::Str(doc_id.to_string()),
                ),
                (
                    "x-anchor".into(),
                    engramma_core::format::yaml::YamlValue::Map(vec![
                        (
                            "page".into(),
                            engramma_core::format::yaml::YamlValue::Int(page),
                        ),
                        (
                            "bbox".into(),
                            engramma_core::format::yaml::YamlValue::Seq(vec![
                                engramma_core::format::yaml::YamlValue::Float(0.1),
                                engramma_core::format::yaml::YamlValue::Float(0.2),
                                engramma_core::format::yaml::YamlValue::Float(0.9),
                                engramma_core::format::yaml::YamlValue::Float(0.35),
                            ]),
                        ),
                        (
                            "locator".into(),
                            engramma_core::format::yaml::YamlValue::Null,
                        ),
                        (
                            "order".into(),
                            engramma_core::format::yaml::YamlValue::Int(order),
                        ),
                    ]),
                ),
                (
                    "x-section".into(),
                    engramma_core::format::yaml::YamlValue::Str(section.into()),
                ),
            ],
        };

    let p1 = make_passage(p1_id, 0, 1, "Overview", body_en, Lang::En);
    let p2 = make_passage(p2_id, 1, 2, "Clause", body_fr, Lang::Fr);
    docs.put_notes(&[doc, p1, p2], "user@app").unwrap(/* t */);
    (doc_id, p1_id, p2_id, blob.hash)
}

#[tokio::test]
async fn documents_cell_responds_while_other_memory_and_unknown_cells_give_404() {
    let server = Server::fresh();
    let root = &server.state.root;
    let docs = create_docs_cell_in(root, "docs");
    // Create a second memory cell: must stay 404!
    let other_mem_path = root.join("cells").join("other_mem.sqlite");
    Cell::create_unjudged(&other_mem_path, "other_mem", "test").unwrap(/* t */);

    let html =
        b"<!doctype html><html><body><script>alert(1)</script><p>Orion handbook</p></body></html>";
    let (doc_id, p1_id, _p2_id, blob_hash) = seed_html_document(
        root,
        &docs,
        "Orion Handbook.html",
        html,
        "Orion renewable energy tariff schedule for Claudio.",
        "La résiliation anticipée du contrat Orion exige trente jours de préavis.",
    );

    let client = Client::enter(server.clone()).await;

    // Capabilities list the discovered documents cell.
    let caps = client.read("/api/v1/capabilities").await;
    assert_eq!(caps.status, StatusCode::OK, "{}", caps.body);
    assert_eq!(caps.json()["documents_cells"], serde_json::json!(["docs"]));

    // Documents cell responds on list and detail.
    let list = client.read("/api/v1/cells/docs/documents").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let list_json = list.json();
    assert_eq!(list_json["cell"], "docs");
    assert_eq!(list_json["documents"].as_array().unwrap(/* t */).len(), 1);
    assert_eq!(list_json["documents"][0]["id"], doc_id.to_string());
    assert_eq!(list_json["documents"][0]["original_present"], true);

    let detail = client
        .read(&format!("/api/v1/cells/docs/documents/{doc_id}"))
        .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.body);
    let detail_json = detail.json();
    assert_eq!(detail_json["passages"].as_array().unwrap(/* t */).len(), 2);
    assert_eq!(detail_json["passages"][0]["id"], p1_id.to_string());
    assert_eq!(detail_json["original_shared"], false);

    // Original returns exact bytes with Content-Type, nosniff, and sandbox CSP.
    let orig = client
        .read(&format!("/api/v1/cells/docs/documents/{doc_id}/original"))
        .await;
    assert_eq!(orig.status, StatusCode::OK);
    assert_eq!(orig.header("content-type"), Some("text/html"));
    assert_eq!(orig.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(
        orig.header("content-security-policy"),
        Some("sandbox"),
        "saved HTML must be served under strict sandbox CSP"
    );
    assert_eq!(orig.body.as_bytes(), html);

    // Unknown cell and other memory cell both return 404 no such cell.
    for path in [
        "/api/v1/cells/nope/documents",
        "/api/v1/cells/other_mem/documents",
        "/api/v1/cells/other_mem/overview",
    ] {
        let missing = client.read(path).await;
        assert_eq!(
            missing.status,
            StatusCode::NOT_FOUND,
            "{path}: {}",
            missing.body
        );
        assert_eq!(missing.error(), shape("NOT_FOUND", "no such cell"));
    }

    // Memory cell on documents endpoint returns 400 (not a documents cell).
    let wrong_kind = client.read("/api/v1/cells/default/documents").await;
    assert_eq!(
        wrong_kind.status,
        StatusCode::BAD_REQUEST,
        "{}",
        wrong_kind.body
    );

    // Missing original blob on disk answers 404 "original not on this device".
    let bp = engramma_core::blobs::blob_path(root, &blob_hash);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&bp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::remove_file(&bp).unwrap(/* t */);
    let gone = client
        .read(&format!("/api/v1/cells/docs/documents/{doc_id}/original"))
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND, "{}", gone.body);
    assert_eq!(
        gone.error(),
        shape("NOT_FOUND", "original not on this device")
    );
}

#[tokio::test]
async fn search_merges_memory_and_documents_cells_with_citations_in_multiple_languages() {
    let server = Server::fresh();
    let root = &server.state.root;
    put(
        &server,
        &note("Claudio reviewed the Orion tariff plan.", &["orion"]),
    );
    let docs = create_docs_cell_in(root, "docs");
    let (doc_id, p1_id, p2_id, _) = seed_html_document(
        root,
        &docs,
        "Orion Handbook.html",
        b"<html><body><p>Orion</p></body></html>",
        "Orion renewable energy tariff schedule for Claudio.",
        "La résiliation anticipée du contrat exige trente jours de préavis.",
    );

    let client = Client::enter(server.clone()).await;

    let exact = client
        .read(&format!("{API}/search?q=renewable"))
        .await
        .json();
    let direct = exact["hits"].as_array().unwrap(/* t */);
    assert_eq!(direct.len(), 1, "{exact}");
    assert_eq!(direct[0]["note"]["id"], p1_id.to_string());

    // English query matches BOTH the memory note (`default`) and the passage (`docs`).
    let en_res = client.read(&format!("{API}/search?q=Orion%20tariff")).await;
    assert_eq!(en_res.status, StatusCode::OK, "{}", en_res.body);
    let en_hits = en_res.json()["hits"].as_array().unwrap(/* t */).clone();
    assert!(
        en_hits
            .iter()
            .any(|h| h["kind"] == "note" && h["cell"] == "default")
    );
    let p_hit = en_hits
        .iter()
        .find(|h| h["kind"] == "passage" && h["cell"] == "docs")
        .expect(/* t */ "passage hit from docs cell");
    assert_eq!(p_hit["note"]["id"], p1_id.to_string());
    assert_eq!(p_hit["cite"]["document"], "Orion Handbook.html");
    assert_eq!(p_hit["cite"]["document_id"], doc_id.to_string());
    assert_eq!(p_hit["cite"]["page"], 1);
    assert_eq!(p_hit["cite"]["section"], "Overview");
    assert_eq!(p_hit["citation"], "Orion Handbook.html, p. 1 — Overview");

    // French query ranks the French passage in `docs` first via `/api/v1/cells/default/search`.
    let fr_res = client
        .read(&format!("{API}/search?q=r%C3%A9siliation%20pr%C3%A9avis"))
        .await;
    assert_eq!(fr_res.status, StatusCode::OK, "{}", fr_res.body);
    let fr_hits = fr_res.json()["hits"].as_array().unwrap(/* t */).clone();
    assert!(!fr_hits.is_empty(), "{fr_hits:?}");
    assert_eq!(fr_hits[0]["kind"], "passage");
    assert_eq!(fr_hits[0]["cell"], "docs");
    assert_eq!(fr_hits[0]["note"]["id"], p2_id.to_string());
    assert_eq!(fr_hits[0]["citation"], "Orion Handbook.html, p. 2 — Clause");
}

#[tokio::test]
async fn document_upload_enforces_guards_filename_and_size_limit() {
    let server = Server::fresh();
    let client = Client::enter(server.clone()).await;

    // 1. Disallowed Content-Type (`text/plain`) is refused with 403.
    let bad_ct = client
        .send_body(
            Method::POST,
            "/api/v1/cells/docs/documents",
            &[
                ("origin", format!("http://127.0.0.1:{PORT}")),
                ("x-engramma-csrf", client.csrf.clone()),
                ("content-type", "text/plain".to_string()),
            ],
            "hello",
        )
        .await;
    assert_eq!(bad_ct.status, StatusCode::FORBIDDEN, "{}", bad_ct.body);

    // 2. Octet-stream without X-Engramma-Filename is 400.
    let no_name = client
        .send_body(
            Method::POST,
            "/api/v1/cells/docs/documents",
            &[
                ("origin", format!("http://127.0.0.1:{PORT}")),
                ("x-engramma-csrf", client.csrf.clone()),
                ("content-type", "application/octet-stream".to_string()),
            ],
            "hello",
        )
        .await;
    assert_eq!(no_name.status, StatusCode::BAD_REQUEST, "{}", no_name.body);

    // 3. Content-Length over 200 MiB is refused immediately with 413.
    let over = engramma_docs::DEFAULT_MAX_FILE_BYTES + 1;
    let too_big = client
        .send_body(
            Method::POST,
            "/api/v1/cells/docs/documents",
            &[
                ("origin", format!("http://127.0.0.1:{PORT}")),
                ("x-engramma-csrf", client.csrf.clone()),
                ("content-type", "application/octet-stream".to_string()),
                ("x-engramma-filename", "huge.pdf".to_string()),
                ("content-length", over.to_string()),
            ],
            "",
        )
        .await;
    assert_eq!(
        too_big.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{}",
        too_big.body
    );
    assert_eq!(too_big.json()["error"]["code"], "PAYLOAD_TOO_LARGE");

    // 4. Non-existent cell name other than `docs` is 404.
    let unknown = client
        .send_body(
            Method::POST,
            "/api/v1/cells/nope/documents",
            &[
                ("origin", format!("http://127.0.0.1:{PORT}")),
                ("x-engramma-csrf", client.csrf.clone()),
                ("content-type", "application/octet-stream".to_string()),
                ("x-engramma-filename", "doc.html".to_string()),
            ],
            "<p>hi</p>",
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.body);
    assert_eq!(unknown.error(), shape("NOT_FOUND", "no such cell"));
}

#[tokio::test]
async fn scheduled_documents_cell_gets_embedded_in_background() {
    let (fake, _calls) = FakeServeEmbedder::new("fake@1");
    let (loader, loads) = counting_loader(fake);
    let server = Server::with_embedder(loader);
    let docs = create_docs_cell_in(&server.state.root, "docs");
    let (_doc_id, p1_id, p2_id, _) = seed_html_document(
        &server.state.root,
        &docs,
        "Orion Guide.html",
        b"<html><body><p>Orion</p></body></html>",
        "Orion guidance for Claudio.",
        "Guide Orion pour Gaia.",
    );
    assert_eq!(docs.models().unwrap(/* t */).len(), 0);
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 0);

    server
        .state
        .embed
        .schedule_cell("docs".into(), docs.clone());
    wait_until("documents cell embedded", || {
        vector_count(&docs, "fake@1") == 3 && server.state.embed.is_idle()
    })
    .await;

    assert!(stored_note_hash(&docs, "fake@1", &p1_id).is_some());
    assert!(stored_note_hash(&docs, "fake@1", &p2_id).is_some());
    assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);
}

fn assert_bbox_at_most_4_decimals(bbox: &serde_json::Value) {
    let arr = bbox.as_array().expect(/* t */ "bbox array");
    assert_eq!(arr.len(), 4, "bbox must have 4 coordinates: {bbox}");
    for item in arr {
        let s = serde_json::to_string(item).expect(/* t */ "serialize coord");
        if let Some((_, frac)) = s.split_once('.') {
            assert!(
                frac.len() <= 4,
                "bbox coordinate has more than 4 decimal digits: {s} in {bbox}"
            );
        }
    }
}

#[tokio::test]
async fn api_bbox_coordinates_have_at_most_four_decimal_places() {
    let server = Server::fresh();
    let root = &server.state.root;
    let docs = create_docs_cell_in(root, "docs");

    // Seed a passage whose stored x-anchor contains noisy f32->f64 floats.
    let blob_src = root.join("noisy.pdf");
    std::fs::write(&blob_src, b"%PDF-1.4\nsynthetic").unwrap(/* t */);
    let blob = engramma_core::blobs::put_blob(root, &blob_src).unwrap(/* t */);
    let now = engramma_core::format::At(
        time::OffsetDateTime::from_unix_timestamp(1_810_000_000).unwrap(/* t */),
    );
    let doc_id = engramma_core::id::new_ulid().unwrap(/* t */);
    let p_id = engramma_core::id::new_ulid().unwrap(/* t */);
    let doc = Note {
        id: doc_id,
        note_type: NoteType::Document,
        title: Some("Noisy Coords.pdf".into()),
        body: "Pages: 1\n".into(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: "file:noisy.pdf".into(),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![(
            "x-blob".into(),
            engramma_core::format::yaml::YamlValue::Map(vec![
                (
                    "hash".into(),
                    engramma_core::format::yaml::YamlValue::Str(blob.hash),
                ),
                (
                    "mime".into(),
                    engramma_core::format::yaml::YamlValue::Str("application/pdf".into()),
                ),
                (
                    "size".into(),
                    engramma_core::format::yaml::YamlValue::Int(blob.size as i64),
                ),
                (
                    "pages".into(),
                    engramma_core::format::yaml::YamlValue::Int(1),
                ),
            ]),
        )],
    };
    let passage = Note {
        id: p_id,
        note_type: NoteType::Passage,
        title: None,
        body: "Precision telemetry clause for Claudio.\n\n## Relations\n- part_of:: [[Noisy Coords.pdf]]\n"
            .into(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::En),
        source: "file:noisy.pdf".into(),
        confidence: Confidence::External,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![
            (
                "x-document".into(),
                engramma_core::format::yaml::YamlValue::Str(doc_id.to_string()),
            ),
            (
                "x-anchor".into(),
                engramma_core::format::yaml::YamlValue::Map(vec![
                    ("page".into(), engramma_core::format::yaml::YamlValue::Int(1)),
                    (
                        "bbox".into(),
                        engramma_core::format::yaml::YamlValue::Seq(vec![
                            engramma_core::format::yaml::YamlValue::Float(f64::from(0.1185_f32)),
                            engramma_core::format::yaml::YamlValue::Float(f64::from(0.3894_f32)),
                            engramma_core::format::yaml::YamlValue::Float(f64::from(0.4886_f32)),
                            engramma_core::format::yaml::YamlValue::Float(f64::from(0.6427_f32)),
                        ]),
                    ),
                    (
                        "locator".into(),
                        engramma_core::format::yaml::YamlValue::Null,
                    ),
                    ("order".into(), engramma_core::format::yaml::YamlValue::Int(0)),
                ]),
            ),
            (
                "x-section".into(),
                engramma_core::format::yaml::YamlValue::Str("Telemetry".into()),
            ),
        ],
    };
    docs.put_notes(&[doc, passage], "user@app").unwrap(/* t */);

    let client = Client::enter(server.clone()).await;

    let detail = client
        .read(&format!("/api/v1/cells/docs/documents/{doc_id}"))
        .await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.body);
    let doc_bbox = &detail.json()["passages"][0]["anchor"]["primary"]["bbox"];
    assert_bbox_at_most_4_decimals(doc_bbox);
    assert_eq!(
        serde_json::to_string(doc_bbox).unwrap(/* t */),
        "[0.1185,0.3894,0.4886,0.6427]"
    );

    let search = client
        .read(&format!("{API}/search?q=Precision%20telemetry"))
        .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.body);
    let hits = search.json()["hits"].as_array().unwrap(/* t */).clone();
    let hit = hits
        .iter()
        .find(|h| h["kind"] == "passage")
        .expect(/* t */ "passage hit");
    assert_bbox_at_most_4_decimals(&hit["cite"]["bbox"]);
    assert_eq!(
        serde_json::to_string(&hit["cite"]["bbox"]).unwrap(/* t */),
        "[0.1185,0.3894,0.4886,0.6427]"
    );
}

#[tokio::test]
async fn passage_correct_and_document_rename_enforce_guards_preserve_anchor_and_restore() {
    let server = Server::fresh();
    let docs = create_docs_cell_in(&server.state.root, "docs");
    let (doc_id, p1_id, _p2_id, _hash) = seed_html_document(
        &server.state.root,
        &docs,
        "Orion Original Title",
        b"<html><body><p>Signed in 2016 by Claudio.</p></body></html>",
        "Signed in 2016 by Claudio.",
        "Signe en 2016 par Gaia.",
    );
    // Add a second document so we can verify cross-document passage rejection (404).
    let (other_doc_id, _, _, _) = seed_html_document(
        &server.state.root,
        &docs,
        "Other Doc",
        b"<html><body><p>Other</p></body></html>",
        "Other passage.",
        "Autre passage.",
    );

    let client = Client::enter(server.clone()).await;
    let put_path = format!("/api/v1/cells/docs/documents/{doc_id}/passages/{p1_id}");
    let patch_path = format!("/api/v1/cells/docs/documents/{doc_id}");

    // 1. Guards: missing CSRF -> 403, missing Origin -> 403, no cookie -> 401 on BOTH PUT and PATCH.
    let no_csrf: Vec<(&str, String)> = client
        .write_headers()
        .into_iter()
        .filter(|(k, _)| *k != "x-engramma-csrf")
        .collect();
    let put_no_csrf = client
        .send_body(
            Method::PUT,
            &put_path,
            &no_csrf,
            r#"{"body":"Signed in 2018 by Claudio."}"#,
        )
        .await;
    assert_eq!(
        put_no_csrf.status,
        StatusCode::FORBIDDEN,
        "{}",
        put_no_csrf.body
    );
    let patch_no_csrf = client
        .send_body(
            Method::PATCH,
            &patch_path,
            &no_csrf,
            r#"{"title":"Orion Renamed"}"#,
        )
        .await;
    assert_eq!(
        patch_no_csrf.status,
        StatusCode::FORBIDDEN,
        "{}",
        patch_no_csrf.body
    );

    let put_stranger = server
        .send_body(Method::PUT, &put_path, &[], r#"{"body":"x"}"#)
        .await;
    assert_eq!(put_stranger.status, StatusCode::UNAUTHORIZED);
    let patch_stranger = server
        .send_body(Method::PATCH, &patch_path, &[], r#"{"title":"x"}"#)
        .await;
    assert_eq!(patch_stranger.status, StatusCode::UNAUTHORIZED);

    // 2. Passage belonging to a different document is 404.
    let wrong_parent = client
        .send_body(
            Method::PUT,
            &format!("/api/v1/cells/docs/documents/{other_doc_id}/passages/{p1_id}"),
            &client.write_headers(),
            r#"{"body":"Signed in 2018 by Claudio."}"#,
        )
        .await;
    assert_eq!(
        wrong_parent.status,
        StatusCode::NOT_FOUND,
        "{}",
        wrong_parent.body
    );

    // 3. Empty body is 400.
    let empty_put = client
        .send_body(
            Method::PUT,
            &put_path,
            &client.write_headers(),
            r#"{"body":"   "}"#,
        )
        .await;
    assert_eq!(
        empty_put.status,
        StatusCode::BAD_REQUEST,
        "{}",
        empty_put.body
    );

    // 4. Unchanged body returns unchanged: true without writing history.
    let same_put = client
        .send_body(
            Method::PUT,
            &put_path,
            &client.write_headers(),
            r#"{"body":"Signed in 2016 by Claudio."}"#,
        )
        .await;
    assert_eq!(same_put.status, StatusCode::OK, "{}", same_put.body);
    assert_eq!(same_put.json()["unchanged"], true);
    assert_eq!(same_put.json()["passage"]["corrected"], false);
    assert_eq!(same_put.json()["passage"]["has_history"], false);

    // 5. Real correction: returns updated passage & note, sets corrected=true, preserves anchor.
    let fixed = client
        .send_body(
            Method::PUT,
            &put_path,
            &client.write_headers(),
            r#"{"body":"Signed in 2018 by Claudio."}"#,
        )
        .await;
    assert_eq!(fixed.status, StatusCode::OK, "{}", fixed.body);
    let fixed_json = fixed.json();
    assert_eq!(fixed_json["unchanged"], false);
    assert_eq!(fixed_json["passage"]["id"], p1_id.to_string());
    assert_eq!(fixed_json["passage"]["text"], "Signed in 2018 by Claudio.");
    assert_eq!(fixed_json["passage"]["corrected"], true);
    assert_eq!(fixed_json["passage"]["has_history"], true);
    assert_eq!(fixed_json["note"]["id"], p1_id.to_string());

    // Search finds 2018 (with corrected: true) and no longer finds 2016 for p1.
    let s2018 = client.read(&format!("{API}/search?q=2018")).await;
    assert_eq!(s2018.status, StatusCode::OK, "{}", s2018.body);
    let hits_2018 = s2018.json()["hits"].as_array().unwrap(/* t */).clone();
    let hit = hits_2018
        .iter()
        .find(|h| h["note"]["id"] == p1_id.to_string())
        .expect(/* t */ "corrected passage hit");
    assert_eq!(hit["corrected"], true);

    // 6. Restore version 1 through the existing `/notes/{id}/restore` endpoint on `docs`.
    let restored = client
        .send_body(
            Method::POST,
            &format!("/api/v1/cells/docs/notes/{p1_id}/restore"),
            &client.write_headers(),
            r#"{"version":1}"#,
        )
        .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.body);
    let detail_after = client
        .read(&format!("/api/v1/cells/docs/documents/{doc_id}"))
        .await
        .json();
    let p1_after = detail_after["passages"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|p| p["id"] == p1_id.to_string())
        .expect(/* t */ "p1");
    assert_eq!(p1_after["text"], "Signed in 2016 by Claudio.");
    assert_eq!(p1_after["corrected"], false);
    assert_eq!(p1_after["has_history"], true);

    // 7. PATCH document title: empty -> 400, same -> unchanged, new -> updates title & search citations.
    let empty_patch = client
        .send_body(
            Method::PATCH,
            &patch_path,
            &client.write_headers(),
            r#"{"title":"  "}"#,
        )
        .await;
    assert_eq!(
        empty_patch.status,
        StatusCode::BAD_REQUEST,
        "{}",
        empty_patch.body
    );

    let same_patch = client
        .send_body(
            Method::PATCH,
            &patch_path,
            &client.write_headers(),
            r#"{"title":"Orion Original Title"}"#,
        )
        .await;
    assert_eq!(same_patch.status, StatusCode::OK, "{}", same_patch.body);
    assert_eq!(same_patch.json()["unchanged"], true);

    let renamed = client
        .send_body(
            Method::PATCH,
            &patch_path,
            &client.write_headers(),
            r#"{"title":"Orion Revised Charter"}"#,
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    let ren_json = renamed.json();
    assert_eq!(ren_json["unchanged"], false);
    assert_eq!(ren_json["document"]["title"], "Orion Revised Charter");
    assert_eq!(ren_json["note"]["title"], "Orion Revised Charter");

    let s_after_rename = client.read(&format!("{API}/search?q=Claudio")).await.json();
    let hit_ren = s_after_rename["hits"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|h| h["note"]["id"] == p1_id.to_string())
        .expect(/* t */ "passage hit after rename");
    assert_eq!(hit_ren["cite"]["document"], "Orion Revised Charter");
    assert!(
        hit_ren["citation"]
            .as_str()
            .unwrap(/* t */)
            .starts_with("Orion Revised Charter")
    );
}

#[tokio::test]
async fn app_note_requires_person_and_preserves_authorship() {
    let client = Client::enter(Server::fresh()).await;
    let path = format!("{API}/notes");
    let headers = client.write_headers();
    let body = r#"{"title":"Project","body":"A new note"}"#;
    assert_ne!(
        client
            .send_body(Method::POST, &path, &[], body)
            .await
            .status,
        StatusCode::OK
    );
    for invalid in [r#"{"body":" "}"#, r#"{"body":"hi","source":"other"}"#] {
        assert_eq!(
            client
                .send_body(Method::POST, &path, &headers, invalid)
                .await
                .status,
            StatusCode::BAD_REQUEST
        );
    }
    let answer = client.send_body(Method::POST, &path, &headers, body).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let json: serde_json::Value = serde_json::from_str(&answer.body).unwrap();
    let target = format!("{path}/{}", json["id"].as_str().unwrap());
    let saved = client.send(Method::GET, &target, &headers).await;
    let json: serde_json::Value = serde_json::from_str(&saved.body).unwrap();
    assert_eq!(json["note"]["source"], "user@app");
    assert_eq!(json["note"]["body"], "A new note");
}

#[tokio::test]
async fn app_search_never_falls_back_to_unindexed_text() {
    for case in ["matching", "mismatch", "unavailable"] {
        let (index, _) = FakeServeEmbedder::new("index@1");
        let (query, calls) = match case {
            "matching" => FakeServeEmbedder::new("index@1"),
            "mismatch" => FakeServeEmbedder::new("other@1"),
            _ => FakeServeEmbedder::failing("index@1"),
        };
        let (loader, _) = counting_loader(query);
        let server = Server::with_embedder(loader);
        let id = put(&server, &note("veterinario", &[]));
        server.cell().add_model("index@1", 8).unwrap(/* t */);
        server.cell().embed_pending(index.as_ref(), 32).unwrap(/* t */);
        let client = Client::enter(server.clone()).await;
        let pending = put(&server, &note("parcheggio in attesa", &[]));
        let status = client.read("/api/v1/indexing").await.json();
        assert_eq!(status["cells"][0]["missing"], 1, "{status}");
        if case != "matching" {
            let failed = client.read(&format!("{API}/search?q=veterinario")).await;
            assert_eq!(failed.status, StatusCode::BAD_REQUEST);
            continue;
        }
        let found = client
            .read(&format!("{API}/search?q=animaldoctor"))
            .await
            .json();
        {
            assert_eq!(found["hits"][0]["note"]["id"], id.to_string(), "{found}");
            assert!(
                found["hits"][0]["signals"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s == "vector")
            );
        }
        let literal = client
            .read(&format!("{API}/search?q=veterinario"))
            .await
            .json();
        let partial = client
            .read(&format!("{API}/search?q=parcheggio"))
            .await
            .json();
        assert!(
            partial["hits"].as_array().unwrap(/* t */).iter().all(|h|h["note"]["id"]!=pending.to_string())
        );
        assert_eq!(literal["hits"][0]["signals"][0], "text");
        assert_eq!(
            literal["hits"][0]["note"]["id"],
            id.to_string(),
            "{case}: {literal}"
        );
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::SeqCst) > 0,
            case != "mismatch"
        );
    }
}

#[tokio::test]
async fn incomplete_document_is_one_excluded_source_across_all_branches() {
    let (model, _) = FakeServeEmbedder::new("index@1");
    let (loader, _) = counting_loader(model.clone());
    let server = Server::with_embedder(loader);
    server.cell().add_model("index@1",8).unwrap(/* t */);
    let docs = create_docs_cell_in(&server.state.root, "contratti");
    seed_html_document(
        &server.state.root,
        &docs,
        "Garage.html",
        b"<html>Garage</html>",
        "Garage parking",
        "Garage receipts",
    );
    let client = Client::enter(server.clone()).await;
    for step in 0..3 {
        if step == 1 {
            docs.add_model("index@1",8).unwrap(/* t */);
            docs.embed_pending(model.as_ref(),2).unwrap(/* t */);
        } else if step == 2 {
            docs.embed_pending(model.as_ref(),10).unwrap(/* t */);
        }
        let status = client.read("/api/v1/indexing").await.json();
        let row = &status["cells"][1];
        assert_eq!(row["total"], 1, "{status}");
        assert_eq!(row["missing"], if step < 2 { 1 } else { 0 }, "{status}");
        let result = client.read(&format!("{API}/search?q=garage")).await.json();
        assert_eq!(
            result["hits"].as_array().unwrap(/* t */).is_empty(),
            step < 2,
            "{result}"
        );
    }
}

// ---------------------------------------------------------------------------
// the whole memory in one file, out and in
// ---------------------------------------------------------------------------

/// The memory leaves a server and arrives in another, through the routes:
/// the download is handed over once, the look touches nothing, and the word
/// of the person puts it in the cell the server already has open.
#[tokio::test]
async fn a_memory_goes_from_one_server_to_another() {
    let old = Client::enter(Server::fresh()).await;
    let written = old
        .send_body(
            Method::POST,
            "/api/v1/cells/default/notes",
            &old.write_headers(),
            r#"{"body":"La caldaia si controlla a ottobre"}"#,
        )
        .await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.body);

    let made = old
        .send_body(
            Method::POST,
            "/api/v1/transfer/export",
            &old.write_headers(),
            "{}",
        )
        .await;
    assert_eq!(made.status, StatusCode::OK, "{}", made.body);
    assert_eq!(made.json()["cells"][0]["count"], 1);
    let request = old.server.request(
        Method::GET,
        "/api/v1/transfer/file",
        &[("cookie", old.cookie.clone())],
    );
    let response = old.server.router.clone().oneshot(request).await.unwrap(/* t */);
    assert_eq!(response.status(), StatusCode::OK);
    let named = response.headers()["content-disposition"].to_str().unwrap(/* t */);
    assert!(
        named.starts_with("attachment; filename=\"engramma-"),
        "{named}"
    );
    let file = to_bytes(response.into_body(), usize::MAX).await.unwrap(/* t */);
    assert_eq!(made.json()["bytes"], file.len());
    let gone = old.read("/api/v1/transfer/file").await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND, "once, and it is gone");

    let new = Client::enter(Server::fresh()).await;
    let mut headers = new.write_headers();
    headers.retain(|(name, _)| *name != "content-type");
    headers.push(("content-type", "application/octet-stream".into()));
    headers.push(("cookie", new.cookie.clone()));
    let upload = |bytes: axum::body::Bytes| {
        let mut request = new
            .server
            .request(Method::POST, "/api/v1/transfer/import", &headers);
        *request.body_mut() = Body::from(bytes);
        new.server.call(request)
    };
    let refused = upload(axum::body::Bytes::from_static(b"hello")).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.body);
    let looked = upload(file.clone()).await;
    assert_eq!(looked.status, StatusCode::OK, "{}", looked.body);
    assert_eq!(looked.json()["ready"], true);
    assert_eq!(looked.json()["device"], LABEL);
    assert!(new.server.cell().untouched().unwrap(/* t */));

    let apply = || async {
        new.send_body(
            Method::POST,
            "/api/v1/transfer/apply",
            &new.write_headers(),
            "{}",
        )
        .await
    };
    let applied = apply().await;
    assert_eq!(applied.status, StatusCode::OK, "{}", applied.body);
    let found = new.read("/api/v1/cells/default/search?q=caldaia").await;
    assert!(found.body.contains("ottobre"), "{}", found.body);
    assert_eq!(apply().await.status, StatusCode::NOT_FOUND, "nothing waits");

    // a memory somebody lives in is never written over
    let busy = Client::enter(Server::fresh()).await;
    busy.send_body(
        Method::POST,
        "/api/v1/cells/default/notes",
        &busy.write_headers(),
        r#"{"body":"Un'altra vita"}"#,
    )
    .await;
    let before = busy.server.cell().state_digest().unwrap(/* t */);
    let mut headers = busy.write_headers();
    headers.retain(|(name, _)| *name != "content-type");
    headers.push(("content-type", "application/octet-stream".into()));
    headers.push(("cookie", busy.cookie.clone()));
    let mut request = busy
        .server
        .request(Method::POST, "/api/v1/transfer/import", &headers);
    *request.body_mut() = Body::from(file);
    let looked = busy.server.call(request).await;
    assert_eq!(looked.json()["ready"], false, "{}", looked.body);
    assert_eq!(looked.json()["cells"][0]["place"], "taken");
    assert_eq!(busy.server.cell().state_digest().unwrap(/* t */), before);
}
