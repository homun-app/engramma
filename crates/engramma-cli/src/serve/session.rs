// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the session of the person on `engramma serve` — the security
//! model of the review page (`review.rs`), transposed to a JSON API. A
//! single-use entry token is exchanged once for an HttpOnly cookie whose
//! NAME carries the port; every secret goes through `same_secret`; every
//! write wants the request's own `Origin`, the CSRF token of its session
//! and a JSON body. `Person`, the extractor every handler of the person
//! takes, hands the handler the session it verified, and refuses with 401
//! or 403 before any handler runs. One person and a few sessions: two
//! sets under a mutex are the whole store — and a poisoned one fails
//! closed.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, Method};

use crate::review::{csrf_of, random_hex, same_secret};

use super::State;
use super::error::ApiError;

/// The actor the person's own acts are signed with: the person's hand, in
/// the app — the decision, the restore, the single revert, the policy. Not
/// the four acts of the grants (the device signs them), not the bulk revert
/// (`user@bulk-revert`).
pub const APP_ACTOR: &str = "user@app";

/// The name of the form every CSRF token of the API is made for.
const CSRF_FORM: &str = "api";

/// The header every write repeats its CSRF token in.
const CSRF_HEADER: HeaderName = HeaderName::from_static("x-engramma-csrf");

/// What a 401 says: the way in is the address `engramma app` prints.
const HOW_TO_ENTER: &str = "open the address that engramma app prints";

/// v0.7.1-a: the cookie's NAME carries the port, as the review page's does:
/// two servers open together (or a leftover cookie) never exchange a
/// session.
pub fn cookie_name(port: u16) -> String {
    format!("engramma_app_{port}")
}

/// A header as text, if it is there and it is text.
pub(super) fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// The value of our cookie in a `Cookie` header, if it is there.
pub fn cookie_value(headers: &HeaderMap, port: u16) -> Option<&str> {
    let name = format!("{}=", cookie_name(port));
    text(headers, "cookie")?
        .split(';')
        .filter_map(|cookie| cookie.trim().strip_prefix(&name))
        .next()
}

/// Whether a `Host` is our own: the loopback, on our port — exactly.
pub fn host_is_local(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}")
        || host == format!("localhost:{port}")
        || host == format!("[::1]:{port}")
}

/// Whether an `Origin` is the one of a `Host`: `http://` and that very
/// host — exactly. "Same origin" is just that; whether the Host is ours is
/// [`host_is_local`]'s to say, and the extractor asks both, so that it
/// trusts no fence to have asked before it.
pub fn origin_is_own(origin: &str, host: &str) -> bool {
    origin == format!("http://{host}")
}

/// The sessions of one server: the entry tokens not yet used, and the
/// sessions alive.
#[derive(Default)]
pub struct Sessions {
    /// The tokens `engramma app` printed, each waiting for its one use.
    entry: Mutex<HashSet<String>>,
    /// The secrets behind the cookies.
    live: Mutex<HashSet<String>>,
}

impl Sessions {
    /// A server with nobody in.
    pub fn new() -> Self {
        Self::default()
    }

    /// Mint the token of an entry URL: 256 random bits, good once.
    ///
    /// # Panics
    ///
    /// When the random source of the system does not answer, or when the
    /// set of the entry tokens is poisoned (a thread died holding it). Both
    /// are impossible here — nothing under the lock can panic — and a token
    /// nobody could ever use must not be printed as if it worked: the
    /// process says so, instead of handing out a token it never kept.
    pub fn issue_entry(&self) -> String {
        let token = random_hex().expect("the random source of the system answers");
        self.entry
            .lock()
            .expect("a thread died holding the entry tokens")
            .insert(token.clone());
        token
    }

    /// Use an entry token: it leaves the waiting set for good, and a FRESH
    /// session secret comes back — never the token. `None` for a token
    /// unknown or already used, and nothing is consumed.
    ///
    /// On poison, nothing opens. A poisoned set of entry tokens is seen
    /// first: the token is not spent. A poisoned set of live sessions is
    /// seen after the spending: the token is gone, and nobody comes in.
    ///
    /// # Panics
    ///
    /// When the random source of the system does not answer — before any
    /// lock is taken, so the token is not spent either.
    pub fn enter(&self, token: &str) -> Option<String> {
        // minted first: should the random source fail, the token stays
        let secret = random_hex().expect("the random source of the system answers");
        {
            let mut entry = self.entry.lock().ok()?;
            let known = entry
                .iter()
                .find(|waiting| same_secret(waiting, token))
                .cloned()?;
            entry.remove(&known);
        }
        self.live.lock().ok()?.insert(secret.clone());
        Some(secret)
    }

    /// Whether a cookie value is a live session. On poison it says `false`:
    /// a set nobody can read is a set with nobody in.
    pub fn is_live(&self, session: &str) -> bool {
        self.live
            .lock()
            .is_ok_and(|live| live.iter().any(|s| same_secret(s, session)))
    }

    /// The CSRF token of a session: what every write of it repeats.
    pub fn csrf(&self, session: &str) -> String {
        csrf_of(session, CSRF_FORM)
    }
}

/// The 401 of a request without a live session: the way in is said.
pub fn no_session() -> ApiError {
    ApiError::unauthorized(format!("No session: {HOW_TO_ENTER}"))
}

/// The 401 of an entry token unknown or already used: the way back in is said.
pub fn unknown_token() -> ApiError {
    ApiError::unauthorized("Unknown or used token: run engramma app again")
}

/// Whether a method writes: anything but the safe `GET`, `HEAD` and `OPTIONS`.
fn writes(method: &Method) -> bool {
    !matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS")
}

/// Whether the `Content-Type` is JSON: the essence alone counts (the
/// parameters do not), and the case does not.
fn is_json(content_type: Option<&str>) -> bool {
    content_type
        .and_then(|value| value.split(';').next())
        .is_some_and(|essence| essence.trim().eq_ignore_ascii_case("application/json"))
}

/// Whether the `Content-Type` is raw binary (`application/octet-stream`):
/// the essence alone counts, case-insensitively.
pub(super) fn is_octet_stream(content_type: Option<&str>) -> bool {
    content_type
        .and_then(|value| value.split(';').next())
        .is_some_and(|essence| {
            essence
                .trim()
                .eq_ignore_ascii_case("application/octet-stream")
        })
}

/// Verify session cookie and, for writes, the same-origin `Origin` + `Host`
/// and session CSRF token. Returns the live session secret.
fn verify_person_parts(parts: &Parts, state: &State) -> Result<String, ApiError> {
    // 1. the session cookie (the entry token itself is never a session)
    let Some(session) = cookie_value(&parts.headers, state.port)
        .filter(|cookie| state.sessions.is_live(cookie))
        .map(str::to_string)
    else {
        return Err(no_session());
    };
    // 2. only a read from here on needs nothing more
    if !writes(&parts.method) {
        return Ok(session);
    }
    // 3. every write: our own Host with its own origin, AND the
    //    session's CSRF token
    let headers = &parts.headers;
    let same_origin = text(headers, "origin")
        .zip(text(headers, "host"))
        .is_some_and(|(origin, host)| {
            host_is_local(host, state.port) && origin_is_own(origin, host)
        });
    if !same_origin {
        return Err(ApiError::forbidden("Missing or foreign Origin"));
    }
    let sent = text(headers, CSRF_HEADER.as_str())
        .is_some_and(|sent| same_secret(sent, &state.sessions.csrf(&session)));
    if !sent {
        return Err(ApiError::forbidden("Invalid CSRF token"));
    }
    Ok(session)
}

/// The person, in a handler: the session the extractor verified — the
/// secret behind the cookie — and nothing else. As an extractor it lets a
/// live session through, and a write only with the request's own `Origin`,
/// its CSRF token and a JSON body; so a handler that runs runs for the
/// person, and for nobody else.
pub struct Person {
    session: String,
}

impl Person {
    /// The live session this person came in with.
    pub fn session(&self) -> &str {
        &self.session
    }
}

impl FromRequestParts<Arc<State>> for Person {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<State>,
    ) -> Result<Self, Self::Rejection> {
        let session = verify_person_parts(parts, state)?;
        if writes(&parts.method) && !is_json(text(&parts.headers, "content-type")) {
            return Err(ApiError::forbidden("A write takes a JSON body"));
        }
        Ok(Self { session })
    }
}

/// The person, on a document upload (`POST /api/v1/cells/{cell}/documents`):
/// enforces the exact same session cookie, same-origin `Origin`, and
/// `X-Engramma-CSRF` guards as [`Person`], while accepting either
/// `application/json` (for URL ingestion) or `application/octet-stream` (for
/// raw file upload). Every other `Content-Type` is refused with 403.
pub struct PersonUpload;

impl FromRequestParts<Arc<State>> for PersonUpload {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<State>,
    ) -> Result<Self, Self::Rejection> {
        let _session = verify_person_parts(parts, state)?;
        if writes(&parts.method) {
            let ct = text(&parts.headers, "content-type");
            if !is_json(ct) && !is_octet_stream(ct) {
                return Err(ApiError::forbidden(
                    "A document upload takes application/json or application/octet-stream",
                ));
            }
        }
        Ok(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::test_dir;
    use super::*;
    use axum::body::to_bytes;
    use axum::http::StatusCode;
    use axum::http::header;
    use axum::http::request::Request;
    use axum::response::IntoResponse;

    const PORT: u16 = 8_123;

    fn is_hex_256(secret: &str) -> bool {
        secret.len() == 64 && secret.bytes().all(|b| b.is_ascii_hexdigit())
    }

    #[test]
    fn an_entry_token_opens_one_session_then_dies() {
        let sessions = Sessions::new();
        let token = sessions.issue_entry();
        assert!(is_hex_256(&token), "{token}");

        let secret = sessions.enter(&token).unwrap(/* t */);
        assert!(is_hex_256(&secret), "{secret}");
        assert_ne!(secret, token, "the cookie never carries the token");
        assert!(sessions.is_live(&secret));
        assert!(!sessions.is_live(&token), "the token is never a session");

        assert_eq!(sessions.enter(&token), None, "a token opens one session");
    }

    #[test]
    fn an_unknown_token_opens_nothing_and_consumes_nothing() {
        let sessions = Sessions::new();
        let token = sessions.issue_entry();
        let forged = "0".repeat(64);
        for unknown in ["", forged.as_str(), &token[..63], &token[1..]] {
            assert_eq!(sessions.enter(unknown), None, "{unknown:?}");
        }
        // the real one still opens its session
        let secret = sessions.enter(&token).unwrap(/* t */);
        assert!(sessions.is_live(&secret));
        assert_eq!(sessions.enter(&token), None);
    }

    #[test]
    #[should_panic(expected = "a thread died holding the entry tokens")]
    fn an_entry_token_is_never_minted_on_a_poisoned_lock() {
        let sessions = Sessions::new();
        // a thread dies while holding the set of the entry tokens
        let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _holding = sessions.entry.lock().unwrap(/* t */);
            panic!("a thread dies here, on purpose");
        }));
        assert!(died.is_err(), "the set is poisoned now");
        // a token nobody could ever use is not printed as if it worked
        sessions.issue_entry();
    }

    #[test]
    fn the_csrf_token_is_the_sessions_and_of_nobody_else() {
        let sessions = Sessions::new();
        let (a, b) = (sessions.issue_entry(), sessions.issue_entry());
        let (a, b) = (
            sessions.enter(&a).unwrap(/* t */),
            sessions.enter(&b).unwrap(/* t */),
        );
        assert_ne!(a, b, "two tokens, two sessions");
        assert_eq!(sessions.csrf(&a), csrf_of(&a, "api"));
        assert_eq!(sessions.csrf(&a).len(), 32);
        assert_ne!(sessions.csrf(&a), sessions.csrf(&b));
    }

    #[test]
    fn the_host_is_the_loopback_on_our_port_or_nothing() {
        for host in ["127.0.0.1:8123", "localhost:8123", "[::1]:8123"] {
            assert!(host_is_local(host, PORT), "{host}");
        }
        for host in [
            "evil.example",
            "evil.example:8123",
            "127.0.0.1",
            "localhost",
            "127.0.0.1:8124",
            "127.0.0.1:8123.",
            "LOCALHOST:8123",
        ] {
            assert!(!host_is_local(host, PORT), "{host}");
        }
    }

    #[test]
    fn the_origin_is_the_host_itself_over_http_or_nothing() {
        // each loopback name, with the origin of that very name
        for host in ["127.0.0.1:8123", "localhost:8123", "[::1]:8123"] {
            let origin = format!("http://{host}");
            assert!(origin_is_own(&origin, host), "{origin} for {host}");
        }
        for (origin, host) in [
            ("", "127.0.0.1:8123"),
            ("null", "127.0.0.1:8123"),
            // not a scheme at all
            ("127.0.0.1:8123", "127.0.0.1:8123"),
            // not http
            ("https://127.0.0.1:8123", "127.0.0.1:8123"),
            // another port
            ("http://127.0.0.1:8124", "127.0.0.1:8123"),
            // a missing port
            ("http://127.0.0.1", "127.0.0.1:8123"),
            ("http://127.0.0.1.evil.example:8123", "127.0.0.1:8123"),
            ("http://evil.example:8123", "127.0.0.1:8123"),
            // a path: an Origin never has one
            ("http://127.0.0.1:8123/", "127.0.0.1:8123"),
            // another loopback name than the Host
            ("http://localhost:8123", "127.0.0.1:8123"),
            ("http://127.0.0.1:8123", "localhost:8123"),
            ("http://[::1]:8123", "localhost:8123"),
        ] {
            assert!(!origin_is_own(origin, host), "{origin} for {host}");
        }
    }

    #[test]
    fn the_cookie_is_found_among_others_under_its_own_name() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            "theme=dark; engramma_app_8123=abc; other=1"
                .parse()
                .unwrap(/* t */),
        );
        assert_eq!(cookie_value(&headers, PORT), Some("abc"));
        assert_eq!(
            cookie_value(&headers, PORT + 1),
            None,
            "another port, another name"
        );
        assert_eq!(cookie_value(&HeaderMap::new(), PORT), None);
    }

    /// A complete write of a live session, on the given host — with the
    /// origin that matches it — through `Person` alone: no fence in front,
    /// to vouch for the Host.
    async fn write_through_person(
        state: &Arc<State>,
        host: &str,
        secret: &str,
    ) -> Result<Person, ApiError> {
        let mut parts = Request::builder()
            .method(Method::POST)
            .uri("/api/v1/session")
            .header(header::HOST, host)
            .header(header::ORIGIN, format!("http://{host}"))
            .header(header::COOKIE, format!("{}={secret}", cookie_name(PORT)))
            .header(CSRF_HEADER, state.sessions.csrf(secret))
            .header(header::CONTENT_TYPE, "application/json")
            .body(())
            .unwrap(/* t */)
            .into_parts()
            .0;
        Person::from_request_parts(&mut parts, state).await
    }

    #[tokio::test]
    async fn a_write_trusts_no_host_the_fence_has_not_vouched_for() {
        let dir = test_dir();
        let cell = engramma_core::Cell::create_unjudged(&dir.path().join("default.sqlite"), "default", "test")
                .unwrap(/* t */);
        let root = dir.path().to_path_buf();
        let embed = crate::serve::embed::BackgroundEmbed::new(root.clone(), cell.clone());
        let state = Arc::new(State {
            sessions: Sessions::new(),
            port: PORT,
            label: String::new(),
            mint_secret: String::new(),
            base: String::new(),
            cell,
            cell_name: "default".to_string(),
            docs_cells: std::sync::Mutex::new(std::collections::HashMap::new()),
            transfer: std::sync::Mutex::default(),
            root,
            embed,
        });
        let token = state.sessions.issue_entry();
        let secret = state.sessions.enter(&token).unwrap(/* t */);

        // our own hosts, each with its own origin: the write goes through
        for host in ["127.0.0.1:8123", "localhost:8123", "[::1]:8123"] {
            let person = write_through_person(&state, host, &secret).await;
            assert!(person.is_ok(), "{host}: the write should go through");
        }

        // a foreign host is a foreign origin, matching or not: `Person`
        // says so itself, whoever calls it
        let foreign = write_through_person(&state, "evil.example:8123", &secret).await;
        let (status, body) = answered(foreign).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            body,
            serde_json::json!({
                "error": { "code": "FORBIDDEN", "message": "Missing or foreign Origin" },
            })
        );
    }

    /// What a refusal answers on the wire: its status and its body.
    async fn answered(person: Result<Person, ApiError>) -> (StatusCode, serde_json::Value) {
        let Err(refusal) = person else {
            panic!("the write went through: a foreign Host was taken for ours");
        };
        let response = refusal.into_response();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(/* t */);
        (status, serde_json::from_slice(&body).unwrap(/* t */))
    }
}
