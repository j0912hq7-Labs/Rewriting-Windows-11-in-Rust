//! Brings the desktop back after a crash.
//!
//! Winlogon restarts a shell that dies: it watches the process behind the shell window and runs
//! `userinit.exe` again when that process ends with any code but 1. Here `ShellAppRuntime.exe` owns
//! that window, so Winlogon watched the wrong process. Both halves were reproduced in a VM on
//! 29716.1001. A crashed `explorer.exe` left an empty screen for good. A crashed `ShellAppRuntime`
//! left Settings and Store apps dead until the next sign-in, and Winlogon's extra `explorer.exe`
//! opened a file window nobody had asked for.
//!
//! So the two are tied together. The runtime goes into a job that only this process holds open:
//! Windows ends it with this process, whatever ended this process, and Winlogon starts the shell
//! again. If the runtime ends alone, the shell starts another one and the `explorer.exe` that
//! Winlogon sends finds nothing to do.
//!
//! An orderly exit (Task Manager's restart, an update) keeps the runtime for the next shell. A runtime
//! that fails again and again is given up, and the desktop then holds the shell window itself.
//! https://learn.microsoft.com/windows/win32/procthread/job-objects
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, GetExitCodeProcess, INFINITE, OpenEventW, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
use windows::core::{Owned, PCWSTR};

use super::super::ffi::{query_process_image_basename_lower, wide};
use super::{FAILURE, LAST_START_HR, RUNTIME_EXE, ownership};

/// While this event exists, an `explorer.exe` without arguments was started for the shell, not for a
/// file window: by Winlogon, or by a script after `taskkill /im explorer.exe`.
const SETTLING: &str = r"Local\S2CShellSettling";
const SETTLE: Duration = Duration::from_secs(10);
/// A runtime that keeps failing is left alone; the next shell or sign-in starts afresh.
const RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(600);

struct Job(HANDLE);
// SAFETY: a job handle is a process-wide kernel handle and nothing here changes it.
unsafe impl Send for Job {}
// SAFETY: as above; every call that takes it may run on any thread.
unsafe impl Sync for Job {}

/// Never closed here. Windows closes it when this process ends, and that is what it is for.
static JOB: OnceLock<Option<Job>> = OnceLock::new();

fn limit(job: HANDLE, flags: JOB_OBJECT_LIMIT) -> windows::core::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = flags;
    // SAFETY: the structure matches its class and outlives the call.
    unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    }
}

/// Programs the runtime starts for the user stay outside the job and outlive the shell.
fn job() -> Option<HANDLE> {
    JOB.get_or_init(|| {
        // SAFETY: no name and no attributes, so no other process gets a handle to it.
        let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|error| log::warn!("s2c-lifeline: no job object: {error}"))
            .ok()?;
        if let Err(error) = limit(
            job,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
        ) {
            log::warn!("s2c-lifeline: no job limits: {error}");
            // SAFETY: created above and not handed out.
            let _ = unsafe { CloseHandle(job) };
            return None;
        }
        Some(Job(job))
    })
    .as_ref()
    .map(|job| job.0)
}

/// Ties the runtime behind the shell window to this process
fn hold() -> Option<Owned<HANDLE>> {
    let (_, pid) = ownership::snapshot();
    if !query_process_image_basename_lower(pid)
        .is_some_and(|name| name.eq_ignore_ascii_case(RUNTIME_EXE))
    {
        log::warn!("s2c-lifeline: no runtime behind the shell window (pid={pid})");
        return None;
    }
    // SAFETY: no pointers; success hands over one handle.
    let runtime = unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE
                | PROCESS_QUERY_LIMITED_INFORMATION
                | PROCESS_SET_QUOTA
                | PROCESS_TERMINATE,
            false,
            pid,
        )
        .map(|handle| Owned::new(handle))
    }
    .map_err(|error| log::warn!("s2c-lifeline: runtime pid={pid} can't be opened: {error}"))
    .ok()?;
    // SAFETY: both handles are open.
    let tied = job().map(|job| unsafe { AssignProcessToJobObject(job, *runtime) });
    log::info!("s2c-lifeline: runtime pid={pid} tied={tied:?}");
    Some(runtime)
}

/// Whether `pid` is a process that has not ended; one that has can still be listed for a while
pub(super) fn runs(pid: u32) -> bool {
    // SAFETY: no pointers; success hands over one handle, waited on without blocking.
    unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid)
            .map(|handle| Owned::new(handle))
            .is_ok_and(|process| WaitForSingleObject(*process, 0) != WAIT_OBJECT_0)
    }
}

/// Waits until the runtime ends and returns its exit code
fn end_of(runtime: &Owned<HANDLE>) -> Option<u32> {
    let mut code = 0;
    // SAFETY: an open process handle and a live out pointer.
    unsafe {
        if WaitForSingleObject(**runtime, INFINITE) != WAIT_OBJECT_0 {
            return None;
        }
        GetExitCodeProcess(**runtime, &mut code).ok()?;
    }
    Some(code)
}

/// Call before the runtime starts. It counts its starts in this key and signs the user out at the
/// seventh in a row with less than five minutes between them. That suits a RemoteApp session, where
/// nobody else would end a crash loop. Here a few restarts of the desktop must not cost anybody
/// unsaved work, and [`RESTARTS`] ends the loop.
pub(super) fn forget_starts() {
    let mut session = 0;
    // SAFETY: reads this process's own session number.
    if unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.is_err() {
        return;
    }
    let path = wide(&format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{session}\{RUNTIME_EXE}"
    ));
    let name = wide("CrashCount");
    let mut key = HKEY::default();
    // SAFETY: NUL-terminated names and a live out pointer; the handle is owned. The runtime makes the
    // key at its first start and fails without the value, so the value is set, never deleted.
    let result = unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return;
        }
        let key = Owned::new(key);
        RegSetValueExW(
            *key,
            PCWSTR(name.as_ptr()),
            None,
            REG_DWORD,
            Some(&0u32.to_le_bytes()),
        )
    };
    if result != ERROR_SUCCESS {
        log::warn!("s2c-lifeline: the runtime's start count stays: {result:?}");
    }
}

fn session_ends() -> bool {
    // SAFETY: a read-only metric of this session.
    super::super::is_quitting() || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0
}

/// Whether one more restart is due, noting it if so
fn may_restart(earlier: &mut VecDeque<Instant>, now: Instant) -> bool {
    while earlier
        .front()
        .is_some_and(|at| now.saturating_duration_since(*at) >= RESTART_WINDOW)
    {
        earlier.pop_front();
    }
    if earlier.len() >= RESTARTS {
        return false;
    }
    earlier.push_back(now);
    true
}

/// Runs on the runtime's own worker for as long as this shell lives. `start` starts the runtime and
/// says whether it answers.
pub(super) fn watch(mut start: impl FnMut() -> bool) {
    let mut earlier = VecDeque::new();
    while let Some(runtime) = hold() {
        let Some(code) = end_of(&runtime) else {
            log::warn!("s2c-lifeline: the runtime can't be watched");
            return;
        };
        drop(runtime);
        settle();
        // A sign-out ends the runtime first. The metric is set by then, but not always at once.
        std::thread::sleep(Duration::from_millis(500));
        if session_ends() {
            return;
        }
        if !may_restart(&mut earlier, Instant::now()) {
            log::error!("s2c-lifeline: the runtime ended again (0x{code:08X}); given up");
            LAST_START_HR.store(FAILURE, Ordering::Release);
            ownership::finish(FAILURE);
            return;
        }
        log::warn!("s2c-lifeline: the runtime ended (0x{code:08X}); starting it again");
        if !start() {
            return;
        }
    }
}

/// Before an orderly exit: the next shell takes the runtime over, and Winlogon has nothing to do.
pub(in crate::s2c_shell) fn let_go() {
    if let Some(Some(job)) = JOB.get()
        && let Err(error) = limit(job.0, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK)
    {
        log::warn!("s2c-lifeline: the runtime can't be kept: {error}");
    }
}

/// Marks the next seconds as a shell restart, see [`SETTLING`]
pub(in crate::s2c_shell) fn settle() {
    let name = wide(SETTLING);
    // SAFETY: a NUL-terminated name; success hands over one handle.
    let event = unsafe { CreateEventW(None, true, false, PCWSTR(name.as_ptr())) };
    let Ok(event) = event.map(|event| event.0 as usize) else {
        return;
    };
    let kept = std::thread::Builder::new()
        .name("s2c-settling".into())
        .spawn(move || {
            std::thread::sleep(SETTLE);
            // SAFETY: the handle made above, closed once.
            let _ = unsafe { CloseHandle(HANDLE(event as *mut _)) };
        });
    if kept.is_err() {
        // SAFETY: as above; the thread never ran.
        let _ = unsafe { CloseHandle(HANDLE(event as *mut _)) };
    }
}

/// Whether an `explorer.exe` without arguments, started next to a running shell, has nothing to do
pub(in crate::s2c_shell) fn sent_for_the_shell() -> bool {
    let name = wide(SETTLING);
    // SAFETY: a NUL-terminated name; success hands over one handle.
    let settling = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(name.as_ptr())) };
    if let Ok(event) = settling {
        // SAFETY: opened above, closed once.
        let _ = unsafe { CloseHandle(event) };
        return true;
    }
    // Only Winlogon runs `userinit.exe`, and it does so before the event above can exist when the
    // runtime has only just died.
    parent().is_some_and(|name| name == "userinit.exe")
}

/// The lower-case name of the program that started this one, while it still runs
fn parent() -> Option<String> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    // SAFETY: no pointers; success hands over one handle.
    let list = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let me = std::process::id();
    // SAFETY: an open snapshot and a sized, writable entry.
    let mut more = unsafe { Process32FirstW(*list, &mut entry) }.is_ok();
    while more {
        if entry.th32ProcessID == me {
            return query_process_image_basename_lower(entry.th32ParentProcessID);
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(*list, &mut entry) }.is_ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runtime_that_keeps_failing_is_left_alone_until_time_has_passed() {
        let mut earlier = VecDeque::new();
        let start = Instant::now();
        for n in 0..RESTARTS {
            assert!(may_restart(
                &mut earlier,
                start + Duration::from_secs(n as u64)
            ));
        }
        assert!(!may_restart(&mut earlier, start + Duration::from_secs(60)));
        // The first of the three is old enough now, the second is not.
        assert!(may_restart(&mut earlier, start + RESTART_WINDOW));
        assert!(!may_restart(&mut earlier, start + RESTART_WINDOW));
    }

    #[test]
    fn a_process_in_the_job_ends_when_the_job_closes_unless_it_was_let_go() {
        use std::os::windows::io::AsRawHandle;
        for keep in [false, true] {
            let mut child = std::process::Command::new("cmd.exe")
                .args(["/d", "/c", "pause"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("cmd.exe starts");
            // SAFETY: no name and no attributes.
            let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }.expect("a job object");
            limit(
                job,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
            )
            .expect("limits");
            // SAFETY: both handles are open.
            unsafe { AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())) }.expect("tied");
            if keep {
                limit(job, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK).expect("let go");
            }
            // SAFETY: the only handle to the job.
            unsafe { CloseHandle(job) }.expect("closed");
            let until = Instant::now() + Duration::from_secs(5);
            let mut ended = child.try_wait().expect("a state").is_some();
            while !ended && !keep && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
                ended = child.try_wait().expect("a state").is_some();
            }
            assert_eq!(ended, !keep, "let go: {keep}");
            if !ended {
                child.kill().expect("the test's own child ends");
            }
            child.wait().expect("the test's own child is gone");
        }
    }

    #[test]
    fn a_settling_shell_is_visible_by_name() {
        // The test's own parent is cargo, never userinit.exe.
        settle();
        assert!(sent_for_the_shell());
    }
}
