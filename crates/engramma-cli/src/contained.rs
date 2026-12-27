// SPDX-License-Identifier: Apache-2.0

//! A program this one starts and must be able to stop WHOLE: with whatever
//! it started in turn.
//!
//! On Unix it leads a process group of its own, and the group is killed. On
//! Windows it lives in a job object. It is born suspended, put in the job,
//! and only then woken: a program that starts another at once — a `.cmd`
//! does — cannot leave one outside. The job closes with the process that
//! holds it, so there a reader does not outlive an Engramma that died.
//!
//! A program that cannot be contained is not run.
//!
//! `tests/contained.rs` includes this file: it is tested by itself, on
//! every system.

use std::io;
use std::process::{Child, Command};

/// What the program may take.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Limits {
    /// Bytes of memory; 0 is no ceiling. On Linux the address space of each
    /// process (`RLIMIT_AS`), on Windows what the whole job commits. On
    /// macOS it is not applied: `RLIMIT_AS` breaks dyld and the allocator
    /// there.
    pub(crate) memory: u64,
    /// The lowest CPU priority: `nice` 19, `IDLE_PRIORITY_CLASS`.
    pub(crate) lowest: bool,
}

/// The program, and what holds it.
pub(crate) struct Contained {
    child: Child,
    #[cfg(windows)]
    job: windows::Job,
}

impl Contained {
    /// Start it, contained from its first instruction.
    ///
    /// # Errors
    /// When it cannot be started, or cannot be contained: it is not left
    /// running then.
    pub(crate) fn spawn(command: &mut Command, limits: Limits) -> io::Result<Self> {
        #[cfg(unix)]
        {
            unix::prepare(command, limits);
            Ok(Self {
                child: command.spawn()?,
            })
        }
        #[cfg(windows)]
        {
            let (child, job) = windows::spawn(command, limits)?;
            Ok(Self { child, job })
        }
    }

    /// The program itself: its pipes, its end.
    pub(crate) fn child(&mut self) -> &mut Child {
        &mut self.child
    }

    /// Stop it, and everything it started. Also once it has ended, for what
    /// it left behind.
    pub(crate) fn stop(&mut self) {
        let _ = self.child.kill();
        #[cfg(unix)]
        unix::kill_group(self.child.id());
        #[cfg(windows)]
        self.job.terminate();
        let _ = self.child.wait();
    }

    /// It ended by itself, and what it left running is its own business: on
    /// Windows the job would take that along when it closes. On Unix a
    /// group that nobody kills lives on.
    pub(crate) fn release(&self) {
        #[cfg(windows)]
        self.job.release();
    }
}

#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::unix::process::CommandExt as _;
    use std::process::Command;

    use super::Limits;

    pub(super) fn prepare(command: &mut Command, limits: Limits) {
        command.process_group(0);
        if !limits.lowest && limits.memory == 0 {
            return;
        }
        // SAFETY: `pre_exec` runs between `fork` and `exec` in the child
        // process. Every call (`setpriority`, `getrlimit`, `setrlimit`) is
        // a bare system call and only affects the child process.
        unsafe {
            command.pre_exec(move || {
                if limits.lowest {
                    let _ = libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                }
                #[cfg(target_os = "linux")]
                if limits.memory > 0 {
                    address_space(limits.memory)?;
                }
                io::Result::Ok(())
            });
        }
    }

    #[cfg(target_os = "linux")]
    fn address_space(bytes: u64) -> io::Result<()> {
        let mut current = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `current` is written only here.
        if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut current) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let wanted = libc::rlim_t::try_from(bytes).unwrap_or(libc::RLIM_INFINITY);
        let capped = if current.rlim_max == libc::RLIM_INFINITY {
            wanted
        } else {
            wanted.min(current.rlim_max)
        };
        let limit = libc::rlimit {
            rlim_cur: capped,
            rlim_max: capped,
        };
        // SAFETY: `limit` is a whole structure, read only.
        if unsafe { libc::setrlimit(libc::RLIMIT_AS, &limit) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn kill_group(leader: u32) {
        if let Ok(group) = i32::try_from(leader)
            && group > 0
        {
            // SAFETY: a negative pid is a process group — the one this child
            // leads — and SIGKILL to a dead group is nothing.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::os::windows::process::CommandExt as _;
    use std::process::{Child, Command};
    use std::ptr;

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
        JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_PRIORITY_CLASS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, IDLE_PRIORITY_CLASS, OpenThread, ResumeThread,
        THREAD_SUSPEND_RESUME,
    };

    use super::Limits;

    /// The job. Its handle is not inherited, and this value alone holds it:
    /// when it goes — the process dying included — so does what is inside.
    pub(super) struct Job(OwnedHandle);

    impl Job {
        fn new(limits: Limits) -> io::Result<Self> {
            // SAFETY: no attributes (a handle nobody inherits) and no name.
            let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: `raw` is an open handle nobody else holds.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(raw) });
            let mut wanted = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            // no error window for a program nobody looks at
            wanted.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
            if limits.memory > 0 {
                wanted.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
                wanted.JobMemoryLimit = usize::try_from(limits.memory).unwrap_or(usize::MAX);
            }
            if limits.lowest {
                wanted.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PRIORITY_CLASS;
                wanted.BasicLimitInformation.PriorityClass = IDLE_PRIORITY_CLASS;
            }
            job.limit(&wanted)?;
            Ok(job)
        }

        fn limit(&self, wanted: &JOBOBJECT_EXTENDED_LIMIT_INFORMATION) -> io::Result<()> {
            // SAFETY: the handle is the job's; the structure is of the class
            // named, whole, and only read.
            if unsafe {
                SetInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    ptr::from_ref(wanted).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        fn take(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are open, held by their owners.
            if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) }
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub(super) fn terminate(&self) {
            // SAFETY: the handle is the job's.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
        }

        /// No limit any more: closing the job then ends nobody.
        pub(super) fn release(&self) {
            let _ = self.limit(&JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default());
        }
    }

    /// Between the birth and the job there is an instant: if Engramma is
    /// killed right there, what stays is a program that never ran a line,
    /// suspended. Being born IN the job needs `CreateProcessW` called by
    /// hand, with std's quoting and pipes done again: a worse bargain, until
    /// std lets an attribute through.
    pub(super) fn spawn(command: &mut Command, limits: Limits) -> io::Result<(Child, Job)> {
        let job = Job::new(limits)?;
        command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
        let mut child = command.spawn()?;
        if let Err(why) = job.take(&child).and_then(|()| wake(child.id())) {
            // it never ran a line: it goes, and that is said
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
        Ok((child, job))
    }

    /// Let a process born suspended run. std keeps the handle of its first
    /// thread to itself, so the thread is found by the process it belongs
    /// to — whose number cannot be another's while `Child` is held.
    fn wake(process: u32) -> io::Result<()> {
        // SAFETY: asks for the list of the threads; no pointer is passed.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is an open handle nobody else holds.
        let list = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..THREADENTRY32::default()
        };
        let mut woken = false;
        // SAFETY: the handle is the list's; `entry` says its own size.
        let mut there = unsafe { Thread32First(list.as_raw_handle(), &mut entry) } != 0;
        while there {
            if entry.th32OwnerProcessID == process {
                // SAFETY: a number from the list; the handle is not inherited.
                let raw = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: `raw` is an open handle nobody else holds.
                let thread = unsafe { OwnedHandle::from_raw_handle(raw) };
                // SAFETY: the handle has the right to resume.
                match unsafe { ResumeThread(thread.as_raw_handle()) } {
                    u32::MAX => return Err(io::Error::last_os_error()),
                    // it was not suspended: not the one
                    0 => {}
                    _ => woken = true,
                }
            }
            // SAFETY: as above.
            there = unsafe { Thread32Next(list.as_raw_handle(), &mut entry) } != 0;
        }
        if woken {
            Ok(())
        } else {
            Err(io::Error::other("the program could not be let run"))
        }
    }
}
