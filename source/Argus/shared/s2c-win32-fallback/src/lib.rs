//! `< 3 MiB` RAM pure Win32 GDI/ComCtl32 emergency Task Manager fallback (`TaskManagerWindow`).
//!
//! Activated automatically when any of the 4 UI gates trigger:
//! 1. `-d` / `--disable-xaml` or `-lm` / `--low-memory`
//! 2. Available commit memory `<= 45 MiB`
//! 3. WinPE (`Control\MiniNT`) or Server Core (`d3d11`/`dcomp`/`dwrite` missing)
//! 4. D3D11 + WARP hardware/software device initialization failure
//!
//! Zero DirectX, zero DirectComposition, zero DirectWrite, zero GDI+, zero ICU dependencies.

#![cfg(windows)]
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use s2c_ipc_contract::ThemeTokens;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HMENU = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HFONT = *mut c_void;
type HANDLE = *mut c_void;
type HKEY = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002usize as HKEY;
const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
const KEY_READ: u32 = 0x20019;

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const LVS_REPORT: u32 = 0x0001;
const LVS_SINGLESEL: u32 = 0x0004;
const LVS_SHOWSELALWAYS: u32 = 0x0008;
const LVS_EX_FULLROWSELECT: u32 = 0x0020;
const LVS_EX_DOUBLEBUFFER: u32 = 0x0001_0000;
const BS_PUSHBUTTON: u32 = 0x0000;

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_TIMER: u32 = 0x0113;

const LVM_FIRST: u32 = 0x1000;
const LVM_DELETEALLITEMS: u32 = LVM_FIRST + 9;
const LVM_GETNEXTITEM: u32 = LVM_FIRST + 12;
const LVM_ENSUREVISIBLE: u32 = LVM_FIRST + 19;
const LVM_GETTOPINDEX: u32 = LVM_FIRST + 39;
const LVM_SETITEMSTATE: u32 = LVM_FIRST + 43;
const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
const LVM_INSERTITEMW: u32 = LVM_FIRST + 77;
const LVM_INSERTCOLUMNW: u32 = LVM_FIRST + 97;
const LVM_SETITEMTEXTW: u32 = LVM_FIRST + 116;
const LVM_SETBKCOLOR: u32 = LVM_FIRST + 1;
const LVM_SETTEXTBKCOLOR: u32 = LVM_FIRST + 38;
const LVM_SETTEXTCOLOR: u32 = LVM_FIRST + 36;
const LVNI_SELECTED: isize = 0x0002;
const LVIS_FOCUSED: u32 = 0x0001;
const LVIS_SELECTED: u32 = 0x0002;
const WM_SETREDRAW: u32 = 0x000B;
const LVIF_TEXT: u32 = 0x0001;
const LVIF_PARAM: u32 = 0x0004;
const LVCF_FMT: u32 = 0x0001;
const LVCF_WIDTH: u32 = 0x0002;
const LVCF_TEXT: u32 = 0x0004;
const LVCFMT_LEFT: i32 = 0;
const LVCFMT_RIGHT: i32 = 1;

const ID_LIST: usize = 101;
const ID_BTN_END: usize = 102;
const ID_BTN_REFRESH: usize = 103;
const ID_BTN_RUN: usize = 104;
const ID_STATUS: usize = 105;
const TIMER_REFRESH: usize = 1;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_TERMINATE: u32 = 0x0001;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[repr(C)]
struct MEMORYSTATUSEX {
    dwLength: u32,
    dwMemoryLoad: u32,
    ullTotalPhys: u64,
    ullAvailPhys: u64,
    ullTotalPageFile: u64,
    ullAvailPageFile: u64,
    ullTotalVirtual: u64,
    ullAvailVirtual: u64,
    ullAvailExtendedVirtual: u64,
}

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: HICON,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: WPARAM,
    lParam: LPARAM,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct INITCOMMONCONTROLSEX {
    dwSize: u32,
    dwICC: u32,
}

#[repr(C)]
struct LVCOLUMNW {
    mask: u32,
    fmt: i32,
    cx: i32,
    pszText: *mut u16,
    cchTextMax: i32,
    iSubItem: i32,
    iImage: i32,
    iOrder: i32,
    cxMin: i32,
    cxDefault: i32,
    cxIdeal: i32,
}

#[repr(C)]
struct LVITEMW {
    mask: u32,
    iItem: i32,
    iSubItem: i32,
    state: u32,
    stateMask: u32,
    pszText: *mut u16,
    cchTextMax: i32,
    iImage: i32,
    lParam: LPARAM,
    iIndent: i32,
    iGroupId: i32,
    cColumns: u32,
    puColumns: *mut u32,
    piColFmt: *mut i32,
    iGroup: i32,
}

#[repr(C)]
struct PROCESSENTRY32W {
    dwSize: u32,
    cntUsage: u32,
    th32ProcessID: u32,
    th32DefaultHeapID: usize,
    th32ModuleID: u32,
    cntThreads: u32,
    th32ParentProcessID: u32,
    pcPriClassBase: i32,
    dwFlags: u32,
    szExeFile: [u16; 260],
}

#[repr(C)]
struct PROCESS_MEMORY_COUNTERS {
    cb: u32,
    PageFaultCount: u32,
    PeakWorkingSetSize: usize,
    WorkingSetSize: usize,
    QuotaPeakPagedPoolUsage: usize,
    QuotaPagedPoolUsage: usize,
    QuotaPeakNonPagedPoolUsage: usize,
    QuotaNonPagedPoolUsage: usize,
    PagefileUsage: usize,
    PeakPagefileUsage: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    fn GetCurrentProcessId() -> u32;
    fn LoadLibraryExW(name: *const u16, hfile: HANDLE, flags: u32) -> HANDLE;
    fn GetProcAddress(hmod: HANDLE, name: *const i8) -> *const c_void;
    fn FreeLibrary(hmod: HANDLE) -> i32;
    fn GlobalMemoryStatusEx(buf: *mut MEMORYSTATUSEX) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    fn Process32FirstW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    fn TerminateProcess(proc: HANDLE, code: u32) -> i32;
    fn CloseHandle(h: HANDLE) -> i32;
    fn K32GetProcessMemoryInfo(proc: HANDLE, pmc: *mut PROCESS_MEMORY_COUNTERS, cb: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(hkey: HKEY, sub: *const u16, opts: u32, sam: u32, out: *mut HKEY) -> i32;
    fn RegQueryValueExW(
        hkey: HKEY,
        name: *const u16,
        reserved: *const u32,
        typ: *mut u32,
        data: *mut u8,
        len: *mut u32,
    ) -> i32;
    fn RegCloseKey(hkey: HKEY) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        cls: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: HMENU,
        inst: HINSTANCE,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(code: i32);
    fn SendMessageW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    fn GetClientRect(hwnd: HWND, r: *mut RECT) -> i32;
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    fn GetDlgItem(hwnd: HWND, id: i32) -> HWND;
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn SetTimer(hwnd: HWND, id: usize, elapse: u32, func: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> i32;
    fn LoadCursorW(inst: HINSTANCE, name: *const u16) -> HCURSOR;
    fn LoadIconW(inst: HINSTANCE, name: *const u16) -> HICON;
    fn GetSystemMetrics(idx: i32) -> i32;
    fn MessageBoxW(hwnd: HWND, text: *const u16, cap: *const u16, typ: u32) -> i32;
    fn FindWindowExW(parent: HWND, after: HWND, cls: *const u16, title: *const u16) -> HWND;
    fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: HWND) -> i32;
    fn SetForegroundWindow(hwnd: HWND) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn DeleteObject(obj: *mut c_void) -> i32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        ori: i32,
        weight: i32,
        italic: u32,
        under: u32,
        strike: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        qual: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: HWND,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> HANDLE;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Checks `DisableTaskMgr` Group Policy (`HKCU` or `HKLM`) unless in Safe Mode.
pub fn is_taskmgr_disabled_by_policy() -> bool {
    // Allow Task Manager in Safe Mode (SM_CLEANBOOT = 67: 0=Normal, 1=Safe, 2=Safe+Net)
    let clean_boot = unsafe { GetSystemMetrics(67) };
    if clean_boot != 0 {
        return false;
    }
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Policies\System");
    let val = wide("DisableTaskMgr");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut hk: HKEY = null_mut();
        if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut hk) } == 0 {
            let mut data = 0u32;
            let mut len = 4u32;
            let mut typ = 0u32;
            let ok = unsafe {
                RegQueryValueExW(
                    hk,
                    val.as_ptr(),
                    null(),
                    &mut typ,
                    (&mut data as *mut u32).cast(),
                    &mut len,
                )
            } == 0;
            unsafe { RegCloseKey(hk) };
            if ok && data == 1 {
                return true;
            }
        }
    }
    false
}

pub fn show_policy_denied_dialog() {
    let msg = wide("任务管理器已被系统管理员停用。");
    let cap = wide("任务管理器");
    unsafe {
        MessageBoxW(null_mut(), msg.as_ptr(), cap.as_ptr(), 0x10);
    }
}

/// Detects dark mode from `HKCU\...\Themes\Personalize\AppsUseLightTheme`.
pub fn is_dark_theme() -> bool {
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val = wide("AppsUseLightTheme");
    let mut hk: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hk) } == 0 {
        let mut data = 1u32;
        let mut len = 4u32;
        let mut typ = 0u32;
        let ok = unsafe {
            RegQueryValueExW(
                hk,
                val.as_ptr(),
                null(),
                &mut typ,
                (&mut data as *mut u32).cast(),
                &mut len,
            )
        } == 0;
        unsafe { RegCloseKey(hk) };
        if ok {
            return data == 0;
        }
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallbackReason {
    CliFlag,
    LowMemory,
    WinPe,
    SafeMode,
    MissingGraphicsRuntime,
    GpuInitFailed,
}

/// Four-way adaptive UI gate mirroring native `Taskmgr.exe!ShouldUseModernXamlUI`.
pub fn detect_fallback_reason(args: &[String]) -> Option<FallbackReason> {
    // Gate 1: Explicit CLI flags (-d / --disable-xaml / -lm / --low-memory)
    for a in args.iter().skip(1) {
        let low = a.to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "-d" | "/d" | "--disable-xaml" | "-lm" | "/lm" | "--low-memory"
        ) {
            return Some(FallbackReason::CliFlag);
        }
    }

    // Gate 2: Available commit memory <= 45 MiB
    let mut ms = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        dwMemoryLoad: 0,
        ullTotalPhys: 0,
        ullAvailPhys: 0,
        ullTotalPageFile: 0,
        ullAvailPageFile: 0,
        ullTotalVirtual: 0,
        ullAvailVirtual: 0,
        ullAvailExtendedVirtual: 0,
    };
    if unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 && ms.ullAvailPageFile <= 45 * 1024 * 1024 {
        return Some(FallbackReason::LowMemory);
    }

    // Gate 3a: WinPE detection (`HKLM\SYSTEM\CurrentControlSet\Control\MiniNT`)
    let minint = wide(r"SYSTEM\CurrentControlSet\Control\MiniNT");
    let mut hk: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, minint.as_ptr(), 0, KEY_READ, &mut hk) } == 0 {
        unsafe { RegCloseKey(hk) };
        return Some(FallbackReason::WinPe);
    }

    // Gate 3b: Safe Mode detection (`SM_CLEANBOOT=67`: 1=Safe Minimal, 2=Safe+Network).
    // Safe Mode runs without DWM/DirectComposition surfaces; GPUI panics/aborts on release builds,
    // so route straight to the <3 MiB GDI/ComCtl32 fallback so Ctrl+Shift+Esc works 100% in Safe Mode!
    if unsafe { GetSystemMetrics(67) } != 0 {
        return Some(FallbackReason::SafeMode);
    }

    // Gate 3c: Server Core / stripped graphics stack check (`d3d11.dll`, `dcomp.dll`, `dwrite.dll`)
    for dll in ["d3d11.dll", "dcomp.dll", "dwrite.dll"] {
        let w = wide(dll);
        let h = unsafe { LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if h.is_null() {
            return Some(FallbackReason::MissingGraphicsRuntime);
        }
        unsafe { FreeLibrary(h) };
    }

    // Gate 4 preflight: verify DWM composition is active (required for DirectComposition/GPUI).
    let dwm_dll = wide("dwmapi.dll");
    let h_dwm =
        unsafe { LoadLibraryExW(dwm_dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if !h_dwm.is_null() {
        type DwmIsCompositionEnabledFn = unsafe extern "system" fn(*mut i32) -> i32;
        let sym = b"DwmIsCompositionEnabled\0";
        let fp = unsafe { GetProcAddress(h_dwm, sym.as_ptr().cast()) };
        let mut enabled = 1i32;
        if !fp.is_null() {
            let func: DwmIsCompositionEnabledFn = unsafe { std::mem::transmute(fp) };
            let hr = unsafe { func(&mut enabled) };
            if hr < 0 || enabled == 0 {
                unsafe { FreeLibrary(h_dwm) };
                return Some(FallbackReason::GpuInitFailed);
            }
        }
        unsafe { FreeLibrary(h_dwm) };
    }

    None
}

static G_PIDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static G_FONT: AtomicIsize = AtomicIsize::new(0);
static G_BG_BRUSH: AtomicIsize = AtomicIsize::new(0);

/// Opens the native Windows Run File dialog (`shell32.dll` ordinal 61), falling back to `cmd.exe`.
fn open_run_new_task_dialog(hwnd: HWND) {
    type RunFileDlgFn = unsafe extern "system" fn(
        owner: HWND,
        icon: HICON,
        dir: *const u16,
        title: *const u16,
        prompt: *const u16,
        flags: u32,
    );
    let dll = wide("shell32.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if !hmod.is_null() {
        let proc = unsafe { GetProcAddress(hmod, 61usize as *const i8) };
        if !proc.is_null() {
            let run_dlg: RunFileDlgFn = unsafe { std::mem::transmute(proc) };
            let title = wide("新建任务");
            let prompt =
                wide("请输入程序、文件夹、文档或 Internet 资源的名称，Windows 将为您打开它。");
            unsafe {
                run_dlg(hwnd, null_mut(), null(), title.as_ptr(), prompt.as_ptr(), 0);
                FreeLibrary(hmod);
            }
            return;
        }
        unsafe { FreeLibrary(hmod) };
    }
    let op = wide("open");
    let cmd = wide("cmd.exe");
    unsafe {
        ShellExecuteW(hwnd, op.as_ptr(), cmd.as_ptr(), null(), null(), 1);
    }
}

unsafe fn populate_processes(list: HWND, status: HWND) {
    unsafe {
        // Remember previously selected PID and scroll top index so periodic refreshes never jump!
        let prev_sel_idx = SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED);
        let prev_top = SendMessageW(list, LVM_GETTOPINDEX, 0, 0) as i32;
        let prev_pid = if prev_sel_idx >= 0 {
            G_PIDS
                .lock()
                .ok()
                .and_then(|v| v.get(prev_sel_idx as usize).copied())
        } else {
            None
        };

        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
        let mut new_pids: Vec<u32> = Vec::with_capacity(128);
        let mut restored_row: Option<i32> = None;

        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            SendMessageW(list, WM_SETREDRAW, 1, 0);
            return;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut row = 0i32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let end = pe.szExeFile.iter().position(|&c| c == 0).unwrap_or(260);
                let name = String::from_utf16_lossy(&pe.szExeFile[..end]);
                let pid = pe.th32ProcessID;
                let mut mem_kb = 0usize;
                let hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !hp.is_null() {
                    let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                    pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                    if K32GetProcessMemoryInfo(hp, &mut pmc, pmc.cb) != 0 {
                        mem_kb = pmc.WorkingSetSize / 1024;
                    }
                    CloseHandle(hp);
                }

                let mut w_name = wide(&name);
                let mut lvi: LVITEMW = std::mem::zeroed();
                lvi.mask = LVIF_TEXT | LVIF_PARAM;
                lvi.iItem = row;
                lvi.pszText = w_name.as_mut_ptr();
                lvi.lParam = pid as isize;
                SendMessageW(list, LVM_INSERTITEMW, 0, (&lvi as *const LVITEMW) as isize);

                let mut w_pid = wide(&pid.to_string());
                lvi.mask = LVIF_TEXT;
                lvi.iSubItem = 1;
                lvi.pszText = w_pid.as_mut_ptr();
                SendMessageW(
                    list,
                    LVM_SETITEMTEXTW,
                    row as usize,
                    (&lvi as *const LVITEMW) as isize,
                );

                let mut w_thr = wide(&pe.cntThreads.to_string());
                lvi.iSubItem = 2;
                lvi.pszText = w_thr.as_mut_ptr();
                SendMessageW(
                    list,
                    LVM_SETITEMTEXTW,
                    row as usize,
                    (&lvi as *const LVITEMW) as isize,
                );

                let mut w_mem = wide(&format!("{:.1} MB", mem_kb as f64 / 1024.0));
                lvi.iSubItem = 3;
                lvi.pszText = w_mem.as_mut_ptr();
                SendMessageW(
                    list,
                    LVM_SETITEMTEXTW,
                    row as usize,
                    (&lvi as *const LVITEMW) as isize,
                );

                if prev_pid == Some(pid) {
                    restored_row = Some(row);
                }
                new_pids.push(pid);
                row += 1;
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);

        if let Ok(mut guard) = G_PIDS.lock() {
            *guard = new_pids;
        }
        if let Some(sel) = restored_row {
            let mut lvi: LVITEMW = std::mem::zeroed();
            lvi.state = LVIS_SELECTED | LVIS_FOCUSED;
            lvi.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(
                list,
                LVM_SETITEMSTATE,
                sel as usize,
                (&lvi as *const LVITEMW) as isize,
            );
        }
        if prev_top > 0 && prev_top < row {
            SendMessageW(
                list,
                LVM_ENSUREVISIBLE,
                (row - 1).min(prev_top + 12) as usize,
                0,
            );
            SendMessageW(list, LVM_ENSUREVISIBLE, prev_top as usize, 0);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);

        let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
        ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        let _ = GlobalMemoryStatusEx(&mut ms);
        let used_mb = (ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys)) / (1024 * 1024);
        let total_mb = ms.ullTotalPhys / (1024 * 1024);
        let st = wide(&format!(
            "应急纯 Win32 视图 (<3 MiB)  |  进程数: {}  |  内存: {} / {} MB ({}%)",
            row, used_mb, total_mb, ms.dwMemoryLoad
        ));
        SetWindowTextW(status, st.as_ptr());
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let hinst = GetModuleHandleW(null());
                let dark = is_dark_theme();
                let tok = ThemeTokens::for_mode(dark, false);
                let font_face = wide("Microsoft YaHei UI");
                let hfont = CreateFontW(
                    -14,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    font_face.as_ptr(),
                );
                G_FONT.store(hfont as isize, Ordering::Release);

                let lv_cls = wide("SysListView32");
                let list = CreateWindowExW(
                    0,
                    lv_cls.as_ptr(),
                    null(),
                    WS_CHILD
                        | WS_VISIBLE
                        | WS_BORDER
                        | LVS_REPORT
                        | LVS_SINGLESEL
                        | LVS_SHOWSELALWAYS,
                    8,
                    8,
                    660,
                    380,
                    hwnd,
                    ID_LIST as HMENU,
                    hinst,
                    null_mut(),
                );
                SendMessageW(
                    list,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
                );
                SendMessageW(list, WM_SETFONT, hfont as usize, 1);
                let bg = ThemeTokens::to_colorref(tok.paper);
                let fg = ThemeTokens::to_colorref(tok.ink);
                SendMessageW(list, LVM_SETBKCOLOR, 0, bg as isize);
                SendMessageW(list, LVM_SETTEXTBKCOLOR, 0, bg as isize);
                SendMessageW(list, LVM_SETTEXTCOLOR, 0, fg as isize);

                let cols = [
                    ("名称", 260, LVCFMT_LEFT),
                    ("PID", 90, LVCFMT_RIGHT),
                    ("线程", 80, LVCFMT_RIGHT),
                    ("工作集内存", 130, LVCFMT_RIGHT),
                ];
                for (i, (title, width, fmt)) in cols.iter().enumerate() {
                    let mut wt = wide(title);
                    let mut col: LVCOLUMNW = std::mem::zeroed();
                    col.mask = LVCF_FMT | LVCF_WIDTH | LVCF_TEXT;
                    col.fmt = *fmt;
                    col.cx = *width;
                    col.pszText = wt.as_mut_ptr();
                    SendMessageW(
                        list,
                        LVM_INSERTCOLUMNW,
                        i,
                        (&col as *const LVCOLUMNW) as isize,
                    );
                }

                let btn_cls = wide("BUTTON");
                for (id, label, x) in [
                    (ID_BTN_RUN, "运行新任务", 8),
                    (ID_BTN_REFRESH, "立即刷新", 118),
                    (ID_BTN_END, "结束任务", 568),
                ] {
                    let wl = wide(label);
                    let b = CreateWindowExW(
                        0,
                        btn_cls.as_ptr(),
                        wl.as_ptr(),
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                        x,
                        398,
                        100,
                        28,
                        hwnd,
                        id as HMENU,
                        hinst,
                        null_mut(),
                    );
                    SendMessageW(b, WM_SETFONT, hfont as usize, 1);
                }

                let st_cls = wide("STATIC");
                let st_txt = wide("就绪");
                let status = CreateWindowExW(
                    0,
                    st_cls.as_ptr(),
                    st_txt.as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    8,
                    434,
                    660,
                    22,
                    hwnd,
                    ID_STATUS as HMENU,
                    hinst,
                    null_mut(),
                );
                SendMessageW(status, WM_SETFONT, hfont as usize, 1);

                populate_processes(list, status);
                SetTimer(hwnd, TIMER_REFRESH, 2000, null());
                0
            }
            WM_SIZE => {
                let mut rc: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut rc);
                let w = (rc.right - rc.left).max(320);
                let h = (rc.bottom - rc.top).max(240);
                let list = GetDlgItem(hwnd, ID_LIST as i32);
                let b_run = GetDlgItem(hwnd, ID_BTN_RUN as i32);
                let b_ref = GetDlgItem(hwnd, ID_BTN_REFRESH as i32);
                let b_end = GetDlgItem(hwnd, ID_BTN_END as i32);
                let status = GetDlgItem(hwnd, ID_STATUS as i32);
                MoveWindow(list, 8, 8, w - 16, h - 78, 1);
                MoveWindow(b_run, 8, h - 62, 102, 28, 1);
                MoveWindow(b_ref, 118, h - 62, 102, 28, 1);
                MoveWindow(b_end, w - 110, h - 62, 102, 28, 1);
                MoveWindow(status, 8, h - 28, w - 16, 22, 1);
                0
            }
            WM_TIMER => {
                if wparam == TIMER_REFRESH {
                    let list = GetDlgItem(hwnd, ID_LIST as i32);
                    let status = GetDlgItem(hwnd, ID_STATUS as i32);
                    populate_processes(list, status);
                }
                0
            }
            WM_COMMAND => {
                let id = wparam & 0xFFFF;
                let list = GetDlgItem(hwnd, ID_LIST as i32);
                let status = GetDlgItem(hwnd, ID_STATUS as i32);
                if id == ID_BTN_REFRESH {
                    populate_processes(list, status);
                } else if id == ID_BTN_RUN {
                    open_run_new_task_dialog(hwnd);
                } else if id == ID_BTN_END {
                    let sel = SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED);
                    if sel >= 0 {
                        let target_pid = G_PIDS
                            .lock()
                            .ok()
                            .and_then(|v| v.get(sel as usize).copied());
                        if let Some(pid) = target_pid {
                            let hp = OpenProcess(PROCESS_TERMINATE, 0, pid);
                            if !hp.is_null() {
                                TerminateProcess(hp, 1);
                                CloseHandle(hp);
                            }
                            populate_processes(list, status);
                        }
                    }
                }
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_REFRESH);
                let f = G_FONT.swap(0, Ordering::AcqRel) as *mut c_void;
                if !f.is_null() {
                    DeleteObject(f);
                }
                let b = G_BG_BRUSH.swap(0, Ordering::AcqRel) as *mut c_void;
                if !b.is_null() {
                    DeleteObject(b);
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Extended window style for the Safe Mode / emergency Win32 fallback window.
/// Must always include `WS_EX_APPWINDOW` so the window appears reliably on the taskbar.
pub const fn fallback_window_ex_style() -> u32 {
    WS_EX_APPWINDOW
}

const WINDOW_CLASS: &str = "TaskManagerWindow";

/// The emergency window of an earlier start, which comes forward instead of a
/// second one. The full Task Manager keeps a hidden window of this class for
/// programs that look for it, this process included: there is nothing in it
/// to show, and closing it would end the Task Manager behind it.
fn emergency_window_of_another_start() -> Option<HWND> {
    let cls = wide(WINDOW_CLASS);
    let mut after = null_mut();
    // Bounded: windows that change places meanwhile can come up twice.
    for _ in 0..64 {
        let found = unsafe { FindWindowExW(null_mut(), after, cls.as_ptr(), null()) };
        if found.is_null() {
            break;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(found, &mut pid) };
        if unsafe { IsWindowVisible(found) } != 0 && pid != unsafe { GetCurrentProcessId() } {
            return Some(found);
        }
        after = found;
    }
    None
}

/// Runs the emergency `< 3 MiB` pure Win32 Task Manager using classic class `TaskManagerWindow`.
/// Returns 0 once its window is closed, 1 if there is none.
pub fn run_win32_fallback_taskmgr(reason: FallbackReason) -> i32 {
    unsafe {
        if let Some(existing) = emergency_window_of_another_start() {
            ShowWindow(existing, 9);
            SetForegroundWindow(existing);
            return 0;
        }
        let cls = wide(WINDOW_CLASS);

        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: 0x0000_0001, // ICC_LISTVIEW_CLASSES
        };
        InitCommonControlsEx(&icc);

        let hinst = GetModuleHandleW(null());
        let app_icon = LoadIconW(hinst, std::ptr::without_provenance(1));
        let tok = ThemeTokens::for_mode(is_dark_theme(), false);
        let bg_brush = CreateSolidBrush(ThemeTokens::to_colorref(tok.ground));
        G_BG_BRUSH.store(bg_brush as isize, Ordering::Release);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: app_icon,
            hCursor: LoadCursorW(null_mut(), 32512usize as *const u16),
            hbrBackground: bg_brush,
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
            hIconSm: app_icon,
        };
        // A class of this name with another procedure would make another window.
        if RegisterClassExW(&wc) == 0 {
            return 1;
        }

        let mode_label = match reason {
            FallbackReason::SafeMode => "安全模式",
            FallbackReason::WinPe => "WinPE 应急模式",
            FallbackReason::LowMemory => "低内存应急模式",
            FallbackReason::MissingGraphicsRuntime => "无图形栈应急模式",
            FallbackReason::GpuInitFailed => "图形回退应急模式",
            FallbackReason::CliFlag => "纯 Win32 轻量模式",
        };
        let title = wide(&format!("任务管理器 — {mode_label}"));
        let hwnd = CreateWindowExW(
            fallback_window_ex_style(),
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            140,
            100,
            700,
            510,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if hwnd.is_null() {
            return 1;
        }
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    /// A hidden window as the full Task Manager has it.
    fn hidden_window() -> HWND {
        unsafe extern "system" fn procedure(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        unsafe {
            let cls = wide(WINDOW_CLASS);
            let hinst = GetModuleHandleW(null());
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(procedure);
            wc.hInstance = hinst;
            wc.lpszClassName = cls.as_ptr();
            assert_ne!(RegisterClassExW(&wc), 0);
            let none = null_mut();
            let hwnd = CreateWindowExW(
                0,
                cls.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                none,
                none,
                hinst,
                none,
            );
            assert!(!hwnd.is_null());
            hwnd
        }
    }

    /// Ends the subprocess whatever becomes of the test.
    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "the Task Manager of the_hidden_window_of_a_running_task_manager_is_not_shown"]
    fn running_task_manager() {
        hidden_window();
        println!("ready");
        std::thread::sleep(std::time::Duration::from_secs(60));
    }

    #[test]
    fn the_hidden_window_of_a_running_task_manager_is_not_shown() {
        // This process has one as well, as after a failed start of the graphics.
        hidden_window();
        let mut other = Running(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "tests::running_task_manager",
                    "--ignored",
                    "--nocapture",
                ])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let lines = BufReader::new(other.0.stdout.take().unwrap()).lines();
        assert!(
            lines
                .map_while(Result::ok)
                .any(|line| line.contains("ready"))
        );
        let pid_of = |window| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(window, &mut pid) };
            pid
        };
        // Both windows are there to be found.
        let cls = wide(WINDOW_CLASS);
        let (mut found, mut after) = (Vec::new(), null_mut());
        for _ in 0..64 {
            after = unsafe { FindWindowExW(null_mut(), after, cls.as_ptr(), null()) };
            if after.is_null() {
                break;
            }
            found.push(pid_of(after));
        }
        let ours = [std::process::id(), other.0.id()];
        assert!(ours.iter().all(|pid| found.contains(pid)));
        // The desktop the tests run on may have an emergency window of its own.
        let shown = emergency_window_of_another_start().map(pid_of);
        assert!(shown.is_none_or(|pid| !ours.contains(&pid)));
    }

    #[test]
    fn fallback_window_sets_ws_ex_appwindow_for_taskbar_visibility() {
        assert_ne!(
            fallback_window_ex_style() & WS_EX_APPWINDOW,
            0,
            "Safe Mode / fallback TaskManagerWindow must expose WS_EX_APPWINDOW so it shows on the taskbar"
        );
    }
}
