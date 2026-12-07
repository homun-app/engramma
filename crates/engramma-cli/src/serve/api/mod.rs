// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the routes of `engramma serve` — the way in (`/enter`), the
//! mint (`/mint`), what the app asks first and what this server serves
//! (`/api/v1`) — with the boundary of the API and the one builder of its
//! JSON bodies. Routes only: the layout — the fence, where `/api/`
//! begins, the two fallbacks and the rule they share — is
//! [`super::router`].

use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, RawQuery, State as AxumState};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;

use crate::review::same_secret;

use super::command::Serving;
use super::error::ApiError;
use super::session::{self, Person};
use super::{State, under_api};

// ---------------------------------------------------------------------------
// the routes
// ---------------------------------------------------------------------------

/// The entry: the token in the URL is used once, exchanged for the cookie,
/// and the address is rewritten clean.
pub(super) async fn enter(
    AxumState(state): AxumState<Arc<State>>,
    RawQuery(query): RawQuery,
) -> Response {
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

/// v0.7.1-a: the mint — a fresh way in for `engramma app`, when a server
/// is already running. The bearer is the mint secret of `serve.json`,
/// compared through `same_secret`; anything else is 401, in the one shape.
///
/// No CSRF token is asked: nothing here is a cookie. A browser attaches no
/// bearer of its own, and a script of another origin stops at the preflight
/// this server never answers.
pub(super) async fn mint(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
    let shown =
        session::text(&headers, "authorization").and_then(|value| value.strip_prefix("Bearer "));
    match shown {
        Some(shown) if same_secret(shown, &state.mint_secret) => {
            let fresh = Serving::new(&state.base, &state.sessions.issue_entry());
            json(StatusCode::OK, serde_json::json!({ "url": fresh.entry }))
        }
        _ => ApiError::unauthorized(
            "A mint takes the bearer of serve.json: the server's own mint secret",
        )
        .into_response(),
    }
}

/// The `/api/v1` router: routes only. It sets no fallback and no
/// `method_not_allowed_fallback` of its own — the rule is in
/// [`super::router`], at ITS `method_not_allowed_fallback`, the last call
/// there that touches a route.
pub(super) fn v1() -> Router<Arc<State>> {
    Router::new()
        .route("/session", get(session))
        .route("/capabilities", get(capabilities))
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
pub(super) async fn not_found(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::not_found())
}

/// A route that exists, called with a method it does not take. Under the
/// API the person has to be in, and a write has to carry its guards.
pub(super) async fn wrong_method(
    AxumState(state): AxumState<Arc<State>>,
    mut parts: Parts,
) -> Result<ApiError, ApiError> {
    person_if_under_api(&mut parts, &state).await?;
    Ok(ApiError::wrong_method())
}

/// The one builder of the API's JSON bodies, the answers and the errors
/// both: the body, with its content type (axum's `Json` is behind the
/// `json` feature, which the workspace leaves off).
pub(super) fn json(status: StatusCode, value: serde_json::Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}
