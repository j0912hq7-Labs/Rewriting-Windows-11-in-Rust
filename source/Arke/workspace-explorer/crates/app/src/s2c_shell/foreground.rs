//! Keep the user-selected window tied to its actual HWND. On Windows 11,
//! ApplicationFrameHost can own multiple unrelated application frames. When
//! minimized, an app's CoreWindow can be temporarily detached from its frame.
use super::ffi::{self, HWND};
use super::window_cycle::Window;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, HWND as WinHandle, SetLastError, WIN32_ERROR,
};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, IsWindowEnabled, LASTINPUTINFO,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    GetLastActivePopup, SHOW_WINDOW_CMD, SW_RESTORE, ShowWindowAsync, WM_NULL,
};

/// How long a busy program may take to answer. Windows itself takes one for hung after 5 seconds,
/// and from then on the question returns at once.
const ANSWER_MS: u32 = 800;

pub(super) fn current() -> HWND {
    // SAFETY: null is a valid transient result.
    unsafe { ffi::GetForegroundWindow() }
}

pub(super) fn window(hwnd: HWND) -> Option<Window> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    // SAFETY: reads the thread and owning process of this live handle.
    let tid = unsafe { ffi::GetWindowThreadProcessId(hwnd, &raw mut pid) };
    (tid != 0 && pid != 0).then_some(Window {
        hwnd: hwnd as usize,
        pid,
        tid,
    })
}

/// Where the keyboard belongs in a window: in the dialog that the user has to answer first, or in
/// the window itself.
pub(super) fn keyboard_of(hwnd: HWND) -> HWND {
    // SAFETY: plain queries. A stale handle gives null or itself.
    unsafe {
        let last = GetLastActivePopup(WinHandle(hwnd));
        if ffi::IsWindowVisible(last.0) != 0 && IsWindowEnabled(last).as_bool() {
            last.0
        } else {
            hwnd
        }
    }
}

/// Whether the program behind a window handles its messages. `ShowWindow` waits for it without a
/// limit, so a program that hangs would stop the desktop, the taskbar and the shell's keys too.
pub(super) fn answers(hwnd: HWND) -> bool {
    let mut result = 0;
    // SAFETY: the message has no parameters. USER32 writes only the local result.
    unsafe {
        ffi::SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            0,
            0,
            ffi::SMTO_ABORTIFHUNG,
            ANSWER_MS,
            &raw mut result,
        ) != 0
    }
}

/// What the title bar of a window asks it for. This reaches a program with more rights than the
/// shell (one of another account, or of Windows itself), where `ShowWindow` is refused.
fn title_bar(command: i32) -> Option<usize> {
    match command {
        ffi::SW_MINIMIZE => Some(ffi::SC_MINIMIZE),
        ffi::SW_RESTORE => Some(ffi::SC_RESTORE),
        _ => None,
    }
}

/// `ShowWindow`, or what the title bar would ask for when that is refused. Returns what Windows
/// said to `ShowWindow`, for the log: only the window's state tells what came of it.
pub(super) fn change(hwnd: HWND, command: i32) -> u32 {
    // SAFETY: this thread's own value, so that what is read below is from the call between them.
    // The result of the call itself only says whether the window was visible before.
    let error = unsafe {
        SetLastError(WIN32_ERROR(0));
        let _ = ffi::ShowWindow(hwnd, command);
        ffi::GetLastError()
    };
    // SAFETY: a plain query.
    let minimized = || unsafe { ffi::IsIconic(hwnd) } != 0;
    if error == ERROR_ACCESS_DENIED.0
        && let Some(request) = title_bar(command)
        && minimized() != (command == ffi::SW_MINIMIZE)
    {
        let mut result = 0;
        // SAFETY: the message has no pointers. USER32 writes only the local result.
        unsafe {
            ffi::SendMessageTimeoutW(
                hwnd,
                ffi::WM_SYSCOMMAND,
                request,
                0,
                ffi::SMTO_ABORTIFHUNG,
                ANSWER_MS,
                &raw mut result,
            )
        };
        log::info!(
            "s2c-shell: hwnd={:#x} has more rights, asked by its title bar cmd={command} minimized={}",
            hwnd as usize,
            minimized()
        );
    }
    error
}

/// [`change`] for the window of any program. One that doesn't answer gets the request in its
/// queue and follows when it goes on.
pub(super) fn show(hwnd: HWND, command: i32) {
    if answers(hwnd) {
        change(hwnd, command);
        return;
    }
    // SAFETY: the same request, which doesn't wait for the window's thread.
    let mut posted =
        unsafe { ShowWindowAsync(WinHandle(hwnd), SHOW_WINDOW_CMD(command)) }.as_bool();
    if !posted && let Some(request) = title_bar(command) {
        // SAFETY: a request without pointers.
        posted = unsafe { ffi::PostMessageW(hwnd, ffi::WM_SYSCOMMAND, request, 0) } != 0;
    }
    log::warn!(
        "s2c-shell: no answer from hwnd={:#x}, cmd={command} posted={posted}",
        hwnd as usize
    );
}

/// Asks a window to close. The program may ask the user first, or refuse.
pub(super) fn close(hwnd: HWND) {
    // SAFETY: this thread's own value, so that what is read below is from the request between
    // them, which has no pointers.
    let (posted, error) = unsafe {
        SetLastError(WIN32_ERROR(0));
        let posted = ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0) != 0;
        (posted, ffi::GetLastError())
    };
    if !posted && error == ERROR_ACCESS_DENIED.0 {
        // SAFETY: what the X of the title bar asks for, which reaches a program with more rights.
        let asked = unsafe { ffi::PostMessageW(hwnd, ffi::WM_SYSCOMMAND, ffi::SC_CLOSE, 0) } != 0;
        log::info!(
            "s2c-shell: hwnd={:#x} has more rights, asked by its title bar to close: {asked}",
            hwnd as usize
        );
    }
}

pub(super) fn class(hwnd: HWND, expected: &str) -> bool {
    let mut name = [0u16; 80];
    // SAFETY: the actual length never exceeds the fixed-size buffer.
    let n = unsafe { ffi::GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    n > 0
        && name[..n as usize]
            .iter()
            .copied()
            .eq(expected.encode_utf16())
}

pub(super) fn frame_child(hwnd: HWND) -> Option<HWND> {
    if !class(hwnd, "ApplicationFrameWindow") {
        return None;
    }
    let child = ffi::wide("Windows.UI.Core.CoreWindow");
    // SAFETY: only a direct child of this exact frame may establish identity.
    Some(unsafe { ffi::FindWindowExW(hwnd, null_mut(), child.as_ptr(), null()) })
}

/// The process that 结束任务 ends. A Store app's frame belongs to the program that draws the frames
/// of all Store apps, so there the window inside counts: `app` is its process, 0 when it isn't in
/// the frame.
fn process_to_end(owner: u32, app: Option<u32>, shell: u32) -> Option<u32> {
    let pid = app.unwrap_or(owner);
    (pid != 0 && pid != shell).then_some(pid)
}

/// 结束任务: ends the program behind a window. One that nobody knows (a minimized Store app has
/// its window outside its frame) or that may not be ended is asked to close.
pub(super) fn end_task(hwnd: HWND) {
    let owner = |hwnd| window(hwnd).map_or(0, |window| window.pid);
    let app = frame_child(hwnd).map(owner);
    let ended = process_to_end(owner(hwnd), app, std::process::id()).is_some_and(|pid| {
        // SAFETY: a plain request. The handle is closed below.
        let process = unsafe { ffi::OpenProcess(ffi::PROCESS_TERMINATE, 0, pid) };
        let ended = !process.is_null()
            // SAFETY: a handle with the right to end the process.
            && unsafe { ffi::TerminateProcess(process, super::fm_recovery::end_code(pid)) } != 0;
        if ended {
            log::info!("s2c-shell: end task, hwnd={:#x} pid={pid}", hwnd as usize);
        } else {
            let error = std::io::Error::last_os_error();
            log::warn!("s2c-shell: end task, pid={pid}: {error}");
        }
        if !process.is_null() {
            // SAFETY: opened above, closed once.
            unsafe { ffi::CloseHandle(process) };
        }
        ended
    });
    if !ended {
        log::info!(
            "s2c-shell: end task, hwnd={:#x} asked to close",
            hwnd as usize
        );
        close(hwnd);
    }
}

/// Called only on an initialized COM worker. For a temporarily detached
/// CoreWindow the frame property's exact AUMID is the remaining useful proof.
fn property_id(frame: HWND) -> Option<String> {
    // SAFETY: read a property of this exact frame. The interface remains local.
    let store = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(WinHandle(frame)) }.ok()?;
    let key = PKEY_AppUserModel_ID;
    // SAFETY: the property key lives through the COM read.
    let id = unsafe { store.GetValue(&raw const key) }.ok()?.to_string();
    s2c_app_catalog::launch_target(&id).map(|_| id)
}

fn matches_target(
    activated: u32,
    owner: u32,
    child: Option<u32>,
    property: Option<&str>,
    id: &str,
) -> bool {
    if activated == 0 || owner == 0 {
        return false;
    }
    if let Some(explicit) = property {
        return explicit.eq_ignore_ascii_case(id);
    }
    match child {
        Some(core) => core != 0 && core == activated,
        None => owner == activated,
    }
}

fn belongs(win: Window, activated: u32, id: &str) -> bool {
    let hwnd = win.hwnd as HWND;
    match frame_child(hwnd) {
        Some(child) => {
            let child_pid = window(child).map_or(0, |view| view.pid);
            if child_pid != 0 && child_pid != activated {
                return false;
            }
            matches_target(
                activated,
                win.pid,
                Some(child_pid),
                property_id(hwnd).as_deref(),
                id,
            )
        }
        None => matches_target(activated, win.pid, None, None, id),
    }
}

pub(super) fn top_level() -> Vec<Window> {
    unsafe extern "system" fn collect(hwnd: HWND, context: isize) -> i32 {
        if context != 0
            && let Some(win) = window(hwnd)
        {
            // SAFETY: stack-owned Vec lives through this synchronous enumeration.
            unsafe {
                (*(context as *mut Vec<Window>)).push(win);
            }
        }
        1
    }
    let mut result = Vec::<Window>::new();
    // SAFETY: no COM or activation is attempted from the callback.
    unsafe {
        let _ = ffi::EnumWindows(collect, (&raw mut result) as isize);
    }
    result
}

pub(super) fn input_stamp() -> Option<u32> {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: output contains only a session-local input timestamp.
    unsafe { GetLastInputInfo(&raw mut input) }
        .as_bool()
        .then_some(input.dwTime)
}

pub(super) struct Intent {
    initial: usize,
    last_input: Option<u32>,
    start: Instant,
}
impl Intent {
    pub(super) fn capture() -> Self {
        Self {
            initial: current() as usize,
            last_input: input_stamp(),
            start: Instant::now(),
        }
    }

    /// Bounded work on the existing package-launch worker, never on the
    /// desktop thread. Do not make a late activation override another app
    /// chosen by the user while the package was starting.
    pub(super) fn confirm(&self, activated: u32, id: &str) {
        if activated == 0 {
            return;
        }
        let mut requested = None;
        let mut tries = 0u32;
        loop {
            let foreground = current();
            if !foreground.is_null()
                && !ffi::is_window_cloaked(foreground)
                && let Some(front) = window(foreground)
                && belongs(front, activated, id)
            {
                log::info!(
                    "s2c-activation: pid={activated} foreground={:#x} host_pid={} verified=true elapsed_ms={}",
                    front.hwnd,
                    front.pid,
                    self.start.elapsed().as_millis()
                );
                return;
            }
            if self.start.elapsed() >= Duration::from_millis(4000)
                || (!foreground.is_null()
                    && foreground as usize != self.initial
                    && !ffi::is_window_cloaked(foreground)
                    && input_stamp() != self.last_input)
            {
                break;
            }
            let found = top_level().into_iter().find(|win| {
                let root = win.hwnd as HWND;
                (win.pid == activated || class(root, "ApplicationFrameWindow"))
                    && super::taskbar::is_taskbar_window(root)
                    && belongs(*win, activated, id)
                    && window(root) == Some(*win)
            });
            if let Some(win) = found {
                let root = win.hwnd as HWND;
                if requested != Some(win) {
                    requested = Some(win);
                    tries = 0;
                }
                if tries >= 4 {
                    break;
                }
                tries += 1;
                // SAFETY: the visible top-level window has an exact activation
                // PID, an attached CoreWindow with that PID, or the matching
                // AUMID. USER32 retains authority over foreground activation.
                unsafe {
                    if ffi::IsIconic(root) != 0 {
                        let _ = ShowWindowAsync(WinHandle(root), SW_RESTORE);
                    }
                    let _ = ffi::SetForegroundWindow(root);
                }
            }
            std::thread::sleep(Duration::from_millis(if found.is_some() { 85 } else { 70 }));
        }
        log::warn!(
            "s2c-activation: pid={activated} requested={requested:?} foreground={:#x} verified=false elapsed_ms={}",
            current() as usize,
            self.start.elapsed().as_millis()
        );
    }
}

// A short, one-shot correction for a shell broker gaining foreground on Win
// release. Identity includes the HWND even when host process and thread match.
#[derive(Clone, Copy)]
pub(super) struct ReturnFocus {
    target: Window,
    predecessor: usize,
    last_input: Option<u32>,
    start: Instant,
}
impl ReturnFocus {
    pub(super) fn new(target: Window) -> Self {
        Self {
            target,
            predecessor: current() as usize,
            last_input: input_stamp(),
            start: Instant::now(),
        }
    }
    pub(super) fn poll(self) -> bool {
        let win = self.target;
        let hwnd = win.hwnd as HWND;
        let front = current();
        let elapsed = self.start.elapsed().as_millis();
        if window(hwnd) != Some(win) {
            return false;
        }
        // A restored UWP frame can remain cloaked for a short time while its
        // CoreWindow is being reattached. Never activate an invisible handle.
        if ffi::is_window_cloaked(hwnd) {
            return elapsed < 560;
        }
        // SAFETY: verifies this is still a live, visible, restored window.
        if unsafe { ffi::IsWindowVisible(hwnd) == 0 || ffi::IsIconic(hwnd) != 0 } {
            return false;
        }
        if front != hwnd {
            // A user switching to another visible app supersedes this intent.
            // During SW_RESTORE a second frame in the same host can still
            // be transiently active. Permit a retry only without new input.
            let matching_host = !front.is_null()
                && front as usize == self.predecessor
                && self.last_input.is_some()
                && self.last_input == input_stamp()
                && class(hwnd, "ApplicationFrameWindow")
                && class(front, "ApplicationFrameWindow")
                && window(front).is_some_and(|other| other.pid == win.pid);
            if !front.is_null() && !ffi::is_window_cloaked(front) && !matching_host {
                log::info!(
                    "s2c-focus: requested={:#x} foreground={:#x} superseded=true elapsed_ms={elapsed}",
                    win.hwnd,
                    front as usize
                );
                return false;
            }
            // SAFETY: identity, visibility, and the stale foreground state
            // were checked just above. Never attach to foreign input queues.
            unsafe {
                let _ = ffi::SetForegroundWindow(hwnd);
            }
        }
        if elapsed >= 560 {
            let observed = current();
            log::info!(
                "s2c-focus: requested={:#x} foreground={:#x} verified={} elapsed_ms={elapsed}",
                win.hwnd,
                observed as usize,
                observed == hwnd
            );
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_pid_does_not_identify_a_frame() {
        let calc = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        let store = "Microsoft.WindowsStore_8wekyb3d8bbwe!App";
        assert!(matches_target(2484, 6808, Some(2484), None, calc));
        assert!(!matches_target(2484, 6808, Some(4276), None, calc));
        assert!(!matches_target(6808, 6808, Some(0), None, calc));
        assert!(!matches_target(2484, 6808, Some(2484), Some(store), calc));
        assert!(matches_target(2484, 6808, Some(0), Some(calc), calc));
        assert!(matches_target(2484, 2484, None, None, calc));
        assert!(!matches_target(0, 0, None, None, calc));
    }

    #[test]
    fn ending_a_store_app_is_about_the_window_in_the_frame() {
        let (frames, app, shell) = (6808, 2484, 100);
        assert_eq!(process_to_end(frames, Some(app), shell), Some(app));
        assert_eq!(process_to_end(frames, Some(0), shell), None, "minimized");
        assert_eq!(process_to_end(app, None, shell), Some(app));
        assert_eq!(process_to_end(shell, None, shell), None);
        assert_eq!(process_to_end(0, None, shell), None);
    }

    const OWNER: &str = "S2C_TEST_WINDOW_CLASS";
    const CLOSED: i32 = 42;

    /// With a program of its own behind the window. The frame of a minimized Store app used to
    /// take the program behind all of them with it.
    #[test]
    fn end_task_leaves_the_program_behind_the_frames_alone() {
        use std::io::{BufRead, BufReader};
        for (class, code) in [("ApplicationFrameWindow", CLOSED), ("S2C.Test.Program", 1)] {
            let mut program = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "s2c_shell::foreground::tests::a_program"])
                .args(["--ignored", "--nocapture"])
                .env(OWNER, class)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            let hwnd = BufReader::new(program.stdout.take().unwrap())
                .lines()
                .find_map(|line| line.ok()?.split_once("window=")?.1.parse::<usize>().ok())
                .expect("its window");
            end_task(hwnd as HWND);
            let ended = program.wait().unwrap();
            assert_eq!(ended.code(), Some(code), "{class}");
        }
    }

    #[test]
    #[ignore = "started by end_task_leaves_the_program_behind_the_frames_alone"]
    #[expect(clippy::print_stdout, reason = "tells the other test its window")]
    fn a_program() {
        unsafe extern "system" fn procedure(
            hwnd: HWND,
            message: u32,
            w: ffi::WPARAM,
            l: ffi::LPARAM,
        ) -> ffi::LRESULT {
            if message == ffi::WM_CLOSE {
                std::process::exit(CLOSED);
            }
            // SAFETY: the message as it came.
            unsafe { ffi::DefWindowProcW(hwnd, message, w, l) }
        }
        let Ok(class) = std::env::var(OWNER) else {
            return;
        };
        let class = ffi::wide(&class);
        // SAFETY: a class of this process; the name outlives the call.
        unsafe {
            let mut wc: ffi::WNDCLASSEXW = std::mem::zeroed();
            wc.cb_size = size_of::<ffi::WNDCLASSEXW>() as u32;
            wc.lpfn_wnd_proc = Some(procedure);
            wc.lpsz_class_name = class.as_ptr();
            assert_ne!(ffi::RegisterClassExW(&raw const wc), 0);
        }
        // SAFETY: a hidden window of the class just made.
        let hwnd = unsafe {
            ffi::CreateWindowExW(
                ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_NOACTIVATE,
                class.as_ptr(),
                null(),
                ffi::WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        println!("window={}", hwnd as usize);
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            std::process::exit(7); // Nobody ended it.
        });
        // SAFETY: this thread's own messages, with a buffer for them.
        unsafe {
            let mut message = std::mem::zeroed();
            while ffi::GetMessageW(&raw mut message, null_mut(), 0, 0) > 0 {
                ffi::DispatchMessageW(&raw const message);
            }
        }
    }

    const WINDOW: &str = "window=";
    /// Not a command of `ShowWindow`.
    const CLOSE: i32 = ffi::SC_CLOSE as i32;

    /// Starts a test of this program with fewer rights than this process has, for the window
    /// `hwnd`, and waits for it. Returns how it ended.
    fn with_fewer_rights(test: &str, hwnd: HWND, command: i32) -> u32 {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            CreateWellKnownSid, DuplicateTokenEx, PSID, SID_AND_ATTRIBUTES, SecurityImpersonation,
            SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
            TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel, TokenPrimary, WinLowLabelSid,
        };
        use windows::Win32::System::Threading::{
            CREATE_NO_WINDOW, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess,
            OpenProcessToken, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
        };
        use windows::core::{PCWSTR, PWSTR};
        const SE_GROUP_INTEGRITY: u32 = 0x20;
        let program = std::env::current_exe().unwrap();
        let program = program.to_str().unwrap();
        let mut line = ffi::wide(&format!(
            "\"{program}\" --exact s2c_shell::foreground::tests::{test} --ignored {WINDOW}{} command={command}",
            hwnd as usize
        ));
        // SAFETY: a copy of this process's own token, with less in it. Every pointer is to a local
        // of the right size, and the handles are closed once.
        unsafe {
            let (mut own, mut token) = (HANDLE::default(), HANDLE::default());
            let rights =
                TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
            OpenProcessToken(GetCurrentProcess(), rights, &raw mut own).unwrap();
            DuplicateTokenEx(
                own,
                rights,
                None,
                SecurityImpersonation,
                TokenPrimary,
                &raw mut token,
            )
            .unwrap();
            let mut sid = [0u64; 9];
            let mut size = size_of_val(&sid) as u32;
            let sid = PSID(sid.as_mut_ptr().cast());
            CreateWellKnownSid(WinLowLabelSid, None, Some(sid), &raw mut size).unwrap();
            let label = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES {
                    Sid: sid,
                    Attributes: SE_GROUP_INTEGRITY,
                },
            };
            let size = size_of_val(&label) as u32;
            SetTokenInformation(token, TokenIntegrityLevel, (&raw const label).cast(), size)
                .unwrap();
            let start = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut process = PROCESS_INFORMATION::default();
            CreateProcessAsUserW(
                Some(token),
                PCWSTR::null(),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_NO_WINDOW,
                None,
                PCWSTR::null(),
                &raw const start,
                &raw mut process,
            )
            .unwrap();
            let mut code = u32::MAX;
            // The window's thread is another one, so waiting here doesn't stop it.
            WaitForSingleObject(process.hProcess, 60_000);
            GetExitCodeProcess(process.hProcess, &raw mut code).unwrap();
            for handle in [process.hThread, process.hProcess, token, own] {
                CloseHandle(handle).unwrap();
            }
            code
        }
    }

    #[test]
    #[ignore = "started by a_program_with_more_rights_is_minimized_restored_and_closed"]
    fn the_shell_with_fewer_rights() {
        let number = |name: &str| {
            std::env::args().find_map(|arg| arg.strip_prefix(name)?.parse::<usize>().ok())
        };
        let (Some(hwnd), Some(command)) = (number(WINDOW), number("command=")) else {
            return;
        };
        let (hwnd, command) = (hwnd as HWND, i32::try_from(command).unwrap());
        if command == CLOSE {
            let start = Instant::now();
            close(hwnd);
            // SAFETY: a plain query.
            while unsafe { ffi::IsWindow(hwnd) } != 0 {
                assert!(start.elapsed() < Duration::from_secs(30), "still there");
                std::thread::sleep(Duration::from_millis(5));
            }
            return;
        }
        assert_eq!(change(hwnd, command), ERROR_ACCESS_DENIED.0);
        // SAFETY: a plain query.
        let minimized = unsafe { ffi::IsIconic(hwnd) } != 0;
        assert_eq!(minimized, command == ffi::SW_MINIMIZE);
    }

    /// The window is off the screen and never the active one. The program that asks has fewer
    /// rights than this one, as the shell has beside a program of Windows itself.
    #[test]
    fn a_program_with_more_rights_is_minimized_restored_and_closed() {
        let (tell, told) = std::sync::mpsc::channel();
        let program = std::thread::spawn(move || {
            let class = ffi::wide("STATIC");
            // SAFETY: a window of this thread, made of a class of Windows' own, and its messages.
            unsafe {
                let hwnd = ffi::CreateWindowExW(
                    ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    null(),
                    ffi::WS_POPUP | ffi::WS_VISIBLE,
                    -32_000,
                    -32_000,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                tell.send(hwnd as usize).unwrap();
                let mut msg = std::mem::zeroed();
                while ffi::IsWindow(hwnd) != 0
                    && ffi::GetMessageW(&raw mut msg, null_mut(), 0, 0) > 0
                {
                    ffi::DispatchMessageW(&raw const msg);
                }
            }
        });
        let hwnd = told.recv().unwrap() as HWND;
        for command in [ffi::SW_MINIMIZE, ffi::SW_RESTORE, CLOSE] {
            assert_eq!(
                with_fewer_rights("the_shell_with_fewer_rights", hwnd, command),
                0,
                "command {command}"
            );
        }
        program.join().unwrap();
    }

    /// The window is off the screen and never the active one.
    #[test]
    fn a_program_that_hangs_is_not_waited_for() {
        let (tell, told) = std::sync::mpsc::channel();
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        let program = std::thread::spawn(move || {
            let class = ffi::wide("STATIC");
            // SAFETY: a window of this thread, made of a class of Windows' own.
            let hwnd = unsafe {
                ffi::CreateWindowExW(
                    ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    null(),
                    ffi::WS_POPUP,
                    -32_000,
                    -32_000,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            tell.send(hwnd as usize).unwrap();
            // It hangs here. The limit is for a caller that waits for it.
            let _ = wait.recv_timeout(Duration::from_secs(20));
            // SAFETY: the message is this thread's own, and the loop ends with its window.
            unsafe {
                let mut msg = std::mem::zeroed();
                while ffi::IsWindow(hwnd) != 0
                    && ffi::GetMessageW(&raw mut msg, null_mut(), 0, 0) > 0
                {
                    ffi::DispatchMessageW(&raw const msg);
                }
            }
        });
        let hwnd = told.recv().unwrap() as HWND;
        // SAFETY: a plain query.
        let visible = || unsafe { ffi::IsWindowVisible(hwnd) != 0 };
        let start = Instant::now();
        assert!(!answers(hwnd));
        show(hwnd, ffi::SW_SHOWNOACTIVATE);
        assert!(start.elapsed() < Duration::from_secs(10), "waited for it");
        assert!(!visible());
        go_on.send(()).unwrap();
        // The request was kept for it.
        while !visible() {
            assert!(start.elapsed() < Duration::from_secs(30), "never shown");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Now it answers, and the change is there when the call returns.
        assert!(answers(hwnd));
        show(hwnd, ffi::SW_HIDE);
        assert!(!visible());
        // SAFETY: a plain request to the window made above.
        unsafe { ffi::PostMessageW(hwnd, ffi::WM_CLOSE, 0, 0) };
        program.join().unwrap();
    }
}
