// SPDX-License-Identifier: Apache-2.0

//! A pseudo-terminal, for the proofs that `connect` asks before it writes.
//! The CLI runs with a pty as stdin, stdout and stderr — and as its
//! controlling terminal, as a terminal window gives — and the test types
//! into it and reads what it draws. `on_stderr` puts the terminal on
//! stderr alone and a pipe on stdout (v0.7.0.1): the proof that the notice
//! of an update goes to one stream and never to the other.
//!
//! A key is typed only when the CLI is ready to read one: a prompt that
//! reads keys puts the terminal in raw mode (no echo), and puts it back
//! around the question. The test waits for that, not for a while — on a
//! loaded machine, with the suite at the lowest priority, a fixed pause
//! is a coin toss.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub struct Pty {
    master: File,
    child: Child,
    out: Arc<Mutex<Vec<u8>>>,
    stop: Arc<AtomicBool>,
    reader: Option<JoinHandle<()>>,
    /// stdout when it is a pipe — the terminal is stderr's alone
    /// ([`Pty::on_stderr`]); drained as it fills.
    stdout: Option<JoinHandle<Vec<u8>>>,
}

/// A run under a terminal, ended: how, what the terminal showed, and what
/// stdout carried when it was a pipe of its own.
pub struct Ended {
    pub status: ExitStatus,
    pub terminal: String,
    pub stdout: Vec<u8>,
}

impl Ended {
    /// stdout as text.
    pub fn said(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

/// The request of `ioctl` that makes a terminal the controlling one, in
/// the width `ioctl` takes: an `u32` on macOS, a `c_ulong` elsewhere.
#[cfg(target_os = "macos")]
fn tiocsctty() -> libc::c_ulong {
    u64::from(libc::TIOCSCTTY)
}

#[cfg(not(target_os = "macos"))]
fn tiocsctty() -> libc::c_ulong {
    libc::TIOCSCTTY
}

enum PtyMode {
    All,
    StderrAlone,
    PipedStdout,
}

impl Pty {
    /// Run `cmd` under a terminal.
    pub fn spawn(cmd: &mut Command) -> Self {
        Self::start(cmd, PtyMode::All)
    }

    /// Run `cmd` with stderr on a terminal and stdout on a pipe (stdin is
    /// nothing): the proof that a word goes to one stream and not to the
    /// other.
    pub fn on_stderr(cmd: &mut Command) -> Self {
        Self::start(cmd, PtyMode::StderrAlone)
    }

    /// Run `cmd` with stdin and stderr on a terminal and stdout on a pipe:
    /// interactive prompts work on stderr while stdout can be verified clean.
    pub fn with_piped_stdout(cmd: &mut Command) -> Self {
        Self::start(cmd, PtyMode::PipedStdout)
    }

    fn start(cmd: &mut Command, mode: PtyMode) -> Self {
        let mut master: RawFd = 0;
        let mut slave: RawFd = 0;
        let mut size = libc::winsize {
            ws_row: 40,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: two fresh descriptors out, nothing to own on the way in
        let rc = unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                // a raw pointer: macOS asks `*mut winsize`, Linux `*const`
                std::ptr::addr_of_mut!(size),
            )
        };
        assert_eq!(rc, 0, "openpty");
        // SAFETY: both were just created by openpty and are owned from here on
        let (master, slave) = unsafe { (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        match mode {
            PtyMode::StderrAlone => {
                cmd.stdin(Stdio::null()).stdout(Stdio::piped());
            }
            PtyMode::PipedStdout => {
                let stdin = Stdio::from(slave.try_clone().expect(/* t */ "the slave, twice"));
                cmd.stdin(stdin).stdout(Stdio::piped());
            }
            PtyMode::All => {
                let stdin = Stdio::from(slave.try_clone().expect(/* t */ "the slave, twice"));
                let stdout = Stdio::from(slave.try_clone().expect(/* t */ "the slave, twice"));
                cmd.stdin(stdin).stdout(stdout);
            }
        }
        cmd.stderr(Stdio::from(slave));
        // SAFETY: between fork and exec, in the child alone: a session of
        // its own, and the pty as its controlling terminal (what /dev/tty
        // resolves to) — as forkpty(3) does it. On the descriptor that
        // carries the terminal: stdin, or stderr when the terminal is
        // stderr's alone (stdin is nothing there, and has no ioctl).
        let ctty = match mode {
            PtyMode::StderrAlone => libc::STDERR_FILENO,
            PtyMode::All | PtyMode::PipedStdout => libc::STDIN_FILENO,
        };
        unsafe {
            cmd.pre_exec(move || {
                libc::setsid();
                if libc::ioctl(ctty, tiocsctty(), 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let mut child = cmd.spawn().expect(/* t */ "the CLI runs under a terminal");
        // a stdout that is a pipe is drained as it fills: a lot of output
        // would otherwise wait for a reader that only comes when it ends
        let stdout = child.stdout.take().map(|mut pipe| {
            std::thread::spawn(move || {
                use std::io::Read as _;
                let mut buf = Vec::new();
                let _ = pipe.read_to_end(&mut buf);
                buf
            })
        });
        let out = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let mut master = master.try_clone().expect(/* t */ "the master, twice");
            let out = Arc::clone(&out);
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                use std::io::Read as _;
                let mut buf = [0_u8; 4096];
                while !stop.load(Ordering::Relaxed) {
                    match master.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => out
                            .lock()
                            .expect(/* t */ "the output")
                            .extend_from_slice(&buf[..n]),
                    }
                }
            })
        };
        Self {
            master,
            child,
            out,
            stop,
            reader: Some(reader),
            stdout,
        }
    }

    /// Type into the terminal.
    pub fn send(&mut self, keys: &[u8]) {
        self.master.write_all(keys).expect(/* t */ "the keys");
        self.master.flush().ok();
    }

    /// What the terminal shows so far.
    pub fn output(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().expect(/* t */ "the output")).into_owned()
    }

    /// Wait until the terminal shows `pattern`; back comes everything it
    /// shows then. A deadline, so a prompt that never comes fails the test
    /// instead of hanging the suite.
    pub fn wait_for(&self, pattern: &str, timeout: Duration) -> String {
        self.until(
            |out| out.contains(pattern),
            timeout,
            || format!("the terminal never showed {pattern:?}"),
        );
        self.output()
    }

    /// Wait until the terminal is in raw mode: the CLI is reading a key.
    /// Raw means no echo — a key typed before is echoed and lost to the
    /// question.
    pub fn wait_for_a_key_read(&self, timeout: Duration) {
        // SAFETY: tcgetattr writes a termios where there is room for one
        self.until(
            |_| unsafe {
                let mut t: libc::termios = std::mem::zeroed();
                libc::tcgetattr(self.master.as_raw_fd(), &mut t) == 0 && t.c_lflag & libc::ECHO == 0
            },
            timeout,
            || "the CLI never came to read a key".to_string(),
        );
    }

    fn until(&self, done: impl Fn(&str) -> bool, timeout: Duration, what: impl Fn() -> String) {
        let start = Instant::now();
        loop {
            let out = self.output();
            if done(&out) {
                return;
            }
            assert!(
                start.elapsed() < timeout,
                "{}; the terminal shows:\n{}",
                what(),
                out.escape_debug()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Wait for the CLI to end (killed past the deadline), then for the
    /// terminal to drain: its exit and everything it showed.
    pub fn finish(self) -> (ExitStatus, String) {
        let ended = self.ended(false);
        (ended.status, ended.terminal)
    }

    /// As [`Pty::finish`], with what stdout carried when it was a pipe of
    /// its own ([`Pty::on_stderr`]); empty when the terminal carried it too.
    pub fn finish_both(self) -> Ended {
        self.ended(false)
    }

    /// Stop the CLI — a server that would not end on its own — and drain
    /// the terminal.
    pub fn stop(self) -> Ended {
        self.ended(true)
    }

    fn ended(mut self, kill: bool) -> Ended {
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = self.child.try_wait().expect(/* t */ "the child") {
                break status;
            }
            if kill {
                let _ = self.child.kill();
                break self.child.wait().expect(/* t */ "the child, stopped");
            }
            if Instant::now() > deadline {
                let _ = self.child.kill();
                let out = self.output();
                panic!(
                    "the CLI did not end; the terminal shows:\n{}",
                    out.escape_debug()
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        // the child is gone: its side of the pty closes, the reader meets EOF
        if let Some(reader) = self.reader.take() {
            let until = Instant::now() + Duration::from_secs(5);
            while !reader.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            self.stop.store(true, Ordering::Relaxed);
        }
        let stdout = self
            .stdout
            .take()
            .and_then(|drain| drain.join().ok())
            .unwrap_or_default();
        Ended {
            status,
            terminal: self.output(),
            stdout,
        }
    }
}

impl Drop for Pty {
    /// A proof that ends before the CLI does — a deadline, a panic — takes
    /// the CLI with it: no proof leaves an `engramma` behind, waiting on a
    /// terminal nobody holds.
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Does the output carry a colour? An SGR sequence (`ESC [ … m`): the
/// cursor codes a terminal UI uses to redraw are not colours.
pub fn has_color(out: &str) -> bool {
    let b = out.as_bytes();
    for i in 0..b.len() {
        if b[i] == 0x1b && i + 1 < b.len() && b[i + 1] == b'[' {
            let mut j = i + 2;
            while j < b.len() && !(0x40..=0x7e).contains(&b[j]) {
                j += 1;
            }
            if j < b.len() && b[j] == b'm' {
                return true;
            }
        }
    }
    false
}
