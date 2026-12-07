// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the session of the person, through the real Router in process
//! (`tower::ServiceExt::oneshot`): nothing is bound, the `Host`, the
//! `Origin` and the cookie carry the port the state names, and no cell is
//! opened.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::Value;
use tower::ServiceExt;

use super::session::Sessions;
use super::{State, loopback_only, router};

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
    "default-src 'none'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

/// The decision on a proposal: a write the router does not know yet — the
/// route arrives with task 4 — so what a complete write meets today is the
/// router's own 404.
const DECISION: &str = "/api/v1/cells/default/proposals/01AAAAAAAAAAAAAAAAAAAAAAAA/decision";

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

/// A fresh server: nothing is bound. Its state stays at hand, to mint
/// entry tokens as `engramma app` does.
#[derive(Clone)]
struct Server {
    router: Router,
    state: Arc<State>,
}

impl Server {
    fn fresh() -> Self {
        let state = Arc::new(State {
            sessions: Sessions::new(),
            port: PORT,
            label: LABEL.to_string(),
            mint_secret: MINT.to_string(),
            base: BASE.to_string(),
        });
        Self {
            router: router(state.clone()),
            state,
        }
    }

    /// A fresh entry token.
    fn token(&self) -> String {
        self.state.sessions.issue_entry()
    }

    /// A request as the browser sends it to our own host — unless the
    /// headers name another one.
    fn request(&self, method: Method, target: &str, headers: &[(&str, String)]) -> Request<Body> {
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
        builder.body(Body::empty()).unwrap(/* t */)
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
        let mut all = vec![("cookie", self.cookie.clone())];
        all.extend(headers.iter().cloned());
        self.server.send(method, target, &all).await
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
async fn a_complete_write_reaches_the_router() {
    let client = Client::enter(Server::fresh()).await;
    // the guard steps aside, and the answer is the router's own: 404 until
    // the route exists — never 401, never 403
    let answer = client
        .send(Method::POST, DECISION, &client.write_headers())
        .await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.body);
    assert_eq!(answer.error(), shape("NOT_FOUND", "no such route"));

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
        let answer = client.send(Method::POST, DECISION, &headers).await;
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
        let answer = client.send(Method::POST, DECISION, &headers).await;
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
    let not_found = client.server.send(Method::GET, "/no-such-route", &[]).await;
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
    assert_eq!(plain.status, StatusCode::NOT_FOUND, "{}", plain.body);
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
    assert_eq!(plain.status, StatusCode::NOT_FOUND, "{}", plain.body);
    assert_eq!(plain.header("content-type"), Some("application/json"));
    assert_eq!(plain.error(), shape("NOT_FOUND", "no such route"));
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
            "sections": ["memory", "grants", "devices", "updates", "settings"],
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
