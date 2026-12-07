// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the one shape of every error of the API —
//! `{"error":{"code":<CODE>,"message":<English>}}`, with the content type
//! of JSON — so the app reads one thing, whichever route failed: a guard,
//! an unknown path, or (later) the engine, whose own codes travel in
//! `code`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

/// An error of the API, as it answers.
pub struct ApiError {
    /// The status it answers with.
    status: StatusCode,
    /// `NOT_FOUND`, `FORBIDDEN`, `UNAUTHORIZED`… and, later, a code of the
    /// engine (`NOTE_PURGED`).
    code: String,
    /// For the person, in English.
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            code: code.to_string(),
            message: message.into(),
        }
    }

    /// 401: nobody in.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", message)
    }

    /// 403: a guard refused.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", message)
    }

    /// 404: no such route.
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "NOT_FOUND", "no such route")
    }

    /// 405: a route that exists, called with a method it does not take. The
    /// code stays `NOT_FOUND` (v0.7.1-a): the app need not tell them apart.
    pub fn wrong_method() -> Self {
        Self::new(
            StatusCode::METHOD_NOT_ALLOWED,
            "NOT_FOUND",
            "no such route for this method",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        super::api::json(
            self.status,
            serde_json::json!({
                "error": { "code": self.code, "message": self.message },
            }),
        )
    }
}
