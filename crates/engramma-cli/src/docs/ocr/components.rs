// SPDX-License-Identifier: Apache-2.0
//! Fixed, content-pinned OCR components. Never manage system packages.
use super::{CliError, Fast, Path, executable};
use ring::digest::{SHA256, digest};
use std::{
    fs,
    io::{Read, Write},
    time::Duration,
};

struct Asset {
    name: &'static str,
    url: &'static str,
    size: u64,
    sha: &'static str,
}
const FILES: [Asset; 3] = [
    Asset {
        name: "core.js",
        size: 3899472,
        sha: "c58b46a4c796c0b8afccf77591d5b875b6896b45d402bbce8caa6f5362447b38",
        url: "https://cdn.jsdelivr.net/npm/tesseract.js-core@7.0.0/tesseract-core-simd-lstm.wasm.js",
    },
    Asset {
        name: "ita.traineddata",
        size: 2701314,
        sha: "b8f89e1e785118dac4d51ae042c029a64edb5c3ee42ef73027a6d412748d8827",
        url: "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0/ita.traineddata",
    },
    Asset {
        name: "eng.traineddata",
        size: 4113088,
        sha: "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
        url: "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0/eng.traineddata",
    },
];

const LATIN: [Asset; 2] = [
    Asset {
        name: "ch_PP-OCRv5_det_mobile.onnx",
        size: 4819576,
        sha: "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
        url: "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5/det/ch_PP-OCRv5_det_mobile.onnx",
    },
    Asset {
        name: "latin_PP-OCRv5_rec_mobile.onnx",
        size: 7904513,
        sha: "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a",
        url: "https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5/rec/latin_PP-OCRv5_rec_mobile.onnx",
    },
];
const SLANET: Asset = Asset {
    name: "sla.onnx",
    size: 7782138,
    sha: "7790c0c13ce064782c9d22ebeb16b4da8216f83d3ba576da962c106ef58386da",
    url: "https://huggingface.co/PaddlePaddle/SLANet_plus_onnx/resolve/7dbe640e127602bf506815e822c09758de73c482/inference.onnx",
};
const SLANET_OBJECT: &str = "https://us.aws.cdn.hf.co/xet-bridge-us/6a155284b9ac2c3e706e7932/c56ca8284fe4fc7929f65513fa245b24153a261b758d55b1c32ed84c70ca32f6";

pub(crate) fn structure_model(dir: &Path) -> Option<Vec<u8>> {
    SLANET.read(dir)
}
pub(super) fn latin_model(dir: &Path, recognition: bool) -> Option<Vec<u8>> {
    LATIN[usize::from(recognition)].read(dir)
}
impl Asset {
    fn valid(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size
            && digest(&SHA256, bytes)
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                == self.sha
    }

    fn read(&self, dir: &Path) -> Option<Vec<u8>> {
        let path = dir.join(self.name);
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() != self.size {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(self.size + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        self.valid(&bytes).then_some(bytes)
    }

    fn download(&self) -> Result<Vec<u8>, CliError> {
        let fetch = |url: &str| {
            ureq::get(url)
                .config()
                .max_redirects(0)
                .timeout_global(Some(Duration::from_secs(30)))
                .build()
                .call()
                .map_err(|_| CliError::usage(format!("Download failed ({})", self.name)))
        };
        let mut response = fetch(self.url)?;
        // No arbitrary redirects. ModelScope and Hugging Face sign expiring URLs for the pinned object.
        if response.status().is_redirection() {
            let path = if self.url == SLANET.url {
                SLANET_OBJECT.to_owned()
            } else if self.url.starts_with("https://www.modelscope.cn/") {
                let hash = self.sha;
                format!(
                    "https://cdn-lfs-cn-1.modelscope.cn/prod/lfs-objects/{}/{}/{}",
                    &hash[..2],
                    &hash[2..4],
                    &hash[4..]
                )
            } else {
                return Err(CliError::usage("Unexpected redirect"));
            };
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .filter(|url| url.split('?').next() == Some(path.as_str()))
                .ok_or_else(|| CliError::usage("Unexpected model host or object"))?;
            response = fetch(location)?;
        }
        if response.status() != 200 {
            return Err(CliError::usage("Unexpected model response"));
        }
        let mut bytes = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(self.size + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CliError::usage("Incomplete download"))?;
        if !self.valid(&bytes) {
            return Err(CliError::usage(format!("Invalid SHA-256 ({})", self.name)));
        }
        Ok(bytes)
    }
}

pub(super) fn languages(dir: &Path) -> [bool; 2] {
    [FILES[1].read(dir).is_some(), FILES[2].read(dir).is_some()]
}

pub(super) fn system_enabled() -> bool {
    std::env::var_os("ENGRAMMA_NO_SYSTEM_OCR").is_none()
}

#[derive(serde::Deserialize, utoipa::ToSchema, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(crate) enum OcrAction {
    Verify,
    InstallSlanet,
    RemoveSlanet,
    InstallLatin,
    Latin,
    RemoveLatin,
    Install,
    Browser,
    Native,
    Disable,
    Remove,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub(crate) struct OcrStatus {
    mode: String,
    slanet: bool,
    slanet_managed: bool,
    latin_detector: bool,
    latin_recognizer: bool,
    latin_managed: bool,
    core: bool,
    ita: bool,
    eng: bool,
    managed: bool,
    tesseract: bool,
    poppler: bool,
    native_languages: bool,
    threads: usize,
    ram_mib: Option<u64>,
    free_mib: Option<u64>,
    pressure: Option<bool>,
}

/// What this machine has, for the status (`OcrStatus`): the RAM, the free
/// space under `root`, and the memory pressure. Read on Unix alone.
#[cfg(unix)]
fn resources(root: &Path) -> (Option<u64>, Option<u64>, Option<bool>) {
    let free = std::ffi::CString::new(root.as_os_str().as_encoded_bytes())
        .ok()
        .and_then(|path| {
            let mut stats = std::mem::MaybeUninit::uninit();
            // SAFETY: path is NUL terminated, statvfs initializes stats on success.
            unsafe {
                if libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) != 0 {
                    return None;
                }
                let s = stats.assume_init();
                Some((u128::from(s.f_bavail) * u128::from(s.f_frsize) / 1048576) as u64)
            }
        });
    #[cfg(target_os = "macos")]
    {
        fn sys(name: &std::ffi::CStr) -> Option<u64> {
            let mut value = 0u64;
            let mut len = 8;
            // SAFETY: the two numeric sysctls write at most eight bytes on little endian Macs.
            let rc = unsafe {
                libc::sysctlbyname(
                    name.as_ptr(),
                    (&raw mut value).cast(),
                    &mut len,
                    std::ptr::null_mut(),
                    0,
                )
            };
            (rc == 0).then_some(value)
        }
        (
            sys(c"hw.memsize").map(|v| v / 1048576),
            free,
            sys(c"kern.memorystatus_vm_pressure_level").map(|v| v > 1),
        )
    }
    #[cfg(target_os = "linux")]
    {
        let mem = fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let ram = mem.lines().find_map(|l| {
            l.strip_prefix("MemTotal:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        });
        let pressure = fs::read_to_string("/proc/pressure/memory")
            .ok()
            .and_then(|s| {
                s.split_once("full avg10=")?
                    .1
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()
            })
            .map(|n| n > 0.);
        (ram.map(|kb| kb / 1024), free, pressure)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    (None, free, None)
}

/// Off Unix nothing is read: the three are unknown there. They are the
/// words of the status alone — no check leans on them.
#[cfg(not(unix))]
fn resources(_root: &Path) -> (Option<u64>, Option<u64>, Option<bool>) {
    (None, None, None)
}

fn available(name: &str) -> bool {
    if !system_enabled() {
        return false;
    }
    let exe = executable(name);
    let test = |p: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        {
            p.is_file()
        }
    };
    if exe.is_absolute() {
        return test(&exe);
    }
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|p| test(&p.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))))
}

pub(crate) fn directory(root: &Path) -> Result<std::path::PathBuf, CliError> {
    let dir = root.join("ocr-fast-v1");
    if dir.is_symlink() {
        return Err(CliError::usage("Invalid OCR directory"));
    }
    Ok(dir)
}

fn mode(dir: &Path) -> Result<String, CliError> {
    let path = dir.join("mode");
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok("native".into()),
        Ok(meta) if meta.is_file() && meta.len() <= 7 => {}
        _ => return Err(CliError::usage("Invalid OCR preference")),
    }
    let mut value = String::new();
    fs::File::open(path)?.take(8).read_to_string(&mut value)?;
    match value.as_str() {
        "latin" | "browser" | "native" | "off" => Ok(value),
        _ => Err(CliError::usage("Invalid OCR preference")),
    }
}

pub(crate) fn selected(root: &Path) -> Result<String, CliError> {
    match mode(&directory(root)?)?.as_str() {
        s @ ("browser" | "native" | "latin") => Ok(s.into()),
        _ => Err(CliError::usage("OCR disabled")),
    }
}

pub(crate) fn asset(root: &Path, name: &str) -> Result<Vec<u8>, CliError> {
    let dir = directory(root)?;
    if selected(root)? == "browser"
        && let Some(data) = FILES
            .iter()
            .find(|f| f.name == name)
            .and_then(|f| f.read(&dir))
    {
        return Ok(data);
    }
    Err(CliError::usage("Unavailable or damaged OCR component"))
}

fn save(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), CliError> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.persist(dir.join(name)).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn manage(root: &Path, action: OcrAction) -> Result<OcrStatus, CliError> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK
        .try_lock()
        .map_err(|_| CliError::usage("OCR setup busy"))?;
    manage_locked(root, action)
}
fn manage_locked(root: &Path, action: OcrAction) -> Result<OcrStatus, CliError> {
    use OcrAction::*;
    let dir = directory(root)?;
    if action != Verify {
        fs::create_dir_all(&dir)?;
        let files: &[Asset] = match action {
            InstallSlanet | RemoveSlanet => std::slice::from_ref(&SLANET),
            InstallLatin | Latin | RemoveLatin => &LATIN,
            _ => &FILES,
        };
        if matches!(action, InstallLatin | Latin) && !available("pdftoppm") {
            return Err(CliError::usage("Missing pdftoppm"));
        }
        if matches!(action, Install | InstallLatin | InstallSlanet) {
            for file in files {
                if file.read(&dir).is_none() {
                    save(&dir, file.name, &file.download()?)?;
                }
            }
        }
        if matches!(
            action,
            Install | Browser | InstallLatin | Latin | InstallSlanet
        ) && files.iter().any(|f| f.read(&dir).is_none())
        {
            return Err(CliError::usage("Incomplete OCR installation"));
        }
        if action == Native
            && !(available("tesseract") && available("pdftoppm") && Fast::installed(root).is_ok())
        {
            return Err(CliError::usage("Missing system OCR components"));
        }
        let change = match action {
            InstallSlanet | RemoveSlanet => false,
            Remove => matches!(mode(&dir).as_deref(), Ok("browser")),
            RemoveLatin => matches!(mode(&dir).as_deref(), Ok("latin")),
            _ => true,
        };
        if change {
            save(
                &dir,
                "mode",
                match action {
                    Install | Browser => b"browser",
                    Native => b"native",
                    InstallLatin | Latin => b"latin",
                    _ => b"off",
                },
            )?;
        }
        if matches!(action, Remove | RemoveLatin | RemoveSlanet) {
            for file in files {
                if let Err(e) = fs::remove_file(dir.join(file.name))
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(e.into());
                }
            }
        }
    }
    let (ram_mib, free_mib, pressure) = resources(root);
    let [ita, eng] = languages(&dir);
    Ok(OcrStatus {
        mode: mode(&dir).unwrap_or_else(|_| "invalid".into()),
        slanet: structure_model(&dir).is_some(),
        slanet_managed: dir.join(SLANET.name).symlink_metadata().is_ok(),
        latin_detector: LATIN[0].read(&dir).is_some(),
        latin_recognizer: LATIN[1].read(&dir).is_some(),
        latin_managed: LATIN.iter().any(|f| dir.join(f.name).exists()),
        core: FILES[0].read(&dir).is_some(),
        ita,
        eng,
        managed: FILES.iter().any(|f| dir.join(f.name).exists()),
        tesseract: available("tesseract"),
        poppler: available("pdftoppm"),
        native_languages: Fast::installed(root).is_ok(),
        threads: std::thread::available_parallelism().map_or(1, usize::from),
        ram_mib,
        free_mib,
        pressure,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_never_activates_and_removal_is_scoped() {
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let root = tmp.path();
        assert!(!manage_locked(root, OcrAction::Verify).unwrap().managed);
        manage_locked(root, OcrAction::Disable).unwrap();
        let dir = directory(root).unwrap();
        fs::write(dir.join("core.js"), vec![0; FILES[0].size as usize]).unwrap();
        fs::write(dir.join("other"), "safe").unwrap();
        assert!(manage_locked(root, OcrAction::Browser).is_err());
        assert!(selected(root).is_err());
        assert!(asset(root, "../other").is_err());
        assert!(!manage_locked(root, OcrAction::Remove).unwrap().managed);
        assert!(dir.join("other").exists());
    }
    #[test]
    fn slanet_is_optional_and_removal_preserves_mode_and_siblings() {
        use OcrAction::*;
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let root = tmp.path();
        let dir = directory(root).unwrap();
        assert!(!manage_locked(root, Verify).unwrap().slanet_managed);
        assert!(!dir.exists());
        manage_locked(root, Disable).unwrap();
        for mode in ["off", "latin", "browser", "native"] {
            save(&dir, "mode", mode.as_bytes()).unwrap();
            save(&dir, SLANET.name, &vec![0; SLANET.size as usize]).unwrap();
            save(&dir, LATIN[0].name, b"latin").unwrap();
            save(&dir, FILES[0].name, b"fast").unwrap();
            let s = manage_locked(root, Verify).unwrap();
            assert!(s.slanet_managed && !s.slanet);
            assert!(asset(root, SLANET.name).is_err());
            let s = manage_locked(root, RemoveSlanet).unwrap();
            assert!(!s.slanet_managed && !s.slanet && s.latin_managed && s.managed);
            assert_eq!(s.mode, mode);
        }
    }

    #[test]
    fn latin_is_independent() {
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let root = tmp.path();
        manage_locked(root, OcrAction::Disable).unwrap();
        let dir = directory(root).unwrap();
        save(&dir, "mode", b"latin").unwrap();
        save(&dir, LATIN[0].name, b"bad").unwrap();
        assert!(manage_locked(root, OcrAction::Latin).is_err());
        assert!(asset(root, LATIN[0].name).is_err());
        let s = manage_locked(root, OcrAction::Remove).unwrap();
        assert_eq!(s.mode, "latin");
        assert!(s.latin_managed && !s.latin_detector);
        let s = manage_locked(root, OcrAction::RemoveLatin).unwrap();
        assert!(!s.latin_managed);
        assert_eq!(s.mode, "off");
    }
    #[cfg(unix)]
    #[test]
    fn refuse_redirected_directory() {
        let tmp = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap();
        let root = tmp.path();
        std::os::unix::fs::symlink(root, directory(root).unwrap()).unwrap();
        assert!(manage_locked(root, OcrAction::Remove).is_err());
    }
}
