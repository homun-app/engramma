// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: `engramma serve` — the local JSON API for the app, bound to
//! the loopback. The security model is the review page's (`review.rs`),
//! transposed from forms to JSON:
//!
//! - **one gate** — `session::Person`, the extractor every handler of the
//!   person takes: no live cookie is 401; a write without the request's
//!   own `Origin`, the CSRF token of its session and a JSON body is 403;
//! - **one rule for the whole `/api/`** — nobody hears anything there
//!   without being in, an unknown path included: the two fallbacks of the
//!   router ask `Person` first ([`person_if_under_api`]);
//! - **the way in** — `GET /enter?token=…`: a single-use token becomes an
//!   HttpOnly cookie whose NAME carries the port, and the address is
//!   rewritten clean;
//! - **one middleware on EVERY request** — a foreign `Host` is refused
//!   before anything runs (DNS rebinding), and every answer that leaves,
//!   that 403 included, is closed: the CSP, `nosniff`, no referrer, JSON,
//!   and nothing stored where a session travels;
//! - **one shape for every error** — `error::ApiError`.
//!
//! The `serve` subcommand, the start of the server and the requests of the
//! tools (RFC 9421) arrive with the next tasks: nothing calls [`router`]
//! until then.

// v0.7.1-a: unreferenced from `main` until the `serve` subcommand arrives
// (task 2) — the module allows dead code until then.
#![allow(dead_code)]

pub(crate) mod error;
pub(crate) mod session;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, RawQuery, Request, State as AxumState};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;

use error::ApiError;
use session::{Person, Sessions};

/// The closed CSP of the API: the review page's, plus what the app loads —
/// scripts, images and its calls from here and from nowhere else. No
/// `unsafe-inline`, no `unsafe-eval`.
const CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

/// The shared state of the server.
pub struct State {
    /// Who is in, and who is still waiting at the door.
    sessions: Sessions,
    /// The port we bound: the `Host`, the `Origin` and the cookie's name
    /// all quote it.
    port: u16,
    /// What the device is called, as `capabilities` says.
    label: String,
}

/// The API, behind the fence: `/enter` and `/api/v1/…`.
pub fn router(state: Arc<State>) -> Router {
    // routes only: no fallback of its own — the rule is below, at `method_not_allowed_fallback`
    let api = Router::new()
        .route("/session", get(session))
        .route("/capabilities", get(capabilities));
    Router::new()
        .route("/enter", get(enter))
        .nest("/api/v1", api)
        // ONE rule for the whole `/api/` — the two below ask `Person` first
        .fallback(not_found)
        // has to stay the LAST call that touches a route, and the nested
        // router above has to set no `method_not_allowed_fallback` of its
        // own: the two halves of one rule. This one covers the routes
        // registered before it — the nested ones too, which `nest` has just
        // put here — and, set after the nest, it replaces the fallback the
        // nest had wrapped, so it sees the address the person asked for,
        // `/api/v1/session` and not `/session`. Set on the nested router
        // instead, the nest would wrap it: it would see `/session`, this
        // call would leave it in place, and strangers would get a 405 map
        // of the API again.
        .method_not_allowed_fallback(wrong_method)
        .with_state(state.clone())
        // on EVERY request: the Host, and the closed headers on every answer
        .layer(axum::middleware::from_fn_with_state(state, fence))
}

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// The entry: the token in the URL is used once, exchanged for the cookie,
/// and the address is rewritten clean.
async fn enter(AxumState(state): AxumState<Arc<State>>, RawQuery(query): RawQuery) -> Response {
    // the token is hex: it never needs decoding, and anything else is
    // simply not it
    let token = query.as_deref().and_then(|query| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("token="))
    });
    let Some(secret) = token.and_then(|token| state.sessions.enter(token)) else {
        return session::unknown_token().into_response();
    };
    let mut response = Redirect::to("/").into_response();
    let cookie = format!(
        "{}={secret}; HttpOnly; SameSite=Strict; Path=/",
        session::cookie_name(state.port)
    );
    // cannot fail (a name and a hex secret) — and without the cookie nobody comes in
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

/// What the app asks first: the CSRF token of its session, and who acts.
async fn session(AxumState(state): AxumState<Arc<State>>, person: Person) -> Response {
    json(
        StatusCode::OK,
        serde_json::json!({
            "csrf": state.sessions.csrf(person.session()),
            "actor": session::APP_ACTOR,
        }),
    )
}

/// What this server serves: the version, the sections of the app, and the
/// connection it came through.
async fn capabilities(AxumState(state): AxumState<Arc<State>>, _person: Person) -> Response {
    json(
        StatusCode::OK,
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "sections": ["memory", "grants", "devices", "updates", "settings"],
            "connection": { "id": "local", "label": &state.label },
        }),
    )
}

// ---------------------------------------------------------------------------
// the boundary of the API
// ---------------------------------------------------------------------------

/// Whether a path is under the API: there, nobody hears anything without
/// being in.
fn under_api(path: &str) -> bool {
    path.starts_with("/api/")
}

/// The one rule of the boundary: under `/api/` the person has to be in —
/// `Person` decides, and for a write asks its guards.
///
/// # Errors
///
/// The refusal of [`Person`]: 401 without a live session, 403 for a write
/// without its guards.
async fn person_if_under_api(parts: &mut Parts, state: &Arc<State>) -> Result<(), ApiError> {
    if under_api(parts.uri.path()) {
        Person::from_request_parts(parts, state).await.map(|_| ())?;
    }
    Ok(())
}

/// An unknown path. Under the API the person has to be in even to hear
/// that: a stranger gets the 401, never a map of the routes.
async fn not_found(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::not_found())
}

/// A route that exists, called with a method it does not take. Under the
/// API the person has to be in, and a write has to carry its guards.
async fn wrong_method(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::wrong_method())
}

/// The one builder of the API's JSON bodies, the answers and the errors
/// both: the body, with its content type (axum's `Json` is behind the
/// `json` feature, which the workspace leaves off).
fn json(status: StatusCode, value: serde_json::Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// the fence
// ---------------------------------------------------------------------------

/// The hard wrapper of every request: a foreign `Host` is answered before
/// anything runs, and every answer that leaves — that 403 included — is
/// closed.
async fn fence(
    AxumState(state): AxumState<Arc<State>>,
    req: Request,
    next: axum::middleware::Next,
) -> Response {
    // 1. DNS rebinding: only our own loopback host is acceptable
    let host = session::text(req.headers(), "host");
    // by the path asked for: where a session can travel, nothing is stored
    let path = req.uri().path();
    let no_store = matches!(path, "/enter" | "/mint") || under_api(path);
    let mut response = if host.is_some_and(|h| session::host_is_local(h, state.port)) {
        next.run(req).await
    } else {
        ApiError::forbidden("Unacceptable Host").into_response()
    };
    // 2. every answer is closed
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    if no_store {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    if !headers.contains_key(header::CONTENT_TYPE) {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    response
}
