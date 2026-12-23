//! S2C Zero-IFEO / Zero-LPE In-Place `C:\Windows\System32\Taskmgr.exe` Runtime Shim.
//!
//! Responsibilities before GPUI starts:
//! 1. Hardens DLL search path (`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`).
//! 2. Enforces `DisableTaskMgr` Group Policy (except in Safe Mode).
//! 3. Parses ALL 19 native Windows `Taskmgr.exe` CLI switches (`/0..7`, `-0..7`, `--startup`,
//!    `-d`/`--disable-xaml`, `-lm`/`--low-memory`, `-lkmd`/`--live-kernel-memory-dump` + 7 sub-flags).
//! 4. Runs the 4-way adaptive UI gate -> `<3 MiB` `s2c-win32-fallback` pure Win32 view.
//! 5. Keeps the interactive UI at the invoker's integrity level.
//! 6. Registers classic `TaskManagerWindow` window class for 100% compatibility with `FindWindowW`.

#![cfg(windows)]
#![allow(
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    reason = "Win32 types and functions keep the names of the Windows SDK headers"
)]

use argus_view_logic::page::Page;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock, mpsc};

use s2c_ipc_contract::{
    LKMD_ABORT_IF_PRESSURE, LKMD_CAPTURE_HYPERVISOR, LKMD_CAPTURE_NONESSENTIAL_HV,
    LKMD_CAPTURE_USER_PAGES, LKMD_FULL_BIOS_MEM, LKMD_SECONDARY_DATA, LKMD_USE_DUMP_STACK,
    PIPE_TASKMGR_PRIVILEGED, PrivOp, PrivRequest, PrivResponse,
};

type HANDLE = *mut c_void;
type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const OPEN_EXISTING: u32 = 3;
const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_ELEVATION_TYPE_CLASS: u32 = 18;
const TOKEN_UI_ACCESS_CLASS: u32 = 26;
const TOKEN_INTEGRITY_LEVEL_CLASS: u32 = 25;

#[repr(C)]
struct SID_AND_ATTRIBUTES {
    Sid: *mut c_void,
    Attributes: u32,
}

#[repr(C)]
struct TOKEN_MANDATORY_LABEL {
    Label: SID_AND_ATTRIBUTES,
}

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: *mut c_void,
    hCursor: *mut c_void,
    hbrBackground: *mut c_void,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: *mut c_void,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    fn GetCurrentProcess() -> HANDLE;
    fn GetCurrentThreadId() -> u32;
    fn GetLastError() -> u32;
    fn CloseHandle(h: HANDLE) -> i32;
    fn LoadLibraryExW(name: *const u16, hfile: HANDLE, flags: u32) -> HANDLE;
    fn GetProcAddress(hmod: HANDLE, name: *const i8) -> *const c_void;
    fn FreeLibrary(hmod: HANDLE) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sa: *const c_void,
        disp: u32,
        flags: u32,
        tmpl: HANDLE,
    ) -> HANDLE;
    fn WriteFile(h: HANDLE, buf: *const u8, len: u32, written: *mut u32, ov: *mut c_void) -> i32;
    fn ReadFile(h: HANDLE, buf: *mut u8, len: u32, read: *mut u32, ov: *mut c_void) -> i32;
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(proc: HANDLE, access: u32, tok: *mut HANDLE) -> i32;
    fn GetTokenInformation(
        tok: HANDLE,
        class: u32,
        buf: *mut c_void,
        len: u32,
        ret: *mut u32,
    ) -> i32;
    fn GetSidSubAuthorityCount(sid: *mut c_void) -> *const u8;
    fn GetSidSubAuthority(sid: *mut c_void, idx: u32) -> *const u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: *mut c_void,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn UnregisterClassW(cls: *const u16, inst: HINSTANCE) -> i32;
    fn PostMessageW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> i32;
    fn PostQuitMessage(code: i32);
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Parsed native Windows Taskmgr.exe 19-switch CLI options.
#[derive(Clone, Debug, Default)]
pub struct NativeCli {
    pub source_id: Option<u8>,
    pub startup_flag: bool,
    pub minimized: bool,
    pub disable_xaml: bool,
    pub low_memory: bool,
    pub lkmd: bool,
    pub lkmd_flags: u32,
    pub selftest: bool,
    pub probe_priv_pipe: bool,
    pub probe_bootstrap: bool,
}

impl NativeCli {
    pub fn parse(args: &[String]) -> Self {
        let mut out = Self::default();
        for arg in args.iter().skip(1) {
            let low = arg.to_ascii_lowercase();
            match low.as_str() {
                "/0" | "-0" => out.source_id = Some(0),
                "/1" | "-1" => out.source_id = Some(1),
                "/2" | "-2" => out.source_id = Some(2),
                "/3" | "-3" => out.source_id = Some(3),
                "/4" | "-4" => out.source_id = Some(4),
                "/5" | "-5" => out.source_id = Some(5),
                "/6" | "-6" => out.source_id = Some(6),
                "/7" | "-7" => out.source_id = Some(7),
                "--startup" | "/startup" | "-startup" => {
                    out.startup_flag = true;
                }
                "-d" | "/d" | "--disable-xaml" => out.disable_xaml = true,
                "-lm" | "/lm" | "--low-memory" => out.low_memory = true,
                "-lkmd" | "/lkmd" | "--live-kernel-memory-dump" => out.lkmd = true,
                "-u" | "/u" => out.lkmd_flags |= LKMD_CAPTURE_USER_PAGES,
                "-h" | "/h" => out.lkmd_flags |= LKMD_CAPTURE_HYPERVISOR,
                "-hf" | "/hf" => out.lkmd_flags |= LKMD_CAPTURE_NONESSENTIAL_HV,
                "-t" | "/t" => out.lkmd_flags |= LKMD_USE_DUMP_STACK,
                "-a" | "/a" => out.lkmd_flags |= LKMD_ABORT_IF_PRESSURE,
                "-s" | "/s" => out.lkmd_flags |= LKMD_SECONDARY_DATA,
                "-b" | "/b" => out.lkmd_flags |= LKMD_FULL_BIOS_MEM,
                "--hidden" | "/min" | "-min" => out.minimized = true,
                // A legacy command line must never be accepted as proof of authorization.
                "--no-elevate" | "--s2c-elevated" => {}
                "--s2c-selftest" => out.selftest = true,
                "--s2c-probe-priv-pipe" => out.probe_priv_pipe = true,
                "--s2c-probe-bootstrap" => out.probe_bootstrap = true,
                _ => {}
            }
        }
        out
    }

    /// The same bounded navigation request is used for first and subsequent
    /// launches. Do not relay commands, paths or helper modes to an existing UI.
    pub fn page(&self) -> Option<Page> {
        if self.startup_flag {
            return Some(Page::Startup);
        }
        // The 29716 task manager treats /1 as its settings entry. Other
        // numeric arguments identify the caller. Let a new window use its
        // saved start page and leave an existing window on the current page.
        (self.source_id == Some(1)).then_some(Page::Settings)
    }

    pub fn reactivation_page(args: &[String]) -> Option<Page> {
        // The instance receiver also accepts messages from lower integrity
        // processes. Only parse the fixed task manager switches here.
        let cli = Self::parse(args);
        if cli.minimized || cli.lkmd || cli.selftest || cli.probe_priv_pipe || cli.probe_bootstrap {
            return None;
        }
        cli.page()
    }
}

pub fn current_token_info() -> (u32, u32, u32) {
    unsafe {
        let mut tok: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 {
            return (0, 0, 0);
        }
        let mut elev = 0u32;
        let mut ret = 0u32;
        let _ = GetTokenInformation(
            tok,
            TOKEN_ELEVATION_TYPE_CLASS,
            (&mut elev as *mut u32).cast(),
            4,
            &mut ret,
        );
        let mut uia = 0u32;
        let _ = GetTokenInformation(
            tok,
            TOKEN_UI_ACCESS_CLASS,
            (&mut uia as *mut u32).cast(),
            4,
            &mut ret,
        );
        let mut il = 0u32;
        let mut buf = [0u64; 32];
        if GetTokenInformation(
            tok,
            TOKEN_INTEGRITY_LEVEL_CLASS,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut ret,
        ) != 0
        {
            let lbl = &*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>());
            let cnt = *GetSidSubAuthorityCount(lbl.Label.Sid);
            if cnt > 0 {
                il = *GetSidSubAuthority(lbl.Label.Sid, u32::from(cnt) - 1);
            }
        }
        CloseHandle(tok);
        (elev, il, uia)
    }
}

pub fn call_privileged_pipe(req: PrivRequest) -> Result<PrivResponse, u32> {
    let wire = req.encode();
    let wname = wide(PIPE_TASKMGR_PRIVILEGED);
    let h = unsafe {
        CreateFileW(
            wname.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        return Err(unsafe { GetLastError() });
    }
    let mut written = 0u32;
    let ok_w = unsafe {
        WriteFile(
            h,
            wire.as_ptr(),
            wire.len() as u32,
            &mut written,
            null_mut(),
        )
    };
    let mut rbuf = [0u8; PrivResponse::WIRE_LEN];
    let mut nread = 0u32;
    let ok_r = if ok_w != 0 {
        unsafe {
            ReadFile(
                h,
                rbuf.as_mut_ptr(),
                rbuf.len() as u32,
                &mut nread,
                null_mut(),
            )
        }
    } else {
        0
    };
    let err = unsafe { GetLastError() };
    unsafe { CloseHandle(h) };
    if ok_w == 0 || ok_r == 0 || nread as usize != rbuf.len() {
        return Err(err);
    }
    PrivResponse::decode(&rbuf).map_err(|_| 13u32)
}

/// The class of the native task manager's window.
const CLASSIC_CLASS: &str = "TaskManagerWindow";

/// The hidden window behind `FindWindowW("TaskManagerWindow", NULL)`.
struct ClassProxy {
    /// The window, once the thread has made it; 0 if it could not.
    hwnd: mpsc::Receiver<isize>,
    thread: std::thread::JoinHandle<()>,
}

static CLASS_PROXY: Mutex<Option<ClassProxy>> = Mutex::new(None);

/// Registers a background classic `TaskManagerWindow` class so `FindWindowW("TaskManagerWindow", NULL)`
/// works seamlessly alongside the Argus GPUI window.
pub fn spawn_classic_class_proxy() {
    let (made, hwnd) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("s2c-taskmgr-class-proxy".into())
        .spawn(move || unsafe {
            let hinst = GetModuleHandleW(null());
            let cls = wide(CLASSIC_CLASS);
            let title = wide("任务管理器"); // i18n-ignore: found by its class, never seen
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(proxy_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
                hIconSm: null_mut(),
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinst,
                null_mut(),
            );
            let _ = made.send(hwnd as isize);
            if !hwnd.is_null() {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            // The emergency window (`emergency_window`) has this class too,
            // with a procedure of its own.
            let _ = UnregisterClassW(cls.as_ptr(), hinst);
        });
    if let Ok(thread) = thread {
        *CLASS_PROXY.lock().unwrap_or_else(|e| e.into_inner()) = Some(ClassProxy { hwnd, thread });
    }
}

/// Takes the hidden window and its class away, and waits for that.
fn retire_classic_class_proxy() {
    let proxy = CLASS_PROXY.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(ClassProxy { hwnd, thread }) = proxy else {
        return;
    };
    let hwnd = hwnd.recv().unwrap_or(0);
    // Without a window the thread is over already.
    if hwnd == 0 || unsafe { PostMessageW(hwnd as HWND, WM_RETIRE, 0, 0) } != 0 {
        let _ = thread.join();
    }
}

/// Shows the emergency window in this process, which could not draw its own,
/// until it is closed. False if that failed too.
///
/// `place` is given back first: this process answers no later start any more.
/// The next one tries the graphics again, and brings this window forward when
/// they still fail.
pub(crate) fn emergency_window(place: crate::instance::Owner) -> bool {
    drop(place);
    crate::leaving::call_off();
    retire_classic_class_proxy();
    s2c_win32_fallback::run_win32_fallback_taskmgr(
        s2c_win32_fallback::FallbackReason::GpuInitFailed,
    ) == 0
}

/// How the running program quits, from `quit_with`.
static QUIT: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Closing `TaskManagerWindow` from now on quits as closing the main window
/// does: settings and preferences are saved and the trace sessions end.
pub fn quit_with(quit: impl Fn() + Send + Sync + 'static) {
    let _ = QUIT.set(Box::new(quit));
}

/// Asks the program to quit; false before there is one.
fn quit_program() -> bool {
    let Some(quit) = QUIT.get() else {
        return false;
    };
    quit();
    true
}

const WM_DESTROY: u32 = 0x0002;
const WM_CLOSE: u32 = 0x0010;
/// `retire_classic_class_proxy`: a message of its own, `WM_CLOSE` quits.
const WM_RETIRE: u32 = 0x8000 + 1; // WM_APP + 1

unsafe extern "system" fn proxy_wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Closing TaskManagerWindow via WM_CLOSE / taskkill MUST exit Taskmgr.exe completely!
        WM_CLOSE => {
            if !quit_program() {
                std::process::exit(0);
            }
            0
        }
        WM_RETIRE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// Queries `user32!GetWindowBand` on a temporary popup window to report true ZBID
/// (`1` = `ZBID_DESKTOP`, `2` = `ZBID_UIACCESS`).
pub fn probe_window_band() -> u32 {
    type GetWindowBandFn = unsafe extern "system" fn(HWND, *mut u32) -> i32;
    let u32_w = wide("user32.dll");
    let hmod = unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return 0;
    }
    let proc = unsafe { GetProcAddress(hmod, c"GetWindowBand".as_ptr()) };
    if proc.is_null() {
        unsafe { FreeLibrary(hmod) };
        return 0;
    }
    let get_band: GetWindowBandFn = unsafe { std::mem::transmute(proc) };
    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("STATIC");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    let mut band = 0u32;
    if !hwnd.is_null() {
        let _ = unsafe { get_band(hwnd, &mut band) };
        unsafe { DestroyWindow(hwnd) };
    }
    unsafe { FreeLibrary(hmod) };
    band
}

/// Writes a probe's report to the file named after `--out`, if there is one.
/// Fails with the error's code: a script must not take the probe's result for
/// a report nobody can read.
fn write_report(args: &[String], report: &str) -> Result<(), i32> {
    const ERROR_WRITE_FAULT: i32 = 29;
    let path = args
        .iter()
        .position(|arg| arg == "--out")
        .and_then(|at| args.get(at + 1));
    path.map_or(Ok(()), |path| std::fs::write(path, report))
        .map_err(|error| error.raw_os_error().unwrap_or(ERROR_WRITE_FAULT))
}

/// Anchors PE hardening symbols + locks DLL search path + handles `--s2c-*` diagnostic probes
/// BEFORE Argus internal helper modes (`--argus-reveal`, `explorer::run_mode`, `tasks::run_mode`) run.
pub fn early_init_and_probes() -> Option<i32> {
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    s2c_pe_runtime::anchor();
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let args = argus_core::arguments();
    let cli = NativeCli::parse(&args);

    if cli.selftest {
        let (elev, il, uia) = current_token_info();
        let band = probe_window_band();
        let tid = unsafe { GetCurrentThreadId() };
        let wct_ok = argus_core::wct::query_thread_wait_chain(tid).is_some();
        let agentic = argus_core::wct::supports_agentic_app_container();
        let pt_off = argus_core::wct::is_power_throttling_globally_disabled();
        let dump_mode = argus_core::wct::crash_dump_enabled_mode();
        let priv_res = call_privileged_pipe(PrivRequest {
            op: PrivOp::Ping,
            arg1: 0,
            arg2: 0,
        });
        let report = format!(
            "S2C_TASKMGR_SELFTEST elev_type={elev} il=0x{il:X} ui_access={uia} zbid={band} wct_ok={wct_ok} agentic_cap={agentic} power_throttling_off={pt_off} crash_dump_mode={dump_mode} tray_disabled=true close_exits=true priv_pipe={priv_res:?}\n"
        );
        return Some(write_report(&args, &report).err().unwrap_or(0));
    }
    if cli.probe_priv_pipe {
        let res = call_privileged_pipe(PrivRequest {
            op: PrivOp::Ping,
            arg1: 0,
            arg2: 0,
        });
        let code = match res {
            Ok(r) => r.status as i32,
            Err(e) => e as i32,
        };
        let report = format!("PRIV_PIPE_RESULT={res:?} CODE={code}\n");
        return Some(write_report(&args, &report).err().unwrap_or(code));
    }
    // Preserve the old diagnostic option as an explicit ERROR_NOT_SUPPORTED.
    if cli.probe_bootstrap {
        return Some(50);
    }
    None
}

/// Runs AFTER internal Argus helper modes (`--argus-reveal`, `explorer::run_mode`, `tasks::run_mode`,
/// `argus_service::run_mode`) and BEFORE Argus GPUI initialization.
/// Finish non-interactive actions and enforce policy before any task manager UI is created.
pub fn pre_start() -> Result<NativeCli, i32> {
    let args = argus_core::arguments();
    let cli = NativeCli::parse(&args);

    // Step 0: DisableTaskMgr Group Policy enforcement (identical to winlogon.exe)
    if s2c_win32_fallback::is_taskmgr_disabled_by_policy() {
        // When invoked headless with --s2c-no-ui-dialog (automated GPO tests), skip MessageBox block.
        if !args.iter().any(|a| a == "--s2c-no-ui-dialog") {
            s2c_win32_fallback::show_policy_denied_dialog();
        }
        return Err(5);
    }

    // Step 1: `-lkmd` Live Kernel Memory Dump (STRICTLY High-IL / SYSTEM only — NEVER via Bootstrap!)
    if cli.lkmd {
        let (_elev, il, _uia) = current_token_info();
        if il < 0x3000 {
            return Err(5); // ERROR_ACCESS_DENIED
        }
        let res = call_privileged_pipe(PrivRequest {
            op: PrivOp::LiveKernelDump,
            arg1: cli.lkmd_flags,
            arg2: 0,
        });
        return Err(match res {
            Ok(r) => r.status as i32,
            Err(e) => e as i32,
        });
    }

    // The desktop, drag-and-drop and normal user applications must be able to interact
    // with this window. Never delegate opening the UI to a privileged process.
    // Step 2: Four-way adaptive UI gate -> <3 MiB pure Win32 fallback!
    if let Some(reason) = s2c_win32_fallback::detect_fallback_reason(&args) {
        // The window that is open already is worth more, and needs no memory.
        if crate::instance::show_running(&crate::default_identifier(), &args) {
            return Err(0);
        }
        let rc = s2c_win32_fallback::run_win32_fallback_taskmgr(reason);
        return Err(rc);
    }

    // Step 3: Register classic `TaskManagerWindow` proxy class alongside GPUI window
    spawn_classic_class_proxy();

    Ok(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_of_the_classic_window_quits_the_program_once_it_runs() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};
        assert!(!quit_program());
        let asked = Arc::new(AtomicU32::new(0));
        quit_with({
            let asked = asked.clone();
            move || {
                asked.fetch_add(1, Ordering::Relaxed);
            }
        });
        assert!(quit_program());
        assert_eq!(asked.load(Ordering::Relaxed), 1);
    }

    /// After a failed start of the graphics the emergency window needs the
    /// class for itself: with the hidden window's procedure it would be empty,
    /// and closing it would do something else.
    #[test]
    fn the_hidden_classic_window_gives_its_class_back() {
        unsafe extern "system" fn emergency(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        let cls = wide(CLASSIC_CLASS);
        let hinst = unsafe { GetModuleHandleW(null()) };
        let register = || {
            let mut wc: WNDCLASSEXW = unsafe { std::mem::zeroed() };
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(emergency);
            wc.hInstance = hinst;
            wc.lpszClassName = cls.as_ptr();
            unsafe { RegisterClassExW(&wc) }
        };
        spawn_classic_class_proxy();
        // The thread has made the window once the other end of this is read.
        retire_classic_class_proxy();
        assert_ne!(register(), 0, "the class is still taken");
        unsafe { UnregisterClassW(cls.as_ptr(), hinst) };
        // Nothing to take away: nothing to wait for either.
        retire_classic_class_proxy();
    }

    #[test]
    fn a_probe_whose_report_cannot_be_written_fails() {
        let folder = std::env::temp_dir();
        let file = folder.join(format!("argus-probe-report-{}.txt", std::process::id()));
        let args = |path: &std::path::Path| {
            ["Taskmgr.exe", "--out", &path.to_string_lossy()]
                .map(String::from)
                .to_vec()
        };
        assert_eq!(write_report(&args(&file), "report"), Ok(()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "report");
        std::fs::remove_file(&file).unwrap();
        // A folder is no file to write to.
        assert!(write_report(&args(&folder), "report").is_err());
        // No file asked for: nothing to fail.
        assert_eq!(write_report(&["Taskmgr.exe".into()], "report"), Ok(()));
        assert_eq!(write_report(&["--out".into()], "report"), Ok(()));
    }

    #[test]
    fn legacy_start_flags_cannot_request_a_privileged_operation() {
        for arg in ["--s2c-elevated", "--no-elevate", "/0"] {
            let c = NativeCli::parse(&["Taskmgr.exe".into(), arg.into()]);
            assert!(!c.lkmd && !c.probe_bootstrap && !c.probe_priv_pipe);
        }
    }

    #[test]
    fn parses_all_19_native_taskmgr_switches() {
        let args: Vec<String> = [
            "Taskmgr.exe",
            "/7",
            "/Startup",
            "-d",
            "-lm",
            "-lkmd",
            "-u",
            "-h",
            "-hf",
            "-t",
            "-a",
            "-s",
            "-b",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let cli = NativeCli::parse(&args);
        assert_eq!(cli.source_id, Some(7));
        assert!(cli.startup_flag);
        assert_eq!(cli.page(), Some(Page::Startup));
        assert!(cli.disable_xaml);
        assert!(cli.low_memory);
        assert!(cli.lkmd);
        assert_eq!(
            cli.lkmd_flags,
            LKMD_CAPTURE_USER_PAGES
                | LKMD_CAPTURE_HYPERVISOR
                | LKMD_CAPTURE_NONESSENTIAL_HV
                | LKMD_USE_DUMP_STACK
                | LKMD_ABORT_IF_PRESSURE
                | LKMD_SECONDARY_DATA
                | LKMD_FULL_BIOS_MEM
        );
    }

    #[test]
    fn windows_29716_launch_sources_do_not_override_the_saved_page() {
        // Observed in an isolated 29716.1001 client: Win+X /0, keyboard /2,
        // security screen /3 and taskbar /4 are launch origins, not tab numbers.
        for switch in ["/0", "/2", "/3", "/4", "/5", "/6", "/7", "-2", "-3"] {
            let args = ["Taskmgr.exe", switch].map(String::from);
            assert_eq!(NativeCli::parse(&args).page(), None, "{switch}");
            assert_eq!(NativeCli::reactivation_page(&args), None, "{switch}");
        }
    }

    #[test]
    fn windows_29716_explicit_settings_and_startup_routes() {
        for (switch, expected) in [
            ("/1", Page::Settings),
            ("-1", Page::Settings),
            ("--startup", Page::Startup),
            ("/STARTUP", Page::Startup),
        ] {
            let args = ["Taskmgr.exe", switch].map(String::from);
            assert_eq!(NativeCli::parse(&args).page(), Some(expected), "{switch}");
            assert_eq!(
                NativeCli::reactivation_page(&args),
                Some(expected),
                "{switch}"
            );
        }
        let msconfig = ["Taskmgr.exe", "/7", "/Startup"].map(String::from);
        assert_eq!(NativeCli::parse(&msconfig).page(), Some(Page::Startup));
        assert_eq!(NativeCli::reactivation_page(&msconfig), Some(Page::Startup));
    }

    #[test]
    fn reactivation_does_not_change_page_without_a_safe_explicit_request() {
        for other in [
            "--hidden",
            "-min",
            "-lkmd",
            "--s2c-selftest",
            "--s2c-probe-priv-pipe",
        ] {
            let args = ["Taskmgr.exe", "/Startup", other].map(String::from);
            assert_eq!(NativeCli::reactivation_page(&args), None);
        }
        for other in ["", "/8", "/17", "/6extra", "--page", "--s2c-elevated"] {
            let args = ["Taskmgr.exe", other].map(String::from);
            assert_eq!(NativeCli::reactivation_page(&args), None);
        }
    }
}
