// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: the discovery file of `engramma serve` — `<root>/serve.json`
//! — the one way a server says it is there, and `engramma app` finds it.
//! Three things it has to be:
//!
//! - **private from birth** — `0600` the moment it exists, on Unix. It
//!   holds the mint secret, the key of `POST /mint`: a temporary file IN
//!   the root, created new under that mode, is written and then renamed
//!   over the old one. Never a `chmod` after the fact — the file is never
//!   readable by others, not even for an instant. On Windows no mode is
//!   set in this stage: the file inherits the access list of the root;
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

/// What a server leaves in the root: where it is, who it is, the key of its
/// mint, and the version of the binary that serves. The JSON carries these
/// six keys (files written before v0.7.5 carry five, without `version`, and
/// still read cleanly).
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
    /// The version of the binary serving this root (absent in files written
    /// before v0.7.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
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
            .field("version", &self.version)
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
            version: Some(crate::update::VERSION.to_string()),
        }
    }
}

/// Write the file: private from birth on Unix, and all at once.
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
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        // WINDOWS-ACL: inherits the folder's access list; stage 2 sets an explicit one.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        options.open(&temporary)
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
    reuse_from(&found)
}

/// Ask a discovery record that was already verified live for a fresh way in.
pub(crate) fn reuse_from(found: &Discovery) -> Option<Serving> {
    minted(
        SocketAddr::new(found.listen, found.port),
        &found.mint_secret,
    )
}

/// The file as it is, if it is one of ours.
fn read(root: &Path) -> Option<Discovery> {
    serde_json::from_slice(&std::fs::read(root.join(FILE)).ok()?).ok()
}

/// Whether a process is there. On Unix `kill(pid, 0)` sends nothing, and
/// says so: a process we may not signal (`EPERM`) is there all the same.
/// On Windows the process is opened to be waited on (`PROCESS_SYNCHRONIZE`
/// alone) and asked whether it has ended: `WAIT_TIMEOUT` says it has not.
/// One we may not open (`ERROR_ACCESS_DENIED`: another user's, a
/// protected one) is there all the same; any other refusal says it is not.
///
/// `0` and the numbers beyond a pid's are not pids: `kill` would read the
/// first as "the process group of the caller" and the second as a negative
/// one — a whole group.
fn alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        // a pid is positive and fits an `int`: the rest are no pids
        let Ok(pid) = i32::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 is not sent — `kill` only checks whether the
        // process is there.
        unsafe {
            libc::kill(pid, 0) == 0
                || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: plain Win32 calls with no precondition: only a handle
        // `OpenProcess` gave is waited on, and that one is closed.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if process.is_null() {
                return std::io::Error::last_os_error().raw_os_error()
                    == Some(ERROR_ACCESS_DENIED as i32);
            }
            // zero is no wait at all: the question is asked, not waited for
            let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
            CloseHandle(process);
            running
        }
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
    use super::super::testkit::{
        Canned, FOUR, OTHER, SECRET, SIX, about, canned, http, mint_on, test_dir, try_canned,
    };
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener};
    use std::os::unix::fs::PermissionsExt;

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        test_dir()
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

        // all it says: the address, the port, the process, when, the secret, the version
        let said = std::fs::read_to_string(&file).unwrap(/* t */);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&said).unwrap(/* t */),
            serde_json::json!({
                "listen": "::1",
                "port": 4_102,
                "pid": std::process::id(),
                "started_at": newer.started_at,
                "mint_secret": "b".repeat(64),
                "version": crate::update::VERSION,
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

    #[test]
    fn a_legacy_five_key_file_without_version_still_reads_and_is_live() {
        let root = root();
        let held = TcpListener::bind("127.0.0.1:0").unwrap(/* t */);
        let port = held.local_addr().unwrap(/* t */).port();
        let legacy = serde_json::json!({
            "listen": "127.0.0.1",
            "port": port,
            "pid": std::process::id(),
            "started_at": "2026-12-07T09:41:02Z",
            "mint_secret": SECRET,
        });
        std::fs::write(root.path().join("serve.json"), legacy.to_string()).unwrap(/* t */);

        let found = live(root.path()).expect(/* t */ "legacy 5-key serve.json is still live");
        assert_eq!(found.port, port);
        assert_eq!(found.version, None);

        // Serializing a Discovery without version omits the key
        let reserialized = serde_json::to_value(&found).unwrap(/* t */);
        assert!(reserialized.get("version").is_none(), "{reserialized}");
        drop(held);
    }
}
