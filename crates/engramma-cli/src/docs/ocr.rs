// SPDX-License-Identifier: Apache-2.0

//! On-demand page recognition. Providers never receive a cell or write the index.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;

use super::{DEFAULT_MAX_MEMORY_BYTES, spawn_bounded_drain};
use crate::contained::{Contained, Limits};
use crate::output::CliError;

pub(super) const MAX_TEXT: usize = 128 * 1024;

pub(crate) mod latin;

#[derive(Clone, Copy, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Structure {
    Lines,
    Slanet,
}
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum GridSource {
    Lines,
    Slanet,
    Aligned,
    Sparse,
}

struct Latin {
    table: Option<Structure>,
    dir: PathBuf,
}
impl Recognizer for Latin {
    fn recognize(&self, image: &Path, cancel: &CancellationToken) -> Result<String, CliError> {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("--latin-child")
            .arg(&self.dir)
            .arg(image)
            .env("RAYON_NUM_THREADS", "1")
            .env("RTEN_NUM_THREADS", "1");
        if let Some(engine) = self.table {
            cmd.arg(match engine {
                Structure::Lines => "--grid",
                Structure::Slanet => "--slanet",
            });
        }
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
    if cancel.is_cancelled() {
        return Err(CliError::usage("OCR cancelled"));
    }
    let limits = Limits {
        memory: DEFAULT_MAX_MEMORY_BYTES,
        lowest: true,
    };
    let mut held = Contained::spawn(&mut cmd, limits)
        .map_err(|_| CliError::usage(format!("Cannot start {name}")))?;
    let output = spawn_bounded_drain(held.child().stdout.take(), MAX_TEXT);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match held.child().try_wait() {
            // whatever it left behind goes too: it would hold the pipe open
            Ok(Some(status)) => {
                held.stop();
                if status.success() {
                    break;
                }
                return Err(CliError::usage(format!("OCR failed in {name}")));
            }
            Ok(None) if !cancel.is_cancelled() && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(40))
            }
            _ => {
                held.stop();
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
    table: Option<Structure>,
    pdf: &Path,
    page: u32,
    region: Option<[f64; 4]>,
    cancel: &CancellationToken,
) -> Result<String, CliError> {
    if !components::system_enabled() {
        return Err(CliError::usage("System OCR disabled"));
    }
    if latin {
        return recognize_page(
            &Latin {
                table,
                dir: components::directory(root)?,
            },
            pdf,
            page,
            region,
            cancel,
        );
    }
    let engine = Fast::installed(root)?;
    recognize_page(&engine, pdf, page, region, cancel)
}

fn recognize_page(
    engine: &dyn Recognizer,
    pdf: &Path,
    page: u32,
    region: Option<[f64; 4]>,
    cancel: &CancellationToken,
) -> Result<String, CliError> {
    let tmp = tempfile::Builder::new().prefix("engramma-ocr-").tempdir()?;
    let n = page.to_string();
    let mut cmd = Command::new(executable("pdftoppm"));
    if region.is_some() {
        cmd.arg("-cropbox");
    }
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
    let path = tmp.path().join("page.pgm");
    if let Some(bounds) = region {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(&path)?
            .take(4_411_000)
            .read_to_end(&mut bytes)?;
        std::fs::write(&path, crop_region(&bytes, bounds)?)?;
    }
    engine.recognize(&path, cancel)
}

pub(super) fn validate_region(bounds: [f64; 4]) -> Result<[f64; 4], CliError> {
    let [x, y, r, b] = engramma_core::docs::round_bbox(bounds);
    if !bounds.iter().all(|v| (0.0..=1.0).contains(v)) || x >= r || y >= b {
        return Err(CliError::usage("Invalid OCR region"));
    }
    Ok([x, y, r, b])
}

// Only the binary 8-bit PGM emitted by our pdftoppm invocation.
fn pgm(bytes: &[u8]) -> anyhow::Result<(usize, usize, &[u8])> {
    use anyhow::{Context, ensure};
    let mut lines = bytes.splitn(4, |b| *b == b'\n');
    ensure!(lines.next() == Some(b"P5".as_slice()));
    let (w, h) = std::str::from_utf8(lines.next().context("size")?)?
        .split_once(' ')
        .context("dimensions")?;
    let (w, h) = (w.parse::<usize>()?, h.parse::<usize>()?);
    ensure!((1..=2100).contains(&w) && (1..=2100).contains(&h));
    ensure!(lines.next() == Some(b"255".as_slice()));
    let data = lines.next().context("pixels")?;
    ensure!(data.len() == w * h);
    Ok((w, h, data))
}

// Keep the entire selection, including whitespace and borders. Poppler has
// already applied CropBox and Rotate. Use the actual raster dimensions.
fn crop_region(bytes: &[u8], [x, y, r, b]: [f64; 4]) -> Result<Vec<u8>, CliError> {
    let (w, h, pixels) = pgm(bytes).map_err(|_| CliError::usage("Invalid OCR raster"))?;
    let left = (x * w as f64).floor() as usize;
    let top = (y * h as f64).floor() as usize;
    let right = (r * w as f64).ceil() as usize;
    let bottom = (b * h as f64).ceil() as usize;
    let mut out = format!("P5\n{} {}\n255\n", right - left, bottom - top).into_bytes();
    for row in pixels.chunks_exact(w).take(bottom).skip(top) {
        out.extend_from_slice(&row[left..right]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn region_keeps_outer_pixels_and_rejects_bad_bounds() {
        let pgm = b"P5\n4 3\n255\nabcdefghijkl";
        assert_eq!(
            crop_region(pgm, [0.3, 0.4, 0.7, 1.]).unwrap(),
            b"P5\n2 2\n255\nfgjk"
        );
        for bad in [
            [-0.1, 0., 1., 1.],
            [0., 0., 1., 1.1],
            [0.2, 0., 0.1, 1.],
            [0., 0., 1., 0.00001],
        ] {
            assert!(validate_region(bad).is_err());
        }
    }
    #[test]
    fn unrelated_language_files_are_not_fast() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        for name in ["ita", "eng"] {
            std::fs::write(dir.path().join(format!("{name}.traineddata")), b"other").unwrap();
        }
        assert!(!fast_data(dir.path()));
    }
    #[test]
    #[ignore = "requires installed Fast ita+eng and pdftoppm"]
    fn fast_reads_fixture_offline() {
        let home = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let pdf =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../engramma-docs/tests/ocr/scansione.pdf");
        let text = preview(
            home.path(),
            false,
            None,
            &pdf,
            1,
            None,
            &CancellationToken::new(),
        )
        .unwrap();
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
        let why = run(child, &cancel).unwrap_err();
        assert!(why.message.contains("cancelled"), "{}", why.message);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
