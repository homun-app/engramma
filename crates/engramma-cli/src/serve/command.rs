// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the two subcommands — `engramma serve` ([`run`]) and
//! `engramma app` ([`app`]): the server they run, and what they say once
//! it is up. What is asked before a server starts is the shell's
//! ([`super::loopback_only`]).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::review::random_hex;

use super::Serving;
use super::State;
use super::device::device_label;
use super::discovery::{self, Discovery};
use super::router;
use super::session::Sessions;
use super::ui;

// ---------------------------------------------------------------------------
// the server
// ---------------------------------------------------------------------------

/// What a server is asked to be: the root it serves, the cell it serves,
/// and where it listens.
pub(crate) struct Opts<'a> {
    /// The data root: the cell lives there, and so does `serve.json`.
    pub root: &'a Path,
    /// The loopback address to bind — checked by [`super::loopback_only`],
    /// or chosen by [`app`].
    pub listen: IpAddr,
    /// The port to bind: any free one when left out.
    pub port: Option<u16>,
    /// v0.7.1: the cell the memory routes serve — opened by the caller
    /// as `engramma review` opens it, under the judge.
    pub cell: engramma_core::Cell,
    /// v0.7.1: its name: the routes answer for it alone.
    pub cell_name: String,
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
        cell: opts.cell,
        cell_name: opts.cell_name,
        root: opts.root.to_path_buf(),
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

/// `engramma app`: the server that runs on this root is reused — a fresh
/// way in is asked of it through [`discovery::reuse`] — or one is started
/// here, and this process serves until it is stopped. Either way the way
/// in is on stdout, and the browser opens at it when this binary carries
/// the interface of the app ([`super::ui::available()`]: it was built
/// after `npm run build` in `app/`) and `--no-open` was not given. Where
/// the binary carries none, stderr says where the API is. The runtime is
/// for a server of its own: built when there is one to start, and only
/// then.
///
/// `cell` and `cell_name` are the cell a server of its own serves (the
/// caller opened it BEFORE building the runtime: a read that can block
/// belongs before the start). On the reuse path the server that runs has
/// its own: these are simply dropped.
///
/// # Errors
///
/// Those of [`run`], when no server was there; and when the runtime of a
/// server of its own could not be built.
pub(crate) fn app(
    root: &Path,
    port: Option<u16>,
    no_open: bool,
    cell: engramma_core::Cell,
    cell_name: String,
) -> std::io::Result<()> {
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
        cell,
        cell_name,
    };
    rt.block_on(run(opts, |serving| announce_app(serving, no_open)))
}

/// What `app` says once a server is up, and does: the way in on stdout.
/// Where the binary carries no interface, stderr says where the API is,
/// and nothing is opened; where it carries one, the browser opens at the
/// way in — unless `--no-open` was given.
fn announce_app(serving: &Serving, no_open: bool) {
    println!("app: {}", serving.entry);
    if !ui::available() {
        eprintln!(
            "this build has no app interface: the API is at {}",
            serving.api
        );
        return;
    }
    if !no_open {
        open_browser(&serving.entry);
    }
}

/// Open the browser at an address — `open` on macOS, `xdg-open` elsewhere
/// — started and left alone: best effort, as `review::run` does (the
/// address is already on stdout), with a thread that waits for the opener
/// so it leaves no zombie behind. No test reaches it: every test of `app`
/// passes `--no-open` — a browser opening on the machine that runs the
/// suite would prove nothing.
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
// what the CLI says
// ---------------------------------------------------------------------------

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

#[cfg(test)]
mod tests {
    use super::super::discovery::{Discovery, write};
    use super::super::testkit::{FOUR, OTHER, SECRET, SIX, about, canned, mint_on, test_dir};
    use super::*;
    use std::time::Duration;

    /// How long one call of `app` has, when it is meant to come back.
    const ASK: Duration = Duration::from_secs(10);

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        test_dir()
    }

    #[test]
    fn app_reuses_the_server_the_file_names_and_starts_nothing() {
        let root = root();
        let ours = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        write(root.path(), &about(FOUR, ours.addr.port())).unwrap(/* t */);

        // `app` comes back at once, and well: a server of its own would
        // keep it running for good
        let (tx, rx) = std::sync::mpsc::channel();
        let cell = engramma_core::Cell::create_unjudged(
            &root.path().join("cell.sqlite"),
            "cell",
            "test",
        )
        .unwrap(/* t */);
        let root = root.path().to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(app(&root, None, true, cell, "cell".to_string()));
        });
        let came_back = rx.recv_timeout(ASK).unwrap(/* t */);
        assert!(
            came_back.is_ok(),
            "`app` did not come back well: {:?}",
            came_back.err()
        );
        // the one it talked to is the server the file names
        assert_eq!(ours.shown(SECRET), 1);
    }

    #[test]
    fn the_refusal_names_the_address_of_the_file() {
        let first = Discovery {
            pid: 7,
            ..about(FOUR, 4_101)
        };
        assert_eq!(
            already_serving(&first),
            "already serving this root at http://127.0.0.1:4101/ (pid 7): \
             stop it first, or reuse it with `engramma app`"
        );
        let six = Discovery {
            pid: 7,
            ..about(SIX, 4_101)
        };
        assert_eq!(
            already_serving(&six),
            "already serving this root at http://[::1]:4101/ (pid 7): \
             stop it first, or reuse it with `engramma app`"
        );
    }
}
