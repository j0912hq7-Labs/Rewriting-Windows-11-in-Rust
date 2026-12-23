//! Use the inbox ShellAppRuntime for UWP and Settings activation.
//! Probe on an MTA worker before showing the interactive desktop. Continue
//! to let a slow inbox server acquire the shell window after the UI starts.
//! Work on the foreground thread is bounded separately from host observation.

mod lifeline;
mod ownership;
pub(super) use lifeline::{let_go, sent_for_the_shell, settle};
pub(super) use ownership::publish as publish_desktop;

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{GUID, IUnknown};

use super::ffi::{
    GetClassNameW, GetShellWindow, GetSystemMetrics, GetWindowThreadProcessId, IsWindowVisible,
    query_process_image_basename_lower,
};

/// 4-byte RW `.imrsiv` PE section marker retained for diagnostics / ABI parity.
#[unsafe(link_section = ".imrsiv")]
#[used]
static mut S2C_IMRSIV_MARKER: u32 = 0;

/// `CLSID_ImmersiveShell` (registered dynamically by `ShellAppRuntime.exe`'s `IImmersiveShellController`).
pub const CLSID_IMMERSIVE_SHELL: GUID = GUID::from_u128(0xc2f0_3a33_21f5_47fa_b4bb_1563_62a2_f239);

const RUNTIME_EXE: &str = "ShellAppRuntime.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROBE_WAIT: Duration = Duration::from_millis(800);
const DESKTOP_WAIT: Duration = Duration::from_secs(6);
const BOOT_BUDGET: Duration = Duration::from_secs(45);
// Preserve the original launch budget. Continue observing a live process
// past that boundary without granting extra retries or blocking the UI.
const LATE_OBSERVATION: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_millis(50);
const PENDING: i32 = -1;
const TIMEOUT: i32 = 0x8007_05b4u32 as i32;
const CLASS_MISSING: i32 = 0x8004_0154u32 as i32;
const FAILURE: i32 = 0x8000_4005u32 as i32;
static LAST_START_HR: AtomicI32 = AtomicI32::new(PENDING);

/// Anchors the .imrsiv section against linker GC.
pub fn anchor_imrsiv_section() -> u32 {
    // SAFETY: the immutable four-byte marker is linked into this executable.
    unsafe { std::ptr::read_volatile(&raw const S2C_IMRSIV_MARKER) }
}

/// One request outstanding at a time, even when COM activation stalls. A timeout
/// does not cancel an RPC. Poll its response on the same worker, never fan out
/// workers or try another launch in response to a timeout alone.
struct Probe {
    ask: SyncSender<()>,
    reply: Receiver<i32>,
    pending: bool,
}

impl Probe {
    fn start() -> std::io::Result<Self> {
        let (ask, requests) = sync_channel(1);
        let (send, reply) = sync_channel(1);
        std::thread::Builder::new()
            .name("s2c-imrsiv-probe".into())
            .spawn(move || {
                // SAFETY: a fresh MTA worker owns both COM and every interface.
                let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                if init.is_err() {
                    if send.send(init.0).is_err() {
                        log::debug!("s2c-immersive: caller left before COM initialization");
                    }
                    return;
                }
                while requests.recv().is_ok() {
                    // SAFETY: the system CLSID is fixed. The typed reference is
                    // released in this apartment, before reporting the result.
                    let result: windows::core::Result<IUnknown> = unsafe {
                        CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER)
                    };
                    let hr = result.map_or_else(|error| error.code().0, |_| 0);
                    if send.send(hr).is_err() {
                        break;
                    }
                }
                // SAFETY: balance CoInitializeEx, including S_FALSE.
                unsafe { CoUninitialize() };
            })?;
        Ok(Self {
            ask,
            reply,
            pending: false,
        })
    }

    fn check(&mut self, wait: Duration) -> i32 {
        if !self.pending {
            if self.ask.try_send(()).is_err() {
                return self.reply.try_recv().unwrap_or(FAILURE);
            }
            self.pending = true;
        }
        match self.reply.recv_timeout(wait) {
            Ok(hr) => {
                self.pending = false;
                hr
            }
            Err(RecvTimeoutError::Timeout) => TIMEOUT,
            Err(RecvTimeoutError::Disconnected) => FAILURE,
        }
    }
}

/// Used only by the explicit CLI probe. A diagnostic must never start a runtime.
pub fn probe_immersive_shell_com() -> i32 {
    Probe::start().map_or(FAILURE, |mut probe| probe.check(PROBE_WAIT))
}

/// This allowlist is diagnostic. Missing managed hosts are never started here.
#[derive(Default, Debug)]
struct SessionHosts {
    runtime: Option<u32>,
    input: Option<u32>,
    text_service: Option<u32>,
    infrastructure: Option<u32>,
    search: Option<u32>,
    start: Option<u32>,
}

impl SessionHosts {
    fn record(&mut self, session: u32, entry_session: u32, pid: u32, image: &str) {
        if entry_session != session || pid == 0 {
            return;
        }
        let slot = if image.eq_ignore_ascii_case(RUNTIME_EXE) {
            &mut self.runtime
        } else if image.eq_ignore_ascii_case("TextInputHost.exe") {
            &mut self.input
        } else if image.eq_ignore_ascii_case("ctfmon.exe") {
            &mut self.text_service
        } else if image.eq_ignore_ascii_case("sihost.exe") {
            &mut self.infrastructure
        } else if image.eq_ignore_ascii_case("SearchHost.exe") {
            &mut self.search
        } else if image.eq_ignore_ascii_case("StartMenuExperienceHost.exe") {
            &mut self.start
        } else {
            return;
        };
        slot.get_or_insert(pid);
    }

    fn trace(&self, age: Duration) {
        log::info!(
            "s2c-immersive: observed current session elapsed_ms={} ShellAppRuntime={:?} TextInputHost={:?} ctfmon={:?} sihost={:?} SearchHost={:?} StartMenuExperienceHost={:?}",
            age.as_millis(),
            self.runtime,
            self.input,
            self.text_service,
            self.infrastructure,
            self.search,
            self.start
        );
    }
}

fn trace_session(at: Instant) {
    match session_hosts() {
        Ok(found) => found.trace(at.elapsed()),
        Err(error) => log::warn!("s2c-immersive: current session unavailable: {error}"),
    }
}

fn session_hosts() -> windows::core::Result<SessionHosts> {
    use windows::Win32::System::RemoteDesktop::{
        ProcessIdToSessionId, WTS_PROCESS_INFOW, WTSEnumerateProcessesW, WTSFreeMemory,
    };
    struct Processes(*mut WTS_PROCESS_INFOW);
    impl Drop for Processes {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: this guard owns the original WTSEnumerateProcessesW buffer.
                unsafe { WTSFreeMemory(self.0.cast()) };
            }
        }
    }
    let mut session = 0;
    let mut count = 0;
    let mut raw = std::ptr::null_mut();
    // SAFETY: valid DWORD / array outputs, local machine, documented version 1.
    unsafe {
        ProcessIdToSessionId(std::process::id(), &mut session)?;
        WTSEnumerateProcessesW(None, 0, 1, &mut raw, &mut count)?;
    }
    let guard = Processes(raw);
    if guard.0.is_null() || count == 0 || count > 1_000_000 {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            FAILURE,
        )));
    }
    // SAFETY: all names are owned by the live array supplied by WTS. We examine
    // only entries of this session and keep no other image names or owner data.
    let entries = unsafe { std::slice::from_raw_parts(guard.0, count as usize) };
    let mut found = SessionHosts::default();
    for entry in entries {
        if entry.SessionId != session || entry.ProcessId == 0 || entry.pProcessName.is_null() {
            continue;
        }
        // SAFETY: the terminated name is borrowed only while the WTS guard lives.
        if let Ok(name) = unsafe { entry.pProcessName.to_string() } {
            found.record(session, entry.SessionId, entry.ProcessId, &name);
        }
    }
    Ok(found)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Host {
    Initial,
    Existing(u32),
    Running(u32),
    Exited(u32, Option<i32>),
    Unknown(u32),
}

fn host_state(child: &mut Option<Child>, previous: Host) -> Host {
    let Some(process) = child else {
        return previous;
    };
    let pid = process.id();
    match process.try_wait() {
        Ok(None) => Host::Running(pid),
        Ok(Some(exit)) => Host::Exited(pid, exit.code()),
        Err(_) => Host::Unknown(pid),
    }
}

fn launch_allowed(state: Host, attempts: u8, hr: i32, age: Duration) -> bool {
    hr == CLASS_MISSING
        && match (state, attempts) {
            (Host::Initial, 0) => true,
            (Host::Exited(..), 1) => age >= Duration::from_millis(500),
            _ => false,
        }
}

fn launch_runtime() -> std::io::Result<Child> {
    let system = super::session::system_directory()?;
    let path = Path::new(&system).join(RUNTIME_EXE);
    if !path.is_absolute() || !path.is_file() {
        return Err(std::io::Error::from_raw_os_error(2));
    }
    Command::new(path)
        .current_dir(system)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
}

fn poll_interval(age: Duration) -> Duration {
    if age < DESKTOP_WAIT {
        POLL
    } else if age < Duration::from_secs(15) {
        Duration::from_millis(350)
    } else {
        Duration::from_secs(1)
    }
}

fn observation_budget(state: Host) -> Duration {
    match state {
        Host::Existing(_) | Host::Running(_) | Host::Unknown(_) => LATE_OBSERVATION,
        Host::Initial | Host::Exited(..) => BOOT_BUDGET,
    }
}

fn start_runtime(at: Instant) -> i32 {
    let mut probe = match Probe::start() {
        Ok(probe) => probe,
        Err(error) => {
            log::warn!("s2c-immersive: cannot create COM worker: {error}");
            return FAILURE;
        }
    };
    let mut state = Host::Initial;
    let mut child = None;
    let mut attempts = 0;
    let mut hr = TIMEOUT;
    let mut next_report = Duration::ZERO;
    let mut probes = 0;
    let mut last_state = None;
    let mut late = false;
    while at.elapsed() < observation_budget(state) {
        let wait = PROBE_WAIT.min(observation_budget(state).saturating_sub(at.elapsed()));
        hr = probe.check(wait);
        probes += 1;
        state = host_state(&mut child, state);
        let age = at.elapsed();
        if hr == 0 {
            log::info!(
                "s2c-immersive: COM ready host={state:?} attempts={attempts} checks={probes} elapsed_ms={}",
                age.as_millis()
            );
            log::info!(
                "s2c-immersive: shell at COM readiness={:?}",
                ownership::snapshot()
            );
            hide_runtime_progman();
            return 0;
        }
        if age >= BOOT_BUDGET && !late {
            late = true;
            log::warn!(
                "s2c-immersive: launch window closed host={state:?} elapsed_ms={} shell={:?}; observing without relaunch",
                age.as_millis(),
                ownership::snapshot()
            );
            next_report = age;
        }
        if last_state != Some(state) || age >= next_report {
            log::info!(
                "s2c-immersive: pending host={state:?} hr=0x{:08X} attempts={attempts} checks={probes} elapsed_ms={}",
                hr as u32,
                age.as_millis()
            );
            if age >= Duration::from_secs(5) {
                trace_session(at);
            }
            next_report = age + Duration::from_secs(if late { 15 } else { 5 });
            last_state = Some(state);
        }
        if age < BOOT_BUDGET && launch_allowed(state, attempts, hr, age) {
            // A second launch needs *both* an exited owned child and a
            // successful same-session absence check. Never signal or terminate
            // an existing host. An inconclusive inventory blocks a retry.
            let existing = match session_hosts() {
                Ok(found) => {
                    found.trace(at.elapsed());
                    found.runtime
                }
                Err(error) => {
                    log::warn!("s2c-immersive: session query failed attempts={attempts}: {error}");
                    if attempts > 0 {
                        return hr;
                    }
                    None
                }
            };
            if let Some(pid) = existing.filter(|pid| lifeline::runs(*pid)) {
                state = Host::Existing(pid);
                child = None;
                log::info!("s2c-immersive: waiting for existing session host pid={pid}");
            } else if at.elapsed() < BOOT_BUDGET {
                lifeline::forget_starts();
                match launch_runtime() {
                    Ok(process) => {
                        attempts += 1;
                        state = Host::Running(process.id());
                        log::info!(
                            "s2c-shell: started headless UWP runtime ShellAppRuntime.exe (pid={}) attempt={attempts}",
                            process.id()
                        );
                        child = Some(process);
                    }
                    Err(error) => {
                        log::warn!("s2c-immersive: failed to start system runtime: {error}");
                        return error.raw_os_error().map_or(FAILURE, |code| {
                            windows::core::HRESULT::from_win32(code as u32).0
                        });
                    }
                }
            }
        }
        std::thread::sleep(
            poll_interval(age).min(observation_budget(state).saturating_sub(at.elapsed())),
        );
    }
    state = host_state(&mut child, state);
    trace_session(at);
    log::warn!(
        "s2c-immersive: COM unavailable host={state:?} hr=0x{:08X} attempts={attempts} checks={probes} elapsed_ms={}",
        hr as u32,
        at.elapsed().as_millis()
    );
    hr
}

fn initial_result(status: &AtomicI32, fallback: i32) -> i32 {
    match status.compare_exchange(PENDING, fallback, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fallback,
        Err(finished) => finished,
    }
}

/// Pre-desktop responsiveness is independent of the longer, bounded diagnostic
/// in the worker. A late success is authoritative, including a timeout race.
pub fn prepare_before_desktop() -> i32 {
    let _ = anchor_imrsiv_section();
    // SAFETY: SM_CLEANBOOT is a read-only metric.
    if unsafe { GetSystemMetrics(67) } != 0 {
        ownership::safe_mode();
        LAST_START_HR.store(0, Ordering::Release);
        log::info!("s2c-shell: Safe Mode, skipped ShellAppRuntime bootstrap");
        return 0;
    }
    ownership::begin();
    LAST_START_HR.store(PENDING, Ordering::Release);
    let (tx, rx) = sync_channel(1);
    let at = Instant::now();
    let started = std::thread::Builder::new()
        .name("s2c-imrsiv-boot".into())
        .spawn(move || {
            let run = |at| {
                let hr = start_runtime(at);
                LAST_START_HR.store(hr, Ordering::Release);
                ownership::finish(hr);
                hr
            };
            let hr = run(at);
            if tx.send(hr).is_err() || at.elapsed() >= DESKTOP_WAIT {
                log::info!(
                    "s2c-immersive: background result hr=0x{:08X} elapsed_ms={}",
                    hr as u32,
                    at.elapsed().as_millis()
                );
            }
            if hr == 0 {
                lifeline::watch(|| {
                    ownership::begin();
                    LAST_START_HR.store(PENDING, Ordering::Release);
                    run(Instant::now()) == 0
                });
            }
        });
    let hr = if let Err(error) = started {
        log::error!("s2c-shell: immersive worker unavailable: {error}");
        ownership::finish(FAILURE);
        FAILURE
    } else {
        match rx.recv_timeout(DESKTOP_WAIT.saturating_sub(at.elapsed())) {
            Ok(value) => value,
            Err(RecvTimeoutError::Disconnected) => FAILURE,
            Err(RecvTimeoutError::Timeout) => {
                log::warn!("s2c-immersive: startup wait expired; observing in background");
                TIMEOUT
            }
        }
    };
    initial_result(&LAST_START_HR, hr)
}

pub fn last_start_hr() -> i32 {
    LAST_START_HR.load(Ordering::Acquire)
}

fn is_runtime_placeholder(image: &str, class: &str) -> bool {
    image.eq_ignore_ascii_case(RUNTIME_EXE) && class.eq_ignore_ascii_case("Progman")
}

/// Only the currently registered shell placeholder may overlap our desktop.
/// Sending window-style messages to all of ShellAppRuntime's COM and broker
/// windows risks blocking the receiving STA and our own foreground thread.
/// https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-showwindowasync
pub fn hide_runtime_progman() {
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindowAsync};
    // SAFETY: GetShellWindow returns a nullable handle owned by USER32.
    let hwnd = unsafe { GetShellWindow() };
    // SAFETY: a stale or invalid handle will be reported as not visible.
    if hwnd.is_null() || unsafe { IsWindowVisible(hwnd) } == 0 {
        return;
    }
    let mut pid = 0;
    // SAFETY: local DWORD output and a handle valid for this query.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 || pid == std::process::id() {
        return;
    }
    let mut class = [0u16; 128];
    // SAFETY: class is an owned UTF-16 buffer and the size is given in characters.
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    if len <= 0 {
        return;
    }
    let class = String::from_utf16_lossy(&class[..len as usize]);
    if query_process_image_basename_lower(pid)
        .is_some_and(|name| is_runtime_placeholder(&name, &class))
        // SAFETY: verify ownership again immediately before scheduling the hide.
        && hwnd == unsafe { GetShellWindow() }
    {
        // SAFETY: hwnd is still the verified, visible, inbox Progman placeholder.
        let posted = unsafe { ShowWindowAsync(windows::Win32::Foundation::HWND(hwnd), SW_HIDE) };
        if !posted.as_bool() {
            log::warn!("s2c-shell: placeholder hide request declined for pid={pid}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_snapshot_records_only_known_hosts_in_current_session() {
        let mut hosts = SessionHosts::default();
        hosts.record(2, 1, 1476, "TextInputHost.exe");
        hosts.record(2, 2, 1390, "TextInputHost.exe.other");
        hosts.record(2, 2, 0, "TextInputHost.exe");
        assert_eq!(hosts.input, None);
        hosts.record(2, 2, 7268, "TEXTINPUTHOST.EXE");
        hosts.record(2, 2, 4212, "CTFMON.EXE");
        hosts.record(2, 2, 1344, "sihost.exe");
        hosts.record(2, 2, 6912, "SearchHost.exe");
        hosts.record(2, 2, 6904, "StartMenuExperienceHost.exe");
        assert_eq!(hosts.input, Some(7268));
        assert_eq!(hosts.text_service, Some(4212));
        assert_eq!(hosts.infrastructure, Some(1344));
        assert_eq!(hosts.search, Some(6912));
        assert_eq!(hosts.start, Some(6904));
        assert_eq!(hosts.runtime, None);
    }

    #[test]
    fn duplicate_hosts_do_not_override_the_first_same_session_runtime() {
        let mut hosts = SessionHosts::default();
        hosts.record(3, 2, 2012, RUNTIME_EXE);
        hosts.record(3, 3, 7176, "ShellAppRuntime.exe.bak");
        assert_eq!(hosts.runtime, None);
        hosts.record(3, 3, 6012, "shellappruntime.exe");
        hosts.record(3, 3, 7412, RUNTIME_EXE);
        assert_eq!(hosts.runtime, Some(6012));
        assert_eq!(hosts.input, None);
    }

    #[test]
    fn immersive_shell_guid_matches_windows_11_29716_contract() {
        assert_eq!(
            CLSID_IMMERSIVE_SHELL,
            GUID::from_values(
                0xc2f0_3a33,
                0x21f5,
                0x47fa,
                [0xb4, 0xbb, 0x15, 0x63, 0x62, 0xa2, 0xf2, 0x39]
            )
        );
    }

    #[test]
    fn observation_of_a_late_host_never_extends_foreground_or_retry_budget() {
        assert_eq!(DESKTOP_WAIT, Duration::from_secs(6));
        assert_eq!(BOOT_BUDGET, Duration::from_secs(45));
        assert_eq!(observation_budget(Host::Initial), BOOT_BUDGET);
        assert_eq!(observation_budget(Host::Exited(1316, Some(2))), BOOT_BUDGET);
        for state in [
            Host::Running(1316),
            Host::Existing(1316),
            Host::Unknown(1316),
        ] {
            assert_eq!(observation_budget(state), Duration::from_secs(180));
            assert!(!launch_allowed(
                state,
                1,
                CLASS_MISSING,
                Duration::from_secs(52)
            ));
        }
    }

    #[test]
    fn only_exit_and_missing_registration_allow_one_additional_launch() {
        let ready = Duration::from_secs(3);
        assert!(launch_allowed(Host::Initial, 0, CLASS_MISSING, ready));
        assert!(!launch_allowed(Host::Initial, 0, TIMEOUT, ready));
        let exited = Host::Exited(11, Some(2));
        assert!(launch_allowed(exited, 1, CLASS_MISSING, ready));
        assert!(!launch_allowed(exited, 1, 0, ready));
        assert!(!launch_allowed(exited, 1, TIMEOUT, ready));
        assert!(!launch_allowed(exited, 1, CLASS_MISSING, POLL));
        assert!(!launch_allowed(exited, 2, CLASS_MISSING, ready));
        for state in [Host::Existing(11), Host::Unknown(11), Host::Running(11)] {
            assert!(!launch_allowed(state, 1, CLASS_MISSING, ready));
            assert!(!launch_allowed(state, 0, CLASS_MISSING, ready));
        }
    }

    #[test]
    fn blocked_rpc_keeps_one_outstanding_request() {
        let (ask, requests) = sync_channel(1);
        let (send, reply) = sync_channel(1);
        let mut probe = Probe {
            ask,
            reply,
            pending: false,
        };
        assert_eq!(probe.check(Duration::ZERO), TIMEOUT);
        requests.try_recv().expect("one request");
        for _ in 0..64 {
            assert_eq!(probe.check(Duration::ZERO), TIMEOUT);
        }
        assert!(requests.try_recv().is_err());
        send.try_send(0).unwrap();
        assert_eq!(probe.check(Duration::ZERO), 0);
        assert!(!probe.pending);
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn late_success_is_not_lost_to_the_desktop_timeout() {
        let status = AtomicI32::new(PENDING);
        assert_eq!(initial_result(&status, TIMEOUT), TIMEOUT);
        status.store(0, Ordering::Release);
        assert_eq!(initial_result(&status, TIMEOUT), 0);
        assert_eq!(status.load(Ordering::Acquire), 0);
    }

    #[test]
    fn cold_logon_and_background_checks_have_separate_budgets() {
        assert_eq!(DESKTOP_WAIT, Duration::from_secs(6));
        assert_eq!(poll_interval(Duration::ZERO), POLL);
        assert_eq!(poll_interval(DESKTOP_WAIT), Duration::from_millis(350));
        assert_eq!(poll_interval(BOOT_BUDGET), Duration::from_secs(1));
    }

    #[test]
    fn shell_app_runtime_is_an_inbox_executable_relative_to_system32() {
        assert_eq!(RUNTIME_EXE, "ShellAppRuntime.exe");
        assert_eq!(Path::new(RUNTIME_EXE).components().count(), 1);
    }

    #[test]
    fn imrsiv_section_anchor_is_accessible() {
        assert_eq!(anchor_imrsiv_section(), 0);
    }

    #[test]
    fn only_the_inbox_progman_placeholder_is_a_candidate_for_hiding() {
        assert!(is_runtime_placeholder("shellappruntime.exe", "Progman"));
        assert!(!is_runtime_placeholder(
            "ShellAppRuntime.exe",
            "ApplicationFrameWindow"
        ));
        assert!(!is_runtime_placeholder(
            "ShellAppRuntime.exe",
            "OleMainThreadWndClass"
        ));
        assert!(!is_runtime_placeholder("Explorer.exe", "Progman"));
    }
}
