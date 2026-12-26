// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: the folder a person hands over, and the files directly in
//! it — on every system.
//!
//! A permission is given on a FOLDER, not on a path: the folder is known by
//! its [`Identity`], and a file is opened by its name INSIDE the folder that
//! is held open, never by a path walked again. Between the look and the
//! reading nobody can put another folder, or a link, in the way.
//!
//! On Unix that is `openat` with `O_NOFOLLOW`. On Windows it is
//! `NtCreateFile` under the handle of the folder; the file is first looked
//! at without following it, then opened as any program would — so a file
//! OneDrive keeps in the cloud is fetched — and the two must be the same
//! object.
//!
//! `tests/delivery.rs` includes this file: it is tested by itself, on every
//! system.

use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Which object of which volume. The names are those the sources saved
/// before Windows have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Identity {
    dev: u64,
    ino: u64,
    /// The high half of the 128 bits ReFS names a file with; on a Windows
    /// drive that has only 64 (FAT), the birth of the file. 0 elsewhere.
    #[serde(default, skip_serializing_if = "is_zero")]
    ino_high: u64,
}

#[expect(clippy::trivially_copy_pass_by_ref)] // serde's own signature
fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Identity {
    pub(crate) fn same_volume(&self, other: &Self) -> bool {
        self.dev == other.dev
    }
}

/// What the system says of an open file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) identity: Identity,
    /// Neither a folder, nor a device, nor a pipe.
    pub(crate) regular: bool,
    /// The names it has.
    pub(crate) links: u64,
    pub(crate) len: u64,
    /// Moves when the file is written. On Windows it is the time of the last
    /// write alone: the time of change moves by itself too, when an antivirus
    /// marks the file or OneDrive fetches it.
    pub(crate) stamp: (i64, i64),
}

pub(crate) fn facts(file: &File) -> io::Result<Facts> {
    imp::facts(file)
}

/// The bytes this user may still write on the volume of a folder.
pub(crate) fn available(folder: &Path) -> io::Result<u128> {
    imp::available(folder)
}

/// Why a file is not handed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// It is not there, or it is not a file of this folder and only of it.
    Denied,
    /// Another program holds it open for writing (Windows).
    #[cfg_attr(not(windows), expect(dead_code))]
    Busy,
}

/// The folder, held open.
#[derive(Debug)]
pub(crate) struct Folder {
    handle: File,
    path: PathBuf,
    identity: Identity,
}

impl Folder {
    /// The folder itself: a link to one is refused.
    ///
    /// # Errors
    /// When it is not there, is not a folder, or cannot be told from others.
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        let (handle, identity) = imp::folder(path)?;
        Ok(Self {
            handle,
            path: path.to_owned(),
            identity,
        })
    }

    pub(crate) fn identity(&self) -> Identity {
        self.identity
    }

    /// A file directly in the folder, for reading. A link, a folder, a
    /// device and a file with a second name are refused; on Windows also a
    /// hidden one, and one asked for by a name that is not quite its own
    /// (its short form, other capitals).
    pub(crate) fn file(&self, name: &str) -> Result<File, Refusal> {
        if !direct(name) {
            return Err(Refusal::Denied);
        }
        let file = imp::file(&self.handle, name)?;
        let facts = facts(&file).map_err(|_| Refusal::Denied)?;
        if self.takes(&facts) {
            Ok(file)
        } else {
            Err(Refusal::Denied)
        }
    }

    /// Whether [`Folder::file`] would take this one, and its length. It is
    /// not read.
    pub(crate) fn look(&self, name: &str) -> Option<u64> {
        if !direct(name) {
            return None;
        }
        let facts = imp::look(&self.handle, &self.path, name).ok()?;
        self.takes(&facts).then_some(facts.len)
    }

    fn takes(&self, facts: &Facts) -> bool {
        facts.regular && facts.links == 1 && facts.identity.same_volume(&self.identity)
    }
}

/// One name, not a road.
fn direct(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\', ':', '\0'])
}

#[cfg(unix)]
mod imp {
    use super::{Facts, Identity, Refusal};
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::fd::{AsRawFd as _, FromRawFd as _};
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
    use std::path::Path;

    fn of(meta: &Metadata) -> Facts {
        Facts {
            identity: Identity {
                dev: meta.dev(),
                ino: meta.ino(),
                ino_high: 0,
            },
            regular: meta.is_file(),
            links: meta.nlink(),
            len: meta.len(),
            stamp: (meta.ctime(), meta.ctime_nsec()),
        }
    }

    pub(super) fn facts(file: &File) -> io::Result<Facts> {
        Ok(of(&file.metadata()?))
    }

    pub(super) fn folder(path: &Path) -> io::Result<(File, Identity)> {
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let identity = facts(&dir)?.identity;
        Ok((dir, identity))
    }

    pub(super) fn file(dir: &File, name: &str) -> Result<File, Refusal> {
        let name = std::ffi::CString::new(name).map_err(|_| Refusal::Denied)?;
        // SAFETY: the live directory descriptor and NUL-terminated single
        // component outlive openat. Only take ownership of a successful fd.
        let fd = unsafe {
            libc::openat(
                dir.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY
                    | libc::O_CLOEXEC
                    | libc::O_NOFOLLOW
                    | libc::O_NONBLOCK
                    | libc::O_NOCTTY,
            )
        };
        if fd < 0 {
            return Err(Refusal::Denied);
        }
        // SAFETY: the fresh descriptor has no other owner.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    /// By its path: an answer for a list, not a right to read.
    pub(super) fn look(_dir: &File, path: &Path, name: &str) -> io::Result<Facts> {
        Ok(of(&path.join(name).symlink_metadata()?))
    }

    pub(super) fn available(folder: &Path) -> io::Result<u128> {
        let dir = File::open(folder)?;
        let mut stats = std::mem::MaybeUninit::uninit();
        // SAFETY: dir stays open and fstatvfs initializes stats on success.
        unsafe {
            if libc::fstatvfs(dir.as_raw_fd(), stats.as_mut_ptr()) != 0 {
                return Err(io::Error::last_os_error());
            }
            let s = stats.assume_init();
            Ok(u128::from(s.f_bavail) * u128::from(s.f_frsize))
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{Facts, Identity, Refusal};
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
    use std::path::Path;
    use std::ptr::{null, null_mut};

    use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
    use windows_sys::Wdk::Storage::FileSystem::{
        FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT,
        NTCREATEFILE_CREATE_OPTIONS, NtCreateFile,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_SHARING_VIOLATION, HANDLE, RtlNtStatusToDosError, UNICODE_STRING,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_TAG_INFO, FILE_BASIC_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_ID_INFO,
        FILE_INFO_BY_HANDLE_CLASS, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_TYPE_DISK,
        FileAttributeTagInfo, FileBasicInfo, FileIdInfo, FileStandardInfo, GetDiskFreeSpaceExW,
        GetFileInformationByHandle, GetFileInformationByHandleEx, GetFileType,
        GetFinalPathNameByHandleW, SYNCHRONIZE, VOLUME_NAME_NONE,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

    const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    /// `IO_REPARSE_TAG_CLOUD` to `IO_REPARSE_TAG_CLOUD_F`: a file or a
    /// folder a sync engine (OneDrive) keeps, not a road to another place.
    const CLOUD: u32 = 0x9000_001A;
    const CLOUD_FAMILY: u32 = 0xFFFF_0FFF;
    /// `IO_REPARSE_TAG_DEDUP`: a plain file whose bytes Windows Server keeps
    /// once for many.
    const DEDUP: u32 = 0x8000_0013;

    fn refused(why: &'static str) -> io::Error {
        io::Error::new(io::ErrorKind::InvalidInput, why)
    }

    fn handle(file: &File) -> HANDLE {
        file.as_raw_handle().cast()
    }

    /// One of the fixed answers of `GetFileInformationByHandleEx`.
    ///
    /// # Safety
    /// `T` must be the structure the system writes for `class`.
    unsafe fn ask<T: Default>(file: &File, class: FILE_INFO_BY_HANDLE_CLASS) -> io::Result<T> {
        let mut out = T::default();
        // SAFETY: the handle is open for as long as `file` is, and the
        // buffer is `out`, as long as said and of the type of the class.
        let done = unsafe {
            GetFileInformationByHandleEx(
                handle(file),
                class,
                (&raw mut out).cast::<c_void>(),
                size_of::<T>() as u32,
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(out)
    }

    /// The 128 bits of NTFS and ReFS. Where the drive does not keep them
    /// (FAT, exFAT, older shares), the 64 of before with the birth of the
    /// file: there they are a place on the disk, which a new file can take.
    /// A drive that gives none tells no file from another: refused — but the
    /// root of a FAT drive has none by rule, and its volume says it all.
    fn identity(file: &File) -> io::Result<Identity> {
        // SAFETY: `FileIdInfo` writes a `FILE_ID_INFO`.
        let (found, known) = if let Ok(id) = unsafe { ask::<FILE_ID_INFO>(file, FileIdInfo) } {
            let whole = u128::from_le_bytes(id.FileId.Identifier);
            let found = Identity {
                dev: id.VolumeSerialNumber,
                ino: whole as u64,
                ino_high: (whole >> 64) as u64,
            };
            (found, !matches!(whole, 0 | u128::MAX))
        } else {
            let mut old = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: the handle is open and `old` is written only here.
            if unsafe { GetFileInformationByHandle(handle(file), &mut old) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let both = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
            let ino = both(old.nFileIndexHigh, old.nFileIndexLow);
            let born = old.ftCreationTime;
            let found = Identity {
                dev: u64::from(old.dwVolumeSerialNumber),
                ino,
                ino_high: both(born.dwHighDateTime, born.dwLowDateTime),
            };
            (found, !matches!(ino, 0 | u64::MAX))
        };
        if !known && own_path(file)? != [u16::from(b'\\')] {
            return Err(refused("this drive does not tell its files apart"));
        }
        Ok(found)
    }

    /// The path the system has for an open file, from the root of its volume.
    fn own_path(file: &File) -> io::Result<Vec<u16>> {
        // the longest path the system has
        let mut path = vec![0_u16; 32768];
        // SAFETY: the handle is open and the buffer as long as said.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                handle(file),
                path.as_mut_ptr(),
                path.len() as u32,
                VOLUME_NAME_NONE,
            )
        } as usize;
        if length == 0 {
            return Err(io::Error::last_os_error());
        }
        if length >= path.len() {
            return Err(refused("too long"));
        }
        path.truncate(length);
        Ok(path)
    }

    pub(super) fn facts(file: &File) -> io::Result<Facts> {
        // SAFETY: each class writes the structure named beside it.
        let (standard, basic) = unsafe {
            (
                ask::<FILE_STANDARD_INFO>(file, FileStandardInfo)?,
                ask::<FILE_BASIC_INFO>(file, FileBasicInfo)?,
            )
        };
        // SAFETY: the handle is open.
        let disk = unsafe { GetFileType(handle(file)) } == FILE_TYPE_DISK;
        Ok(Facts {
            identity: identity(file)?,
            regular: disk && !standard.Directory && !standard.DeletePending,
            links: u64::from(standard.NumberOfLinks),
            len: u64::try_from(standard.EndOfFile).map_err(io::Error::other)?,
            stamp: (basic.LastWriteTime, 0),
        })
    }

    /// The attributes of an object opened without following it. A link of
    /// any kind — symbolic, junction, of WSL — is refused.
    fn not_a_link(file: &File) -> io::Result<u32> {
        // SAFETY: `FileBasicInfo` writes a `FILE_BASIC_INFO`.
        let attributes = unsafe { ask::<FILE_BASIC_INFO>(file, FileBasicInfo)? }.FileAttributes;
        // the tag is asked only of what has one: FAT, which has no links,
        // refuses the question itself
        if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            // SAFETY: `FileAttributeTagInfo` writes a `FILE_ATTRIBUTE_TAG_INFO`.
            let seen = unsafe { ask::<FILE_ATTRIBUTE_TAG_INFO>(file, FileAttributeTagInfo)? };
            if seen.ReparseTag & CLOUD_FAMILY != CLOUD && seen.ReparseTag != DEDUP {
                return Err(refused("a link"));
            }
        }
        Ok(attributes)
    }

    pub(super) fn folder(path: &Path) -> io::Result<(File, Identity)> {
        let open = |flags: u32| {
            File::options()
                .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY | SYNCHRONIZE)
                .share_mode(SHARE_ALL)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | flags)
                .open(path)
        };
        let itself = open(FILE_FLAG_OPEN_REPARSE_POINT)?;
        not_a_link(&itself)?;
        let dir = open(0)?;
        let id = identity(&dir)?;
        if id != identity(&itself)? || !dir.metadata()?.is_dir() {
            return Err(refused("not a folder"));
        }
        Ok((dir, id))
    }

    /// One name under the open folder. The kernel takes it as it is: no
    /// `..`, no device names, no drive.
    fn child(
        dir: &File,
        name: &str,
        access: u32,
        share: u32,
        options: NTCREATEFILE_CREATE_OPTIONS,
    ) -> io::Result<File> {
        let mut units: Vec<u16> = name.encode_utf16().collect();
        let bytes = u16::try_from(units.len() * 2).map_err(io::Error::other)?;
        let name = UNICODE_STRING {
            Length: bytes,
            MaximumLength: bytes,
            Buffer: units.as_mut_ptr(),
        };
        let attributes = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: handle(dir),
            ObjectName: &raw const name,
            Attributes: 0,
            SecurityDescriptor: null(),
            SecurityQualityOfService: null(),
        };
        let mut opened: HANDLE = null_mut();
        let mut answer = IO_STATUS_BLOCK::default();
        // SAFETY: the folder is open; the attributes, the name and its units
        // live past the call; the two outputs are written only here.
        let status = unsafe {
            NtCreateFile(
                &mut opened,
                access | SYNCHRONIZE,
                &raw const attributes,
                &mut answer,
                null(),
                0,
                share,
                FILE_OPEN,
                options | FILE_NON_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT,
                null(),
                0,
            )
        };
        if status < 0 {
            // SAFETY: a pure translation of a number.
            let code = unsafe { RtlNtStatusToDosError(status) };
            return Err(io::Error::from_raw_os_error(code.cast_signed()));
        }
        // SAFETY: the call succeeded: the handle is open and nobody else's.
        Ok(unsafe { File::from_raw_handle(opened.cast()) })
    }

    /// The file as it lies in the folder: not followed, not read, and
    /// disturbing nobody. The name must be the very one it has there.
    fn lying(dir: &File, name: &str) -> io::Result<File> {
        let file = child(
            dir,
            name,
            FILE_READ_ATTRIBUTES,
            SHARE_ALL,
            FILE_OPEN_REPARSE_POINT,
        )?;
        if not_a_link(&file)? & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
            return Err(refused("hidden"));
        }
        let path = own_path(&file)?;
        let own = path.rsplit(|&unit| unit == u16::from(b'\\')).next();
        if !own.is_some_and(|own| own.iter().copied().eq(name.encode_utf16())) {
            return Err(refused("another name"));
        }
        Ok(file)
    }

    pub(super) fn look(dir: &File, _path: &Path, name: &str) -> io::Result<Facts> {
        facts(&lying(dir, name)?)
    }

    pub(super) fn file(dir: &File, name: &str) -> Result<File, Refusal> {
        let denied = |_: io::Error| Refusal::Denied;
        let lying = lying(dir, name).map_err(denied)?;
        // Nobody writes in it while it is read: the times of a file held
        // open for writing are not to be trusted. It can still be replaced
        // or deleted — the reading goes on in the one that was opened.
        let file = child(
            dir,
            name,
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_DELETE,
            0,
        )
        .map_err(|e| {
            if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.cast_signed()) {
                Refusal::Busy
            } else {
                Refusal::Denied
            }
        })?;
        if identity(&file).map_err(denied)? != identity(&lying).map_err(denied)? {
            return Err(Refusal::Denied);
        }
        Ok(file)
    }

    pub(super) fn available(folder: &Path) -> io::Result<u128> {
        // a share wants the separator at the end
        let path: Vec<u16> = std::fs::canonicalize(folder)?
            .join("")
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let mut free = 0_u64;
        // SAFETY: the path ends with a NUL; only `free` is written.
        if unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, null_mut(), null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(u128::from(free))
    }
}
