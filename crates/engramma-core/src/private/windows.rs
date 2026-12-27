// SPDX-License-Identifier: Apache-2.0

//! The Windows half of [`super`]. Every file and folder is born
//! with an access list of its own: the user owns it, the user and SYSTEM
//! have all of it, nobody else is named, and nothing is inherited (`D:P`).
//! After a birth and after a restriction the list is read back from the
//! system — a drive that does not keep it gets its file back and a refusal.
//!
//! The accounts a private object may name are the user, SYSTEM,
//! Administrators, and two that stand for whoever CREATES or OWNS the
//! object (`CREATOR OWNER`, `OWNER RIGHTS`): what `0700` leaves to root on
//! Unix. Any other account, an entry this code cannot read, or no list at
//! all — which is open to everybody — says "not private".

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{self, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, GetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation,
    GetLengthSid, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation,
    IsValidSid, IsWellKnownSid, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser, WELL_KNOWN_SID_TYPE,
    WinBuiltinAdministratorsSid, WinCreatorOwnerRightsSid, WinCreatorOwnerSid, WinLocalSystemSid,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, READ_CONTROL,
};
use windows_sys::Win32::System::SystemServices::{ACCESS_ALLOWED_ACE_TYPE, ACCESS_DENIED_ACE_TYPE};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::core::BOOL;

/// File or folder: the same list, with or without the flags that hand it
/// down to the children.
#[derive(Clone, Copy)]
enum Kind {
    File,
    Folder,
}

/// SYSTEM and Administrators.
const ACCOUNTS: [WELL_KNOWN_SID_TYPE; 2] = [WinLocalSystemSid, WinBuiltinAdministratorsSid];
/// `CREATOR OWNER` and `OWNER RIGHTS`: whoever creates a child, or owns the
/// object — never another account.
const STAND_INS: [WELL_KNOWN_SID_TYPE; 2] = [WinCreatorOwnerSid, WinCreatorOwnerRightsSid];

/// A handle the system opened: `CloseHandle` takes it back, on every road
/// out of a function.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is one the system gave open, and this value
        // alone holds it.
        unsafe { CloseHandle(self.0) };
    }
}

/// What the system handed back: memory of the process, which `LocalFree`
/// takes back.
struct Allocated(PSECURITY_DESCRIPTOR);

impl Drop for Allocated {
    fn drop(&mut self) {
        // SAFETY: the pointer is what the system allocated for this value,
        // which alone holds it.
        unsafe { LocalFree(self.0) };
    }
}

/// A text the system wrote: as [`Allocated`].
struct Text(*mut u16);

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: the pointer is what the system allocated for this value,
        // which alone holds it.
        unsafe { LocalFree(self.0.cast()) };
    }
}

/// The account this process runs as: its SID, copied out of the token into
/// memory aligned as the system's own.
struct Sid([usize; 12]);

impl Sid {
    fn as_ptr(&self) -> PSID {
        self.0.as_ptr().cast_mut().cast()
    }
}

/// A SID as text (`S-1-5-21-…`): what the list of a birth is written with.
fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: `sid` is a valid SID; `text` is written only here.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let text = Text(text);
    // SAFETY: the system wrote a NUL-terminated string: the scan reads up
    // to that NUL and no further.
    let length = unsafe {
        let mut length = 0_usize;
        while *text.0.add(length) != 0 {
            length += 1;
        }
        length
    };
    // SAFETY: `length` units precede the NUL and are initialized.
    let units = unsafe { std::slice::from_raw_parts(text.0, length) };
    Ok(String::from_utf16_lossy(units))
}

fn user_sid() -> io::Result<Sid> {
    let mut raw: HANDLE = null_mut();
    // SAFETY: the pseudo-handle of the current process is valid for as long
    // as the process lives and is never closed; `raw` is written only here.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Handle(raw);
    // `TOKEN_USER` is a pointer and a `u32`; its SID follows it at once.
    // Sixteen words are past the longest SID either needs.
    let mut buffer = [0_usize; 16];
    let mut needed = 0_u32;
    // SAFETY: the buffer is as long as said; `needed` is written only here.
    if unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            size_of_val(&buffer) as u32,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: on success the buffer holds a `TOKEN_USER`, whose `Sid`
    // points into the same buffer.
    let sid = unsafe { ptr::addr_of!((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid).read() };
    if sid.is_null() {
        return Err(io::Error::other("the token names no account"));
    }
    // SAFETY: that pointer is the token's SID, valid.
    let length = unsafe { GetLengthSid(sid) } as usize;
    if length > size_of::<[usize; 12]>() || length > SECURITY_MAX_SID_SIZE as usize {
        return Err(io::Error::other("the account's SID is longer than any"));
    }
    let mut owned = Sid([0; 12]);
    // SAFETY: `length` bytes are read from the valid SID and written into
    // the 96 bytes of `owned`, which does not overlap it.
    unsafe {
        ptr::copy_nonoverlapping(sid.cast::<u8>(), owned.0.as_mut_ptr().cast::<u8>(), length);
    }
    Ok(owned)
}

/// The list of a private object, as the system builds it from SDDL: the
/// user owns it (`O:`), nothing is inherited (`D:P`), and the user and
/// SYSTEM have everything (`FA`) — on a folder for the children too
/// (`OICI`). The owner is named at the birth: in an elevated process the
/// default owner is Administrators, not the user.
fn descriptor(kind: Kind, user: &Sid) -> io::Result<Allocated> {
    let sid = sid_text(user.as_ptr())?;
    let text = match kind {
        Kind::File => format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)"),
        Kind::Folder => format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)"),
    };
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut raw: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `wide` is NUL-terminated and of the revision named; `raw` is
    // written only here.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            wide.as_ptr(),
            SDDL_REVISION_1,
            &mut raw,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(Allocated(raw))
}

/// The list inside a descriptor the system built.
fn list_of(descriptor: &Allocated) -> io::Result<*mut ACL> {
    let mut present: BOOL = 0;
    let mut list: *mut ACL = null_mut();
    let mut defaulted: BOOL = 0;
    // SAFETY: the descriptor is the system's, self-relative; the three
    // outputs are written only here.
    if unsafe { GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut list, &mut defaulted) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    if present == 0 || list.is_null() {
        return Err(io::Error::other("the descriptor holds no access list"));
    }
    Ok(list)
}

/// What a birth is given: the list, and the attributes that name it —
/// kept alive together. The list is read through the pointer the
/// attributes hold, never by name.
struct Birth {
    attributes: SECURITY_ATTRIBUTES,
    _descriptor: Allocated,
}

impl Birth {
    fn of(kind: Kind) -> io::Result<Self> {
        let descriptor = descriptor(kind, &user_sid()?)?;
        Ok(Self {
            attributes: SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: 0,
            },
            _descriptor: descriptor,
        })
    }

    /// What `CreateFileW` and `CreateDirectoryW` take.
    fn as_ptr(&self) -> *const SECURITY_ATTRIBUTES {
        &self.attributes
    }
}

/// `.` and `..` resolved as the Win32 layer does before it opens a path:
/// the long form takes them literally.
fn plain(full: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in full.components() {
        match part {
            Component::CurDir => {}
            // at the root of a drive or of a share there is no parent, and
            // `pop` leaves the root where it is
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The path as Win32 takes it: absolute — in the everyday form, which the
/// words of a refusal name — and then the long one (`\\?\` on a drive,
/// `\\?\UNC\` on a share), which does not stop at 260 characters, with a
/// NUL after it.
fn wide(path: &Path) -> io::Result<(PathBuf, Vec<u16>)> {
    if path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err(invalid("a path holding a NUL character"));
    }
    let full = std::path::absolute(path)?;
    let prefix = match full.components().next() {
        Some(Component::Prefix(prefix)) => prefix.kind(),
        _ => return Err(invalid("not a path of a drive or of a share")),
    };
    let plain = plain(&full);
    let units = plain.as_os_str().encode_wide();
    let mut name: Vec<u16> = match prefix {
        // the long form already: taken as it is
        Prefix::Verbatim(_) | Prefix::VerbatimDisk(_) | Prefix::VerbatimUNC(_, _) => {
            full.as_os_str().encode_wide().collect()
        }
        Prefix::Disk(_) => r"\\?\".encode_utf16().chain(units).collect(),
        Prefix::UNC(_, _) => r"\\?\UNC\".encode_utf16().chain(units.skip(2)).collect(),
        // a device, not a file
        _ => return Err(invalid("a device path names no file")),
    };
    name.push(0);
    Ok((full, name))
}

/// A path Win32 would not open as this file.
fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

/// The user's own account, SYSTEM or Administrators.
fn trusted(sid: PSID, user: &Sid) -> bool {
    // SAFETY: both SIDs are valid — one copied from the token, one inside
    // a list the system keeps.
    unsafe {
        EqualSid(sid, user.as_ptr()) != 0
            || ACCOUNTS
                .iter()
                .any(|&well_known| IsWellKnownSid(sid, well_known) != 0)
    }
}

/// Whoever creates a child, or owns the object.
fn stand_in(sid: PSID) -> bool {
    // SAFETY: the SID is valid — it is inside a list the system keeps.
    unsafe {
        STAND_INS
            .iter()
            .any(|&well_known| IsWellKnownSid(sid, well_known) != 0)
    }
}

/// What the system answers about an object.
#[derive(Clone, Copy, Default)]
struct Look {
    /// Its owner is one of the trusted accounts.
    ours: bool,
    /// It has a list, and nobody else is granted anything in it.
    closed: bool,
    /// An entry of that list goes to the files AND the folders born inside:
    /// without one a child takes the default list of whoever creates it.
    handed_down: bool,
}

impl Look {
    /// Private to its owner — and, a folder, so is what is born in it.
    fn private(self, kind: Kind) -> bool {
        self.ours && self.closed && (matches!(kind, Kind::File) || self.handed_down)
    }
}

/// The path, asked by name.
fn is_private(path: &Path, kind: Kind) -> io::Result<bool> {
    Ok(look(path)?.private(kind))
}

/// An object, asked by name.
fn look(path: &Path) -> io::Result<Look> {
    let (_, name) = wide(path)?;
    let mut raw: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `name` is a NUL-terminated path; only the descriptor is asked
    // for, and `raw` is written only here.
    let code = unsafe {
        GetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut raw,
        )
    };
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    judge(&Allocated(raw))
}

/// A file just born, asked through its own handle: a name could already be
/// another file's.
fn look_at(file: &File) -> io::Result<Look> {
    let mut raw: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: the handle is the file's, open with `READ_CONTROL`; only the
    // descriptor is asked for, and `raw` is written only here.
    let code = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            &mut raw,
        )
    };
    if code != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    judge(&Allocated(raw))
}

/// Who owns it, and whom its list names. No list at all is open to
/// everybody. Refusals give nobody anything and are skipped. Inherit-only
/// entries count: on a folder they decide for the children. An entry of a
/// kind this code does not read is not closed.
fn judge(descriptor: &Allocated) -> io::Result<Look> {
    let mut look = Look::default();
    let user = user_sid()?;
    let mut owner: PSID = null_mut();
    let mut present: BOOL = 0;
    let mut list: *mut ACL = null_mut();
    let mut defaulted: BOOL = 0;
    // SAFETY: the descriptor is the system's; the outputs are written only
    // here.
    unsafe {
        if GetSecurityDescriptorOwner(descriptor.0, &mut owner, &mut defaulted) == 0
            || GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut list, &mut defaulted) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    look.ours = !owner.is_null() && trusted(owner, &user);
    if present == 0 || list.is_null() {
        return Ok(look);
    }
    let mut size = ACL_SIZE_INFORMATION {
        AceCount: 0,
        AclBytesInUse: 0,
        AclBytesFree: 0,
    };
    // SAFETY: `list` is the list of a valid descriptor; the structure is
    // written in full.
    if unsafe {
        GetAclInformation(
            list,
            (&mut size as *mut ACL_SIZE_INFORMATION).cast::<c_void>(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // in an allowed entry the SID begins after the header and the mask, AT
    // `SidStart`: that field is the SID's own first four bytes, so the size
    // of the structure would count them twice
    let offset = std::mem::offset_of!(ACCESS_ALLOWED_ACE, SidStart);
    for index in 0..size.AceCount {
        let mut entry: *mut c_void = null_mut();
        // SAFETY: `index` is below the count the list declares; `entry` is
        // written only here.
        if unsafe { GetAce(list, index, &mut entry) } == 0 || entry.is_null() {
            return Err(io::Error::other(
                "an entry of the access list cannot be read",
            ));
        }
        // SAFETY: `GetAce` answers with the entry itself, and its header
        // comes first.
        let header = unsafe { &*entry.cast::<ACE_HEADER>() };
        // a refusal gives nobody anything
        if header.AceType == ACCESS_DENIED_ACE_TYPE as u8 {
            continue;
        }
        let bytes = usize::from(header.AceSize);
        // a plain allowance, long enough to hold the eight bytes of a
        // SID's header
        if header.AceType != ACCESS_ALLOWED_ACE_TYPE as u8 || bytes < offset + 8 {
            return Ok(look);
        }
        // SAFETY: the entry is an allowed one; its SID begins right after
        // the mask, and the eight bytes of that SID's header are inside
        // the entry — the function reads those alone.
        let sid: PSID = unsafe {
            ptr::addr_of!((*entry.cast::<ACCESS_ALLOWED_ACE>()).SidStart)
                .cast_mut()
                .cast()
        };
        if unsafe { IsValidSid(sid) } == 0 {
            return Ok(look);
        }
        // SAFETY: the SID is valid; its length is read from that header.
        let length = unsafe { GetLengthSid(sid) } as usize;
        // the SID whole is inside the entry: only then are the accounts
        // asked of it
        if offset + length > bytes {
            return Ok(look);
        }
        if !(trusted(sid, &user) || stand_in(sid)) {
            return Ok(look);
        }
        let both = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
        look.handed_down |= u32::from(header.AceFlags) & both == both;
    }
    look.closed = true;
    Ok(look)
}

/// The refusal of a drive that does not keep an access list.
fn cannot_keep(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        format!(
            "{}: this drive cannot keep a file private to its owner; keep the memory in your profile",
            path.display()
        ),
    )
}

/// The list written on an object that is there — and only the list: the
/// owner stays — with the inheritance cut, so that on a folder what is
/// inside and inherited loses what it inherited. Then the proof, read from
/// the system.
fn restrict(path: &Path, kind: Kind) -> io::Result<()> {
    let (shown, name) = wide(path)?;
    let descriptor = descriptor(kind, &user_sid()?)?;
    let list = list_of(&descriptor)?;
    // SAFETY: `name` is a NUL-terminated path; the list is the system's
    // own, valid; nothing else is written.
    let code = unsafe {
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            list,
            ptr::null(),
        )
    };
    if code != ERROR_SUCCESS {
        let why = io::Error::from_raw_os_error(code as i32);
        return Err(if why.kind() == io::ErrorKind::NotFound {
            why
        } else {
            cannot_keep(&shown)
        });
    }
    if matches!(is_private(path, kind), Ok(true)) {
        Ok(())
    } else {
        Err(cannot_keep(&shown))
    }
}

/// One folder, born with its own list — or already there, made by another
/// process: a folder is enough. Born and not kept: removed, and said.
fn make_dir(shown: &Path) -> io::Result<()> {
    let (_, name) = wide(shown)?;
    let birth = Birth::of(Kind::Folder)?;
    // SAFETY: `name` is NUL-terminated; `birth` holds the list its
    // attributes point into, and lives across the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), birth.as_ptr()) } == 0 {
        // read at once: the next call to the system would replace it
        let why = io::Error::last_os_error();
        return match why.kind() {
            io::ErrorKind::AlreadyExists if shown.is_dir() => Ok(()),
            _ => Err(why),
        };
    }
    match is_private(shown, Kind::Folder) {
        Ok(true) => Ok(()),
        // the drive did not keep the list: the folder goes back
        _ => {
            let _ = std::fs::remove_dir(shown);
            Err(cannot_keep(shown))
        }
    }
}

/// Nothing inside. An entry that cannot be read counts as something.
fn empty(folder: &Path) -> io::Result<bool> {
    Ok(std::fs::read_dir(folder)?.next().is_none())
}

/// The root of a memory already: its registry or its device key is in it, or
/// a `cells` with a cell inside. A name alone is not enough — anybody's
/// folder may hold something called `cells`, and restricting a folder
/// reaches everything in it. A link is not followed.
fn holds_a_memory(root: &Path) -> bool {
    // somebody else's file, put there, says nothing about the folder
    let ours = |path: &Path| look(path).is_ok_and(|look| look.ours);
    let file = |path: &Path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()) && ours(path);
    let cells = root.join("cells");
    file(&root.join("grants.db"))
        || file(&root.join("device.key"))
        || (cells.symlink_metadata().is_ok_and(|meta| meta.is_dir())
            && ours(&cells)
            && std::fs::read_dir(&cells).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    let path = entry.path();
                    path.extension().is_some_and(|e| e == "sqlite") && file(&path)
                })
            }))
}

/// What holds a key in the root of a memory, and what SQLite keeps beside
/// it. Born by this code they are private; one that came from elsewhere may
/// carry a list of its own, which restricting the folder does not touch.
const KEPT: [&str; 14] = [
    "device.key",
    "serve.json",
    "grants.db",
    "grants.db-journal",
    "oauth.db",
    "oauth.db-journal",
    "oauth.db-wal",
    "oauth.db-shm",
    "devices.db",
    "devices.db-journal",
    "devices.db-wal",
    "devices.db-shm",
    "mailbox.db",
    "mailbox.db-journal",
];

/// Those of [`KEPT`] that are there, and the folders of a memory: the
/// agents' keys and the cells with every file in them, the originals as a
/// folder. A file that went away meanwhile — a journal does — is nobody's
/// problem; a folder that is a link is refused, for what is behind it is
/// not in this root.
fn tighten_what_is_kept(root: &Path) -> io::Result<()> {
    let gone_is_fine = |done: io::Result<()>| match done {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    };
    let file = |path: &Path| match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => gone_is_fine(tighten_file(path)),
        _ => Ok(()),
    };
    for name in KEPT {
        file(&root.join(name))?;
    }
    for (name, each) in [(".agent-keys", true), ("cells", true), ("blobs", false)] {
        let folder = root.join(name);
        let Ok(meta) = folder.symlink_metadata() else {
            continue;
        };
        if !meta.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{}: not a folder of this memory, but a link or a file",
                    folder.display()
                ),
            ));
        }
        tighten_dir(&folder)?;
        if each {
            for entry in std::fs::read_dir(&folder)? {
                file(&entry?.path())?;
            }
        }
    }
    Ok(())
}

pub fn create_new(path: &Path) -> io::Result<File> {
    let (shown, name) = wide(path)?;
    let birth = Birth::of(Kind::File)?;
    // SAFETY: `name` is NUL-terminated; the access, the share and the
    // disposition are std's own for `create_new`, with a list instead of
    // none — `birth` holds the list its attributes point into, and lives
    // across the call.
    let raw = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE | READ_CONTROL,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            birth.as_ptr(),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        // read at once: the next call to the system would replace it
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is the open, owning handle `CreateFileW` gave, and
    // nothing else holds it.
    let file = unsafe { File::from_raw_handle(raw) };
    match look_at(&file) {
        Ok(look) if look.private(Kind::File) => Ok(file),
        // the drive did not keep the list: the file goes back
        _ => {
            drop(file);
            let _ = std::fs::remove_file(&shown);
            Err(cannot_keep(&shown))
        }
    }
}

pub fn create_dir_all(path: &Path) -> io::Result<()> {
    if path.as_os_str().is_empty() {
        return Ok(());
    }
    let (shown, _) = wide(path)?;
    match make_dir(&shown) {
        Ok(()) => Ok(()),
        // the parent is missing too: the parents first, then this one again
        Err(why) if why.kind() == io::ErrorKind::NotFound => {
            let Some(parent) = shown.parent().map(Path::to_path_buf) else {
                return Err(why);
            };
            create_dir_all(&parent)?;
            make_dir(&shown)
        }
        Err(why) => Err(why),
    }
}

fn tighten(path: &Path, kind: Kind) -> io::Result<()> {
    match is_private(path, kind) {
        // private already: nothing is written
        Ok(true) => Ok(()),
        // a path that is not there is said so
        Err(why) if why.kind() == io::ErrorKind::NotFound => Err(why),
        // not private, or a list that cannot be read: the restriction
        // decides
        _ => restrict(path, kind),
    }
}

pub fn tighten_file(path: &Path) -> io::Result<()> {
    tighten(path, Kind::File)
}

pub fn tighten_dir(path: &Path) -> io::Result<()> {
    tighten(path, Kind::Folder)
}

pub fn prepare_root(root: &Path) -> io::Result<()> {
    let (shown, _) = wide(root)?;
    match std::fs::metadata(&shown) {
        // 1. not there: born private — and looked at below like any other:
        // another process may have made it first, open
        Err(why) if why.kind() == io::ErrorKind::NotFound => create_dir_all(&shown)?,
        Err(why) => return Err(why),
        // what std answers for a path that is there and is no folder
        Ok(meta) if !meta.is_dir() => {
            return Err(io::Error::from_raw_os_error(ERROR_ALREADY_EXISTS as i32));
        }
        Ok(_) => {}
    }
    let look = look(&shown)?;
    // 2. private already: the folder is not touched
    if look.private(Kind::Folder) {
        return tighten_what_is_kept(&shown);
    }
    // 3. ours, and empty or the root of a memory already
    if look.ours && (empty(&shown)? || holds_a_memory(&shown)) {
        tighten_dir(&shown)?;
        return tighten_what_is_kept(&shown);
    }
    // 4. holding other things: nothing is touched
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{}: other accounts of this computer can open this folder, and it is not yours or \
             holds other files; choose an empty folder or one in your profile",
            shown.display()
        ),
    ))
}
