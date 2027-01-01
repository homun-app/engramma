// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the two subcommands — `engramma serve` ([`run`]) and
//! `engramma app` ([`app`]): the server they run, and what they say once
//! it is up. What is asked before a server starts is the shell's
//! ([`super::loopback_only`]).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;

use crate::output::CliError;
use crate::review::random_hex;
use crate::service;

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

/// The two ways a server is asked to stop, as [`run`] hears them: the first
/// begins the drain, a second during it ends the process with the code of
/// a signal that stopped it — 130 for an interrupt, 143 for a termination,
/// as a shell reports them.
///
/// On Unix they are SIGINT and SIGTERM, as always. On Windows they are
/// Ctrl-C and the console closing (`CTRL_CLOSE_EVENT`, tokio's
/// `ctrl_close`), and for the background service, which has no console of
/// its own to be told on, the event `engramma-background` names
/// ([`asked`]). What a close really does, in tokio's source
/// (`signal/windows/sys.rs`, 1.54): its console handler never returns for
/// that event — "returning from the handler function of those events
/// immediately terminates the process", says the `HandlerRoutine` page it
/// cites — so THIS listener does hear it, and the drain begins. The system
/// still does not wait for good: by that page it ends a process whose
/// console is closing after a time of its own (five seconds), which would
/// cut the drain short. Not verified here: no Windows run in this stage.
struct Stop {
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
    #[cfg(windows)]
    interrupt: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    terminate: tokio::signal::windows::CtrlClose,
    #[cfg(windows)]
    asked: tokio::sync::mpsc::Receiver<()>,
}

#[cfg(unix)]
impl Stop {
    fn new() -> std::io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            interrupt: signal(SignalKind::interrupt())?,
            terminate: signal(SignalKind::terminate())?,
        })
    }

    /// Wait for the next of the two; back comes the code it stands for.
    async fn recv(&mut self) -> i32 {
        tokio::select! {
            _ = self.interrupt.recv() => 128 + libc::SIGINT,
            _ = self.terminate.recv() => 128 + libc::SIGTERM,
        }
    }
}

#[cfg(windows)]
impl Stop {
    fn new() -> std::io::Result<Self> {
        use tokio::signal::windows::{ctrl_c, ctrl_close};
        Ok(Self {
            interrupt: ctrl_c()?,
            terminate: ctrl_close()?,
            asked: asked()?,
        })
    }

    /// Wait for the next of the two; back comes the code it stands for —
    /// the interrupt as SIGINT, the close as SIGTERM.
    async fn recv(&mut self) -> i32 {
        tokio::select! {
            _ = self.interrupt.recv() => 130,
            _ = self.terminate.recv() => 143,
            // told once; after that, or with nobody to tell it, never
            Some(()) = self.asked.recv() => 143,
        }
    }
}

/// The event the background program asks its server to stop with, listened
/// to by a thread of its own. Without one the channel is closed, and says
/// nothing.
#[cfg(windows)]
fn asked() -> std::io::Result<tokio::sync::mpsc::Receiver<()>> {
    use engramma_background as shared;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{
        INFINITE, OpenEventW, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    let (tell, told) = tokio::sync::mpsc::channel(1);
    let Ok(name) = std::env::var(shared::STOP_ENV) else {
        return Ok(told);
    };
    let name = shared::wide(&name);
    // SAFETY: the name is closed by a zero. The right to wait (SYNCHRONIZE)
    // is the same number for every object.
    let raw = unsafe { OpenEventW(PROCESS_SYNCHRONIZE, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `raw` is an open handle nobody else holds.
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    std::thread::Builder::new()
        .name("stop-event".into())
        .spawn(move || {
            // SAFETY: an open handle, held by this thread through the call.
            if unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                let _ = tell.blocking_send(());
            }
        })?;
    Ok(told)
}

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

/// Start the server of a data root, and serve until Ctrl-C or SIGTERM (on
/// Windows: Ctrl-C, or the console closing — see [`Stop`]).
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
    let root_path = opts.root.to_path_buf();
    crate::transfer::clear_desk(&root_path);
    let embed = super::embed::BackgroundEmbed::new(root_path.clone(), opts.cell.clone());
    let state = Arc::new(State {
        sessions,
        port,
        label,
        mint_secret: mint_secret.clone(),
        base: serving.base.clone(),
        cell: opts.cell,
        cell_name: opts.cell_name,
        docs_cells: std::sync::Mutex::new(std::collections::HashMap::new()),
        transfer: std::sync::Mutex::default(),
        root: root_path,
        embed,
    });
    let mut stop = Stop::new()?;
    let root = opts.root.to_path_buf();
    let shutdown = async move {
        stop.recv().await;
        discovery::remove(&root);
        // the streams are kept: a second signal during the drain ends the
        // process — the file is already gone, so nothing is left behind
        tokio::spawn(async move {
            std::process::exit(stop.recv().await);
        });
    };
    discovery::write(
        opts.root,
        &Discovery::starting(opts.listen, port, mint_secret),
    )?;
    announce(&serving);
    // Catch up any notes still missing vectors in the background, after the
    // port is open and `serve.json` is on disk.
    state.embed.schedule_startup();
    state.embed.watch();
    let served = axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await;
    discovery::remove(opts.root);
    served
}

/// `engramma app`: the server that runs on this root is reused — a fresh
/// way in is asked of it through [`discovery::reuse`] — or, if a background
/// service is installed, that service is started (or restarted on a version
/// mismatch) instead of starting a foreground server; otherwise one is started
/// here, and this process serves until it is stopped. Either way the way in is
/// on stdout, and the browser opens at it when this binary carries the
/// interface of the app ([`super::ui::available()`]: it was built after
/// `npm run build` in `app/`) and `--no-open` was not given. Where the binary
/// carries none, stderr says where the API is. The runtime is for a server of
/// its own: built when there is one to start, and only then.
///
/// `cell` and `cell_name` are the cell a server of its own serves (the
/// caller opened it BEFORE building the runtime: a read that can block
/// belongs before the start). On the reuse or service path these are dropped.
pub(crate) fn app(
    root: &Path,
    port: Option<u16>,
    no_open: bool,
    json: bool,
    cell: engramma_core::Cell,
    cell_name: String,
) -> Result<(), CliError> {
    let mgr = service::manager();
    let binary = if mgr.is_ok() {
        service::current_binary()?
    } else {
        std::path::PathBuf::new()
    };
    app_with(
        root,
        port,
        no_open,
        cell,
        cell_name,
        match &mgr {
            Ok(m) => Ok(m.as_ref()),
            Err(e) => Err(e),
        },
        service::home_default_root().as_deref(),
        &binary,
        service::default_log_path(),
        crate::update::VERSION,
        service::INSTALL_WAIT,
        service::terminal_interactive(json),
        service::Where::probe(),
    )
}

#[allow(clippy::too_many_arguments)]
fn app_with(
    root: &Path,
    port: Option<u16>,
    no_open: bool,
    cell: engramma_core::Cell,
    cell_name: String,
    mgr: Result<&dyn service::Manager, &CliError>,
    default_root: Option<&Path>,
    binary: &Path,
    log: Option<std::path::PathBuf>,
    binary_version: &str,
    timeout: Duration,
    interactive: bool,
    where_: service::Where,
) -> Result<(), CliError> {
    let mut stderr = std::io::stderr();
    app_with_io(
        root,
        port,
        no_open,
        cell,
        cell_name,
        mgr,
        default_root,
        binary,
        log,
        binary_version,
        timeout,
        interactive,
        where_,
        &mut stderr,
        crate::ui::confirm,
        run_foreground,
    )
}

#[allow(clippy::too_many_arguments)]
fn app_with_io<F, S>(
    root: &Path,
    port: Option<u16>,
    no_open: bool,
    cell: engramma_core::Cell,
    cell_name: String,
    mgr: Result<&dyn service::Manager, &CliError>,
    default_root: Option<&Path>,
    binary: &Path,
    log: Option<std::path::PathBuf>,
    binary_version: &str,
    timeout: Duration,
    interactive: bool,
    where_: service::Where,
    stderr: &mut dyn std::io::Write,
    confirm: F,
    run_fg: S,
) -> Result<(), CliError>
where
    F: FnOnce(&str, &[String], bool) -> Result<Option<bool>, crate::ui::AskError>,
    S: FnOnce(&Path, Option<u16>, bool, engramma_core::Cell, String) -> Result<(), CliError>,
{
    if let Ok(mgr) = mgr
        && mgr.manages_processes()
    {
        let label = service::label_with_default(root, default_root);
        if service::is_installed(mgr, &label)? {
            match discovery::live(root) {
                Some(found) => {
                    let owned_by_service = matches!(
                        mgr.state(&label)?,
                        service::State::Running { pid } if pid == found.pid
                    );
                    if owned_by_service && found.version.as_deref() != Some(binary_version) {
                        drop(cell);
                        mgr.stop(&label)?;
                        mgr.start(&label)?;
                        let restarted = wait_for_started_service(mgr, &label, root, timeout)?;
                        let serving = discovery::reuse_from(&restarted).ok_or_else(|| {
                            CliError::internal(format!(
                                "app: service `{label}` restarted, but did not answer /mint ({})",
                                service::log_hint(&label)
                            ))
                        })?;
                        announce_app(&serving, no_open);
                        return Ok(());
                    }
                    if let Some(serving) = discovery::reuse_from(&found) {
                        drop(cell);
                        announce_app(&serving, no_open);
                        return Ok(());
                    }
                }
                None => {
                    drop(cell);
                    mgr.start(&label)?;
                    let started = wait_for_started_service(mgr, &label, root, timeout)?;
                    let serving = discovery::reuse_from(&started).ok_or_else(|| {
                        CliError::internal(format!(
                            "app: service `{label}` started, but did not answer /mint ({})",
                            service::log_hint(&label)
                        ))
                    })?;
                    announce_app(&serving, no_open);
                    return Ok(());
                }
            }
        }
    }

    if let Some(serving) = discovery::reuse(root) {
        drop(cell);
        announce_app(&serving, no_open);
        return Ok(());
    }

    // What the offer says is for stderr alone: stdout keeps the way in, and
    // nothing else.
    match service::offer_with(
        mgr,
        root,
        default_root,
        binary,
        log,
        timeout,
        interactive,
        where_,
        confirm,
    ) {
        Ok(service::Offer::Installed(report)) => {
            drop(cell);
            for line in report.format_human() {
                let _ = writeln!(stderr, "{line}");
            }
            let Some(mgr) = mgr.ok().filter(|m| m.manages_processes()) else {
                // file-only (`ENGRAMMA_SERVICE_DIR`): no process was started
                return Ok(());
            };
            let started = wait_for_started_service(mgr, &report.label, root, timeout)?;
            let serving = discovery::reuse_from(&started).ok_or_else(|| {
                CliError::internal(format!(
                    "app: service `{}` started, but did not answer /mint ({})",
                    report.label,
                    service::log_hint(&report.label)
                ))
            })?;
            announce_app(&serving, no_open);
            return Ok(());
        }
        Ok(service::Offer::AlreadyInstalled) => {}
        Ok(service::Offer::Declined | service::Offer::Hinted) => {
            let _ = writeln!(stderr, "{}", service::FOREGROUND_HINT);
        }
        Ok(service::Offer::NotHere(why)) => {
            let _ = writeln!(stderr, "{} — {why}", service::FOREGROUND_BASE);
        }
        Err(e) => {
            // The app was asked for: a service that could not be installed
            // is said, and does not keep the app from opening.
            let _ = writeln!(
                stderr,
                "service: could not install ({}) — run: engramma service install",
                e.message
            );
            let _ = writeln!(stderr, "{}", service::FOREGROUND_HINT);
        }
    }

    run_fg(root, port, no_open, cell, cell_name)
}

pub(crate) fn run_foreground(
    root: &Path,
    port: Option<u16>,
    no_open: bool,
    cell: engramma_core::Cell,
    cell_name: String,
) -> Result<(), CliError> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::internal(format!("app: {e}")))?;
    let opts = Opts {
        root,
        listen: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port,
        cell,
        cell_name,
    };
    rt.block_on(run(opts, |serving| announce_app(serving, no_open)))
        .map_err(|e| CliError::internal(format!("app: {e}")))
}

fn wait_for_started_service(
    mgr: &dyn service::Manager,
    label: &str,
    root: &Path,
    timeout: Duration,
) -> Result<Discovery, CliError> {
    match service::wait_for_service(mgr, label, root, timeout)? {
        service::WaitOutcome::Running(found) => Ok(found),
        service::WaitOutcome::HeldBy(holder) => discovery::live(root).ok_or_else(|| {
            CliError::internal(format!(
                "app: the root is held by pid {holder}, not by service `{label}`"
            ))
        }),
        service::WaitOutcome::TimedOut => Err(CliError::internal(format!(
            "app: service `{label}` did not respond within {} s ({})",
            timeout.as_secs(),
            service::log_hint(label)
        ))),
    }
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
        crate::platform::open_browser(&serving.entry);
    }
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
    use crate::service::fake::{Call, Fake};
    use crate::service::{DEFAULT_LABEL, Manager as _, Unit};
    use std::path::PathBuf;
    use std::time::Duration;

    /// How long one call of `app` has, when it is meant to come back.
    const ASK: Duration = Duration::from_secs(10);

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        test_dir()
    }

    fn test_cell(root: &Path) -> engramma_core::Cell {
        engramma_core::Cell::create_unjudged(&root.join("cell.sqlite"), "cell", "test")
            .unwrap(/* t */)
    }

    fn test_bin() -> &'static Path {
        Path::new("/home/claudio/.cargo/bin/engramma")
    }

    fn normal_where() -> service::Where {
        service::Where {
            is_root: false,
            in_ci: false,
            in_container: false,
        }
    }

    #[test]
    fn app_reuses_the_server_the_file_names_and_starts_nothing() {
        let root = root();
        let ours = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        write(root.path(), &about(FOUR, ours.addr.port())).unwrap(/* t */);

        // `app` comes back at once, and well: a server of its own would
        // keep it running for good
        let (tx, rx) = std::sync::mpsc::channel();
        let cell = test_cell(root.path());
        let root_path = root.path().to_path_buf();
        std::thread::spawn(move || {
            let no_mgr = CliError::usage(service::NO_MANAGER_MSG);
            let _ = tx.send(app_with(
                &root_path,
                None,
                true,
                cell,
                "cell".to_string(),
                Err(&no_mgr),
                Some(&root_path),
                test_bin(),
                None,
                crate::update::VERSION,
                Duration::from_millis(200),
                false,
                normal_where(),
            ));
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
    fn app_starts_installed_stopped_service_instead_of_foreground_serve() {
        let root = root();
        let svc_dir = test_dir();
        let ours = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        let root_for_hook = root.path().to_path_buf();
        let port = ours.addr.port();

        let fake = Fake::new(svc_dir.path().to_path_buf()).with_on_start(move |_| {
            write(&root_for_hook, &about(FOUR, port)).unwrap(/* t */);
        });
        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        })
        .unwrap(/* t */);
        fake.stop(DEFAULT_LABEL).unwrap(/* t */);
        // No serve.json yet; service is installed and stopped.
        assert!(!root.path().join("serve.json").exists());

        let cell = test_cell(root.path());
        app_with(
            root.path(),
            None,
            true,
            cell,
            "cell".to_string(),
            Ok(&fake),
            Some(root.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(500),
            false,
            normal_where(),
        )
        .unwrap(/* t */);

        let calls = fake.calls();
        assert!(
            calls
                .iter()
                .any(|c| matches!(c, Call::Start(l) if l == DEFAULT_LABEL)),
            "expected Start call: {calls:?}"
        );
        assert_eq!(ours.shown(SECRET), 1);
    }

    #[test]
    fn app_restarts_service_on_version_mismatch_and_legacy_five_key_file() {
        for old_version in [Some("0.7.4".to_string()), None] {
            let root = root();
            let svc_dir = test_dir();
            let old_server = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
            let new_server = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));

            let old_disc = Discovery {
                version: old_version.clone(),
                ..about(FOUR, old_server.addr.port())
            };
            write(root.path(), &old_disc).unwrap(/* t */);

            let root_stop = root.path().to_path_buf();
            let root_start = root.path().to_path_buf();
            let new_port = new_server.addr.port();
            let fake = Fake::new(svc_dir.path().to_path_buf())
                .with_on_stop(move |_| {
                    let _ = std::fs::remove_file(root_stop.join("serve.json"));
                })
                .with_on_start(move |_| {
                    write(&root_start, &about(FOUR, new_port)).unwrap(/* t */);
                });
            fake.install(&Unit {
                label: DEFAULT_LABEL.into(),
                binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
                root: None,
                log: None,
            })
            .unwrap(/* t */);

            let cell = test_cell(root.path());
            app_with(
                root.path(),
                None,
                true,
                cell,
                "cell".to_string(),
                Ok(&fake),
                Some(root.path()),
                test_bin(),
                None,
                crate::update::VERSION,
                Duration::from_millis(500),
                false,
                normal_where(),
            )
            .unwrap(/* t */);

            let calls = fake.calls();
            let stop_idx = calls
                .iter()
                .position(|c| matches!(c, Call::Stop(l) if l == DEFAULT_LABEL))
                .unwrap_or_else(|| panic!("expected Stop for {old_version:?}: {calls:?}"));
            let start_idx = calls
                .iter()
                .position(|c| matches!(c, Call::Start(l) if l == DEFAULT_LABEL))
                .unwrap_or_else(|| panic!("expected Start for {old_version:?}: {calls:?}"));
            assert!(
                stop_idx < start_idx,
                "Stop must precede Start for {old_version:?}: {calls:?}"
            );
            assert_eq!(old_server.shown(SECRET), 0, "old server not reused");
            assert_eq!(new_server.shown(SECRET), 1, "restarted server minted");
        }
    }

    #[test]
    fn app_does_not_restart_service_when_version_matches_or_foreground_holds_root() {
        // 1. Matching version -> direct reuse, no Stop/Start
        let root1 = root();
        let svc_dir = test_dir();
        let server = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        write(root1.path(), &about(FOUR, server.addr.port())).unwrap(/* t */);
        let fake = Fake::new(svc_dir.path().to_path_buf());
        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        })
        .unwrap(/* t */);

        let cell = test_cell(root1.path());
        app_with(
            root1.path(),
            None,
            true,
            cell,
            "cell".to_string(),
            Ok(&fake),
            Some(root1.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(200),
            false,
            normal_where(),
        )
        .unwrap(/* t */);
        let calls = fake.calls();
        assert!(
            !calls
                .iter()
                .any(|c| matches!(c, Call::Stop(_) | Call::Start(_))),
            "must not restart matching version: {calls:?}"
        );
        assert_eq!(server.shown(SECRET), 1);

        // 2. Service is stopped while a legacy foreground serve holds the root ->
        //    reuses the foreground serve directly without trying to restart the service.
        let root2 = root();
        let svc_dir2 = test_dir();
        let fg = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        write(
            root2.path(),
            &Discovery {
                version: None,
                ..about(FOUR, fg.addr.port())
            },
        )
        .unwrap(/* t */);
        let fake2 = Fake::new(svc_dir2.path().to_path_buf()).with_pid(None);
        fake2
            .install(&Unit {
                label: DEFAULT_LABEL.into(),
                binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
                root: None,
                log: None,
            })
            .unwrap(/* t */);

        let cell2 = test_cell(root2.path());
        app_with(
            root2.path(),
            None,
            true,
            cell2,
            "cell".to_string(),
            Ok(&fake2),
            Some(root2.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(200),
            false,
            normal_where(),
        )
        .unwrap(/* t */);
        assert!(
            !fake2
                .calls()
                .iter()
                .any(|c| matches!(c, Call::Stop(_) | Call::Start(_))),
            "must not stop/start service for a foreground server"
        );
        assert_eq!(fg.shown(SECRET), 1);
    }

    #[test]
    fn app_errors_when_started_service_does_not_respond_in_time() {
        let root = root();
        let svc_dir = test_dir();
        let fake = Fake::new(svc_dir.path().to_path_buf());
        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        })
        .unwrap(/* t */);
        fake.stop(DEFAULT_LABEL).unwrap(/* t */);

        let cell = test_cell(root.path());
        let err = app_with(
            root.path(),
            None,
            true,
            cell,
            "cell".to_string(),
            Ok(&fake),
            Some(root.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(50),
            false,
            normal_where(),
        )
        .unwrap_err();
        assert_eq!(err.code, 4);
        assert!(err.message.contains("did not respond"), "{}", err.message);
    }

    #[test]
    fn app_with_fake_prints_stderr_and_runs_foreground_when_not_installed() {
        // 1. Manager available, non-interactive (Hinted) -> hint line + foreground serve
        let r1 = root();
        let fake1 = Fake::new(test_dir().path().to_path_buf());
        let mut stderr1 = Vec::new();
        let mut fg1 = false;
        app_with_io(
            r1.path(),
            None,
            true,
            test_cell(r1.path()),
            "cell".to_string(),
            Ok(&fake1),
            Some(r1.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(100),
            false,
            normal_where(),
            &mut stderr1,
            |_, _, _| panic!("non-interactive must not prompt"),
            |_, _, _, _, _| {
                fg1 = true;
                Ok(())
            },
        )
        .unwrap(/* t */);
        assert!(fg1, "foreground serve starts when not installed");
        assert_eq!(
            String::from_utf8(stderr1).unwrap(/* t */),
            format!("{}\n", service::FOREGROUND_HINT)
        );
        assert!(!service::declined(r1.path()));

        // 2. Manager available, interactive decline -> records service.json, hint line + foreground
        let r2 = root();
        let fake2 = Fake::new(test_dir().path().to_path_buf());
        let mut stderr2 = Vec::new();
        let mut fg2 = false;
        app_with_io(
            r2.path(),
            None,
            true,
            test_cell(r2.path()),
            "cell".to_string(),
            Ok(&fake2),
            Some(r2.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(100),
            true,
            normal_where(),
            &mut stderr2,
            |_, _, _| Ok(Some(false)),
            |_, _, _, _, _| {
                fg2 = true;
                Ok(())
            },
        )
        .unwrap(/* t */);
        assert!(fg2);
        assert!(service::declined(r2.path()));
        assert_eq!(
            String::from_utf8(stderr2).unwrap(/* t */),
            format!("{}\n", service::FOREGROUND_HINT)
        );

        // 3. No manager (WSL without systemd) -> NotHere reason after em-dash + foreground
        let r3 = root();
        let no_mgr = CliError::usage(service::NO_MANAGER_MSG);
        let mut stderr3 = Vec::new();
        let mut fg3 = false;
        app_with_io(
            r3.path(),
            None,
            true,
            test_cell(r3.path()),
            "cell".to_string(),
            Err(&no_mgr),
            Some(r3.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(100),
            true,
            normal_where(),
            &mut stderr3,
            |_, _, _| panic!("no manager must not prompt"),
            |_, _, _, _, _| {
                fg3 = true;
                Ok(())
            },
        )
        .unwrap(/* t */);
        assert!(fg3);
        assert_eq!(
            String::from_utf8(stderr3).unwrap(/* t */),
            format!(
                "{} — {}\n",
                service::FOREGROUND_BASE,
                service::NO_MANAGER_MSG
            )
        );
    }

    #[test]
    fn app_with_fake_installs_and_never_starts_foreground_serve_on_yes() {
        let r = root();
        let svc_dir = test_dir();
        let ours = canned(SocketAddr::new(FOUR, 0), mint_on(OTHER));
        let root_for_hook = r.path().to_path_buf();
        let port = ours.addr.port();

        let fake = Fake::new(svc_dir.path().to_path_buf()).with_on_install(move |_| {
            write(&root_for_hook, &about(FOUR, port)).unwrap(/* t */);
        });
        let mut stderr = Vec::new();
        let mut fg_started = false;
        app_with_io(
            r.path(),
            None,
            true,
            test_cell(r.path()),
            "cell".to_string(),
            Ok(&fake),
            Some(r.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(500),
            true,
            normal_where(),
            &mut stderr,
            |_, _, _| Ok(Some(true)),
            |_, _, _, _, _| {
                fg_started = true;
                Ok(())
            },
        )
        .unwrap(/* t */);

        assert!(!fg_started, "foreground serve must not start after install");
        assert_eq!(
            ours.shown(SECRET),
            1,
            "POST /mint called on installed service"
        );
        assert!(
            fake.calls().iter().any(|c| matches!(c, Call::Install(_))),
            "Install was called"
        );
        let err_text = String::from_utf8(stderr).unwrap(/* t */);
        assert!(
            err_text.contains("service: running · app.homun.engramma"),
            "reports installed service on stderr: {err_text}"
        );
        assert!(
            !err_text.contains("Serving in this terminal:"),
            "no foreground warning when installed: {err_text}"
        );
    }

    #[test]
    fn app_with_fake_falls_back_to_foreground_when_offer_install_fails() {
        let r = root();
        // Fake with manages_processes=true and no serve.json written on install ->
        // install_with times out and returns Err; app must still open foreground serve.
        let fake = Fake::new(test_dir().path().to_path_buf());
        let mut stderr = Vec::new();
        let mut fg_started = false;
        app_with_io(
            r.path(),
            None,
            true,
            test_cell(r.path()),
            "cell".to_string(),
            Ok(&fake),
            Some(r.path()),
            test_bin(),
            None,
            crate::update::VERSION,
            Duration::from_millis(40),
            true,
            normal_where(),
            &mut stderr,
            |_, _, _| Ok(Some(true)),
            |_, _, _, _, _| {
                fg_started = true;
                Ok(())
            },
        )
        .unwrap(/* t */);

        assert!(fg_started, "foreground serve still opens if install fails");
        let err_text = String::from_utf8(stderr).unwrap(/* t */);
        assert!(
            err_text.contains("service: could not install"),
            "{err_text}"
        );
        assert!(err_text.contains(service::FOREGROUND_HINT), "{err_text}");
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
