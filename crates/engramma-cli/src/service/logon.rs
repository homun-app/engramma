// SPDX-License-Identifier: Apache-2.0

//! Windows: the program the person's own `Run` key starts when they sign in
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//!
//! The key asks for no administrator, works on battery, and is the one the
//! person sees — and can turn off — in Settings > Apps > Startup. What it
//! starts is not `engramma.exe`, a console program for which Windows would
//! open a black window, but `engramma-background.exe` beside it
//! (`crates/engramma-background`): it has no console, runs `engramma serve
//! --service` without a window, and starts it again when it falls.
//!
//! The two meet at two named objects ([`engramma_background`]): an event that asks to
//! stop, and the job the server lives in, which says its pid. Nothing is
//! read from a file a dead process may have left.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::{Manager, State, Unit, write_atomic};
use crate::output::CliError;

/// The program beside `engramma.exe` that the key starts.
pub(crate) const BACKGROUND_EXE: &str = "engramma-background.exe";
const ENGRAMMA_EXE: &str = "engramma.exe";

/// The longest command line the `Run` key takes ("a command line no longer
/// than 260 characters", says its page).
const LONGEST_LINE: usize = 260;

/// The backend for Windows. `dir`: `ENGRAMMA_SERVICE_DIR`, where the line is
/// a file and no process is touched.
pub struct Logon {
    dir: Option<PathBuf>,
}

impl Logon {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    fn file(dir: &Path, label: &str) -> PathBuf {
        dir.join(format!("{label}.run"))
    }

    /// The line that is installed, if one is.
    fn line(&self, label: &str) -> Result<Option<String>, CliError> {
        match &self.dir {
            Some(dir) => Ok(std::fs::read_to_string(Self::file(dir, label)).ok()),
            None => system::read_line(label).map_err(|e| failed("read the startup entry", &e)),
        }
    }

    /// The name of the installed program's objects; a usage error when none
    /// is installed.
    fn installed(&self, label: &str) -> Result<(String, Line), CliError> {
        let line = self
            .line(label)?
            .ok_or_else(|| CliError::usage(format!("service `{label}` is not installed")))?;
        let parsed = Line::parse(&line).ok_or_else(|| not_ours(label))?;
        Ok((line, parsed))
    }
}

impl Manager for Logon {
    fn check(&self, unit: &Unit) -> Result<(), CliError> {
        if self.dir.is_none() {
            not_raised()?;
            let program = unit.binary.with_file_name(BACKGROUND_EXE);
            if !program.is_file() {
                return Err(CliError::not_found(format!(
                    "{BACKGROUND_EXE} is not beside engramma ({}): it is what keeps Engramma \
                     running in the background",
                    program.display()
                )));
            }
        }
        Line::of(unit)?.render().map(|_| ())
    }

    fn install(&self, unit: &Unit) -> Result<(), CliError> {
        let line = Line::of(unit)?;
        let text = line.render()?;
        if let Some(dir) = &self.dir {
            return write_atomic(&Self::file(dir, &unit.label), &text);
        }
        system::write_line(&unit.label, &text)
            .map_err(|e| failed("write the startup entry", &e))?;
        system::launch(&text, &line.name).map_err(|e| failed("start engramma-background", &e))
    }

    fn uninstall(&self, label: &str) -> Result<(), CliError> {
        if let Some(dir) = &self.dir {
            return match std::fs::remove_file(Self::file(dir, label)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(failed("remove the startup entry", &e))
                }
                _ => Ok(()),
            };
        }
        // a line that is not ours to read has nothing of ours running
        if let Some(line) = self.line(label)?.as_deref().and_then(Line::parse) {
            system::stop(&line.name).map_err(|e| failed("stop engramma-background", &e))?;
        }
        system::delete_line(label).map_err(|e| failed("remove the startup entry", &e))
    }

    fn start(&self, label: &str) -> Result<(), CliError> {
        let (line, parsed) = self.installed(label)?;
        if self.dir.is_some() || matches!(self.state(label)?, State::Running { .. }) {
            return Ok(());
        }
        not_raised()?;
        // it may be there without a server, waiting to start one that fell:
        // the person asked now
        system::stop(&parsed.name).map_err(|e| failed("stop engramma-background", &e))?;
        system::launch(&line, &parsed.name).map_err(|e| failed("start engramma-background", &e))
    }

    fn stop(&self, label: &str) -> Result<(), CliError> {
        if self.dir.is_some() {
            return Ok(());
        }
        let (_, parsed) = self.installed(label)?;
        // a stop is half of a restart, whose other half would be refused
        not_raised()?;
        system::stop(&parsed.name).map_err(|e| failed("stop engramma-background", &e))
    }

    fn state(&self, label: &str) -> Result<State, CliError> {
        let Some(line) = self.line(label)? else {
            return Ok(State::Absent);
        };
        if self.dir.is_some() {
            return Ok(State::Stopped);
        }
        let Some(line) = Line::parse(&line) else {
            return Ok(State::Stopped);
        };
        let pid = system::server(&line.name).map_err(|e| failed("ask engramma-background", &e))?;
        Ok(pid.map_or(State::Stopped, |pid| State::Running { pid }))
    }

    fn installed_binary(&self, label: &str) -> Result<Option<PathBuf>, CliError> {
        let Some(line) = self.line(label)?.as_deref().and_then(Line::parse) else {
            return Ok(None);
        };
        let engramma = line.program.with_file_name(ENGRAMMA_EXE);
        // two programs are needed: the one that is gone is the one named
        if engramma.exists() && !line.program.exists() {
            return Ok(Some(line.program));
        }
        Ok(Some(engramma))
    }

    fn manages_processes(&self) -> bool {
        self.dir.is_none()
    }

    fn off_at_login(&self, label: &str) -> bool {
        self.dir.is_none() && system::turned_off(label)
    }
}

/// The `engramma.exe` a line should lead to: as it was started, when the
/// program of the background is beside it — a package manager keeps that
/// path across updates, behind a link — and where it really is otherwise.
#[cfg(windows)]
pub(crate) fn steady_binary(exe: &Path) -> std::io::Result<PathBuf> {
    if exe.with_file_name(BACKGROUND_EXE).is_file() {
        return Ok(exe.to_path_buf());
    }
    crate::platform::real_path(exe)
}

/// The name of the objects of a memory: made of where it is, and so of whose
/// profile it is in — the default memory has the same label for everybody.
fn name_of(root: Option<&Path>) -> Result<String, CliError> {
    let root = root
        .map(Path::to_path_buf)
        .or_else(super::home_default_root)
        .ok_or_else(|| CliError::internal("the home of this person is not known"))?;
    let root = super::canonical_or_abs(&root);
    let digest = ring::digest::digest(&ring::digest::SHA256, root.as_os_str().as_encoded_bytes());
    let hex: String = digest.as_ref()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(format!("engramma-{hex}"))
}

/// What the key holds: the program, the name its objects have, the memory.
#[derive(Debug, PartialEq, Eq)]
struct Line {
    program: PathBuf,
    name: String,
    root: Option<PathBuf>,
}

impl Line {
    fn of(unit: &Unit) -> Result<Self, CliError> {
        Ok(Self {
            program: unit.binary.with_file_name(BACKGROUND_EXE),
            name: name_of(unit.root.as_deref())?,
            root: unit
                .root
                .as_ref()
                .map(|root| crate::platform::real_path(root).unwrap_or_else(|_| root.clone())),
        })
    }

    fn render(&self) -> Result<String, CliError> {
        let mut line = format!("{} {}", quoted(self.program.as_os_str())?, self.name);
        if let Some(root) = &self.root {
            line.push(' ');
            line.push_str(&quoted(root.as_os_str())?);
        }
        let long = line.encode_utf16().count();
        if long > LONGEST_LINE {
            return Err(CliError::usage(format!(
                "Windows takes a startup line of {LONGEST_LINE} characters at most, and this one \
                 has {long}: keep the program or the memory in a folder with a shorter path"
            )));
        }
        Ok(line)
    }

    /// `None` for a line [`Line::render`] did not write.
    fn parse(line: &str) -> Option<Self> {
        let (program, rest) = unquoted(line)?;
        let rest = rest.strip_prefix(' ')?;
        let (name, root) = match rest.split_once(' ') {
            None => (rest, None),
            Some((name, root)) => {
                let (root, end) = unquoted(root)?;
                if !end.is_empty() {
                    return None;
                }
                (name, Some(PathBuf::from(root)))
            }
        };
        let hex = name.strip_prefix("engramma-")?;
        (hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Self {
            program: PathBuf::from(program),
            name: name.to_string(),
            root,
        })
    }
}

/// A path between quotes. No Windows path holds a quote; a backslash at the
/// end (`D:\`) would escape the closing one, and is doubled.
fn quoted(path: &OsStr) -> Result<String, CliError> {
    let text = path
        .to_str()
        .filter(|text| !text.contains(['"', '\0', '\n', '\r']))
        .ok_or_else(|| {
            CliError::usage(format!(
                "{}: this path cannot be written in a startup line",
                Path::new(path).display()
            ))
        })?;
    let slashes = text.len() - text.trim_end_matches('\\').len();
    Ok(format!("\"{text}{}\"", "\\".repeat(slashes)))
}

/// The first quoted path of a line, and what follows it.
fn unquoted(line: &str) -> Option<(String, &str)> {
    let (inside, rest) = line.strip_prefix('"')?.split_once('"')?;
    let slashes = inside.len() - inside.trim_end_matches('\\').len();
    Some((inside[..inside.len() - slashes / 2].to_string(), rest))
}

/// Refused from a terminal opened as administrator: the background program
/// would keep those rights, for a line any program of the person can write,
/// and an ordinary terminal could not stop it.
fn not_raised() -> Result<(), CliError> {
    if system::raised().map_err(|e| failed("ask the rights of this terminal", &e))? {
        return Err(CliError::usage(
            "this terminal was opened as administrator, and Engramma would stay on with those \
             rights: run this again from an ordinary one",
        ));
    }
    Ok(())
}

fn not_ours(label: &str) -> CliError {
    CliError::usage(format!(
        "the startup entry `{label}` is not one Engramma wrote: run engramma service install"
    ))
}

fn failed(what: &str, why: &std::io::Error) -> CliError {
    if why.kind() == std::io::ErrorKind::PermissionDenied {
        return CliError::internal(format!(
            "could not {what}: {why}. If Engramma was started from an administrator terminal, \
             use one again, or sign out and back in"
        ));
    }
    CliError::internal(format!("could not {what}: {why}"))
}

/// Off Windows the code above is compiled for its proofs alone, in the
/// file-only mode: nothing here is reached.
#[cfg(not(windows))]
mod system {
    use std::io::{Error, ErrorKind, Result};

    fn none<T>() -> Result<T> {
        Err(Error::from(ErrorKind::Unsupported))
    }
    pub fn read_line(_: &str) -> Result<Option<String>> {
        none()
    }
    pub fn write_line(_: &str, _: &str) -> Result<()> {
        none()
    }
    pub fn delete_line(_: &str) -> Result<()> {
        none()
    }
    pub fn turned_off(_: &str) -> bool {
        false
    }
    pub fn launch(_: &str, _: &str) -> Result<()> {
        none()
    }
    pub fn stop(_: &str) -> Result<()> {
        none()
    }
    pub fn server(_: &str) -> Result<Option<u32>> {
        none()
    }
    pub fn raised() -> Result<bool> {
        none()
    }
}

/// What is asked of Windows itself.
#[cfg(windows)]
mod system {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle, RawHandle};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, WAIT_OBJECT_0, WIN32_ERROR,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType,
        TokenElevationTypeFull,
    };
    use windows_sys::Win32::System::JobObjects::{
        JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList, OpenJobObjectW,
        QueryInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
        RegGetValueW, RegSetKeyValueW,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CreateProcessW, EVENT_MODIFY_STATE,
        GetCurrentProcess, GetExitCodeProcess, OpenEventW, OpenProcessToken, PROCESS_INFORMATION,
        STARTUPINFOW, SetEvent, TerminateProcess, WaitForSingleObject,
    };

    use engramma_background::{self as shared, wide};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Settings and the Task Manager keep what the person turned off.
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// The access rights of a job, as `winnt.h` numbers them.
    const JOB_OBJECT_QUERY: u32 = 0x0004;
    const JOB_OBJECT_TERMINATE: u32 = 0x0008;

    /// How long the background program has to end once asked: more than it
    /// gives its server.
    const LEAVE: Duration = Duration::from_secs(10);
    /// How long it has once its server was ended by force.
    const FORCED: Duration = Duration::from_secs(3);

    /// Whether this process has rights the person's other programs do not:
    /// UAC gave it the full half of a split account. Where there is no other
    /// half — UAC off, an ordinary account — it does not.
    pub fn raised() -> io::Result<bool> {
        let mut raw = ptr::null_mut();
        // SAFETY: the pseudo-handle of this process; `raw` is written to.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is an open handle nobody else holds.
        let token = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut kind: TOKEN_ELEVATION_TYPE = 0;
        let mut size = size_of_val(&kind) as u32;
        // SAFETY: the value is of the class named, and its size is said.
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenElevationType,
                ptr::from_mut(&mut kind).cast(),
                size,
                &mut size,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(kind == TokenElevationTypeFull)
    }

    /// The answer of a registry call: `None` when the value is not there.
    fn there(code: WIN32_ERROR) -> io::Result<Option<()>> {
        match code {
            ERROR_SUCCESS => Ok(Some(())),
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }

    pub fn read_line(label: &str) -> io::Result<Option<String>> {
        let (key, name) = (wide(RUN), wide(label));
        // longer than any line we write; one that does not fit is not ours
        let mut text = [0u16; 1024];
        let mut size = size_of_val(&text) as u32;
        // SAFETY: both names are closed by a zero; `size` is the size of
        // `text` in bytes, and the call writes no more than that.
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                text.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if code == ERROR_MORE_DATA {
            return Ok(Some(String::new()));
        }
        Ok(there(code)?.map(|()| {
            let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..end])
        }))
    }

    pub fn write_line(label: &str, line: &str) -> io::Result<()> {
        let (key, name, line) = (wide(RUN), wide(label), wide(line));
        // SAFETY: the names and the text are closed by a zero; the size is
        // the text's in bytes, its zero included, as REG_SZ wants.
        let code = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                line.as_ptr().cast(),
                size_of_val(line.as_slice()) as u32,
            )
        };
        match code {
            ERROR_SUCCESS => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        }
    }

    pub fn delete_line(label: &str) -> io::Result<()> {
        let (key, name) = (wide(RUN), wide(label));
        // SAFETY: both names are closed by a zero.
        there(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) })
            .map(|_| ())
    }

    /// Whether the person turned the entry off in Settings or in the Task
    /// Manager. Windows does not document the value: its first byte is odd
    /// when the entry is off. It is only read, and in doubt it is on.
    pub fn turned_off(label: &str) -> bool {
        let (key, name) = (wide(APPROVED), wide(label));
        let mut state = [0u8; 64];
        let mut size = size_of_val(&state) as u32;
        // SAFETY: as in `read_line`.
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_BINARY,
                ptr::null_mut(),
                state.as_mut_ptr().cast(),
                &mut size,
            )
        };
        code == ERROR_SUCCESS && size > 0 && state[0] & 1 == 1
    }

    /// Start the line as Windows does when the person signs in. By hand and
    /// not through std, which lets a child inherit: a terminal or a pipe
    /// this command was given would stay open as long as the background
    /// program does, and whoever reads it would wait for ever.
    ///
    /// Back when the program is there to be asked: a stop that came before
    /// would find nobody, and the program would start after it.
    pub fn launch(line: &str, name: &str) -> io::Result<()> {
        let again = |flags: u32| {
            // the call may write in the line: each try has its own
            let mut line = wide(line);
            let start = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                ..STARTUPINFOW::default()
            };
            let mut born = PROCESS_INFORMATION::default();
            // SAFETY: the program is quoted in the line, which is closed by
            // a zero and ours to write; no handle is inherited.
            let done = unsafe {
                CreateProcessW(
                    ptr::null(),
                    line.as_mut_ptr(),
                    ptr::null(),
                    ptr::null(),
                    0,
                    CREATE_NEW_PROCESS_GROUP | flags,
                    ptr::null(),
                    ptr::null(),
                    &start,
                    &mut born,
                )
            };
            if done == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: two open handles the call gave, and nobody else holds.
            let (process, _thread) = unsafe {
                (
                    OwnedHandle::from_raw_handle(born.hProcess),
                    OwnedHandle::from_raw_handle(born.hThread),
                )
            };
            Ok(process)
        };
        // out of the job of the terminal, which may end with it; one that
        // lets nobody out keeps it, and the next sign-in frees it
        let process = again(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| again(0))?;
        let end = Instant::now() + LEAVE;
        while event(name)?.is_none() {
            // SAFETY: an open handle; the wait is the pause of the loop.
            if unsafe { WaitForSingleObject(process.as_raw_handle(), 50) } == WAIT_OBJECT_0 {
                let mut code = 0;
                // SAFETY: an open handle of a process that ended.
                if unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } == 0 {
                    return Err(io::Error::last_os_error());
                }
                // well: its server had nothing to do, or it was there already
                return match code {
                    0 => Ok(()),
                    code => Err(io::Error::other(format!(
                        "it ended at once with {code}; its log says why"
                    ))),
                };
            }
            if Instant::now() >= end {
                // left to itself it could start after somebody said no
                // SAFETY: an open handle, with every right: we made it.
                unsafe { TerminateProcess(process.as_raw_handle(), 1) };
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "it did not begin in time",
                ));
            }
        }
        Ok(())
    }

    /// An object by its name, or `None` when there is none.
    fn open(raw: RawHandle) -> io::Result<Option<OwnedHandle>> {
        if raw.is_null() {
            let why = io::Error::last_os_error();
            return match why.raw_os_error() {
                Some(code) if code == ERROR_FILE_NOT_FOUND as i32 => Ok(None),
                _ => Err(why),
            };
        }
        // SAFETY: `raw` is an open handle nobody else holds.
        Ok(Some(unsafe { OwnedHandle::from_raw_handle(raw) }))
    }

    fn event(name: &str) -> io::Result<Option<OwnedHandle>> {
        let name = wide(&shared::stop_event(name));
        // SAFETY: the name is closed by a zero.
        open(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) })
    }

    fn job(name: &str, access: u32) -> io::Result<Option<OwnedHandle>> {
        let name = wide(&shared::job(name));
        // SAFETY: the name is closed by a zero.
        open(unsafe { OpenJobObjectW(access, 0, name.as_ptr()) })
    }

    /// Whether the background program and its server are gone, within `long`.
    fn gone(name: &str, long: Duration) -> io::Result<bool> {
        let end = Instant::now() + long;
        loop {
            // the handle is let go at once: held, the event would never go
            if event(name)?.is_none() {
                return Ok(true);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Ask the background program and its server to stop, and wait until
    /// they did. A server that does not is ended.
    pub fn stop(name: &str) -> io::Result<()> {
        let Some(asked) = event(name)? else {
            return Ok(());
        };
        // SAFETY: an open handle, with the right to set it.
        if unsafe { SetEvent(asked.as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        drop(asked);
        if gone(name, LEAVE)? {
            return Ok(());
        }
        if let Some(job) = job(name, JOB_OBJECT_TERMINATE)? {
            // SAFETY: an open handle, with the right to end the job.
            unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
        }
        if gone(name, FORCED)? {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "it is still running",
        ))
    }

    /// The pid of the server the background program keeps, when it has one.
    pub fn server(name: &str) -> io::Result<Option<u32>> {
        let Some(job) = job(name, JOB_OBJECT_QUERY)? else {
            return Ok(None);
        };
        // one process is in the job: the structure has room for one
        let mut list = JOBOBJECT_BASIC_PROCESS_ID_LIST::default();
        // SAFETY: the structure is of the class named, and its size is said.
        if unsafe {
            QueryInformationJobObject(
                job.as_raw_handle(),
                JobObjectBasicProcessIdList,
                ptr::from_mut(&mut list).cast(),
                size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>() as u32,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok((list.NumberOfProcessIdsInList > 0)
            .then(|| u32::try_from(list.ProcessIdList[0]).ok())
            .flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "engramma-0123456789abcdef";

    fn line(program: &str, root: Option<&str>) -> Line {
        Line {
            program: PathBuf::from(program),
            name: NAME.into(),
            root: root.map(PathBuf::from),
        }
    }

    #[test]
    fn a_line_is_read_back_as_it_was_written() {
        let program = r"C:\Users\Claudio Rossi\bin\engramma-background.exe";
        for root in [
            None,
            Some(r"D:\"),
            Some(r"C:\Users\Claudio Rossi\my memory"),
        ] {
            let written = line(program, root);
            let text = written.render().unwrap(/* t */);
            assert_eq!(Line::parse(&text), Some(written), "{text}");
        }
        assert_eq!(
            line(r"C:\b\engramma-background.exe", Some(r"D:\"))
                .render()
                .unwrap(/* t */),
            format!(r#""C:\b\engramma-background.exe" {NAME} "D:\\""#),
            "the last backslash does not escape the quote"
        );
    }

    #[test]
    fn a_line_somebody_else_wrote_is_not_read_as_ours() {
        for text in [
            "",
            r"C:\b\other.exe",
            r#""C:\b\other.exe""#,
            r#""C:\b\other.exe" --background"#,
            r#""C:\b\engramma-background.exe" engramma-0123456789abcdef C:\bare"#,
            r#""C:\b\engramma-background.exe" engramma-0123456789abcdef "C:\r" more"#,
        ] {
            assert_eq!(Line::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_line_longer_than_windows_takes_is_refused_in_words() {
        let program = r"C:\b\engramma-background.exe";
        let fixed = line(program, Some("")).render().unwrap(/* t */).len();
        let root = |long: usize| "r".repeat(long - fixed);
        assert!(line(program, Some(&root(260))).render().is_ok());
        let err = line(program, Some(&root(261))).render().unwrap_err();
        assert_eq!(err.code, 2);
        assert!(err.message.contains("260"), "{}", err.message);
    }

    #[test]
    fn file_only_mode_writes_reads_and_deletes_the_line() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder");
        let mgr = Logon::new(Some(dir.path().to_path_buf()));
        assert!(!mgr.manages_processes());
        let bin = dir.path().join(ENGRAMMA_EXE);
        let unit = Unit {
            label: "app.homun.engramma".into(),
            binary: bin.clone(),
            root: None,
            log: None,
        };
        let state = || mgr.state(&unit.label).unwrap(/* t */);
        let binary = || mgr.installed_binary(&unit.label).unwrap(/* t */);

        assert_eq!(state(), State::Absent);
        assert_eq!(mgr.start(&unit.label).unwrap_err().code, 2);
        mgr.install(&unit).unwrap(/* t */);
        assert_eq!(state(), State::Stopped);
        assert_eq!(binary(), Some(bin.clone()));
        // of the two programs, the one that is gone is the one named
        std::fs::write(&bin, "").unwrap(/* t */);
        assert_eq!(binary(), Some(bin.with_file_name(BACKGROUND_EXE)));

        // a reinstall that is refused leaves the entry of before
        let long = Unit {
            root: Some(dir.path().join("r".repeat(260))),
            ..unit.clone()
        };
        assert_eq!(mgr.check(&long).unwrap_err().code, 2);
        assert_eq!(state(), State::Stopped);

        mgr.start(&unit.label).unwrap(/* t */);
        mgr.stop(&unit.label).unwrap(/* t */);
        mgr.uninstall(&unit.label).unwrap(/* t */);
        assert_eq!(state(), State::Absent);
        mgr.uninstall(&unit.label).unwrap(/* t */);
    }
}
