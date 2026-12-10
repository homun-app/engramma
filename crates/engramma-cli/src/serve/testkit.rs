// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: what the tests of `serve` share — the stage of a mint: a
//! file about a server, and a loopback server that answers every request
//! with the same words, so the client of `POST /mint` is exercised for
//! real, over TCP, with no binary behind it. Test-only.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::discovery::Discovery;

/// A mint secret as `serve` writes one: 256 bits, hex.
pub(super) const SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// Another one, for the entry a server of the tests mints.
pub(super) const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
/// The two loopbacks, as a file names them.
pub(super) const FOUR: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
pub(super) const SIX: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

/// A file about a server on this loopback and port, written by this
/// process, with the test's secret.
pub(super) fn about(listen: IpAddr, port: u16) -> Discovery {
    Discovery::starting(listen, port, SECRET.into())
}

/// A test folder of ours — `engramma-test-*` — so the sweeper of every
/// suite can attribute its leftovers (v0.6.13, M4; the core's
/// `test_folder_names` walks these sources too). The suites' own
/// `common::test_dir`, built the same way: a binary shares no code with
/// its integration tests.
pub(super) fn test_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* test-only */ "a fresh folder")
}

// --- a loopback server of these tests, answering the same words every time ---

/// What `mint` answers, on the address that was asked: a url with
/// this token.
pub(super) fn mint_on<'a>(token: &'a str) -> impl Fn(SocketAddr) -> String + 'a {
    move |addr: SocketAddr| {
        http(
            "200 OK",
            &format!(r#"{{"url":"http://{addr}/enter?token={token}"}}"#),
        )
    }
}

/// An HTTP/1.1 answer with its body: the connection closes with it.
pub(super) fn http(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// A loopback server of these tests: it answers every request with
/// the same words, and keeps the head of each. Dropping it stops it.
pub(super) struct Canned {
    /// Where it listens.
    pub(super) addr: SocketAddr,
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
    pub(super) fn asked(&self) -> usize {
        self.heads.lock().unwrap(/* t */).len()
    }

    /// How many requests carried this bearer.
    pub(super) fn shown(&self, secret: &str) -> usize {
        let bearer = format!("authorization: bearer {secret}");
        self.heads
            .lock()
            .unwrap(/* t */)
            .iter()
            .filter(|head| head.to_lowercase().contains(&bearer))
            .count()
    }

    /// The head of the last request it took, in lowercase.
    pub(super) fn last(&self) -> String {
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
pub(super) fn try_canned(
    addr: SocketAddr,
    answer: impl Fn(SocketAddr) -> String,
) -> Option<Canned> {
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
pub(super) fn canned(addr: SocketAddr, answer: impl Fn(SocketAddr) -> String) -> Canned {
    try_canned(addr, answer).unwrap(/* t */)
}
