// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the discovery file of `engramma serve` — `<root>/serve.json`
//! — the one way a server says it is there, and `engramma app` finds it.
//! Three things it has to be:
//!
//! - **private from birth** — `0600` the moment it exists. It holds the
//!   mint secret, the key of `POST /mint`: a temporary file IN the root,
//!   created new under that mode, is written and then renamed over the
//!   old one. Never a `chmod` after the fact — the file is never readable
//!   by others, not even for an instant;
//! - **true, or ignored** — [`live`] believes a file only when its
//!   `listen` is one of the two loopbacks a server binds, its `pid` is
//!   alive AND its port answers on that address. A server that was
//!   killed leaves a file behind, and that file blocks nobody: the next
//!   `serve` rewrites it;
//! - **checked, never trusted** — [`reuse`] shows the bearer to the
//!   address the file names, and to nothing else, and takes an answer
//!   only when it is a 200 whose url is an entry token (64 hex
//!   characters) written on that very address. That is all the code
//!   checks: it does not say who answered.
//!
//! The file goes with the server on a clean stop ([`remove`]) — and only
//! by the process that wrote it.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::{Serving, loopback_only};

/// The name of the file, in the data root.
const FILE: &str = "serve.json";
/// How long the address has to answer.
const ANSWERS: Duration = Duration::from_millis(300);
/// How long the mint has to answer.
const MINT: Duration = Duration::from_secs(2);

/// What a server leaves in the root: where it is, who it is, and the key
/// of its mint. The JSON carries exactly these five keys.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Discovery {
    /// The loopback address it bound: where it answers — and the one
    /// place the mint is ever asked.
    pub listen: IpAddr,
    /// The port it bound.
    pub port: u16,
    /// The process that serves.
    pub pid: u32,
    /// When it started: RFC 3339, in UTC.
    pub started_at: String,
    /// What `engramma app` shows `POST /mint`: 256 bits, hex.
    pub mint_secret: String,
}

/// By hand: the secret stays out of what a log would print.
impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery")
            .field("listen", &self.listen)
            .field("port", &self.port)
            .field("pid", &self.pid)
            .field("started_at", &self.started_at)
            .field("mint_secret", &"<elided>")
            .finish()
    }
}

impl Discovery {
    /// What a server starting now, on this loopback address and this
    /// port, writes about itself.
    pub(crate) fn starting(listen: IpAddr, port: u16, mint_secret: String) -> Self {
        Self {
            listen,
            port,
            pid: std::process::id(),
            // cannot fail: RFC 3339 writes every instant of UTC
            started_at: OffsetDateTime::now_utc()
                .format(&Rfc3339)
                .expect(/* t */ "RFC 3339 writes an instant of UTC"),
            mint_secret,
        }
    }
}

/// Write the file: private from birth, and all at once.
///
/// `about` is serialized first — a failure there creates nothing. Then a
/// temporary file IN the root — its name carries the pid, so two servers
/// never share one — is created new under `0600`, written, synced, and
/// renamed over `<root>/serve.json`: a reader sees the older file or the
/// newer one, never a half of either.
///
/// # Errors
///
/// When `about` cannot be serialized, or the file cannot be created,
/// written or renamed — the error names the place. Whatever failed after
/// the temporary file existed, it is removed first.
pub(crate) fn write(root: &Path, about: &Discovery) -> std::io::Result<()> {
    let body = serde_json::to_vec(about).map_err(std::io::Error::other)?;
    let file = root.join(FILE);
    let temporary = root.join(format!(".{FILE}.{}.tmp", std::process::id()));
    let open = || {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
    };
    let mut held = match open() {
        Ok(held) => held,
        // a leftover of a process that had this pid and died before its
        // rename: nobody's now — and never REUSED, only replaced: a new
        // file is private from birth, a rewritten one keeps its old mode
        Err(why) if why.kind() == ErrorKind::AlreadyExists => {
            std::fs::remove_file(&temporary).map_err(|why| at(&temporary, why))?;
            open().map_err(|why| at(&temporary, why))?
        }
        Err(why) => return Err(at(&temporary, why)),
    };
    let done = held
        .write_all(&body)
        .and_then(|()| held.sync_all())
        .and_then(|()| std::fs::rename(&temporary, &file));
    drop(held);
    if let Err(why) = done {
        let _ = std::fs::remove_file(&temporary);
        return Err(at(&file, why));
    }
    Ok(())
}

/// The server of this root, if one is there: the file parses, its
/// `listen` is one of the two loopbacks a server binds
/// ([`super::loopback_only`]), its `pid` is alive, and its port answers
/// on that address — that one, and no other. Anything else is `None`: an
/// address the server would refuse, a dead pid, a port nobody answers on,
/// a file that is not one of ours.
pub(crate) fn live(root: &Path) -> Option<Discovery> {
    let found = read(root)?;
    // the address is read, never trusted: one the server itself would
    // refuse to bind is not probed — nothing is ever connected to it
    loopback_only(Some(found.listen)).ok()?;
    (alive(found.pid) && answers(found.listen, found.port)).then_some(found)
}

/// Take the file away — only when it names THIS process: a file another
/// server wrote is not ours to touch. A missing file is fine.
pub(crate) fn remove(root: &Path) {
    if read(root).is_some_and(|found| found.pid == std::process::id()) {
        let _ = std::fs::remove_file(root.join(FILE));
    }
}

/// The server of this root that answers to the file's secret, with a
/// fresh way in — or `None`, when nothing on the address the file names
/// answers as a server of ours does. The bearer is shown to that address
/// and to nothing else.
pub(crate) fn reuse(root: &Path) -> Option<Serving> {
    let found = live(root)?;
    minted(
        SocketAddr::new(found.listen, found.port),
        &found.mint_secret,
    )
}

/// The file as it is, if it is one of ours.
fn read(root: &Path) -> Option<Discovery> {
    serde_json::from_slice(&std::fs::read(root.join(FILE)).ok()?).ok()
}

/// Whether a process is there: `kill(pid, 0)` sends nothing, and says
/// so. A process we may not signal (`EPERM`) is there all the same.
///
/// `0` and the numbers beyond a pid's are not pids: `kill` would read the
/// first as "the process group of the caller" and the second as a
/// negative one — a whole group.
fn alive(pid: u32) -> bool {
    let Some(pid) = i32::try_from(pid).ok().filter(|pid| *pid > 0) else {
        return false;
    };
    // SAFETY: signal 0 is not sent — `kill` only checks whether the
    // process is there.
    unsafe {
        libc::kill(pid, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

/// Whether the port answers on the address the file names.
fn answers(listen: IpAddr, port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::new(listen, port), ANSWERS).is_ok()
}

/// Ask the server at `addr` for a way in: `POST /mint`, the secret as the
/// bearer. `Some` only for a 200 whose url is an entry token — 64 hex
/// characters — written on this very address: what is printed is checked
/// before it is printed.
///
/// The request goes straight to the server — no proxy of the environment
/// ever sees the bearer — and no connection is left open behind it.
fn minted(addr: SocketAddr, secret: &str) -> Option<Serving> {
    let agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .new_agent();
    let base = format!("http://{addr}");
    let mut response = agent
        .post(format!("{base}/mint"))
        .config()
        .timeout_global(Some(MINT))
        .build()
        .header("Authorization", format!("Bearer {secret}"))
        .send_empty()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    let body = response.body_mut().read_to_string().ok()?;
    let url = serde_json::from_str::<serde_json::Value>(&body).ok()?["url"]
        .as_str()?
        .to_string();
    let token = url.strip_prefix(&format!("{base}/enter?token="))?;
    is_hex_256(token).then(|| Serving::new(&base, token))
}

/// Whether a text is what an entry token is: 64 hex characters.
fn is_hex_256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// An error that says where it happened.
fn at(place: &Path, why: std::io::Error) -> std::io::Error {
    std::io::Error::new(why.kind(), format!("{}: {why}", place.display()))
}

#[cfg(test)]
mod tests {
    use super::super::{already_serving, device_label};
    use super::*;
    use std::io::{Read, Write};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use engramma_sync::device::DeviceKey;
    use engramma_sync::registry::DeviceRegistry;

    /// A mint secret as `serve` writes one: 256 bits, hex.
    const SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    /// Another one, for the entry a server of the tests mints.
    const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    /// The two loopbacks, as a file names them.
    const FOUR: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
    const SIX: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

    /// How long one call of `app` has, when it is meant to come back.
    const ASK: Duration = Duration::from_secs(10);

    /// A file about a server on this loopback and port, written by this
    /// process, with the test's secret.
    fn about(listen: IpAddr, port: u16) -> Discovery {
        Discovery::starting(listen, port, SECRET.into())
    }

    #[test]
    fn app_reuses_the_server_the_file_names_and_starts_nothing() {
        use super::super::app;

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

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap(/* t */)
    }

    /// The permission bits of a file.
    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path)
            .unwrap(/* t */)
            .permissions()
            .mode()
            & 0o777
    }

    /// What a root holds, by name.
    fn names(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root)
            .unwrap(/* t */)
            .map(|entry| {
                entry
                    .unwrap(/* t */)
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    /// The pid of a process that is gone: a child of ours, started and
    /// reaped — never a number made up, which `kill` could read as
    /// another process, or as "every process".
    fn no_such_process() -> u32 {
        let mut child = std::process::Command::new("sh")
            .args(["-c", ":"])
            .spawn()
            .unwrap(/* t */);
        let pid = child.id();
        child.wait().unwrap(/* t */);
        pid
    }

    // --- a loopback server of these tests, answering the same words every time ---

    /// What `mint` answers, on the address that was asked: a url with
    /// this token.
    fn mint_on<'a>(token: &'a str) -> impl Fn(SocketAddr) -> String + 'a {
        move |addr: SocketAddr| {
            http(
                "200 OK",
                &format!(r#"{{"url":"http://{addr}/enter?token={token}"}}"#),
            )
        }
    }

    /// An HTTP/1.1 answer with its body: the connection closes with it.
    fn http(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
    }

    /// A loopback server of these tests: it answers every request with
    /// the same words, and keeps the head of each. Dropping it stops it.
    struct Canned {
        /// Where it listens.
        addr: SocketAddr,
        /// The head of every request it took, as it came.
        heads: std::sync::Arc<Mutex<Vec<String>>>,
        stop: std::sync::Arc<AtomicBool>,
    }

    impl Drop for Canned {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
        }
    }

    impl Canned {
        /// How many connections it took.
        fn asked(&self) -> usize {
            self.heads.lock().unwrap(/* t */).len()
        }

        /// How many requests carried this bearer.
        fn shown(&self, secret: &str) -> usize {
            let bearer = format!("authorization: bearer {secret}");
            self.heads
                .lock()
                .unwrap(/* t */)
                .iter()
                .filter(|head| head.to_lowercase().contains(&bearer))
                .count()
        }

        /// The head of the last request it took, in lowercase.
        fn last(&self) -> String {
            self.heads
                .lock()
                .unwrap(/* t */)
                .last()
                .cloned()
                .unwrap_or_default()
                .to_lowercase()
        }
    }

    /// The head of one request, as text.
    fn head_of(stream: &mut TcpStream) -> String {
        // macOS: a socket taken from a listener that does not block keeps
        // the flag — a read before the bytes arrive would look like the end
        stream.set_nonblocking(false).ok();
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
        let mut head = Vec::new();
        let mut buf = [0_u8; 1_024];
        while !head.ends_with(b"\r\n\r\n") {
            let Ok(taken) = stream.read(&mut buf) else {
                break;
            };
            if taken == 0 {
                break;
            }
            head.extend_from_slice(&buf[..taken]);
        }
        String::from_utf8_lossy(&head).into_owned()
    }

    /// The canned server, on this address (port 0: any) — `None` when
    /// the address cannot be bound. Its address is given to `answer`,
    /// so the answer can be written on it.
    fn try_canned(addr: SocketAddr, answer: impl Fn(SocketAddr) -> String) -> Option<Canned> {
        let listener = TcpListener::bind(addr).ok()?;
        listener.set_nonblocking(true).ok()?;
        let addr = listener.local_addr().ok()?;
        let answer = answer(addr);
        let heads = std::sync::Arc::new(Mutex::new(Vec::new()));
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let (taken, halt) = (heads.clone(), stop.clone());
        std::thread::spawn(move || {
            while !halt.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                taken.lock().unwrap(/* t */).push(head_of(&mut stream));
                let _ = stream.write_all(answer.as_bytes());
                let _ = stream.flush();
            }
        });
        Some(Canned { addr, heads, stop })
    }

    /// The canned server, on this address.
    fn canned(addr: SocketAddr, answer: impl Fn(SocketAddr) -> String) -> Canned {
        try_canned(addr, answer).unwrap(/* t */)
    }

    /// Two canned servers on the SAME port, one per loopback: the
    /// stranger on `127.0.0.1`, ours on `[::1]` — `None` when this machine
    /// does not bind the two at once.
    fn both_loopbacks(
        stranger: &dyn Fn(SocketAddr) -> String,
        ours: &dyn Fn(SocketAddr) -> String,
    ) -> Option<(Canned, Canned)> {
        for _ in 0..20 {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap(/* t */)
                .local_addr()
                .unwrap(/* t */)
                .port();
            if let Some(ours) = try_canned(SocketAddr::new(SIX, port), ours)
                && let Some(stranger) = try_canned(SocketAddr::new(FOUR, port), stranger)
            {
                return Some((stranger, ours));
            }
        }
        None
    }

    #[test]
    fn the_file_is_private_from_birth_and_replaces_the_older_one() {
        let root = root();
        let file = root.path().join("serve.json");

        let older = Discovery::starting(FOUR, 4_101, "a".repeat(64));
        write(root.path(), &older).unwrap(/* t */);
        assert_eq!(mode(&file), 0o600, "private: the owner alone reads it");
        assert_eq!(read(root.path()), Some(older.clone()));
        assert_eq!(names(root.path()), ["serve.json"]);

        let newer = Discovery::starting(SIX, 4_102, "b".repeat(64));
        write(root.path(), &newer).unwrap(/* t */);
        assert_eq!(mode(&file), 0o600);
        assert_eq!(
            read(root.path()),
            Some(newer.clone()),
            "the older one is replaced"
        );
        assert_eq!(
            names(root.path()),
            ["serve.json"],
            "no temporary file is left"
        );

        // all it says: the address, the port, the process, when, the secret
        let said = std::fs::read_to_string(&file).unwrap(/* t */);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(/* t */),
            serde_json::json!({
                "listen": "::1",
                "port": 4_102,
                "pid": std::process::id(),
                "started_at": newer.started_at,
                "mint_secret": "b".repeat(64),
            }),
            "{said}"
        );

        // when it started, as RFC 3339 writes it in UTC
        let at = newer.started_at.as_str();
        let parsed =
            time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
                .unwrap_or_else(|e| panic!("`started_at` is not RFC 3339 ({e}): {at}"));
        assert_eq!(parsed.offset(), time::UtcOffset::UTC);
    }

    #[test]
    fn a_leftover_of_a_dead_process_does_not_block_and_stays_private() {
        // the temporary file carries the pid: one left by a process that
        // had this pid and died before the rename is nobody's now — but
        // it is never REUSED: the file is created anew, private from birth
        let root = root();
        let leftover = root
            .path()
            .join(format!(".serve.json.{}.tmp", std::process::id()));
        std::fs::write(&leftover, "stale").unwrap(/* t */);
        std::fs::set_permissions(&leftover, std::fs::Permissions::from_mode(0o644))
            .unwrap(/* t */);

        let found = about(FOUR, 4_101);
        write(root.path(), &found).unwrap(/* t */);
        assert_eq!(
            mode(&root.path().join("serve.json")),
            0o600,
            "a file of its own, never the leftover rewritten"
        );
        assert_eq!(read(root.path()), Some(found));
        assert_eq!(names(root.path()), ["serve.json"]);
    }

    #[test]
    fn a_write_that_fails_leaves_what_was_there_and_no_temporary_file() {
        // the place of the file is taken by a folder: the rename cannot
        // go through
        let root = root();
        std::fs::create_dir(root.path().join("serve.json")).unwrap(/* t */);
        let why = write(root.path(), &about(FOUR, 4_101)).unwrap_err();
        assert!(
            why.to_string().contains("serve.json"),
            "the error names the place: {why}"
        );
        assert!(
            root.path().join("serve.json").is_dir(),
            "what was there stays"
        );
        assert_eq!(
            names(root.path()),
            ["serve.json"],
            "the temporary file is removed"
        );
    }

    #[test]
    fn only_a_live_process_on_an_answering_port_is_live() {
        let root = root();
        assert_eq!(live(root.path()), None, "no file");

        // this process, a port nobody answers on
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap(/* t */)
            .local_addr()
            .unwrap(/* t */)
            .port();
        write(root.path(), &about(FOUR, closed)).unwrap(/* t */);
        assert_eq!(live(root.path()), None, "a closed port");

        // a process that is gone, and a port we hold
        let held = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let ours = about(FOUR, held.local_addr().unwrap(/* t */).port());
        let stale = Discovery {
            pid: no_such_process(),
            ..ours.clone()
        };
        write(root.path(), &stale).unwrap(/* t */);
        assert_eq!(live(root.path()), None, "a dead pid");

        // pids `kill` would read as something else: 0 is the process
        // group of the caller, a negative one a whole group of processes
        for pid in [0, u32::MAX] {
            let odd = Discovery {
                pid,
                ..ours.clone()
            };
            write(root.path(), &odd).unwrap(/* t */);
            assert_eq!(live(root.path()), None, "pid {pid}");
        }

        // this process, our port: the file comes back as it was written
        write(root.path(), &ours).unwrap(/* t */);
        assert_eq!(live(root.path()), Some(ours.clone()));

        // a file that is not one of ours
        std::fs::write(root.path().join("serve.json"), "{ not json").unwrap(/* t */);
        assert_eq!(live(root.path()), None, "not JSON");
        drop(held);
    }

    #[test]
    fn a_file_is_believed_on_its_own_address_only() {
        // the file names the address: the bearer is never shown to the
        // other loopback, so the other loopback is never asked
        let root = root();

        // a server on 127.0.0.1, a file that names [::1]
        let four = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let port = four.local_addr().unwrap(/* t */).port();
        write(root.path(), &about(SIX, port)).unwrap(/* t */);
        assert_eq!(live(root.path()), None, "[::1] is not looked for");

        // the same server, named right: found
        let ours = about(FOUR, port);
        write(root.path(), &ours).unwrap(/* t */);
        assert_eq!(live(root.path()), Some(ours.clone()));

        // and the other way round, where this machine has the other loopback
        if let Ok(six) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
            let port = six.local_addr().unwrap(/* t */).port();
            write(root.path(), &about(FOUR, port)).unwrap(/* t */);
            assert_eq!(
                live(root.path()),
                None,
                "127.0.0.1 is not looked for behind a file that names [::1]"
            );
            let ours = about(SIX, port);
            write(root.path(), &ours).unwrap(/* t */);
            assert_eq!(live(root.path()), Some(ours), "on [::1], as named");
        } else {
            eprintln!("no [::1] on this machine: half of this test did not run");
        }
    }

    #[test]
    fn a_file_naming_another_address_is_not_live() {
        // The address is read, never trusted: a file that names one the
        // server itself would refuse to bind is no server of ours, and
        // nothing is ever connected to it — this process's pid and a port
        // somebody holds notwithstanding.
        let root = root();

        // a stranger, with a listener of its own on the address it names:
        // `0.0.0.0` is every interface at once, so whatever the system
        // makes of it, that listener would see a connection
        let stranger = TcpListener::bind("0.0.0.0:0").unwrap(/* t */);
        stranger.set_nonblocking(true).unwrap(/* t */);
        let port = stranger.local_addr().unwrap(/* t */).port();
        let found = Discovery {
            listen: "0.0.0.0".parse().unwrap(/* t */),
            ..about(FOUR, port)
        };
        write(root.path(), &found).unwrap(/* t */);
        assert_eq!(
            live(root.path()),
            None,
            "a file naming another address is not live"
        );
        assert!(
            stranger.accept().is_err(),
            "nothing was connected to the stranger"
        );

        // other addresses the server would refuse: not even looked at
        for address in ["192.0.2.10", "127.0.0.2", "::"] {
            let found = Discovery {
                listen: address.parse().unwrap(/* t */),
                ..about(FOUR, port)
            };
            write(root.path(), &found).unwrap(/* t */);
            assert_eq!(live(root.path()), None, "{address}");
            assert!(
                stranger.accept().is_err(),
                "{address}: nothing was connected to the stranger"
            );
        }
    }

    #[test]
    fn the_bearer_goes_to_the_address_the_file_names_and_nowhere_else() {
        // The same port on both loopbacks: a stranger on 127.0.0.1 that
        // would answer anything, and a server of ours on [::1]. The file
        // names [::1].
        let Some((stranger, ours)) = both_loopbacks(
            &|addr| {
                http(
                    "200 OK",
                    &format!(
                        r#"{{"url":"http://{addr}/enter?token/{}"}}"#,
                        "1".repeat(64)
                    ),
                )
            },
            &mint_on(OTHER),
        ) else {
            eprintln!("skipped: no port of this machine binds on both loopbacks at once");
            return;
        };
        let root = root();
        write(root.path(), &about(SIX, ours.addr.port())).unwrap(/* t */);

        let taken = reuse(root.path()).unwrap(/* t */);
        assert_eq!(
            taken.entry,
            format!("http://{}/enter?token={OTHER}", ours.addr),
            "the way in is the one minted on [::1]"
        );
        assert_eq!(
            stranger.asked(),
            0,
            "the stranger on the other loopback was never connected to: it never saw the bearer"
        );
        // `live` looks at the port first, then the mint is asked: the
        // bearer once, and to that address alone
        assert_eq!(ours.shown(SECRET), 1);
        assert_eq!(stranger.shown(SECRET), 0);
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

    #[test]
    fn remove_forgets_only_a_file_that_names_this_process() {
        let root = root();
        remove(root.path());

        let mine = about(FOUR, 4_101);
        write(root.path(), &mine).unwrap(/* t */);
        remove(root.path());
        assert!(
            !root.path().join("serve.json").exists(),
            "a missing file is fine, and our own goes"
        );

        let another = Discovery {
            pid: no_such_process(),
            ..mine
        };
        write(root.path(), &another).unwrap(/* t */);
        remove(root.path());
        assert_eq!(
            read(root.path()),
            Some(another),
            "a file another server wrote stays"
        );
    }

    #[test]
    fn the_label_is_the_list_s_name_or_the_computer_s() {
        // no list: the computer's own name — and a read creates nothing
        let bare = root();
        let computer = device_label(bare.path());
        assert!(!computer.is_empty());
        assert!(
            names(bare.path()).is_empty(),
            "no registry is born from a read"
        );

        // a list where this device has a name
        let paired = root();
        let key = DeviceKey::load_or_create(paired.path()).unwrap(/* t */);
        DeviceRegistry::open(paired.path())
            .unwrap(/* t */)
            .create_first(&key, "gaia-studio")
            .unwrap(/* t */);
        assert_eq!(device_label(paired.path()), "gaia-studio");

        // a list this device is not in: another device's key in the root
        let other = DeviceKey::from_seed([7; 32]);
        std::fs::write(paired.path().join("device.key"), other.clone_seed()).unwrap(/* t */);
        let outsider = device_label(paired.path());
        assert!(!outsider.is_empty());
        assert_ne!(outsider, "gaia-studio");
        assert_eq!(outsider, computer);
    }

    #[test]
    fn a_label_lookup_never_mints_a_key() {
        // a root restored with its list but without its key: no name is
        // worth an identity
        let keyless = root();
        let key = DeviceKey::load_or_create(keyless.path()).unwrap(/* t */);
        DeviceRegistry::open(keyless.path())
            .unwrap(/* t */)
            .create_first(&key, "gaia-studio")
            .unwrap(/* t */);
        std::fs::remove_file(keyless.path().join("device.key")).unwrap(/* t */);

        let label = device_label(keyless.path());
        assert!(
            !keyless.path().join("device.key").exists(),
            "a key was minted to read a label"
        );
        assert_ne!(
            label, "gaia-studio",
            "without the key the list says nothing"
        );
    }

    #[test]
    fn a_mint_is_taken_for_what_it_prints() {
        let secret = "the secret of the file";

        // anything but a 200 is no answer
        let down = canned(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0), |_| {
            http("503 Service Unavailable", "")
        });
        assert!(minted(down.addr, secret).is_none(), "a 503");

        // a 200 whose url is written on another address
        let elsewhere = canned(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0), |_| {
            http("200 OK", r#"{"url":"http://127.0.0.1:1/enter?token=0123"}"#)
        });
        assert!(minted(elsewhere.addr, secret).is_none(), "another address");

        // a 200 that is not JSON, and one without a url
        let words = canned(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0), |_| {
            http("200 OK", "here you are")
        });
        assert!(minted(words.addr, secret).is_none(), "not JSON");
        let no_url = canned(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0), |_| {
            http("200 OK", r#"{"entry":"somewhere"}"#)
        });
        assert!(minted(no_url.addr, secret).is_none(), "no url");

        // a 200 whose token is not 256 bits of hex: nothing printed as a way in
        for token in [
            String::new(),
            "abc".to_string(),
            "f".repeat(63),
            "g".repeat(64),
        ] {
            let odd = canned(
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
                mint_on(&token),
            );
            assert!(minted(odd.addr, secret).is_none(), "token {token:?}");
        }

        // the one: a fresh entry, 64 hex, on the very address asked — and
        // the bearer shown to it
        let good = canned(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            mint_on(SECRET),
        );
        let taken = minted(good.addr, secret).unwrap(/* t */);
        assert_eq!(taken.base, format!("http://{}", good.addr));
        assert_eq!(taken.api, format!("http://{}/api/v1", good.addr));
        assert_eq!(
            taken.entry,
            format!("http://{}/enter?token={SECRET}", good.addr)
        );
        assert_eq!(good.asked(), 1);
        assert!(
            good.last()
                .contains(&format!("authorization: bearer {secret}")),
            "{}",
            good.last()
        );
    }

    #[test]
    fn the_debug_of_the_file_does_not_print_the_secret() {
        let said = format!("{:?}", about(FOUR, 4_101));
        assert!(!said.contains(SECRET), "the secret is elided: {said}");
        assert!(
            said.contains("4101") && said.contains("started_at"),
            "the rest is there: {said}"
        );
    }
}
