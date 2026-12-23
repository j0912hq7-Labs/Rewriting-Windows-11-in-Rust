//! Pure-Rust `Progman` Desktop Surface (`SetShellWindow` + `SetProgmanWindow` + `0x052C`).
//!
//! Renders the real Windows wallpaper (pure-Rust `image` -> `CreateDIBSection`, zero `gdiplus.dll`)
//! or the solid desktop colour, the 5 classic no-arrow system desktop icons
//! (`Administrator`/`此电脑`/`网络`/`回收站`/`控制面板`), and live `Desktop` + `Public\Desktop` items
//! with full double-click, keyboard navigation, F5 refresh, and classic right-click menus.
//!
//! R3 (Win7 desktop):
//! - icons are placed on a persisted grid (`desktop_layout.rs`): drag & drop with a translucent
//!   ghost, "自动排列图标" / "将图标与网格对齐", Ctrl/Shift multi-select, rubber-band selection;
//!   files are dropped here and icons elsewhere as in a folder window (`desktop/drag.rs`);
//! - 回收站 menu: 打开 / 清空回收站(B) (off the UI thread) / 属性, live full/empty icon;
//! - solid-colour backgrounds + `WallpaperStyle`/`TileWallpaper`, `WM_SETTINGCHANGE` storms are
//!   coalesced (150 ms) and all heavy work (shell scans, icon extraction, image decode) runs
//!   outside any `RefCell` borrow, so Settings broadcasts can never re-enter into a
//!   `BorrowMutError` panic (which used to abort explorer and kill the desktop);
//! - zero hover tint (Win7): only the selection frame is drawn;
//! - 1000 ms `(count, name hash, max mtime)` fingerprint watcher + `WM_S2C_DESKTOP_REFRESH`.

#![allow(non_snake_case)]

mod drag;
mod first_menu;
mod rename;
mod scan;
mod types;
mod wallpaper;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::SystemTime;

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::{
    FOLDERID_PublicDesktop, KF_FLAG_DEFAULT, SHEmptyRecycleBinW, SHGetKnownFolderPath,
};
use windows::core::PCWSTR;

use super::desktop_layout::{self, Grid, LayoutFile};
use super::desktop_shortcut::{self, WM_S2C_DESKTOP_REFRESH};
use super::ffi::{
    AppendMenuW, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint, BitBlt,
    ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection,
    CreatePopupMenu, CreateSolidBrush, CreateWindowExW, CSIDL_CONTROLS,
    CSIDL_DRIVES, CSIDL_NETWORK, CSIDL_PROFILE, DIB_RGB_COLORS, DI_NORMAL, DT_CENTER, DT_LEFT,
    DT_RIGHT, DefWindowProcW, DeleteDC, DeleteObject, DestroyIcon, DestroyMenu, DestroyWindow,
    DrawIconEx, EndPaint, FW_BOLD, FW_NORMAL, FillRect, GdiAlphaBlend, GetClientRect,
    GetModuleHandleW, GetSystemMetrics, HBITMAP, HDC, HFONT, HICON, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, HWND, HWND_BOTTOM, InvalidateRect, IsWindow, KEY_READ, KillTimer, LPARAM,
    LRESULT, LoadCursorW, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, PAINTSTRUCT, POINT,
    PostMessageW, RECT, RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegisterClassExW,
    ReleaseCapture, SM_CLEANBOOT, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SPI_GETWORKAREA, SRCCOPY,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, SelectObject,
    SetBkMode, SetCapture, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TRANSPARENT,
    UpdateWindow, VK_DOWN, VK_ESCAPE, VK_F5, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
    WINDOWPOS, WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_KEYDOWN, WM_SYSKEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WM_WALLPAPER_ENGINE_SPLIT, WM_WINDOWPOSCHANGING, WNDCLASSEXW,
    WPARAM, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    copy_text_to_clipboard, current_username, draw_text_line, draw_text_wrapped,
    fill_alpha_round_rect, get_csidl_icon, get_path_icon, get_shell_display_name,
    is_light_apps_theme, make_font, reg_read_dword, reg_read_string,
    shell_launch, shell_launch_verb, sync_uxtheme_menu_mode,
    wide,
};
use super::l10n;
use super::shell_loop;
use super::{file_commands, recycled_view};
use crate::explorer::drop_policy::Keys;
pub(super) use drag::expect;
#[cfg(test)]
pub(super) use drag::expected_in;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSysColor(n_index: i32) -> u32;
    fn GetKeyState(n_virt_key: i32) -> i16;
    fn EnumDisplayMonitors(
        hdc: *mut c_void,
        lprc_clip: *const RECT,
        lpfn_enum: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut RECT, LPARAM) -> i32,
        dw_data: LPARAM,
    ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHDefExtractIconW(
        psz_icon_file: *const u16,
        i_index: i32,
        u_flags: u32,
        phicon_large: *mut HICON,
        phicon_small: *mut HICON,
        n_icon_size: u32,
    ) -> i32;
}

const TIMER_DESKTOP_WATCH: usize = 301;
const TIMER_SETTING_DEBOUNCE: usize = 302;
const WATCH_INTERVAL_MS: u32 = 1000;
const SETTING_DEBOUNCE_MS: u32 = 150;

/// Wallpaper bitmap built on a worker thread: `wParam` = generation, `lParam` = `HBITMAP`.
const WM_S2C_WALLPAPER_READY: u32 = WM_APP + 0x261;
/// Recycle-bin state from a worker: `wParam` = 0 empty, 1 full, 2 unknown.
const WM_S2C_RECYCLE_STATE: u32 = WM_APP + 0x262;
/// Re-run a refresh that hit a busy borrow / re-entrancy.
const WM_S2C_DEFERRED_REFRESH: u32 = WM_APP + 0x263;
/// Repaint request after a paint found the state busy.
const WM_S2C_REPAINT: u32 = WM_APP + 0x264;
/// Re-query the recycle-bin state (after delete / empty).
const WM_S2C_RECYCLE_RECHECK: u32 = WM_APP + 0x265;

const WM_SYSCOLORCHANGE: u32 = 0x0015;
const WM_CANCELMODE: u32 = 0x001F;
const WM_CAPTURECHANGED: u32 = 0x0215;
const MK_SHIFT: usize = 0x0004;
const MK_CONTROL: usize = 0x0008;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_A: usize = 0x41;
const SM_CXDRAG: i32 = 68;
const SM_CYDRAG: i32 = 69;
const MF_GRAYED: u32 = 0x0001;
const COLOR_DESKTOP: i32 = 1;

const GUID_USER_FILES: &str = "{59031a47-3f72-44a7-89c5-5595fe6b30ee}";
const GUID_THIS_PC: &str = "{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
const GUID_NETWORK: &str = "{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
const GUID_RECYCLE_BIN: &str = "{645FF040-5081-101B-9F08-00AA002F954E}";
const GUID_CONTROL_PANEL: &str = "{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}";

/// Win7 feel: hovering an icon draws NOTHING (zero tint); only selected icons get a frame.
pub const DESKTOP_HOVER_FILL_RGB: u32 = 0x00FF_FFFF;
pub const DESKTOP_HOVER_FILL_ALPHA: u8 = 0;
pub const DESKTOP_HOVER_BORDER_RGB: u32 = 0x00FF_FFFF;
pub const DESKTOP_HOVER_BORDER_ALPHA: u8 = 0;

pub const DESKTOP_SELECT_FILL_RGB: u32 = 0x00CC_E8FF;
pub const DESKTOP_SELECT_FILL_ALPHA: u8 = 72;
pub const DESKTOP_SELECT_BORDER_RGB: u32 = 0x0099_D1FF;
pub const DESKTOP_SELECT_BORDER_ALPHA: u8 = 180;

/// Win7 marquee (rubber band) colours.
const MARQUEE_RGB: u32 = 0x0033_99FF;
const MARQUEE_FILL_ALPHA: u8 = 64;
const MARQUEE_BORDER_ALPHA: u8 = 230;
/// Constant alpha of the drag ghost.
const GHOST_ALPHA: u8 = 150;

/// Ordered localization keys of the native classic desktop background context menu.
/// Strictly omits any custom Light/Dark theme-toggle item per release specification.
pub const DESKTOP_BG_MENU_KEYS: &[&str] = &[
    "desk.view",
    "desk.sort",
    "desk.refresh",
    "desk.new",
    "desk.open_cmd",
    "desk.open_ps_admin",
    "desk.display_settings",
    "desk.personalize",
];

#[derive(Clone, Debug, PartialEq, Eq)]
enum DesktopTarget {
    UserFolder(String),
    ThisPc,
    Network,
    RecycleBin,
    ControlPanel,
    Dir(PathBuf),
    File(PathBuf),
}

impl DesktopTarget {
    fn fs_path(&self) -> Option<&Path> {
        match self {
            Self::Dir(p) | Self::File(p) => Some(p),
            _ => None,
        }
    }

    /// The folder or file behind the icon. The user's own folder has one too, though it is no item
    /// of the desktop folder.
    fn place(&self) -> Option<&Path> {
        match self {
            Self::UserFolder(folder) => Some(Path::new(folder)),
            _ => self.fs_path(),
        }
    }
}

/// "Copy as path" the way Explorer writes it: in quotes, a line for each.
fn quoted_paths(targets: &[DesktopTarget]) -> String {
    targets
        .iter()
        .filter_map(DesktopTarget::place)
        .map(|path| format!("\"{}\"", path.display()))
        .collect::<Vec<_>>()
        .join("\r\n")
}

struct DesktopEntry {
    /// Stable layout key: CLSID GUID for classic icons, lowercase full path for files.
    key: String,
    label: String,
    target: DesktopTarget,
    // Process-local owned HICON. A worker can transfer the handle by value.
    // No window pointer, Shell object or COM interface leaves its apartment.
    icon: usize,
}

impl Drop for DesktopEntry {
    fn drop(&mut self) {
        if self.icon != 0 {
            // SAFETY: each extracted icon is transferred to exactly one entry.
            unsafe {
                let _ = DestroyIcon(self.icon as HICON);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum IconSizeMode {
    Small,
    Medium,
    Large,
}

impl IconSizeMode {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Small,
            2 => Self::Large,
            _ => Self::Medium,
        }
    }
    fn to_u8(self) -> u8 {
        match self {
            Self::Small => 0,
            Self::Medium => 1,
            Self::Large => 2,
        }
    }
    /// (cell width, cell height, icon size) in DIPs.
    fn dims(self) -> (i32, i32, i32) {
        match self {
            Self::Small => (86, 74, 24),
            Self::Medium => (96, 90, 36),
            Self::Large => (110, 106, 48),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SortMode {
    Name,
    Kind,
    Modified,
}

impl SortMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Kind,
            2 => Self::Modified,
            _ => Self::Name,
        }
    }
    fn to_u8(self) -> u8 {
        match self {
            Self::Name => 0,
            Self::Kind => 1,
            Self::Modified => 2,
        }
    }
}

/// `WallpaperStyle` / `TileWallpaper` / `IDesktopWallpaper` positions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WpStyle {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

impl WpStyle {
    /// Reads `WallpaperStyle` ("0"/"2"/"6"/"10"/"22") + `TileWallpaper` ("1" = tile when style 0).
    pub(crate) fn from_registry(style: Option<&str>, tile: Option<&str>) -> Self {
        let tile_on = tile.map(str::trim) == Some("1");
        match style.map(str::trim).and_then(|s| s.parse::<i32>().ok()) {
            Some(0) if tile_on => Self::Tile,
            Some(0) => Self::Center,
            Some(2) => Self::Stretch,
            Some(6) => Self::Fit,
            Some(22) => Self::Span,
            _ if style.is_none() && tile_on => Self::Tile,
            _ => Self::Fill,
        }
    }

    /// `(WallpaperStyle, TileWallpaper)` registry strings.
    pub(crate) fn registry_values(self) -> (&'static str, &'static str) {
        match self {
            Self::Center => ("0", "0"),
            Self::Tile => ("0", "1"),
            Self::Stretch => ("2", "0"),
            Self::Fit => ("6", "0"),
            Self::Fill => ("10", "0"),
            Self::Span => ("22", "0"),
        }
    }

    /// `DESKTOP_WALLPAPER_POSITION` (DWPOS_CENTER = 0 ... DWPOS_SPAN = 5).
    pub(crate) fn from_dwpos(v: i32) -> Option<Self> {
        Some(match v {
            0 => Self::Center,
            1 => Self::Tile,
            2 => Self::Stretch,
            3 => Self::Fit,
            4 => Self::Fill,
            5 => Self::Span,
            _ => return None,
        })
    }

    pub(crate) fn to_dwpos(self) -> i32 {
        match self {
            Self::Center => 0,
            Self::Tile => 1,
            Self::Stretch => 2,
            Self::Fit => 3,
            Self::Fill => 4,
            Self::Span => 5,
        }
    }
}

/// Everything that determines the background pixels. `path` empty = solid colour.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WallpaperSpec {
    path: String,
    mtime: Option<SystemTime>,
    style: WpStyle,
    /// `COLORREF` (0x00BBGGRR).
    bg: u32,
}

/// `(entry count, order-independent name hash, max mtime)` of the desktop folders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DirFingerprint {
    count: usize,
    name_hash: u64,
    max_mtime: Option<SystemTime>,
}

enum MouseMode {
    Idle,
    Pressed {
        start: (i32, i32),
        hit: Option<usize>,
        collapse_on_up: bool,
    },
    DragIcons {
        start: (i32, i32),
        cur: (i32, i32),
        items: Vec<usize>,
    },
    /// The icons went on to a window of another program: Windows drags them.
    DragOut {
        start: (i32, i32),
        items: Vec<usize>,
    },
    Rubber {
        start: (i32, i32),
        cur: (i32, i32),
        base: Vec<bool>,
        toggle: bool,
    },
}

impl MouseMode {
    fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }
}

struct DesktopState {
    hwnd: HWND,
    dpi: i32,
    /// Virtual-screen origin of the window (client (0,0) in screen coordinates).
    origin_x: i32,
    origin_y: i32,
    screen_w: i32,
    screen_h: i32,
    wallpaper_bmp: HBITMAP,
    wp_spec: WallpaperSpec,
    wp_pending: Option<WallpaperSpec>,
    wp_gen: u64,
    entries: Vec<DesktopEntry>,
    positions: Vec<(i32, i32)>,
    selected: Vec<bool>,
    focus: Option<usize>,
    anchor: Option<usize>,
    grid: Grid,
    layout: LayoutFile,
    fingerprint: DirFingerprint,
    /// The files are here too. Until then nobody may take a missing icon for a deleted one, or
    /// its saved place for a free one.
    whole: bool,
    mouse: MouseMode,
    /// The icon that takes what is dragged over it.
    drop_on: Option<usize>,
    refresh_after_drag: bool,
    /// A sort-order change is waiting to re-flow all icons on the next rescan.
    reflow_pending: bool,
    recycle_full: Option<bool>,
}

impl Drop for DesktopState {
    fn drop(&mut self) {
        if !self.wallpaper_bmp.is_null() {
            unsafe {
                let _ = DeleteObject(self.wallpaper_bmp);
            }
        }
    }
}

impl DesktopState {
    fn size_mode(&self) -> IconSizeMode {
        IconSizeMode::from_u8(self.layout.icon_size)
    }

    fn sort_mode(&self) -> SortMode {
        SortMode::from_u8(self.layout.sort)
    }

    fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.key.clone()).collect()
    }

    fn icon_px(&self) -> i32 {
        s(self.dpi, self.size_mode().dims().2)
    }

    fn rect_of(&self, i: usize) -> RECT {
        let (x, y) = self.positions.get(i).copied().unwrap_or((0, 0));
        RECT {
            left: x,
            top: y,
            right: x + self.grid.cell_w,
            bottom: y + self.grid.cell_h,
        }
    }

    /// Topmost icon under the point (later entries are drawn on top).
    fn hit_test(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.entries.len().min(self.positions.len()))
            .rev()
            .find(|i| self.rect_of(*i).contains(x, y))
    }

    fn selected_indices(&self) -> Vec<usize> {
        (0..self.entries.len()).filter(|i| self.selected.get(*i).copied().unwrap_or(false)).collect()
    }

    fn clear_selection(&mut self) {
        self.selected.iter_mut().for_each(|s| *s = false);
    }
    fn clear_background_selection(&mut self) {
        self.clear_selection();
        self.focus = None;
        self.anchor = None;
    }


    fn select_only(&mut self, i: usize) {
        self.clear_selection();
        if let Some(s) = self.selected.get_mut(i) {
            *s = true;
        }
        self.focus = Some(i);
        self.anchor = Some(i);
    }

    fn recycle_index(&self) -> Option<usize> {
        self.entries.iter().position(|e| e.target == DesktopTarget::RecycleBin)
    }

    fn recompute_grid(&mut self) {
        let safe = is_safe_mode_metric(unsafe { GetSystemMetrics(SM_CLEANBOOT) });
        self.grid = compute_grid(
            (self.origin_x, self.origin_y),
            self.screen_w,
            self.screen_h,
            self.dpi,
            self.size_mode(),
            safe,
        );
    }

    /// Recomputes positions from the persisted layout. Returns `true` if the layout changed and
    /// must be saved.
    fn relayout(&mut self, record: Record) -> bool {
        self.recompute_grid();
        let keys = self.keys();
        self.selected.resize(self.entries.len(), false);
        self.positions = desktop_layout::arrange(
            &keys,
            &self.layout.positions,
            &self.grid,
            self.dpi,
            self.layout.auto_arrange,
            self.layout.snap_to_grid,
        );
        if !self.whole {
            return record == Record::All;
        }
        match record {
            Record::NewOnly => desktop_layout::record_new(
                &mut self.layout.positions,
                &keys,
                &self.positions,
                &self.grid,
                self.dpi,
            ),
            Record::All => {
                self.record_all(&keys);
                true
            }
        }
    }

    /// Re-flows every icon column-major in the current entry (sort) order (Win7 "排序方式").
    fn reflow_all(&mut self) {
        self.recompute_grid();
        let keys = self.keys();
        self.selected.resize(self.entries.len(), false);
        self.positions = desktop_layout::reflow_sequential(keys.len(), &self.grid);
        self.record_all(&keys);
    }

    /// Remembers where every icon is now, and forgets the places of those that are gone.
    fn record_all(&mut self, keys: &[String]) {
        desktop_layout::record_all(
            &mut self.layout.positions,
            keys,
            &self.positions,
            &self.grid,
            self.dpi,
            self.whole,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Record {
    NewOnly,
    All,
}

thread_local! {
    static DESKTOP: RefCell<Option<DesktopState>> = const { RefCell::new(None) };
    static REFRESH_BUSY: Cell<bool> = const { Cell::new(false) };
    static REFRESH_AGAIN: Cell<bool> = const { Cell::new(false) };
    static WATCH_TICKS: Cell<u32> = const { Cell::new(0) };
    static RECYCLE_MENU: Cell<super::ffi::HMENU> = const { Cell::new(null_mut()) };
}

static DESKTOP_HWND: AtomicUsize = AtomicUsize::new(0);
// 0 idle, 1 reading, 2 one follow-up read is pending. Never lose an
// invalidation if a delete completes during a slow query of another drive.
static RECYCLE_READ: AtomicUsize = AtomicUsize::new(0);
static RECYCLE_EMPTYING: AtomicBool = AtomicBool::new(false);
static LAYOUT_SAVE_GEN: AtomicU64 = AtomicU64::new(0);
static LAYOUT_SAVE_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

fn with_state<R>(f: impl FnOnce(&DesktopState) -> R) -> Option<R> {
    DESKTOP.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(f)))
}

fn with_state_mut<R>(f: impl FnOnce(&mut DesktopState) -> R) -> Option<R> {
    DESKTOP.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

pub(super) fn desktop_hwnd() -> HWND {
    DESKTOP_HWND.load(Ordering::Acquire) as HWND
}

/// The inbox runtime may own GetShellWindow. Keep the Arke desktop below
/// ordinary application windows without activating it or resizing it.
pub(super) fn lower_desktop() {
    let hwnd = desktop_hwnd();
    if !hwnd.is_null() {
        // SAFETY: the shell thread owns the live Progman. No borrowed state
        // survives SetWindowPos's synchronous WM_WINDOWPOSCHANGING callback.
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

fn post_self(msg: u32, w: WPARAM, l: LPARAM) {
    let h = desktop_hwnd();
    if !h.is_null() {
        unsafe {
            let _ = PostMessageW(h, msg, w, l);
        }
    }
}

fn invalidate() {
    let h = desktop_hwnd();
    if !h.is_null() {
        unsafe {
            let _ = InvalidateRect(h, null(), 0);
        }
    }
}

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

fn system_root() -> String {
    std::env::var("SystemRoot")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| r"C:\Windows".to_owned())
}

fn system32(file: &str) -> PathBuf {
    PathBuf::from(system_root()).join("System32").join(file)
}

fn user_desktop_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    #[cfg(test)]
    if let Some(folder) = tests::SHOWN.with_borrow(Clone::clone) {
        return folder;
    }
    DIR.get_or_init(desktop_shortcut::desktop_dir).clone()
}

fn public_desktop_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Ok(pw) = unsafe { SHGetKnownFolderPath(&FOLDERID_PublicDesktop, KF_FLAG_DEFAULT, None) } {
            let s = unsafe { pw.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(pw.0.cast_const().cast())) };
            if !s.trim().is_empty() {
                return PathBuf::from(s);
            }
        }
        std::env::var("PUBLIC")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map_or_else(|| PathBuf::from(r"C:\Users\Public\Desktop"), |p| PathBuf::from(p).join("Desktop"))
    })
    .clone()
}

fn desktop_dirs() -> [PathBuf; 2] {
    [user_desktop_dir(), public_desktop_dir()]
}

fn is_hidden_desktop_name(fname: &str) -> bool {
    fname.eq_ignore_ascii_case("desktop.ini")
}

/// Order-independent fingerprint of the desktop folders: detects create / delete / rename /
/// overwrite (mtime or size) of any entry, not just directory-mtime changes.
pub(crate) fn fingerprint_dirs(dirs: &[PathBuf]) -> DirFingerprint {
    let mut fp = DirFingerprint::default();
    for (di, dir) in dirs.iter().enumerate() {
        if let Ok(m) = std::fs::metadata(dir).and_then(|m| m.modified()) {
            fp.max_mtime = Some(fp.max_mtime.map_or(m, |x| x.max(m)));
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if is_hidden_desktop_name(&name) {
                continue;
            }
            let meta = entry.metadata().ok();
            let mut h = std::collections::hash_map::DefaultHasher::new();
            di.hash(&mut h);
            name.hash(&mut h);
            if let Some(m) = &meta {
                m.len().hash(&mut h);
                m.is_dir().hash(&mut h);
                if let Ok(t) = m.modified() {
                    fp.max_mtime = Some(fp.max_mtime.map_or(t, |x| x.max(t)));
                }
            }
            fp.count += 1;
            fp.name_hash = fp.name_hash.wrapping_add(h.finish());
        }
    }
    fp
}

fn is_classic_icon_visible(guid: &str) -> bool {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel";
    reg_read_dword(HKEY_CURRENT_USER, KEY, guid).unwrap_or(0) == 0
}

/// Splits `"path,index"` icon locations (`%SystemRoot%\System32\imageres.dll,-55`).
pub(crate) fn parse_icon_location(raw: &str) -> (String, i32) {
    let t = raw.trim();
    if let Some((p, i)) = t.rsplit_once(',')
        && let Ok(idx) = i.trim().parse::<i32>()
    {
        return (p.trim().trim_matches('"').to_owned(), idx);
    }
    (t.trim_matches('"').to_owned(), 0)
}

/// Extract a resource directly. Resolving the shell namespace to get an icon
/// can enter Windows' interactive repair path before any user gesture.
fn recycle_bin_icon(full: Option<bool>) -> HICON {
    let full = full.unwrap_or(false);
    let value = if full { "Full" } else { "Empty" };
    let cu = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{GUID_RECYCLE_BIN}\DefaultIcon");
    let lm = format!(r"SOFTWARE\Classes\CLSID\{GUID_RECYCLE_BIN}\DefaultIcon");
    let spec = reg_read_string(HKEY_CURRENT_USER, &cu, value)
        .filter(|v| !v.trim().is_empty())
        .or_else(|| reg_read_string(HKEY_LOCAL_MACHINE, &lm, value).filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| {
            format!(r"{}\System32\imageres.dll,{}", system_root(), if full { -54 } else { -55 })
        });
    let (path, idx) = parse_icon_location(&super::ffi::expand_env_strings(&spec));
    let wp = wide(&path);
    let mut large: HICON = null_mut();
    let hr = unsafe { SHDefExtractIconW(wp.as_ptr(), idx, 0, &mut large, null_mut(), 48) };
    if hr == 0 && !large.is_null() {
        large
    } else {
        if !large.is_null() {
            unsafe {
                let _ = DestroyIcon(large);
            }
        }
        // Keep this independent of the virtual folder even if the configured
        // icon no longer exists. Use only the inbox icon library as a fallback.
        let local = wide(&format!(r"{}\System32\imageres.dll", system_root()));
        let mut icon = null_mut();
        // SAFETY: the UTF-16 library path and output handle outlive the call.
        unsafe {
            let _ = SHDefExtractIconW(
                local.as_ptr(), if full { -54 } else { -55 }, 0, &mut icon, null_mut(), 48,
            );
        }
        icon
    }
}

/// The icons of the system that are switched on, in the order of ExtremeOpt v3 and without
/// shortcut arrows. They are all on this computer. Calls shell APIs that may pump messages: NEVER
/// call with a `DESKTOP` borrow held.
fn system_entries(recycle_full: Option<bool>) -> Vec<DesktopEntry> {
    let mut out = Vec::new();
    let uname = current_username();
    let uprof = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Administrator".into());

    if is_classic_icon_visible(GUID_USER_FILES) {
        out.push(DesktopEntry {
            key: GUID_USER_FILES.to_uppercase(),
            label: uname,
            target: DesktopTarget::UserFolder(uprof),
            icon: get_csidl_icon(CSIDL_PROFILE, true) as usize,
        });
    }
    if is_classic_icon_visible(GUID_THIS_PC) {
        out.push(DesktopEntry {
            key: GUID_THIS_PC.to_uppercase(),
            label: l10n::tr("place.this_pc").into(),
            target: DesktopTarget::ThisPc,
            icon: get_csidl_icon(CSIDL_DRIVES, true) as usize,
        });
    }
    if is_classic_icon_visible(GUID_NETWORK) {
        out.push(DesktopEntry {
            key: GUID_NETWORK.to_uppercase(),
            label: l10n::tr("place.network").into(),
            target: DesktopTarget::Network,
            icon: get_csidl_icon(CSIDL_NETWORK, true) as usize,
        });
    }
    if is_classic_icon_visible(GUID_RECYCLE_BIN) {
        out.push(DesktopEntry {
            key: GUID_RECYCLE_BIN.to_uppercase(),
            label: l10n::tr("place.recycle_bin").into(),
            target: DesktopTarget::RecycleBin,
            icon: recycle_bin_icon(recycle_full) as usize,
        });
    }
    if is_classic_icon_visible(GUID_CONTROL_PANEL) {
        out.push(DesktopEntry {
            key: GUID_CONTROL_PANEL.to_uppercase(),
            label: l10n::tr("place.control_panel").into(),
            target: DesktopTarget::ControlPanel,
            icon: get_csidl_icon(CSIDL_CONTROLS, true) as usize,
        });
    }

    out
}

/// Builds all desktop entries: the system's icons, then the files and folders of the user's and
/// the public desktop. Calls shell APIs that may pump messages: NEVER call with a `DESKTOP` borrow
/// held.
fn scan_desktop_entries(sort_mode: SortMode, recycle_full: Option<bool>) -> Vec<DesktopEntry> {
    let mut out = system_entries(recycle_full);
    use std::os::windows::fs::MetadataExt;
    let view = super::folder_options::View::current();
    let mut fs_items: Vec<(String, PathBuf, bool, SystemTime)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for dir in desktop_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().into_owned();
            if is_hidden_desktop_name(&fname)
                || (fname.starts_with('.') && !view.show_dot_files())
                || !seen.insert(desktop_layout::file_key(&p))
            {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !view.visible(meta.file_attributes()) { continue; }
            let is_dir = meta.is_dir();
            let path_s = p.to_string_lossy();
            let label = get_shell_display_name(&path_s).unwrap_or_else(|| {
                if !is_dir
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| {
                            e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("url")
                        })
                {
                    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
                } else {
                    fname
                }
            });
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            fs_items.push((view.label(&p, is_dir, label), p, is_dir, mtime));
        }
    }
    match sort_mode {
        SortMode::Name => fs_items.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase())),
        SortMode::Kind => fs_items.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))),
        SortMode::Modified => fs_items.sort_by(|a, b| b.3.cmp(&a.3)),
    }
    for (label, p, is_dir, _) in fs_items {
        let icon = get_path_icon(&p.to_string_lossy(), is_dir, true);
        out.push(DesktopEntry {
            key: desktop_layout::file_key(&p),
            label,
            target: if is_dir { DesktopTarget::Dir(p) } else { DesktopTarget::File(p) },
            icon: icon as usize,
        });
    }
    out
}

// ─── Wallpaper ──────────────────────────────────────────────────────────────────────────────────

const DEFAULT_WALLPAPER: &str = r"C:\Windows\Web\Wallpaper\Windows\img0.jpg";

/// Pure decision: `None` (value missing = fresh profile) -> default image; present but empty, or
/// pointing to a missing file -> "" (solid colour).
pub(crate) fn wallpaper_from_value(value: Option<&str>, exists: impl Fn(&Path) -> bool, default_img: &str) -> String {
    match value {
        None => {
            if exists(Path::new(default_img)) {
                default_img.to_owned()
            } else {
                String::new()
            }
        }
        Some(v) => {
            let t = v.trim().trim_matches('"');
            if t.is_empty() || !exists(Path::new(t)) {
                String::new()
            } else {
                t.to_owned()
            }
        }
    }
}

/// Byte size of a registry value, `None` if the value (or key) does not exist.
fn reg_value_size(root: HKEY, subkey: &str, name: &str) -> Option<u32> {
    let sub = wide(subkey);
    let val = wide(name);
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }
    let mut ty = 0u32;
    let mut cb = 0u32;
    let rc = unsafe { RegQueryValueExW(hkey, val.as_ptr(), null_mut(), &mut ty, null_mut(), &mut cb) };
    unsafe { RegCloseKey(hkey) };
    (rc == 0).then_some(cb)
}

fn read_wallpaper_value() -> Option<String> {
    let cb = reg_value_size(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallPaper")?;
    if cb < 4 {
        return Some(String::new());
    }
    Some(reg_read_string(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallPaper").unwrap_or_default())
}

/// Active wallpaper image path; `""` means solid-colour mode.
pub(super) fn resolve_wallpaper_path() -> String {
    let value = read_wallpaper_value();
    wallpaper_from_value(value.as_deref(), Path::is_file, DEFAULT_WALLPAPER)
}

/// Parses `HKCU\Control Panel\Colors\Background` ("R G B") into a `COLORREF`.
pub(crate) fn parse_rgb_triplet(s: &str) -> Option<u32> {
    let mut it = s.split_whitespace().map(|p| p.parse::<u8>());
    let r = it.next()?.ok()?;
    let g = it.next()?.ok()?;
    let b = it.next()?.ok()?;
    if it.next().is_some() {
        return None;
    }
    Some(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

/// `COLORREF` -> "R G B".
pub(crate) fn format_rgb_triplet(colorref: u32) -> String {
    format!("{} {} {}", colorref & 0xFF, (colorref >> 8) & 0xFF, (colorref >> 16) & 0xFF)
}

/// Solid desktop colour: `Colors\Background`, fallback `GetSysColor(COLOR_DESKTOP)`.
pub(super) fn desktop_background_color() -> u32 {
    reg_read_string(HKEY_CURRENT_USER, r"Control Panel\Colors", "Background")
        .as_deref()
        .and_then(parse_rgb_triplet)
        .unwrap_or_else(|| unsafe { GetSysColor(COLOR_DESKTOP) } & 0x00FF_FFFF)
}

pub(super) fn current_wallpaper_style() -> WpStyle {
    let style = reg_read_string(HKEY_CURRENT_USER, r"Control Panel\Desktop", "WallpaperStyle");
    let tile = reg_read_string(HKEY_CURRENT_USER, r"Control Panel\Desktop", "TileWallpaper");
    WpStyle::from_registry(style.as_deref(), tile.as_deref())
}

/// The wallpaper as the settings want it, or what can stand in for it. A file on a server is only
/// asked for when this thread `waits`.
fn wallpaper_spec(waits: bool) -> WallpaperSpec {
    let path = wallpaper::picture(
        read_wallpaper_value().as_deref(),
        waits,
        crate::platform::windows::is_network_path,
        Path::is_file,
        transcoded_wallpaper_dest().as_deref(),
    );
    let mtime = if path.is_empty() {
        None
    } else {
        std::fs::metadata(&path).and_then(|m| m.modified()).ok()
    };
    WallpaperSpec {
        path,
        mtime,
        style: current_wallpaper_style(),
        bg: desktop_background_color(),
    }
}

fn transcoded_wallpaper_dest() -> Option<PathBuf> {
    if let Ok(appdata) = std::env::var("APPDATA")
        && !appdata.trim().is_empty()
    {
        return Some(
            PathBuf::from(appdata.trim())
                .join(r"Microsoft\Windows\Themes\TranscodedWallpaper"),
        );
    }
    if let Ok(uprof) = std::env::var("USERPROFILE")
        && !uprof.trim().is_empty()
    {
        return Some(
            PathBuf::from(uprof.trim())
                .join(r"AppData\Roaming\Microsoft\Windows\Themes\TranscodedWallpaper"),
        );
    }
    None
}

/// Copies or JPEG-encodes `src` into `dst` (`%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper`)
/// whenever `dst` is missing, empty, older than `src`, or `force` is `true`, so Windows
/// `Settings -> System` hero monitor preview always displays the active wallpaper instead of a black box.
fn sync_transcoded_wallpaper_file(src: &Path, dst: &Path, force: bool) -> bool {
    if src == dst {
        return true;
    }
    let Ok(src_meta) = std::fs::metadata(src) else {
        return false;
    };
    if !src_meta.is_file() || src_meta.len() == 0 {
        return false;
    }
    if !force
        && let Ok(dst_meta) = std::fs::metadata(dst)
        && dst_meta.is_file()
        && dst_meta.len() > 0
    {
        let fresh = match (src_meta.modified(), dst_meta.modified()) {
            (Ok(s_t), Ok(d_t)) => d_t >= s_t,
            _ => true,
        };
        if fresh {
            return true;
        }
    }
    let Some(parent) = dst.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let tmp = parent.join("TranscodedWallpaper.s2ctmp");
    let is_jpeg = src
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let wrote = if is_jpeg {
        std::fs::copy(src, &tmp).is_ok()
    } else if let Ok(img) = image::open(src) {
        let rgb = img.to_rgb8();
        rgb.save_with_format(&tmp, image::ImageFormat::Jpeg).is_ok()
    } else {
        std::fs::copy(src, &tmp).is_ok()
    };
    if !wrote {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    if std::fs::rename(&tmp, dst).is_err() {
        let _ = std::fs::remove_file(dst);
        if std::fs::rename(&tmp, dst).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return false;
        }
    }
    true
}

pub(super) fn sync_transcoded_wallpaper_async(wp_path: &str, force: bool) {
    let trimmed = wp_path.trim();
    if trimmed.is_empty() {
        return;
    }
    let Some(dst) = transcoded_wallpaper_dest() else {
        return;
    };
    let src = PathBuf::from(trimmed);
    let _ = std::thread::Builder::new()
        .name("s2c-transcoded-wp".into())
        .spawn(move || {
            let _ = sync_transcoded_wallpaper_file(&src, &dst, force);
        });
}

/// Copies `src` (clipped to `clip` and the canvas) onto a BGRA canvas at `(x0, y0)`, blending
/// translucent source pixels over what is already there.
fn blit_rgba(dst: &mut [u8], dw: i32, dh: i32, src: &image::RgbaImage, x0: i32, y0: i32, clip: (i32, i32, i32, i32)) {
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let l = x0.max(clip.0).max(0);
    let t = y0.max(clip.1).max(0);
    let r = (x0 + sw).min(clip.2).min(dw);
    let b = (y0 + sh).min(clip.3).min(dh);
    if l >= r || t >= b {
        return;
    }
    let raw = src.as_raw();
    for y in t..b {
        let sy = y - y0;
        for x in l..r {
            let sx = x - x0;
            let si = ((sy * sw + sx) * 4) as usize;
            let di = ((y * dw + x) * 4) as usize;
            let a = u32::from(raw[si + 3]);
            if a == 255 {
                dst[di] = raw[si + 2];
                dst[di + 1] = raw[si + 1];
                dst[di + 2] = raw[si];
            } else if a > 0 {
                let mix = |s: u8, d: u8| ((u32::from(s) * a + u32::from(d) * (255 - a)) / 255) as u8;
                dst[di] = mix(raw[si + 2], dst[di]);
                dst[di + 1] = mix(raw[si + 1], dst[di + 1]);
                dst[di + 2] = mix(raw[si], dst[di + 2]);
            }
        }
    }
}

fn resize_rgba(img: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    if img.width() == w && img.height() == h {
        return img.clone();
    }
    image::imageops::resize(img, w.max(1), h.max(1), image::imageops::FilterType::Triangle)
}

/// Composes the desktop background (top-down BGRA) honouring `WallpaperStyle`: fill / fit /
/// stretch / tile / center per monitor, span across the whole canvas, `bg` (COLORREF) around
/// fit/center and for solid-colour mode (`img == None`).
pub(crate) fn compose_wallpaper(
    img: Option<&image::RgbaImage>,
    style: WpStyle,
    bg: u32,
    w: u32,
    h: u32,
    monitors: &[(i32, i32, i32, i32)],
) -> Vec<u8> {
    let (cw, ch) = (w.max(1) as i32, h.max(1) as i32);
    let px = [((bg >> 16) & 0xFF) as u8, ((bg >> 8) & 0xFF) as u8, (bg & 0xFF) as u8, 255];
    let mut dst = vec![0u8; (cw * ch * 4) as usize];
    for p in dst.chunks_exact_mut(4) {
        p.copy_from_slice(&px);
    }
    let Some(img) = img else {
        return dst;
    };
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    if iw == 0 || ih == 0 {
        return dst;
    }
    let full = (0, 0, cw, ch);
    let mons: Vec<(i32, i32, i32, i32)> = if style == WpStyle::Span || monitors.is_empty() {
        vec![full]
    } else {
        monitors.to_vec()
    };
    for m in mons {
        let m = (m.0.max(0), m.1.max(0), m.2.min(cw), m.3.min(ch));
        let (mw, mh) = (m.2 - m.0, m.3 - m.1);
        if mw <= 0 || mh <= 0 {
            continue;
        }
        match style {
            WpStyle::Fill | WpStyle::Span => {
                let scale = (f64::from(mw) / f64::from(iw)).max(f64::from(mh) / f64::from(ih));
                let nw = (f64::from(iw) * scale).ceil().max(1.0) as i32;
                let nh = (f64::from(ih) * scale).ceil().max(1.0) as i32;
                let r = resize_rgba(img, nw as u32, nh as u32);
                blit_rgba(&mut dst, cw, ch, &r, m.0 + (mw - nw) / 2, m.1 + (mh - nh) / 2, m);
            }
            WpStyle::Fit => {
                let scale = (f64::from(mw) / f64::from(iw)).min(f64::from(mh) / f64::from(ih));
                let nw = (f64::from(iw) * scale).round().max(1.0) as i32;
                let nh = (f64::from(ih) * scale).round().max(1.0) as i32;
                let r = resize_rgba(img, nw as u32, nh as u32);
                blit_rgba(&mut dst, cw, ch, &r, m.0 + (mw - nw) / 2, m.1 + (mh - nh) / 2, m);
            }
            WpStyle::Stretch => {
                let r = resize_rgba(img, mw as u32, mh as u32);
                blit_rgba(&mut dst, cw, ch, &r, m.0, m.1, m);
            }
            WpStyle::Center => {
                blit_rgba(&mut dst, cw, ch, img, m.0 + (mw - iw) / 2, m.1 + (mh - ih) / 2, m);
            }
            WpStyle::Tile => {
                let mut ty = 0;
                while ty < mh {
                    let mut tx = 0;
                    while tx < mw {
                        blit_rgba(&mut dst, cw, ch, img, m.0 + tx, m.1 + ty, m);
                        tx += iw;
                    }
                    ty += ih;
                }
            }
        }
    }
    dst
}

/// Wraps a top-down BGRA buffer into a 32-bit DIB section.
fn bitmap_from_bgra(w: i32, h: i32, buf: &[u8]) -> HBITMAP {
    if w <= 0 || h <= 0 || buf.len() < (w * h * 4) as usize {
        return null_mut();
    }
    let bmi = BITMAPINFO {
        bmi_header: BITMAPINFOHEADER {
            bi_size: size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: w,
            bi_height: -h, // top-down DIB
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
    let hbmp = unsafe { CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if hbmp.is_null() || bits.is_null() {
        if !hbmp.is_null() {
            unsafe {
                let _ = DeleteObject(hbmp);
            }
        }
        return null_mut();
    }
    let n = (w * h * 4) as usize;
    unsafe { std::ptr::copy_nonoverlapping(buf.as_ptr(), bits.cast::<u8>(), n) };
    hbmp
}

/// Decodes + composes the wallpaper into an `HBITMAP`; `null` for solid-colour mode.
/// Pure CPU + GDI object creation (no message pumping); safe on any thread.
fn build_wallpaper_bitmap(spec: &WallpaperSpec, w: i32, h: i32, monitors: &[(i32, i32, i32, i32)]) -> HBITMAP {
    if spec.path.is_empty() {
        return null_mut();
    }
    let img = image::open(&spec.path).ok().map(|i| i.to_rgba8());
    let w = w.max(64);
    let h = h.max(64);
    let buf = compose_wallpaper(img.as_ref(), spec.style, spec.bg, w as u32, h as u32, monitors);
    bitmap_from_bgra(w, h, &buf)
}

unsafe extern "system" fn enum_monitor_cb(_hm: *mut c_void, _hdc: *mut c_void, rc: *mut RECT, l: LPARAM) -> i32 {
    if !rc.is_null() && l != 0 {
        let v = unsafe { &mut *(l as *mut Vec<RECT>) };
        v.push(unsafe { *rc });
    }
    1
}

/// Monitor rectangles relative to the window's virtual-screen origin.
fn monitor_rects(origin: (i32, i32), w: i32, h: i32) -> Vec<(i32, i32, i32, i32)> {
    let mut v: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(null_mut(), null(), enum_monitor_cb, (&raw mut v) as LPARAM);
    }
    let out: Vec<(i32, i32, i32, i32)> = v
        .into_iter()
        .map(|r| (r.left - origin.0, r.top - origin.1, r.right - origin.0, r.bottom - origin.1))
        .filter(|r| r.2 > r.0 && r.3 > r.1)
        .collect();
    if out.is_empty() { vec![(0, 0, w, h)] } else { out }
}

enum WallpaperAction {
    Solid(HBITMAP),
    Build {
        hwnd: usize,
        gen_id: u64,
        spec: WallpaperSpec,
        origin: (i32, i32),
        w: i32,
        h: i32,
    },
}

/// The wallpaper was looked at. If it changed (or in any case after a change of the screen), the
/// background is rebuilt on a worker thread. Never decodes images under a borrow.
fn on_wallpaper_seen() {
    let Some((spec, force)) = wallpaper::seen() else {
        return;
    };
    let action = with_state_mut(|st| {
        if !force && (st.wp_spec == spec || st.wp_pending.as_ref() == Some(&spec)) {
            return None;
        }
        st.wp_gen += 1;
        if spec.path.is_empty() {
            st.wp_spec = spec.clone();
            st.wp_pending = None;
            Some(WallpaperAction::Solid(std::mem::replace(&mut st.wallpaper_bmp, null_mut())))
        } else {
            st.wp_pending = Some(spec.clone());
            Some(WallpaperAction::Build {
                hwnd: st.hwnd as usize,
                gen_id: st.wp_gen,
                spec: spec.clone(),
                origin: (st.origin_x, st.origin_y),
                w: st.screen_w,
                h: st.screen_h,
            })
        }
    });
    match action {
        // Busy: another look brings it again.
        None => wallpaper::look(force),
        Some(None) => {}
        Some(Some(WallpaperAction::Solid(old))) => {
            if !old.is_null() {
                unsafe {
                    let _ = DeleteObject(old);
                }
            }
            invalidate();
        }
        Some(Some(WallpaperAction::Build { hwnd, gen_id, spec, origin, w, h })) => {
            sync_transcoded_wallpaper_async(&spec.path, force);
            let monitors = monitor_rects(origin, w, h);
            let spawned = std::thread::Builder::new()
                .name("s2c-wallpaper-build".into())
                .spawn(move || {
                    let hbmp = build_wallpaper_bitmap(&spec, w, h, &monitors);
                    let posted = unsafe {
                        PostMessageW(hwnd as HWND, WM_S2C_WALLPAPER_READY, gen_id as WPARAM, hbmp as LPARAM)
                    } != 0;
                    if !posted && !hbmp.is_null() {
                        unsafe {
                            let _ = DeleteObject(hbmp);
                        }
                    }
                });
            if spawned.is_err() {
                let _ = with_state_mut(|st| st.wp_pending = None);
            }
        }
    }
}

fn on_wallpaper_ready(hwnd: HWND, w: WPARAM, l: LPARAM) {
    let gen_id = w as u64;
    let hbmp = l as HBITMAP;
    let result = DESKTOP.with(|c| match c.try_borrow_mut() {
        Ok(mut b) => match b.as_mut() {
            Some(st) if st.wp_gen == gen_id => {
                let old = std::mem::replace(&mut st.wallpaper_bmp, hbmp);
                if let Some(p) = st.wp_pending.take() {
                    st.wp_spec = p;
                }
                Some(old)
            }
            _ => Some(hbmp), // stale generation / desktop gone
        },
        Err(_) => None,
    });
    match result {
        Some(stale) => {
            if !stale.is_null() {
                unsafe {
                    let _ = DeleteObject(stale);
                }
            }
            invalidate();
        }
        None => unsafe {
            // Busy: retry from the message loop.
            let _ = PostMessageW(hwnd, WM_S2C_WALLPAPER_READY, w, l);
        },
    }
}

// ─── Layout persistence ─────────────────────────────────────────────────────────────────────────

/// `%LOCALAPPDATA%\S2C\desktop_icons_live.json`: the icons currently on screen (QA / VM gates).
pub fn live_snapshot_path() -> Option<PathBuf> {
    desktop_layout::default_layout_path().map(|p| p.with_file_name("desktop_icons_live.json"))
}

/// JSON of what is on screen right now; coordinates are screen pixels.
fn live_snapshot_json(st: &DesktopState) -> String {
    let g = &st.grid;
    let icons: Vec<serde_json::Value> = st
        .entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let (x, y) = st.positions.get(i).copied().unwrap_or((0, 0));
            let cell = g.nearest_cell((x, y));
            serde_json::json!({
                "key": e.key,
                "label": e.label,
                "x": x + st.origin_x,
                "y": y + st.origin_y,
                "w": g.cell_w,
                "h": g.cell_h,
                "col": cell.0,
                "row": cell.1,
                "selected": st.selected.get(i).copied().unwrap_or(false),
            })
        })
        .collect();
    serde_json::json!({
        "version": 1,
        "pid": std::process::id(),
        "count": st.entries.len(),
        "dpi": st.dpi,
        "auto_arrange": st.layout.auto_arrange,
        "snap_to_grid": st.layout.snap_to_grid,
        "icon_size": st.layout.icon_size,
        "sort": st.layout.sort,
        "wallpaper": st.wp_spec.path,
        "background_rgb": format_rgb_triplet(st.wp_spec.bg),
        "work_areas": g.work_areas().map(|(l,t,r,b)| [
            l + st.origin_x, t + st.origin_y, r + st.origin_x, b + st.origin_y
        ]).collect::<Vec<_>>(),
        "work_area": [
            g.area_left + st.origin_x,
            g.area_top + st.origin_y,
            g.area_right + st.origin_x,
            g.area_bottom + st.origin_y,
        ],
        "icons": icons,
    })
    .to_string()
}

static LIVE_SAVE_GEN: AtomicU64 = AtomicU64::new(0);

/// Writes the live snapshot on a worker thread; only the newest snapshot wins.
fn write_live_snapshot_async(json: String) {
    let Some(path) = live_snapshot_path() else {
        return;
    };
    let gen_id = LIVE_SAVE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = std::thread::Builder::new().name("s2c-desktop-live".into()).spawn(move || {
        let _guard = LAYOUT_SAVE_LOCK.lock();
        if LIVE_SAVE_GEN.load(Ordering::Acquire) != gen_id {
            return;
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json.as_bytes()).is_ok() && std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::rename(&tmp, &path);
        }
    });
}

/// Persists outside the borrow: optional layout + the live snapshot.
fn commit(layout: Option<LayoutFile>, live: Option<String>) {
    if let Some(lf) = layout {
        save_layout_async(lf);
    }
    if let Some(j) = live {
        write_live_snapshot_async(j);
    }
}

/// Saves the layout on a worker thread; only the newest snapshot wins.
fn save_layout_async(lf: LayoutFile) {
    let gen_id = LAYOUT_SAVE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    let _ = std::thread::Builder::new().name("s2c-desktop-layout".into()).spawn(move || {
        let _guard = LAYOUT_SAVE_LOCK.lock();
        if LAYOUT_SAVE_GEN.load(Ordering::Acquire) != gen_id {
            return;
        }
        if let Err(e) = desktop_layout::save(&lf) {
            log::warn!("s2c-desktop: saving icon layout failed: {e}");
        }
    });
}

/// EnumDisplayMonitors reports full screen bounds. Only the per-monitor work
/// area is suitable for icons because another appbar can occupy any edge.
unsafe extern "system" fn secondary_work_area(
    raw: *mut c_void, _dc: *mut c_void, _rect: *mut RECT, data: LPARAM,
) -> i32 {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
    if raw.is_null() || data == 0 {
        return 1;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: monitor and stack output are live for the synchronous callback.
    if unsafe { GetMonitorInfoW(HMONITOR(raw), &raw mut info) }.as_bool()
        && info.dwFlags & 1 == 0
    {
        let rc = info.rcWork;
        // SAFETY: compute_grid passes this stack Vec only for the duration
        // of EnumDisplayMonitors. There is no allocation in the callback.
        let areas = unsafe { &mut *(data as *mut Vec<(i32,i32,i32,i32)>) };
        if rc.right > rc.left && rc.bottom > rc.top && areas.len() < areas.capacity() {
            areas.push((rc.left,rc.top,rc.right,rc.bottom));
        }
    }
    1
}

fn compute_grid(origin: (i32, i32), w: i32, h: i32, dpi: i32, size: IconSizeMode, safe: bool) -> Grid {
    let mut wa = RECT::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) } != 0
        && wa.right > wa.left
        && wa.bottom > wa.top;
    let area = if ok {
        (wa.left - origin.0, wa.top - origin.1, wa.right - origin.0, wa.bottom - origin.1)
    } else {
        (0, 0, w, h - s(dpi, 44))
    };
    let (cw, chh, _) = size.dims();
    let make = |bounds| Grid::new(
        bounds,
        (s(dpi, 12), if safe { s(dpi, 36) } else { s(dpi, 12) }),
        (s(dpi, cw), s(dpi, chh)),
        (s(dpi, 8), s(dpi, 6)),
        if safe { s(dpi, 28) } else { 0 },
    );
    let mut grid = make(area);
    if ok {
        let mut extra: Vec<(i32,i32,i32,i32)> = Vec::with_capacity(64);
        // SAFETY: the callback only borrows the vector during this call.
        unsafe {
            let _ = EnumDisplayMonitors(null_mut(), null(), secondary_work_area, (&raw mut extra) as LPARAM);
        }
        extra.sort_unstable();
        for (l,t,r,b) in extra {
            grid.add_monitor(&make((l-origin.0,t-origin.1,r-origin.0,b-origin.1)));
        }
    }
    grid
}

// ─── Window lifecycle / refresh ─────────────────────────────────────────────────────────────────

pub fn create_desktop_window() -> HWND {
    let started = std::time::Instant::now();
    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("Progman");
    let title = wide("Program Manager");
    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: 0x0008, // CS_DBLCLKS
        lpfn_wnd_proc: Some(progman_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: null_mut(),
        h_cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: null_mut(),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(unsafe { GetSystemMetrics(SM_CXSCREEN) }).max(800);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(unsafe { GetSystemMetrics(SM_CYSCREEN) }).max(600);

    // Let the inbox runtime finish publishing its COM server while preparing
    // assets. No visible Progman or shell ownership is needed to read them.
    let layout = desktop_layout::load();
    let spec = wallpaper_spec(false);
    sync_transcoded_wallpaper_async(&spec.path, false);
    let monitors = monitor_rects((vx, vy), vw, vh);
    let wp_bmp = build_wallpaper_bitmap(&spec, vw, vh, &monitors);
    let wallpaper_ms = started.elapsed().as_millis();
    // Only the icons of the system: a shortcut to a server that is switched off keeps the icon of
    // a file waiting for 20 seconds, and taskbar and Winlogon would wait with it. `show_files`
    // brings the files.
    let entries = system_entries(None);

    log::info!(
        "s2c-boot: desktop prepared wallpaper_ms={wallpaper_ms} total_ms={} icons={} immersive_hr=0x{:08X}",
        started.elapsed().as_millis(), entries.len(), super::immersive::last_start_hr() as u32
    );

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            vx,
            vy,
            vw,
            vh,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        if !wp_bmp.is_null() {
            // SAFETY: the bitmap was not transferred to a desktop state.
            unsafe { let _ = DeleteObject(wp_bmp); }
        }
        return null_mut();
    }
    DESKTOP_HWND.store(hwnd as usize, Ordering::Release);
    let dpi = super::security_cli::live_window_dpi(hwnd);

    super::immersive::hide_runtime_progman();
    super::immersive::publish_desktop(hwnd);

    let mut st = DesktopState {
        hwnd,
        dpi,
        origin_x: vx,
        origin_y: vy,
        screen_w: vw,
        screen_h: vh,
        wallpaper_bmp: wp_bmp,
        wp_spec: spec,
        wp_pending: None,
        wp_gen: 0,
        entries,
        positions: Vec::new(),
        selected: Vec::new(),
        focus: None,
        anchor: None,
        grid: Grid::new((0, 0, vw, vh), (0, 0), (96, 90), (8, 6), 0),
        layout,
        fingerprint: DirFingerprint::default(),
        whole: false,
        mouse: MouseMode::Idle,
        drop_on: None,
        refresh_after_drag: false,
        reflow_pending: false,
        recycle_full: None,
    };
    let save = st.relayout(Record::NewOnly).then(|| st.layout.clone());
    let live = live_snapshot_json(&st);
    DESKTOP.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            *b = Some(st);
        }
    });
    commit(save, Some(live));

    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            vx,
            vy,
            vw,
            vh,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(hwnd);
        let _ = SetTimer(hwnd, TIMER_DESKTOP_WATCH, WATCH_INTERVAL_MS, null());
    }
    spawn_recycle_query();
    drag::listen(hwnd);
    hwnd
}

/// Clears the re-entrancy flag even if a scan panics.
struct RefreshGuard;

impl Drop for RefreshGuard {
    fn drop(&mut self) {
        REFRESH_BUSY.with(|b| b.set(false));
        if REFRESH_AGAIN.with(|a| a.replace(false)) {
            post_self(WM_S2C_DEFERRED_REFRESH, 0, 0);
        }
    }
}

/// Brings the files onto the desktop, which comes up with the system's own icons. For the time
/// when the taskbar is there: from then on nobody waits for them.
pub fn show_files() {
    refresh_entries(false);
    types::watch();
}

/// Full refresh: rescans icons (outside any borrow), re-reads wallpaper settings, re-queries the
/// recycle bin. Safe to call re-entrantly (from taskbar.rs, Settings broadcasts, timers): nested
/// calls are coalesced into one deferred refresh.
pub fn refresh_desktop() {
    refresh_entries(false);
    wallpaper::look(false);
    spawn_recycle_query();
}

/// Rescans desktop entries. `reflow` re-flows every icon in sort order (Win7 "排序方式").
fn refresh_entries(reflow: bool) {
    if super::installation::native_desktop() {
        scan::request(if reflow { scan::Refresh::Reflow } else { scan::Refresh::Update });
        return;
    }
    if REFRESH_BUSY.with(Cell::get) {
        REFRESH_AGAIN.with(|a| a.set(true));
        return;
    }
    enum Snap {
        Go(SortMode, Option<bool>),
        Later,
        Busy,
    }
    let snap = DESKTOP.with(|c| match c.try_borrow_mut() {
        Ok(mut b) => match b.as_mut() {
            None => Snap::Later,
            Some(st) if st.mouse.is_idle() => {
                if reflow {
                    st.reflow_pending = true;
                }
                Snap::Go(st.sort_mode(), st.recycle_full)
            }
            Some(st) => {
                // Never pull icons from under an active drag; rescan right after the drop.
                st.reflow_pending |= reflow;
                st.refresh_after_drag = true;
                Snap::Later
            }
        },
        Err(_) => Snap::Busy,
    });
    let (sort_mode, recycle_full) = match snap {
        Snap::Go(s, r) => (s, r),
        Snap::Later => return,
        Snap::Busy => {
            post_self(WM_S2C_DEFERRED_REFRESH, 0, 0);
            return;
        }
    };
    REFRESH_BUSY.with(|b| b.set(true));
    let _guard = RefreshGuard;

    let entries = scan_desktop_entries(sort_mode, recycle_full);
    let fingerprint = fingerprint_dirs(&desktop_dirs());

    install_entries(entries, fingerprint);
}

/// Applying a completed scan never requires a Shell call. Preserve the
/// user's latest selection and positions, including changes during the scan.
fn install_entries(entries: Vec<DesktopEntry>, fingerprint: DirFingerprint) {
    let mut entries_slot = Some(entries);
    let outcome = with_state_mut(|st| {
        let Some(new_entries) = entries_slot.take() else {
            return (Vec::new(), None, None);
        };
        let selected_keys: HashSet<String> = st
            .selected_indices()
            .into_iter()
            .filter_map(|i| st.entries.get(i).map(|e| e.key.clone()))
            .collect();
        let focus_key = st.focus.and_then(|i| st.entries.get(i).map(|e| e.key.clone()));
        let anchor_key = st.anchor.and_then(|i| st.entries.get(i).map(|e| e.key.clone()));
        let old = std::mem::replace(&mut st.entries, new_entries);
        st.fingerprint = fingerprint;
        st.whole = true;
        st.drop_on = None;
        st.selected = st.entries.iter().map(|e| selected_keys.contains(&e.key)).collect();
        st.focus = focus_key.and_then(|k| st.entries.iter().position(|e| e.key == k));
        st.anchor = anchor_key.and_then(|k| st.entries.iter().position(|e| e.key == k));
        let changed = if std::mem::take(&mut st.reflow_pending) {
            st.reflow_all();
            true
        } else {
            st.relayout(Record::NewOnly)
        };
        (old, changed.then(|| st.layout.clone()), Some(live_snapshot_json(st)))
    });
    if let Some((old, save, live)) = outcome {
        drop(old);
        commit(save, live);
        invalidate();
    } else {
        // A pumped message reentered the shell. Drop the unused scan outside the
        // borrow, and retry from the message loop.
        drop(entries_slot);
        REFRESH_AGAIN.with(|a| a.set(true));
    }
}

pub fn destroy_desktop() {
    scan::stop();
    wallpaper::stop();
    first_menu::cancel();
    file_commands::forget(desktop_hwnd());
    let state = DESKTOP.with(|c| c.try_borrow_mut().ok().and_then(|mut b| b.take()));
    let hwnd = state.as_ref().map(|st| st.hwnd);
    drop(state);
    DESKTOP_HWND.store(0, Ordering::Release);
    if let Some(h) = hwnd
        && !h.is_null()
        && unsafe { IsWindow(h) != 0 }
    {
        drag::stop(h);
        unsafe {
            let _ = KillTimer(h, TIMER_DESKTOP_WATCH);
            let _ = KillTimer(h, TIMER_SETTING_DEBOUNCE);
            let _ = DestroyWindow(h);
        }
    }
}

// ─── Recycle bin ────────────────────────────────────────────────────────────────────────────────

/// Only filesystem observations run on a timer. A previous decline at a
/// native prompt must never be followed by a new interactive shell query.
fn query_recycle_full() -> Option<bool> {
    static ISSUE: parking_lot::Mutex<Option<String>> = parking_lot::Mutex::new(None);
    let observed = arke_platform::windows::recycle::passive_status();
    let mut reported = ISSUE.lock();
    match observed {
        Ok(full) => {
            if reported.take().is_some() {
                log::info!("s2c-desktop: passive recycle status readable again");
            }
            Some(full)
        }
        Err(error) => {
            let message = error.to_string();
            if reported.as_ref() != Some(&message) {
                log::warn!("s2c-desktop: passive recycle status unavailable: {message}");
                *reported = Some(message);
            }
            None
        }
    }
}

fn poll_recycle(tick: u32, changed: bool, known: bool) -> bool {
    changed || tick.is_multiple_of(if known { 3 } else { 60 })
}

/// Offered too while nobody knows: a bin that can't be read is one the user wants to empty.
/// Windows asks before it does anything, and says so when there is nothing.
fn can_empty_recycle(full: Option<bool>) -> bool {
    full != Some(false)
}

/// Queries the recycle bin on a worker thread (it can be slow on big bins) and posts the result.
fn spawn_recycle_query() {
    let hwnd = DESKTOP_HWND.load(Ordering::Acquire);
    if hwnd == 0 { return; }
    let prev = RECYCLE_READ.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
        Some(if n == 0 { 1 } else { 2 })
    });
    if prev != Ok(0) { return; }
    let spawned = std::thread::Builder::new().name("s2c-recycle-query".into()).spawn(move || {
        loop {
            let state = match query_recycle_full() {
                Some(true) => 1,
                Some(false) => 0,
                None => 2,
            };
            if DESKTOP_HWND.load(Ordering::Acquire) != hwnd {
                RECYCLE_READ.store(0, Ordering::Release);
                break;
            }
            unsafe {
                let _ = PostMessageW(hwnd as HWND, WM_S2C_RECYCLE_STATE, state, 0);
            }
            if RECYCLE_READ.compare_exchange(1,0,Ordering::AcqRel,Ordering::Acquire).is_ok(){
                break;
            }
            RECYCLE_READ.store(1, Ordering::Release);
        }
    });
    if let Err(error) = spawned {
        log::warn!("s2c-desktop: cannot start passive recycle reader: {error}");
        RECYCLE_READ.store(0, Ordering::Release);
    }
}

fn on_recycle_state(w: WPARAM) {
    let full = match w {
        0 => Some(false),
        1 => Some(true),
        2 => None,
        _ => return,
    };
    let menu = RECYCLE_MENU.get();
    if !menu.is_null() {
        use windows::Win32::UI::WindowsAndMessaging::{EnableMenuItem, HMENU, MF_ENABLED, MF_GRAYED};
        // SAFETY: only the owner UI thread sets this handle. Its lifetime
        // ends immediately after TrackPopupMenu returns, before DestroyMenu.
        unsafe { let _ = EnableMenuItem(HMENU(menu), 20, if can_empty_recycle(full) {MF_ENABLED} else {MF_GRAYED}); }
    }
    let changed = with_state(|st| st.recycle_full != full && st.recycle_index().is_some())
        .unwrap_or(false);
    let known = with_state(|st| st.recycle_full == full).unwrap_or(true);
    if !changed {
        if !known {
            let _ = with_state_mut(|st| st.recycle_full = full);
        }
        return;
    }
    if super::installation::native_desktop() {
        let _ = with_state_mut(|st| st.recycle_full = full);
        scan::request(scan::Refresh::Update);
        return;
    }
    // Extract the icon outside the borrow, then swap it in.
    let icon = recycle_bin_icon(full);
    let old = with_state_mut(|st| {
        st.recycle_full = full;
        let idx = st.recycle_index()?;
        Some(std::mem::replace(&mut st.entries[idx].icon, icon as usize) as HICON)
    });
    let to_destroy = match old {
        Some(Some(prev)) => prev,
        _ => icon, // state busy / gone: drop the fresh icon
    };
    if !to_destroy.is_null() {
        unsafe {
            let _ = DestroyIcon(to_destroy);
        }
    }
    invalidate();
}

struct ComInit(bool);

impl ComInit {
    fn sta() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// "清空回收站(B)": runs `SHEmptyRecycleBinW` (standard confirmation, owner = desktop) on a worker
/// thread so the desktop keeps painting, then refreshes the full/empty icon.
pub(super) fn empty_recycle_bin_async(owner: HWND) {
    if RECYCLE_EMPTYING.swap(true, Ordering::AcqRel) {
        return;
    }
    let owner_u = owner as usize;
    let spawned = std::thread::Builder::new()
        .name("s2c-recycle-empty".into())
        .spawn(move || {
            let com = ComInit::sta();
            let hwnd = windows::Win32::Foundation::HWND(owner_u as *mut c_void);
            recycled_view::empty_bins(owner_u, || {
                // SAFETY: the owner is a window of this process, and the call reads no other memory.
                if let Err(e) = unsafe { SHEmptyRecycleBinW(Some(hwnd), PCWSTR::null(), 0) } {
                    log::info!("s2c-desktop: SHEmptyRecycleBinW: {e}");
                }
            });
            drop(com);
            RECYCLE_EMPTYING.store(false, Ordering::Release);
            unsafe {
                let _ = PostMessageW(owner_u as HWND, WM_S2C_RECYCLE_RECHECK, 0, 0);
                if owner_u != DESKTOP_HWND.load(Ordering::Acquire) {
                    let _ = PostMessageW(owner_u as HWND, file_commands::WM_CHANGED, 0, 0);
                    desktop_shortcut::post_desktop_refresh();
                }
            }
        });
    if spawned.is_err() {
        RECYCLE_EMPTYING.store(false, Ordering::Release);
    }
}

/// Drag-to-bin and the context menu share the same interactive file engine
/// as Delete. A failure to recycle must never be silently ignored.
fn recycle_paths_async(paths: Vec<PathBuf>) {
    file_commands::dispatch(
        desktop_hwnd(), file_commands::RECYCLE, paths, None, POINT::default(),
    );
}

// ─── Actions ────────────────────────────────────────────────────────────────────────────────────

fn open_entry(target: &DesktopTarget) {
    match target {
        DesktopTarget::UserFolder(p) => super::open_arke_path(PathBuf::from(p)),
        DesktopTarget::ThisPc => super::open_arke_home(),
        DesktopTarget::Network => shell_launch(&system32("control.exe").to_string_lossy(), "ncpa.cpl"),
        DesktopTarget::RecycleBin => super::open_arke_recycle_bin(),
        DesktopTarget::ControlPanel => open_control_panel(),
        DesktopTarget::Dir(p) => super::open_arke_path(p.clone()),
        DesktopTarget::File(p) => super::launch::open(p.clone()),
    }
}

/// Bug 7: 控制面板 opens `s2c-control.exe` when present, else stock `control.exe`.
pub(super) fn open_control_panel() {
    let s2c = system32("s2c-control.exe");
    if super::uses_rust_management() && s2c.is_file() {
        shell_launch(&s2c.to_string_lossy(), "");
    } else {
        shell_launch(&system32("control.exe").to_string_lossy(), "");
    }
}

/// Whether Windows booted into Safe Mode (`GetSystemMetrics(SM_CLEANBOOT) != 0`).
pub(crate) const fn is_safe_mode_metric(cleanboot: i32) -> bool {
    cleanboot != 0
}

/// Computes the 4 classic corner rectangles (`[top-left, top-right, bottom-left, bottom-right]`)
/// for the Windows Safe Mode `"安全模式"` / `"Safe Mode"` desktop watermarks inside `wa`.
pub(crate) fn safe_mode_watermark_rects(wa: RECT, dpi: i32) -> [(RECT, u32); 4] {
    let pad_x = s(dpi, 12);
    let pad_y = s(dpi, 8);
    let box_w = s(dpi, 160);
    let box_h = s(dpi, 22);
    [
        (
            RECT {
                left: wa.left + pad_x,
                top: wa.top + pad_y,
                right: wa.left + pad_x + box_w,
                bottom: wa.top + pad_y + box_h,
            },
            DT_LEFT,
        ),
        (
            RECT {
                left: (wa.right - pad_x - box_w).max(wa.left),
                top: wa.top + pad_y,
                right: wa.right - pad_x,
                bottom: wa.top + pad_y + box_h,
            },
            DT_RIGHT,
        ),
        (
            RECT {
                left: wa.left + pad_x,
                top: (wa.bottom - pad_y - box_h).max(wa.top),
                right: wa.left + pad_x + box_w,
                bottom: wa.bottom - pad_y,
            },
            DT_LEFT,
        ),
        (
            RECT {
                left: (wa.right - pad_x - box_w).max(wa.left),
                top: (wa.bottom - pad_y - box_h).max(wa.top),
                right: wa.right - pad_x,
                bottom: wa.bottom - pad_y,
            },
            DT_RIGHT,
        ),
    ]
}

/// Formats the top-center Safe Mode build watermark from a Windows `CurrentBuild` string,
/// falling back to the compiled build target if the live registry value is missing or malformed.
pub(crate) fn format_safe_mode_build_watermark(raw_build: Option<&str>) -> String {
    let build = raw_build
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or(env!("S2C_WINDOWS_BUILD"));
    format!("Microsoft Windows (Build {build})")
}

/// Returns the cached live OS build watermark for the Safe Mode desktop header, read once from
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuild` (fallback to the compiled build number).
fn safe_mode_build_watermark() -> &'static str {
    static WATERMARK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    WATERMARK.get_or_init(|| {
        let build = reg_read_string(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuild",
        );
        format_safe_mode_build_watermark(build.as_deref())
    })
}

// ─── Painting ───────────────────────────────────────────────────────────────────────────────────

/// Win7: hover alone draws nothing; selected icons get the translucent selection frame.
/// Returns `(fill_rgb, fill_alpha, border_rgb, border_alpha)` or `None` for "draw nothing".
pub(crate) fn icon_highlight(selected: bool, hovered: bool) -> Option<(u32, u8, u32, u8)> {
    if selected {
        return Some((
            DESKTOP_SELECT_FILL_RGB,
            DESKTOP_SELECT_FILL_ALPHA,
            DESKTOP_SELECT_BORDER_RGB,
            DESKTOP_SELECT_BORDER_ALPHA,
        ));
    }
    if hovered && (DESKTOP_HOVER_FILL_ALPHA != 0 || DESKTOP_HOVER_BORDER_ALPHA != 0) {
        return Some((
            DESKTOP_HOVER_FILL_RGB,
            DESKTOP_HOVER_FILL_ALPHA,
            DESKTOP_HOVER_BORDER_RGB,
            DESKTOP_HOVER_BORDER_ALPHA,
        ));
    }
    None
}

fn rects_intersect(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

fn norm_rect(a: (i32, i32), b: (i32, i32)) -> RECT {
    RECT {
        left: a.0.min(b.0),
        top: a.1.min(b.1),
        right: a.0.max(b.0),
        bottom: a.1.max(b.1),
    }
}

struct CellPaint {
    cell_w: i32,
    cell_h: i32,
    ico_sz: i32,
    dpi: i32,
    font: HFONT,
}

fn draw_icon_cell(dc: HDC, e: &DesktopEntry, x: i32, y: i32, cp: &CellPaint, selected: bool) {
    let rc = RECT {
        left: x,
        top: y,
        right: x + cp.cell_w,
        bottom: y + cp.cell_h,
    };
    if let Some((f, fa, b, ba)) = icon_highlight(selected, false) {
        fill_alpha_round_rect(dc, rc, s(cp.dpi, 4), f, fa, Some(b), ba);
    }
    if e.icon != 0 {
        let ix = x + (cp.cell_w - cp.ico_sz) / 2;
        let iy = y + s(cp.dpi, 8);
        unsafe {
            let _ = DrawIconEx(dc, ix, iy, e.icon as HICON, cp.ico_sz, cp.ico_sz, 0, null_mut(), DI_NORMAL);
        }
    }
    let txt_rc = RECT {
        left: x + s(cp.dpi, 3),
        top: y + cp.ico_sz + s(cp.dpi, 12),
        right: x + cp.cell_w - s(cp.dpi, 3),
        bottom: y + cp.cell_h - s(cp.dpi, 2),
    };
    // Subtle crisp drop shadow for readability on bright or dark wallpaper
    let shadow_rc = RECT {
        left: txt_rc.left + 1,
        top: txt_rc.top + 1,
        right: txt_rc.right + 1,
        bottom: txt_rc.bottom + 1,
    };
    draw_text_wrapped(dc, &e.label, shadow_rc, 0x0010_1010, cp.font, DT_CENTER);
    draw_text_wrapped(dc, &e.label, txt_rc, 0x00FF_FFFF, cp.font, DT_CENTER);
}

/// Translucent drag ghost: background + icon composed off-screen, then alpha-blended back.
fn draw_ghost(dc: HDC, e: &DesktopEntry, x: i32, y: i32, cp: &CellPaint) {
    let (w, h) = (cp.cell_w, cp.cell_h);
    let tmp_dc = unsafe { CreateCompatibleDC(dc) };
    if tmp_dc.is_null() {
        return;
    }
    let tmp_bmp = unsafe { CreateCompatibleBitmap(dc, w, h) };
    if tmp_bmp.is_null() {
        unsafe {
            let _ = DeleteDC(tmp_dc);
        }
        return;
    }
    let old = unsafe { SelectObject(tmp_dc, tmp_bmp) };
    unsafe {
        let _ = SetBkMode(tmp_dc, TRANSPARENT);
        let _ = BitBlt(tmp_dc, 0, 0, w, h, dc, x, y, SRCCOPY);
    }
    draw_icon_cell(tmp_dc, e, 0, 0, cp, true);
    let blend = BLENDFUNCTION {
        blend_op: 0,
        blend_flags: 0,
        source_constant_alpha: GHOST_ALPHA,
        alpha_format: 0,
    };
    unsafe {
        let _ = GdiAlphaBlend(dc, x, y, w, h, tmp_dc, 0, 0, w, h, blend);
        let _ = SelectObject(tmp_dc, old);
        let _ = DeleteObject(tmp_bmp);
        let _ = DeleteDC(tmp_dc);
    }
}

fn paint_desktop(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }
    let painted = DESKTOP.with(|c| match c.try_borrow() {
        Ok(b) => {
            if let Some(st) = b.as_ref() {
                render_desktop(st, hwnd, hdc);
            }
            true
        }
        Err(_) => false,
    });
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
    if !painted {
        post_self(WM_S2C_REPAINT, 0, 0);
    }
}

/// Draws one frame. Only GDI drawing calls here (no message pumping), under a shared borrow.
fn render_desktop(st: &DesktopState, hwnd: HWND, hdc: HDC) {
    let mut crc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut crc) };
    let (w, h) = (crc.right, crc.bottom);
    if w <= 0 || h <= 0 {
        return;
    }
    let mem_dc = unsafe { CreateCompatibleDC(hdc) };
    let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
    let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
    unsafe { SetBkMode(mem_dc, TRANSPARENT) };

    let safe_mode = is_safe_mode_metric(unsafe { GetSystemMetrics(SM_CLEANBOOT) });
    let g = &st.grid;
    let wa = RECT {
        left: g.area_left,
        top: g.area_top,
        right: g.area_right,
        bottom: g.area_bottom,
    };

    if safe_mode {
        // Classic Windows Safe Mode: solid black desktop + 4-corner "安全模式" / "Safe Mode" watermarks
        let black = unsafe { CreateSolidBrush(0x0000_0000) };
        unsafe {
            let _ = FillRect(mem_dc, &crc, black);
            let _ = DeleteObject(black);
        }
        let f_safe = make_font(s(st.dpi, 14), FW_BOLD);
        let f_ver = make_font(s(st.dpi, 12), FW_NORMAL);
        let wm = l10n::tr("desk.safe_mode");
        for (rc, align) in safe_mode_watermark_rects(wa, st.dpi) {
            draw_text_line(mem_dc, wm, rc, 0x00FF_FFFF, f_safe, align);
        }
        let top_mid = RECT {
            left: wa.left + s(st.dpi, 180),
            top: wa.top + s(st.dpi, 8),
            right: (wa.right - s(st.dpi, 180)).max(wa.left + s(st.dpi, 220)),
            bottom: wa.top + s(st.dpi, 30),
        };
        draw_text_line(mem_dc, safe_mode_build_watermark(), top_mid, 0x00E0_E0E0, f_ver, DT_CENTER);
        unsafe {
            let _ = DeleteObject(f_safe);
            let _ = DeleteObject(f_ver);
        }
    } else if !st.wallpaper_bmp.is_null() {
        let wp_dc = unsafe { CreateCompatibleDC(hdc) };
        let old_wp = unsafe { SelectObject(wp_dc, st.wallpaper_bmp) };
        unsafe {
            let _ = BitBlt(mem_dc, 0, 0, w, h, wp_dc, 0, 0, SRCCOPY);
            let _ = SelectObject(wp_dc, old_wp);
            let _ = DeleteDC(wp_dc);
        }
    } else {
        // Solid-colour background (Colors\Background / COLOR_DESKTOP).
        let br = unsafe { CreateSolidBrush(st.wp_spec.bg & 0x00FF_FFFF) };
        unsafe {
            let _ = FillRect(mem_dc, &crc, br);
            let _ = DeleteObject(br);
        }
    }

    let cp = CellPaint {
        cell_w: g.cell_w,
        cell_h: g.cell_h,
        ico_sz: st.icon_px(),
        dpi: st.dpi,
        font: make_font(s(st.dpi, 12), FW_NORMAL),
    };
    for (i, entry) in st.entries.iter().enumerate() {
        let Some(&(x, y)) = st.positions.get(i) else {
            break;
        };
        let sel = st.selected.get(i).copied().unwrap_or(false) || st.drop_on == Some(i);
        draw_icon_cell(mem_dc, entry, x, y, &cp, sel);
    }
    match &st.mouse {
        MouseMode::DragIcons { start, cur, items } => {
            let (dx, dy) = (cur.0 - start.0, cur.1 - start.1);
            for &i in items {
                if let (Some(e), Some(&(x, y))) = (st.entries.get(i), st.positions.get(i)) {
                    draw_ghost(mem_dc, e, x + dx, y + dy, &cp);
                }
            }
        }
        MouseMode::Rubber { start, cur, .. } => {
            let band = norm_rect(*start, *cur);
            if band.width() > 0 && band.height() > 0 {
                fill_alpha_round_rect(
                    mem_dc,
                    band,
                    0,
                    MARQUEE_RGB,
                    MARQUEE_FILL_ALPHA,
                    Some(MARQUEE_RGB),
                    MARQUEE_BORDER_ALPHA,
                );
            }
        }
        _ => {}
    }

    unsafe {
        let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
        let _ = SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        let _ = DeleteObject(cp.font);
    }
}

// ─── Menus ──────────────────────────────────────────────────────────────────────────────────────

fn append(menu: *mut c_void, flags: u32, id: usize, key: &str) {
    let w = wide(l10n::tr(key));
    unsafe {
        let _ = AppendMenuW(menu, flags, id, w.as_ptr());
    }
}

fn checked(on: bool) -> u32 {
    if on { MF_CHECKED } else { 0 }
}

/// Background menu. `client` is the click point in client coordinates (new items land there).
fn show_background_context_menu(hwnd: HWND, pt: POINT, client: (i32, i32)) {
    let Some((size_mode, sort_mode, auto, snap)) =
        with_state(|st| (st.size_mode(), st.sort_mode(), st.layout.auto_arrange, st.layout.snap_to_grid))
    else {
        return;
    };
    let is_dark = !is_light_apps_theme();
    sync_uxtheme_menu_mode(hwnd, is_dark);

    let cmd = unsafe {
        let menu = CreatePopupMenu();
        let sub_view = CreatePopupMenu();
        let sub_sort = CreatePopupMenu();
        let sub_new = CreatePopupMenu();
        if menu.is_null() || sub_view.is_null() || sub_sort.is_null() || sub_new.is_null() {
            return;
        }
        append(sub_view, MF_STRING | checked(size_mode == IconSizeMode::Large), 11, "desk.view_large");
        append(sub_view, MF_STRING | checked(size_mode == IconSizeMode::Medium), 12, "desk.view_medium");
        append(sub_view, MF_STRING | checked(size_mode == IconSizeMode::Small), 13, "desk.view_small");
        AppendMenuW(sub_view, MF_SEPARATOR, 0, null());
        append(sub_view, MF_STRING | checked(auto), 14, "r3d.auto_arrange");
        append(sub_view, MF_STRING | checked(snap), 15, "r3d.align_grid");

        append(sub_sort, MF_STRING | checked(sort_mode == SortMode::Name), 21, "desk.sort_name");
        append(sub_sort, MF_STRING | checked(sort_mode == SortMode::Kind), 22, "desk.sort_kind");
        append(sub_sort, MF_STRING | checked(sort_mode == SortMode::Modified), 23, "desk.sort_modified");

        append(sub_new, MF_STRING, 31, "desk.new_folder");
        append(sub_new, MF_STRING, 32, "desk.new_txt");

        append(menu, MF_POPUP, sub_view as usize, "desk.view");
        append(menu, MF_POPUP, sub_sort as usize, "desk.sort");
        append(menu, MF_STRING, 1, "desk.refresh");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        file_commands::append(menu, file_commands::PASTE);
        append(menu, MF_POPUP, sub_new as usize, "desk.new");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(menu, MF_STRING, 41, "desk.open_cmd");
        append(menu, MF_STRING, 43, "sec.open_cmd_admin");
        append(menu, MF_STRING, 42, "desk.open_ps_admin");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(menu, MF_STRING, 51, "desk.display_settings");
        append(menu, MF_STRING, 53, "desk.personalize");

        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };

    let desk = user_desktop_dir();
    match cmd {
        1 => refresh_desktop(),
        file_commands::PASTE => file_commands::dispatch(hwnd, cmd, Vec::new(), Some(desk), pt),
        11 => set_view_size(IconSizeMode::Large),
        12 => set_view_size(IconSizeMode::Medium),
        13 => set_view_size(IconSizeMode::Small),
        14 => toggle_auto_arrange(),
        15 => toggle_snap_to_grid(),
        21 => set_sort_mode(SortMode::Name),
        22 => set_sort_mode(SortMode::Kind),
        23 => set_sort_mode(SortMode::Modified),
        31 => {
            let target = unique_desktop_path(&desk, l10n::tr("desk.new_folder_stem"), "");
            place_new_item_at(&target, client);
            if let Err(err) = std::fs::create_dir_all(&target) {
                super::launch::complain(&target, super::launch::reason(&err));
            }
            refresh_entries(false);
        }
        32 => {
            let target = unique_desktop_path(&desk, l10n::tr("desk.new_txt_stem"), ".txt");
            place_new_item_at(&target, client);
            if let Err(err) = std::fs::write(&target, b"") {
                super::launch::complain(&target, super::launch::reason(&err));
            }
            refresh_entries(false);
        }
        41 => shell_launch_verb("open", &system32("cmd.exe").to_string_lossy(), "", Some(&desk.to_string_lossy())),
        42 => super::launch::act(desk, super::security_cli::open_admin_powershell),
        43 => super::launch::act(desk, super::security_cli::open_admin_cmd),
        51 => super::control_route::Setting::Display.open(),
        53 => super::control_route::Setting::Personalization.open(),
        _ => {}
    }
}

/// Win7: "新建" items appear where the user right-clicked.
fn place_new_item_at(path: &Path, client: (i32, i32)) {
    let key = desktop_layout::file_key(path);
    let save = with_state_mut(|st| {
        if st.layout.auto_arrange {
            return None;
        }
        let g = &st.grid;
        let tl = (client.0 - g.cell_w / 2, client.1 - g.cell_h / 4);
        let pos = if st.layout.snap_to_grid { g.cell_pos(g.nearest_cell(tl)) } else { g.clamp_free(tl) };
        st.layout.positions.insert(key, g.px_to_dip(pos, st.dpi));
        Some(st.layout.clone())
    })
    .flatten();
    if let Some(lf) = save {
        save_layout_async(lf);
    }
}

/// Indices an item command applies to: the whole selection if the clicked icon is part of it.
fn action_indices(st: &DesktopState, idx: usize) -> Vec<usize> {
    if st.selected.get(idx).copied().unwrap_or(false) {
        st.selected_indices()
    } else {
        vec![idx]
    }
}

fn show_target_properties(target: &DesktopTarget, group_paths: &[PathBuf]) {
    match target {
        DesktopTarget::ThisPc => super::control_route::open_system(),
        DesktopTarget::Network => {
            let caps = super::start_menu::StartMenuCapabilities::detect_live();
            if caps.ncpa_cpl {
                shell_launch(&system32("control.exe").to_string_lossy(), "ncpa.cpl");
            } else {
                super::control_route::Setting::Network.open();
            }
        }
        DesktopTarget::ControlPanel => open_control_panel(),
        DesktopTarget::RecycleBin => show_bin_properties(),
        DesktopTarget::File(_) | DesktopTarget::Dir(_) | DesktopTarget::UserFolder(_) => {
            let paths = match target {
                _ if group_paths.len() > 1 => group_paths.to_vec(),
                DesktopTarget::UserFolder(folder) => vec![PathBuf::from(folder)],
                _ => target
                    .fs_path()
                    .map(Path::to_path_buf)
                    .into_iter()
                    .collect(),
            };
            if let Some(first) = paths.first().cloned() {
                super::launch::act(first, move |_| {
                    super::security_cli::spawn_native_properties_many(&paths)
                });
            }
        }
    }
}

fn show_bin_properties() {
    super::launch::act(super::l10n::tr("place.recycle_bin").into(), |_| {
        super::security_cli::spawn_native_properties_target(&format!("::{GUID_RECYCLE_BIN}"), None)
    });
}

fn present_item_context_menu(
    hwnd: HWND,
    idx: usize,
    pt: POINT,
    mut extra: Option<first_menu::Request>,
) {
    let info = with_state(|st| {
        let target = st.entries.get(idx).map(|e| e.target.clone())?;
        let group: Vec<DesktopTarget> = action_indices(st, idx)
            .into_iter()
            .filter_map(|i| st.entries.get(i).map(|e| e.target.clone()))
            .collect();
        Some((target, group, st.recycle_full))
    })
    .flatten();
    let Some((target, group, recycle_full)) = info else {
        return;
    };
    if target == DesktopTarget::RecycleBin {
        show_recycle_bin_menu(hwnd, pt, recycle_full);
        return;
    }
    let group_paths: Vec<PathBuf> = group.iter().filter_map(|t| t.fs_path().map(Path::to_path_buf)).collect();
    let file_path = target.place().map(Path::to_path_buf);
    let is_real_file = matches!(target, DesktopTarget::File(_));
    let is_folder_like = matches!(target, DesktopTarget::UserFolder(_) | DesktopTarget::Dir(_));
    let is_runas = is_real_file
        && file_path
            .as_ref()
            .is_some_and(|p| super::security_cli::is_runas_capable_path(p));
    let is_deletable = matches!(target, DesktopTarget::Dir(_) | DesktopTarget::File(_));
    let is_dll_or_ocx = file_path.as_ref().is_some_and(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dll") || e.eq_ignore_ascii_case("ocx"))
    });
    let fs_path = target.fs_path().map(Path::to_path_buf);
    let pinnable = fs_path.as_ref().is_some_and(|p| super::taskbar_pins::is_pinnable(p));
    let pinned = pinnable && fs_path.as_ref().is_some_and(|p| super::taskbar_pins::is_pinned(p));
    // A popup can pump refresh messages. Snapshot the exact source before it
    // opens, and never retain a desktop borrow or an open handle across it.
    let rename_request = (is_deletable && group.len() == 1
        && rename_selected(hwnd).as_ref() == Some(&target))
        .then(|| rename::Request::capture(&target));
    sync_uxtheme_menu_mode(hwnd, !is_light_apps_theme());

    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        append(menu, MF_STRING, 1, "desk.open");
        if is_runas {
            append(menu, MF_STRING, 10, "sec.run_as_admin");
        }
        if is_real_file {
            append(menu, MF_STRING, 21, "r3d.open_with");
            append(menu, MF_STRING, 2, "desk.edit_notepad");
        }
        if is_folder_like {
            append(menu, MF_STRING, 11, "sec.open_cmd_admin");
            append(menu, MF_STRING, 12, "sec.open_ps_admin");
        }
        if pinnable {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            if pinned {
                append(menu, MF_STRING, 23, "r3d.unpin_taskbar");
            } else {
                append(menu, MF_STRING, 22, "r3d.pin_taskbar");
            }
        }
        if file_path.is_some() {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            append(menu, MF_STRING, 3, "desk.reveal_arke");
            append(menu, MF_STRING, 6, "desk.copy_path");
            append(menu, MF_STRING, 13, "sec.take_ownership");
            append(menu, MF_STRING, 14, "sec.ntfs_permissions");
        }
        if is_dll_or_ocx {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            append(menu, MF_STRING, 7, "desk.regsvr");
            append(menu, MF_STRING, 8, "desk.unregsvr");
        }
        if is_deletable {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            file_commands::append(menu, file_commands::CUT);
            file_commands::append(menu, file_commands::COPY);
            if is_folder_like {
                file_commands::append(menu, file_commands::PASTE);
            }
            append(menu, MF_STRING, 24, "r3d.create_shortcut");
            append(menu, MF_STRING, 4, "desk.delete");
            if rename_request.is_some() {
                rename::append(menu);
            }
            if let Some(extension) = extra.as_mut() {
                let mut local = vec!["copy", "cut", "delete", "properties", "copyaspath"];
                if group.len() <= 16 {
                    local.extend(["open", "explore"]);
                }
                if group.len() == 1 {
                    if is_runas {
                        local.push("runas");
                    }
                    if is_real_file {
                        local.push("openas");
                    }
                    if is_folder_like {
                        local.push("paste");
                    }
                    if rename_request.is_some() {
                        local.push("rename");
                    }
                }
                // Approximate the remaining native rows in physical display
                // units. Windows still measures and places the actual popup.
                let native = 13
                    + usize::from(rename_request.is_some())
                    + usize::from(is_runas)
                    + usize::from(is_folder_like)
                    + 2 * usize::from(pinnable)
                    + 3 * usize::from(is_dll_or_ocx);
                extension.append(menu, local, native);
            } else {
                file_commands::append(menu, file_commands::MORE);
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(menu, MF_STRING, 5, "desk.properties");

        if extra.is_none() {
            let _ = SetForegroundWindow(hwnd);
        }
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };

    if let Some(extension) = extra
        && extension.handled(cmd)
    {
        return;
    }
    match cmd {
        1 => {
            for t in group.iter().take(16) {
                open_entry(t);
            }
        }
        2 => {
            if let Some(p) = &file_path {
                shell_launch(r"C:\Windows\notepad.exe", &format!("\"{}\"", p.display()));
            }
        }
        3 => {
            if let Some(p) = &file_path {
                if let Some(parent) = p.parent() {
                    super::open_arke_select(parent.to_path_buf(), p.clone());
                } else {
                    super::open_arke_path(p.clone());
                }
            }
        }
        4 => {
            let paths = if group_paths.is_empty() { fs_path.into_iter().collect() } else { group_paths };
            recycle_paths_async(paths);
        }
        5 => show_target_properties(&target, &group_paths),
        6 => {
            let _ = copy_text_to_clipboard(&quoted_paths(&group));
        }
        7 => {
            if let Some(p) = &file_path {
                shell_launch_verb("runas", &system32("regsvr32.exe").to_string_lossy(), &format!("\"{}\"", p.display()), None);
            }
        }
        8 => {
            if let Some(p) = &file_path {
                shell_launch_verb("runas", &system32("regsvr32.exe").to_string_lossy(), &format!("/u \"{}\"", p.display()), None);
            }
        }
        10 => {
            if let Some(p) = file_path {
                super::taskbar_pins::run_as_admin_async(p, String::new());
            }
        }
        11 => {
            if let Some(p) = file_path {
                super::launch::act(p, super::security_cli::open_admin_cmd);
            }
        }
        12 => {
            if let Some(p) = file_path {
                super::launch::act(p, super::security_cli::open_admin_powershell);
            }
        }
        13 => {
            if let Some(p) = file_path {
                super::launch::act(p, super::security_cli::spawn_take_ownership);
            }
        }
        14 => {
            if let Some(p) = file_path {
                super::launch::act(p, super::security_cli::spawn_ntfs_security);
            }
        }
        21 => {
            if let Some(p) = &fs_path
                && let Err(e) = super::open_with_dialog::spawn_open_with(p, false)
            {
                super::launch::complain(p, e);
            }
        }
        22 => {
            if let Some(p) = fs_path {
                super::launch::act(p, super::taskbar_pins::pin_to_taskbar);
            }
        }
        23 => {
            if let Some(p) = fs_path {
                super::launch::act(p, super::taskbar_pins::unpin_from_taskbar);
            }
        }
        rename::COMMAND => {
            if let Some(request) = rename_request {
                rename::start(hwnd, request);
            }
        }
        file_commands::COPY | file_commands::CUT | file_commands::PASTE | file_commands::MORE => {
            file_commands::dispatch(hwnd, cmd, group_paths, file_path.filter(|_| is_folder_like), pt);
        }
        24 => {
            let paths = if group_paths.is_empty() { fs_path.into_iter().collect() } else { group_paths };
            if let Some(first) = paths.first().cloned() {
                // The desktop hears of the new shortcuts by itself.
                super::launch::act(first, move |_| {
                    desktop_shortcut::send_to_desktop_shortcut(&paths).map(drop)
                });
            }
        }
        _ => {}
    }
}

/// 回收站: 打开 / 清空回收站(B) (greyed when empty) / 属性.
fn show_recycle_bin_menu(hwnd: HWND, pt: POINT, cached_full: Option<bool>) {
    // A read started on mouse-down may still be in flight, or this menu
    // may have been opened with Shift+F10. Refresh while its message loop runs.
    let full = can_empty_recycle(cached_full);
    spawn_recycle_query();
    sync_uxtheme_menu_mode(hwnd, !is_light_apps_theme());
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        append(menu, MF_STRING, 1, "desk.open");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(menu, MF_STRING | if full { 0 } else { MF_GRAYED }, 20, "r3d.empty_recycle");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        append(menu, MF_STRING, 5, "desk.properties");
        let _ = SetForegroundWindow(hwnd);
        let previous = RECYCLE_MENU.replace(menu);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt, hwnd);
        RECYCLE_MENU.set(previous);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        1 => super::open_arke_recycle_bin(),
        20 => empty_recycle_bin_async(hwnd),
        5 => show_bin_properties(),
        _ => {}
    }
}

fn unique_desktop_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    desktop_shortcut::unique_path(dir, stem, ext)
}

fn set_view_size(mode: IconSizeMode) {
    if let Some(Some((lf, live))) = with_state_mut(|st| {
        if st.size_mode() == mode {
            return None;
        }
        st.layout.icon_size = mode.to_u8();
        st.relayout(Record::All);
        Some((st.layout.clone(), live_snapshot_json(st)))
    }) {
        commit(Some(lf), Some(live));
    }
    invalidate();
}

fn toggle_auto_arrange() {
    if let Some((lf, live)) = with_state_mut(|st| {
        st.layout.auto_arrange = !st.layout.auto_arrange;
        if st.layout.auto_arrange {
            st.layout.snap_to_grid = true;
        }
        st.relayout(Record::All);
        (st.layout.clone(), live_snapshot_json(st))
    }) {
        commit(Some(lf), Some(live));
    }
    invalidate();
}

fn toggle_snap_to_grid() {
    if let Some((lf, live)) = with_state_mut(|st| {
        st.layout.snap_to_grid = !st.layout.snap_to_grid;
        if !st.layout.snap_to_grid {
            st.layout.auto_arrange = false;
        }
        st.relayout(Record::All);
        (st.layout.clone(), live_snapshot_json(st))
    }) {
        commit(Some(lf), Some(live));
    }
    invalidate();
}

/// Win7 "排序方式": rescans in the new order and re-flows every icon column-major.
fn set_sort_mode(mode: SortMode) {
    let _ = with_state_mut(|st| {
        st.layout.sort = mode.to_u8();
        st.reflow_pending = true;
    });
    refresh_entries(true);
}

// ─── Keyboard / mouse helpers ───────────────────────────────────────────────────────────────────

/// Spatial arrow-key navigation: nearest icon in the direction (primary axis distance + 3 x
/// perpendicular offset).
pub(crate) fn spatial_neighbor(positions: &[(i32, i32)], from: usize, dir: (i32, i32)) -> Option<usize> {
    let p = *positions.get(from)?;
    positions
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != from)
        .filter_map(|(i, q)| {
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let primary = dx * dir.0 + dy * dir.1;
            if primary <= 0 {
                return None;
            }
            let perp = (dx * dir.1).abs() + (dy * dir.0).abs();
            Some((primary + 3 * perp, i))
        })
        .min()
        .map(|(_, i)| i)
}

/// Icons in visual (column-major) order, for Shift-click range selection.
fn visual_order(st: &DesktopState) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..st.positions.len()).collect();
    idx.sort_by_key(|i| {
        let c = st.grid.nearest_cell(st.positions[*i]);
        (st.grid.seq_index(c), st.positions[*i].0, st.positions[*i].1)
    });
    idx
}

fn lparam_point(l: LPARAM) -> (i32, i32) {
    (i32::from(l as i16), i32::from((l >> 16) as i16))
}

fn release_capture_if_needed(needed: bool) {
    if needed {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
}

fn on_lbutton_down(hwnd: HWND, w: WPARAM, l: LPARAM) {
    super::start_menu::hide();
    super::flyouts::hide();
    let (x, y) = lparam_point(l);
    let ctrl = w & MK_CONTROL != 0;
    let shift = w & MK_SHIFT != 0;
    let pressed = with_state_mut(|st| {
        let hit = st.hit_test(x, y);
        let mut collapse = false;
        match hit {
            Some(i) if ctrl => {
                if let Some(s) = st.selected.get_mut(i) {
                    *s = !*s;
                }
                st.focus = Some(i);
                st.anchor = Some(i);
            }
            Some(i) if shift => {
                let order = visual_order(st);
                let a = st.anchor.unwrap_or(i);
                let pa = order.iter().position(|v| *v == a).unwrap_or(0);
                let pi = order.iter().position(|v| *v == i).unwrap_or(0);
                st.clear_selection();
                for &j in &order[pa.min(pi)..=pa.max(pi)] {
                    if let Some(s) = st.selected.get_mut(j) {
                        *s = true;
                    }
                }
                st.focus = Some(i);
            }
            Some(i) => {
                if st.selected.get(i).copied().unwrap_or(false) {
                    collapse = true;
                    st.focus = Some(i);
                    st.anchor = Some(i);
                } else {
                    st.select_only(i);
                }
            }
            None => {
                if !ctrl && !shift {
                    st.clear_background_selection();
                }
            }
        }
        st.mouse = MouseMode::Pressed {
            start: (x, y),
            hit,
            collapse_on_up: collapse,
        };
    });
    unsafe {
        if pressed.is_some() {
            let _ = super::ffi::SetFocus(hwnd);
            let _ = SetCapture(hwnd);
        }
        let _ = SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

fn on_mouse_move(hwnd: HWND, w: WPARAM, l: LPARAM) {
    let (x, y) = lparam_point(l);
    let ctrl = w & MK_CONTROL != 0;
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXDRAG).max(2), GetSystemMetrics(SM_CYDRAG).max(2)) };
    let repaint = with_state_mut(|st| {
        let mode = std::mem::replace(&mut st.mouse, MouseMode::Idle);
        let (next, repaint) = match mode {
            MouseMode::Idle => (MouseMode::Idle, false),
            MouseMode::Pressed { start, hit, collapse_on_up } => {
                if (x - start.0).abs() <= cx && (y - start.1).abs() <= cy {
                    (MouseMode::Pressed { start, hit, collapse_on_up }, false)
                } else if let Some(i) = hit {
                    if let Some(s) = st.selected.get_mut(i) {
                        *s = true;
                    }
                    let items = st.selected_indices();
                    (MouseMode::DragIcons { start, cur: (x, y), items }, true)
                } else {
                    let base = if ctrl { st.selected.clone() } else { vec![false; st.entries.len()] };
                    (MouseMode::Rubber { start, cur: (x, y), base, toggle: ctrl }, true)
                }
            }
            MouseMode::DragIcons { start, items, .. } => (MouseMode::DragIcons { start, cur: (x, y), items }, true),
            out @ MouseMode::DragOut { .. } => (out, false),
            MouseMode::Rubber { start, base, toggle, .. } => (MouseMode::Rubber { start, cur: (x, y), base, toggle }, true),
        };
        st.mouse = next;
        if let MouseMode::Rubber { start, cur, base, toggle } = &st.mouse {
            let band = norm_rect(*start, *cur);
            let n = st.entries.len().min(st.positions.len());
            let hits: Vec<bool> = (0..n).map(|i| rects_intersect(&st.rect_of(i), &band)).collect();
            for (i, inside) in hits.into_iter().enumerate() {
                let b = base.get(i).copied().unwrap_or(false);
                if let Some(s) = st.selected.get_mut(i) {
                    *s = if *toggle { b ^ inside } else { inside };
                }
            }
        }
        repaint
    });
    if repaint == Some(true) {
        invalidate();
        drag::moved(hwnd, keys_down());
    }
}

fn on_lbutton_up(hwnd: HWND, l: LPARAM) {
    let_go(hwnd, lparam_point(l), keys_down());
}

fn keys_down() -> Keys {
    // SAFETY: plain queries.
    let down = |key| unsafe { GetKeyState(key) } < 0;
    Keys {
        ctrl: down(VK_CONTROL),
        shift: down(VK_SHIFT),
        alt: down(VK_MENU),
    }
}

/// The button went up at `at`, or Windows' drag of the icons ended there.
fn let_go(hwnd: HWND, at: (i32, i32), keys: Keys) {
    let over_tray = super::taskbar::pointer_over_taskbar(hwnd, at.0, at.1);
    let taken = with_state_mut(|st| {
        st.drop_on = None;
        let dragged = match std::mem::replace(&mut st.mouse, MouseMode::Idle) {
            MouseMode::Pressed { hit: Some(i), collapse_on_up: true, .. } => {
                st.select_only(i);
                None
            }
            MouseMode::DragIcons { start, items, .. } => Some((start, st.paths_of(&items), items)),
            _ => None,
        };
        (dragged, std::mem::take(&mut st.refresh_after_drag))
    });
    release_capture_if_needed(true);
    if let Some((dragged, again)) = taken {
        if let Some((start, paths, items)) = dragged {
            if over_tray {
                pin(paths);
            } else if !drag::let_go(at, &items, paths, keys) {
                move_icons(&items, (at.0 - start.0, at.1 - start.1));
            }
        }
        if again {
            post_self(WM_S2C_DEFERRED_REFRESH, 0, 0);
        }
    }
    invalidate();
}

/// Icons let go on the taskbar.
fn pin(paths: Vec<PathBuf>) {
    super::taskbar_pins::spawn_com_task("s2c-desktop-pin", move || {
        let store = super::taskbar_pins::PinStore::user();
        for path in paths {
            if super::taskbar_pins::is_pinnable(&path)
                && let Err(error) = store.pin(&path)
            {
                log::warn!("s2c-shell: desktop drop failed: {error}");
            }
        }
        super::taskbar_pins::notify_tray();
    });
}

/// Gives `items` the places that `delta` takes them to.
fn move_icons(items: &[usize], delta: (i32, i32)) {
    let moved = with_state_mut(|st| {
        desktop_layout::apply_drop(
            &mut st.positions,
            items,
            delta,
            &st.grid,
            st.layout.snap_to_grid,
            st.layout.auto_arrange,
        );
        let keys = st.keys();
        st.record_all(&keys);
        (st.layout.clone(), live_snapshot_json(st))
    });
    if let Some((layout, live)) = moved {
        commit(Some(layout), Some(live));
    }
}

/// Capture lost / Esc / WM_CANCELMODE: abandon any drag or rubber band.
fn cancel_mouse_mode() -> bool {
    let res = with_state_mut(|st| {
        // Windows takes the mouse for its drag, and Esc ends that one.
        if matches!(st.mouse, MouseMode::DragOut { .. }) {
            return (false, false);
        }
        st.drop_on = None;
        let was_active = !st.mouse.is_idle();
        if let MouseMode::Rubber { base, .. } = &st.mouse {
            let base = base.clone();
            st.selected = base;
            st.selected.resize(st.entries.len(), false);
        }
        st.mouse = MouseMode::Idle;
        (was_active, std::mem::take(&mut st.refresh_after_drag))
    });
    let Some((was_active, again)) = res else {
        return false;
    };
    if again {
        post_self(WM_S2C_DEFERRED_REFRESH, 0, 0);
    }
    if was_active {
        drag::forget();
        invalidate();
    }
    was_active
}

fn on_rbutton_up(hwnd: HWND, l: LPARAM) {
    super::start_menu::hide();
    super::flyouts::hide();
    let (x, y) = lparam_point(l);
    let hit = with_state_mut(|st| {
        let idx = st.hit_test(x, y);
        match idx {
            Some(i) => {
                if !st.selected.get(i).copied().unwrap_or(false) {
                    st.select_only(i);
                } else {
                    st.focus = Some(i);
                }
            }
            None => st.clear_background_selection(),
        }
        idx
    })
    .flatten();
    invalidate();
    let mut pt = POINT { x, y };
    unsafe {
        let _ = super::ffi::SetFocus(hwnd);
        let _ = ClientToScreen(hwnd, &mut pt);
    }
    if let Some(idx) = hit {
        first_menu::open(hwnd, idx, pt);
    } else {
        first_menu::cancel();
        show_background_context_menu(hwnd, pt, (x, y));
    }
}

use super::file_commands::properties_key;

fn keyboard_target(focus: Option<usize>, selected: &[usize]) -> Option<usize> {
    focus.filter(|index| selected.contains(index))
        .or_else(|| selected.first().copied())
        .or(focus)
}

fn show_selected_properties() {
    let selection = with_state(|st| {
        let selected = st.selected_indices();
        let index = keyboard_target(st.focus, &selected)?;
        let target = st.entries.get(index)?.target.clone();
        let paths: Vec<_> = selected
            .into_iter()
            .filter_map(|i| st.entries.get(i)?.target.fs_path().map(Path::to_owned))
            .collect();
        Some((target, paths))
    })
    .flatten();
    // Leave the desktop borrow before any IPC, menu creation or shell operation.
    if let Some((target, paths)) = selection {
        show_target_properties(&target, &paths);
    }
}

fn rename_selected(hwnd: HWND) -> Option<DesktopTarget> {
    with_state(|st| {
        if st.hwnd != hwnd || !st.mouse.is_idle() {
            return None;
        }
        let indices = st.selected_indices();
        let [index] = indices.as_slice() else {
            return None;
        };
        let entry = st.entries.get(*index)?;
        (st.focus == Some(*index) && entry.target.fs_path().is_some())
            .then(|| entry.target.clone())
    })
    .flatten()
}

fn rename_done(old: &Path, destination: PathBuf, directory: bool) {
    let key = desktop_layout::file_key(&destination);
    let actual = destination.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let label = super::folder_options::View::current().label(&destination, directory, actual);
    let update = with_state_mut(|st| {
        let entry = st.entries.iter_mut().find(|e| e.target.fs_path() == Some(old))?;
        if let Some(position) = st.layout.positions.remove(&entry.key) {
            st.layout.positions.insert(key.clone(), position);
        }
        entry.key = key;
        entry.label = label;
        entry.target = if directory {
            DesktopTarget::Dir(destination)
        } else {
            DesktopTarget::File(destination)
        };
        Some((st.layout.clone(), live_snapshot_json(st)))
    })
    .flatten();
    if let Some((layout, snapshot)) = update {
        commit(Some(layout), Some(snapshot));
        invalidate();
    }
    refresh_entries(false);
}

fn on_key_down(w: WPARAM, flags: LPARAM) {
    // SAFETY: sample the modifier state on the dispatching thread.
    let (ctrl, shift) = unsafe { (GetKeyState(VK_CONTROL) < 0, GetKeyState(VK_SHIFT) < 0) };
    if rename::shortcut(ctrl, shift, w, flags) {
        rename::keyboard(desktop_hwnd());
        return;
    }
    if let Some(command) = file_commands::shortcut(ctrl, shift, w, flags) {
        let paths = with_state(|st| {
            st.selected_indices().into_iter()
                .filter_map(|i| st.entries.get(i)?.target.fs_path().map(Path::to_path_buf))
                .collect::<Vec<_>>()
        }).unwrap_or_default();
        file_commands::dispatch(desktop_hwnd(), command, paths, Some(user_desktop_dir()), POINT::default());
        return;
    }
    match w {
        VK_F5 => refresh_desktop(),
        VK_ESCAPE => {
            if cancel_mouse_mode() {
                release_capture_if_needed(true);
            }
        }
        VK_RETURN => {
            let targets = with_state(|st| {
                let mut idx = st.selected_indices();
                if idx.is_empty() {
                    idx.extend(st.focus);
                }
                idx.into_iter()
                    .filter_map(|i| st.entries.get(i).map(|e| e.target.clone()))
                    .take(16)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
            for t in &targets {
                open_entry(t);
            }
        }
        VK_A if ctrl => {
            let _ = with_state_mut(|st| st.selected.iter_mut().for_each(|s| *s = true));
            invalidate();
        }
        VK_UP | VK_LEFT | VK_DOWN | VK_RIGHT => {
            let dir = match w {
                VK_UP => (0, -1),
                VK_DOWN => (0, 1),
                VK_LEFT => (-1, 0),
                _ => (1, 0),
            };
            let _ = with_state_mut(|st| {
                if st.entries.is_empty() {
                    return;
                }
                let next = match st.focus.filter(|f| *f < st.positions.len()) {
                    None => Some(0),
                    Some(f) => spatial_neighbor(&st.positions, f, dir).or(Some(f)),
                };
                if let Some(n) = next {
                    if ctrl {
                        st.focus = Some(n);
                    } else {
                        st.select_only(n);
                    }
                }
            });
            invalidate();
        }
        super::ffi::VK_HOME | super::ffi::VK_END => {
            let _ = with_state_mut(|st| {
                let order = visual_order(st);
                let end = if w == super::ffi::VK_HOME {
                    order.first()
                } else {
                    order.last()
                };
                if let Some(&n) = end {
                    if ctrl {
                        st.focus = Some(n);
                    } else {
                        st.select_only(n);
                    }
                }
            });
            invalidate();
        }
        _ => {}
    }
}

fn on_watch_tick() {
    super::immersive::hide_runtime_progman();
    super::immersive::publish_desktop(desktop_hwnd());
    let changed = if super::installation::native_desktop() {
        scan::ready();
        scan::request(scan::Refresh::Watch);
        false
    } else {
        let fp = fingerprint_dirs(&desktop_dirs());
        let changed = with_state(|st| st.fingerprint != fp).unwrap_or(false);
        if changed {
            refresh_entries(false);
        }
        changed
    };
    wallpaper::look(false);
    let tick = WATCH_TICKS.with(|t| {
        let v = t.get().wrapping_add(1);
        t.set(v);
        v
    });
    let known = with_state(|st| st.recycle_full.is_some()).unwrap_or(false);
    if poll_recycle(tick, changed, known) {
        spawn_recycle_query();
    }
}

fn on_display_change(hwnd: HWND) {
    let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
    let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
    let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(800);
    let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(600);
    let dpi = super::security_cli::live_window_dpi(hwnd);
    let res = with_state_mut(|st| {
        st.dpi = dpi;
        st.origin_x = vx;
        st.origin_y = vy;
        st.screen_w = vw;
        st.screen_h = vh;
        let save = st.relayout(Record::NewOnly).then(|| st.layout.clone());
        (save, live_snapshot_json(st))
    });
    if let Some((save, live)) = res {
        commit(save, Some(live));
    }
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_BOTTOM, vx, vy, vw, vh, SWP_NOACTIVATE);
    }
    wallpaper::look(true);
    invalidate();
}

/// Coalesced (150 ms) handler for `WM_SETTINGCHANGE` / `WM_SYSCOLORCHANGE` storms.
fn on_settings_settled(hwnd: HWND) {
    let dpi = super::security_cli::live_window_dpi(hwnd);
    let _ = with_state_mut(|st| st.dpi = dpi);
    sync_uxtheme_menu_mode(hwnd, !is_light_apps_theme());
    refresh_desktop();
}

unsafe extern "system" fn progman_wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // A panic must never unwind into user32 (that aborts explorer and the desktop goes black).
    if let Ok(r) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| progman_wnd_proc_inner(hwnd, msg, w, l))) {
        r
    } else {
        log::error!("s2c-desktop: panic in Progman wndproc (msg=0x{msg:04X}); recovered");
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}

pub(super) fn progman_wnd_proc_inner(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if super::session::surface_command(hwnd, msg, w) {
        return 0;
    }
    if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_KEYDOWN | WM_SYSKEYDOWN
        | WM_CANCELMODE | WM_DISPLAYCHANGE | super::ffi::WM_KILLFOCUS)
        || (msg == super::ffi::WM_ACTIVATEAPP && w == 0)
        || (msg == super::ffi::WM_ACTIVATE && w & 0xffff == 0)
    {
        first_menu::cancel();
    }
    match msg {
        WM_WALLPAPER_ENGINE_SPLIT => 0,
        super::ffi::WM_SYSCOMMAND if w & 0xfff0 == super::ffi::SC_TASKLIST => {
            // The shell window gets this for a Windows key without any listener. The default
            // procedure would turn it into HSHELL_TASKMAN, one more route to the same menu.
            super::start_keys::forward(msg, w, l);
            0
        }
        WM_ERASEBKGND => 1,
        WM_WINDOWPOSCHANGING => {
            if l != 0 {
                let wp = unsafe { &mut *(l as *mut WINDOWPOS) };
                wp.hwnd_insert_after = HWND_BOTTOM;
            }
            0
        }
        WM_PAINT => {
            paint_desktop(hwnd);
            0
        }
        first_menu::READY => {
            first_menu::ready(hwnd, Some(w));
            0
        }
        WM_TIMER => {
            if w == first_menu::TIMER {
                first_menu::ready(hwnd, None);
            } else if w == TIMER_DESKTOP_WATCH {
                on_watch_tick();
            } else if w == TIMER_SETTING_DEBOUNCE {
                unsafe {
                    let _ = KillTimer(hwnd, TIMER_SETTING_DEBOUNCE);
                }
                on_settings_settled(hwnd);
            }
            0
        }
        file_commands::WM_MENU => {
            file_commands::show(hwnd, w);
            0
        }
        file_commands::WM_CHANGED => {
            spawn_recycle_query();
            0
        }
        WM_S2C_DESKTOP_REFRESH | WM_S2C_DEFERRED_REFRESH => {
            refresh_desktop();
            0
        }
        scan::READY => {
            scan::ready();
            0
        }
        WM_S2C_WALLPAPER_READY => {
            on_wallpaper_ready(hwnd, w, l);
            0
        }
        wallpaper::SEEN => {
            on_wallpaper_seen();
            0
        }
        types::MOVED => {
            refresh_entries(false);
            0
        }
        WM_S2C_RECYCLE_STATE => {
            on_recycle_state(w);
            0
        }
        WM_S2C_RECYCLE_RECHECK => {
            spawn_recycle_query();
            0
        }
        WM_S2C_REPAINT => {
            invalidate();
            0
        }
        super::security_cli::WM_DPICHANGED => {
            let new_dpi = ((w as u32) & 0xFFFF) as i32;
            let resolved = if (96..=480).contains(&new_dpi) {
                new_dpi
            } else {
                super::security_cli::live_window_dpi(hwnd)
            };
            let res = with_state_mut(|st| {
                st.dpi = resolved;
                let save = st.relayout(Record::NewOnly).then(|| st.layout.clone());
                (save, live_snapshot_json(st))
            });
            if let Some((save, live)) = res {
                commit(save, Some(live));
            }
            invalidate();
            0
        }
        WM_DISPLAYCHANGE => {
            on_display_change(hwnd);
            0
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            // Settings broadcasts arrive in storms (and via SendMessage from other threads while
            // we may be inside a shell call): only arm a timer here, never rebuild inline.
            unsafe {
                let _ = SetTimer(hwnd, TIMER_SETTING_DEBOUNCE, SETTING_DEBOUNCE_MS, null());
            }
            0
        }
        WM_MOUSEMOVE => {
            on_mouse_move(hwnd, w, l);
            0
        }
        drag::ASK => {
            drag::asked(hwnd);
            0
        }
        drag::LANDED => {
            drag::landed();
            0
        }
        WM_LBUTTONDOWN => {
            on_lbutton_down(hwnd, w, l);
            0
        }
        WM_LBUTTONUP => {
            on_lbutton_up(hwnd, l);
            0
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            let _ = cancel_mouse_mode();
            if msg == WM_CANCELMODE {
                release_capture_if_needed(true);
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = lparam_point(l);
            let target = with_state(|st| st.hit_test(x, y).and_then(|i| st.entries.get(i).map(|e| e.target.clone())))
                .flatten();
            if let Some(t) = target {
                open_entry(&t);
            }
            0
        }
        super::ffi::WM_RBUTTONDOWN => {
            let (x, y) = lparam_point(l);
            let hit = with_state(|st| st.hit_test(x, y)).flatten();
            first_menu::prefetch(hwnd, hit);
            if hit.is_some_and(|i| with_state(|st| st.recycle_index()) == Some(Some(i))) {
                spawn_recycle_query();
            }
            0
        }
        WM_RBUTTONUP => {
            on_rbutton_up(hwnd, l);
            0
        }
        WM_CONTEXTMENU => {
            // Keyboard menu key / Shift+F10 (lParam == -1): menu for the focused icon.
            if l as u32 == u32::MAX {
                let at = with_state(|st| {
                    keyboard_target(st.focus, &st.selected_indices())
                        .filter(|f| *f < st.positions.len() && *f < st.entries.len())
                        .map(|f| (f, st.rect_of(f)))
                }).flatten();
                let mut pt = POINT::default();
                if let Some((_, rc)) = at {
                    pt = POINT { x: rc.left + rc.width() / 2, y: rc.top + rc.height() / 2 };
                }
                let client = (pt.x, pt.y);
                unsafe {
                    let _ = ClientToScreen(hwnd, &mut pt);
                }
                if let Some((f, _)) = at {
                    first_menu::open(hwnd, f, pt);
                } else {
                    first_menu::cancel();
                    show_background_context_menu(hwnd, pt, client);
                }
            }
            0
        }
        WM_SYSKEYDOWN => match properties_key(w, l) {
            Some(true) => {
                show_selected_properties();
                0
            }
            Some(false) => 0,
            // SAFETY: Unhandled messages retain the current callback arguments.
            None => unsafe { DefWindowProcW(hwnd, msg, w, l) },
        },
        WM_KEYDOWN if file_commands::system_menu_key(w) => {
            // SAFETY: DefWindowProc owns the standard menu-key sequence.
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_KEYDOWN => {
            on_key_down(w, l);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recycle_bin_nobody_can_read_can_be_emptied_and_is_asked_less_often() {
        assert!(can_empty_recycle(None));
        assert!(!can_empty_recycle(Some(false)));
        assert!(can_empty_recycle(Some(true)));
        assert!(poll_recycle(1, true, false));
        assert!(poll_recycle(3, false, true));
        let retries = (1..=120).filter(|tick| poll_recycle(*tick, false, false));
        assert_eq!(retries.collect::<Vec<_>>(), [60, 120]);
    }

    #[test]
    fn desktop_keyboard_target_uses_selection_then_active_focus() {
        assert_eq!(keyboard_target(None, &[]), None);
        assert_eq!(keyboard_target(Some(7), &[]), Some(7));
        assert_eq!(keyboard_target(None, &[2, 8]), Some(2));
        assert_eq!(keyboard_target(Some(8), &[2, 8]), Some(8));
        assert_eq!(keyboard_target(Some(6), &[2, 8]), Some(2));
    }

    #[test]
    fn desktop_keyboard_delete_excludes_all_virtual_targets() {
        for t in [
            DesktopTarget::UserFolder(r"C:\Users\Example".into()),
            DesktopTarget::ThisPc, DesktopTarget::Network, DesktopTarget::RecycleBin,
            DesktopTarget::ControlPanel,
        ] {
            assert_eq!(t.fs_path(), None);
        }
        let p = PathBuf::from(r"C:\Users\Example\Desktop\fixture.lnk");
        assert_eq!(DesktopTarget::File(p.clone()).fs_path(), Some(p.as_path()));
    }

    #[test]
    fn copy_as_path_names_every_selected_icon_that_has_one() {
        let one = DesktopTarget::File(PathBuf::from(r"C:\Users\a\Desktop\猫 1.jpg"));
        assert_eq!(
            quoted_paths(std::slice::from_ref(&one)),
            r#""C:\Users\a\Desktop\猫 1.jpg""#
        );
        let several = [
            DesktopTarget::UserFolder(r"C:\Users\a".into()),
            DesktopTarget::ThisPc,
            one,
            DesktopTarget::Dir(PathBuf::from(r"C:\Users\a\Desktop\包 一")),
        ];
        assert_eq!(
            quoted_paths(&several),
            "\"C:\\Users\\a\"\r\n\"C:\\Users\\a\\Desktop\\猫 1.jpg\"\r\n\"C:\\Users\\a\\Desktop\\包 一\""
        );
    }

    #[test]
    fn desktop_icon_hover_draws_nothing_win7_zero_tint() {
        assert_eq!(DESKTOP_HOVER_FILL_ALPHA, 0, "Win7: no hover tint at all");
        assert_eq!(DESKTOP_HOVER_BORDER_ALPHA, 0, "Win7: no hover frame at all");
        assert_eq!(icon_highlight(false, true), None, "hover-only icons draw nothing");
        assert_eq!(icon_highlight(false, false), None);
        let sel = icon_highlight(true, false).expect("selection frame");
        assert_eq!(sel, icon_highlight(true, true).expect("selection frame"));
        assert!(
            sel.1 > 0 && sel.1 <= 110,
            "select fill alpha must be subtle translucent tint, got {}",
            sel.1
        );
        assert!(sel.3 > sel.1, "selection border is more visible than its fill");
    }

    #[test]
    fn desktop_properties_key_handles_only_initial_alt_enter() {
        let alt = 1 << 29;
        let repeat = 1 << 30;
        let keypad = 1 << 24;
        assert_eq!(properties_key(VK_RETURN, alt | 1), Some(true));
        assert_eq!(properties_key(VK_RETURN, alt | keypad), Some(true));
        assert_eq!(properties_key(VK_RETURN, alt | repeat), Some(false));
        assert_eq!(properties_key(VK_RETURN, repeat), None);
        assert_eq!(properties_key(VK_RETURN, 0), None);
        assert_eq!(properties_key(VK_ESCAPE, alt), None);
    }

    #[test]
    fn desktop_context_menu_excludes_theme_toggle_and_keeps_settings_entries() {
        assert!(DESKTOP_BG_MENU_KEYS.contains(&"desk.display_settings"));
        assert!(DESKTOP_BG_MENU_KEYS.contains(&"desk.personalize"));
        for k in DESKTOP_BG_MENU_KEYS {
            assert!(
                !k.contains("theme") && !k.contains("dark") && !k.contains("light"),
                "desktop background menu must NOT contain theme toggle key: {k}"
            );
            for lang in [
                l10n::ShellLang::ZhHans,
                l10n::ShellLang::ZhHant,
                l10n::ShellLang::Ja,
                l10n::ShellLang::En,
            ] {
                let s = l10n::tr_for(lang, k);
                assert!(!s.is_empty(), "empty label for {k} in {lang:?}");
                assert!(!s.contains("深色主题") && !s.contains("浅色主题"));
            }
        }
    }

    #[test]
    fn desktop_menu_r3_strings_exist_in_all_languages() {
        for k in [
            "r3d.auto_arrange",
            "r3d.align_grid",
            "r3d.empty_recycle",
            "r3d.open_with",
            "r3d.pin_taskbar",
            "r3d.unpin_taskbar",
            "r3d.create_shortcut",
            "r3d.shortcut_suffix",
        ] {
            for lang in [
                l10n::ShellLang::ZhHans,
                l10n::ShellLang::ZhHant,
                l10n::ShellLang::Ja,
                l10n::ShellLang::En,
            ] {
                let s = l10n::tr_for(lang, k);
                assert!(!s.trim().is_empty() && s != k, "missing {k} for {lang:?}");
            }
        }
        assert_eq!(l10n::tr_for(l10n::ShellLang::ZhHans, "r3d.empty_recycle"), "清空回收站(B)");
        assert_eq!(l10n::tr_for(l10n::ShellLang::ZhHans, "r3d.auto_arrange"), "自动排列图标(A)");
        assert_eq!(l10n::tr_for(l10n::ShellLang::ZhHans, "r3d.align_grid"), "将图标与网格对齐(I)");
    }

    #[test]
    fn safe_mode_renders_four_corner_watermarks_inside_workarea() {
        assert!(!is_safe_mode_metric(0));
        assert!(is_safe_mode_metric(1));
        assert!(is_safe_mode_metric(2));

        let wa = RECT { left: 0, top: 0, right: 1280, bottom: 756 };
        let corners = safe_mode_watermark_rects(wa, 96);
        assert_eq!(corners.len(), 4);
        // Top-left, Top-right, Bottom-left, Bottom-right
        assert_eq!(corners[0].1, DT_LEFT);
        assert_eq!(corners[1].1, DT_RIGHT);
        assert_eq!(corners[2].1, DT_LEFT);
        assert_eq!(corners[3].1, DT_RIGHT);
        for (rc, _) in corners {
            assert!(rc.left >= wa.left && rc.right <= wa.right);
            assert!(rc.top >= wa.top && rc.bottom <= wa.bottom);
            assert!(rc.width() >= 100 && rc.height() >= 16);
        }
        // Top-left watermark bottom (30) stays strictly above Safe Mode icon pad_y (36)
        assert!(corners[0].0.bottom <= s(96, 36));
    }

    #[test]
    fn safe_mode_build_watermark_formats_live_build_with_target_fallback() {
        assert_eq!(
            format_safe_mode_build_watermark(Some("26100")),
            "Microsoft Windows (Build 26100)"
        );
        assert_eq!(
            format_safe_mode_build_watermark(Some(" 26100 \r\n")),
            "Microsoft Windows (Build 26100)"
        );
        assert_eq!(
            format_safe_mode_build_watermark(Some("26200")),
            "Microsoft Windows (Build 26200)"
        );
        for value in [None, Some(""), Some("not-a-build")] {
            assert_eq!(
                format_safe_mode_build_watermark(value),
                format!("Microsoft Windows (Build {})", env!("S2C_WINDOWS_BUILD"))
            );
        }
        let live = safe_mode_build_watermark();
        let inner = live
            .strip_prefix("Microsoft Windows (Build ")
            .and_then(|s| s.strip_suffix(')'))
            .expect("live watermark format");
        assert!(!inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn transcoded_wallpaper_sync_creates_and_encodes_theme_preview() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let png_src = tmp.path().join("wall.png");
        let img = image::RgbImage::from_pixel(16, 16, image::Rgb([24, 96, 180]));
        img.save_with_format(&png_src, image::ImageFormat::Png)
            .expect("write png");

        let dst = tmp
            .path()
            .join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        assert!(sync_transcoded_wallpaper_file(&png_src, &dst, false));
        let bytes = std::fs::read(&dst).expect("read transcoded");
        assert!(bytes.len() > 32);
        // Valid JPEG SOI marker (FF D8)
        assert_eq!(&bytes[..2], &[0xFF, 0xD8]);
    }

    thread_local! {
        /// The folder a test's desktop shows, in place of the user's own.
        pub(super) static SHOWN: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    pub(super) fn state(
        entries: Vec<DesktopEntry>,
        layout: LayoutFile,
        whole: bool,
    ) -> DesktopState {
        DesktopState {
            hwnd: null_mut(),
            dpi: 96,
            origin_x: 0,
            origin_y: 0,
            screen_w: 1280,
            screen_h: 800,
            wallpaper_bmp: null_mut(),
            wp_spec: WallpaperSpec {
                path: String::new(),
                mtime: None,
                style: WpStyle::Fill,
                bg: 0,
            },
            wp_pending: None,
            wp_gen: 0,
            entries,
            positions: Vec::new(),
            selected: Vec::new(),
            focus: None,
            anchor: None,
            grid: Grid::new((0, 0, 1280, 800), (0, 0), (96, 90), (8, 6), 0),
            layout,
            fingerprint: DirFingerprint::default(),
            whole,
            mouse: MouseMode::Idle,
            drop_on: None,
            refresh_after_drag: false,
            reflow_pending: false,
            recycle_full: None,
        }
    }

    pub(super) fn entry(key: &str, target: DesktopTarget) -> DesktopEntry {
        DesktopEntry {
            key: key.to_owned(),
            label: key.to_owned(),
            target,
            icon: 0,
        }
    }

    /// The desktop comes up with the system's icons; a shortcut to a dead server can keep the files
    /// away for minutes. What the user does meanwhile must not cost the files their places.
    #[test]
    fn the_places_of_the_files_outlast_the_time_before_they_are_there() {
        let mut layout = LayoutFile::default();
        layout.positions.insert("file".to_owned(), [500, 300]);
        let this_pc = || vec![entry("pc", DesktopTarget::ThisPc)];
        let mut early = state(this_pc(), layout.clone(), false);
        assert!(!early.relayout(Record::NewOnly), "nothing worth saving");
        assert_eq!(early.layout.positions, layout.positions);
        // A larger icon size is saved, the places stay out of it.
        assert!(early.relayout(Record::All));
        assert_eq!(early.layout.positions, layout.positions);
        // An icon the user drags is remembered next to them.
        early.record_all(&early.keys());
        assert_eq!(early.layout.positions["file"], [500, 300]);
        assert!(early.layout.positions.contains_key("pc"));

        // With the files there, a place nobody has any more goes, as before.
        let mut later = state(this_pc(), layout, true);
        assert!(later.relayout(Record::All));
        assert!(!later.layout.positions.contains_key("file"));
    }

    #[test]
    fn desktop_wallpaper_empty_value_means_solid_colour_not_img0() {
        let default = r"C:\Windows\Web\Wallpaper\Windows\img0.jpg";
        let all_exist = |_: &Path| true;
        let none_exist = |_: &Path| false;
        // Missing value (fresh profile) -> default image.
        assert_eq!(wallpaper_from_value(None, all_exist, default), default);
        assert_eq!(wallpaper_from_value(None, none_exist, default), "");
        // Present but empty -> solid colour (this was the bug: it fell back to img0.jpg).
        assert_eq!(wallpaper_from_value(Some(""), all_exist, default), "");
        assert_eq!(wallpaper_from_value(Some("   "), all_exist, default), "");
        // Pointing to a missing file -> solid colour.
        assert_eq!(wallpaper_from_value(Some(r"D:\gone.jpg"), none_exist, default), "");
        // Valid file -> used.
        assert_eq!(wallpaper_from_value(Some(r" D:\pic.png "), all_exist, default), r"D:\pic.png");
    }

    #[test]
    fn desktop_background_rgb_triplet_roundtrip() {
        assert_eq!(parse_rgb_triplet("58 110 165"), Some(0x00A5_6E3A));
        assert_eq!(parse_rgb_triplet(" 0 0 0 "), Some(0));
        assert_eq!(parse_rgb_triplet("255 255 255"), Some(0x00FF_FFFF));
        assert_eq!(parse_rgb_triplet("256 0 0"), None);
        assert_eq!(parse_rgb_triplet("1 2"), None);
        assert_eq!(parse_rgb_triplet("1 2 3 4"), None);
        assert_eq!(parse_rgb_triplet("a b c"), None);
        assert_eq!(format_rgb_triplet(0x00A5_6E3A), "58 110 165");
        let c = parse_rgb_triplet(&format_rgb_triplet(0x00AB_CDEF)).expect("roundtrip");
        assert_eq!(c, 0x00AB_CDEF);
    }

    #[test]
    fn desktop_wallpaper_style_registry_mapping() {
        assert_eq!(WpStyle::from_registry(Some("10"), Some("0")), WpStyle::Fill);
        assert_eq!(WpStyle::from_registry(Some("6"), None), WpStyle::Fit);
        assert_eq!(WpStyle::from_registry(Some("2"), Some("0")), WpStyle::Stretch);
        assert_eq!(WpStyle::from_registry(Some("0"), Some("1")), WpStyle::Tile);
        assert_eq!(WpStyle::from_registry(Some("0"), Some("0")), WpStyle::Center);
        assert_eq!(WpStyle::from_registry(Some("22"), Some("0")), WpStyle::Span);
        assert_eq!(WpStyle::from_registry(None, None), WpStyle::Fill);
        for st in [WpStyle::Center, WpStyle::Tile, WpStyle::Stretch, WpStyle::Fit, WpStyle::Fill, WpStyle::Span] {
            let (a, b) = st.registry_values();
            assert_eq!(WpStyle::from_registry(Some(a), Some(b)), st);
            assert_eq!(WpStyle::from_dwpos(st.to_dwpos()), Some(st));
        }
    }

    fn px(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2]] // B G R
    }

    #[test]
    fn desktop_wallpaper_compose_solid_fit_center_tile_fill() {
        let bg = 0x00FF_0000; // COLORREF blue (B=FF)
        let mons = [(0, 0, 8, 8)];
        // Solid colour mode.
        let solid = compose_wallpaper(None, WpStyle::Fill, bg, 8, 8, &mons);
        assert!(solid.chunks_exact(4).all(|p| p == [0xFF, 0, 0, 255]));

        let red = image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255]));
        // Fit: 4x2 -> 8x4 centred vertically, background colour above/below.
        let fit = compose_wallpaper(Some(&red), WpStyle::Fit, bg, 8, 8, &mons);
        assert_eq!(px(&fit, 8, 4, 0), [0xFF, 0, 0], "bar above is background");
        assert_eq!(px(&fit, 8, 4, 4), [0, 0, 0xFF], "image in the middle");
        assert_eq!(px(&fit, 8, 4, 7), [0xFF, 0, 0], "bar below is background");
        // Center: original size, background around.
        let center = compose_wallpaper(Some(&red), WpStyle::Center, bg, 8, 8, &mons);
        assert_eq!(px(&center, 8, 0, 0), [0xFF, 0, 0]);
        assert_eq!(px(&center, 8, 3, 3), [0, 0, 0xFF]);
        // Tile + Fill + Stretch + Span cover everything.
        for st in [WpStyle::Tile, WpStyle::Fill, WpStyle::Stretch, WpStyle::Span] {
            let out = compose_wallpaper(Some(&red), st, bg, 8, 8, &mons);
            assert!(
                out.chunks_exact(4).all(|p| p[2] > 200 && p[0] < 50),
                "{st:?} must cover the whole monitor"
            );
        }
    }

    #[test]
    fn desktop_fingerprint_detects_create_rename_and_overwrite() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let d = vec![tmp.path().to_path_buf()];
        let f0 = fingerprint_dirs(&d);
        std::fs::write(tmp.path().join("a.lnk"), b"1").expect("write");
        let f1 = fingerprint_dirs(&d);
        assert_ne!(f0, f1, "create");
        std::fs::rename(tmp.path().join("a.lnk"), tmp.path().join("b.lnk")).expect("rename");
        let f2 = fingerprint_dirs(&d);
        assert_ne!(f1, f2, "rename");
        assert_eq!(f1.count, f2.count);
        std::fs::write(tmp.path().join("b.lnk"), b"longer content").expect("overwrite");
        let f3 = fingerprint_dirs(&d);
        assert_ne!(f2, f3, "overwrite");
        std::fs::write(tmp.path().join("desktop.ini"), b"x").expect("write");
        assert_eq!(fingerprint_dirs(&d).count, 1, "desktop.ini ignored");
    }

    #[test]
    fn desktop_icon_location() {
        assert_eq!(
            parse_icon_location(r"%SystemRoot%\System32\imageres.dll,-55"),
            (r"%SystemRoot%\System32\imageres.dll".to_owned(), -55)
        );
        assert_eq!(parse_icon_location(r#""C:\x.ico""#), (r"C:\x.ico".to_owned(), 0));
    }

    #[test]
    fn desktop_spatial_navigation_and_rect_helpers() {
        let pos = [(0, 0), (0, 100), (100, 0), (100, 100)];
        assert_eq!(spatial_neighbor(&pos, 0, (0, 1)), Some(1));
        assert_eq!(spatial_neighbor(&pos, 0, (1, 0)), Some(2));
        assert_eq!(spatial_neighbor(&pos, 3, (0, -1)), Some(2));
        assert_eq!(spatial_neighbor(&pos, 0, (0, -1)), None);
        let band = norm_rect((50, 50), (10, 10));
        assert_eq!(band, RECT { left: 10, top: 10, right: 50, bottom: 50 });
        assert!(rects_intersect(&band, &RECT { left: 40, top: 40, right: 90, bottom: 90 }));
        assert!(!rects_intersect(&band, &RECT { left: 50, top: 0, right: 90, bottom: 90 }));
    }

    #[test]
    fn desktop_wndproc_state_access_never_panics_when_reentered() {
        // A nested (re-entrant) access while a mutable borrow is held must yield None, not panic.
        DESKTOP.with(|c| {
            let _outer = c.borrow_mut();
            assert!(with_state(|_| ()).is_none());
            assert!(with_state_mut(|_| ()).is_none());
        });
        // refresh_desktop without a desktop is a harmless no-op.
        refresh_desktop();
    }
}
