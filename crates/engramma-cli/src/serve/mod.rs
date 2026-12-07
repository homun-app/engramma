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
//! - **one shape for every error** — `error::ApiError`;
//! - **one server for a root** — `engramma serve` ([`run`]) says it is
//!   there in `<root>/serve.json`, private from birth ([`discovery`]),
//!   and a second one on the same root refuses;
//! - **a second way in, for `engramma app`** — `POST /mint` with the
//!   file's secret as the bearer hands out a fresh entry: no cookie is
//!   involved, so no CSRF token is asked.
//!
//! `engramma app` ([`app`]) reuses the server that runs — it asks the
//! mint on the address the file names, and takes a 200 whose url is an
//! entry token on that very address — or starts one in its own process.
//! The requests of the tools (RFC 9421) arrive with the next tasks.

pub(crate) mod discovery;
pub(crate) mod error;
pub(crate) mod session;

#[cfg(test)]
mod tests;

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, RawQuery, Request, State as AxumState};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use engramma_sync::device::DeviceKey;
use engramma_sync::registry::DeviceRegistry;

use crate::review::{random_hex, same_secret};

use discovery::Discovery;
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
    /// v0.7.1-a: what `engramma app` shows `POST /mint` to get a fresh
    /// way in — the `mint_secret` of `serve.json`, compared through
    /// `same_secret`.
    mint_secret: String,
    /// v0.7.1-a: the address bound, `http://127.0.0.1:<port>` or
    /// `http://[::1]:<port>`: every way in handed out is written on it.
    base: String,
}

/// The API, behind the fence: `/enter`, `/mint` and `/api/v1/…`.
pub fn router(state: Arc<State>) -> Router {
    // routes only: no fallback of its own — the rule is below, at `method_not_allowed_fallback`
    let api = Router::new()
        .route("/session", get(session))
        .route("/capabilities", get(capabilities));
    Router::new()
        .route("/enter", get(enter))
        // `app`'s way to a fresh entry: outside the API, no `Person` —
        // the bearer is the key
        .route("/mint", post(mint))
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

/// v0.7.1-a: the mint — a fresh way in for `engramma app`, when a server
/// is already running. The bearer is the mint secret of `serve.json`,
/// compared through `same_secret`; anything else is 401, in the one shape.
///
/// No CSRF token is asked: nothing here is a cookie. A browser attaches no
/// bearer of its own, and a script of another origin stops at the preflight
/// this server never answers.
async fn mint(AxumState(state): AxumState<Arc<State>>, headers: HeaderMap) -> Response {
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

// ---------------------------------------------------------------------------
// the server
// ---------------------------------------------------------------------------

/// What a server is asked to be: the root it serves, and where it listens.
pub(crate) struct Opts<'a> {
    /// The data root: the cell lives there, and so does `serve.json`.
    pub root: &'a Path,
    /// The loopback address to bind — checked by [`loopback_only`], or
    /// chosen by [`app`].
    pub listen: IpAddr,
    /// The port to bind: any free one when left out.
    pub port: Option<u16>,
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

/// Start the server of a data root, and serve until Ctrl-C or SIGTERM.
///
/// In this order: the label of this computer — first, before anything is
/// bound and before the first `await`: a read that can block belongs
/// before the start, not in the middle of it; bind, and read the port;
/// the mint secret; the first way in; the state; the signals — caught
/// from here on, so a Ctrl-C that arrives right after the banner is
/// caught, never left to the default action; the discovery file; THEN
/// `announce` (when the banner is out, the file is there); serve.
///
/// A signal takes the file away AT ONCE, before the connections drain —
/// a kill while they drain leaves nothing stale. The drain can wait for
/// a request in flight; a SECOND signal, either of the two, ends the
/// process there and then (`128 +` the signal, as a shell reports it):
/// a stop that stalls can always be cut short. When the server ends by
/// itself, the file is taken away again: it may be gone already.
///
/// # Errors
///
/// When the bind fails, the random source of the system does not answer,
/// the discovery file cannot be written, or the server fails.
///
/// # Panics
///
/// When the random source of the system does not answer as the first way
/// in is minted ([`Sessions::issue_entry`]).
pub(crate) async fn run(opts: Opts<'_>, announce: impl FnOnce(&Serving)) -> std::io::Result<()> {
    let label = device_label(opts.root);
    let listener = TcpListener::bind(SocketAddr::new(opts.listen, opts.port.unwrap_or(0))).await?;
    let bound = listener.local_addr()?;
    let port = bound.port();
    let mint_secret = random_hex()?;
    // the address bound lives in one place: the way in is written on it,
    // and the state takes it from there
    let sessions = Sessions::new();
    let serving = Serving::new(&format!("http://{bound}"), &sessions.issue_entry());
    let state = Arc::new(State {
        sessions,
        port,
        label,
        mint_secret: mint_secret.clone(),
        base: serving.base.clone(),
    });
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let root = opts.root.to_path_buf();
    let shutdown = async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
        discovery::remove(&root);
        // the streams are kept: a second signal during the drain ends the
        // process — the file is already gone, so nothing is left behind
        tokio::spawn(async move {
            let code = tokio::select! {
                _ = interrupt.recv() => 128 + libc::SIGINT,
                _ = terminate.recv() => 128 + libc::SIGTERM,
            };
            std::process::exit(code);
        });
    };
    discovery::write(
        opts.root,
        &Discovery::starting(opts.listen, port, mint_secret),
    )?;
    announce(&serving);
    let served = axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await;
    discovery::remove(opts.root);
    served
}

/// Whether this binary carries the app's interface. The plan of the app
/// will answer it with `ui::available()`; in this build it is always
/// `false`, and `app` says where the API is instead of opening anything.
const APP_INTERFACE: bool = false;

/// `engramma app`: the server that runs on this root is reused — a fresh
/// way in is asked of it through [`discovery::reuse`] — or one is started
/// here, and this process serves until it is stopped. Either way the way
/// in is on stdout; where there is no interface, stderr says where the
/// API is. The runtime is for a server of its own: built when there is
/// one to start, and only then.
///
/// # Errors
///
/// Those of [`run`], when no server was there; and when the runtime of a
/// server of its own could not be built.
pub(crate) fn app(root: &Path, port: Option<u16>, no_open: bool) -> std::io::Result<()> {
    if let Some(serving) = discovery::reuse(root) {
        announce_app(&serving, no_open);
        return Ok(());
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let opts = Opts {
        root,
        listen: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port,
    };
    rt.block_on(run(opts, |serving| announce_app(serving, no_open)))
}

/// What `app` says once a server is up, and does: the way in on stdout;
/// the browser at it, when this binary has the interface and `--no-open`
/// was not given; otherwise, on stderr, where the API is.
fn announce_app(serving: &Serving, no_open: bool) {
    println!("app: {}", serving.entry);
    if APP_INTERFACE && !no_open {
        open_browser(&serving.entry);
    }
    if !APP_INTERFACE {
        eprintln!(
            "this build has no app interface: the API is at {}",
            serving.api
        );
    }
}

/// Open the browser at an address — `open` on macOS, `xdg-open` elsewhere
/// — started and left alone: best effort, as `review::run` does (the
/// address is already on stdout), with a thread that waits for the opener
/// so it leaves no zombie behind. Unreachable in this build, where
/// [`APP_INTERFACE`] is `false`: the one piece of this task no test
/// reaches.
fn open_browser(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let Ok(mut child) = Process::new(opener)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("app-opener".into())
        .spawn(move || {
            let _ = child.wait();
        });
}

// ---------------------------------------------------------------------------
// what the CLI asks before, and says
// ---------------------------------------------------------------------------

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

/// What a second `serve` on a root hears: the first is there, where the
/// file says — and the pid — stop it, or let `app` in.
pub(crate) fn already_serving(first: &Discovery) -> String {
    format!(
        "already serving this root at http://{}/ (pid {}): \
         stop it first, or reuse it with `engramma app`",
        SocketAddr::new(first.listen, first.port),
        first.pid
    )
}

/// What `capabilities` calls this computer: the name this device holds
/// in the root's device list, when the root has one and says a name;
/// else the computer's own name; if that is empty too, "this device".
fn device_label(root: &Path) -> String {
    if let Some(name) = name_in_the_list(root) {
        return name;
    }
    let name = hostname();
    if name.is_empty() {
        "this device".to_string()
    } else {
        name
    }
}

/// The name this device holds in the root's device list — `None` when
/// the root has no list, or no key, or no name for it. Nothing is created
/// to answer: a lookup never gives a root an identity, so the two files
/// are looked for first — opening a registry creates one, and loading a
/// key mints one.
fn name_in_the_list(root: &Path) -> Option<String> {
    if !root.join("devices.db").is_file() || !root.join("device.key").is_file() {
        return None;
    }
    // the key is there: it is only read
    let key = DeviceKey::load_or_create(root).ok()?;
    let registry = DeviceRegistry::open(root).ok()?;
    registry
        .live_members()
        .ok()?
        .into_iter()
        .find(|member| member.device == key.device_id())
        .map(|member| member.name)
        .filter(|name| !name.trim().is_empty())
}

/// The computer's own name, as `gethostname` says it, trimmed: empty when
/// it cannot be read.
fn hostname() -> String {
    // the longest name a system takes (256 on macOS), and its end mark
    let mut name = [0_u8; 257];
    // SAFETY: `gethostname` writes at most the length it is given, and
    // reads nothing else.
    if unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } != 0 {
        return String::new();
    }
    let end = name
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).trim().to_string()
}
