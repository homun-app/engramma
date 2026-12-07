// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the two subcommands — `engramma serve` ([`run`]) and
//! `engramma app` ([`app`]): what they ask before they start, the server
//! they run, and what they say once it is up.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::process::{Command as Process, Stdio};
use std::sync::Arc;

use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};

use crate::review::random_hex;

use super::State;
use super::device::device_label;
use super::discovery::{self, Discovery};
use super::router;
use super::session::Sessions;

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
    pub(super) fn new(base: &str, token: &str) -> Self {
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
/// are the ones the fence answers to ([`super::session::host_is_local`]):
/// another loopback address would start a server that refuses every
/// request.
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

#[cfg(test)]
mod tests {
    use super::super::discovery::{Discovery, write};
    use super::super::testkit::{FOUR, OTHER, SECRET, SIX, about, canned, mint_on};
    use super::*;
    use std::time::Duration;

    /// How long one call of `app` has, when it is meant to come back.
    const ASK: Duration = Duration::from_secs(10);

    /// The port the loopback names quote: nothing binds it.
    const PORT: u16 = 41_723;

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap(/* t */)
    }

    #[test]
    fn app_reuses_the_server_the_file_names_and_starts_nothing() {
        use super::app;

        let root = root();
        let ours = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        write(root.path(), &about(FOUR, ours.addr.port())).unwrap(/* t */);

        // `app` comes back at once, and well: a server of its own would
        // keep it running for good
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(app(root.path(), None, true));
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
                super::super::session::host_is_local(&host, PORT),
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
                !super::super::session::host_is_local(&host, PORT),
                "and the fence does not answer to {host}"
            );
        }
        // nothing asked: 127.0.0.1
        assert_eq!(loopback_only(None), Ok(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    }
}
