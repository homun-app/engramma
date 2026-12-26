// SPDX-License-Identifier: Apache-2.0

//! v0.7.2: where the binary runs, when it matters — inside WSL, whose
//! browser is Windows's, and on a Windows drive (`/mnt/c`), where the file
//! locks the memory leans on are not reliable. Under WSL it is the Linux
//! binary. Every choice is a pure function of what was read, so the proofs
//! need no WSL; the reading is the thin part around them.
//!
//! The home of the person is read in one place, [`home_dir`]: each system
//! names it with its own variable, and the Windows binary does not follow
//! the one Git Bash leaves behind.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};

/// The page that says how Engramma runs on Windows.
pub const WINDOWS_DOC: &str = "docs/windows.md";

/// The home of the person — where the clients, the services and the memory
/// hang from — as this system names it; `None` when it names none.
///
/// Unix: `$HOME`, when it is set and not empty, as the shell hands it.
/// Windows: `%USERPROFILE%`, when it is set, not empty and absolute. `$HOME`
/// is not read there: Git Bash and the like set it to a path of their own
/// (`/c/Users/…`), which a Windows program takes for a folder of the
/// current drive.
pub fn home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        windows_home(std::env::var_os("USERPROFILE").as_deref(), |home| {
            home.is_absolute()
        })
    } else {
        unix_home(std::env::var_os("HOME").as_deref())
    }
}

/// The Unix rule: `$HOME`, when it is set and not empty.
fn unix_home(home: Option<&OsStr>) -> Option<PathBuf> {
    home.filter(|home| !home.is_empty()).map(PathBuf::from)
}

/// The Windows rule: `%USERPROFILE%` under the same "set and not empty",
/// and absolute — a relative one would spread the memory over whatever
/// folder the command runs in. Whether it is is the system's own answer,
/// handed in, so the rule can be proven on any machine.
fn windows_home(profile: Option<&OsStr>, absolute: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    unix_home(profile).filter(|home| absolute(home))
}

/// The real path of a file, written as other programs take it. On Windows
/// `canonicalize` answers in the long form (`\\?\C:\…`), which many programs
/// a client starts its servers with (`cmd.exe` first) refuse: it is given
/// back in the everyday form when that names the very same file. Elsewhere
/// it is `canonicalize`, unchanged.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    if cfg!(windows) {
        let same = |plain: &Path| std::fs::canonicalize(plain).is_ok_and(|again| again == real);
        if let Some(plain) = real.to_str().and_then(everyday).filter(|plain| same(plain)) {
            return Ok(plain);
        }
    }
    Ok(real)
}

/// The everyday form of a long Windows path: of a drive, or of a share.
fn everyday(long: &str) -> Option<PathBuf> {
    let rest = long.strip_prefix(r"\\?\")?;
    if let Some(share) = rest.strip_prefix(r"UNC\") {
        return Some(PathBuf::from(format!(r"\\{share}")));
    }
    let bytes = rest.as_bytes();
    (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\")
        .then(|| PathBuf::from(rest))
}

/// Inside WSL: the distribution, when WSL names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wsl {
    pub distro: Option<String>,
}

/// Inside WSL? Only Linux can be.
pub fn wsl() -> Option<Wsl> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let osrelease = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok();
    let distro = std::env::var("WSL_DISTRO_NAME").ok();
    wsl_from(osrelease.as_deref(), distro.as_deref())
}

/// WSL's kernels say `microsoft` in their release (WSL2:
/// `…-microsoft-standard-WSL2`, WSL1: `…-Microsoft`); WSL sets
/// `WSL_DISTRO_NAME` in every shell it starts. Either is enough: `sudo`
/// drops the variable, a custom kernel may drop the word.
fn wsl_from(osrelease: Option<&str>, distro: Option<&str>) -> Option<Wsl> {
    let distro = distro.map(str::trim).filter(|d| !d.is_empty());
    let kernel = osrelease.is_some_and(|r| r.to_ascii_lowercase().contains("microsoft"));
    (kernel || distro.is_some()).then(|| Wsl {
        distro: distro.map(str::to_string),
    })
}

/// The programs that may open an address, in the order to try them.
/// Inside WSL the browser is Windows's: `wslview` (wslu) when it is there,
/// else `explorer.exe`, which hands an address to the default browser —
/// and exits with 1 even when it did. Never `cmd.exe /c start`: it reads
/// the `&` and `^` of an address.
fn openers(macos: bool, wsl: bool) -> &'static [&'static str] {
    if macos {
        &["open"]
    } else if wsl {
        &["wslview", "explorer.exe", "xdg-open"]
    } else {
        &["xdg-open"]
    }
}

/// The first opener that is in the PATH; on a plain Linux `xdg-open`
/// whether found or not (spawning it is the test).
fn opener(macos: bool, wsl: bool, found: impl Fn(&str) -> bool) -> Option<&'static str> {
    let all = openers(macos, wsl);
    all.iter()
        .copied()
        .find(|p| found(p))
        .or_else(|| (!wsl).then(|| all[0]))
}

/// Open the browser at an address: started and left alone, best effort —
/// the address is already on stdout — with a thread that waits for the
/// opener so it leaves no zombie behind. Its exit code says nothing
/// (`explorer.exe`). No test reaches it: every test of `app` passes
/// `--no-open`, and a browser opening on the machine that runs the suite
/// would prove nothing.
pub fn open_browser(url: &str) {
    let path: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let inside = wsl().is_some();
    if inside {
        eprintln!(
            "wsl: opening the address in the Windows browser; if it does not load, see {WINDOWS_DOC}"
        );
    }
    let Some(program) = opener(cfg!(target_os = "macos"), inside, |p| {
        crate::connect::executable_in(&path, p).is_some()
    }) else {
        return;
    };
    let Ok(mut child) = Process::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("browser-opener".into())
        .spawn(move || {
            let _ = child.wait();
        });
}

/// Is the path on a Windows drive, as WSL mounts them (`drvfs`, `9p`)?
/// Read from `/proc/self/mounts`; no such file, no.
pub fn on_windows_drive(path: &Path) -> bool {
    let Ok(mounts) = std::fs::read_to_string("/proc/self/mounts") else {
        return false;
    };
    // the folder may not be there yet (`init`): its nearest parent that is
    let full = path
        .ancestors()
        .find_map(|a| std::fs::canonicalize(a).ok().map(|c| (a, c)))
        .map(|(a, c)| c.join(path.strip_prefix(a).unwrap_or(Path::new(""))))
        .unwrap_or_else(|| crate::connect::absolute(path));
    windows_drive_in(&mounts, &full)
}

/// The mount a path is on — the one with the longest mount point that
/// holds it — is a Windows drive. Mount points escape their spaces and
/// tabs as octal (`\040`).
fn windows_drive_in(mounts: &str, path: &Path) -> bool {
    mounts
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let _device = fields.next()?;
            let point = PathBuf::from(unescape(fields.next()?));
            let kind = fields.next()?;
            Some((point, kind))
        })
        .filter(|(point, _)| path.starts_with(point))
        .max_by_key(|(point, _)| point.components().count())
        .is_some_and(|(_, kind)| matches!(kind, "drvfs" | "9p" | "v9fs"))
}

/// `\040` and its kin back to their characters.
fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut rest = field;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 1..i + 4);
        match code.and_then(|c| u8::from_str_radix(c, 8).ok()) {
            Some(b) => {
                out.push(char::from(b));
                rest = &rest[i + 4..];
            }
            None => {
                out.push('\\');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A line on stderr when the memory is on a Windows drive: it goes on,
/// it is said. Never on stdout — `mcp` speaks JSON-RPC there.
pub fn warn_if_on_windows_drive(root: &Path) {
    if on_windows_drive(root) {
        eprintln!(
            "warning: the memory is on a Windows drive ({}): file locks are not reliable there; keep it in the Linux home (see {WINDOWS_DOC})",
            root.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_is_known_by_its_kernel_or_by_its_variable() {
        assert_eq!(
            wsl_from(Some("5.15.167.4-microsoft-standard-WSL2\n"), Some("Ubuntu")),
            Some(Wsl {
                distro: Some("Ubuntu".into())
            })
        );
        // WSL1, and a shell under sudo that lost the variable
        assert_eq!(
            wsl_from(Some("4.4.0-19041-Microsoft"), None),
            Some(Wsl { distro: None })
        );
        assert_eq!(wsl_from(Some("6.8.0-49-generic"), None), None);
        assert_eq!(wsl_from(None, None), None);
        assert_eq!(wsl_from(Some("6.8.0-49-generic"), Some("  ")), None);
        assert_eq!(
            wsl_from(None, Some("Debian")),
            Some(Wsl {
                distro: Some("Debian".into())
            })
        );
    }

    #[test]
    fn the_browser_of_wsl_is_the_windows_one() {
        let only = |names: &'static [&'static str]| move |p: &str| names.contains(&p);
        assert_eq!(opener(true, false, only(&[])), Some("open"));
        assert_eq!(opener(false, false, only(&["xdg-open"])), Some("xdg-open"));
        // a plain Linux tries xdg-open even when the PATH does not show it
        assert_eq!(opener(false, false, only(&[])), Some("xdg-open"));
        assert_eq!(
            opener(false, true, only(&["wslview", "explorer.exe", "xdg-open"])),
            Some("wslview")
        );
        assert_eq!(
            opener(false, true, only(&["explorer.exe", "xdg-open"])),
            Some("explorer.exe")
        );
        assert_eq!(opener(false, true, only(&["xdg-open"])), Some("xdg-open"));
        // inside WSL with nothing to open with: nothing is tried
        assert_eq!(opener(false, true, only(&[])), None);
        assert!(!openers(false, true).iter().any(|p| p.contains("cmd")));
    }

    const MOUNTS: &str = "\
none /mnt/wsl tmpfs rw,relatime 0 0
/dev/sdc / ext4 rw,relatime,discard,errors=remount-ro,data=ordered 0 0
C:\\134 /mnt/c 9p rw,noatime,dirsync,aname=drvfs;path=C:\\;uid=1000;gid=1000 0 0
D:\\134 /mnt/d drvfs rw,noatime 0 0
none /mnt/c/memories/claudio/linux\\040disk ext4 rw 0 0
";

    #[test]
    fn a_windows_drive_is_the_mount_that_holds_the_path() {
        let on = |p: &str| windows_drive_in(MOUNTS, Path::new(p));
        assert!(on("/mnt/c/memories/claudio/.engramma"));
        assert!(on("/mnt/d/memory"));
        assert!(on("/mnt/c"));
        assert!(!on("/home/claudio/.engramma"));
        // the longest mount point wins, and its escaped space is a space
        assert!(!on("/mnt/c/memories/claudio/linux disk/.engramma"));
        // a name that only starts like a mount point is not under it
        assert!(!on("/mnt/cache/.engramma"));
        assert!(!windows_drive_in("", Path::new("/mnt/c/x")));
    }

    #[test]
    fn the_escapes_of_a_mount_point_are_read_back() {
        assert_eq!(unescape("/mnt/a\\040b\\011c"), "/mnt/a b\tc");
        assert_eq!(unescape("/plain"), "/plain");
        assert_eq!(unescape("/odd\\9"), "/odd\\9");
    }

    #[test]
    fn a_long_windows_path_has_an_everyday_form() {
        let plain = |long: &str| everyday(long).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(
            plain(r"\\?\C:\Users\you\engramma.exe").as_deref(),
            Some(r"C:\Users\you\engramma.exe")
        );
        assert_eq!(
            plain(r"\\?\UNC\nas\tools\engramma.exe").as_deref(),
            Some(r"\\nas\tools\engramma.exe")
        );
        assert_eq!(plain(r"\\?\Volume{b75e2c83}\engramma.exe"), None);
        assert_eq!(plain(r"C:\Users\you"), None, "already everyday");
        assert_eq!(plain("/usr/local/bin/engramma"), None);
    }

    // The home is a pure function of what the environment holds: nothing
    // here reads or sets a variable of the process.

    #[test]
    fn on_unix_the_home_is_home_set_and_not_empty() {
        let home = |value: &str| unix_home(Some(OsStr::new(value)));
        assert_eq!(home("/home/you"), Some(PathBuf::from("/home/you")));
        // as the shell hands it: neither resolved nor required to be absolute
        assert_eq!(home("elsewhere/you"), Some(PathBuf::from("elsewhere/you")));
        assert_eq!(home(""), None, "set and empty names no home");
        assert_eq!(unix_home(None), None, "unset names no home");
    }

    #[test]
    fn on_windows_the_home_is_the_profile_absolute_or_nothing() {
        // A stand-in for the system's own answer, on a machine that is not
        // Windows: absolute is from the root of a drive, or of a share.
        let windows = |path: &Path| {
            let text = path.as_os_str().to_string_lossy();
            let bytes = text.as_bytes();
            (bytes.len() >= 3 && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/'))
                || text.starts_with(r"\\")
        };
        let profile = |value: &str| windows_home(Some(OsStr::new(value)), windows);
        assert_eq!(
            profile(r"C:\Users\you"),
            Some(PathBuf::from(r"C:\Users\you"))
        );
        assert_eq!(profile(r"\\nas\you"), Some(PathBuf::from(r"\\nas\you")));
        assert_eq!(profile(r".\you"), None, "relative: no home");
        assert_eq!(
            profile("/c/Users/you"),
            None,
            "the path Git Bash writes is absolute nowhere on Windows"
        );
        assert_eq!(profile(""), None, "set and empty names no home");
        assert_eq!(windows_home(None, windows), None, "unset names no home");
    }
}
