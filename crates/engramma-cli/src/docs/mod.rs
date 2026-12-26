// SPDX-License-Identifier: Apache-2.0

//! Document reading in an isolated child process (DESIGN § 4, stage 2.3).
//!
//! User files are treated as untrusted input: only the hidden subcommand
//! `engramma docs read-child <path> <mime>` opens and parses them. Callers go
//! through [`read_isolated`], which enforces the file-size ceiling before
//! spawning, runs the child at the lowest CPU priority (`nice` 19) in its own
//! process group, caps virtual memory via `RLIMIT_AS` on Linux (2 GiB default;
//! not applied on macOS where `RLIMIT_AS` is unreliable), and kills the entire
//! process group if the time budget (120 s default) expires.
//!
//! On Windows the child has none of that yet: no priority, no memory ceiling,
//! no group of its own — the time budget kills the child alone, and whatever
//! it started may stay. The places are marked `WINDOWS-JOB`.

pub(crate) mod cli;
pub(crate) mod ingest;
pub(crate) mod ocr;

use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use engramma_docs::{
    DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_PAGES, ReadDocument, ReadError, read_with_limits,
};
use serde::{Deserialize, Serialize};

use crate::output::CliError;

/// Default wall-clock timeout for one isolated reader child (120 s).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// Default virtual address-space limit (`RLIMIT_AS`) on Linux (2 GiB).
pub const DEFAULT_MAX_MEMORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Maximum bytes drained from the child's stdout (256 MiB) and stderr (64 KiB)
/// so a malfunctioning child cannot exhaust the parent's memory via pipe output.
const MAX_CHILD_STDOUT_BYTES: usize = 256 * 1024 * 1024;
const MAX_CHILD_STDERR_BYTES: usize = 64 * 1024;

/// Test-only environment variable: when set to a positive number of
/// milliseconds, `engramma docs read-child` sleeps before reading so tests can
/// deterministically exercise the timeout kill path. Compiled only in unit
/// tests or when the `test-docs-sleep` feature is explicitly enabled — never
/// in default or release builds.
#[cfg(any(test, feature = "test-docs-sleep"))]
pub(crate) const TEST_SLEEP_ENV: &str = "ENGRAMMA_TEST_DOCS_SLEEP_MS";

/// Per-file and per-process limits enforced by [`read_isolated`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimits {
    /// Maximum wall-clock duration before killing the child process group.
    pub timeout: Duration,
    /// Virtual memory ceiling (`RLIMIT_AS`) in bytes, enforced on Linux only.
    pub max_memory_bytes: u64,
    /// Maximum input file size in bytes (checked before spawning the child).
    pub max_file_bytes: u64,
    /// Maximum number of pages (PDF) or slides (PPTX).
    pub max_pages: u32,
}

impl Default for ReadLimits {
    fn default() -> Self {
        Self {
            timeout: DEFAULT_TIMEOUT,
            max_memory_bytes: DEFAULT_MAX_MEMORY_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_pages: DEFAULT_MAX_PAGES,
        }
    }
}

/// Structured error envelope printed on stderr by `engramma docs read-child`
/// so [`read_isolated`] preserves exact [`ReadError`] variants across the
/// process boundary.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ChildErrorEnvelope {
    Unsupported { mime: String },
    FileTooLarge { size: u64, max: u64 },
    TooManyPages { pages: u32, max: u32 },
    Malformed { message: String },
    Io { message: String },
}

impl ChildErrorEnvelope {
    fn from_read_error(err: &ReadError) -> Self {
        match err {
            ReadError::Unsupported(mime) => Self::Unsupported { mime: mime.clone() },
            ReadError::FileTooLarge { size, max } => Self::FileTooLarge {
                size: *size,
                max: *max,
            },
            ReadError::TooManyPages { pages, max } => Self::TooManyPages {
                pages: *pages,
                max: *max,
            },
            ReadError::Malformed(message) => Self::Malformed {
                message: message.clone(),
            },
            ReadError::Io(e) => Self::Io {
                message: e.to_string(),
            },
            other => Self::Malformed {
                message: other.to_string(),
            },
        }
    }

    fn into_read_error(self) -> ReadError {
        match self {
            Self::Unsupported { mime } => ReadError::Unsupported(mime),
            Self::FileTooLarge { size, max } => ReadError::FileTooLarge { size, max },
            Self::TooManyPages { pages, max } => ReadError::TooManyPages { pages, max },
            Self::Malformed { message } => ReadError::Malformed(message),
            Self::Io { message } => ReadError::Io(io::Error::other(message)),
        }
    }
}

#[cfg(any(test, feature = "test-docs-sleep"))]
fn test_sleep_ms_from_env() -> Option<u64> {
    parse_test_sleep_ms(std::env::var(TEST_SLEEP_ENV).ok().as_deref())
}

#[cfg(any(test, feature = "test-docs-sleep"))]
fn parse_test_sleep_ms(raw: Option<&str>) -> Option<u64> {
    raw?.trim().parse::<u64>().ok().filter(|&ms| ms > 0)
}

/// Implementation of the hidden subcommand `engramma docs read-child`.
///
/// Reads `path` as `mime`, writes [`ReadDocument`] JSON to stdout, and exits.
/// On error, writes a single-line JSON [`ChildErrorEnvelope`] to stderr and
/// returns a silent non-zero [`CliError`] so stderr stays machine-parseable.
pub(crate) fn run_read_child(
    path: &Path,
    mime: &str,
    max_bytes: u64,
    max_pages: u32,
) -> Result<(), CliError> {
    #[cfg(any(test, feature = "test-docs-sleep"))]
    if let Some(ms) = test_sleep_ms_from_env() {
        std::thread::sleep(Duration::from_millis(ms));
    }

    match read_with_limits(path, mime, max_bytes, max_pages) {
        Ok(doc) => {
            let mut stdout = io::stdout().lock();
            serde_json::to_writer(&mut stdout, &doc)
                .map_err(|e| CliError::internal(format!("serialize read document: {e}")))?;
            stdout
                .write_all(b"\n")
                .map_err(|e| CliError::internal(format!("write read document: {e}")))?;
            stdout
                .flush()
                .map_err(|e| CliError::internal(format!("flush read document: {e}")))?;
            Ok(())
        }
        Err(err) => {
            let env = ChildErrorEnvelope::from_read_error(&err);
            let line = serde_json::to_string(&env).unwrap_or_else(|_| err.to_string());
            eprintln!("{line}");
            // Empty CliError message: `main` prints nothing extra and exits 1.
            Err(CliError {
                code: 1,
                message: String::new(),
            })
        }
    }
}

/// Read `path` inside an isolated `engramma docs read-child` subprocess under
/// `limits`.
///
/// Rejects files larger than `limits.max_file_bytes` before spawning the child.
///
/// # Errors
/// [`ReadError`] on size/page limit violations, unsupported format, timeout,
/// child crash, or malformed document content.
pub fn read_isolated(
    path: &Path,
    mime: &str,
    limits: ReadLimits,
) -> Result<ReadDocument, ReadError> {
    let exe = std::env::current_exe()?;
    read_isolated_with_exe(&exe, path, mime, limits, &[])
}

fn read_isolated_with_exe(
    exe: &Path,
    path: &Path,
    mime: &str,
    limits: ReadLimits,
    extra_env: &[(&str, &str)],
) -> Result<ReadDocument, ReadError> {
    // Enforce the file-size ceiling via stat(2) BEFORE spawning any child.
    let meta = std::fs::metadata(path)?;
    if meta.len() > limits.max_file_bytes {
        return Err(ReadError::FileTooLarge {
            size: meta.len(),
            max: limits.max_file_bytes,
        });
    }

    let mut command = Command::new(exe);
    command
        .arg("docs")
        .arg("read-child")
        .arg("--max-bytes")
        .arg(limits.max_file_bytes.to_string())
        .arg("--max-pages")
        .arg(limits.max_pages.to_string())
        .arg("--")
        .arg(path)
        .arg(mime)
        .env(crate::update::NO_CHECK, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for &(k, v) in extra_env {
        command.env(k, v);
    }

    configure_child_limits(&mut command, limits.max_memory_bytes);

    let mut child = command.spawn()?;
    let pid = child.id();

    let stdout_handle = spawn_bounded_drain(child.stdout.take(), MAX_CHILD_STDOUT_BYTES);
    let stderr_handle = spawn_bounded_drain(child.stderr.take(), MAX_CHILD_STDERR_BYTES);

    let deadline = Instant::now() + limits.timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    kill_child_group(&mut child, pid);
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(ReadError::Timeout {
                        secs: limits.timeout.as_secs().max(1),
                    });
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                kill_child_group(&mut child, pid);
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(ReadError::Io(e));
            }
        }
    };

    let (stdout, stdout_truncated) = stdout_handle.join().unwrap_or_default();
    let (stderr, _) = stderr_handle.join().unwrap_or_default();

    if status.success() {
        if stdout_truncated {
            return Err(ReadError::ChildFailed(format!(
                "reader output exceeded {MAX_CHILD_STDOUT_BYTES} bytes"
            )));
        }
        return serde_json::from_slice::<ReadDocument>(&stdout).map_err(|e| {
            ReadError::ChildFailed(format!("invalid JSON output from reader child: {e}"))
        });
    }

    let stderr_text = String::from_utf8_lossy(&stderr);
    let trimmed = stderr_text.trim();
    if let Ok(env) = serde_json::from_str::<ChildErrorEnvelope>(trimmed) {
        return Err(env.into_read_error());
    }

    let detail = describe_failure(status, trimmed);
    Err(ReadError::ChildFailed(detail))
}

#[cfg(unix)]
fn configure_child_limits(command: &mut Command, max_memory_bytes: u64) {
    use std::os::unix::process::CommandExt;

    // SAFETY: `pre_exec` runs between `fork` and `exec` in the child process.
    // Every call (`setpgid`, `setpriority`, `getrlimit`, `setrlimit`) is
    // async-signal-safe POSIX and only affects the child process.
    unsafe {
        command.pre_exec(move || {
            // Own process group so timeout termination stops the child and any
            // descendants it may spawn.
            let _ = libc::setpgid(0, 0);
            // Lowest CPU scheduling priority (equivalent to `nice -n 19`).
            let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 19);

            // Enforce virtual address-space ceiling on Linux (`RLIMIT_AS`).
            // On macOS `RLIMIT_AS` is unreliable (breaks dyld/allocator mappings),
            // so only the time ceiling is enforced there.
            #[cfg(target_os = "linux")]
            if max_memory_bytes > 0 {
                let mut current = libc::rlimit {
                    rlim_cur: 0,
                    rlim_max: 0,
                };
                if libc::getrlimit(libc::RLIMIT_AS, &mut current) == 0 {
                    let wanted =
                        libc::rlim_t::try_from(max_memory_bytes).unwrap_or(libc::RLIM_INFINITY);
                    let capped = if current.rlim_max == libc::RLIM_INFINITY {
                        wanted
                    } else {
                        wanted.min(current.rlim_max)
                    };
                    let lim = libc::rlimit {
                        rlim_cur: capped,
                        rlim_max: capped,
                    };
                    if libc::setrlimit(libc::RLIMIT_AS, &lim) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
            }
            #[cfg(not(target_os = "linux"))]
            let _ = max_memory_bytes;

            Ok(())
        });
    }
}

#[cfg(not(unix))]
fn configure_child_limits(_command: &mut Command, _max_memory_bytes: u64) {
    // WINDOWS-JOB: no memory ceiling and no group kill yet; stage 2 uses a job object.
}

fn kill_child_group(child: &mut std::process::Child, pid: u32) {
    let _ = child.kill();
    #[cfg(unix)]
    if let Ok(pgid) = i32::try_from(pid)
        && pgid > 0
    {
        // SAFETY: negative pid targets the child's own process group created
        // via `setpgid(0, 0)` in `pre_exec`.
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    {
        // WINDOWS-JOB: no memory ceiling and no group kill yet; stage 2 uses a job object.
        let _ = pid;
    }
    let _ = child.wait();
}

fn spawn_bounded_drain<R: Read + Send + 'static>(
    pipe: Option<R>,
    limit: usize,
) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let Some(mut pipe) = pipe else {
            return (Vec::new(), false);
        };
        let mut buf = Vec::new();
        let mut chunk = [0_u8; 8192];
        let mut truncated = false;
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if buf.len() < limit {
                        let keep = (limit - buf.len()).min(n);
                        buf.extend_from_slice(&chunk[..keep]);
                        if keep < n {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
                Err(_) => break,
            }
        }
        (buf, truncated)
    })
}

fn describe_failure(status: std::process::ExitStatus, stderr: &str) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return if stderr.is_empty() {
                format!("killed by signal {sig}")
            } else {
                format!("killed by signal {sig}: {stderr}")
            };
        }
    }
    match status.code() {
        Some(code) if stderr.is_empty() => format!("exited with status {code}"),
        Some(code) => format!("exited with status {code}: {stderr}"),
        None if stderr.is_empty() => "terminated abnormally".to_string(),
        None => format!("terminated abnormally: {stderr}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn write_exec_script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        fs::write(&path, body).expect(/* t */ "write script");
        #[allow(clippy::permissions_set_readonly_false)]
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect(/* t */ "chmod");
        path
    }

    #[test]
    fn file_over_limit_is_rejected_without_spawning_child() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "tempdir");
        let input = dir.path().join("big.html");
        fs::write(&input, vec![b'a'; 256]).expect(/* t */ "write input");

        let marker = dir.path().join("child-was-spawned");
        let sentinel = write_exec_script(
            dir.path(),
            "sentinel.sh",
            &format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
        );

        let limits = ReadLimits {
            max_file_bytes: 100,
            ..ReadLimits::default()
        };
        let err = read_isolated_with_exe(&sentinel, &input, "text/html", limits, &[]).unwrap_err();
        assert!(
            matches!(
                err,
                ReadError::FileTooLarge {
                    size: 256,
                    max: 100
                }
            ),
            "expected FileTooLarge, got {err:?}"
        );
        assert!(err.to_string().contains("256"));
        assert!(err.to_string().contains("100"));
        assert!(
            !marker.exists(),
            "child must never be spawned when file exceeds max_file_bytes"
        );
    }

    #[test]
    fn timed_out_child_is_killed_and_returns_timeout() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "tempdir");
        let input = dir.path().join("doc.html");
        fs::write(&input, b"<html><body><p>Hello</p></body></html>").expect(/* t */ "write");

        let pid_file = dir.path().join("child.pid");
        let sleeper = write_exec_script(
            dir.path(),
            "sleeper.sh",
            &format!(
                "#!/bin/sh\necho $$ > '{}'\nexec sleep 30\n",
                pid_file.display()
            ),
        );

        let limits = ReadLimits {
            timeout: Duration::from_millis(250),
            ..ReadLimits::default()
        };
        let started = Instant::now();
        let err = read_isolated_with_exe(&sleeper, &input, "text/html", limits, &[]).unwrap_err();
        let elapsed = started.elapsed();

        assert!(
            matches!(err, ReadError::Timeout { .. }),
            "expected Timeout, got {err:?}"
        );
        assert!(err.to_string().contains("timed out"));
        assert!(
            elapsed < Duration::from_secs(5),
            "timeout kill took too long: {elapsed:?}"
        );

        if let Ok(pid_str) = fs::read_to_string(&pid_file)
            && let Ok(pid) = pid_str.trim().parse::<i32>()
        {
            // Give the kernel a brief moment to clear the reaped pid if needed.
            let alive = unsafe { libc::kill(pid, 0) } == 0;
            assert!(!alive, "timed-out child pid {pid} must be dead");
        }
    }

    #[test]
    fn parses_read_document_stdout_and_reconstructs_structured_errors() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "tempdir");
        let input = dir.path().join("ok.html");
        fs::write(&input, b"<p>ok</p>").expect(/* t */ "write");

        let ok_doc = ReadDocument {
            title: Some("Orion".into()),
            lang: Some("en".into()),
            pages: None,
            blocks: Vec::new(),
            pages_without_text: Vec::new(),
            page_kinds: Vec::new(),
            reader: "html-reader@1".into(),
        };
        let ok_json = serde_json::to_string(&ok_doc).expect(/* t */ "json");
        let ok_script = write_exec_script(
            dir.path(),
            "ok.sh",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' '{}'\n",
                ok_json.replace('\'', "'\\''")
            ),
        );
        let got = read_isolated_with_exe(&ok_script, &input, "text/html", ReadLimits::default(), &[])
            .unwrap(/* t */);
        assert_eq!(got, ok_doc);

        let err_env = ChildErrorEnvelope::TooManyPages {
            pages: 2_500,
            max: 2_000,
        };
        let err_json = serde_json::to_string(&err_env).expect(/* t */ "json");
        let err_script = write_exec_script(
            dir.path(),
            "too_many.sh",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' '{}' >&2\nexit 1\n",
                err_json.replace('\'', "'\\''")
            ),
        );
        let err = read_isolated_with_exe(
            &err_script,
            &input,
            "application/pdf",
            ReadLimits::default(),
            &[],
        )
        .unwrap_err();
        assert!(
            matches!(
                err,
                ReadError::TooManyPages {
                    pages: 2_500,
                    max: 2_000
                }
            ),
            "expected TooManyPages, got {err:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn child_runs_at_lowest_nice_priority() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "tempdir");
        let input = dir.path().join("ok.html");
        fs::write(&input, b"<p>ok</p>").expect(/* t */ "write");

        let nice_script = write_exec_script(
            dir.path(),
            "check_nice.sh",
            "#!/bin/sh\nN=$(ps -o nice= -p $$ | tr -d ' ')\nprintf '{\"title\":\"%s\",\"lang\":null,\"pages\":null,\"blocks\":[],\"pages_without_text\":[],\"reader\":\"test\"}\\n' \"$N\"\n",
        );
        let doc = read_isolated_with_exe(
            &nice_script,
            &input,
            "text/html",
            ReadLimits::default(),
            &[],
        )
        .unwrap(/* t */);
        let nice_val: i32 = doc
            .title
            .as_deref()
            .expect(/* t */ "nice title")
            .parse()
            .expect(/* t */ "numeric nice");
        assert!(
            nice_val >= 19,
            "child must run at lowest priority (nice 19), got {nice_val}"
        );
    }

    #[test]
    fn parse_test_sleep_ms_accepts_positive_integers_only() {
        assert_eq!(parse_test_sleep_ms(Some("250")), Some(250));
        assert_eq!(parse_test_sleep_ms(Some(" 42 ")), Some(42));
        assert_eq!(parse_test_sleep_ms(Some("0")), None);
        assert_eq!(parse_test_sleep_ms(Some("-5")), None);
        assert_eq!(parse_test_sleep_ms(Some("abc")), None);
        assert_eq!(parse_test_sleep_ms(None), None);
    }
}
