// SPDX-License-Identifier: Apache-2.0

//! v0.7.1-a: what this computer is called, as `capabilities` says it —
//! the name this device holds in the root's device list, else the
//! computer's own name. A lookup never gives a root an identity: no list
//! and no key are created to answer it.

use std::path::Path;

use engramma_sync::device::DeviceKey;
use engramma_sync::registry::DeviceRegistry;

/// What `capabilities` calls this computer: the name this device holds
/// in the root's device list, when the root has one and says a name;
/// else the computer's own name; if that is empty too, "this device".
pub(super) fn device_label(root: &Path) -> String {
    if let Some(name) = name_in_the_list(root) {
        return name;
    }
    let name = hostname();
    if name.is_empty() {
        "this device".to_string()
    } else {
        name
    }
}

/// The name this device holds in the root's device list — `None` when
/// the root has no list, or no key, or no name for it. Nothing is created
/// to answer: a lookup never gives a root an identity, so the two files
/// are looked for first — opening a registry creates one, and loading a
/// key mints one.
fn name_in_the_list(root: &Path) -> Option<String> {
    if !root.join("devices.db").is_file() || !root.join("device.key").is_file() {
        return None;
    }
    // the key is there: it is only read
    let key = DeviceKey::load_or_create(root).ok()?;
    let registry = DeviceRegistry::open(root).ok()?;
    registry
        .live_members()
        .ok()?
        .into_iter()
        .find(|member| member.device == key.device_id())
        .map(|member| member.name)
        .filter(|name| !name.trim().is_empty())
}

/// The computer's own name, as `gethostname` says it on Unix and
/// `%COMPUTERNAME%` says it on Windows, trimmed: empty when it cannot be
/// read.
fn hostname() -> String {
    #[cfg(unix)]
    {
        // the longest name a system takes (256 on macOS), and its end mark
        let mut name = [0_u8; 257];
        // SAFETY: `gethostname` writes at most the length it is given, and
        // reads nothing else.
        if unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len()) } != 0 {
            return String::new();
        }
        let end = name
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name.len());
        String::from_utf8_lossy(&name[..end]).trim().to_string()
    }
    #[cfg(not(unix))]
    {
        std::env::var_os("COMPUTERNAME")
            .and_then(|name| name.into_string().ok())
            .map(|name| name.trim().to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testkit::test_dir;
    use super::*;

    /// A fresh root.
    fn root() -> tempfile::TempDir {
        test_dir()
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
}
