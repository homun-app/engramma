// SPDX-License-Identifier: Apache-2.0

//! `engramma-background`: what Windows starts when the person signs in.
//!
//! It is a program without a console, so no black window opens; it starts
//! `engramma serve --service` beside it, without a window either, and does
//! what launchd and systemd do elsewhere: a server that falls is started
//! again, one that ends well is left alone. It ends with its server, and
//! its server with it — even when it is killed.
//!
//! `engramma service install` writes its command line:
//! `engramma-background.exe <name> [<root>]`. Nobody else calls it.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod pace {
    use std::time::Duration;

    const FIRST: Duration = Duration::from_secs(1);
    const LONGEST: Duration = Duration::from_secs(60);

    /// How long to wait before starting a server that fell: a second, then
    /// twice as long each time, up to a minute. One that had been up for
    /// longer than that starts from a second again.
    pub fn next(before: Option<Duration>, was_up: Duration) -> Duration {
        match before {
            Some(before) if was_up < LONGEST => (before * 2).min(LONGEST),
            _ => FIRST,
        }
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            windows::note(&format!("background: {why}"));
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("engramma-background is for Windows: here launchd or systemd does this");
    std::process::ExitCode::FAILURE
}

#[cfg(windows)]
mod windows {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Write as _};
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::os::windows::process::CommandExt as _;
    use std::process::{Child, Command, Stdio};
    use std::ptr;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, WAIT_FAILED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateEventW, INFINITE, WaitForMultipleObjects, WaitForSingleObject,
    };

    use super::pace;
    use engramma_background as shared;

    /// How long a server asked to stop has to finish what it is doing.
    const DRAIN: Duration = Duration::from_secs(8);
    /// The log is put aside when it is larger than this.
    const LOG_MAX: u64 = 1_000_000;

    pub fn run() -> io::Result<()> {
        let mut args = std::env::args_os().skip(1);
        let name = args
            .next()
            .and_then(|name| name.into_string().ok())
            .ok_or_else(|| io::Error::other("started without its name"))?;
        let root = args.next();
        // the folder it was started from is let go: a folder a program
        // works in cannot be renamed or deleted
        if let Some(home) = std::env::var_os("USERPROFILE") {
            let _ = std::env::set_current_dir(home);
        }

        let event = shared::stop_event(&name);
        let Some(stop) = stop_event(&event)? else {
            // one is there already, for this same install
            return Ok(());
        };
        let job = job(&shared::job(&name))?;
        put_aside();

        let engramma = std::env::current_exe()?.with_file_name("engramma.exe");
        let mut waited = None;
        loop {
            let mut command = Command::new(&engramma);
            command.args(["serve", "--service"]);
            if let Some(root) = &root {
                command.arg("--root").arg(root);
            }
            // the line says which memory: a variable left in the environment
            // would have another one served under this one's name
            command.env_remove("ENGRAMMA_ROOT");
            command.env(shared::STOP_ENV, &event);
            let born = Instant::now();
            let fell = match start(&mut command, &job) {
                Ok(mut child) => {
                    if wait_first(&child, &stop)? {
                        // it hears the same event, and takes its leave;
                        // past the time it has, it goes with the job
                        let _ = wait(child.as_raw_handle(), Some(DRAIN))?;
                        return Ok(());
                    }
                    let ended = child.wait()?;
                    if ended.success() {
                        return Ok(());
                    }
                    format!("engramma ended with {ended}")
                }
                Err(why) => format!("{} did not start: {why}", engramma.display()),
            };
            let pause = pace::next(waited, born.elapsed());
            note(&format!(
                "background: {fell}; it starts again in {} s",
                pause.as_secs()
            ));
            if wait(stop.as_raw_handle(), Some(pause))? {
                return Ok(());
            }
            waited = Some(pause);
        }
    }

    /// The event that asks to stop; `None` when somebody has it already.
    fn stop_event(name: &str) -> io::Result<Option<OwnedHandle>> {
        let name = shared::wide(name);
        // SAFETY: no attributes (a handle nobody inherits); the name is
        // closed by a zero and outlives the call.
        let raw = unsafe { CreateEventW(ptr::null(), 1, 0, name.as_ptr()) };
        let why = io::Error::last_os_error();
        if raw.is_null() {
            return Err(why);
        }
        // SAFETY: `raw` is an open handle nobody else holds.
        let event = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok((why.raw_os_error() != Some(ERROR_ALREADY_EXISTS as i32)).then_some(event))
    }

    /// The job the server lives in: closed when this process ends, however
    /// it ends, and the server with it. What the server starts is not in it:
    /// the one process in the job is the server.
    fn job(name: &str) -> io::Result<OwnedHandle> {
        let name = shared::wide(name);
        // SAFETY: as above.
        let raw = unsafe { CreateJobObjectW(ptr::null(), name.as_ptr()) };
        let why = io::Error::last_os_error();
        if raw.is_null() {
            return Err(why);
        }
        // SAFETY: `raw` is an open handle nobody else holds.
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        // one we did not make could be anybody's: the server does not go in
        if why.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
            return Err(io::Error::other("its job is somebody else's"));
        }
        let mut wanted = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        wanted.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        // SAFETY: the handle is the job's; the structure is of the class
        // named, whole, and only read.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&wanted).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Start the server, without a window, its words in the log, in the job.
    fn start(command: &mut Command, job: &OwnedHandle) -> io::Result<Child> {
        let said = |log: Option<File>| log.map_or_else(Stdio::null, Stdio::from);
        let log = log();
        let again = log.as_ref().and_then(|log| log.try_clone().ok());
        let mut child = command
            .stdin(Stdio::null())
            .stdout(said(log))
            .stderr(said(again))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
        // SAFETY: both handles are open, held by their owners.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            let why = io::Error::last_os_error();
            // outside the job nobody would stop it: it goes
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
        Ok(child)
    }

    /// Wait for the server to end, or to be asked to stop: `true` for the
    /// second, also when both are so.
    fn wait_first(child: &Child, stop: &OwnedHandle) -> io::Result<bool> {
        let both = [stop.as_raw_handle(), child.as_raw_handle()];
        // SAFETY: two open handles, held by their owners through the call.
        match unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE) } {
            WAIT_FAILED => Err(io::Error::last_os_error()),
            first => Ok(first == WAIT_OBJECT_0),
        }
    }

    /// Wait for one handle, for so long: whether it came.
    fn wait(handle: std::os::windows::io::RawHandle, long: Option<Duration>) -> io::Result<bool> {
        let long = long.map_or(INFINITE, |long| long.as_millis() as u32);
        // SAFETY: an open handle, held by the caller through the call.
        match unsafe { WaitForSingleObject(handle, long) } {
            WAIT_FAILED => Err(io::Error::last_os_error()),
            came => Ok(came == WAIT_OBJECT_0),
        }
    }

    fn log() -> Option<File> {
        let dir = shared::log_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("serve.log");
        OpenOptions::new().create(true).append(true).open(path).ok()
    }

    /// One line in the log; without a log there is nobody to tell.
    pub fn note(line: &str) {
        if let Some(mut log) = log() {
            let _ = writeln!(log, "{line}");
        }
    }

    /// A log grown large becomes the old one, and a new one begins.
    fn put_aside() {
        let Some(dir) = shared::log_dir() else { return };
        let path = dir.join("serve.log");
        if std::fs::metadata(&path).is_ok_and(|log| log.len() > LOG_MAX) {
            let _ = std::fs::rename(&path, dir.join("serve.old.log"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pace::next;
    use std::time::Duration;

    #[test]
    fn a_server_that_keeps_falling_is_started_less_and_less_often() {
        let secs = Duration::from_secs;
        let mut pause = next(None, secs(0));
        let mut seen = vec![pause.as_secs()];
        for _ in 0..7 {
            pause = next(Some(pause), secs(3));
            seen.push(pause.as_secs());
        }
        assert_eq!(seen, [1, 2, 4, 8, 16, 32, 60, 60]);
        // one that had been up for a while starts from a second again
        assert_eq!(next(Some(secs(60)), secs(3600)), secs(1));
    }
}
