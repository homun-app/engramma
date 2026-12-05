// SPDX-License-Identifier: Apache-2.0

//! A pseudo-terminal, for the proofs that `connect` asks before it writes.
//! The CLI runs with a pty as stdin, stdout and stderr — and as its
//! controlling terminal, as a terminal window gives — and the test types
//! into it and reads what it draws.
//!
//! A key is typed only when the CLI is ready to read one: a prompt that
//! reads keys puts the terminal in raw mode (no echo), and puts it back
//! around the question. The test waits for that, not for a while — on a
//! loaded machine, with the suite at the lowest priority, a fixed pause
//! is a coin toss.

#![allow(dead_code)]

use std::fs::File;
use std::io::{Read, Write};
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

impl Pty {
    /// Run `cmd` under a terminal.
    pub fn spawn(cmd: &mut Command) -> Self {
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
                &mut size,
            )
        };
        assert_eq!(rc, 0, "openpty");
        // SAFETY: both were just created by openpty and are owned from here on
        let (master, slave) = unsafe { (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        let stdin = Stdio::from(slave.try_clone().expect(/* t */ "the slave, twice"));
        let stdout = Stdio::from(slave.try_clone().expect(/* t */ "the slave, twice"));
        cmd.stdin(stdin).stdout(stdout).stderr(Stdio::from(slave));
        // SAFETY: between fork and exec, in the child alone: a session of
        // its own, and the pty as its controlling terminal (what /dev/tty
        // resolves to) — as forkpty(3) does it
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                if libc::ioctl(libc::STDIN_FILENO, tiocsctty(), 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().expect(/* t */ "the CLI runs under a terminal");
        let out = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let mut master = master.try_clone().expect(/* t */ "the master, twice");
            let out = Arc::clone(&out);
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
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
    pub fn finish(mut self) -> (ExitStatus, String) {
        let deadline = Instant::now() + Duration::from_secs(60);
        let status = loop {
            if let Some(status) = self.child.try_wait().expect(/* t */ "the child") {
                break status;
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
        (status, self.output())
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
