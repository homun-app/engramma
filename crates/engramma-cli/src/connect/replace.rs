// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: a client's file replaced on Windows. A rename would leave
//! the file with the access list of the NEW one: `ReplaceFileW` hands the
//! new file the list, the attributes and the streams of the one it replaces
//! — a configuration its person had closed to others stays closed.

use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_UNABLE_TO_REMOVE_REPLACED,
};
use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;

/// How often a file somebody holds open is tried again, 50 ms apart: the
/// client reading it, an antivirus looking at what was just born.
const TRIES: u32 = 40;

/// `new` takes the place of `old`, which is there. When it cannot, both stay
/// as they were — or, when the system took `old` away and stopped there (its
/// `ERROR_UNABLE_TO_MOVE_REPLACEMENT`), `new` is renamed into the empty
/// place: private, as it was born, rather than no file at all.
pub(super) fn over(old: &Path, new: &Path) -> io::Result<()> {
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (old_name, new_name) = (wide(old), wide(new));
    let mut left = TRIES;
    loop {
        // SAFETY: both names end with a NUL and outlive the call; no copy is
        // asked for, and the two reserved pointers are null as documented.
        let done = unsafe {
            ReplaceFileW(
                old_name.as_ptr(),
                new_name.as_ptr(),
                null(),
                0,
                null_mut(),
                null_mut(),
            )
        };
        if done != 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if !old.try_exists().unwrap_or(true) {
            return std::fs::rename(new, old).map_err(|e| {
                io::Error::new(
                    e.kind(),
                    format!("{e}: what was to be written is whole in {}", new.display()),
                )
            });
        }
        let held = [
            ERROR_ACCESS_DENIED,
            ERROR_SHARING_VIOLATION,
            ERROR_UNABLE_TO_REMOVE_REPLACED,
        ]
        .iter()
        .any(|code| e.raw_os_error() == Some(*code as i32));
        left -= 1;
        if !held || left == 0 {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
