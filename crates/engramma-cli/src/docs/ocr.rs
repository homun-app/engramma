// SPDX-License-Identifier: Apache-2.0

//! On-demand page recognition. Providers never receive a cell or write the index.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use super::{
    DEFAULT_MAX_MEMORY_BYTES, configure_child_limits, kill_child_group, spawn_bounded_drain,
};
use crate::output::CliError;

pub(super) const MAX_TEXT: usize = 128 * 1024;

pub(crate) mod latin;

struct Latin {
    dir: PathBuf,
}
impl Recognizer for Latin {
    fn recognize(&self, image: &Path, cancel: &CancellationToken) -> Result<String, CliError> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("--latin-child")
            .arg(&self.dir)
            .arg(image)
            .env("RAYON_NUM_THREADS", "1");
        run(cmd, cancel)
    }
}
pub(crate) mod components;

trait Recognizer {
    fn recognize(&self, image: &Path, cancel: &CancellationToken) -> Result<String, CliError>;
}

struct Fast {
    data: PathBuf,
}

fn executable(name: &str) -> PathBuf {
    #[cfg(target_os = "macos")]
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let path = Path::new(dir).join(name);
        if path.is_file() {
            return path;
        }
    }
    name.into()
}

fn fast_data(dir: &Path) -> bool {
    components::languages(dir).iter().all(|v| *v)
}

impl Fast {
    fn installed(root: &Path) -> Result<Self, CliError> {
        let mut dirs = vec![root.join("models/tessdata_fast")];
        if components::system_enabled() {
            dirs.extend([
                "/opt/homebrew/share/tessdata".into(),
                "/usr/local/share/tessdata".into(),
                "/usr/share/tesseract-ocr/5/tessdata".into(),
                "/usr/share/tessdata".into(),
            ]);
        }
        let data = dirs
            .into_iter()
            .find(|p| fast_data(p))
            .ok_or_else(|| CliError::usage("Missing Tesseract Fast ita+eng models"))?;
        Ok(Self { data })
    }
}

impl Recognizer for Fast {
    fn recognize(&self, image: &Path, cancel: &CancellationToken) -> Result<String, CliError> {
        let mut cmd = Command::new(executable("tesseract"));
        cmd.arg(image)
            .args(["stdout", "--tessdata-dir"])
            .arg(&self.data)
            .args(["-l", "ita+eng", "--oem", "1", "--psm", "6"])
            .env("OMP_THREAD_LIMIT", "1");
        run(cmd, cancel)
    }
}

fn run(mut cmd: Command, cancel: &CancellationToken) -> Result<String, CliError> {
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    configure_child_limits(&mut cmd, DEFAULT_MAX_MEMORY_BYTES);
    if cancel.is_cancelled() {
        return Err(CliError::usage("OCR cancelled"));
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| CliError::usage(format!("Cannot start {name}")))?;
    let pid = child.id();
    let output = spawn_bounded_drain(child.stdout.take(), MAX_TEXT);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err(CliError::usage(format!("OCR failed in {name}"))),
            Ok(None) if !cancel.is_cancelled() && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40))
            }
            _ => {
                kill_child_group(&mut child, pid);
                return Err(CliError::usage("OCR cancelled or timed out"));
            }
        }
    }
    let (bytes, truncated) = output
        .join()
        .map_err(|_| CliError::internal("OCR output failed"))?;
    if truncated {
        return Err(CliError::usage("OCR page too large"));
    }
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| CliError::usage("Invalid OCR text"))
}

pub(crate) fn preview(
    root: &Path,
    latin: bool,
    pdf: &Path,
    page: u32,
    cancel: &CancellationToken,
) -> Result<String, CliError> {
    if !components::system_enabled() {
        return Err(CliError::usage("System OCR disabled"));
    }
    if latin {
        return recognize_page(
            &Latin {
                dir: components::directory(root)?,
            },
            pdf,
            page,
            cancel,
        );
    }
    let engine = Fast::installed(root)?;
    recognize_page(&engine, pdf, page, cancel)
}

fn recognize_page(
    engine: &dyn Recognizer,
    pdf: &Path,
    page: u32,
    cancel: &CancellationToken,
) -> Result<String, CliError> {
    let tmp = tempfile::tempdir()?;
    let n = page.to_string();
    let mut cmd = Command::new(executable("pdftoppm"));
    cmd.args([
        "-f",
        &n,
        "-l",
        &n,
        "-singlefile",
        "-scale-to",
        "2100",
        "-gray",
    ])
    .arg(pdf.canonicalize()?)
    .arg(tmp.path().join("page"));
    run(cmd, cancel)?;
    engine.recognize(&tmp.path().join("page.pgm"), cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrelated_language_files_are_not_fast() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["ita", "eng"] {
            std::fs::write(dir.path().join(format!("{name}.traineddata")), b"other").unwrap();
        }
        assert!(!fast_data(dir.path()));
    }
    #[test]
    #[ignore = "requires installed Fast ita+eng and pdftoppm"]
    fn fast_reads_fixture_offline() {
        let home = tempfile::tempdir().unwrap();
        let pdf =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../engramma-docs/tests/ocr/scansione.pdf");
        let text = preview(home.path(), false, &pdf, 1, &CancellationToken::new()).unwrap();
        assert!(text.contains("NUVOLA742") && text.contains("13,90"));
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_stops_a_running_child() {
        let cancel = CancellationToken::new();
        let other = cancel.clone();
        let start = Instant::now();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            other.cancel();
        });
        let mut child = Command::new("sleep");
        child.arg("20");
        assert!(run(child, &cancel).is_err());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
