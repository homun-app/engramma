// SPDX-License-Identifier: Apache-2.0

//! v0.8.0-beta.8: a program Engramma starts is stopped whole
//! (`src/contained.rs`, included here: the binary's own unit tests do not
//! compile on Windows yet). The other programs are this test binary, told by
//! the environment what to be. A process is known to be alive by the lock
//! it holds on a file: the system drops it with the process, everywhere.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[path = "../src/contained.rs"]
mod contained;

use contained::{Contained, Limits};

const ROLE: &str = "ENGRAMMA_TEST_CONTAINED_ROLE";
const DIR: &str = "ENGRAMMA_TEST_CONTAINED_DIR";
/// How long a program that was forgotten waits before it goes by itself.
const PATIENCE: Duration = Duration::from_secs(60);

/// This binary again, as `role`.
fn program(role: &str, dir: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().expect(/* t */ "this binary"));
    command
        .args(["--exact", "the_other_programs", "--nocapture"])
        .env(ROLE, role)
        .env(DIR, dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// What the other programs do. Nothing, when nobody asks.
#[test]
#[expect(
    clippy::zombie_processes,
    reason = "a program that leaves another behind is what is tested"
)]
fn the_other_programs() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let dir = PathBuf::from(std::env::var_os(DIR).expect(/* set */ "the folder"));
    let until_told = |dir: &Path| {
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end && !dir.join("go").exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    match role.as_str() {
        // alive as long as `held` is locked
        "sleeper" => {
            let held = File::create(dir.join("held")).expect(/* t */ "the file");
            held.lock().expect(/* t */ "the lock");
            until_told(&dir);
        }
        // starts one at once, and stays
        "starter" => {
            program("sleeper", &dir).spawn().expect(/* t */ "spawned");
            until_told(&dir);
        }
        // starts one that shares its pipe, and ends well once that one is up
        "leaver" => {
            program("sleeper", &dir)
                .stdout(Stdio::inherit())
                .spawn()
                .expect(/* t */ "spawned");
            assert!(within(|| alive(&dir)));
        }
        // holds a contained one, and stays
        #[cfg(windows)]
        "keeper" => {
            let _held = Contained::spawn(&mut program("sleeper", &dir), Limits::default())
                .expect(/* t */ "spawned");
            until_told(&dir);
        }
        // asks for a gibibyte, and says whether it was given
        "hungry" => {
            let mut memory: Vec<u8> = Vec::new();
            let given = memory.try_reserve_exact(1 << 30).is_ok();
            std::hint::black_box(&memory);
            std::process::exit(if given { 10 } else { 11 });
        }
        #[cfg(windows)]
        "priority" => {
            use windows_sys::Win32::System::Threading::{
                GetCurrentProcess, GetPriorityClass, IDLE_PRIORITY_CLASS,
            };
            // SAFETY: the pseudo-handle of this process is always valid.
            let mine = unsafe { GetPriorityClass(GetCurrentProcess()) };
            std::process::exit(if mine == IDLE_PRIORITY_CLASS { 10 } else { 11 });
        }
        other => panic!("no role {other}"),
    }
}

fn folder() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .expect(/* t */ "a fresh folder")
}

/// Is the sleeper there?
fn alive(dir: &Path) -> bool {
    File::options()
        .write(true)
        .open(dir.join("held"))
        .is_ok_and(|file| matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Has the sleeper gone? Its lock can be taken: any other answer is not one.
fn gone(dir: &Path) -> bool {
    File::options()
        .write(true)
        .open(dir.join("held"))
        .is_ok_and(|file| file.try_lock().is_ok())
}

/// Does it come true, within ten seconds?
fn within(mut what: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if what() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Tell the sleepers to go, and see them gone: a folder in use is not
/// removed on Windows.
fn go(dir: &Path) {
    std::fs::write(dir.join("go"), b"").expect(/* t */ "told");
    assert!(within(|| gone(dir)), "the sleeper went when told");
}

#[test]
fn stopping_takes_what_the_program_started() {
    // the control: a bare kill leaves the sleeper there
    let dir = folder();
    let mut bare = program("starter", dir.path())
        .spawn()
        .expect(/* t */ "spawned");
    assert!(within(|| alive(dir.path())), "the sleeper is up");
    bare.kill().expect(/* t */ "killed");
    bare.wait().expect(/* t */ "ended");
    std::thread::sleep(Duration::from_millis(300));
    assert!(alive(dir.path()), "the control: a bare kill leaves it");
    go(dir.path());

    let dir = folder();
    let mut held = Contained::spawn(&mut program("starter", dir.path()), Limits::default())
        .expect(/* t */ "spawned");
    assert!(within(|| alive(dir.path())), "the sleeper is up");
    held.stop();
    assert!(within(|| gone(dir.path())), "it went with its starter");
    assert!(
        held.child().try_wait().expect(/* t */ "asked").is_some(),
        "and the starter is gone"
    );
}

/// A program that ended may have left one that holds its pipe open: stopping
/// it then ends the pipe, or who reads it would wait for ever.
#[test]
fn stopping_what_has_ended_closes_the_pipe_it_left_open() {
    let dir = folder();
    let mut command = program("leaver", dir.path());
    command.stdout(Stdio::piped());
    let mut held = Contained::spawn(&mut command, Limits::default()).expect(/* t */ "spawned");
    let mut pipe = held.child().stdout.take().expect(/* piped */ "stdout");
    let reader = std::thread::spawn(move || {
        let mut said = Vec::new();
        std::io::Read::read_to_end(&mut pipe, &mut said).is_ok()
    });
    held.child().wait().expect(/* t */ "ended");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!reader.is_finished(), "the control: the pipe is held open");
    held.stop();
    assert!(within(|| reader.is_finished()), "the pipe has ended");
}

/// What a program that ended well left running stays: the updater of a
/// client's CLI is not ours to kill.
#[test]
fn what_a_program_left_on_purpose_stays_when_it_is_released() {
    let dir = folder();
    {
        let mut held = Contained::spawn(&mut program("leaver", dir.path()), Limits::default())
            .expect(/* t */ "spawned");
        let status = held.child().wait().expect(/* t */ "ended");
        assert!(status.success(), "{status}");
        held.release();
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(alive(dir.path()), "it is still there");
    go(dir.path());
}

/// The memory of a program has a ceiling — not on macOS, where the system
/// has none that works.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_program_does_not_take_more_memory_than_it_is_given() {
    let dir = folder();
    let ask = |memory: u64| {
        Contained::spawn(
            &mut program("hungry", dir.path()),
            Limits {
                memory,
                lowest: false,
            },
        )
        .expect(/* t */ "spawned")
        .child()
        .wait()
        .expect(/* t */ "ended")
        .code()
    };
    assert_eq!(ask(0), Some(10), "the control: with no ceiling it is given");
    assert_eq!(ask(512 << 20), Some(11), "and past the ceiling it is not");
}

/// Engramma dies — killed, no line of it runs — and what it contained goes
/// too: the system closes the job.
#[cfg(windows)]
#[test]
fn a_contained_program_does_not_outlive_who_holds_it() {
    let dir = folder();
    let mut keeper = program("keeper", dir.path())
        .spawn()
        .expect(/* t */ "spawned");
    assert!(within(|| alive(dir.path())), "the sleeper is up");
    keeper.kill().expect(/* t */ "killed");
    keeper.wait().expect(/* t */ "ended");
    assert!(within(|| gone(dir.path())), "it went with its holder");
}

#[cfg(windows)]
#[test]
fn the_lowest_priority_is_the_lowest() {
    let dir = folder();
    let ask = |lowest: bool| {
        Contained::spawn(
            &mut program("priority", dir.path()),
            Limits { memory: 0, lowest },
        )
        .expect(/* t */ "spawned")
        .child()
        .wait()
        .expect(/* t */ "ended")
        .code()
    };
    assert_eq!(ask(false), Some(11), "the control: not without asking");
    assert_eq!(ask(true), Some(10));
}
