//! Pure-Win32 Safe-Mode & Zero-GPU `"此电脑 / 文件浏览器"` Fallback (`s2c_shell::fallback_explorer`).
//!
//! Zero DirectX, zero DirectComposition, zero DirectWrite, zero GDI+, zero GPUI dependency:
//! - Styled 1:1 with `s2c_ipc_contract::ThemeTokens` (`DARK_ARGUS` / `LIGHT_ARGUS`).
//! - Double-buffered pure-Win32 GDI rendering (`WM_ERASEBKGND` = 1, flicker-free `BitBlt`).
//! - `"此电脑"` drive cards with capacity progress bars, volume labels, filesystem badges, and
//!   hardware-error-safe status for empty optical / SD card readers (`ERROR_NOT_READY`),
//!   RAW / Linux partitions (`ERROR_UNRECOGNIZED_VOLUME`), and locked BitLocker volumes (`FVE_E_LOCKED_VOLUME`).
//! - Directory browser (folders first, human-readable sizes, local modified timestamps, cached icons).
//! - Back / Up / Refresh / live Address Bar (`Enter` to navigate, `Ctrl+L` / `Alt+D` to focus).
//! - Double-click & `Enter` to traverse folders or open files (`s2c_shell::launch`).
//! - Right-click classic context menu (Open, Open CMD here, Copy path, New Folder, Properties).

#![allow(non_snake_case, non_camel_case_types)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use s2c_ipc_contract::ThemeTokens;

use crate::instance::{Page, Request};

use super::ffi::{
    AppendMenuW, BeginPaint, BitBlt, BringWindowToTop, CS_DBLCLKS, CSIDL_DRIVES, ClientToScreen,
    CreateCompatibleBitmap, CreateCompatibleDC, CreatePopupMenu, CreateSolidBrush, CreateWindowExW,
    DI_NORMAL, DT_CENTER, DT_LEFT, DT_RIGHT, DefWindowProcW, DeleteDC, DeleteObject, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, DrawIconEx, EndPaint, FILETIME, FW_BOLD,
    FW_NORMAL, FW_SEMIBOLD, GetClientRect, GetLastError, GetMessageW, GetModuleHandleW,
    GetSystemMetrics, GetWindowTextW, HBRUSH, HDC, HFONT, HICON, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, HWND, ICON_BIG, ICON_SMALL, InvalidateRect, IsIconic, IsWindow, LPARAM,
    LRESULT, LoadCursorW, MF_SEPARATOR, MF_STRING, MSG, PAINTSTRUCT, POINT, PostMessageW,
    PostQuitMessage, RECT, RegisterClassExW, SM_CLEANBOOT, SPI_GETWORKAREA, SRCCOPY, SW_RESTORE,
    SW_SHOW, SW_SHOWNORMAL, SelectObject, SendMessageW, SetBkMode, SetForegroundWindow,
    SetTextColor, ShowWindow, SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TRANSPARENT,
    TrackPopupMenu, TranslateMessage, UpdateWindow, VK_BACK, VK_DOWN, VK_ESCAPE, VK_F5, VK_LEFT,
    VK_RETURN, VK_UP, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SYSKEYDOWN, WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_VISIBLE, copy_text_to_clipboard, current_username,
    draw_text_line, expand_env_strings, fill_round_rect, fill_solid, from_wide_nul, get_csidl_icon,
    get_path_icon, is_light_apps_theme, make_font, reg_read_dword, set_window_dark_and_round,
    shell_launch_verb, sync_uxtheme_menu_mode, track_mouse_leave, wide,
};
use super::{
    VirtualRoute, fm_recovery::Scroll, fm_scroll, fm_view, l10n, launch, resolve_virtual_target,
};

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
const WS_CHILD: u32 = 0x4000_0000;
const ES_AUTOHSCROLL: u32 = 0x0080;

const WM_SIZE: u32 = 0x0005;
const WM_SETFONT: u32 = 0x0030;
const WM_SETICON: u32 = 0x0080;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const EM_SETSEL: u32 = 0x00B1;
const GWLP_WNDPROC: i32 = -4;

const VK_F6: usize = 0x75;
const VK_PRIOR: usize = 0x21; // PageUp
const VK_NEXT: usize = 0x22;  // PageDown
const VK_END: usize = 0x23;
const VK_HOME: usize = 0x24;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;


/// Win32 storage error codes that represent unready / RAW / BitLocker volumes rather than bugs.
pub const ERROR_NOT_READY_CODE: u32 = 21;
pub const ERROR_UNRECOGNIZED_VOLUME_CODE: u32 = 1005;
pub const ERROR_NO_MEDIA_IN_DRIVE_CODE: u32 = 1112;
pub const ERROR_DEVICE_NOT_CONNECTED_CODE: u32 = 1167;
pub const ERROR_FILE_CORRUPT_CODE: u32 = 1392;
pub const ERROR_DISK_CORRUPT_CODE: u32 = 1393;
pub const FVE_E_LOCKED_VOLUME_CODE: u32 = 0x8031_0000;

const WM_APP_FB_NAV_THIS_PC: u32 = WM_APP + 0x310;
const WM_APP_FB_NAV_PATH: u32 = WM_APP + 0x311;
const WM_APP_FB_EDIT_SUBMIT: u32 = WM_APP + 0x312;
const WM_APP_FB_EDIT_CANCEL: u32 = WM_APP + 0x313;

const TOOLBAR_DIP: i32 = 50;
const SIDEBAR_DIP: i32 = 192;
const STATUS_DIP: i32 = 28;
const COL_HDR_DIP: i32 = 30;
const ROW_DIP: i32 = 32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
    fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        dir: *const u16,
        free_avail: *mut u64,
        total: *mut u64,
        total_free: *mut u64,
    ) -> i32;
    fn GetVolumeInformationW(
        root: *const u16,
        vol_name: *mut u16,
        vol_name_sz: u32,
        serial: *mut u32,
        max_comp: *mut u32,
        flags: *mut u32,
        fs_name: *mut u16,
        fs_name_sz: u32,
    ) -> i32;
    fn FileTimeToLocalFileTime(ft: *const FILETIME, local_ft: *mut FILETIME) -> i32;
    fn FileTimeToSystemTime(ft: *const FILETIME, st: *mut super::ffi::SYSTEMTIME) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowTextW(hwnd: HWND, text: *const u16) -> i32;
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn GetFocus() -> HWND;
    fn GetKeyState(vk: i32) -> i16;
    fn SetWindowLongPtrW(hwnd: HWND, idx: i32, new_long: isize) -> isize;
    fn CallWindowProcW(
        prev: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> LRESULT;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetBkColor(hdc: HDC, color: u32) -> u32;
}

static ACTIVE_FALLBACK_HWND: AtomicIsize = AtomicIsize::new(0);
static PENDING_NAV: Mutex<Option<(PathBuf, Option<PathBuf>)>> = Mutex::new(None);

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveHealth {
    Ready { free_bytes: u64, total_bytes: u64 },
    NoMedia,
    RawVolume,
    BitLockerLocked,
    /// It has a file system, which is damaged.
    Unreadable,
}

/// Classifies a Win32 / HRESULT error returned by `GetVolumeInformationW` or `GetDiskFreeSpaceExW`
/// into a clean, non-crashing [`DriveHealth`] state.
pub const fn classify_volume_error(code: u32) -> DriveHealth {
    let low16 = if (code & 0xFFFF_0000) == 0x8007_0000 {
        code & 0xFFFF
    } else {
        code
    };
    match low16 {
        FVE_E_LOCKED_VOLUME_CODE => DriveHealth::BitLockerLocked,
        ERROR_UNRECOGNIZED_VOLUME_CODE => DriveHealth::RawVolume,
        // Its files may still be saved, so nobody may be told that it isn't formatted.
        ERROR_FILE_CORRUPT_CODE | ERROR_DISK_CORRUPT_CODE => DriveHealth::Unreadable,
        _ => DriveHealth::NoMedia,
    }
}

/// Formats byte counts cleanly (`B`, `KB`, `MB`, `GB`, `TB`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else if b < TB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

#[derive(Clone)]
struct DriveTile {
    letter: char,
    root: PathBuf,
    display_title: String,
    fs_badge: String,
    drive_type: u32,
    health: DriveHealth,
    icon: HICON,
}

impl Drop for DriveTile {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirRow {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_text: String,
    pub type_text: String,
    pub icon_key: String,
}

#[derive(Clone, PartialEq, Eq)]
enum ViewMode {
    ThisPc,
    RecycleBin,
    Folder(PathBuf),
}

#[derive(Clone)]
struct SidebarItem {
    badge: String,
    label: String,
    target: SidebarTarget,
}

#[derive(Clone)]
enum SidebarTarget {
    ThisPc,
    Folder(PathBuf),
    RecycleBin,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitZone {
    BtnBack,
    BtnUp,
    BtnRefresh,
    BtnGo,
    Sidebar(usize),
    Drive(usize),
    Row(usize),
}

struct BrowserState {
    hwnd: HWND,
    edit_hwnd: HWND,
    orig_edit_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    edit_bg_brush: HBRUSH,
    font_ui: HFONT,
    font_bold: HFONT,
    font_title: HFONT,
    font_small: HFONT,
    dpi: i32,
    tokens: ThemeTokens,
    is_dark: bool,
    mode: ViewMode,
    history: Vec<ViewMode>,
    sidebar: Vec<SidebarItem>,
    drives: Vec<DriveTile>,
    rows: Vec<DirRow>,
    bin: recycled_view::List,
    selected: Option<usize>,
    hover: Option<HitZone>,
    scroll_px: i32,
    bar: Option<Scroll>,
    hit_rects: Vec<(RECT, HitZone)>,
    retry_button: Option<RECT>,
    status_note: Option<String>,
    icon_cache: HashMap<String, HICON>,
    folder_icon: HICON,
    file_icon: HICON,
}

impl Drop for BrowserState {
    fn drop(&mut self) {
        self.forget_icons();
        for ico in [self.folder_icon, self.file_icon] {
            if !ico.is_null() {
                unsafe {
                    let _ = DestroyIcon(ico);
                }
            }
        }
        for obj in [
            self.edit_bg_brush,
            self.font_ui,
            self.font_bold,
            self.font_title,
            self.font_small,
        ] {
            if !obj.is_null() {
                unsafe {
                    let _ = DeleteObject(obj);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct EditMeta {
    main_hwnd: HWND,
    edit_hwnd: HWND,
    orig_edit_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    edit_bg_brush: HBRUSH,
    ink_colorref: u32,
    card_colorref: u32,
}

impl EditMeta {
    const fn empty() -> Self {
        Self {
            main_hwnd: null_mut(),
            edit_hwnd: null_mut(),
            orig_edit_proc: None,
            edit_bg_brush: null_mut(),
            ink_colorref: 0,
            card_colorref: 0,
        }
    }
}

thread_local! {
    static BROWSER: RefCell<Option<BrowserState>> = const { RefCell::new(None) };
    /// Lock-free `Cell` mirror of the address-edit HWND/proc/colors so synchronous Win32 re-entrant
    /// messages (`SetWindowTextW` -> `WM_SETTEXT`, `WM_CTLCOLOREDIT`, `SetFocus` -> `WM_KILLFOCUS`)
    /// NEVER borrow `BROWSER` while a navigation or input handler holds `&mut BrowserState`.
    static EDIT_META: std::cell::Cell<EditMeta> = const { std::cell::Cell::new(EditMeta::empty()) };
}

fn ensure_thread_error_mode() {
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
}

fn active_no_drives_mask() -> u32 {
    const POL: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    reg_read_dword(HKEY_LOCAL_MACHINE, POL, "NoDrives")
        .or_else(|| reg_read_dword(HKEY_CURRENT_USER, POL, "NoDrives"))
        .unwrap_or(0)
}

fn default_drive_type_label(drive_type: u32) -> &'static str {
    match drive_type {
        DRIVE_REMOVABLE => l10n::tr("fb.removable_disk"),
        DRIVE_REMOTE => l10n::tr("fb.network_drive"),
        DRIVE_CDROM => l10n::tr("fb.optical_drive"),
        DRIVE_RAMDISK => l10n::tr("fb.ram_disk"),
        _ => l10n::tr("fb.local_disk"),
    }
}

/// Probes a single drive's volume label, filesystem, and capacity with a bounded timeout on
/// optical/removable media so slow/unready hardware NEVER stalls the UI thread.
fn probe_single_drive(letter: char, drive_type: u32) -> (String, String, DriveHealth) {
    let root_str = format!("{letter}:\\");
    let query = move || -> (String, String, DriveHealth) {
        ensure_thread_error_mode();
        let rw = wide(&root_str);
        if drive_type == DRIVE_REMOTE {
            let mut free = 0u64;
            let mut total = 0u64;
            let ok = unsafe { GetDiskFreeSpaceExW(rw.as_ptr(), &mut free, &mut total, null_mut()) };
            let health = if ok != 0 && total > 0 {
                DriveHealth::Ready {
                    free_bytes: free,
                    total_bytes: total,
                }
            } else {
                DriveHealth::Ready {
                    free_bytes: 0,
                    total_bytes: 0,
                }
            };
            return (String::new(), "SMB".into(), health);
        }

        let mut vname = [0u16; 261];
        let mut fsname = [0u16; 64];
        let vol_ok = unsafe {
            GetVolumeInformationW(
                rw.as_ptr(),
                vname.as_mut_ptr(),
                vname.len() as u32,
                null_mut(),
                null_mut(),
                null_mut(),
                fsname.as_mut_ptr(),
                fsname.len() as u32,
            )
        };
        if vol_ok == 0 {
            let err = unsafe { GetLastError() };
            let health = classify_volume_error(err);
            let badge = match health {
                DriveHealth::BitLockerLocked => "BitLocker".to_owned(),
                DriveHealth::RawVolume => "RAW".to_owned(),
                _ => String::new(),
            };
            return (String::new(), badge, health);
        }

        let label = from_wide_nul(&vname).trim().to_owned();
        let fs = from_wide_nul(&fsname).trim().to_owned();
        let mut free = 0u64;
        let mut total = 0u64;
        let space_ok =
            unsafe { GetDiskFreeSpaceExW(rw.as_ptr(), &mut free, &mut total, null_mut()) };
        let health = if space_ok != 0 && total > 0 {
            DriveHealth::Ready {
                free_bytes: free,
                total_bytes: total,
            }
        } else {
            let err = unsafe { GetLastError() };
            if err == 0 {
                DriveHealth::Ready {
                    free_bytes: 0,
                    total_bytes: 0,
                }
            } else {
                classify_volume_error(err)
            }
        };
        (label, fs, health)
    };

    if matches!(drive_type, DRIVE_CDROM | DRIVE_REMOVABLE | DRIVE_REMOTE) {
        let (tx, rx) = flume::bounded(1);
        let _ = std::thread::Builder::new()
            .name("s2c-fb-drive".into())
            .spawn(move || {
                let _ = tx.send(query());
            });
        rx.recv_timeout(Duration::from_millis(650))
            .unwrap_or((String::new(), String::new(), DriveHealth::NoMedia))
    } else {
        query()
    }
}

fn enumerate_drives() -> Vec<DriveTile> {
    ensure_thread_error_mode();
    let mask = unsafe { GetLogicalDrives() } & !active_no_drives_mask();
    let mut out = Vec::new();
    for bit in 0..26u8 {
        if (mask & (1 << bit)) == 0 {
            continue;
        }
        let letter = char::from(b'A' + bit);
        let root_s = format!("{letter}:\\");
        let rw = wide(&root_s);
        let dtype = unsafe { GetDriveTypeW(rw.as_ptr()) };
        if dtype <= 1 {
            continue;
        }
        let (vol_label, fs_badge, health) = probe_single_drive(letter, dtype);
        let base_label = if vol_label.is_empty() {
            default_drive_type_label(dtype).to_owned()
        } else {
            vol_label
        };
        let display_title = format!("{base_label} ({letter}:)");
        let icon = if matches!(health, DriveHealth::Ready { .. }) && dtype == DRIVE_FIXED {
            let h = get_path_icon(&root_s, true, true);
            if h.is_null() {
                get_csidl_icon(CSIDL_DRIVES, true)
            } else {
                h
            }
        } else {
            get_csidl_icon(CSIDL_DRIVES, true)
        };
        out.push(DriveTile {
            letter,
            root: PathBuf::from(root_s),
            display_title,
            fs_badge,
            drive_type: dtype,
            health,
            icon,
        });
    }
    out
}

pub(super) fn format_win_filetime(raw_100ns: u64) -> String {
    if raw_100ns == 0 {
        return String::new();
    }
    let ft = FILETIME {
        low: (raw_100ns & 0xFFFF_FFFF) as u32,
        high: (raw_100ns >> 32) as u32,
    };
    let mut local_ft = FILETIME::default();
    let mut st = super::ffi::SYSTEMTIME::default();
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local_ft) != 0
            && FileTimeToSystemTime(&local_ft, &mut st) != 0
            && st.w_year >= 1980
        {
            return format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                st.w_year, st.w_month, st.w_day, st.w_hour, st.w_minute
            );
        }
    }
    String::new()
}

/// Lists directory entries with folders first, then files, sorted case-insensitively.
pub fn list_directory_rows(dir: &Path) -> Result<Vec<DirRow>, String> {
    ensure_thread_error_mode();
    let long_dir = PathBuf::from(super::security_cli::ntfs_acl::to_win32_long_path(dir));
    let rd = std::fs::read_dir(&long_dir)
        .or_else(|_| std::fs::read_dir(dir))
        .map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    let folder_type = l10n::tr("fb.type_folder");
    let file_suffix = l10n::tr("fb.type_file");
    let view = super::folder_options::View::current();
    for entry in rd.flatten() {
        let os_name = entry.file_name();
        let name = os_name.to_string_lossy().into_owned();
        let path = dir.join(&os_name);
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !view.visible(meta.file_attributes()) || super::product_entries::omit(&path) {
            continue;
        }
        let is_dir = meta.is_dir();
        let name = view.label(&path, is_dir, name);
        let size_bytes = if is_dir { 0 } else { meta.len() };
        let modified_text = format_win_filetime(meta.last_write_time());
        let (type_text, icon_key) = if is_dir {
            (folder_type.to_owned(), ":dir".to_owned())
        } else if let Some(ext) = path
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
        {
            let upper = ext.to_ascii_uppercase();
            let lower = ext.to_ascii_lowercase();
            let key = if matches!(lower.as_str(), "exe" | "lnk" | "ico" | "scr" | "cpl") {
                path.to_string_lossy().into_owned()
            } else {
                format!(".{lower}")
            };
            (format!("{upper} {file_suffix}"), key)
        } else {
            (file_suffix.to_owned(), ":file".to_owned())
        };
        rows.push(DirRow {
            name,
            path,
            is_dir,
            size_bytes,
            modified_text,
            type_text,
            icon_key,
        });
    }
    sort_dir_rows(&mut rows);
    Ok(rows)
}

pub fn sort_dir_rows(rows: &mut [DirRow]) {
    rows.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn build_sidebar_items(drives: &[DriveTile]) -> Vec<SidebarItem> {
    let uprof = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Administrator".into());
    let uname = current_username();
    let mut items = vec![
        SidebarItem {
            badge: "PC".into(),
            label: l10n::tr("place.this_pc").into(),
            target: SidebarTarget::ThisPc,
        },
        SidebarItem {
            badge: "ME".into(),
            label: uname,
            target: SidebarTarget::Folder(PathBuf::from(&uprof)),
        },
        SidebarItem {
            badge: "DK".into(),
            label: l10n::tr("fb.desktop").into(),
            target: SidebarTarget::Folder(PathBuf::from(format!(r"{uprof}\Desktop"))),
        },
        SidebarItem {
            badge: "DL".into(),
            label: l10n::tr("fb.downloads").into(),
            target: SidebarTarget::Folder(PathBuf::from(format!(r"{uprof}\Downloads"))),
        },
        SidebarItem {
            badge: "DC".into(),
            label: l10n::tr("fb.documents").into(),
            target: SidebarTarget::Folder(PathBuf::from(format!(r"{uprof}\Documents"))),
        },
        SidebarItem {
            badge: "PT".into(),
            label: l10n::tr("fb.pictures").into(),
            target: SidebarTarget::Folder(PathBuf::from(format!(r"{uprof}\Pictures"))),
        },
        SidebarItem {
            badge: "RB".into(),
            label: l10n::tr("place.recycle_bin").into(),
            target: SidebarTarget::RecycleBin,
        },
    ];
    for drv in drives {
        items.push(SidebarItem {
            badge: format!("{}:", drv.letter),
            label: drv.display_title.clone(),
            target: SidebarTarget::Folder(drv.root.clone()),
        });
    }
    items
}

fn open_cmd_at(dir: &Path) {
    let d = dir.to_string_lossy();
    shell_launch_verb("open", r"C:\Windows\System32\cmd.exe", "", Some(&d));
}

impl BrowserState {
    fn sync_theme(&mut self) {
        let is_dark = !is_light_apps_theme();
        self.is_dark = is_dark;
        self.tokens = ThemeTokens::for_mode(is_dark, false);
        if !self.edit_bg_brush.is_null() {
            unsafe {
                let _ = DeleteObject(self.edit_bg_brush);
            }
        }
        self.edit_bg_brush =
            unsafe { CreateSolidBrush(ThemeTokens::to_colorref(self.tokens.card)) };
        EDIT_META.with(|c| {
            c.set(EditMeta {
                main_hwnd: self.hwnd,
                edit_hwnd: self.edit_hwnd,
                orig_edit_proc: self.orig_edit_proc,
                edit_bg_brush: self.edit_bg_brush,
                ink_colorref: ThemeTokens::to_colorref(self.tokens.ink),
                card_colorref: ThemeTokens::to_colorref(self.tokens.card),
            });
        });
        set_window_dark_and_round(self.hwnd, is_dark, true);
        sync_uxtheme_menu_mode(self.hwnd, is_dark);
    }

    fn sync_dpi(&mut self, next_dpi: i32) {
        let resolved = next_dpi.clamp(96, 480);
        if self.dpi == resolved {
            return;
        }
        self.dpi = resolved;
        for f in [self.font_ui, self.font_bold, self.font_title, self.font_small] {
            if !f.is_null() {
                unsafe {
                    let _ = DeleteObject(f);
                }
            }
        }
        self.font_ui = make_font(s(resolved, 13), FW_NORMAL);
        self.font_bold = make_font(s(resolved, 13), FW_SEMIBOLD);
        self.font_title = make_font(s(resolved, 17), FW_BOLD);
        self.font_small = make_font(s(resolved, 12), FW_NORMAL);
        if !self.edit_hwnd.is_null() {
            unsafe {
                let _ = SendMessageW(self.edit_hwnd, WM_SETFONT, self.font_ui as WPARAM, 1);
            }
        }
        self.layout_controls();
    }

    fn update_address_and_title(&self) {
        let safe = unsafe { GetSystemMetrics(SM_CLEANBOOT) != 0 };
        let (addr, title_base) = match &self.mode {
            ViewMode::RecycleBin => {
                let name = l10n::tr("place.recycle_bin").to_owned();
                (name.clone(),name)
            }
            ViewMode::ThisPc => {
                let t = l10n::tr("place.this_pc").to_owned();
                (t.clone(), t)
            }
            ViewMode::Folder(p) => {
                let full = p.to_string_lossy().into_owned();
                let leaf = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| full.clone());
                (full, leaf)
            }
        };
        if !self.edit_hwnd.is_null() {
            let wa = wide(&addr);
            unsafe {
                let _ = SetWindowTextW(self.edit_hwnd, wa.as_ptr());
            }
        }
        let full_title = if safe {
            format!("{title_base} — {}", l10n::tr("desk.safe_mode"))
        } else {
            format!("{title_base} — {}", l10n::tr("app.file_explorer"))
        };
        let wt = wide(&full_title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, wt.as_ptr());
        }
    }

    fn layout_controls(&self) {
        if self.hwnd.is_null() || self.edit_hwnd.is_null() {
            return;
        }
        let mut crc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut crc);
        }
        let pill_rc = self.address_pill_rect(crc.right);
        let pad_x = s(self.dpi, 10);
        let go_w = s(self.dpi, 30);
        let edit_h = s(self.dpi, 20);
        let edit_x = pill_rc.left + pad_x;
        let edit_y = pill_rc.top + (pill_rc.height() - edit_h) / 2;
        let edit_w = (pill_rc.width() - pad_x - go_w - s(self.dpi, 6)).max(40);
        unsafe {
            let _ = MoveWindow(self.edit_hwnd, edit_x, edit_y, edit_w, edit_h, 1);
        }
    }

    fn address_pill_rect(&self, client_w: i32) -> RECT {
        let tb_h = s(self.dpi, TOOLBAR_DIP);
        let pill_h = s(self.dpi, 32);
        let left = s(self.dpi, 132);
        let right = (client_w - s(self.dpi, 14)).max(left + s(self.dpi, 80));
        let top = (tb_h - pill_h) / 2;
        RECT {
            left,
            top,
            right,
            bottom: top + pill_h,
        }
    }

    /// The icons are read again with their rows: a type may belong to another program by now.
    fn forget_icons(&mut self) {
        for (_, h) in self.icon_cache.drain() {
            if !h.is_null() {
                unsafe {
                    let _ = DestroyIcon(h);
                }
            }
        }
    }

    /// 刷新 and F5: everything is read again.
    fn refresh(&mut self) {
        self.forget_icons();
        self.reload_current(None);
    }

    fn reload_current(&mut self, select_item: Option<&Path>) {
        self.drives = enumerate_drives();
        self.sidebar = build_sidebar_items(&self.drives);
        self.scroll_px = 0;
        self.bar = None;
        self.selected = None;
        self.status_note = None;

        if matches!(self.mode, ViewMode::RecycleBin) {
            self.rows.clear();
            self.status_note = Some(self.bin.start(self.hwnd));
            self.update_address_and_title();
            self.invalidate();
            return;
        }
        self.bin = recycled_view::List::default();
        if let ViewMode::Folder(dir) = self.mode.clone() {
            match list_directory_rows(&dir) {
                Ok(rows) => {
                    if let Some(target) = select_item {
                        let target_name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if let Some(idx) = rows
                            .iter()
                            .position(|r| r.path == target || r.name.eq_ignore_ascii_case(&target_name))
                        {
                            self.selected = Some(idx);
                            let row_h = s(self.dpi, ROW_DIP);
                            self.scroll_px = ((idx as i32) * row_h - row_h * 2).max(0);
                        }
                    }
                    self.rows = rows;
                }
                Err(err) => {
                    self.rows.clear();
                    self.mode = ViewMode::ThisPc;
                    self.status_note = Some(format!("{}: {err}", dir.display()));
                }
            }
        } else {
            self.rows.clear();
        }
        self.update_address_and_title();
        self.invalidate();
    }

    fn navigate_to(&mut self, next: ViewMode, push_history: bool, select_item: Option<&Path>) {
        if let ViewMode::Folder(ref dir) = next {
            // Check drive readiness first if navigating to a drive root so unready optical / RAW /
            // BitLocker volumes NEVER leave This PC or show an error dialog!
            if dir.parent().is_none()
                && let Some(drv) = self.drives.iter().find(|d| d.root == *dir)
            {
                match drv.health {
                    DriveHealth::Ready { .. } => {}
                    DriveHealth::NoMedia => {
                        self.status_note =
                            Some(format!("{} — {}", drv.display_title, l10n::tr("fb.no_media")));
                        self.invalidate();
                        return;
                    }
                    DriveHealth::RawVolume => {
                        self.status_note =
                            Some(format!("{} — {}", drv.display_title, l10n::tr("fb.raw_volume")));
                        self.invalidate();
                        return;
                    }
                    DriveHealth::BitLockerLocked => {
                        self.status_note = Some(format!(
                            "{} — {}",
                            drv.display_title,
                            l10n::tr("fb.bitlocker_locked")
                        ));
                        self.invalidate();
                        return;
                    }
                    DriveHealth::Unreadable => {
                        self.status_note = Some(format!(
                            "{} — {}",
                            drv.display_title,
                            l10n::tr("fb.unreadable")
                        ));
                        self.invalidate();
                        return;
                    }
                }
            }
            let long_dir = PathBuf::from(super::security_cli::ntfs_acl::to_win32_long_path(dir));
            if let Err(err) = std::fs::read_dir(&long_dir).or_else(|_| std::fs::read_dir(dir)) {
                self.status_note = Some(format!("{}: {err}", dir.display()));
                self.invalidate();
                return;
            }
        }
        if push_history && self.mode != next {
            self.history.push(self.mode.clone());
        }
        self.mode = next;
        self.reload_current(select_item);
    }

    fn go_back(&mut self) {
        if let Some(prev) = self.history.pop() {
            self.mode = prev;
            self.reload_current(None);
        }
    }

    fn go_up(&mut self) {
        match &self.mode {
            ViewMode::ThisPc => {}
            ViewMode::RecycleBin => self.navigate_to(ViewMode::ThisPc, true, None),
            ViewMode::Folder(p) => {
                if let Some(parent) = p.parent().filter(|par| !par.as_os_str().is_empty()) {
                    let target = parent.to_path_buf();
                    self.navigate_to(ViewMode::Folder(target), true, None);
                } else {
                    self.navigate_to(ViewMode::ThisPc, true, None);
                }
            }
        }
    }

    fn submit_address_bar(&mut self) {
        if self.edit_hwnd.is_null() {
            return;
        }
        let mut buf = [0u16; 2048];
        let len = unsafe { GetWindowTextW(self.edit_hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let raw = if len > 0 {
            String::from_utf16_lossy(&buf[..(len as usize)])
        } else {
            String::new()
        };
        let trimmed = raw.trim().trim_matches('"');
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("this pc")
            || trimmed == l10n::tr("place.this_pc")
            || trimmed == "此电脑"
        {
            self.navigate_to(ViewMode::ThisPc, true, None);
            unsafe {
                let _ = SetFocus(self.hwnd);
            }
            return;
        }

        if trimmed.eq_ignore_ascii_case("shell:RecycleBinFolder")
            || trimmed == l10n::tr("place.recycle_bin")
        {
            self.navigate_to(ViewMode::RecycleBin,true,None);
            return;
        }
        let expanded = expand_env_strings(trimmed);
        let lower = expanded.to_ascii_lowercase();
        if lower.starts_with("shell:")
            || lower.starts_with("::")
            || lower.starts_with("ms-settings:")
            || lower == "control"
            || lower == "control.exe"
        {
            match resolve_virtual_target(&expanded) {
                VirtualRoute::Folder(dir) => {
                    self.navigate_to(ViewMode::Folder(dir), true, None);
                }
                route => {
                    self.update_address_and_title();
                    if route == VirtualRoute::Failed {
                        super::say_nothing_opens(&expanded);
                    }
                }
            }
            unsafe {
                let _ = SetFocus(self.hwnd);
            }
            return;
        }

        let candidate = if expanded.len() == 2 && expanded.as_bytes()[1] == b':' {
            PathBuf::from(format!("{expanded}\\"))
        } else {
            PathBuf::from(&expanded)
        };
        if candidate.is_file() {
            launch::open(candidate);
            self.update_address_and_title();
        } else {
            self.navigate_to(ViewMode::Folder(candidate), true, None);
        }
        unsafe {
            let _ = SetFocus(self.hwnd);
        }
    }

    fn activate_index(&mut self, idx: usize) {
        match &self.mode {
            ViewMode::ThisPc => {
                if let Some(drv) = self.drives.get(idx).cloned() {
                    match drv.health {
                        DriveHealth::Ready { .. } => {
                            self.navigate_to(ViewMode::Folder(drv.root.clone()), true, None);
                        }
                        DriveHealth::NoMedia => {
                            self.status_note = Some(format!(
                                "{} — {}",
                                drv.display_title,
                                l10n::tr("fb.no_media")
                            ));
                            self.invalidate();
                        }
                        DriveHealth::RawVolume => {
                            self.status_note = Some(format!(
                                "{} — {}",
                                drv.display_title,
                                l10n::tr("fb.raw_volume")
                            ));
                            self.invalidate();
                        }
                        DriveHealth::BitLockerLocked => {
                            self.status_note = Some(format!(
                                "{} — {}",
                                drv.display_title,
                                l10n::tr("fb.bitlocker_locked")
                            ));
                            self.invalidate();
                        }
                        DriveHealth::Unreadable => {
                            self.status_note = Some(format!(
                                "{} — {}",
                                drv.display_title,
                                l10n::tr("fb.unreadable")
                            ));
                            self.invalidate();
                        }
                    }
                }
            }
            ViewMode::RecycleBin => {
                // Never execute a deleted file. Double-click shows its original path.
                if let Some(item) = self.bin.item(idx) {
                    self.status_note = Some(item.from.join(item.name).display().to_string());
                    self.invalidate();
                }
            }
            ViewMode::Folder(_) => {
                if let Some(row) = self.rows.get(idx).cloned() {
                    if row.is_dir {
                        self.navigate_to(ViewMode::Folder(row.path), true, None);
                    } else {
                        launch::open(row.path);
                    }
                }
            }
        }
    }

    /// A generic document is a stock icon. Opening any folder must not
    /// resolve the Recycle Bin namespace to supply this fallback.
    fn document_icon() -> HICON {
        use windows::Win32::UI::Shell::{
            SHGetStockIconInfo, SHGSI_ICON, SHGSI_SMALLICON, SHSTOCKICONINFO, SIID_DOCNOASSOC,
        };
        let mut info = SHSTOCKICONINFO {
            cbSize: size_of::<SHSTOCKICONINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: a writable, initialized output structure. BrowserState
        // owns the returned HICON and destroys it on drop.
        if unsafe {
            SHGetStockIconInfo(SIID_DOCNOASSOC, SHGSI_ICON | SHGSI_SMALLICON, &raw mut info)
        }.is_ok() {
            info.hIcon.0
        } else {
            null_mut()
        }
    }

    fn icon_for_row(&mut self, row: &DirRow) -> HICON {
        if row.is_dir {
            return self.folder_icon;
        }
        if row.icon_key == ":file" {
            return self.file_icon;
        }
        if let Some(&cached) = self.icon_cache.get(&row.icon_key) {
            return cached;
        }
        let h = get_path_icon(&row.path.to_string_lossy(), false, false);
        let chosen = if h.is_null() { self.file_icon } else { h };
        if !h.is_null() && self.icon_cache.len() < 256 {
            self.icon_cache.insert(row.icon_key.clone(), h);
        }
        chosen
    }

    fn ensure_selection_visible(&mut self, viewport_h: i32) {
        let Some(sel) = self.selected else {
            return;
        };
        if !matches!(self.mode, ViewMode::ThisPc) {
            let row_h = s(self.dpi, ROW_DIP);
            let top = (sel as i32) * row_h;
            let bottom = top + row_h;
            if top < self.scroll_px {
                self.scroll_px = top;
            } else if bottom > self.scroll_px + viewport_h {
                self.scroll_px = (bottom - viewport_h).max(0);
            }
        }
    }

    fn invalidate(&self) {
        if !self.hwnd.is_null() {
            unsafe {
                let _ = InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }
}

fn paint_browser(hwnd: HWND) {
    let mut update_bar = None;
    BROWSER.with(|cell| {
        let Ok(mut borrow) = cell.try_borrow_mut() else {
            return;
        };
        let Some(st) = borrow.as_mut() else {
            return;
        };
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mut crc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut crc);
        }
        let w = crc.right.max(1);
        let h = crc.bottom.max(1);

        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
        unsafe {
            let _ = SetBkMode(mem_dc, TRANSPARENT);
        }

        let t = st.tokens;
        let c_ground = ThemeTokens::to_colorref(t.ground);
        let c_paper = ThemeTokens::to_colorref(t.paper);
        let c_card = ThemeTokens::to_colorref(t.card);
        let c_wash = ThemeTokens::to_colorref(t.wash);
        let c_wash_strong = ThemeTokens::to_colorref(t.wash_strong);
        let c_line = ThemeTokens::to_colorref(t.line);
        let c_line_strong = ThemeTokens::to_colorref(t.line_strong);
        let c_ink = ThemeTokens::to_colorref(t.ink);
        let c_ink2 = ThemeTokens::to_colorref(t.ink2);
        let c_ink3 = ThemeTokens::to_colorref(t.ink3);
        let c_accent = ThemeTokens::to_colorref(t.accent);
        let c_danger = ThemeTokens::to_colorref(t.danger);

        fill_solid(mem_dc, crc, c_ground);
        st.hit_rects.clear();

        let tb_h = s(st.dpi, TOOLBAR_DIP);
        let sb_w = s(st.dpi, SIDEBAR_DIP);
        let st_h = s(st.dpi, STATUS_DIP);
        let rad = s(st.dpi, 6);

        // 1. Top Toolbar
        fill_solid(
            mem_dc,
            RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: tb_h,
            },
            c_paper,
        );
        fill_solid(
            mem_dc,
            RECT {
                left: 0,
                top: tb_h - 1,
                right: w,
                bottom: tb_h,
            },
            c_line,
        );

        let btn_sz = s(st.dpi, 32);
        let btn_y = (tb_h - btn_sz) / 2;
        let can_back = !st.history.is_empty();
        let can_up = !matches!(st.mode, ViewMode::ThisPc);
        let nav_btns = [
            (s(st.dpi, 12), "←", HitZone::BtnBack, can_back),
            (s(st.dpi, 50), "↑", HitZone::BtnUp, can_up),
            (s(st.dpi, 88), "⟳", HitZone::BtnRefresh, true),
        ];
        for (bx, glyph, zone, enabled) in nav_btns {
            let brc = RECT {
                left: bx,
                top: btn_y,
                right: bx + btn_sz,
                bottom: btn_y + btn_sz,
            };
            if enabled {
                st.hit_rects.push((brc, zone));
            }
            let hovered = enabled && st.hover == Some(zone);
            fill_round_rect(
                mem_dc,
                brc,
                rad,
                if hovered { c_wash } else { c_card },
                Some(c_line),
            );
            draw_text_line(
                mem_dc,
                glyph,
                brc,
                if enabled { c_ink } else { c_ink3 },
                st.font_bold,
                DT_CENTER,
            );
        }

        // Address bar rounded frame + Go button
        let pill_rc = st.address_pill_rect(w);
        let edit_focused = unsafe { GetFocus() == st.edit_hwnd };
        fill_round_rect(
            mem_dc,
            pill_rc,
            rad,
            c_card,
            Some(if edit_focused { c_accent } else { c_line_strong }),
        );
        let go_rc = RECT {
            left: pill_rc.right - s(st.dpi, 32),
            top: pill_rc.top + s(st.dpi, 3),
            right: pill_rc.right - s(st.dpi, 3),
            bottom: pill_rc.bottom - s(st.dpi, 3),
        };
        st.hit_rects.push((go_rc, HitZone::BtnGo));
        if st.hover == Some(HitZone::BtnGo) {
            fill_round_rect(mem_dc, go_rc, s(st.dpi, 4), c_wash, None);
        }
        draw_text_line(mem_dc, "→", go_rc, c_accent, st.font_bold, DT_CENTER);

        // 2. Left Quick Sidebar
        let body_top = tb_h;
        let body_bottom = (h - st_h).max(body_top + 1);
        fill_solid(
            mem_dc,
            RECT {
                left: 0,
                top: body_top,
                right: sb_w,
                bottom: body_bottom,
            },
            c_paper,
        );
        fill_solid(
            mem_dc,
            RECT {
                left: sb_w - 1,
                top: body_top,
                right: sb_w,
                bottom: body_bottom,
            },
            c_line,
        );

        let hdr_rc = RECT {
            left: s(st.dpi, 14),
            top: body_top + s(st.dpi, 8),
            right: sb_w - s(st.dpi, 10),
            bottom: body_top + s(st.dpi, 28),
        };
        draw_text_line(
            mem_dc,
            l10n::tr("fb.quick_access"),
            hdr_rc,
            c_ink3,
            st.font_small,
            DT_LEFT,
        );

        let sb_item_h = s(st.dpi, 30);
        let mut sy = body_top + s(st.dpi, 32);
        for (idx, item) in st.sidebar.iter().enumerate() {
            if sy + sb_item_h > body_bottom - s(st.dpi, 6) {
                break;
            }
            if idx == 7 {
                fill_solid(
                    mem_dc,
                    RECT {
                        left: s(st.dpi, 12),
                        top: sy + s(st.dpi, 3),
                        right: sb_w - s(st.dpi, 12),
                        bottom: sy + s(st.dpi, 4),
                    },
                    c_line,
                );
                sy += s(st.dpi, 8);
            }
            let irc = RECT {
                left: s(st.dpi, 8),
                top: sy,
                right: sb_w - s(st.dpi, 8),
                bottom: sy + sb_item_h,
            };
            st.hit_rects.push((irc, HitZone::Sidebar(idx)));
            let is_active = match (&st.mode, &item.target) {
                (ViewMode::ThisPc, SidebarTarget::ThisPc)
                | (ViewMode::RecycleBin, SidebarTarget::RecycleBin) => true,
                (ViewMode::Folder(cur), SidebarTarget::Folder(p)) => {
                    cur.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())
                }
                _ => false,
            };
            if is_active {
                fill_round_rect(mem_dc, irc, rad, c_wash_strong, Some(c_line));
                fill_solid(
                    mem_dc,
                    RECT {
                        left: irc.left + s(st.dpi, 3),
                        top: irc.top + s(st.dpi, 7),
                        right: irc.left + s(st.dpi, 6),
                        bottom: irc.bottom - s(st.dpi, 7),
                    },
                    c_accent,
                );
            } else if st.hover == Some(HitZone::Sidebar(idx)) {
                fill_round_rect(mem_dc, irc, rad, c_wash, None);
            }

            let badge_rc = RECT {
                left: irc.left + s(st.dpi, 10),
                top: irc.top + s(st.dpi, 5),
                right: irc.left + s(st.dpi, 34),
                bottom: irc.bottom - s(st.dpi, 5),
            };
            fill_round_rect(mem_dc, badge_rc, s(st.dpi, 4), c_card, Some(c_line));
            draw_text_line(
                mem_dc,
                &item.badge,
                badge_rc,
                if is_active { c_accent } else { c_ink2 },
                st.font_small,
                DT_CENTER,
            );

            let lbl_rc = RECT {
                left: badge_rc.right + s(st.dpi, 8),
                top: irc.top,
                right: irc.right - s(st.dpi, 6),
                bottom: irc.bottom,
            };
            draw_text_line(
                mem_dc,
                &item.label,
                lbl_rc,
                if is_active { c_ink } else { c_ink2 },
                st.font_ui,
                DT_LEFT,
            );
            sy += sb_item_h + s(st.dpi, 2);
        }

        // 3. Main Content Canvas
        let content_left = sb_w;
        let content_w = (w - content_left).max(1);
        let content_h = (body_bottom - body_top).max(1);

        let scroll;
        match &st.mode {
            ViewMode::ThisPc => {
                let sec_title = format!("{} ({})", l10n::tr("fb.devices_drives"), st.drives.len());
                draw_text_line(
                    mem_dc,
                    &sec_title,
                    RECT {
                        left: content_left + s(st.dpi, 20),
                        top: body_top + s(st.dpi, 12),
                        right: w - s(st.dpi, 20),
                        bottom: body_top + s(st.dpi, 38),
                    },
                    c_ink,
                    st.font_title,
                    DT_LEFT,
                );

                let pad = s(st.dpi, 20);
                let gap = s(st.dpi, 14);
                let card_w = s(st.dpi, 268);
                let card_h = s(st.dpi, 86);
                let avail_w = (content_w - pad * 2).max(card_w);
                let cols = ((avail_w + gap) / (card_w + gap)).max(1);

                let total_rows = ((st.drives.len() as i32) + cols - 1) / cols;
                let total_h = s(st.dpi, 46) + total_rows * (card_h + gap) + pad;
                scroll = Scroll::new(content_h, total_h, st.scroll_px);
                st.scroll_px = scroll.pos;
                let start_y = body_top + s(st.dpi, 46) - st.scroll_px;

                for (idx, drv) in st.drives.iter().enumerate() {
                    let col = (idx as i32) % cols;
                    let row = (idx as i32) / cols;
                    let cx = content_left + pad + col * (card_w + gap);
                    let cy = start_y + row * (card_h + gap);
                    if cy + card_h < body_top || cy > body_bottom {
                        continue;
                    }
                    let drc = RECT {
                        left: cx,
                        top: cy,
                        right: cx + card_w,
                        bottom: cy + card_h,
                    };
                    st.hit_rects.push((drc, HitZone::Drive(idx)));
                    let selected = st.selected == Some(idx);
                    let hovered = st.hover == Some(HitZone::Drive(idx));
                    let fill = if selected {
                        c_wash_strong
                    } else if hovered {
                        c_wash
                    } else {
                        c_card
                    };
                    let border = if selected { c_accent } else { c_line };
                    fill_round_rect(mem_dc, drc, s(st.dpi, 8), fill, Some(border));

                    let ico_sz = s(st.dpi, 32);
                    if !drv.icon.is_null() {
                        unsafe {
                            let _ = DrawIconEx(
                                mem_dc,
                                drc.left + s(st.dpi, 14),
                                drc.top + (card_h - ico_sz) / 2,
                                drv.icon,
                                ico_sz,
                                ico_sz,
                                0,
                                null_mut(),
                                DI_NORMAL,
                            );
                        }
                    }

                    let tx_left = drc.left + s(st.dpi, 58);
                    let tx_right = drc.right - s(st.dpi, 14);
                    // FS badge pill at top-right if present
                    let title_right = if !drv.fs_badge.is_empty() {
                        let b_w = s(st.dpi, 56);
                        let b_rc = RECT {
                            left: (tx_right - b_w).max(tx_left),
                            top: drc.top + s(st.dpi, 11),
                            right: tx_right,
                            bottom: drc.top + s(st.dpi, 27),
                        };
                        fill_round_rect(mem_dc, b_rc, s(st.dpi, 4), c_paper, Some(c_line));
                        draw_text_line(
                            mem_dc,
                            &drv.fs_badge,
                            b_rc,
                            c_ink2,
                            st.font_small,
                            DT_CENTER,
                        );
                        b_rc.left - s(st.dpi, 6)
                    } else {
                        tx_right
                    };

                    draw_text_line(
                        mem_dc,
                        &drv.display_title,
                        RECT {
                            left: tx_left,
                            top: drc.top + s(st.dpi, 10),
                            right: title_right.max(tx_left + 10),
                            bottom: drc.top + s(st.dpi, 30),
                        },
                        c_ink,
                        st.font_bold,
                        DT_LEFT,
                    );

                    // Capacity Progress Bar
                    let bar_rc = RECT {
                        left: tx_left,
                        top: drc.top + s(st.dpi, 38),
                        right: tx_right,
                        bottom: drc.top + s(st.dpi, 45),
                    };
                    fill_round_rect(mem_dc, bar_rc, s(st.dpi, 3), c_wash_strong, None);

                    let detail_text = match drv.health {
                        DriveHealth::Ready {
                            free_bytes,
                            total_bytes,
                        } if total_bytes > 0 => {
                            let used = total_bytes.saturating_sub(free_bytes);
                            let ratio = (used as f64 / total_bytes as f64).clamp(0.0, 1.0);
                            let fill_w = ((bar_rc.width() as f64) * ratio).round() as i32;
                            if fill_w > 2 {
                                let bar_color = if ratio >= 0.90 { c_danger } else { c_accent };
                                fill_round_rect(
                                    mem_dc,
                                    RECT {
                                        left: bar_rc.left,
                                        top: bar_rc.top,
                                        right: (bar_rc.left + fill_w).min(bar_rc.right),
                                        bottom: bar_rc.bottom,
                                    },
                                    s(st.dpi, 3),
                                    bar_color,
                                    None,
                                );
                            }
                            format!(
                                "{} / {}",
                                format_bytes(free_bytes),
                                format_bytes(total_bytes)
                            )
                        }
                        DriveHealth::Ready { .. } => default_drive_type_label(drv.drive_type).into(),
                        DriveHealth::NoMedia => l10n::tr("fb.no_media").into(),
                        DriveHealth::RawVolume => l10n::tr("fb.raw_volume").into(),
                        DriveHealth::BitLockerLocked => l10n::tr("fb.bitlocker_locked").into(),
                        DriveHealth::Unreadable => l10n::tr("fb.unreadable").into(),
                    };

                    draw_text_line(
                        mem_dc,
                        &detail_text,
                        RECT {
                            left: tx_left,
                            top: drc.top + s(st.dpi, 51),
                            right: tx_right,
                            bottom: drc.bottom - s(st.dpi, 8),
                        },
                        c_ink2,
                        st.font_small,
                        DT_LEFT,
                    );
                }
            }
            ViewMode::Folder(_) | ViewMode::RecycleBin => {
                let in_bin = matches!(st.mode, ViewMode::RecycleBin);
                let col_h = s(st.dpi, COL_HDR_DIP);
                let hdr_bar = RECT {
                    left: content_left,
                    top: body_top,
                    right: w,
                    bottom: body_top + col_h,
                };
                fill_solid(mem_dc, hdr_bar, c_paper);
                fill_solid(
                    mem_dc,
                    RECT {
                        left: content_left,
                        top: hdr_bar.bottom - 1,
                        right: w,
                        bottom: hdr_bar.bottom,
                    },
                    c_line,
                );

                let w_size = s(st.dpi, 96);
                let w_type = s(st.dpi, 120);
                let w_date = s(st.dpi, 142);
                let x_right = w - s(st.dpi, 16);
                let x_size = (x_right - w_size).max(content_left + s(st.dpi, 180));
                let x_type = (x_size - w_type).max(content_left + s(st.dpi, 140));
                let x_date = (x_type - w_date).max(content_left + s(st.dpi, 120));

                draw_text_line(
                    mem_dc,
                    l10n::tr("fb.col_name"),
                    RECT {
                        left: content_left + s(st.dpi, 36),
                        top: hdr_bar.top,
                        right: x_date - s(st.dpi, 8),
                        bottom: hdr_bar.bottom,
                    },
                    c_ink2,
                    st.font_small,
                    DT_LEFT,
                );
                if x_date > content_left + s(st.dpi, 150) {
                    draw_text_line(
                        mem_dc,
                        if in_bin {recycled_view::labels()[1]} else {l10n::tr("fb.col_modified")},
                        RECT {
                            left: x_date,
                            top: hdr_bar.top,
                            right: x_type - s(st.dpi, 8),
                            bottom: hdr_bar.bottom,
                        },
                        c_ink2,
                        st.font_small,
                        DT_LEFT,
                    );
                }
                if x_type > content_left + s(st.dpi, 220) {
                    draw_text_line(
                        mem_dc,
                        if in_bin {recycled_view::labels()[2]} else {l10n::tr("fb.col_type")},
                        RECT {
                            left: x_type,
                            top: hdr_bar.top,
                            right: x_size - s(st.dpi, 8),
                            bottom: hdr_bar.bottom,
                        },
                        c_ink2,
                        st.font_small,
                        DT_LEFT,
                    );
                }
                draw_text_line(
                    mem_dc,
                    l10n::tr("fb.col_size"),
                    RECT {
                        left: x_size,
                        top: hdr_bar.top,
                        right: x_right,
                        bottom: hdr_bar.bottom,
                    },
                    c_ink2,
                    st.font_small,
                    DT_RIGHT,
                );

                let list_top = hdr_bar.bottom;
                let list_h = (body_bottom - list_top).max(1);
                let row_h = s(st.dpi, ROW_DIP);
                let total_h = i32::try_from(st.rows.len()).unwrap_or(i32::MAX).saturating_mul(row_h);
                scroll = Scroll::new(list_h, total_h, st.scroll_px);
                st.scroll_px = scroll.pos;

                if st.rows.is_empty() {
                    draw_text_line(
                        mem_dc,
                        l10n::tr("fb.empty_folder"),
                        RECT {
                            left: content_left,
                            top: list_top + s(st.dpi, 40),
                            right: w,
                            bottom: list_top + s(st.dpi, 80),
                        },
                        c_ink3,
                        st.font_ui,
                        DT_CENTER,
                    );
                } else {
                    let first_idx = (st.scroll_px / row_h).max(0) as usize;
                    let visible_cnt = ((list_h / row_h) + 3) as usize;
                    let end_idx = (first_idx + visible_cnt).min(st.rows.len());
                    let ico_sz = s(st.dpi, 16);

                    for idx in first_idx..end_idx {
                        let ry = list_top + (idx as i32) * row_h - st.scroll_px;
                        if ry + row_h <= list_top || ry >= body_bottom {
                            continue;
                        }
                        let rrc = RECT {
                            left: content_left + s(st.dpi, 6),
                            top: ry.max(list_top),
                            right: w - s(st.dpi, 12),
                            bottom: (ry + row_h).min(body_bottom),
                        };
                        st.hit_rects.push((rrc, HitZone::Row(idx)));
                        let selected = st.selected == Some(idx);
                        let hovered = st.hover == Some(HitZone::Row(idx));
                        if selected {
                            fill_round_rect(mem_dc, rrc, s(st.dpi, 5), c_wash_strong, Some(c_accent));
                        } else if hovered {
                            fill_round_rect(mem_dc, rrc, s(st.dpi, 5), c_wash, None);
                        }

                        let row_clone = st.rows[idx].clone();
                        let hico = st.icon_for_row(&row_clone);
                        if !hico.is_null() && ry >= list_top - 2 {
                            unsafe {
                                let _ = DrawIconEx(
                                    mem_dc,
                                    content_left + s(st.dpi, 14),
                                    ry + (row_h - ico_sz) / 2,
                                    hico,
                                    ico_sz,
                                    ico_sz,
                                    0,
                                    null_mut(),
                                    DI_NORMAL,
                                );
                            }
                        }

                        draw_text_line(
                            mem_dc,
                            &row_clone.name,
                            RECT {
                                left: content_left + s(st.dpi, 36),
                                top: ry,
                                right: x_date - s(st.dpi, 8),
                                bottom: ry + row_h,
                            },
                            c_ink,
                            if row_clone.is_dir {
                                st.font_bold
                            } else {
                                st.font_ui
                            },
                            DT_LEFT,
                        );
                        if x_date > content_left + s(st.dpi, 150) {
                            draw_text_line(
                                mem_dc,
                                &row_clone.modified_text,
                                RECT {
                                    left: x_date,
                                    top: ry,
                                    right: x_type - s(st.dpi, 8),
                                    bottom: ry + row_h,
                                },
                                c_ink2,
                                st.font_small,
                                DT_LEFT,
                            );
                        }
                        if x_type > content_left + s(st.dpi, 220) {
                            draw_text_line(
                                mem_dc,
                                &row_clone.type_text,
                                RECT {
                                    left: x_type,
                                    top: ry,
                                    right: x_size - s(st.dpi, 8),
                                    bottom: ry + row_h,
                                },
                                c_ink2,
                                st.font_small,
                                DT_LEFT,
                            );
                        }
                        let sz_str = if row_clone.is_dir {
                            "—".to_owned()
                        } else {
                            format_bytes(row_clone.size_bytes)
                        };
                        draw_text_line(
                            mem_dc,
                            &sz_str,
                            RECT {
                                left: x_size,
                                top: ry,
                                right: x_right,
                                bottom: ry + row_h,
                            },
                            c_ink2,
                            st.font_small,
                            DT_RIGHT,
                        );
                    }

                }
            }
        }

        if st.bar != Some(scroll) {
            st.bar = Some(scroll);
            update_bar = Some(scroll);
        }
        // Re-paint toolbar & status bar cleanly on top of any scrolled clip edge
        fill_solid(
            mem_dc,
            RECT {
                left: content_left,
                top: body_bottom,
                right: w,
                bottom: h,
            },
            c_paper,
        );
        fill_solid(
            mem_dc,
            RECT {
                left: 0,
                top: body_bottom,
                right: sb_w,
                bottom: h,
            },
            c_paper,
        );
        fill_solid(
            mem_dc,
            RECT {
                left: 0,
                top: body_bottom,
                right: w,
                bottom: body_bottom + 1,
            },
            c_line,
        );

        let left_status = if let Some(note) = &st.status_note {
            note.clone()
        } else {
            match &st.mode {
                ViewMode::ThisPc => format!("{} ({})", l10n::tr("fb.devices_drives"), st.drives.len()),
                ViewMode::Folder(_) | ViewMode::RecycleBin => {
                    let dirs = st.rows.iter().filter(|r| r.is_dir).count();
                    let files = st.rows.len().saturating_sub(dirs);
                    if let Some(sel) = st.selected.and_then(|i| st.rows.get(i)) {
                        if sel.is_dir {
                            format!(
                                "{}  ·  {} ({dirs} {}, {files} {})",
                                sel.name,
                                st.rows.len(),
                                l10n::tr("fb.type_folder"),
                                l10n::tr("fb.type_file")
                            )
                        } else {
                            format!("{}  ·  {}", sel.name, format_bytes(sel.size_bytes))
                        }
                    } else {
                        format!(
                            "{} ({dirs} {}, {files} {})",
                            st.rows.len(),
                            l10n::tr("fb.type_folder"),
                            l10n::tr("fb.type_file")
                        )
                    }
                }
            }
        };
        let safe = unsafe { GetSystemMetrics(SM_CLEANBOOT) != 0 };
        let mode_badge = if safe {
            l10n::tr("fb.mode_safe")
        } else {
            fm_view::retry_label()
        };
        let badge = RECT {
            left: (w - s(st.dpi, 264)).max(s(st.dpi, 8)),
            top: body_bottom,
            right: w - s(st.dpi, 12),
            bottom: h,
        };
        st.retry_button = (!safe).then_some(badge);
        draw_text_line(
            mem_dc,
            &left_status,
            RECT {
                left: s(st.dpi, 14),
                top: body_bottom,
                right: (badge.left - s(st.dpi, 8)).max(s(st.dpi, 14)),
                bottom: h,
            },
            c_ink2,
            st.font_small,
            DT_LEFT,
        );
        draw_text_line(
            mem_dc,
            mode_badge,
            badge,
            c_accent,
            st.font_small,
            DT_RIGHT,
        );

        unsafe {
            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
        }
    });
    // SetScrollInfo can synchronously re-enter the owner window.
    if let Some(scroll) = update_bar {
        fm_scroll::sync(hwnd, scroll);
    }
}

fn hit_test_at(x: i32, y: i32) -> Option<HitZone> {
    BROWSER.with(|cell| {
        let b = cell.try_borrow().ok()?;
        b.as_ref().and_then(|st| {
            st.hit_rects
                .iter()
                .rev()
                .find(|(rc, _)| rc.contains(x, y))
                .map(|(_, z)| *z)
        })
    })
}

use super::{file_commands, recycled_view};

/// Place the keyboard popup at the current row or drive, even when the
/// pointer remains over another item. A pending repaint can lack hit rects.
fn keyboard_menu_anchor(
    hit: Option<HitZone>, rects: &[(RECT, HitZone)], dpi: i32,
) -> POINT {
    if let Some(hit) = hit
        && let Some((rect, _)) = rects.iter().find(|(_, zone)| *zone == hit)
    {
        return POINT {
            x: rect.left + rect.width().clamp(0, s(dpi, 48)) / 2,
            y: rect.top + rect.height() / 2,
        };
    }
    POINT {
        x: s(dpi, SIDEBAR_DIP + 24),
        y: s(dpi, TOOLBAR_DIP + COL_HDR_DIP + ROW_DIP / 2),
    }
}

/// What a right click is about.
#[derive(Debug, PartialEq, Eq)]
enum CtxTarget {
    Item {
        idx: usize,
        path: PathBuf,
        cmd_dir: Option<PathBuf>,
    },
    FolderBg(PathBuf),
    ThisPcBg,
}

/// The menu of an entry in the sidebar is about that entry, not about the folder on display.
fn sidebar_menu(target: &SidebarTarget) -> Option<CtxTarget> {
    match target {
        SidebarTarget::ThisPc => Some(CtxTarget::ThisPcBg),
        SidebarTarget::Folder(folder) => Some(CtxTarget::FolderBg(folder.clone())),
        SidebarTarget::RecycleBin => None,
    }
}

fn keyboard_context_menu(hwnd: HWND) {
    let current = BROWSER.with(|cell| {
        let b = cell.try_borrow().ok()?;
        let st = b.as_ref()?;
        let hit = match st.mode {
            ViewMode::ThisPc => st.selected.filter(|&i| i < st.drives.len()).map(HitZone::Drive),
            ViewMode::Folder(_) | ViewMode::RecycleBin => {
                st.selected.filter(|&i| i < st.rows.len()).map(HitZone::Row)
            }
        };
        Some((keyboard_menu_anchor(hit, &st.hit_rects, st.dpi), hit))
    });
    // Release the browser borrow before the popup begins pumping messages.
    if let Some((mut pt, hit)) = current {
        // SAFETY: this window's client point lives until the call returns.
        if unsafe { ClientToScreen(hwnd, &mut pt) } != 0 {
            show_context_menu(hwnd, pt, hit);
        }
    }
}

fn open_properties(path: &Path) {
    if let Err(error) = super::security_cli::spawn_native_properties(path, None) {
        log::warn!("s2c-fm-worker: failed to start file properties");
        BROWSER.with(|cell| {
            if let Ok(mut state) = cell.try_borrow_mut()
                && let Some(st) = state.as_mut()
            {
                st.status_note = Some(format!("{} · {error}", l10n::tr("desk.properties")));
                st.invalidate();
            }
        });
    }
}

/// Alt+Enter: the selected drive or file, or the computer itself with nothing selected on This PC.
fn keyboard_properties() {
    enum Of {
        ThisPc,
        Path(PathBuf),
    }
    let target = BROWSER.with(|cell| {
        let b = cell.try_borrow().ok()?;
        let st = b.as_ref()?;
        match (&st.mode, st.selected) {
            (ViewMode::ThisPc, None) => Some(Of::ThisPc),
            (ViewMode::ThisPc, Some(i)) => Some(Of::Path(st.drives.get(i)?.root.clone())),
            (ViewMode::Folder(_), i) => Some(Of::Path(st.rows.get(i?)?.path.clone())),
            (ViewMode::RecycleBin, _) => None,
        }
    });
    match target {
        Some(Of::ThisPc) => super::control_route::open_system(),
        Some(Of::Path(path)) => open_properties(&path),
        None => {}
    }
}

fn show_context_menu(hwnd: HWND, screen_pt: POINT, hit: Option<HitZone>) {
    let is_dark = !is_light_apps_theme();
    sync_uxtheme_menu_mode(hwnd, is_dark);

    let bin = BROWSER.with(|cell| {
        let mut b=cell.try_borrow_mut().ok()?;
        let st=b.as_mut()?;
        if !matches!(st.mode,ViewMode::RecycleBin){return None;}
        let item=if let Some(HitZone::Row(i))=hit {
            st.selected=Some(i);
            st.invalidate();
            st.bin.item(i)
        }else{None};
        Some((item,st.bin.empty()))
    });
    if let Some((item,empty))=bin {
        recycled_view::menu(hwnd,screen_pt,item,empty);
        return;
    }

    let ctx = BROWSER.with(|cell| -> Option<CtxTarget> {
        let mut b = cell.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        match hit {
            Some(HitZone::Drive(idx)) => {
                st.selected = Some(idx);
                st.invalidate();
                let drv = st.drives.get(idx)?;
                let cmd_dir = matches!(drv.health, DriveHealth::Ready { .. }).then(|| drv.root.clone());
                Some(CtxTarget::Item {
                    idx,
                    path: drv.root.clone(),
                    cmd_dir,
                })
            }
            Some(HitZone::Row(idx)) => {
                st.selected = Some(idx);
                st.invalidate();
                let row = st.rows.get(idx)?;
                let cmd_dir = if row.is_dir {
                    Some(row.path.clone())
                } else {
                    row.path.parent().map(Path::to_path_buf)
                };
                Some(CtxTarget::Item {
                    idx,
                    path: row.path.clone(),
                    cmd_dir,
                })
            }
            Some(HitZone::Sidebar(idx)) => sidebar_menu(&st.sidebar.get(idx)?.target),
            _ => match &st.mode {
                ViewMode::Folder(dir) => Some(CtxTarget::FolderBg(dir.clone())),
                ViewMode::ThisPc => Some(CtxTarget::ThisPcBg),
                ViewMode::RecycleBin => None,
            },
        }
    });

    let Some(ctx) = ctx else {
        return;
    };

    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        match &ctx {
            CtxTarget::Item { path, cmd_dir, .. } => {
                let is_file = !path.is_dir();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let _ = AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("r3t.open")).as_ptr());
                let title = format!("{}\tAlt+Enter", l10n::tr("desk.properties"));
                let _ = AppendMenuW(menu, MF_STRING, 4, wide(&title).as_ptr());
                if is_file && super::taskbar_pins::can_run_as_admin(path) {
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING,
                        5,
                        wide(l10n::tr("r3t.run_as_admin")).as_ptr(),
                    );
                }
                if is_file && !matches!(ext.as_str(), "exe" | "lnk" | "com" | "scr" | "msc") {
                    let _ = AppendMenuW(menu, MF_STRING, 21, wide(l10n::tr("r3t.open_with")).as_ptr());
                }
                if is_file && ext == "lnk" {
                    let _ = AppendMenuW(menu, MF_STRING, 25, wide(l10n::tr("r3t.open_location")).as_ptr());
                }
                if is_file && super::taskbar_pins::is_pinnable(path) {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    if super::taskbar::is_pinned_cached(path) {
                        let _ = AppendMenuW(menu, MF_STRING, 23, wide(l10n::tr("r3t.unpin")).as_ptr());
                    } else {
                        let _ = AppendMenuW(menu, MF_STRING, 22, wide(l10n::tr("r3t.pin")).as_ptr());
                    }
                }
                let _ = AppendMenuW(menu, MF_STRING, 24, wide(l10n::tr("r3t.send_to_desktop")).as_ptr());
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                if cmd_dir.is_some() {
                    let _ =
                        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("desk.open_cmd")).as_ptr());
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING,
                        6,
                        wide(l10n::tr("sec.open_cmd_admin")).as_ptr(),
                    );
                    let _ = AppendMenuW(
                        menu,
                        MF_STRING,
                        7,
                        wide(l10n::tr("sec.open_ps_admin")).as_ptr(),
                    );
                }
                let _ = AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("desk.copy_path")).as_ptr());
                if path.file_name().is_some() {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    file_commands::append(menu, file_commands::CUT);
                    file_commands::append(menu, file_commands::COPY);
                    if !is_file { file_commands::append(menu, file_commands::PASTE); }
                    file_commands::append(menu, file_commands::RECYCLE);
                    file_commands::append(menu, file_commands::MORE);
                }
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    8,
                    wide(l10n::tr("sec.take_ownership")).as_ptr(),
                );
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    9,
                    wide(l10n::tr("sec.ntfs_permissions")).as_ptr(),
                );
            }
            CtxTarget::FolderBg(_) => {
                let _ = AppendMenuW(menu, MF_STRING, 14, wide(l10n::tr("desk.properties")).as_ptr());
                file_commands::append(menu, file_commands::PASTE);
                let _ = AppendMenuW(menu, MF_STRING, 10, wide(l10n::tr("desk.refresh")).as_ptr());
                let _ = AppendMenuW(menu, MF_STRING, 11, wide(l10n::tr("fb.up")).as_ptr());
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    12,
                    wide(l10n::tr("desk.open_cmd")).as_ptr(),
                );
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    15,
                    wide(l10n::tr("sec.open_cmd_admin")).as_ptr(),
                );
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    16,
                    wide(l10n::tr("sec.open_ps_admin")).as_ptr(),
                );
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    13,
                    wide(l10n::tr("desk.new_folder")).as_ptr(),
                );
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    17,
                    wide(l10n::tr("sec.take_ownership")).as_ptr(),
                );
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    18,
                    wide(l10n::tr("sec.ntfs_permissions")).as_ptr(),
                );
            }
            CtxTarget::ThisPcBg => {
                let _ = AppendMenuW(menu, MF_STRING, 10, wide(l10n::tr("desk.refresh")).as_ptr());
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                let title = format!("{}\tAlt+Enter", l10n::tr("desk.properties"));
                let _ = AppendMenuW(menu, MF_STRING, 20, wide(&title).as_ptr());
            }
        }
        let _ = SetForegroundWindow(hwnd);
        super::menu_letters::mark(menu);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            screen_pt.x,
            screen_pt.y,
            0,
            hwnd,
            null(),
        );
        let _ = DestroyMenu(menu);

        match (cmd, ctx) {
            (file_commands::PASTE, CtxTarget::FolderBg(dir)) => {
                file_commands::dispatch(hwnd, cmd, Vec::new(), Some(dir), screen_pt);
            }
            (file_commands::COPY | file_commands::CUT | file_commands::RECYCLE | file_commands::MORE | file_commands::PASTE, CtxTarget::Item { path, .. }) => {
                file_commands::dispatch(hwnd, cmd, vec![path.clone()], Some(path), screen_pt);
            }
            (1, CtxTarget::Item { idx, .. }) => {
                BROWSER.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.activate_index(idx);
                    }
                });
            }
            (
                2,
                CtxTarget::Item {
                    cmd_dir: Some(dir), ..
                },
            ) => open_cmd_at(&dir),
            (3, CtxTarget::Item { path, .. }) => {
                let _ = copy_text_to_clipboard(&path.to_string_lossy());
            }
            (4, CtxTarget::Item { path, .. }) => {
                open_properties(&path);
            }
            (5, CtxTarget::Item { path, .. }) => {
                super::taskbar_pins::run_as_admin_async(path, String::new());
            }
            (21, CtxTarget::Item { path, .. }) => {
                if let Err(e) = super::open_with_dialog::spawn_from(Some(hwnd), &path, false) {
                    launch::complain(&path, e);
                }
            }
            (22, CtxTarget::Item { path, .. }) => {
                launch::act(path, super::taskbar_pins::pin_to_taskbar);
            }
            (23, CtxTarget::Item { path, .. }) => {
                launch::act(path, super::taskbar_pins::unpin_from_taskbar);
            }
            (24, CtxTarget::Item { path, .. }) => {
                launch::act(path, |path| {
                    super::desktop_shortcut::send_to_desktop_shortcut(&[path.to_path_buf()])
                        .map(drop)
                });
            }
            (25, CtxTarget::Item { path, .. }) => {
                let target = super::taskbar_pins::file_location_target(&path);
                if let Some(parent) = target.parent().map(Path::to_path_buf) {
                    BROWSER.with(|cell| {
                        if let Ok(mut b) = cell.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.navigate_to(ViewMode::Folder(parent), true, Some(target.as_path()));
                        }
                    });
                }
            }
            (
                6,
                CtxTarget::Item {
                    cmd_dir: Some(dir), ..
                },
            ) => launch::act(dir, super::security_cli::open_admin_cmd),
            (
                7,
                CtxTarget::Item {
                    cmd_dir: Some(dir), ..
                },
            ) => launch::act(dir, super::security_cli::open_admin_powershell),
            (8, CtxTarget::Item { path, .. }) => {
                launch::act(path, super::security_cli::spawn_take_ownership);
            }
            (9, CtxTarget::Item { path, .. }) => {
                launch::act(path, super::security_cli::spawn_ntfs_security);
            }
            (10, _) => {
                BROWSER.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.refresh();
                    }
                });
            }
            (11, _) => {
                BROWSER.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.go_up();
                    }
                });
            }
            (12, CtxTarget::FolderBg(dir)) => open_cmd_at(&dir),
            (13, CtxTarget::FolderBg(dir)) => {
                let stem = l10n::tr("desk.new_folder_stem");
                let mut candidate = dir.join(stem);
                let mut n = 2usize;
                while candidate.exists() && n < 500 {
                    candidate = dir.join(format!("{stem} ({n})"));
                    n += 1;
                }
                if let Err(err) = std::fs::create_dir_all(&candidate) {
                    launch::complain(&candidate, launch::reason(&err));
                } else {
                    BROWSER.with(|cell| {
                        if let Ok(mut b) = cell.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.reload_current(Some(&candidate));
                        }
                    });
                }
            }
            (14, CtxTarget::FolderBg(dir)) => {
                open_properties(&dir);
            }
            (15, CtxTarget::FolderBg(dir)) => {
                launch::act(dir, super::security_cli::open_admin_cmd);
            }
            (16, CtxTarget::FolderBg(dir)) => {
                launch::act(dir, super::security_cli::open_admin_powershell);
            }
            (17, CtxTarget::FolderBg(dir)) => {
                launch::act(dir, super::security_cli::spawn_take_ownership);
            }
            (18, CtxTarget::FolderBg(dir)) => {
                launch::act(dir, super::security_cli::spawn_ntfs_security);
            }
            (20, CtxTarget::ThisPcBg) => super::control_route::open_system(),
            _ => {}
        }
    }
}

unsafe extern "system" fn address_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    let meta = EDIT_META.with(std::cell::Cell::get);
    if msg == WM_KEYDOWN {
        if w == VK_F6 && !meta.main_hwnd.is_null() {
            // SAFETY: forward this shortcut to the current edit's parent only.
            unsafe { let _ = PostMessageW(meta.main_hwnd, WM_KEYDOWN, w, l); }
            return 0;
        }
        if w == VK_RETURN {
            if !meta.main_hwnd.is_null() {
                unsafe {
                    let _ = PostMessageW(meta.main_hwnd, WM_APP_FB_EDIT_SUBMIT, 0, 0);
                }
            }
            return 0;
        }
        if w == VK_ESCAPE {
            if !meta.main_hwnd.is_null() {
                unsafe {
                    let _ = PostMessageW(meta.main_hwnd, WM_APP_FB_EDIT_CANCEL, 0, 0);
                }
            }
            return 0;
        }
    }
    if let Some(proc_fn) = meta.orig_edit_proc {
        let res = unsafe { CallWindowProcW(proc_fn, hwnd, msg, w, l) };
        if matches!(msg, 0x0007 | 0x0008) && !meta.main_hwnd.is_null() {
            // WM_SETFOCUS / WM_KILLFOCUS: redraw accent border around address pill without borrowing BROWSER
            unsafe {
                let _ = InvalidateRect(meta.main_hwnd, null(), 0);
            }
        }
        res
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

fn loword_i16(l: LPARAM) -> i32 {
    (l as u32 & 0xFFFF) as i16 as i32
}

fn hiword_i16(l: LPARAM) -> i32 {
    ((l as u32 >> 16) & 0xFFFF) as i16 as i32
}

fn scroll_by(move_to: impl FnOnce(Scroll, i32) -> i32) {
    BROWSER.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else { return };
        let Some(st) = state.as_mut() else { return };
        let Some(mut bar) = st.bar else { return };
        // Multiple wheel / thumb events can arrive between two paints.
        bar.pos = st.scroll_px.clamp(0, bar.max);
        let next = move_to(bar, s(st.dpi, ROW_DIP));
        if next != st.scroll_px {
            st.scroll_px = next;
            st.invalidate();
        }
    });
}

unsafe extern "system" fn fallback_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_browser(hwnd);
            0
        }
        WM_SIZE => {
            BROWSER.with(|cell| {
                if let Ok(b) = cell.try_borrow()
                    && let Some(st) = b.as_ref()
                {
                    st.layout_controls();
                    st.invalidate();
                }
            });
            0
        }
        WM_CTLCOLOREDIT => {
            let meta = EDIT_META.with(std::cell::Cell::get);
            if !meta.edit_bg_brush.is_null() {
                let hdc = w as HDC;
                unsafe {
                    let _ = SetTextColor(hdc, meta.ink_colorref);
                    let _ = SetBkColor(hdc, meta.card_colorref);
                }
                return meta.edit_bg_brush as LRESULT;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        super::security_cli::WM_DPICHANGED => {
            let new_dpi = ((w as u32) & 0xFFFF) as i32;
            let resolved = if (96..=480).contains(&new_dpi) {
                new_dpi
            } else {
                super::security_cli::live_window_dpi(hwnd)
            };
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.sync_dpi(resolved);
                }
            });
            if l != 0 {
                let rc = unsafe { &*(l as *const RECT) };
                unsafe {
                    let _ = super::ffi::SetWindowPos(
                        hwnd,
                        null_mut(),
                        rc.left,
                        rc.top,
                        rc.width(),
                        rc.height(),
                        super::ffi::SWP_NOZORDER | super::ffi::SWP_NOACTIVATE,
                    );
                }
            }
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        recycled_view::WM_NAVIGATE => {
            BROWSER.with(|cell| {
                if let Ok(mut state) = cell.try_borrow_mut() && let Some(st) = state.as_mut() {
                    st.navigate_to(ViewMode::RecycleBin, true, None);
                }
            });
            bring_hwnd_front(hwnd);
            0
        }
        recycled_view::WM_READY => {
            BROWSER.with(|cell| {
                if let Ok(mut state) = cell.try_borrow_mut()
                    && let Some(st) = state.as_mut()
                    && matches!(st.mode,ViewMode::RecycleBin)
                    && let Some((rows, note)) = st.bin.poll(hwnd)
                {
                    st.rows = rows;
                    st.status_note = note;
                    st.invalidate();
                }
            });
            0
        }
        file_commands::WM_MENU => {
            file_commands::show(hwnd, w);
            0
        }
        file_commands::WM_CHANGED => {
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                { st.reload_current(None); }
            });
            0
        }
        WM_SETTINGCHANGE => {
            let live_dpi = super::security_cli::live_window_dpi(hwnd);
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.sync_theme();
                    st.sync_dpi(live_dpi);
                    if w == super::folder_options::VIEW_CHANGE { st.reload_current(None); }
                    st.invalidate();
                }
            });
            0
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x, y) = (loword_i16(l), hiword_i16(l));
            let hit = hit_test_at(x, y);
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                    && st.hover != hit
                {
                    st.hover = hit;
                    st.invalidate();
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                    && st.hover.is_some()
                {
                    st.hover = None;
                    st.invalidate();
                }
            });
            0
        }
        fm_scroll::WM_VSCROLL if l == 0 => {
            let command = (w & 0xffff) as u16;
            let track = fm_scroll::track(hwnd, command);
            scroll_by(|bar, line| bar.target(command, line, track));
            0
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from((w >> 16) as i16);
            scroll_by(|bar, line| bar.wheel(delta, line));
            0
        }
        WM_LBUTTONDOWN => {
            unsafe {
                let _ = SetFocus(hwnd);
            }
            let (x, y) = (loword_i16(l), hiword_i16(l));
            let retry = BROWSER.with(|cell| {
                let b = cell.try_borrow().ok()?;
                Some(b.as_ref()?.retry_button?.contains(x, y))
            });
            if retry == Some(true) {
                fm_view::select(hwnd, false);
                return 0;
            }
            let hit = hit_test_at(x, y);
            BROWSER.with(|cell| {
                let Ok(mut borrow) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = borrow.as_mut() else {
                    return;
                };
                match hit {
                    Some(HitZone::BtnBack) => st.go_back(),
                    Some(HitZone::BtnUp) => st.go_up(),
                    Some(HitZone::BtnRefresh) => st.refresh(),
                    Some(HitZone::BtnGo) => st.submit_address_bar(),
                    Some(HitZone::Sidebar(idx)) => {
                        if let Some(item) = st.sidebar.get(idx).cloned() {
                            match item.target {
                                SidebarTarget::ThisPc => {
                                    st.navigate_to(ViewMode::ThisPc, true, None);
                                }
                                SidebarTarget::Folder(p) => {
                                    st.navigate_to(ViewMode::Folder(p), true, None);
                                }
                                SidebarTarget::RecycleBin => {
                                    st.navigate_to(ViewMode::RecycleBin, true, None);
                                }
                            }
                        }
                    }
                    Some(HitZone::Drive(idx) | HitZone::Row(idx)) => {
                        st.selected = Some(idx);
                        st.status_note = None;
                        st.invalidate();
                    }
                    None => {
                        if st.selected.is_some() {
                            st.selected = None;
                            st.invalidate();
                        }
                    }
                }
            });
            0
        }
        WM_LBUTTONUP => 0,
        WM_LBUTTONDBLCLK => {
            let (x, y) = (loword_i16(l), hiword_i16(l));
            if let Some(HitZone::Drive(idx) | HitZone::Row(idx)) = hit_test_at(x, y) {
                BROWSER.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.selected = Some(idx);
                        st.activate_index(idx);
                    }
                });
            }
            0
        }
        WM_RBUTTONUP => {
            let mut pt = POINT {
                x: loword_i16(l),
                y: hiword_i16(l),
            };
            let hit = hit_test_at(pt.x, pt.y);
            unsafe {
                let _ = SetFocus(hwnd);
                let _ = ClientToScreen(hwnd, &mut pt);
            }
            show_context_menu(hwnd, pt, hit);
            0
        }
        WM_CONTEXTMENU if l as u32 == u32::MAX && (w == 0 || w == hwnd as usize) => {
            keyboard_context_menu(hwnd);
            0
        }
        WM_SYSKEYDOWN => {
            if let Some(first) = file_commands::properties_key(w, l) {
                if first {
                    keyboard_properties();
                }
                return 0;
            }
            let alt = unsafe { GetKeyState(VK_MENU) < 0 };
            if alt {
                if w == VK_LEFT {
                    BROWSER.with(|cell| {
                        if let Ok(mut b) = cell.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.go_back();
                        }
                    });
                    return 0;
                }
                if w == VK_UP {
                    BROWSER.with(|cell| {
                        if let Ok(mut b) = cell.try_borrow_mut()
                            && let Some(st) = b.as_mut()
                        {
                            st.go_up();
                        }
                    });
                    return 0;
                }
                if w == b'D' as usize {
                    let edit_hwnd = EDIT_META.with(|c| c.get().edit_hwnd);
                    if !edit_hwnd.is_null() {
                        unsafe {
                            let _ = SetFocus(edit_hwnd);
                            let _ = SendMessageW(edit_hwnd, EM_SETSEL, 0, -1);
                        }
                    }
                    return 0;
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_KEYDOWN if w == VK_F6 => {
            if l & (1 << 30) == 0 { fm_view::select(hwnd, false); }
            0
        }
        WM_KEYDOWN if file_commands::system_menu_key(w) => {
            // SAFETY: preserve the Windows F10/menu-key sequence.
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_KEYDOWN => {
            // SAFETY: sample the current message's modifiers on the UI thread.
            let (ctrl, shift) = unsafe { (GetKeyState(VK_CONTROL) < 0, GetKeyState(VK_SHIFT) < 0) };
            if let Some(command) = file_commands::shortcut(ctrl, shift, w, l) {
                let selection = BROWSER.with(|cell| {
                    let b = cell.try_borrow().ok()?;
                    let st = b.as_ref()?;
                    let ViewMode::Folder(folder) = &st.mode else { return None };
                    let paths = st.selected.and_then(|i| st.rows.get(i))
                        .map(|row| row.path.clone()).into_iter().collect();
                    Some((paths, folder.clone()))
                });
                if let Some((paths, folder)) = selection {
                    file_commands::dispatch(hwnd, command, paths, Some(folder), POINT::default());
                }
                return 0;
            }
            if ctrl && w == b'L' as usize {
                let edit_hwnd = EDIT_META.with(|c| c.get().edit_hwnd);
                if !edit_hwnd.is_null() {
                    unsafe {
                        let _ = SetFocus(edit_hwnd);
                        let _ = SendMessageW(edit_hwnd, EM_SETSEL, 0, -1);
                    }
                }
                return 0;
            }
            let mut crc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut crc);
            }
            BROWSER.with(|cell| {
                let Ok(mut borrow) = cell.try_borrow_mut() else {
                    return;
                };
                let Some(st) = borrow.as_mut() else {
                    return;
                };
                let count = match &st.mode {
                    ViewMode::ThisPc => st.drives.len(),
                    ViewMode::Folder(_) | ViewMode::RecycleBin => st.rows.len(),
                };
                let list_h =
                    (crc.bottom - s(st.dpi, TOOLBAR_DIP + STATUS_DIP + COL_HDR_DIP)).max(32);
                match w {
                    VK_F5 => st.refresh(),
                    VK_BACK => st.go_up(),
                    VK_RETURN => {
                        if let Some(idx) = st.selected {
                            st.activate_index(idx);
                        }
                    }
                    VK_UP if count > 0 => {
                        let next = st.selected.map_or(0, |i| i.saturating_sub(1));
                        st.selected = Some(next);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    VK_DOWN if count > 0 => {
                        let next = st.selected.map_or(0, |i| (i + 1).min(count - 1));
                        st.selected = Some(next);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    VK_HOME if count > 0 => {
                        st.selected = Some(0);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    VK_END if count > 0 => {
                        st.selected = Some(count - 1);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    VK_PRIOR if count > 0 => {
                        let page = (list_h / s(st.dpi, ROW_DIP).max(1)).max(1) as usize;
                        let next = st.selected.map_or(0, |i| i.saturating_sub(page));
                        st.selected = Some(next);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    VK_NEXT if count > 0 => {
                        let page = (list_h / s(st.dpi, ROW_DIP).max(1)).max(1) as usize;
                        let next = st.selected.map_or(0, |i| (i + page).min(count - 1));
                        st.selected = Some(next);
                        st.ensure_selection_visible(list_h);
                        st.invalidate();
                    }
                    _ => {}
                }
            });
            0
        }
        WM_APP_FB_NAV_THIS_PC => {
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.navigate_to(ViewMode::ThisPc, true, None);
                }
            });
            bring_hwnd_front(hwnd);
            0
        }
        WM_APP_FB_NAV_PATH => {
            let queued = PENDING_NAV.lock().take();
            if let Some((path, sel)) = queued {
                BROWSER.with(|cell| {
                    if let Ok(mut b) = cell.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.navigate_to(ViewMode::Folder(path), true, sel.as_deref());
                    }
                });
            }
            bring_hwnd_front(hwnd);
            0
        }
        WM_APP_FB_EDIT_SUBMIT => {
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.submit_address_bar();
                }
            });
            0
        }
        WM_APP_FB_EDIT_CANCEL => {
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    st.update_address_and_title();
                    st.invalidate();
                }
            });
            unsafe {
                let _ = SetFocus(hwnd);
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            file_commands::forget(hwnd);
            let _ = ACTIVE_FALLBACK_HWND.compare_exchange(
                hwnd as isize,
                0,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            EDIT_META.with(|c| c.set(EditMeta::empty()));
            BROWSER.with(|cell| {
                if let Ok(mut b) = cell.try_borrow_mut() {
                    let _ = b.take();
                }
            });
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

fn bring_hwnd_front(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Runs a pure-Win32 fallback file browser window synchronously on the current thread.
pub fn run_modal(initial_path: Option<PathBuf>, initial_select: Option<PathBuf>) -> i32 {
    match initial_path {
        Some(path) => {
            let (path, select) = on_disk(path, initial_select);
            run_browser(Some(path), select, false)
        }
        None => run_browser(None, initial_select, false),
    }
}

/// This browser only shows folders on the disk. A place inside an archive, which is what
/// `explorer.exe C:\pack.zip` has become by the time it gets here
/// (`open_request::into_archive`), is the archive file selected in its folder.
fn on_disk(path: PathBuf, select: Option<PathBuf>) -> (PathBuf, Option<PathBuf>) {
    let file = arke_core::archive_path::holding_file(&path);
    if file == path {
        return (path, select);
    }
    match file.parent() {
        Some(folder) => (folder.to_path_buf(), Some(file)),
        None => (file, None),
    }
}

fn run_browser(initial_path: Option<PathBuf>, initial_select: Option<PathBuf>, bin: bool) -> i32 {
    ensure_thread_error_mode();
    let com = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED
                | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
        )
    };

    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CFallbackExplorerWnd");
    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfn_wnd_proc: Some(fallback_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: get_csidl_icon(CSIDL_DRIVES, true),
        h_cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: get_csidl_icon(CSIDL_DRIVES, false),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let dpi = super::security_cli::live_window_dpi(null_mut());
    let mut wa = RECT {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 760,
    };
    let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) };
    let win_w = s(dpi, 980).min((wa.width() - s(dpi, 32)).max(640));
    let win_h = s(dpi, 640).min((wa.height() - s(dpi, 32)).max(440));
    let win_x = wa.left + (wa.width() - win_w).max(0) / 2;
    let win_y = wa.top + (wa.height() - win_h).max(0) / 2;

    let title = wide(l10n::tr("place.this_pc"));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_CLIPSIBLINGS | fm_scroll::WS_VSCROLL,
            win_x,
            win_y,
            win_w,
            win_h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        if com.is_ok() {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
        return 1;
    }

    let edit_cls = wide("EDIT");
    let edit_hwnd = unsafe {
        CreateWindowExW(
            0,
            edit_cls.as_ptr(),
            wide("").as_ptr(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
            s(dpi, 140),
            s(dpi, 14),
            s(dpi, 500),
            s(dpi, 20),
            hwnd,
            null_mut(),
            hinst,
            null_mut(),
        )
    };

    let is_dark = !is_light_apps_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let font_ui = make_font(s(dpi, 13), FW_NORMAL);
    let font_bold = make_font(s(dpi, 13), FW_SEMIBOLD);
    let font_title = make_font(s(dpi, 17), FW_BOLD);
    let font_small = make_font(s(dpi, 12), FW_NORMAL);

    let orig_edit_proc = if !edit_hwnd.is_null() {
        unsafe {
            let _ = SendMessageW(edit_hwnd, WM_SETFONT, font_ui as WPARAM, 1);
            let prev = SetWindowLongPtrW(
                edit_hwnd,
                GWLP_WNDPROC,
                address_edit_subclass_proc as *const () as isize,
            );
            (prev != 0).then(|| std::mem::transmute(prev))
        }
    } else {
        None
    };

    let drives = enumerate_drives();
    let sidebar = build_sidebar_items(&drives);
    let mode = match initial_path {
        _ if bin => ViewMode::RecycleBin,
        Some(ref p) if p.is_dir() => ViewMode::Folder(p.clone()),
        _ => ViewMode::ThisPc,
    };

    let mut state = BrowserState {
        hwnd,
        edit_hwnd,
        orig_edit_proc,
        edit_bg_brush: unsafe { CreateSolidBrush(ThemeTokens::to_colorref(tokens.card)) },
        font_ui,
        font_bold,
        font_title,
        font_small,
        dpi,
        tokens,
        is_dark,
        mode,
        history: Vec::new(),
        sidebar,
        drives,
        rows: Vec::new(),
        bin: recycled_view::List::default(),
        selected: None,
        hover: None,
        scroll_px: 0,
        bar: None,
        retry_button: None,
        hit_rects: Vec::new(),
        status_note: None,
        icon_cache: HashMap::new(),
        folder_icon: get_path_icon(r"C:\Windows", true, false),
        file_icon: BrowserState::document_icon(),
    };
    state.sync_theme();
    state.reload_current(initial_select.as_deref());

    let ico_big = get_csidl_icon(CSIDL_DRIVES, true);
    let ico_sm = get_csidl_icon(CSIDL_DRIVES, false);
    unsafe {
        if !ico_big.is_null() {
            let _ = SendMessageW(hwnd, WM_SETICON, ICON_BIG, ico_big as LPARAM);
        }
        if !ico_sm.is_null() {
            let _ = SendMessageW(hwnd, WM_SETICON, ICON_SMALL, ico_sm as LPARAM);
        }
    }

    BROWSER.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() {
            *b = Some(state);
        }
    });
    ACTIVE_FALLBACK_HWND.store(hwnd as isize, Ordering::Release);

    BROWSER.with(|cell| {
        if let Ok(b) = cell.try_borrow()
            && let Some(st) = b.as_ref()
        {
            st.layout_controls();
        }
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = UpdateWindow(hwnd);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        unsafe {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }

    if com.is_ok() {
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
    0
}

fn try_reuse_existing_window(
    path: Option<PathBuf>,
    select: Option<PathBuf>,
    new_window: bool,
) -> bool {
    if new_window {
        return false;
    }
    let raw = ACTIVE_FALLBACK_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return false;
    }
    let hwnd = raw as HWND;
    if unsafe { IsWindow(hwnd) == 0 } {
        let _ = ACTIVE_FALLBACK_HWND.compare_exchange(raw, 0, Ordering::AcqRel, Ordering::Acquire);
        return false;
    }
    match path {
        Some(dir) => {
            *PENDING_NAV.lock() = Some((dir, select));
            unsafe { PostMessageW(hwnd, WM_APP_FB_NAV_PATH, 0, 0) != 0 }
        }
        None => unsafe { PostMessageW(hwnd, WM_APP_FB_NAV_THIS_PC, 0, 0) != 0 },
    }
}

pub fn open_this_pc(new_window: bool) {
    if try_reuse_existing_window(None, None, new_window) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("s2c-win32-explorer".into())
        .spawn(|| {
            let _ = run_modal(None, None);
        });
}

pub fn open_folder(path: PathBuf, select: Option<PathBuf>, new_window: bool) {
    let (path, select) = on_disk(path, select);
    if path.is_file() && select.is_none() {
        if let Some(parent) = path.parent() {
            let folder = parent.to_path_buf();
            if try_reuse_existing_window(Some(folder.clone()), Some(path.clone()), new_window) {
                return;
            }
            let _ = std::thread::Builder::new()
                .name("s2c-win32-explorer".into())
                .spawn(move || {
                    let _ = run_modal(Some(folder), Some(path));
                });
            return;
        }
    }
    if try_reuse_existing_window(Some(path.clone()), select.clone(), new_window) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("s2c-win32-explorer".into())
        .spawn(move || {
            let _ = run_modal(Some(path), select);
        });
}

pub fn open_recycle_bin() {
    open_recycled(false);
}

fn open_recycled(new_window:bool) {
    let hwnd=ACTIVE_FALLBACK_HWND.load(Ordering::Acquire) as HWND;
    // SAFETY: post an invalidation only to our existing browser.
    if !new_window && !hwnd.is_null()
        && unsafe{IsWindow(hwnd)!=0 && PostMessageW(hwnd,recycled_view::WM_NAVIGATE,0,0)!=0}
    {
        return;
    }
    let _=std::thread::Builder::new().name("s2c-win32-recycle".into()).spawn(||{
        let _=run_browser(None,None,true);
    });
}

/// Handles an `instance::Request` directly inside the pure-Win32 fallback browser.
pub fn open_request(req: &Request) -> bool {
    match req {
        Request::Open(open) => match open.page {
            Some(Page::Home) => {
                open_this_pc(open.new_window);
                true
            }
            Some(Page::RecycleBin) => {
                open_recycled(open.new_window);
                true
            }
            None => {
                if let Some(ref p) = open.path {
                    open_folder(p.clone(), None, open.new_window);
                } else {
                    open_this_pc(open.new_window);
                }
                true
            }
        },
        Request::Select { folder, items } => {
            open_folder(folder.clone(), items.first().cloned(), false);
            true
        }
        Request::Search(_) => {
            open_this_pc(false);
            true
        }
        Request::Quit => {
            let raw = ACTIVE_FALLBACK_HWND.swap(0, Ordering::AcqRel);
            if raw != 0 {
                let hwnd = raw as HWND;
                if unsafe { IsWindow(hwnd) != 0 } {
                    unsafe {
                        let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
            }
            true
        }
        Request::FolderOptions { mask, values } => super::folder_options::save_offline(*mask, *values).is_ok(),
        Request::Api(_) | Request::Properties(_) => false,
    }
}

/// Headless diagnostic report verifying drive enumeration, storage error classification,
/// and directory listing without blocking on UI input.
pub fn selftest_report() -> String {
    let drives = enumerate_drives();
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let rows = list_directory_rows(Path::new(&sysroot)).unwrap_or_default();
    let safe_mode = unsafe { GetSystemMetrics(SM_CLEANBOOT) != 0 };
    format!(
        "S2C_FALLBACK_EXPLORER_SELFTEST drives={} sysroot_entries={} safe_mode={} dark_tokens=0x{:06X} light_tokens=0x{:06X} err_not_ready={:?} err_raw={:?} err_bitlocker={:?}\n",
        drives.len(),
        rows.len(),
        safe_mode,
        ThemeTokens::DARK_ARGUS.ground,
        ThemeTokens::LIGHT_ARGUS.ground,
        classify_volume_error(ERROR_NOT_READY_CODE),
        classify_volume_error(ERROR_UNRECOGNIZED_VOLUME_CODE),
        classify_volume_error(FVE_E_LOCKED_VOLUME_CODE),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_right_click_in_the_sidebar_is_about_the_entry_under_it() {
        let menu = |target: SidebarTarget| sidebar_menu(&target);
        assert_eq!(
            menu(SidebarTarget::Folder(PathBuf::from(r"D:\"))),
            Some(CtxTarget::FolderBg(PathBuf::from(r"D:\")))
        );
        assert_eq!(menu(SidebarTarget::ThisPc), Some(CtxTarget::ThisPcBg));
        assert_eq!(menu(SidebarTarget::RecycleBin), None);
    }

    #[test]
    fn keyboard_anchor_selects_matching_item_independently_of_pointer() {
        let rects = [
            (RECT { left: 180, top: 200, right: 480, bottom: 240 }, HitZone::Drive(2)),
            (RECT { left: 220, top: 120, right: 860, bottom: 152 }, HitZone::Row(2)),
        ];
        let menu = |hit| keyboard_menu_anchor(hit, &rects, 96);
        let row = menu(Some(HitZone::Row(2)));
        let drive = menu(Some(HitZone::Drive(2)));
        let bg = menu(None);
        assert!(rects[1].0.contains(row.x, row.y));
        assert!(rects[0].0.contains(drive.x, drive.y));
        assert!(bg.x > SIDEBAR_DIP && bg.y > TOOLBAR_DIP);
        let scaled = keyboard_menu_anchor(Some(HitZone::Row(15)), &[], 192);
        assert_eq!((scaled.x, scaled.y), (2 * bg.x, 2 * bg.y));
    }

    /// `explorer.exe C:\docs\pack.zip` reaches this browser as a place inside the archive, which
    /// it can't show: the archive's folder opens with the file selected. Folders stay as they are.
    #[test]
    fn a_place_in_an_archive_is_its_file_in_its_folder() {
        let docs = PathBuf::from(r"C:\docs");
        let pack = docs.join("pack.zip");
        for place in ["archive://C:/docs/pack.zip!", "archive://C:/docs/pack.zip!/in/a.txt"] {
            let shown = on_disk(PathBuf::from(place), Some(PathBuf::from("a.txt")));
            assert_eq!(shown, (docs.clone(), Some(pack.clone())), "{place}");
        }
        for (path, select) in [(docs.clone(), None), (docs, Some(pack))] {
            assert_eq!(on_disk(path.clone(), select.clone()), (path, select));
        }
    }

    #[test]
    fn classifies_bare_metal_storage_errors_without_panicking() {
        assert_eq!(
            classify_volume_error(ERROR_NOT_READY_CODE),
            DriveHealth::NoMedia
        );
        assert_eq!(
            classify_volume_error(0x8007_0015),
            DriveHealth::NoMedia
        );
        assert_eq!(
            classify_volume_error(ERROR_NO_MEDIA_IN_DRIVE_CODE),
            DriveHealth::NoMedia
        );
        assert_eq!(
            classify_volume_error(ERROR_UNRECOGNIZED_VOLUME_CODE),
            DriveHealth::RawVolume
        );
        assert_eq!(
            classify_volume_error(0x8007_03ED),
            DriveHealth::RawVolume
        );
        assert_eq!(
            classify_volume_error(FVE_E_LOCKED_VOLUME_CODE),
            DriveHealth::BitLockerLocked
        );
        // A damaged file system is no unformatted one: its files may still be saved.
        for code in [
            ERROR_FILE_CORRUPT_CODE,
            ERROR_DISK_CORRUPT_CODE,
            0x8007_0570,
        ] {
            assert_eq!(
                classify_volume_error(code),
                DriveHealth::Unreadable,
                "{code:#x}"
            );
        }
    }

    #[test]
    fn formats_bytes_and_sorts_folders_before_files() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_bytes(10 * 1024 * 1024 * 1024), "10.0 GB");

        let mut rows = vec![
            DirRow {
                name: "zebra.txt".into(),
                path: PathBuf::from(r"C:\zebra.txt"),
                is_dir: false,
                size_bytes: 12,
                modified_text: String::new(),
                type_text: "TXT".into(),
                icon_key: ".txt".into(),
            },
            DirRow {
                name: "BetaDir".into(),
                path: PathBuf::from(r"C:\BetaDir"),
                is_dir: true,
                size_bytes: 0,
                modified_text: String::new(),
                type_text: "Folder".into(),
                icon_key: ":dir".into(),
            },
            DirRow {
                name: "alpha.exe".into(),
                path: PathBuf::from(r"C:\alpha.exe"),
                is_dir: false,
                size_bytes: 4096,
                modified_text: String::new(),
                type_text: "EXE".into(),
                icon_key: ".exe".into(),
            },
            DirRow {
                name: "alphaDir".into(),
                path: PathBuf::from(r"C:\alphaDir"),
                is_dir: true,
                size_bytes: 0,
                modified_text: String::new(),
                type_text: "Folder".into(),
                icon_key: ":dir".into(),
            },
        ];
        sort_dir_rows(&mut rows);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["alphaDir", "BetaDir", "alpha.exe", "zebra.txt"]);
    }

    #[test]
    fn selftest_enumerates_live_drives_and_windows_dir() {
        let rep = selftest_report();
        assert!(rep.contains("S2C_FALLBACK_EXPLORER_SELFTEST"));
        assert!(rep.contains("err_bitlocker=BitLockerLocked"));
        assert!(rep.contains("err_raw=RawVolume"));
    }
}
