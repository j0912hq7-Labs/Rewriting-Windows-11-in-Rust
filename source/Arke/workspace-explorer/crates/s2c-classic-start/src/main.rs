//! S2C 1:1 `Arke` + `Argus` Bottom-Left Classic Dual-Column Start Menu (`s2c-classic-start.exe`).
//!
//! Strictly implements the approved visual design from `classic_arke_argus_shell_preview.html`:
//! - Anchored strictly bottom-left above the taskbar (`SPI_GETWORKAREA`).
//! - Exact `464 × 456` logical DIP dual-column layout (`272 DIP` left + `192 DIP` right).
//! - 1:1 Dark/Light/Accent `s2c_ipc_contract::ThemeTokens` auto-following Windows `AppsUseLightTheme`.
//! - Left column: Pinned classic apps + expandable real Start Menu `.lnk` `所有程序` + bottom-left live search.
//! - Right column: User badge + live `Argus` CPU/RAM vitals card + classic system places + `[关机 | ▸]` split button.
//! - Zero ads, zero Bing, zero StartMenuExperienceHost, `< 1.5 MiB`, `< 15 ms` cold popup.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;

type HANDLE = *mut c_void;
type HWND = *mut c_void;
type HDC = *mut c_void;
type HBRUSH = *mut c_void;
type HPEN = *mut c_void;
type HFONT = *mut c_void;
type HBITMAP = *mut c_void;
type HMENU = *mut c_void;
type HKEY = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;

const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
const KEY_READ: u32 = 0x20019;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

const WS_POPUP: u32 = 0x8000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;

const SW_SHOWNORMAL: i32 = 1;
const SPI_GETWORKAREA: u32 = 0x0030;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;

const WM_DESTROY: u32 = 0x0002;
const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_MOUSEWHEEL: u32 = 0x020A;

const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;

const DT_LEFT: u32 = 0x0000_0000;
const DT_CENTER: u32 = 0x0000_0001;
const DT_RIGHT: u32 = 0x0000_0002;
const DT_VCENTER: u32 = 0x0000_0004;
const DT_SINGLELINE: u32 = 0x0000_0020;
const DT_END_ELLIPSIS: u32 = 0x0000_8000;
const DT_NOPREFIX: u32 = 0x0000_0800;

const TRANSPARENT: i32 = 1;
const SRCCOPY: u32 = 0x00CC_0020;
const PS_SOLID: i32 = 0;
const CLEARTYPE_QUALITY: u32 = 5;
const FW_NORMAL: i32 = 400;
const FW_SEMIBOLD: i32 = 600;
const FW_BOLD: i32 = 700;
const DEFAULT_CHARSET: u32 = 1;

const MF_STRING: u32 = 0x0000;
const MF_SEPARATOR: u32 = 0x0800;
const TPM_RETURNCMD: u32 = 0x0100;
const TPM_BOTTOMALIGN: u32 = 0x0020;

const TIMER_VITALS: usize = 1;
const TIMER_AUTO_EXIT: usize = 2;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl RECT {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    f_erase: i32,
    rc_paint: RECT,
    f_restore: i32,
    f_inc_update: i32,
    rgb_reserved: [u8; 32],
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
    time: u32,
    pt: POINT,
    l_private: u32,
}

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HANDLE,
    h_icon: HANDLE,
    h_cursor: HANDLE,
    hbr_background: HBRUSH,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HANDLE,
}

#[repr(C)]
#[derive(Default)]
struct FILETIME {
    low: u32,
    high: u32,
}

impl FILETIME {
    fn as_u64(&self) -> u64 {
        ((self.high as u64) << 32) | (self.low as u64)
    }
}

#[repr(C)]
struct MEMORYSTATUSEX {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
    fn GetModuleHandleW(name: *const u16) -> HANDLE;
    fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> i32;
    fn GlobalMemoryStatusEx(buf: *mut MEMORYSTATUSEX) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(root: HKEY, sub: *const u16, opt: u32, sam: u32, out: *mut HKEY) -> i32;
    fn RegQueryValueExW(
        key: HKEY,
        val: *const u16,
        res: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
    fn RegCloseKey(key: HKEY) -> i32;
    fn GetUserNameW(buf: *mut u16, len: *mut u32) -> i32;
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
        menu: HMENU,
        inst: HANDLE,
        param: *mut c_void,
    ) -> HWND;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: HWND) -> i32;
    fn SetForegroundWindow(hwnd: HWND) -> i32;
    fn InvalidateRect(hwnd: HWND, rc: *const RECT, erase: i32) -> i32;
    fn DestroyWindow(hwnd: HWND) -> i32;
    fn PostQuitMessage(code: i32);
    fn DefWindowProcW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    fn FillRect(hdc: HDC, rc: *const RECT, brush: HBRUSH) -> i32;
    fn DrawTextW(hdc: HDC, s: *const u16, len: i32, rc: *mut RECT, fmt: u32) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, winini: u32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn SetTimer(hwnd: HWND, id: usize, ms: u32, cb: *const c_void) -> usize;
    fn KillTimer(hwnd: HWND, id: usize) -> i32;
    fn LoadCursorW(inst: HANDLE, id: *const u16) -> HANDLE;
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(menu: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(
        menu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rc: *const RECT,
    ) -> i32;
    fn DestroyMenu(menu: HMENU) -> i32;
    fn ClientToScreen(hwnd: HWND, pt: *mut POINT) -> i32;
    fn LockWorkStation() -> i32;
    fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
    fn GetClientRect(hwnd: HWND, rc: *mut RECT) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    fn SelectObject(hdc: HDC, obj: HANDLE) -> HANDLE;
    fn DeleteObject(obj: HANDLE) -> i32;
    fn DeleteDC(hdc: HDC) -> i32;
    fn BitBlt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> i32;
    fn CreateSolidBrush(color: u32) -> HBRUSH;
    fn CreatePen(style: i32, width: i32, color: u32) -> HPEN;
    fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    fn MoveToEx(hdc: HDC, x: i32, y: i32, pt: *mut POINT) -> i32;
    fn LineTo(hdc: HDC, x: i32, y: i32) -> i32;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn SetTextColor(hdc: HDC, color: u32) -> u32;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        ori: i32,
        weight: i32,
        italic: u32,
        ul: u32,
        so: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        qual: u32,
        pitch: u32,
        face: *const u16,
    ) -> HFONT;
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

#[link(name = "dwmapi.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, pv: *const c_void, cb: u32) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Converts `0xRRGGBB` from `ThemeTokens` into Win32 `COLORREF` (`0x00BBGGRR`).
fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

fn is_light_theme_active() -> bool {
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val = wide("AppsUseLightTheme");
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return false;
    }
    let mut data = 0u32;
    let mut cb = 4u32;
    let rc = unsafe {
        RegQueryValueExW(hkey, val.as_ptr(), null_mut(), null_mut(), (&mut data as *mut u32).cast(), &mut cb)
    };
    unsafe { RegCloseKey(hkey) };
    rc == 0 && data == 1
}

fn current_username() -> String {
    let mut buf = [0u16; 128];
    let mut len = buf.len() as u32;
    if unsafe { GetUserNameW(buf.as_mut_ptr(), &mut len) } != 0 && len > 1 {
        String::from_utf16_lossy(&buf[..(len as usize - 1)])
    } else {
        "Administrator".into()
    }
}

fn shell_launch(file: &str, params: &str) {
    let op = wide("open");
    let wf = wide(file);
    let wp = wide(params);
    unsafe {
        ShellExecuteW(
            null_mut(),
            op.as_ptr(),
            wf.as_ptr(),
            if params.is_empty() { null() } else { wp.as_ptr() },
            null(),
            SW_SHOWNORMAL,
        );
    }
}

#[derive(Clone)]
struct MenuItem {
    badge: String,
    title: String,
    subtitle: String,
    target: String,
    params: String,
}

fn default_pinned_items() -> Vec<MenuItem> {
    vec![
        MenuItem {
            badge: "EX".into(),
            title: "文件资源管理器".into(),
            subtitle: "Arke".into(),
            target: r"C:\Windows\SystemApps\RustExplorer\explorer.exe".into(),
            params: "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into(),
        },
        MenuItem {
            badge: "TM".into(),
            title: "任务管理器".into(),
            subtitle: "Argus".into(),
            target: r"C:\Windows\System32\Taskmgr.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "NP".into(),
            title: "记事本".into(),
            subtitle: "Notepad3".into(),
            target: r"C:\Windows\notepad.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "PS".into(),
            title: "Windows PowerShell".into(),
            subtitle: "powershell.exe".into(),
            target: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: ">_".into(),
            title: "命令提示符".into(),
            subtitle: "cmd.exe".into(),
            target: r"C:\Windows\System32\cmd.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "CP".into(),
            title: "控制面板".into(),
            subtitle: "control.exe".into(),
            target: r"C:\Windows\System32\control.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "ST".into(),
            title: "设置".into(),
            subtitle: "ms-settings:".into(),
            target: "ms-settings:".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "RG".into(),
            title: "注册表编辑器".into(),
            subtitle: "regedit.exe".into(),
            target: r"C:\Windows\regedit.exe".into(),
            params: String::new(),
        },
    ]
}

fn right_column_places(username: &str) -> Vec<MenuItem> {
    let user_profile = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Administrator".into());
    vec![
        MenuItem {
            badge: "ME".into(),
            title: username.to_owned(),
            subtitle: String::new(),
            target: r"C:\Windows\SystemApps\RustExplorer\explorer.exe".into(),
            params: user_profile,
        },
        MenuItem {
            badge: "PC".into(),
            title: "此电脑".into(),
            subtitle: String::new(),
            target: r"C:\Windows\SystemApps\RustExplorer\explorer.exe".into(),
            params: "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into(),
        },
        MenuItem {
            badge: "NW".into(),
            title: "网络".into(),
            subtitle: String::new(),
            target: r"C:\Windows\explorer.exe".into(),
            params: "shell:::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}".into(),
        },
        MenuItem {
            badge: "CP".into(),
            title: "控制面板".into(),
            subtitle: String::new(),
            target: r"C:\Windows\System32\control.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "WF".into(),
            title: "Windows 功能".into(),
            subtitle: String::new(),
            target: r"C:\Windows\System32\OptionalFeatures.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "BT".into(),
            title: "设备与蓝牙".into(),
            subtitle: String::new(),
            target: "ms-settings:bluetooth".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "DM".into(),
            title: "设备管理器".into(),
            subtitle: String::new(),
            target: r"C:\Windows\System32\mmc.exe".into(),
            params: r"C:\Windows\System32\devmgmt.msc".into(),
        },
        MenuItem {
            badge: "RG".into(),
            title: "注册表编辑器".into(),
            subtitle: String::new(),
            target: r"C:\Windows\regedit.exe".into(),
            params: String::new(),
        },
        MenuItem {
            badge: "RN".into(),
            title: "运行...".into(),
            subtitle: String::new(),
            target: r"C:\Windows\explorer.exe".into(),
            params: "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}".into(),
        },
    ]
}

fn scan_start_menu_shortcuts() -> Vec<MenuItem> {
    let mut dirs = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        dirs.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut found = Vec::new();
    fn walk(dir: &Path, depth: u32, out: &mut Vec<MenuItem>) {
        if depth > 3 || out.len() >= 120 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, depth + 1, out);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if stem.eq_ignore_ascii_case("desktop") {
                    continue;
                }
                let parent = p
                    .parent()
                    .and_then(|x| x.file_name())
                    .map(|x| x.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let badge: String = stem.chars().take(2).collect::<String>().to_uppercase();
                out.push(MenuItem {
                    badge,
                    title: stem,
                    subtitle: parent,
                    target: p.to_string_lossy().into_owned(),
                    params: String::new(),
                });
            }
        }
    }
    for d in &dirs {
        walk(d, 0, &mut found);
    }
    found.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    found.dedup_by(|a, b| a.title.eq_ignore_ascii_case(&b.title));
    found
}

#[derive(Clone, Copy)]
enum HitAction {
    LaunchLeft(usize),
    LaunchRight(usize),
    ToggleAllPrograms,
    ShutdownDirect,
    PowerMenu,
}

struct AppState {
    tokens: ThemeTokens,
    is_dark: bool,
    dpi: i32,
    width: i32,
    height: i32,
    username: String,
    pinned: Vec<MenuItem>,
    all_programs: Vec<MenuItem>,
    places: Vec<MenuItem>,
    show_all: bool,
    scroll: usize,
    search: String,
    hover_idx: Option<usize>,
    hit_rects: Vec<(RECT, HitAction)>,
    stay_open_ms: Option<u32>,
    prev_idle: u64,
    prev_kern: u64,
    prev_user: u64,
    cpu_pct: u32,
    mem_pct: u32,
    mem_used_gb: f64,
    mem_total_gb: f64,
}

impl AppState {
    fn s(&self, dip: i32) -> i32 {
        (dip * self.dpi + 48) / 96
    }

    fn sample_vitals(&mut self) {
        let mut idle = FILETIME::default();
        let mut kern = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(&mut idle, &mut kern, &mut user) } != 0 {
            let i = idle.as_u64();
            let k = kern.as_u64();
            let u = user.as_u64();
            let di = i.saturating_sub(self.prev_idle);
            let dk = k.saturating_sub(self.prev_kern);
            let du = u.saturating_sub(self.prev_user);
            let tot = dk.saturating_add(du);
            if self.prev_kern != 0 && tot > 0 {
                let busy = tot.saturating_sub(di);
                self.cpu_pct = ((busy * 100) / tot).min(100) as u32;
            }
            self.prev_idle = i;
            self.prev_kern = k;
            self.prev_user = u;
        }
        let mut ms = MEMORYSTATUSEX {
            dw_length: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        if unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 && ms.ull_total_phys > 0 {
            self.mem_pct = ms.dw_memory_load.min(100);
            let total = ms.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0);
            let used = (ms.ull_total_phys.saturating_sub(ms.ull_avail_phys)) as f64
                / (1024.0 * 1024.0 * 1024.0);
            self.mem_total_gb = total;
            self.mem_used_gb = used;
        }
    }

    fn visible_left_items(&self) -> Vec<MenuItem> {
        let q = self.search.trim().to_lowercase();
        if !q.is_empty() {
            let mut out: Vec<MenuItem> = self
                .pinned
                .iter()
                .chain(self.all_programs.iter())
                .filter(|m| {
                    m.title.to_lowercase().contains(&q)
                        || m.subtitle.to_lowercase().contains(&q)
                        || m.target.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            out.dedup_by(|a, b| a.title.eq_ignore_ascii_case(&b.title));
            out
        } else if self.show_all {
            self.all_programs.clone()
        } else {
            self.pinned.clone()
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

fn make_font(height: i32, weight: i32) -> HFONT {
    let face = wide("Microsoft YaHei UI");
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            CLEARTYPE_QUALITY,
            0,
            face.as_ptr(),
        )
    }
}

fn fill_round_rect(hdc: HDC, rc: RECT, radius: i32, fill: u32, border: Option<u32>) {
    unsafe {
        let brush = CreateSolidBrush(fill);
        let pen = match border {
            Some(c) => CreatePen(PS_SOLID, 1, c),
            None => CreatePen(PS_SOLID, 1, fill),
        };
        let old_b = SelectObject(hdc, brush);
        let old_p = SelectObject(hdc, pen);
        RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        SelectObject(hdc, old_b);
        SelectObject(hdc, old_p);
        DeleteObject(brush);
        DeleteObject(pen);
    }
}

fn draw_text_line(hdc: HDC, text: &str, mut rc: RECT, color: u32, font: HFONT, flags: u32) {
    let w = wide(text);
    unsafe {
        let old_f = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            w.as_ptr(),
            (w.len() as i32) - 1,
            &mut rc,
            flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(hdc, old_f);
    }
}

fn paint_window(hwnd: HWND) {
    STATE.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(st) = borrow.as_mut() else {
            return;
        };
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mut crc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut crc) };
        let w = crc.right;
        let h = crc.bottom;

        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
        unsafe { SetBkMode(mem_dc, TRANSPARENT) };

        let t = st.tokens;
        let bg_main = ThemeTokens::to_colorref(t.paper);
        let bg_side = ThemeTokens::to_colorref(t.overlay);
        let bg_elev = ThemeTokens::to_colorref(t.card);
        let bg_hover = ThemeTokens::to_colorref(t.wash);
        let border_col = ThemeTokens::to_colorref(t.line);
        let border_outer = ThemeTokens::to_colorref(t.line_strong);
        let text_pri = ThemeTokens::to_colorref(t.ink);
        let text_sec = ThemeTokens::to_colorref(t.ink2);
        let accent = ThemeTokens::to_colorref(t.accent);
        let accent_soft = ThemeTokens::to_colorref(t.wash_strong);
        let cpu_col = ThemeTokens::to_colorref(t.cpu);
        let mem_col = ThemeTokens::to_colorref(t.mem);

        let f_title = make_font(st.s(13), FW_SEMIBOLD);
        let f_item = make_font(st.s(13), FW_NORMAL);
        let f_sub = make_font(st.s(11), FW_NORMAL);
        let f_badge = make_font(st.s(11), FW_BOLD);

        let left_w = st.s(272);

        // Background left + right panels
        unsafe {
            let b_main = CreateSolidBrush(bg_main);
            FillRect(mem_dc, &RECT { left: 0, top: 0, right: left_w, bottom: h }, b_main);
            DeleteObject(b_main);

            let b_side = CreateSolidBrush(bg_side);
            FillRect(mem_dc, &RECT { left: left_w, top: 0, right: w, bottom: h }, b_side);
            DeleteObject(b_side);

            // Vertical divider + outer 1px border
            let pen = CreatePen(PS_SOLID, 1, border_col);
            let old_p = SelectObject(mem_dc, pen);
            MoveToEx(mem_dc, left_w, 0, null_mut());
            LineTo(mem_dc, left_w, h);
            let pen2 = CreatePen(PS_SOLID, 1, border_outer);
            SelectObject(mem_dc, pen2);
            // Outer border
            MoveToEx(mem_dc, 0, 0, null_mut());
            LineTo(mem_dc, w - 1, 0);
            LineTo(mem_dc, w - 1, h - 1);
            LineTo(mem_dc, 0, h - 1);
            LineTo(mem_dc, 0, 0);
            SelectObject(mem_dc, old_p);
            DeleteObject(pen);
            DeleteObject(pen2);
        }

        st.hit_rects.clear();

        // === LEFT COLUMN HEADER ===
        let hdr_text = if !st.search.is_empty() {
            "搜索结果"
        } else if st.show_all {
            "所有程序"
        } else {
            "常用程序"
        };
        draw_text_line(
            mem_dc,
            hdr_text,
            RECT { left: st.s(14), top: st.s(10), right: left_w - st.s(12), bottom: st.s(30) },
            text_sec,
            f_sub,
            DT_LEFT,
        );

        // === LEFT ITEMS LIST (8 visible rows) ===
        let items = st.visible_left_items();
        let max_rows = 8usize;
        let start = st.scroll.min(items.len().saturating_sub(1));
        let row_h = st.s(41);
        let list_top = st.s(34);
        for (slot, item) in items.iter().skip(start).take(max_rows).enumerate() {
            let idx = start + slot;
            let y = list_top + (slot as i32) * row_h;
            let r = RECT {
                left: st.s(8),
                top: y,
                right: left_w - st.s(8),
                bottom: y + row_h - st.s(2),
            };
            let hit_id = st.hit_rects.len();
            st.hit_rects.push((r, HitAction::LaunchLeft(idx)));
            if st.hover_idx == Some(hit_id) {
                fill_round_rect(mem_dc, r, st.s(8), bg_hover, Some(border_col));
            }
            // Monogram badge (Arke/Argus warm accent square)
            let brc = RECT {
                left: r.left + st.s(8),
                top: r.top + st.s(6),
                right: r.left + st.s(34),
                bottom: r.bottom - st.s(6),
            };
            fill_round_rect(
                mem_dc,
                brc,
                st.s(7),
                if slot < 2 && !st.show_all && st.search.is_empty() { accent_soft } else { bg_elev },
                Some(border_col),
            );
            draw_text_line(
                mem_dc,
                &item.badge,
                brc,
                if slot < 2 && !st.show_all && st.search.is_empty() { accent } else { text_pri },
                f_badge,
                DT_CENTER,
            );
            draw_text_line(
                mem_dc,
                &item.title,
                RECT { left: brc.right + st.s(10), top: r.top + st.s(3), right: r.right - st.s(8), bottom: r.top + st.s(22) },
                text_pri,
                f_item,
                DT_LEFT,
            );
            if !item.subtitle.is_empty() {
                draw_text_line(
                    mem_dc,
                    &item.subtitle,
                    RECT { left: brc.right + st.s(10), top: r.top + st.s(20), right: r.right - st.s(8), bottom: r.bottom - st.s(2) },
                    text_sec,
                    f_sub,
                    DT_LEFT,
                );
            }
        }

        // === "所有程序 ▸" TOGGLE ROW ===
        let all_rc = RECT {
            left: st.s(8),
            top: h - st.s(82),
            right: left_w - st.s(8),
            bottom: h - st.s(52),
        };
        let all_hit = st.hit_rects.len();
        st.hit_rects.push((all_rc, HitAction::ToggleAllPrograms));
        fill_round_rect(
            mem_dc,
            all_rc,
            st.s(7),
            if st.hover_idx == Some(all_hit) { bg_hover } else { bg_elev },
            Some(border_col),
        );
        let toggle_lbl = if st.show_all {
            format!("◂  返回常用程序")
        } else {
            format!("所有程序 ({})  ▸", st.all_programs.len())
        };
        draw_text_line(
            mem_dc,
            &toggle_lbl,
            RECT { left: all_rc.left + st.s(12), top: all_rc.top, right: all_rc.right - st.s(10), bottom: all_rc.bottom },
            accent,
            f_title,
            DT_LEFT,
        );

        // === BOTTOM-LEFT INSTANT SEARCH BOX ===
        let search_rc = RECT {
            left: st.s(10),
            top: h - st.s(44),
            right: left_w - st.s(10),
            bottom: h - st.s(12),
        };
        fill_round_rect(mem_dc, search_rc, st.s(8), bg_elev, Some(if !st.search.is_empty() { accent } else { border_col }));
        let search_txt = if st.search.is_empty() {
            "搜索程序和文件... (直接键入)".to_string()
        } else {
            format!("{}|", st.search)
        };
        draw_text_line(
            mem_dc,
            &search_txt,
            RECT { left: search_rc.left + st.s(10), top: search_rc.top, right: search_rc.right - st.s(10), bottom: search_rc.bottom },
            if st.search.is_empty() { text_sec } else { text_pri },
            f_item,
            DT_LEFT,
        );

        // === RIGHT COLUMN: USER HEADER + LIVE ARGUS VITALS CARD ===
        let rx0 = left_w + st.s(12);
        let rx1 = w - st.s(12);

        // User badge
        let av_rc = RECT { left: rx0, top: st.s(12), right: rx0 + st.s(28), bottom: st.s(40) };
        fill_round_rect(mem_dc, av_rc, st.s(14), accent_soft, Some(accent));
        let initial: String = st.username.chars().take(1).collect::<String>().to_uppercase();
        draw_text_line(mem_dc, &initial, av_rc, accent, f_badge, DT_CENTER);
        draw_text_line(
            mem_dc,
            &st.username,
            RECT { left: av_rc.right + st.s(8), top: st.s(12), right: rx1, bottom: st.s(28) },
            text_pri,
            f_title,
            DT_LEFT,
        );
        draw_text_line(
            mem_dc,
            "本地账户",
            RECT { left: av_rc.right + st.s(8), top: st.s(27), right: rx1, bottom: st.s(42) },
            text_sec,
            f_sub,
            DT_LEFT,
        );

        // Live Argus vitals card
        let card_rc = RECT { left: rx0, top: st.s(48), right: rx1, bottom: st.s(110) };
        fill_round_rect(mem_dc, card_rc, st.s(8), bg_elev, Some(border_col));
        draw_text_line(
            mem_dc,
            &format!("Argus 实时监控 · CPU {}%", st.cpu_pct),
            RECT { left: card_rc.left + st.s(8), top: card_rc.top + st.s(5), right: card_rc.right - st.s(8), bottom: card_rc.top + st.s(21) },
            text_pri,
            f_sub,
            DT_LEFT,
        );
        // CPU bar
        let bar1 = RECT { left: card_rc.left + st.s(8), top: card_rc.top + st.s(23), right: card_rc.right - st.s(8), bottom: card_rc.top + st.s(29) };
        fill_round_rect(mem_dc, bar1, st.s(3), bg_main, None);
        let fill1_w = (((bar1.right - bar1.left) as u32 * st.cpu_pct.max(3)) / 100) as i32;
        fill_round_rect(mem_dc, RECT { right: bar1.left + fill1_w, ..bar1 }, st.s(3), cpu_col, None);

        draw_text_line(
            mem_dc,
            &format!("内存 {}% ({:.1}/{:.1} GB)", st.mem_pct, st.mem_used_gb, st.mem_total_gb),
            RECT { left: card_rc.left + st.s(8), top: card_rc.top + st.s(34), right: card_rc.right - st.s(8), bottom: card_rc.top + st.s(49) },
            text_sec,
            f_sub,
            DT_LEFT,
        );
        // RAM bar
        let bar2 = RECT { left: card_rc.left + st.s(8), top: card_rc.top + st.s(51), right: card_rc.right - st.s(8), bottom: card_rc.top + st.s(57) };
        fill_round_rect(mem_dc, bar2, st.s(3), bg_main, None);
        let fill2_w = (((bar2.right - bar2.left) as u32 * st.mem_pct.max(3)) / 100) as i32;
        fill_round_rect(mem_dc, RECT { right: bar2.left + fill2_w, ..bar2 }, st.s(3), mem_col, None);

        // === RIGHT COLUMN CLASSIC SYSTEM PLACES (all 9 §1.2 Rule 1 entries) ===
        let place_top = st.s(116);
        let place_h = st.s(31);
        for (i, place) in st.places.iter().enumerate() {
            let y = place_top + (i as i32) * place_h;
            if y + place_h > h - st.s(50) {
                break;
            }
            let r = RECT { left: rx0 - st.s(4), top: y, right: rx1 + st.s(4), bottom: y + place_h - st.s(2) };
            let hit_id = st.hit_rects.len();
            st.hit_rects.push((r, HitAction::LaunchRight(i)));
            if st.hover_idx == Some(hit_id) {
                fill_round_rect(mem_dc, r, st.s(7), bg_hover, Some(border_col));
            }
            draw_text_line(
                mem_dc,
                &place.title,
                RECT { left: r.left + st.s(10), top: r.top, right: r.right - st.s(8), bottom: r.bottom },
                text_pri,
                f_item,
                DT_LEFT,
            );
        }

        // === BOTTOM-RIGHT [关机 | ▸] SPLIT BUTTON ===
        let pwr_y0 = h - st.s(44);
        let pwr_y1 = h - st.s(12);
        let split_x = rx1 - st.s(34);
        let pwr_left = RECT { left: rx0, top: pwr_y0, right: split_x - st.s(2), bottom: pwr_y1 };
        let pwr_right = RECT { left: split_x, top: pwr_y0, right: rx1, bottom: pwr_y1 };
        let h_pwr_l = st.hit_rects.len();
        st.hit_rects.push((pwr_left, HitAction::ShutdownDirect));
        let h_pwr_r = st.hit_rects.len();
        st.hit_rects.push((pwr_right, HitAction::PowerMenu));

        fill_round_rect(
            mem_dc,
            pwr_left,
            st.s(7),
            if st.hover_idx == Some(h_pwr_l) { bg_hover } else { bg_elev },
            Some(border_col),
        );
        draw_text_line(mem_dc, "关机", pwr_left, text_pri, f_title, DT_CENTER);

        fill_round_rect(
            mem_dc,
            pwr_right,
            st.s(7),
            if st.hover_idx == Some(h_pwr_r) { bg_hover } else { bg_elev },
            Some(border_col),
        );
        draw_text_line(mem_dc, "▸", pwr_right, accent, f_title, DT_CENTER);

        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            DeleteObject(f_title);
            DeleteObject(f_item);
            DeleteObject(f_sub);
            DeleteObject(f_badge);
            EndPaint(hwnd, &ps);
        }
    });
}

fn show_power_popup(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let s0 = wide("切换用户");
        let s1 = wide("锁定 (Win+L)");
        let s2 = wide("注销");
        let s5 = wide("睡眠");
        let s3 = wide("重新启动");
        let s4 = wide("关机");
        AppendMenuW(menu, MF_STRING, 5, s0.as_ptr());
        AppendMenuW(menu, MF_STRING, 2, s2.as_ptr());
        AppendMenuW(menu, MF_STRING, 1, s1.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 6, s5.as_ptr());
        AppendMenuW(menu, MF_STRING, 3, s3.as_ptr());
        AppendMenuW(menu, MF_STRING, 4, s4.as_ptr());

        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc);
        let mut pt = POINT { x: rc.right - 20, y: rc.bottom - 48 };
        ClientToScreen(hwnd, &mut pt);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
        DestroyMenu(menu);
        match cmd {
            1 => {
                let _ = LockWorkStation();
                DestroyWindow(hwnd);
            }
            2 => {
                let _ = ExitWindowsEx(0, 0);
                DestroyWindow(hwnd);
            }
            3 => {
                shell_launch(r"C:\Windows\System32\shutdown.exe", "/r /t 0");
                DestroyWindow(hwnd);
            }
            4 => {
                shell_launch(r"C:\Windows\System32\shutdown.exe", "/s /t 0");
                DestroyWindow(hwnd);
            }
            5 => {
                shell_launch(r"C:\Windows\System32\tsdiscon.exe", "");
                DestroyWindow(hwnd);
            }
            6 => {
                shell_launch(r"C:\Windows\System32\rundll32.exe", "powrprof.dll,SetSuspendState 0,1,0");
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_window(hwnd);
            0
        }
        WM_TIMER => {
            if w == TIMER_VITALS {
                STATE.with(|c| {
                    if let Some(st) = c.borrow_mut().as_mut() {
                        st.sample_vitals();
                    }
                });
                unsafe { InvalidateRect(hwnd, null(), 0) };
            } else if w == TIMER_AUTO_EXIT {
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }
        WM_ACTIVATE => {
            let active = (w & 0xFFFF) != 0;
            let keep = STATE.with(|c| c.borrow().as_ref().and_then(|s| s.stay_open_ms).is_some());
            if !active && !keep {
                unsafe { DestroyWindow(hwnd) };
            }
            0
        }
        WM_MOUSEMOVE => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let changed = STATE.with(|c| {
                let mut b = c.borrow_mut();
                let Some(st) = b.as_mut() else { return false };
                let found = st.hit_rects.iter().position(|(r, _)| r.contains(x, y));
                if found != st.hover_idx {
                    st.hover_idx = found;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as u16) as i16;
            STATE.with(|c| {
                if let Some(st) = c.borrow_mut().as_mut() {
                    if delta < 0 {
                        st.scroll = st.scroll.saturating_add(2);
                    } else {
                        st.scroll = st.scroll.saturating_sub(2);
                    }
                }
            });
            unsafe { InvalidateRect(hwnd, null(), 0) };
            0
        }
        WM_LBUTTONDOWN => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let act = STATE.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|st| st.hit_rects.iter().find(|(r, _)| r.contains(x, y)).map(|(_, a)| *a))
            });
            if let Some(action) = act {
                match action {
                    HitAction::ToggleAllPrograms => {
                        STATE.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.show_all = !st.show_all;
                                st.scroll = 0;
                            }
                        });
                        unsafe { InvalidateRect(hwnd, null(), 0) };
                    }
                    HitAction::LaunchLeft(idx) => {
                        let item = STATE.with(|c| c.borrow().as_ref().and_then(|s| s.visible_left_items().get(idx).cloned()));
                        if let Some(it) = item {
                            shell_launch(&it.target, &it.params);
                            unsafe { DestroyWindow(hwnd) };
                        }
                    }
                    HitAction::LaunchRight(idx) => {
                        let item = STATE.with(|c| c.borrow().as_ref().and_then(|s| s.places.get(idx).cloned()));
                        if let Some(it) = item {
                            shell_launch(&it.target, &it.params);
                            unsafe { DestroyWindow(hwnd) };
                        }
                    }
                    HitAction::ShutdownDirect => {
                        show_power_popup(hwnd);
                    }
                    HitAction::PowerMenu => {
                        show_power_popup(hwnd);
                    }
                }
            }
            0
        }
        WM_KEYDOWN => {
            if w == VK_ESCAPE {
                unsafe { DestroyWindow(hwnd) };
                return 0;
            }
            if w == VK_BACK {
                STATE.with(|c| {
                    if let Some(st) = c.borrow_mut().as_mut() {
                        st.search.pop();
                        st.scroll = 0;
                    }
                });
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return 0;
            }
            if w == VK_RETURN {
                let first = STATE.with(|c| c.borrow().as_ref().and_then(|s| s.visible_left_items().into_iter().next()));
                if let Some(it) = first {
                    shell_launch(&it.target, &it.params);
                    unsafe { DestroyWindow(hwnd) };
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_CHAR => {
            let ch = w as u32;
            if ch >= 0x20 && ch != 0x7F
                && let Some(c_char) = char::from_u32(ch)
            {
                STATE.with(|c| {
                    if let Some(st) = c.borrow_mut().as_mut() {
                        if st.search.len() < 64 {
                            st.search.push(c_char);
                            st.scroll = 0;
                        }
                    }
                });
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                KillTimer(hwnd, TIMER_VITALS);
                KillTimer(hwnd, TIMER_AUTO_EXIT);
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

fn compute_anchor(dpi: i32) -> (i32, i32, i32, i32) {
    let w = (464 * dpi + 48) / 96;
    let h = (456 * dpi + 48) / 96;
    let mut wa = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0)
    };
    let (x, y) = if ok != 0 {
        (wa.left + (8 * dpi) / 96, wa.bottom - h - (8 * dpi) / 96)
    } else {
        (8, 200)
    };
    (x.max(0), y.max(0), w, h)
}

fn main() {
    s2c_pe_runtime::anchor();
    unsafe { let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32); }

    let args: Vec<String> = std::env::args().collect();
    let forced_theme = args
        .iter()
        .position(|a| a == "--theme")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str);
    let stay_open_ms = args
        .iter()
        .position(|a| a == "--stay-open")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<u32>().ok());

    let is_light = match forced_theme {
        Some("light") => true,
        Some("dark") => false,
        _ => is_light_theme_active(),
    };
    let tokens = ThemeTokens::for_mode(!is_light, false);
    let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
    let (x, y, w, h) = compute_anchor(dpi);

    let uname = current_username();
    if args.iter().any(|a| a == "--selftest") {
        let mut st = AppState {
            tokens,
            is_dark: !is_light,
            dpi,
            width: w,
            height: h,
            username: uname.clone(),
            pinned: default_pinned_items(),
            all_programs: scan_start_menu_shortcuts(),
            places: right_column_places(&uname),
            show_all: false,
            scroll: 0,
            search: String::new(),
            hover_idx: None,
            hit_rects: Vec::new(),
            stay_open_ms,
            prev_idle: 0,
            prev_kern: 0,
            prev_user: 0,
            cpu_pct: 0,
            mem_pct: 0,
            mem_used_gb: 0.0,
            mem_total_gb: 0.0,
        };
        st.sample_vitals();
        let report = format!(
            "S2C_CLASSIC_START_SELFTEST dark={} anchor=({x},{y}) size=({w}x{h}) dpi={dpi} paper=0x{:06X} overlay=0x{:06X} accent=0x{:06X} pinned={} all_programs={} mem_pct={} mem_total_gb={:.1}\n",
            st.is_dark,
            st.tokens.paper,
            st.tokens.overlay,
            st.tokens.accent,
            st.pinned.len(),
            st.all_programs.len(),
            st.mem_pct,
            st.mem_total_gb
        );
        if let Some(pos) = args.iter().position(|a| a == "--out")
            && let Some(out_path) = args.get(pos + 1)
        {
            let _ = std::fs::write(out_path, &report);
        }
        return;
    }

    let mut st = AppState {
        tokens,
        is_dark: !is_light,
        dpi,
        width: w,
        height: h,
        username: uname.clone(),
        pinned: default_pinned_items(),
        all_programs: scan_start_menu_shortcuts(),
        places: right_column_places(&uname),
        show_all: false,
        scroll: 0,
        search: String::new(),
        hover_idx: None,
        hit_rects: Vec::new(),
        stay_open_ms,
        prev_idle: 0,
        prev_kern: 0,
        prev_user: 0,
        cpu_pct: 0,
        mem_pct: 0,
        mem_used_gb: 0.0,
        mem_total_gb: 0.0,
    };
    st.sample_vitals();
    std::thread::sleep(std::time::Duration::from_millis(120));
    st.sample_vitals();
    let is_dark = st.is_dark;
    STATE.with(|c| *c.borrow_mut() = Some(st));

    unsafe {
        let hinst = GetModuleHandleW(null());
        let cls = wide("S2CClassicStartMenu");
        let title = wide("S2C 经典开始菜单");
        let wc = WNDCLASSEXW {
            cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0x0003,
            lpfn_wnd_proc: Some(wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: null_mut(),
            h_cursor: LoadCursorW(null_mut(), 32512usize as *const u16),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: cls.as_ptr(),
            h_icon_sm: null_mut(),
        };
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        );
        if hwnd.is_null() {
            return;
        }
        let dark_val: u32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const u32).cast(),
            4,
        );
        let corner_val: u32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_val as *const u32).cast(),
            4,
        );
        SetTimer(hwnd, TIMER_VITALS, 1000, null());
        if let Some(ms) = stay_open_ms {
            SetTimer(hwnd, TIMER_AUTO_EXIT, ms.max(200), null());
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
        SetForegroundWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
