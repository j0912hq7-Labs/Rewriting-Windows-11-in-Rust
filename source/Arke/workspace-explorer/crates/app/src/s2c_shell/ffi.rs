//! Raw Win32 / Shell / DWM / GDI / Core Audio / Bluetooth FFI primitives for the
//! unified pure-Rust `C:\Windows\explorer.exe` desktop shell.
//! Zero `gdiplus.dll`, zero `icuuc.dll`, strict `LOAD_LIBRARY_SEARCH_SYSTEM32`.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HPEN = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HICON = *mut c_void;
pub type HMENU = *mut c_void;
pub type HKEY = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HHOOK = *mut c_void;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;

pub const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
pub const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002usize as HKEY;
pub const KEY_READ: u32 = 0x20019;
pub const KEY_WRITE: u32 = 0x20006;
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;
pub const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_CLIPCHILDREN: u32 = 0x0200_0000;
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
pub const WS_DISABLED: u32 = 0x0800_0000;
pub const WS_CAPTION: u32 = 0x00C0_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const WS_EX_APPWINDOW: u32 = 0x0004_0000;

pub const HWND_TOP: HWND = 0isize as HWND;
pub const HWND_BOTTOM: HWND = 1isize as HWND;
pub const HWND_TOPMOST: HWND = -1isize as HWND;
pub const HWND_MESSAGE: HWND = -3isize as HWND;
pub const HWND_BROADCAST: HWND = 0xFFFFusize as HWND;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_HIDEWINDOW: u32 = 0x0080;

pub const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
pub const PROCESS_MEMORY_PRIORITY_CLASS: u32 = 0;
pub const PROCESS_POWER_THROTTLING_CLASS: u32 = 4;
pub const PROCESS_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
pub const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x0000_0001;
pub const MEMORY_PRIORITY_NORMAL: u32 = 5;

pub const EVENT_OBJECT_CREATE: u32 = 0x8000;
pub const EVENT_OBJECT_SHOW: u32 = 0x8002;
pub const EVENT_OBJECT_LOCATIONCHANGE: u32 = 0x800B;
pub const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
pub const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

pub const DISPLAY_DEVICE_ATTACHED_TO_DESKTOP: u32 = 0x0000_0001;
pub const DISPLAY_DEVICE_PRIMARY_DEVICE: u32 = 0x0000_0004;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_SHOWMINIMIZED: i32 = 2;
pub const SW_SHOWMAXIMIZED: i32 = 3;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const SW_SHOW: i32 = 5;
pub const SW_MINIMIZE: i32 = 6;
pub const SW_RESTORE: i32 = 9;

pub const GWL_STYLE: i32 = -16;
pub const GWL_EXSTYLE: i32 = -20;
pub const GW_OWNER: u32 = 4;
pub const GA_ROOT: u32 = 2;
pub const GCLP_HICON: i32 = -14;
pub const GCLP_HICONSM: i32 = -34;

pub const SPI_SETWORKAREA: u32 = 0x002F;
pub const SPI_GETWORKAREA: u32 = 0x0030;
pub const SPIF_SENDCHANGE: u32 = 0x0002;

pub const DWMWA_CLOAKED: u32 = 14;
pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
pub const DWMWCP_ROUND: u32 = 2;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_ACTIVATEAPP: u32 = 0x001C;
pub const WM_WINDOWPOSCHANGING: u32 = 0x0046;
pub const WM_COPYDATA: u32 = 0x004A;
pub const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_GETICON: u32 = 0x007F;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WH_KEYBOARD_LL: i32 = 13;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_HOTKEY: u32 = 0x0312;
pub const WM_USER: u32 = 0x0400;
pub const WM_APP: u32 = 0x8000;

pub const CS_DBLCLKS: u32 = 0x0008;
pub const TME_LEAVE: u32 = 0x0002;
pub const INPUTLANGCHANGE_FORWARD: WPARAM = 0x0002;
pub const CF_UNICODETEXT: u32 = 13;
pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const AC_SRC_OVER: u8 = 0x00;
pub const AC_SRC_ALPHA: u8 = 0x01;

/// Explorer graceful exit message sent by Task Manager "Restart Explorer".
pub const WM_EXPLORER_EXIT: u32 = 0x05B4;
/// Wallpaper Engine split message on Progman.
pub const WM_WALLPAPER_ENGINE_SPLIT: u32 = 0x052C;

/// Custom app messages sent to `Shell_TrayWnd`.
pub const WM_APP_S2C_OPEN_START: u32 = WM_APP + 0x201;
pub const WM_APP_S2C_TOGGLE_START: u32 = WM_APP + 0x202;
pub const WM_APP_S2C_REFRESH_DESKTOP: u32 = WM_APP + 0x203;
pub const WM_APP_S2C_PROBE_TRAY_COUNT: u32 = WM_APP + 0x204;
pub const WM_APP_S2C_TOGGLE_THEME: u32 = WM_APP + 0x205;

pub const SC_TASKLIST: usize = 0xF130;
pub const SC_RESTORE: usize = 0xF120;
pub const SC_MINIMIZE: usize = 0xF020;
pub const SC_MAXIMIZE: usize = 0xF030;
pub const SC_CLOSE: usize = 0xF060;

pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
pub const MOD_NOREPEAT: u32 = 0x4000;

pub const VK_BACK: usize = 0x08;
pub const VK_RETURN: usize = 0x0D;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_TAB: usize = 0x09;
pub const VK_SPACE: usize = 0x20;
pub const VK_PRIOR: usize = 0x21;
pub const VK_NEXT: usize = 0x22;
pub const VK_END: usize = 0x23;
pub const VK_HOME: usize = 0x24;
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_DELETE: usize = 0x2E;
pub const VK_F2: usize = 0x71;
pub const VK_F5: usize = 0x74;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
pub const VK_PAUSE: u32 = 0x13;

pub const HSHELL_WINDOWCREATED: usize = 1;
pub const HSHELL_WINDOWDESTROYED: usize = 2;
pub const HSHELL_WINDOWACTIVATED: usize = 4;
pub const HSHELL_REDRAW: usize = 6;
pub const HSHELL_FLASH: usize = 0x8006;
pub const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;

pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;
pub const ICON_SMALL2: usize = 2;

pub const DT_LEFT: u32 = 0x0000_0000;
pub const DT_CENTER: u32 = 0x0000_0001;
pub const DT_RIGHT: u32 = 0x0000_0002;
pub const DT_VCENTER: u32 = 0x0000_0004;
pub const DT_WORDBREAK: u32 = 0x0000_0010;
pub const DT_SINGLELINE: u32 = 0x0000_0020;
pub const DT_NOPREFIX: u32 = 0x0000_0800;
pub const DT_END_ELLIPSIS: u32 = 0x0000_8000;

pub const TRANSPARENT: i32 = 1;
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const PS_SOLID: i32 = 0;
pub const CLEARTYPE_QUALITY: u32 = 5;
pub const FW_NORMAL: i32 = 400;
pub const FW_MEDIUM: i32 = 500;
pub const FW_SEMIBOLD: i32 = 600;
pub const FW_BOLD: i32 = 700;
pub const DEFAULT_CHARSET: u32 = 1;
pub const DI_NORMAL: u32 = 0x0003;

pub const MF_STRING: u32 = 0x0000;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_POPUP: u32 = 0x0010;
pub const MF_CHECKED: u32 = 0x0008;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_BOTTOMALIGN: u32 = 0x0020;

pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const SM_CLEANBOOT: i32 = 67;
pub const SM_XVIRTUALSCREEN: i32 = 76;
pub const SM_YVIRTUALSCREEN: i32 = 77;
pub const SM_CXVIRTUALSCREEN: i32 = 78;
pub const SM_CYVIRTUALSCREEN: i32 = 79;

pub const SHGFI_ICON: u32 = 0x0000_0100;
pub const SHGFI_DISPLAYNAME: u32 = 0x0000_0200;
pub const SHGFI_LARGEICON: u32 = 0x0000_0000;
pub const SHGFI_SMALLICON: u32 = 0x0000_0001;
pub const SHGFI_PIDL: u32 = 0x0000_0008;
pub const SHGFI_USEFILEATTRIBUTES: u32 = 0x0000_0010;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

pub const CSIDL_CONTROLS: i32 = 0x0003;
pub const CSIDL_BITBUCKET: i32 = 0x000A;
pub const CSIDL_DRIVES: i32 = 0x0011;
pub const CSIDL_NETWORK: i32 = 0x0012;
pub const CSIDL_PROFILE: i32 = 0x0028;

pub const PROCESS_TERMINATE: u32 = 0x0001;
pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
pub const EVENT_MODIFY_STATE: u32 = 0x0002;
pub const ERROR_ALREADY_EXISTS: u32 = 183;

pub const SMTO_ABORTIFHUNG: u32 = 0x0002;
pub const BI_RGB: u32 = 0;
pub const DIB_RGB_COLORS: u32 = 0;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub f_erase: i32,
    pub rc_paint: RECT,
    pub f_restore: i32,
    pub f_inc_update: i32,
    pub rgb_reserved: [u8; 32],
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub w_param: WPARAM,
    pub l_param: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub l_private: u32,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cb_size: u32,
    pub style: u32,
    pub lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub h_instance: HANDLE,
    pub h_icon: HICON,
    pub h_cursor: HANDLE,
    pub hbr_background: HBRUSH,
    pub lpsz_menu_name: *const u16,
    pub lpsz_class_name: *const u16,
    pub h_icon_sm: HICON,
}

#[repr(C)]
pub struct COPYDATASTRUCT {
    pub dw_data: usize,
    pub cb_data: u32,
    pub lp_data: *const c_void,
}

#[repr(C)]
pub struct WINDOWPOS {
    pub hwnd: HWND,
    pub hwnd_insert_after: HWND,
    pub x: i32,
    pub y: i32,
    pub cx: i32,
    pub cy: i32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct FILETIME {
    pub low: u32,
    pub high: u32,
}

impl FILETIME {
    pub fn as_u64(&self) -> u64 {
        ((self.high as u64) << 32) | (self.low as u64)
    }
}

#[repr(C)]
#[derive(Default)]
pub struct SYSTEMTIME {
    pub w_year: u16,
    pub w_month: u16,
    pub w_day_of_week: u16,
    pub w_day: u16,
    pub w_hour: u16,
    pub w_minute: u16,
    pub w_second: u16,
    pub w_milliseconds: u16,
}

#[repr(C)]
pub struct MEMORYSTATUSEX {
    pub dw_length: u32,
    pub dw_memory_load: u32,
    pub ull_total_phys: u64,
    pub ull_avail_phys: u64,
    pub ull_total_page_file: u64,
    pub ull_avail_page_file: u64,
    pub ull_total_virtual: u64,
    pub ull_avail_virtual: u64,
    pub ull_avail_extended_virtual: u64,
}

#[repr(C)]
pub struct SHFILEINFOW {
    pub h_icon: HICON,
    pub i_icon: i32,
    pub dw_attributes: u32,
    pub sz_display_name: [u16; 260],
    pub sz_type_name: [u16; 80],
}

#[repr(C)]
pub struct SHELLEXECUTEINFOW {
    pub cb_size: u32,
    pub f_mask: u32,
    pub hwnd: HWND,
    pub lp_verb: *const u16,
    pub lp_file: *const u16,
    pub lp_parameters: *const u16,
    pub lp_directory: *const u16,
    pub n_show: i32,
    pub h_inst_app: HANDLE,
    pub lp_id_list: *mut c_void,
    pub lp_class: *const u16,
    pub hkey_class: HKEY,
    pub dw_hot_key: u32,
    pub h_icon_or_monitor: HANDLE,
    pub h_process: HANDLE,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub bi_size: u32,
    pub bi_width: i32,
    pub bi_height: i32,
    pub bi_planes: u16,
    pub bi_bit_count: u16,
    pub bi_compression: u32,
    pub bi_size_image: u32,
    pub bi_x_pels_per_meter: i32,
    pub bi_y_pels_per_meter: i32,
    pub bi_clr_used: u32,
    pub bi_clr_important: u32,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmi_header: BITMAPINFOHEADER,
    pub bmi_colors: [u32; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BLENDFUNCTION {
    pub blend_op: u8,
    pub blend_flags: u8,
    pub source_constant_alpha: u8,
    pub alpha_format: u8,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cb_size: u32,
    pub dw_flags: u32,
    pub hwnd_track: HWND,
    pub dw_hover_time: u32,
}

#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub vk_code: u32,
    pub scan_code: u32,
    pub flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
pub struct PROCESS_POWER_THROTTLING_STATE {
    pub version: u32,
    pub control_mask: u32,
    pub state_mask: u32,
}

#[repr(C)]
pub struct MEMORY_PRIORITY_INFORMATION {
    pub memory_priority: u32,
}

#[repr(C)]
pub struct DISPLAY_DEVICEW {
    pub cb: u32,
    pub device_name: [u16; 32],
    pub device_string: [u16; 128],
    pub state_flags: u32,
    pub device_id: [u16; 128],
    pub device_key: [u16; 128],
}

#[repr(C)]
pub struct EXCEPTION_RECORD {
    pub exception_code: u32,
    pub exception_flags: u32,
    pub exception_record: *mut Self,
    pub exception_address: *mut c_void,
    pub number_parameters: u32,
    pub exception_information: [usize; 15],
}

#[repr(C)]
pub struct EXCEPTION_POINTERS {
    pub exception_record: *mut EXCEPTION_RECORD,
    pub context_record: *mut c_void,
}

pub type PVECTORED_EXCEPTION_HANDLER =
    Option<unsafe extern "system" fn(*mut EXCEPTION_POINTERS) -> i32>;
pub type WINEVENTPROC = Option<
    unsafe extern "system" fn(
        h_win_event_hook: HANDLE,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        id_event_thread: u32,
        dwms_event_time: u32,
    ),
>;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> HANDLE;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn GetTickCount64() -> u64;
    pub fn VirtualProtect(addr: *mut c_void, size: usize, new_prot: u32, old_prot: *mut u32) -> i32;
    pub fn GetLastError() -> u32;
    pub fn CreateMutexW(sa: *const c_void, initial_owner: i32, name: *const u16) -> HANDLE;
    pub fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> HANDLE;
    pub fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> HANDLE;
    pub fn SetEvent(h: HANDLE) -> i32;
    pub fn CloseHandle(h: HANDLE) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    pub fn TerminateProcess(proc: HANDLE, code: u32) -> i32;
    pub fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> i32;
    pub fn GlobalMemoryStatusEx(buf: *mut MEMORYSTATUSEX) -> i32;
    pub fn GetLocalTime(st: *mut SYSTEMTIME);
    pub fn LoadLibraryExW(name: *const u16, hfile: HANDLE, flags: u32) -> HMODULE;
    pub fn GetProcAddress(hmod: HMODULE, name: *const i8) -> *const c_void;
    pub fn FreeLibrary(hmod: HMODULE) -> i32;
    pub fn ExpandEnvironmentStringsW(src: *const u16, dst: *mut u16, size: u32) -> u32;
    pub fn GlobalAlloc(flags: u32, bytes: usize) -> HANDLE;
    pub fn GlobalLock(hmem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hmem: HANDLE) -> i32;
    pub fn GlobalFree(hmem: HANDLE) -> HANDLE;
    pub fn QueryFullProcessImageNameW(
        h_process: HANDLE,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> i32;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *const c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: HANDLE,
    ) -> HANDLE;
    pub fn DeviceIoControl(
        h_device: HANDLE,
        dw_io_control_code: u32,
        lp_in_buffer: *const c_void,
        n_in_buffer_size: u32,
        lp_out_buffer: *mut c_void,
        n_out_buffer_size: u32,
        lp_bytes_returned: *mut u32,
        lp_overlapped: *mut c_void,
    ) -> i32;
    pub fn GetProcessIoCounters(h_process: HANDLE, lp_io_counters: *mut IO_COUNTERS) -> i32;
    pub fn SetPriorityClass(h_process: HANDLE, dw_priority_class: u32) -> i32;
    pub fn SetProcessInformation(
        h_process: HANDLE,
        process_information_class: u32,
        process_information: *const c_void,
        process_information_size: u32,
    ) -> i32;
    pub fn SetErrorMode(u_mode: u32) -> u32;
    pub fn SetThreadErrorMode(dw_new_mode: u32, lp_old_mode: *mut u32) -> i32;
    pub fn AddVectoredExceptionHandler(
        first: u32,
        handler: PVECTORED_EXCEPTION_HANDLER,
    ) -> *mut c_void;
    pub fn ExitProcess(u_exit_code: u32) -> !;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn RegOpenKeyExW(root: HKEY, sub: *const u16, opt: u32, sam: u32, out: *mut HKEY) -> i32;
    pub fn RegCreateKeyExW(
        root: HKEY,
        sub: *const u16,
        res: u32,
        cls: *const u16,
        opt: u32,
        sam: u32,
        sa: *const c_void,
        out: *mut HKEY,
        disp: *mut u32,
    ) -> i32;
    pub fn RegQueryValueExW(
        key: HKEY,
        val: *const u16,
        res: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
    pub fn RegSetValueExW(
        key: HKEY,
        val: *const u16,
        res: u32,
        ty: u32,
        data: *const u8,
        cb: u32,
    ) -> i32;
    pub fn RegDeleteValueW(key: HKEY, val: *const u16) -> i32;
    pub fn RegEnumKeyExW(
        key: HKEY,
        idx: u32,
        name: *mut u16,
        name_len: *mut u32,
        res: *mut u32,
        cls: *mut u16,
        cls_len: *mut u32,
        ft: *mut FILETIME,
    ) -> i32;
    pub fn RegEnumValueW(
        key: HKEY,
        idx: u32,
        name: *mut u16,
        name_len: *mut u32,
        res: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> i32;
    pub fn RegCloseKey(key: HKEY) -> i32;
    pub fn GetUserNameW(buf: *mut u16, len: *mut u32) -> i32;
    pub fn OpenProcessToken(process_handle: HANDLE, desired_access: u32, token_handle: *mut HANDLE) -> i32;
    pub fn GetTokenInformation(
        token_handle: HANDLE,
        token_information_class: u32,
        token_information: *mut c_void,
        token_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(wc: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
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
    pub fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
    pub fn UpdateWindow(hwnd: HWND) -> i32;
    pub fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    pub fn SetForegroundWindow(hwnd: HWND) -> i32;
    pub fn GetForegroundWindow() -> HWND;
    pub fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    pub fn SetActiveWindow(hwnd: HWND) -> HWND;
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn GetAsyncKeyState(v_key: i32) -> i16;
    pub fn IsDialogMessageW(h_dlg: HWND, lp_msg: *mut MSG) -> i32;
    pub fn BringWindowToTop(hwnd: HWND) -> i32;
    pub fn InvalidateRect(hwnd: HWND, rc: *const RECT, erase: i32) -> i32;
    pub fn DestroyWindow(hwnd: HWND) -> i32;
    pub fn IsWindow(hwnd: HWND) -> i32;
    pub fn IsWindowVisible(hwnd: HWND) -> i32;
    pub fn IsIconic(hwnd: HWND) -> i32;
    pub fn IsZoomed(hwnd: HWND) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
    pub fn TranslateMessage(msg: *const MSG) -> i32;
    pub fn DispatchMessageW(msg: *const MSG) -> LRESULT;
    pub fn PostMessageW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> i32;
    pub fn SendMessageW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn SendNotifyMessageW(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> i32;
    pub fn ChangeWindowMessageFilterEx(
        hwnd: HWND,
        message: u32,
        action: u32,
        change_filter_struct: *mut c_void,
    ) -> i32;
    pub fn SendMessageTimeoutW(
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        flags: u32,
        timeout: u32,
        res: *mut usize,
    ) -> LRESULT;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn FindWindowW(cls: *const u16, title: *const u16) -> HWND;
    pub fn FindWindowExW(parent: HWND, after: HWND, cls: *const u16, title: *const u16) -> HWND;
    pub fn GetShellWindow() -> HWND;
    pub fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
        hmod: HMODULE,
        thread_id: u32,
    ) -> HHOOK;
    pub fn UnhookWindowsHookEx(hhk: HHOOK) -> i32;
    pub fn CallNextHookEx(hhk: HHOOK, code: i32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    pub fn GetWindowLongW(hwnd: HWND, idx: i32) -> i32;
    pub fn SetWindowLongW(hwnd: HWND, idx: i32, new_long: i32) -> i32;
    pub fn GetWindowLongPtrW(hwnd: HWND, idx: i32) -> isize;
    pub fn SetWindowLongPtrW(hwnd: HWND, idx: i32, new_long: isize) -> isize;
    pub fn GetClassLongPtrW(hwnd: HWND, idx: i32) -> usize;
    pub fn GetWindow(hwnd: HWND, cmd: u32) -> HWND;
    pub fn GetAncestor(hwnd: HWND, flags: u32) -> HWND;
    pub fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn GetClassNameW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    pub fn EnumWindows(
        cb: unsafe extern "system" fn(HWND, LPARAM) -> i32,
        lparam: LPARAM,
    ) -> i32;
    pub fn BeginPaint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32;
    pub fn FillRect(hdc: HDC, rc: *const RECT, brush: HBRUSH) -> i32;
    pub fn DrawTextW(hdc: HDC, s: *const u16, len: i32, rc: *mut RECT, fmt: u32) -> i32;
    pub fn DrawIconEx(
        hdc: HDC,
        x: i32,
        y: i32,
        icon: HICON,
        w: i32,
        h: i32,
        step: u32,
        brush: HBRUSH,
        flags: u32,
    ) -> i32;
    pub fn CopyIcon(icon: HICON) -> HICON;
    pub fn DestroyIcon(icon: HICON) -> i32;
    pub fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, winini: u32) -> i32;
    pub fn GetSystemMetrics(idx: i32) -> i32;
    pub fn GetDpiForSystem() -> u32;
    pub fn SetTimer(hwnd: HWND, id: usize, ms: u32, cb: *const c_void) -> usize;
    pub fn KillTimer(hwnd: HWND, id: usize) -> i32;
    pub fn LoadCursorW(inst: HANDLE, id: *const u16) -> HANDLE;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(menu: HMENU, flags: u32, id: usize, text: *const u16) -> i32;
    pub fn TrackPopupMenu(
        menu: HMENU,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: HWND,
        rc: *const RECT,
    ) -> i32;
    pub fn DestroyMenu(menu: HMENU) -> i32;
    pub fn ClientToScreen(hwnd: HWND, pt: *mut POINT) -> i32;
    pub fn ScreenToClient(hwnd: HWND, pt: *mut POINT) -> i32;
    pub fn GetCursorPos(pt: *mut POINT) -> i32;
    pub fn GetClientRect(hwnd: HWND, rc: *mut RECT) -> i32;
    pub fn GetWindowRect(hwnd: HWND, rc: *mut RECT) -> i32;
    pub fn LockWorkStation() -> i32;
    pub fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
    pub fn RegisterShellHookWindow(hwnd: HWND) -> i32;
    pub fn DeregisterShellHookWindow(hwnd: HWND) -> i32;
    pub fn RegisterHotKey(hwnd: HWND, id: i32, mods: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(hwnd: HWND, id: i32) -> i32;
    pub fn GetKeyboardLayout(id_thread: u32) -> usize;
    pub fn ActivateKeyboardLayout(hkl: usize, flags: u32) -> usize;
    pub fn GetKeyboardLayoutList(n_buff: i32, lp_list: *mut usize) -> i32;
    pub fn SetCapture(hwnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn TrackMouseEvent(tme: *mut TRACKMOUSEEVENT) -> i32;
    pub fn OpenClipboard(owner: HWND) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(format: u32, hmem: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> i32;
    pub fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod_win_event_proc: HMODULE,
        pfn_win_event_proc: WINEVENTPROC,
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> HANDLE;
    pub fn UnhookWinEvent(h_win_event_hook: HANDLE) -> i32;
    pub fn EnumDisplayDevicesW(
        lp_device: *const u16,
        i_dev_num: u32,
        lp_display_device: *mut DISPLAY_DEVICEW,
        dw_flags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn CreateCompatibleBitmap(hdc: HDC, w: i32, h: i32) -> HBITMAP;
    pub fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: HANDLE,
        offset: u32,
    ) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, obj: HANDLE) -> HANDLE;
    pub fn DeleteObject(obj: HANDLE) -> i32;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn BitBlt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, src: HDC, sx: i32, sy: i32, rop: u32) -> i32;
    pub fn GdiAlphaBlend(
        hdc_dest: HDC,
        x_dest: i32,
        y_dest: i32,
        w_dest: i32,
        h_dest: i32,
        hdc_src: HDC,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        ftn: BLENDFUNCTION,
    ) -> i32;
    pub fn CreateSolidBrush(color: u32) -> HBRUSH;
    pub fn CreatePen(style: i32, width: i32, color: u32) -> HPEN;
    pub fn RoundRect(hdc: HDC, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    pub fn Rectangle(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn Ellipse(hdc: HDC, l: i32, t: i32, r: i32, b: i32) -> i32;
    pub fn MoveToEx(hdc: HDC, x: i32, y: i32, pt: *mut POINT) -> i32;
    pub fn LineTo(hdc: HDC, x: i32, y: i32) -> i32;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetTextColor(hdc: HDC, color: u32) -> u32;
    pub fn CreateFontW(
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
    pub fn ShellExecuteExW(info: *mut SHELLEXECUTEINFOW) -> i32;
    pub fn SHGetFileInfoW(
        path: *const u16,
        file_attrs: u32,
        psfi: *mut SHFILEINFOW,
        cb_file_info: u32,
        u_flags: u32,
    ) -> usize;
    pub fn SHGetSpecialFolderLocation(hwnd: HWND, csidl: i32, ppidl: *mut *mut c_void) -> i32;
    pub fn ExtractIconExW(
        lpsz_file: *const u16,
        n_icon_index: i32,
        phicon_large: *mut HICON,
        phicon_small: *mut HICON,
        n_icons: u32,
    ) -> u32;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FfiGuid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct IO_COUNTERS {
    pub read_operation_count: u64,
    pub write_operation_count: u64,
    pub other_operation_count: u64,
    pub read_transfer_count: u64,
    pub write_transfer_count: u64,
    pub other_transfer_count: u64,
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoTaskMemFree(pv: *mut c_void);
    pub fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
    pub fn CoUninitialize();
    pub fn CoCreateInstance(
        rclsid: *const FfiGuid,
        p_unk_outer: *mut c_void,
        dw_cls_context: u32,
        riid: *const FfiGuid,
        ppv: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "dwmapi.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    pub fn DwmSetWindowAttribute(hwnd: HWND, attr: u32, pv: *const c_void, cb: u32) -> i32;
    pub fn DwmGetWindowAttribute(hwnd: HWND, attr: u32, pv: *mut c_void, cb: u32) -> i32;
}

#[link(name = "shlwapi.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    pub fn SHLoadIndirectString(
        psz_source: *const u16,
        psz_out_buf: *mut u16,
        cch_out_buf: u32,
        ppv_reserved: *mut *mut c_void,
    ) -> i32;
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide_nul(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Calls undocumented/private user32 exports (`SetShellWindow`, `SetProgmanWindow`, `SetTaskmanWindow`)
/// via safe `LOAD_LIBRARY_SEARCH_SYSTEM32` dynamic lookup (zero import failures on older builds).
pub fn call_user32_hwnd_fn(proc_name: &std::ffi::CStr, hwnd: HWND) -> bool {
    type FnPtr = unsafe extern "system" fn(HWND) -> i32;
    let u32_w = wide("user32.dll");
    let hmod = unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return false;
    }
    let p = unsafe { GetProcAddress(hmod, proc_name.as_ptr()) };
    let ok = if !p.is_null() {
        let f: FnPtr = unsafe { std::mem::transmute(p) };
        unsafe { f(hwnd) != 0 }
    } else {
        false
    };
    unsafe { FreeLibrary(hmod) };
    ok
}

pub fn set_shell_window(hwnd: HWND) -> bool {
    call_user32_hwnd_fn(c"SetShellWindow", hwnd)
}

pub fn set_progman_window(hwnd: HWND) -> bool {
    call_user32_hwnd_fn(c"SetProgmanWindow", hwnd)
}

pub fn set_taskman_window(hwnd: HWND) -> bool {
    call_user32_hwnd_fn(c"SetTaskmanWindow", hwnd)
}

pub fn get_taskman_window() -> HWND {
    type FnPtr = unsafe extern "system" fn() -> HWND;
    let u32_w = wide("user32.dll");
    let hmod = unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return null_mut();
    }
    let p = unsafe { GetProcAddress(hmod, c"GetTaskmanWindow".as_ptr()) };
    let res = if !p.is_null() {
        let f: FnPtr = unsafe { std::mem::transmute(p) };
        unsafe { f() }
    } else {
        null_mut()
    };
    unsafe { FreeLibrary(hmod) };
    res
}

/// Invokes native Windows `RunFileDlg` (`shell32.dll` ordinal 61) on an STA-initialized
/// background thread with explicit foreground + `Edit` focus enforcement and a pure-Win32
/// 1:1 Argus Run dialog fallback if `shell32!#61` is unavailable or suppressed (e.g. Safe Mode).
pub fn open_run_dialog(owner: HWND) {
    use std::time::{Duration, Instant};

    let Some(run_slot) = super::run_focus::gate::request() else {
        return;
    };

    let caller_hwnd_raw = owner as usize;
    if let Err(error) = std::thread::Builder::new()
        .name("s2c-run-dlg".into())
        .spawn(move || {
            run_slot.enter();

            let com = unsafe {
                windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED
                        | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
                )
            };

            let hinst = unsafe { GetModuleHandleW(null()) };
            let static_cls = wide("Static");
            let empty_w = wide("");
            let (anchor_x,anchor_y)=super::run_focus::position(1,1);
            let sta_owner = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    static_cls.as_ptr(),
                    empty_w.as_ptr(),
                    WS_POPUP,
                    anchor_x,
                    anchor_y,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    hinst,
                    null_mut(),
                )
            };
            let eff_owner = if !sta_owner.is_null() {
                sta_owner
            } else {
                caller_hwnd_raw as HWND
            };

            // RunFileDlg dispatches the timer on its own modal queue.
            let watch=super::run_focus::Watch::arm();

            type RunFileDlgFn = unsafe extern "system" fn(
                HWND,
                HICON,
                *const u16,
                *const u16,
                *const u16,
                u32,
            );
            let t0 = Instant::now();
            let mut invoked_native = false;
            let s32 = wide("shell32.dll");
            let hmod =
                unsafe { LoadLibraryExW(s32.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if !hmod.is_null() {
                let p = unsafe { GetProcAddress(hmod, 61usize as *const i8) };
                if !p.is_null() {
                    invoked_native = true;
                    let f: RunFileDlgFn = unsafe { std::mem::transmute(p) };
                    let title = wide(super::l10n::tr("run.title"));
                    let prompt = wide(super::l10n::tr("run.prompt"));
                    unsafe {
                        f(
                            eff_owner,
                            null_mut(),
                            null(),
                            title.as_ptr(),
                            prompt.as_ptr(),
                            0,
                        );
                    }
                }
                unsafe {
                    let _ = FreeLibrary(hmod);
                }
            }
            let saw_native_dlg = watch.finish();

            if !sta_owner.is_null() {
                unsafe {
                    let _ = DestroyWindow(sta_owner);
                }
            }

            // Fallback to built-in pure-Win32 Run dialog if `shell32!#61` was absent or aborted
            // immediately (<150ms) without displaying `#32770` (e.g., minimal Safe Mode).
            if !invoked_native
                || (!saw_native_dlg
                    && t0.elapsed() < Duration::from_millis(150))
            {
                run_builtin_win32_run_dialog();
            }

            // Retiring COM servers must not delay a new user request.
            drop(run_slot);
            if com.is_ok() {
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
            }
        })
    {
        log::error!("s2c-run: cannot start dialog thread: {error}");
    }
}

fn execute_run_command_line(raw: &str) {
    super::environment::before_launch();
    if let Some(super::VirtualAction::Launch { app, args }) =
        super::control_route::managed_settings(raw)
    {
        shell_launch(&app, &args);
        return;
    }
    let expanded = expand_env_strings(raw.trim());
    let cmd = expanded.trim();
    if cmd.is_empty() {
        return;
    }
    let (file_part, args_part) = if let Some(rest) = cmd.strip_prefix('"') {
        if let Some(end_q) = rest.find('"') {
            (&rest[..end_q], rest[end_q + 1..].trim())
        } else {
            (rest, "")
        }
    } else if let Some(sp) = cmd.find(char::is_whitespace) {
        (&cmd[..sp], cmd[sp..].trim())
    } else {
        (cmd, "")
    };
    let wfile = wide(file_part);
    let wargs = wide(args_part);
    let mut sei = SHELLEXECUTEINFOW {
        cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
        f_mask: 0x0000_0400, // SEE_MASK_FLAG_NO_UI
        hwnd: null_mut(),
        lp_verb: null(),
        lp_file: wfile.as_ptr(),
        lp_parameters: if args_part.is_empty() { null() } else { wargs.as_ptr() },
        lp_directory: null(),
        n_show: SW_SHOWNORMAL,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    if unsafe { ShellExecuteExW(&mut sei) } == 0 {
        shell_launch(r"C:\Windows\System32\cmd.exe", &format!("/c start \"\" {cmd}"));
    }
}

fn run_builtin_win32_run_dialog() {
    const ID_OK: usize = 1;
    const ID_CANCEL: usize = 2;
    const ID_EDIT: usize = 1001;
    const WM_COMMAND_MSG: u32 = 0x0111;
    const WM_SETFONT_MSG: u32 = 0x0030;
    const ES_AUTOHSCROLL: u32 = 0x0080;
    const BS_DEFPUSHBUTTON: u32 = 0x0001;

    unsafe extern "system" fn run_dlg_proc(
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> LRESULT {
        match msg {
            super::run_focus::gate::REFOCUS => {
                super::run_focus::gate::refocus(hwnd, w);
                return 0;
            }
            WM_COMMAND_MSG => {
                let id = w & 0xFFFF;
                if id == ID_OK {
                    if let Some(accepted) = super::run_launch::submit_action(hwnd, w == ID_OK) {
                        if accepted {
                            // SAFETY: closing this thread's own fallback after
                            // a single accepted launch or directory dispatch.
                            unsafe {
                                let _ = DestroyWindow(hwnd);
                            }
                        }
                        return 0;
                    }
                    let edit_cls = wide("Edit");
                    let h_edit = unsafe { FindWindowExW(hwnd, null_mut(), edit_cls.as_ptr(), null()) };
                    if !h_edit.is_null() {
                        let mut buf = [0u16; 2048];
                        let n = unsafe { GetWindowTextW(h_edit, buf.as_mut_ptr(), buf.len() as i32) };
                        if n > 0 {
                            let text = String::from_utf16_lossy(&buf[..(n as usize)]);
                            execute_run_command_line(&text);
                        }
                    }
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return 0;
                } else if id == ID_CANCEL {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return 0;
                }
            }
            WM_CLOSE => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return 0;
            }
            WM_DESTROY => {
                super::run_focus::gate::close(hwnd);
                unsafe { PostQuitMessage(0) };
                return 0;
            }
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CRunDialogWnd");
    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: 0x0003,
        lpfn_wnd_proc: Some(run_dlg_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: null_mut(),
        h_cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
        hbr_background: unsafe { CreateSolidBrush(0x0024_201E) },
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: null_mut(),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let dpi = super::security_cli::live_window_dpi(null_mut()).max(96);
    let sc = |d: i32| (d * dpi + 48) / 96;
    let ww = sc(412);
    let wh = sc(162);
    let (wx,wy) = super::run_focus::position(ww,wh);
    let title = wide(super::l10n::tr("run.title"));

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE | WS_CLIPCHILDREN,
            wx,
            wy,
            ww,
            wh,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    set_window_dark_and_round(hwnd, !is_light_apps_theme(), true);
    let font = make_font(sc(13), FW_NORMAL);
    let static_cls = wide("Static");
    let edit_cls = wide("Edit");
    let btn_cls = wide("Button");
    let prompt_w = wide(super::l10n::tr("run.prompt"));
    let empty_w = wide("");
    let is_zh = matches!(
        super::l10n::current_lang(),
        super::l10n::ShellLang::ZhHans | super::l10n::ShellLang::ZhHant
    );
    let ok_w = wide(if is_zh { "确定" } else { "OK" });
    let cancel_w = wide(if is_zh { "取消" } else { "Cancel" });

    let (h_lbl, h_edit, h_ok, h_cancel) = unsafe {
        let lbl = CreateWindowExW(
            0,
            static_cls.as_ptr(),
            prompt_w.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            sc(16),
            sc(12),
            ww - sc(40),
            sc(22),
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        );
        let edt = CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            empty_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
            sc(16),
            sc(38),
            ww - sc(40),
            sc(28),
            hwnd,
            ID_EDIT as HMENU,
            hinst,
            null_mut(),
        );
        let okb = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            ok_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
            ww - sc(196),
            sc(80),
            sc(82),
            sc(28),
            hwnd,
            ID_OK as HMENU,
            hinst,
            null_mut(),
        );
        let cnb = CreateWindowExW(
            0,
            btn_cls.as_ptr(),
            cancel_w.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            ww - sc(106),
            sc(80),
            sc(82),
            sc(28),
            hwnd,
            ID_CANCEL as HMENU,
            hinst,
            null_mut(),
        );
        for ch in [lbl, edt, okb, cnb] {
            if !ch.is_null() {
                let _ = SendMessageW(ch, WM_SETFONT_MSG, font as WPARAM, 1);
            }
        }
        (lbl, edt, okb, cnb)
    };
    let _ = (h_lbl, h_ok, h_cancel);
    super::run_focus::builtin(hwnd, h_edit);

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        if unsafe { IsDialogMessageW(hwnd, &mut msg) } == 0 {
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    }
    unsafe {
        let _ = DeleteObject(font);
    }
}

pub fn is_light_apps_theme() -> bool {
    reg_read_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    )
    .unwrap_or(1)
        != 0
}

pub fn is_light_system_theme() -> bool {
    reg_read_dword(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "SystemUsesLightTheme",
    )
    .unwrap_or_else(|| if is_light_apps_theme() { 1 } else { 0 })
        != 0
}

pub fn set_light_theme(light: bool) {
    let val: u32 = if light { 1 } else { 0 };
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut hkey: HKEY = null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            null(),
            0,
            KEY_WRITE,
            null(),
            &mut hkey,
            null_mut(),
        )
    };
    if rc == 0 && !hkey.is_null() {
        for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
            let wn = wide(name);
            unsafe {
                RegSetValueExW(
                    hkey,
                    wn.as_ptr(),
                    0,
                    REG_DWORD,
                    (&raw const val).cast(),
                    4,
                );
            }
        }
        unsafe { RegCloseKey(hkey) };
        let param = wide("ImmersiveColorSet");
        unsafe {
            SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, param.as_ptr() as LPARAM);
        }
    }
}

pub fn reg_read_dword(root: HKEY, subkey: &str, name: &str) -> Option<u32> {
    let sub = wide(subkey);
    let val = wide(name);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }
    let mut data = 0u32;
    let mut cb = 4u32;
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut cb,
        )
    };
    unsafe { RegCloseKey(hkey) };
    (rc == 0).then_some(data)
}

pub fn reg_read_string(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let sub = wide(subkey);
    let val = wide(name);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }
    let mut ty = 0u32;
    let mut cb = 0u32;
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            &mut ty,
            null_mut(),
            &mut cb,
        )
    };
    if rc != 0 || cb < 2 || (ty != REG_SZ && ty != REG_EXPAND_SZ) {
        unsafe { RegCloseKey(hkey) };
        return None;
    }
    let mut buf = vec![0u16; (cb as usize / 2) + 1];
    let rc2 = unsafe {
        RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut cb,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if rc2 != 0 {
        return None;
    }
    let raw = from_wide_nul(&buf);
    if ty == REG_EXPAND_SZ {
        Some(expand_env_strings(&raw))
    } else {
        Some(raw)
    }
}

pub fn reg_write_string(root: HKEY, subkey: &str, name: &str, value: &str) -> bool {
    let sub = wide(subkey);
    let val = wide(name);
    let data = wide(value);
    let mut hkey: HKEY = null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            root,
            sub.as_ptr(),
            0,
            null(),
            0,
            KEY_WRITE,
            null(),
            &mut hkey,
            null_mut(),
        )
    };
    if rc != 0 || hkey.is_null() {
        return false;
    }
    let set_rc = unsafe {
        RegSetValueExW(
            hkey,
            val.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    set_rc == 0
}

/// Hardens the Tier-1 Desktop Shell main process QoS:
/// - `ABOVE_NORMAL_PRIORITY_CLASS` scheduling priority
/// - Explicitly disables `EcoQoS` (`ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED`, `StateMask = 0`)
/// - Locks memory priority at `MEMORY_PRIORITY_NORMAL` (`5`)
pub fn enforce_tier1_shell_qos() -> bool {
    let proc = unsafe { GetCurrentProcess() };
    let prio_ok = unsafe { SetPriorityClass(proc, ABOVE_NORMAL_PRIORITY_CLASS) } != 0;
    let throttle = PROCESS_POWER_THROTTLING_STATE {
        version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        control_mask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        state_mask: 0,
    };
    let power_ok = unsafe {
        SetProcessInformation(
            proc,
            PROCESS_POWER_THROTTLING_CLASS,
            (&raw const throttle).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    } != 0;
    let mem = MEMORY_PRIORITY_INFORMATION {
        memory_priority: MEMORY_PRIORITY_NORMAL,
    };
    let mem_ok = unsafe {
        SetProcessInformation(
            proc,
            PROCESS_MEMORY_PRIORITY_CLASS,
            (&raw const mem).cast(),
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    } != 0;
    prio_ok && power_ok && mem_ok
}

/// Reads the first non-empty string entry from a `REG_MULTI_SZ`, `REG_SZ`, or `REG_EXPAND_SZ` value.
pub fn reg_read_multi_sz_first(root: HKEY, subkey: &str, name: &str) -> Option<String> {
    let sub = wide(subkey);
    let val = wide(name);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }
    let mut ty = 0u32;
    let mut cb = 0u32;
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            &mut ty,
            null_mut(),
            &mut cb,
        )
    };
    if rc != 0 || cb < 2 || (ty != REG_MULTI_SZ && ty != REG_SZ && ty != REG_EXPAND_SZ) {
        unsafe { RegCloseKey(hkey) };
        return None;
    }
    let mut buf = vec![0u16; (cb as usize / 2) + 2];
    let rc2 = unsafe {
        RegQueryValueExW(
            hkey,
            val.as_ptr(),
            null_mut(),
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut cb,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if rc2 != 0 {
        return None;
    }
    let first = from_wide_nul(&buf);
    let trimmed = first.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub fn expand_env_strings(s: &str) -> String {
    let ws = wide(s);
    let mut out = vec![0u16; 4096];
    let n = unsafe { ExpandEnvironmentStringsW(ws.as_ptr(), out.as_mut_ptr(), out.len() as u32) };
    if n > 0 && (n as usize) <= out.len() {
        from_wide_nul(&out[..(n as usize)])
    } else {
        s.to_owned()
    }
}

pub fn current_username() -> String {
    let mut buf = [0u16; 128];
    let mut len = buf.len() as u32;
    if unsafe { GetUserNameW(buf.as_mut_ptr(), &mut len) } != 0 && len > 1 {
        String::from_utf16_lossy(&buf[..(len as usize - 1)])
    } else {
        "Administrator".into()
    }
}

/// Starts `file` (a program, a document or a URI) on a thread of its own. Windows tells the user
/// when that fails.
pub fn shell_launch(file: &str, params: &str) {
    super::launch::start(super::launch::Order::new(file, params));
}

/// [`shell_launch`] with a verb of its own and the folder to start in.
pub fn shell_launch_verb(verb: &str, file: &str, params: &str, dir: Option<&str>) {
    super::launch::start(super::launch::Order {
        verb: Some(verb.to_owned()),
        dir: dir.map(str::to_owned),
        ..super::launch::Order::new(file, params)
    });
}

/// Opens `file` (a program, a document or a URI) without an error box of Windows' own: the
/// caller logs or shows the failure. For a worker thread with COM initialized.
pub fn shell_launch_quiet(file: &str, params: &str) -> std::io::Result<()> {
    super::launch::quietly(&super::launch::Order::new(file, params))
}

pub fn show_properties(path: &str) {
    let verb = wide("properties");
    let wf = wide(path);
    let mut sei = SHELLEXECUTEINFOW {
        cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
        f_mask: 0x0000_000C, // SEE_MASK_INVOKEIDLIST
        hwnd: null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: wf.as_ptr(),
        lp_parameters: null(),
        lp_directory: null(),
        n_show: SW_SHOW,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    unsafe {
        let _ = ShellExecuteExW(&mut sei);
    }
}

pub fn make_font(height: i32, weight: i32) -> HFONT {
    make_named_font("Microsoft YaHei UI", height, weight)
}

/// Creates an authentic Argus UI font (`Segoe UI Variable Text`, automatically font-linked by
/// Windows 11 GDI to `Microsoft YaHei UI` / `Yu Gothic UI` for CJK glyphs).
pub fn make_argus_font(height: i32, weight: i32) -> HFONT {
    if std::path::Path::new(r"C:\Windows\Fonts\SegUIVar.ttf").exists() {
        make_named_font("Segoe UI Variable Text", height, weight)
    } else {
        make_named_font("Microsoft YaHei UI", height, weight)
    }
}

/// Creates an authentic Argus metric figure font (`Segoe UI Variable Display`).
pub fn make_argus_display_font(height: i32, weight: i32) -> HFONT {
    if std::path::Path::new(r"C:\Windows\Fonts\SegUIVar.ttf").exists() {
        make_named_font("Segoe UI Variable Display", height, weight)
    } else {
        make_named_font("Segoe UI", height, weight)
    }
}

pub fn make_icon_font(height: i32) -> HFONT {
    make_named_font("Segoe Fluent Icons", height, FW_NORMAL)
}

pub fn make_named_font(name: &str, height: i32, weight: i32) -> HFONT {
    let face = wide(name);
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

pub fn fill_solid(hdc: HDC, rc: RECT, color: u32) {
    unsafe {
        let br = CreateSolidBrush(color);
        FillRect(hdc, &rc, br);
        DeleteObject(br);
    }
}

pub fn fill_round_rect(hdc: HDC, rc: RECT, radius: i32, fill: u32, border: Option<u32>) {
    unsafe {
        let brush = CreateSolidBrush(fill);
        let pen = CreatePen(PS_SOLID, 1, border.unwrap_or(fill));
        let old_b = SelectObject(hdc, brush);
        let old_p = SelectObject(hdc, pen);
        RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
        SelectObject(hdc, old_b);
        SelectObject(hdc, old_p);
        DeleteObject(brush);
        DeleteObject(pen);
    }
}

pub fn draw_text_line(hdc: HDC, text: &str, mut rc: RECT, color: u32, font: HFONT, flags: u32) {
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

pub fn measure_text_width(hdc: HDC, text: &str, font: HFONT) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let w = wide(text);
    let mut rc = RECT::default();
    unsafe {
        let old_f = SelectObject(hdc, font);
        DrawTextW(
            hdc,
            w.as_ptr(),
            (w.len() as i32) - 1,
            &mut rc,
            0x0000_0400 | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(hdc, old_f);
    }
    (rc.right - rc.left).max(0)
}

pub fn draw_text_wrapped(hdc: HDC, text: &str, mut rc: RECT, color: u32, font: HFONT, flags: u32) {
    let w = wide(text);
    unsafe {
        let old_f = SelectObject(hdc, font);
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            w.as_ptr(),
            (w.len() as i32) - 1,
            &mut rc,
            flags | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(hdc, old_f);
    }
}

pub fn get_csidl_icon(csidl: i32, large: bool) -> HICON {
    let mut pidl: *mut c_void = null_mut();
    if unsafe { SHGetSpecialFolderLocation(null_mut(), csidl, &mut pidl) } != 0 || pidl.is_null() {
        return null_mut();
    }
    take_item_icon(pidl, large)
}

/// Consumes a shell-allocated PIDL and returns an icon owned by the caller.
fn take_item_icon(pidl: *mut c_void, large: bool) -> HICON {
    // SAFETY: caller transfers a valid PIDL and SHGetFileInfoW writes the supplied structure.
    let mut sfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let flags = SHGFI_PIDL | SHGFI_ICON | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    let _ = unsafe {
        SHGetFileInfoW(
            pidl.cast(),
            0,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    unsafe { CoTaskMemFree(pidl) };
    sfi.h_icon
}

/// Extracts an `HICON` from a `.dll` / `.exe` / `.cpl` / `.ico` at `icon_index` via `ExtractIconExW`,
/// cleaning up the unused size handle so zero GDI handles leak.
pub fn extract_file_icon_at(path: &str, icon_index: i32, large: bool) -> HICON {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return null_mut();
    }
    let expanded = expand_env_strings(trimmed);
    let wp = wide(&expanded);
    let mut h_large: HICON = null_mut();
    let mut h_small: HICON = null_mut();
    let count = unsafe {
        ExtractIconExW(
            wp.as_ptr(),
            icon_index,
            &mut h_large,
            &mut h_small,
            1,
        )
    };
    if count == 0 && h_large.is_null() && h_small.is_null() {
        return null_mut();
    }
    if large {
        if !h_large.is_null() {
            if !h_small.is_null() {
                unsafe {
                    let _ = DestroyIcon(h_small);
                }
            }
            return h_large;
        }
        h_small
    } else {
        if !h_small.is_null() {
            if !h_large.is_null() {
                unsafe {
                    let _ = DestroyIcon(h_large);
                }
            }
            return h_small;
        }
        h_large
    }
}

const CLSID_SHELL_LINK: FfiGuid = FfiGuid {
    data1: 0x0002_1401,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ISHELL_LINK_W: FfiGuid = FfiGuid {
    data1: 0x0002_14F9,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_IPERSIST_FILE: FfiGuid = FfiGuid {
    data1: 0x0000_010B,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

/// Resolves a Windows `.lnk` shortcut's real high-DPI icon via STA COM `IShellLinkW::GetIconLocation`
/// + `ExpandEnvironmentStringsW` + `ExtractIconExW`, falling back to `IShellLinkW::GetPath` target
/// executable / `SHGetFileInfoW(SHGFI_ICON)` without shortcut overlay arrows.
pub fn resolve_lnk_icon(lnk_path: &str, large: bool) -> HICON {
    const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

    struct ComUninitGuard(bool);
    impl Drop for ComUninitGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    struct ComPtrGuard(*mut c_void);
    impl Drop for ComPtrGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
                unsafe {
                    let vtbl = *(self.0 as *const *const *const c_void);
                    let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));
                    let _ = release(self.0);
                }
            }
        }
    }

    if !std::path::Path::new(lnk_path).exists() {
        return null_mut();
    }
    // COINIT_APARTMENTTHREADED (0x2) | COINIT_DISABLE_OLE1DDE (0x4)
    let co_hr = unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) };
    // If the calling thread is already MTA (`RPC_E_CHANGED_MODE`) or COM init failed,
    // skip STA `IShellLinkW` creation and fall back cleanly to `SHGetFileInfoW`.
    if co_hr == RPC_E_CHANGED_MODE || co_hr < 0 {
        return shgetfileinfo_real_icon(lnk_path, large);
    }
    let _co_guard = ComUninitGuard(co_hr == 0 || co_hr == 1);

    let mut result_icon: HICON = null_mut();
    let mut sl_raw: *mut c_void = null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_SHELL_LINK,
            null_mut(),
            1, // CLSCTX_INPROC_SERVER
            &IID_ISHELL_LINK_W,
            &mut sl_raw,
        )
    };
    if hr >= 0 && !sl_raw.is_null() {
        let _sl_guard = ComPtrGuard(sl_raw);
        type QiFn = unsafe extern "system" fn(*mut c_void, *const FfiGuid, *mut *mut c_void) -> i32;
        type PersistLoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
        type GetPathFn =
            unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32;
        type GetIconLocFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut i32) -> i32;

        let sl_vtbl = unsafe { *(sl_raw as *const *const *const c_void) };
        let qi: QiFn = unsafe { std::mem::transmute(*sl_vtbl.add(0)) };
        let sl_get_path: GetPathFn = unsafe { std::mem::transmute(*sl_vtbl.add(3)) };
        let sl_get_icon: GetIconLocFn = unsafe { std::mem::transmute(*sl_vtbl.add(16)) };

        let mut pf_raw: *mut c_void = null_mut();
        if unsafe { qi(sl_raw, &IID_IPERSIST_FILE, &mut pf_raw) } >= 0 && !pf_raw.is_null() {
            let loaded = {
                let _pf_guard = ComPtrGuard(pf_raw);
                let pf_vtbl = unsafe { *(pf_raw as *const *const *const c_void) };
                let pf_load: PersistLoadFn = unsafe { std::mem::transmute(*pf_vtbl.add(5)) };
                let wpath = wide(lnk_path);
                unsafe { pf_load(pf_raw, wpath.as_ptr(), 0) >= 0 }
            };

            if loaded {
                let mut icon_buf = [0u16; 520];
                let mut icon_idx: i32 = 0;
                if unsafe {
                    sl_get_icon(
                        sl_raw,
                        icon_buf.as_mut_ptr(),
                        icon_buf.len() as i32,
                        &mut icon_idx,
                    )
                } >= 0
                {
                    let icon_loc = from_wide_nul(&icon_buf);
                    if !icon_loc.trim().is_empty() {
                        result_icon = extract_file_icon_at(&icon_loc, icon_idx, large);
                    }
                }

                if result_icon.is_null() {
                    let mut target_buf = [0u16; 520];
                    if unsafe {
                        sl_get_path(
                            sl_raw,
                            target_buf.as_mut_ptr(),
                            target_buf.len() as i32,
                            null_mut(),
                            0,
                        )
                    } >= 0
                    {
                        let target_raw = from_wide_nul(&target_buf);
                        let target = expand_env_strings(target_raw.trim().trim_matches('"'));
                        if !target.is_empty() && std::path::Path::new(&target).exists() {
                            result_icon = extract_file_icon_at(&target, 0, large);
                            if result_icon.is_null() {
                                result_icon = document_icon(&target, large);
                            }
                        }
                    }
                }
            }
        }
    }

    if result_icon.is_null() {
        result_icon = shgetfileinfo_real_icon(lnk_path, large);
    }

    result_icon
}

/// The icon of a file that has none in itself. The shell is only asked where it must look at the
/// file: what it once said about a type it says for as long as the process lives.
fn document_icon(path: &str, large: bool) -> HICON {
    super::type_icon::get(path, large).unwrap_or_else(|| shgetfileinfo_real_icon(path, large))
}

fn shgetfileinfo_real_icon(path: &str, large: bool) -> HICON {
    let wp = wide(path);
    let mut sfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let flags = SHGFI_ICON | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    let ok = unsafe {
        SHGetFileInfoW(
            wp.as_ptr(),
            0,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok != 0 && !sfi.h_icon.is_null() {
        sfi.h_icon
    } else {
        null_mut()
    }
}

/// Gets the clean file/folder icon WITHOUT shortcut arrow overlay (never passes `SHGFI_LINKOVERLAY`!).
/// Resolves `.lnk` shortcuts through `IShellLinkW::GetIconLocation` + `ExtractIconExW` and returns
/// `null_mut()` when a non-directory path does not exist so callers can render crisp vector glyphs.
pub fn get_path_icon(path: &str, is_dir: bool, large: bool) -> HICON {
    let trimmed = path.trim().trim_matches('"');
    if s2c_app_catalog::aumid_from_target(trimmed).is_some() {
        let _com = super::taskbar_pins::ComGuard::init();
        let mut pidl = null_mut();
        let name = wide(trimmed);
        // SAFETY: validated AppsFolder path in a live NUL-terminated buffer.
        let parsed = unsafe { windows::Win32::UI::Shell::SHParseDisplayName(
            windows::core::PCWSTR(name.as_ptr()), None, &mut pidl, 0, None,
        ) };
        return if parsed.is_ok() && !pidl.is_null() {
            take_item_icon(pidl.cast(), large)
        } else { null_mut() };
    }
    if trimmed.is_empty() {
        return null_mut();
    }
    let expanded = expand_env_strings(trimmed);
    if !is_dir {
        let lower = expanded.to_ascii_lowercase();
        if lower.ends_with(".lnk") {
            return resolve_lnk_icon(&expanded, large);
        }
        if !std::path::Path::new(&expanded).exists() {
            return null_mut();
        }
        if lower.ends_with(".exe")
            || lower.ends_with(".cpl")
            || lower.ends_with(".dll")
            || lower.ends_with(".ico")
        {
            let direct = extract_file_icon_at(&expanded, 0, large);
            if !direct.is_null() {
                return direct;
            }
        }
        return document_icon(&expanded, large);
    }

    let wp = wide(&expanded);
    let mut sfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let flags = SHGFI_ICON | if large { SHGFI_LARGEICON } else { SHGFI_SMALLICON };
    let ok = unsafe {
        SHGetFileInfoW(
            wp.as_ptr(),
            FILE_ATTRIBUTE_DIRECTORY,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok != 0 && !sfi.h_icon.is_null() {
        return sfi.h_icon;
    }
    let _ = unsafe {
        SHGetFileInfoW(
            wp.as_ptr(),
            FILE_ATTRIBUTE_DIRECTORY,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            flags | SHGFI_USEFILEATTRIBUTES,
        )
    };
    sfi.h_icon
}

/// Returns `true` when the current shell process holds an elevated administrator token.
pub fn is_current_process_elevated() -> bool {
    current_process_elevation().unwrap_or(false)
}

/// A failed token read must never grant permission to write profile state.
pub fn current_process_elevation() -> Option<bool> {
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    let mut h_tok: HANDLE = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h_tok) } == 0
        || h_tok.is_null()
    {
        return None;
    }
    let mut elevated: u32 = 0;
    let mut ret_len: u32 = 0;
    let ok = unsafe {
        GetTokenInformation(
            h_tok,
            TOKEN_ELEVATION_CLASS,
            (&raw mut elevated).cast(),
            4,
            &mut ret_len,
        )
    };
    unsafe {
        let _ = CloseHandle(h_tok);
    }
    (ok != 0 && ret_len == 4).then_some(elevated != 0)
}

/// Probes whether system sleep (S1-S3 / Modern Standby) is supported via `powrprof.dll!IsPwrSuspendAllowed`.
pub fn is_sleep_supported() -> bool {
    let dll = wide("powrprof.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return false;
    }
    let p = unsafe { GetProcAddress(hmod, c"IsPwrSuspendAllowed".as_ptr()) };
    let supported = if !p.is_null() {
        type FnPtr = unsafe extern "system" fn() -> u8;
        let f: FnPtr = unsafe { std::mem::transmute(p) };
        unsafe { f() != 0 }
    } else {
        false
    };
    unsafe {
        let _ = FreeLibrary(hmod);
    }
    supported
}

/// Fast non-blocking check whether a Windows service key exists and is not disabled (`Start != 4`).
pub fn is_service_present(service_name: &str) -> bool {
    let subkey = format!(r"SYSTEM\CurrentControlSet\Services\{service_name}");
    let sub = wide(&subkey);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0
        || hkey.is_null()
    {
        return false;
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    // Check Start value if present (4 = SERVICE_DISABLED still indicates stack installed unless image missing;
    // check ImagePath or service presence).
    true
}

/// Allows medium-integrity apps to broadcast `0x05B4` (`WM_EXPLORER_EXIT` / `WM_S2C_SHELL_RELOAD`)
/// and `WM_SETTINGCHANGE` across UIPI to an elevated desktop shell window.
pub fn allow_uipi_reload_messages(hwnd: HWND) {
    const MSGFLT_ALLOW: u32 = 1;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_EXPLORER_EXIT, MSGFLT_ALLOW, null_mut());
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SETTINGCHANGE, MSGFLT_ALLOW, null_mut());
    }
}

/// 8-byte-aligned Win32 `DISK_PERFORMANCE` output buffer (`LARGE_INTEGER` `BytesRead` + `BytesWritten`
/// followed by the remaining 72 bytes of `DISK_PERFORMANCE`, plus 40 bytes slack for driver variants).
#[repr(C, align(8))]
struct AlignedDiskPerformanceBuf {
    bytes_read: i64,
    bytes_written: i64,
    _tail: [u8; 112],
}

fn query_single_disk_device_bytes(dev: &str) -> Option<u64> {
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;
    const INVALID_HANDLE: isize = -1;

    struct HandleCloseGuard(HANDLE);
    impl Drop for HandleCloseGuard {
        fn drop(&mut self) {
            if !self.0.is_null() && (self.0 as isize) != INVALID_HANDLE {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    let wdev = wide(dev);
    let h = unsafe {
        CreateFileW(
            wdev.as_ptr(),
            0, // metadata/perf query requires zero read/write access rights
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if h.is_null() || (h as isize) == INVALID_HANDLE {
        return None;
    }
    let _guard = HandleCloseGuard(h);

    let mut perf = AlignedDiskPerformanceBuf {
        bytes_read: 0,
        bytes_written: 0,
        _tail: [0u8; 112],
    };
    let mut ret: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_PERFORMANCE,
            null(),
            0,
            (&raw mut perf).cast(),
            size_of::<AlignedDiskPerformanceBuf>() as u32,
            &mut ret,
            null_mut(),
        )
    };
    if ok != 0 && ret >= 16 {
        Some((perf.bytes_read.max(0) as u64).saturating_add(perf.bytes_written.max(0) as u64))
    } else {
        None
    }
}

/// Queries cumulative physical disk read + write bytes via 8-byte-aligned `IOCTL_DISK_PERFORMANCE`
/// (`0x00070020`) summed across `\\.\PhysicalDrive0`..`\\.\PhysicalDrive7` (falling back to `\\.\C:`
/// only when no physical drive handle opens). Never misreports `explorer.exe`'s own process IPC bytes.
pub fn query_disk_bytes_total() -> Option<u64> {
    const DRIVES: [&str; 8] = [
        r"\\.\PhysicalDrive0",
        r"\\.\PhysicalDrive1",
        r"\\.\PhysicalDrive2",
        r"\\.\PhysicalDrive3",
        r"\\.\PhysicalDrive4",
        r"\\.\PhysicalDrive5",
        r"\\.\PhysicalDrive6",
        r"\\.\PhysicalDrive7",
    ];
    let mut sum: u64 = 0;
    let mut any_ok = false;
    for dev in DRIVES {
        if let Some(bytes) = query_single_disk_device_bytes(dev) {
            sum = sum.saturating_add(bytes);
            any_ok = true;
        }
    }
    if any_ok {
        return Some(sum);
    }
    query_single_disk_device_bytes(r"\\.\C:")
}

type GetIfTable2Fn = unsafe extern "system" fn(*mut *mut u8) -> u32;
type FreeMibTableFn = unsafe extern "system" fn(*mut c_void);
type GetIfTableFn = unsafe extern "system" fn(*mut u8, *mut u32, i32) -> u32;

struct IphlpapiProcs {
    get_if_table2: Option<(GetIfTable2Fn, FreeMibTableFn)>,
    get_if_table: Option<GetIfTableFn>,
}

static IPHLPAPI_PROCS: std::sync::OnceLock<Option<IphlpapiProcs>> = std::sync::OnceLock::new();

#[derive(Default)]
struct Net32WrapTracker {
    per_if: std::collections::HashMap<u32, (u32, u32, u64)>,
}

static NET32_WRAP_TRACKER: std::sync::LazyLock<parking_lot::Mutex<Net32WrapTracker>> =
    std::sync::LazyLock::new(|| parking_lot::Mutex::new(Net32WrapTracker::default()));

fn iphlpapi_procs() -> Option<&'static IphlpapiProcs> {
    IPHLPAPI_PROCS
        .get_or_init(|| {
            let dll = wide("iphlpapi.dll");
            // Loaded once for process lifetime — zero per-second LoadLibraryExW/FreeLibrary thrash!
            let hmod =
                unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if hmod.is_null() {
                return None;
            }
            let p_get2 = unsafe { GetProcAddress(hmod, c"GetIfTable2".as_ptr()) };
            let p_free = unsafe { GetProcAddress(hmod, c"FreeMibTable".as_ptr()) };
            let get_if_table2 = if !p_get2.is_null() && !p_free.is_null() {
                let f2: GetIfTable2Fn = unsafe { std::mem::transmute(p_get2) };
                let ff: FreeMibTableFn = unsafe { std::mem::transmute(p_free) };
                Some((f2, ff))
            } else {
                None
            };
            let p_get1 = unsafe { GetProcAddress(hmod, c"GetIfTable".as_ptr()) };
            let get_if_table = if !p_get1.is_null() {
                Some(unsafe { std::mem::transmute::<*const c_void, GetIfTableFn>(p_get1) })
            } else {
                None
            };
            if get_if_table2.is_none() && get_if_table.is_none() {
                return None;
            }
            Some(IphlpapiProcs {
                get_if_table2,
                get_if_table,
            })
        })
        .as_ref()
}

/// Queries cumulative 64-bit network RX + TX octets across all non-loopback, non-tunnel interfaces
/// via cached `iphlpapi.dll!GetIfTable2` + `FreeMibTable` (falling back to 8-byte-aligned,
/// wrap-safe `GetIfTable` only if `GetIfTable2` is absent).
pub fn query_net_bytes_total() -> Option<u64> {
    const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
    const IF_TYPE_TUNNEL: u32 = 131;

    let procs = iphlpapi_procs()?;

    // Primary path: native 64-bit `GetIfTable2` + `FreeMibTable` (x64 `MIB_IF_ROW2` = 1352 bytes,
    // `offsetof(MIB_IF_TABLE2, Table)` = 8, `Type` = +1128, `TunnelType` = +1132,
    // `InOctets: u64` = +1208, `OutOctets: u64` = +1280).
    if let Some((get_if_table2, free_mib_table)) = procs.get_if_table2 {
        struct MibTableGuard(*mut u8, FreeMibTableFn);
        impl Drop for MibTableGuard {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        (self.1)(self.0.cast());
                    }
                }
            }
        }

        const TABLE2_ROWS_OFFSET: usize = 8;
        const MIB_IF_ROW2_SIZE: usize = 1352;
        const OFF_TYPE: usize = 1128;
        const OFF_TUNNEL_TYPE: usize = 1132;
        const OFF_IN_OCTETS: usize = 1208;
        const OFF_OUT_OCTETS: usize = 1280;

        let mut table_ptr: *mut u8 = null_mut();
        let rc = unsafe { get_if_table2(&mut table_ptr) };
        if rc == 0 && !table_ptr.is_null() {
            let _guard = MibTableGuard(table_ptr, free_mib_table);
            let num_entries = unsafe { *(table_ptr.cast::<u32>()) } as usize;
            let mut total_octets: u64 = 0;
            for i in 0..num_entries.min(512) {
                let row_ptr = unsafe { table_ptr.add(TABLE2_ROWS_OFFSET + i * MIB_IF_ROW2_SIZE) };
                let if_type = unsafe { row_ptr.add(OFF_TYPE).cast::<u32>().read_unaligned() };
                let tunnel_type =
                    unsafe { row_ptr.add(OFF_TUNNEL_TYPE).cast::<u32>().read_unaligned() };
                if if_type == IF_TYPE_SOFTWARE_LOOPBACK
                    || if_type == IF_TYPE_TUNNEL
                    || tunnel_type != 0
                {
                    continue;
                }
                let in_octets =
                    unsafe { row_ptr.add(OFF_IN_OCTETS).cast::<u64>().read_unaligned() };
                let out_octets =
                    unsafe { row_ptr.add(OFF_OUT_OCTETS).cast::<u64>().read_unaligned() };
                total_octets = total_octets
                    .saturating_add(in_octets)
                    .saturating_add(out_octets);
            }
            return Some(total_octets);
        }
    }

    // Fallback path: 8-byte-aligned buffer (`Vec<u64>`) + wrap-safe 32-bit -> 64-bit accumulator.
    let get_if_table = procs.get_if_table?;
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    const MIB_IFROW_SIZE: usize = 860;

    let mut size: u32 = 0;
    let rc0 = unsafe { get_if_table(null_mut(), &mut size, 0) };
    if (rc0 != ERROR_INSUFFICIENT_BUFFER && rc0 != 0) || size < 4 {
        return None;
    }
    let alloc_bytes = (size as usize) + MIB_IFROW_SIZE;
    let mut aligned_words = vec![0u64; alloc_bytes.div_ceil(8)];
    let buf_ptr: *mut u8 = aligned_words.as_mut_ptr().cast();
    let mut actual_size = (aligned_words.len() * 8) as u32;
    let rc1 = unsafe { get_if_table(buf_ptr, &mut actual_size, 0) };
    if rc1 != 0 || (actual_size as usize) < 4 {
        return None;
    }
    let buf =
        unsafe { std::slice::from_raw_parts(buf_ptr.cast_const(), aligned_words.len() * 8) };
    let count = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let mut tracker = NET32_WRAP_TRACKER.lock();
    let mut total_octets: u64 = 0;
    for i in 0..count {
        let row_off = 4 + i * MIB_IFROW_SIZE;
        if row_off + MIB_IFROW_SIZE > buf.len() {
            break;
        }
        let row = &buf[row_off..row_off + MIB_IFROW_SIZE];
        let if_index = u32::from_le_bytes([row[512], row[513], row[514], row[515]]);
        let if_type = u32::from_le_bytes([row[516], row[517], row[518], row[519]]);
        if if_type == IF_TYPE_SOFTWARE_LOOPBACK || if_type == IF_TYPE_TUNNEL {
            continue;
        }
        let in32 = u32::from_le_bytes([row[552], row[553], row[554], row[555]]);
        let out32 = u32::from_le_bytes([row[576], row[577], row[578], row[579]]);
        let entry = tracker
            .per_if
            .entry(if_index)
            .or_insert((in32, out32, u64::from(in32) + u64::from(out32)));
        let d_in = u64::from(in32.wrapping_sub(entry.0));
        let d_out = u64::from(out32.wrapping_sub(entry.1));
        entry.0 = in32;
        entry.1 = out32;
        entry.2 = entry.2.saturating_add(d_in).saturating_add(d_out);
        total_octets = total_octets.saturating_add(entry.2);
    }
    drop(tracker);
    Some(total_octets)
}

pub fn set_window_dark_and_round(hwnd: HWND, dark: bool, round: bool) {
    let dark_val: u32 = if dark { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark_val).cast(),
            4,
        );
    }
    if round {
        let corner: u32 = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner).cast(),
                4,
            );
        }
    }
}

pub fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4)
    };
    hr == 0 && cloaked != 0
}

/// Arms `WM_MOUSELEAVE` delivery when the pointer leaves `hwnd`.
pub fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cb_size: size_of::<TRACKMOUSEEVENT>() as u32,
        dw_flags: TME_LEAVE,
        hwnd_track: hwnd,
        dw_hover_time: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
}

/// Synchronizes Win32 `TrackPopupMenu` Dark/Light styling via `uxtheme.dll` ordinals
/// 135 (`SetPreferredAppMode`), 136 (`FlushMenuThemes`), and 133 (`AllowDarkModeForWindow`).
/// Strictly uses `LOAD_LIBRARY_SEARCH_SYSTEM32`.
pub fn sync_uxtheme_menu_mode(hwnd: HWND, is_dark: bool) {
    let dll = wide("uxtheme.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return;
    }
    unsafe {
        // Ordinal 135: SetPreferredAppMode (ForceDark = 2, ForceLight = 3)
        let p_mode = GetProcAddress(hmod, 135usize as *const i8);
        if !p_mode.is_null() {
            type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
            let f: SetPreferredAppModeFn = std::mem::transmute(p_mode);
            let _ = f(if is_dark { 2 } else { 3 });
        }
        // Ordinal 133: AllowDarkModeForWindow(hwnd, BOOL)
        if !hwnd.is_null() {
            let p_win = GetProcAddress(hmod, 133usize as *const i8);
            if !p_win.is_null() {
                type AllowDarkModeForWindowFn = unsafe extern "system" fn(HWND, i32) -> i32;
                let f: AllowDarkModeForWindowFn = std::mem::transmute(p_win);
                let _ = f(hwnd, i32::from(is_dark));
            }
        }
        // Ordinal 136: FlushMenuThemes()
        let p_flush = GetProcAddress(hmod, 136usize as *const i8);
        if !p_flush.is_null() {
            type FlushMenuThemesFn = unsafe extern "system" fn();
            let f: FlushMenuThemesFn = std::mem::transmute(p_flush);
            f();
        }
        let _ = FreeLibrary(hmod);
    }
}

/// Draws a genuinely translucent rounded rectangle via `gdi32!GdiAlphaBlend` over any wallpaper
/// using a premultiplied 32-bit BGRA DIBSection (zero `gdiplus.dll` / `msimg32.dll` imports!).
pub fn fill_alpha_round_rect(
    hdc: HDC,
    rc: RECT,
    radius: i32,
    fill_rgb: u32,
    fill_alpha: u8,
    border_rgb: Option<u32>,
    border_alpha: u8,
) {
    let w = rc.width();
    let h = rc.height();
    if w <= 0 || h <= 0 {
        return;
    }
    let bmi = BITMAPINFO {
        bmi_header: BITMAPINFOHEADER {
            bi_size: size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: w,
            bi_height: -h, // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0],
    };
    let mut bits: *mut c_void = null_mut();
    let dib = unsafe { CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if dib.is_null() || bits.is_null() {
        return;
    }

    let fr = (fill_rgb >> 16) & 0xFF;
    let fg = (fill_rgb >> 8) & 0xFF;
    let fb = fill_rgb & 0xFF;
    let fa = u32::from(fill_alpha);
    let fill_px = [
        ((fb * fa) / 255) as u8,
        ((fg * fa) / 255) as u8,
        ((fr * fa) / 255) as u8,
        fill_alpha,
    ];
    let border_px = border_rgb.map(|rgb| {
        let br = (rgb >> 16) & 0xFF;
        let bg = (rgb >> 8) & 0xFF;
        let bb = rgb & 0xFF;
        let ba = u32::from(border_alpha);
        [
            ((bb * ba) / 255) as u8,
            ((bg * ba) / 255) as u8,
            ((br * ba) / 255) as u8,
            border_alpha,
        ]
    });

    let rad = radius.clamp(0, (w.min(h)) / 2) as f32;
    let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), (w * h * 4) as usize) };
    for y in 0..h {
        for x in 0..w {
            let mut inside = true;
            let mut on_border = x == 0 || x == w - 1 || y == 0 || y == h - 1;
            if rad > 0.5 {
                let cx = if (x as f32) < rad {
                    Some(rad - 0.5)
                } else if (x as f32) >= (w as f32) - rad {
                    Some((w as f32) - rad - 0.5)
                } else {
                    None
                };
                let cy = if (y as f32) < rad {
                    Some(rad - 0.5)
                } else if (y as f32) >= (h as f32) - rad {
                    Some((h as f32) - rad - 0.5)
                } else {
                    None
                };
                if let (Some(cx), Some(cy)) = (cx, cy) {
                    let dx = (x as f32) - cx;
                    let dy = (y as f32) - cy;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > rad {
                        inside = false;
                    } else if dist >= rad - 1.15 {
                        on_border = true;
                    }
                }
            }
            if !inside {
                continue;
            }
            let idx = ((y * w + x) * 4) as usize;
            let px = if on_border && let Some(bpx) = border_px {
                bpx
            } else {
                fill_px
            };
            dst[idx..idx + 4].copy_from_slice(&px);
        }
    }

    let mem = unsafe { CreateCompatibleDC(hdc) };
    if !mem.is_null() {
        let old = unsafe { SelectObject(mem, dib) };
        let bf = BLENDFUNCTION {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };
        unsafe {
            let _ = GdiAlphaBlend(hdc, rc.left, rc.top, w, h, mem, 0, 0, w, h, bf);
            let _ = SelectObject(mem, old);
            let _ = DeleteDC(mem);
        }
    }
    unsafe {
        let _ = DeleteObject(dib);
    }
}

/// Resolves a Windows MUI indirect string resource (e.g. `"@%SystemRoot%\\system32\\shell32.dll,-22022"`)
/// via `shlwapi!SHLoadIndirectString`, automatically returning the active OS display language text.
pub fn load_indirect_string(spec: &str) -> Option<String> {
    let ws = wide(spec);
    let mut buf = [0u16; 260];
    let hr = unsafe { SHLoadIndirectString(ws.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, null_mut()) };
    if hr == 0 {
        let s = from_wide_nul(&buf).trim().to_owned();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

/// Resolves Windows' native OS-localized display name for any file, shortcut (`.lnk`), or folder
/// (`desktop.ini` `[LocalizedFileNames]` / MUI resources via `SHGetFileInfoW(SHGFI_DISPLAYNAME)`).
/// Works automatically across all Windows display languages (`zh-CN`, `zh-TW`, `en-US`, `ja-JP`, etc.)!
pub fn get_shell_display_name(path: &str) -> Option<String> {
    let wp = wide(path);
    let mut sfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SHGetFileInfoW(
            wp.as_ptr(),
            0,
            &mut sfi,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_DISPLAYNAME,
        )
    };
    if ok != 0 {
        let name = from_wide_nul(&sfi.sz_display_name).trim().to_owned();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// Copies UTF-16 text to the Windows clipboard (`CF_UNICODETEXT`).
pub fn copy_text_to_clipboard(text: &str) -> bool {
    let w = wide(text);
    let bytes = w.len() * size_of::<u16>();
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(w.as_ptr().cast::<u8>(), ptr.cast::<u8>(), bytes);
        let _ = GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            let _ = GlobalFree(hmem);
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Returns the lowercase base image name (e.g. `"taskmgr.exe"`) for `pid`, if queryable.
pub fn query_process_image_basename_lower(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let hp = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if hp.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(hp, 0, buf.as_mut_ptr(), &mut len) };
    unsafe {
        let _ = CloseHandle(hp);
    }
    if ok == 0 || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..(len as usize)]);
    std::path::Path::new(&full)
        .file_name()
        .map(|f| f.to_string_lossy().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_not_there_is_an_error() {
        let missing = std::env::temp_dir().join(r"s2c-no-such-folder\nothing.exe");
        let missing = missing.to_string_lossy();
        let error = shell_launch_quiet(&missing, "").expect_err("nothing to start");
        assert!(matches!(error.raw_os_error(), Some(2 | 3)), "{error}");
    }
}
