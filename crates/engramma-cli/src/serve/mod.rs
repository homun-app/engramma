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
//!   router ask `Person` first (`api::person_if_under_api`);
//! - **the way in** — `GET /enter?token=…`: a single-use token becomes an
//!   HttpOnly cookie whose NAME carries the port, and the address is
//!   rewritten clean;
//! - **one middleware on EVERY request** — a foreign `Host` is refused
//!   before anything runs (DNS rebinding), and every answer that leaves,
//!   that 403 included, is closed: the CSP, `nosniff`, no referrer, JSON,
//!   and nothing stored where a session travels;
//! - **one shape for every error** — `error::ApiError`;
//! - **one declaration for the router and its document** (v0.7.1) — each
//!   handler's `#[utoipa::path]` is both where the router puts the route
//!   and what `GET /api/v1/openapi.json` says of it; the tag of an
//!   operation is the class of its route (`openapi::Class`), and the
//!   table `openapi::CLASSES` is checked against the declaration when
//!   the document is built, once per process;
//! - **the cell in the server** — `State` holds the cell `--cell` named,
//!   opened as `engramma review` opens it (under the judge, armed with
//!   the device's key). The memory routes (`api::memory`,
//!   `api::decisions`) ask it on a thread that may block, never on the
//!   runtime, and only for THE cell this server serves: any other name in
//!   the path is 404 (`api::TheCell`), and a stranger hears of none (the
//!   person comes first);
//! - **one server for a root** — `engramma serve` ([`command::run`]) says
//!   it is there in `<root>/serve.json`, private from birth
//!   ([`discovery`]), and a second one on the same root refuses;
//! - **a second way in, for `engramma app`** — `POST /mint` with the
//!   file's secret as the bearer hands out a fresh entry: no cookie is
//!   involved, so no CSRF token is asked;
//! - **the interface of the app inside the binary** (v0.7.1) — `ui`: a
//!   binary built after `npm run build` in `app/` carries the page and
//!   its files, baked by `build.rs`, and answers them at every route
//!   outside the API — behind the session like the rest (the person is
//!   asked before a single byte of them), under this same CSP. A binary
//!   built without it answers the 404 it always did, and `app` says so.
//!
//! `engramma app` ([`command::app`]) reuses the server that runs — it
//! asks the mint on the address the file names, and takes a 200 whose url
//! is an entry token on that very address — or starts one in its own
//! process. The requests of the tools (RFC 9421) arrive with the next
//! tasks.
//!
//! The parts, each in a file of its own, each taking from here what it
//! shares with the others: `api` — the routes, with the boundary of
//! `/api/`; `session` — the gate; `error` — the one shape of every
//! error; `discovery` — the file that says a server is there; `command` —
//! the two subcommands, `serve` and `app`, with what they say; `device` —
//! what this computer is called; `openapi` — the document of the API and
//! the table of the classes; `ui` — the interface of the app as the
//! binary carries it, and what each of its paths answers. This is the
//! shell, then: what they share — the state and what a server hands over,
//! the builder of JSON bodies, the address a server accepts — and what
//! holds them together, the one declaration, the router and the fence.

mod api;
pub(crate) mod command;
mod device;
pub(crate) mod discovery;
mod embed;
mod error;
mod openapi;
mod session;
mod ui;

#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State as AxumState};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use api::{not_found, wrong_method};
use error::ApiError;
use session::Sessions;

/// The closed CSP of the API: the review page's, plus what the app loads —
/// scripts, images and its calls from here and from nowhere else. No
/// `unsafe-inline`, no `unsafe-eval`.
const CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; ",
    "base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'",
);

// ---------------------------------------------------------------------------
// what the parts share
// ---------------------------------------------------------------------------

/// The shared state of the server.
pub(crate) struct State {
    /// Who is in, and who is still waiting at the door.
    sessions: Sessions,
    /// The port we bound: the `Host`, the `Origin` and the cookie's name
    /// all quote it.
    port: u16,
    /// What the device is called, as `capabilities` says.
    label: String,
    /// v0.7.1-a: what `engramma app` shows `POST /mint` to get a fresh
    /// way in — the `mint_secret` of `serve.json`, compared through
    /// `same_secret`.
    mint_secret: String,
    /// v0.7.1-a: the address bound, `http://127.0.0.1:<port>` or
    /// `http://[::1]:<port>`: every way in handed out is written on it.
    base: String,
    /// v0.7.1: the cell this server serves — the one `--cell` named,
    /// opened under the judge and armed with the device's key. The
    /// handlers never touch it from the runtime: `api::engine` clones it
    /// onto a thread that may block.
    cell: engramma_core::Cell,
    /// v0.7.1: its name, as the path of a route has to spell it
    /// (`/api/v1/cells/{cell}`).
    cell_name: String,
    /// Cached open `Documents` cells under `root`: `serve` serves its primary
    /// cell and every `Documents` cell in the root; any other name is 404.
    docs_cells: Mutex<HashMap<String, engramma_core::Cell>>,
    /// v0.7.1: the data root — where the registry of the grants,
    /// `reviewers.yaml`, the device list and the file of the update check
    /// live. The routes of the other sections of the app read it on a
    /// thread that may block ([`api::blocking`]), never on the runtime.
    root: std::path::PathBuf,
    /// The memory that is leaving or arriving in one file
    /// ([`api::transfer`]): one at a time.
    transfer: Mutex<api::transfer::Desk>,
    /// Lazily loaded embedder for computing vectors off the runtime.
    embed: Arc<embed::BackgroundEmbed>,
}

impl State {
    /// Discover every `Documents` cell under `self.root`, sorted by name.
    /// Must only be called on a blocking thread.
    pub(super) fn documents_cells(&self) -> Vec<String> {
        let mut names = crate::connect::document_cells(&self.root);
        if self.cell.kind().ok() == Some(engramma_core::CellKind::Documents)
            && !names.contains(&self.cell_name)
        {
            names.push(self.cell_name.clone());
            names.sort();
        }
        names
    }

    /// Resolve a cell served by this server: the primary `--cell` or any
    /// existing `Documents` cell under `self.root`. Any other name (including
    /// other `Memory` cells) is `404 no such cell`. Must only be called on a
    /// blocking thread.
    pub(super) fn open_served_cell(&self, name: &str) -> Result<engramma_core::Cell, ApiError> {
        if name == self.cell_name {
            return Ok(self.cell.clone());
        }
        if !engramma_core::grants::is_cell_name(name)
            || engramma_core::snapshot_of(&format!("{name}.sqlite")).is_some()
        {
            return Err(ApiError::no_such("cell"));
        }
        let path = self.root.join("cells").join(format!("{name}.sqlite"));
        if !path.is_file() {
            if let Ok(mut guard) = self.docs_cells.lock() {
                guard.remove(name);
            }
            return Err(ApiError::no_such("cell"));
        }
        if let Ok(guard) = self.docs_cells.lock()
            && let Some(cached) = guard.get(name)
        {
            return Ok(cached.clone());
        }
        let is_docs = engramma_core::Cell::open_as_is(&path)
            .and_then(|c| c.kind())
            .is_ok_and(|k| k == engramma_core::CellKind::Documents);
        if !is_docs {
            return Err(ApiError::no_such("cell"));
        }
        let opened = crate::open_cell_armed(&path).map_err(ApiError::from)?;
        if let Ok(mut guard) = self.docs_cells.lock() {
            guard.insert(name.to_string(), opened.clone());
        }
        Ok(opened)
    }

    /// Cache an opened or newly created `Documents` cell.
    pub(super) fn register_docs_cell(&self, name: String, cell: engramma_core::Cell) {
        if let Ok(mut guard) = self.docs_cells.lock() {
            guard.insert(name, cell);
        }
    }
}

/// What a server that is up hands over: where it is, and a way in.
pub(crate) struct Serving {
    /// `http://127.0.0.1:<port>` or `http://[::1]:<port>`: the address
    /// bound.
    pub base: String,
    /// `{base}/api/v1`: where the API is.
    pub api: String,
    /// `{base}/enter?token=<token>`: good once, then it is the cookie's.
    pub entry: String,
}

impl Serving {
    /// A server at `base` (its `http://…` address, with the port), and a
    /// fresh entry token.
    fn new(base: &str, token: &str) -> Self {
        Self {
            base: base.to_string(),
            api: format!("{base}/api/v1"),
            entry: format!("{base}/enter?token={token}"),
        }
    }
}

/// The one builder of the API's JSON bodies, the answers and the errors
/// both: the body, with its content type. axum's own `Json` is used for
/// one thing only — to READ a body, behind `api::Json`, whose rejections
/// are turned into the one shape — never to write one.
fn json(status: StatusCode, value: serde_json::Value) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

/// The address to listen on: the one given, when it is `127.0.0.1` or
/// `::1`; `127.0.0.1` when none is. Anything else is refused — no option
/// widens this in this phase: the memory stays on this computer. The two
/// are the ones the fence answers to ([`session::host_is_local`]): another
/// loopback address would start a server that refuses every request.
pub(crate) fn loopback_only(listen: Option<IpAddr>) -> Result<IpAddr, String> {
    match listen {
        None => Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)),
        Some(ip)
            if ip == IpAddr::V4(Ipv4Addr::LOCALHOST) || ip == IpAddr::V6(Ipv6Addr::LOCALHOST) =>
        {
            Ok(ip)
        }
        Some(ip) => Err(format!(
            "--listen {ip}: serve listens on the loopback only (127.0.0.1 or ::1) — \
             the memory stays on this computer"
        )),
    }
}

// ---------------------------------------------------------------------------
// the router
// ---------------------------------------------------------------------------

/// The API declared once — the routes AND their document, from the same
/// attributes: `/enter`, `/mint` and `/api/v1/…` ([`api::v1`]). Each
/// handler's `#[utoipa::path]` says where [`routes`] registers it and
/// what the document tells of it, so the two cannot say two things
/// ([`openapi::document`] reads this very declaration back). Routes only:
/// no fallback and no layer here — those are [`router`]'s, and the order
/// there is the rule.
fn declared() -> OpenApiRouter<Arc<State>> {
    OpenApiRouter::new()
        .routes(routes!(api::enter))
        // `app`'s way to a fresh entry: outside the API, no `Person` —
        // the bearer is the key
        .routes(routes!(api::mint))
        // merged under their full paths, as each `#[utoipa::path]` names
        // them — never nested: the document wants the whole path on each
        // operation, and axum 0.8 does not nest under a path that
        // carries a parameter
        .merge(api::v1())
}

/// The API, behind the fence: `/enter`, `/mint` and `/api/v1/…` — and,
/// where the binary carries the interface of the app, every route of it
/// outside the API, through the fallback.
pub(crate) fn router(state: Arc<State>) -> Router {
    // the routes as axum's router; the document is read from the same
    // declaration by `openapi::document`
    let (router, _) = declared().split_for_parts();
    router
        // ONE rule for the whole `/api/` — the two below ask `Person`
        // first; the fallback asks it first outside the API too, wherever
        // the interface of the app answers (`ui`)
        .fallback(not_found)
        // has to stay the LAST call that touches a route, and nothing
        // before it may set a `method_not_allowed_fallback` of its own:
        // the two halves of one rule. This one covers every route
        // registered before it, and sees the address the person asked
        // for, `/api/v1/session` and not `/session`. (The routes were
        // nested under `/api/v1` once: a nest wraps the fallbacks of what
        // it nests, so they would see `/session`, this call would leave
        // the nest's own in place, and strangers would get a 405 map of
        // the API. They are merged under their full paths now, each where
        // its `#[utoipa::path]` says, and the `OpenApiRouter` that
        // declares them has no such fallback to set.)
        .method_not_allowed_fallback(wrong_method)
        .with_state(state.clone())
        // on EVERY request: the Host, and the closed headers on every answer
        .layer(axum::middleware::from_fn_with_state(state, fence))
}

/// Whether a path is under the API: there, nobody hears anything without
/// being in. One definition for the two who ask: the fence, for its
/// `Cache-Control` rule, and the api, for its fallbacks.
fn under_api(path: &str) -> bool {
    path.starts_with("/api/")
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
    // 2. every answer is closed. Handlers that set a stricter CSP of their own
    //    (such as `Content-Security-Policy: sandbox` on `/documents/{id}/original`)
    //    keep theirs; every other response receives the server's closed CSP.
    let headers = response.headers_mut();
    if !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        );
    }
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
