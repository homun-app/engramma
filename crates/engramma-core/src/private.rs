// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: the files that hold keys are their owner's and nobody
//! else's, on every system.
//!
//! On Unix a new file takes a mode masked by the umask, and a folder hands
//! its children nothing of itself: there [`create_new`] asks for `0600` and
//! [`create_dir_all`] for `0700`, and that is the whole story. On Windows a
//! new file INHERITS the access list of its folder — and in a folder other
//! accounts may read, they may read `device.key`, `grants.db` (it holds the
//! seeds of the tools), `.agent-keys/*`, `serve.json` (the key of `/mint`)
//! and `oauth.db`. The journal `grants.db-journal` adds the folder itself:
//! SQLite creates it, with the mode of the database on Unix and with the
//! list of the FOLDER on Windows. So the root of a memory is made private
//! too ([`prepare_root`]), and what is born in it inherits a private list.
//!
//! A protection that is missing is never pretended. On Windows every
//! creation and every restriction is read back from the system, and where
//! the system does not apply it — FAT, exFAT, some shares — the answer is a
//! refusal in plain words ([`io::ErrorKind::Unsupported`]), never a file
//! left open. On Unix the calls are the ones that were scattered over the
//! crates, gathered here; what they did they still do.

use std::fs::File;
use std::io;
use std::path::Path;

#[cfg(unix)]
mod imp {
    use std::fs::File;
    use std::io;
    use std::path::Path;

    pub fn create_new(path: &Path) -> io::Result<File> {
        use std::os::unix::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)
    }

    pub fn create_dir_all(path: &Path) -> io::Result<()> {
        use std::os::unix::fs::DirBuilderExt as _;
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700).create(path)
    }

    pub fn tighten_file(path: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    pub fn tighten_dir(path: &Path) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
    }

    pub fn prepare_root(root: &Path) -> io::Result<()> {
        std::fs::create_dir_all(root)
    }
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

/// A new file, opened for writing, private from its birth (Unix `0600`).
/// One that is already there is [`io::ErrorKind::AlreadyExists`]: it is
/// never truncated, never rewritten.
///
/// # Errors
///
/// As `std::fs::OpenOptions::create_new`; on Windows also
/// [`io::ErrorKind::Unsupported`] where the drive does not keep the file
/// private — the file is removed first.
pub fn create_new(path: &Path) -> io::Result<File> {
    imp::create_new(path)
}

/// The folders that are missing, private from their birth (Unix `0700`).
/// Those that are there are not touched.
///
/// # Errors
///
/// As `std::fs::create_dir_all`; on Windows also
/// [`io::ErrorKind::Unsupported`] where the drive does not keep a folder it
/// just made private — that folder is removed first.
pub fn create_dir_all(path: &Path) -> io::Result<()> {
    imp::create_dir_all(path)
}

/// An existing file made private. Nothing is written when it already is.
///
/// The file is never opened: on Unix, closing a descriptor of `grants.db`
/// would drop the POSIX locks the process holds on it.
///
/// # Errors
///
/// When the file cannot be read or changed; on Windows also
/// [`io::ErrorKind::Unsupported`] where the drive does not keep it private.
pub fn tighten_file(path: &Path) -> io::Result<()> {
    imp::tighten_file(path)
}

/// An existing folder made private (Unix `0700`), and on Windows what is
/// inside it that inherited loses what it inherited. Nothing is written
/// when it already is.
///
/// # Errors
///
/// When the folder cannot be read or changed; on Windows also
/// [`io::ErrorKind::Unsupported`] where the drive does not keep it private.
pub fn tighten_dir(path: &Path) -> io::Result<()> {
    imp::tighten_dir(path)
}

/// The folder of a memory, before anything is written in it.
///
/// On Unix it is `std::fs::create_dir_all` and nothing more: the mode of a
/// root that is there does not change. On Windows:
///
/// 1. missing — born private ([`create_dir_all`]);
/// 2. there and private — the folder is not touched;
/// 3. there, the user's, not private, and empty or already the root of a
///    memory (its `grants.db`, its `device.key` or a cell is in it) —
///    [`tighten_dir`];
/// 4. there, not private, and somebody else's or holding other things —
///    [`io::ErrorKind::PermissionDenied`], and nothing is touched: other
///    accounts of the computer can open that folder.
///
/// In 2 and 3 the files that hold keys, and what SQLite keeps beside them,
/// are tightened one by one: a list of their own survives the folder's.
///
/// # Errors
///
/// As said above, and as the calls it makes.
pub fn prepare_root(root: &Path) -> io::Result<()> {
    imp::prepare_root(root)
}
