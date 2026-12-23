//! Pure-Rust Left or Centered Never-Combine Taskbar (`Shell_TrayWnd` + `SetTaskmanWindow`
//! + `RegisterShellHookWindow` + `SPI_SETWORKAREA` + `WM_COPYDATA` `SHELLTRAYDATA` Receiver
//! + Kernel-Native `RegisterHotKey` + `WM_SYSCOMMAND(SC_TASKLIST)` + `0x5B4` Graceful Exit).
//!
//! Strictly ZERO Arke/Argus third-party tray icons and ZERO "Quit" menus!

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use parking_lot::Mutex;
use s2c_ipc_contract::ThemeTokens;

use super::ffi::{
    AppendMenuW, BeginPaint, BitBlt, COPYDATASTRUCT, CS_DBLCLKS, ChangeWindowMessageFilterEx,
    ClientToScreen, CloseHandle, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen,
    CreatePopupMenu, CreateSolidBrush, CreateWindowExW, DI_NORMAL, DT_CENTER, DT_LEFT,
    DefWindowProcW, DeleteDC, DeleteObject, DeregisterShellHookWindow, DestroyIcon, DestroyMenu,
    DestroyWindow, DrawIconEx, EndPaint, EnumWindows, FW_BOLD, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD,
    FillRect, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAsyncKeyState, GetClassNameW, GetClientRect,
    GetForegroundWindow, GetLocalTime, GetModuleHandleW, GetSystemMetrics, GetTickCount64,
    GetWindow, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, HICON, HSHELL_FLASH,
    HSHELL_REDRAW, HSHELL_RUDEAPPACTIVATED, HSHELL_WINDOWACTIVATED, HSHELL_WINDOWCREATED,
    HSHELL_WINDOWDESTROYED, HWND, HWND_TOPMOST, InvalidateRect, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, KillTimer, LPARAM, LRESULT, LineTo, LoadCursorW, MF_SEPARATOR,
    MF_STRING, MOD_NOREPEAT, MOD_WIN, MoveToEx, OpenProcess, PAINTSTRUCT, POINT,
    PROCESS_QUERY_LIMITED_INFORMATION, PS_SOLID, PostMessageW, PostQuitMessage,
    QueryFullProcessImageNameW, RECT, RegisterClassExW, RegisterHotKey, RegisterShellHookWindow,
    RegisterWindowMessageW, ReleaseCapture, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, SC_TASKLIST,
    SM_CXSCREEN, SM_CYSCREEN, SPI_SETWORKAREA, SPIF_SENDCHANGE, SRCCOPY, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, SWP_SHOWWINDOW, SYSTEMTIME, SelectObject, SetBkMode, SetCapture, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TRANSPARENT, UnregisterHotKey, UpdateWindow, VK_LWIN, VK_PAUSE, VK_RWIN,
    WM_APP, WM_APP_S2C_OPEN_START, WM_APP_S2C_PROBE_TRAY_COUNT, WM_APP_S2C_REFRESH_DESKTOP,
    WM_APP_S2C_TOGGLE_START, WM_APP_S2C_TOGGLE_THEME, WM_COPYDATA, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_EXPLORER_EXIT, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSELEAVE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SYSCOMMAND, WM_TIMER,
    WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE, draw_text_line, fill_round_rect,
    from_wide_nul, get_path_icon, get_taskman_window, is_light_system_theme, is_window_cloaked,
    make_font, open_run_dialog, set_light_theme, set_taskman_window, set_window_dark_and_round,
    shell_launch, shell_launch_verb, sync_uxtheme_menu_mode, track_mouse_leave, wide,
};
use super::flyouts::{self, FlyoutKind};
use super::l10n;
use super::chord_release::{Goal as ChordGoal, Pending as PendingChord, Step as ChordStep};
use super::net_flyout;
use super::shell_loop;
mod action_center;
mod app_command;
mod bubble;
mod fullscreen;
mod more_keys;
mod numbers;
mod picture;
#[cfg(test)]
mod stage;
mod switcher;
mod taskband;
mod tray;
mod walk;
mod window_icon;
use super::start_menu;
use super::session::{self, PowerAction};
use super::minimize_keys;
use super::keyboard::picker;
use super::window_cycle::{Desktop, Others, Request, Transition, Window, WindowCycle};
use super::taskbar_pins::{self, PinStore, WM_S2C_TASKBAR_PINS_CHANGED};

const TIMER_SYNC: usize = 401;
const TIMER_FOCUS: usize = 402;
const TIMER_CHORD: usize = 403;
const TASKBAR_HEIGHT_DIP: i32 = 44;
/// Worker → UI: freshly loaded pins are waiting in [`PIN_RESULT`].
const WM_S2C_PINS_LOADED: u32 = WM_APP + 0x263;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_MBUTTONUP: u32 = 0x0208;
const MK_SHIFT: usize = 0x0004;
const SM_CXDRAG: i32 = 68;
const MSGFLT_ALLOW: u32 = 1;
const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x0000_0001;
const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x0000_0010;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FindFirstChangeNotificationW(path: *const u16, watch_subtree: i32, filter: u32) -> *mut std::ffi::c_void;
    fn FindNextChangeNotification(h: *mut std::ffi::c_void) -> i32;
    fn FindCloseChangeNotification(h: *mut std::ffi::c_void) -> i32;
    fn WaitForSingleObject(h: *mut std::ffi::c_void, ms: u32) -> u32;
}

const HK_WIN_E: i32 = 1;
const HK_WIN_R: i32 = 2;
const HK_WIN_D: i32 = 3;
const HK_WIN_X: i32 = 4;
const HK_WIN_I: i32 = 6;
const HK_WIN_PAUSE: i32 = 7;
/// win32k keeps Win+Space for itself. `start_keys::hook` reports it, nobody registers it.
const HK_WIN_SPACE: i32 = 8;
const SHELL_HOTKEYS: [(i32, u32); 6] = [
    (HK_WIN_E, b'E' as u32),
    (HK_WIN_R, b'R' as u32),
    (HK_WIN_D, b'D' as u32),
    (HK_WIN_X, b'X' as u32),
    (HK_WIN_I, b'I' as u32),
    (HK_WIN_PAUSE, VK_PAUSE),
];

/// The immersive runtime takes these two when it starts first.
const EARLY_HOTKEYS: [i32; 2] = [HK_WIN_X, HK_WIN_I];
thread_local! {
    static EARLY_REGISTERED: Cell<usize> = const { Cell::new(0) };
}

/// Before the immersive runtime starts. `start_keys::inbox` forwards them to the taskbar.
pub(super) fn register_shell_chords() {
    let inbox = super::start_keys::inbox();
    if inbox.is_null() {
        return;
    }
    let mut registered = 0;
    for (id, vk) in SHELL_HOTKEYS {
        if !EARLY_HOTKEYS.contains(&id) {
            continue;
        }
        // SAFETY: a fixed ID on a window of this thread.
        if unsafe { RegisterHotKey(inbox, id, MOD_WIN | MOD_NOREPEAT, vk) } != 0 {
            registered |= 1usize << id;
        } else {
            log::info!("s2c-chord: early id={id} not granted: {}", std::io::Error::last_os_error());
        }
    }
    log::info!("s2c-chord: early hotkeys mask={registered:#x}");
    EARLY_REGISTERED.set(registered);
    more_keys::register_early(inbox);
}

#[derive(Clone, PartialEq)]
struct TaskItem {
    hwnd: HWND,
    title: String,
    /// The window's own. `None` when it has none that can be seen.
    icon: Option<std::rc::Rc<picture::Picture>>,
    /// Presentation only. Never use this path for launch or pin identity.
    fallback_icon: Option<&'static str>,
    active: bool,
    minimized: bool,
    /// Full image path of the owning process (original case; empty when not queryable).
    exe_path: String,
    /// [`taskbar_pins::normalize_key`] of `exe_path`.
    exe_key: String,
}

impl TaskItem {
    fn icon_source(&self) -> &str {
        self.fallback_icon.unwrap_or(&self.exe_path)
    }
}

/// One pinned shortcut (owns its icon).
struct PinButton {
    lnk: PathBuf,
    name: String,
    title: String,
    target: Option<PathBuf>,
    args: String,
    key: String,
    icon: HICON,
}

impl Drop for PinButton {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

/// Left button pressed on a task / pin button (click on release, drag to reorder pins).
#[derive(Clone, Copy)]
struct Press {
    hit: BarHit,
    x: i32,
    pin: Option<usize>,
    shift: bool,
    dragging: bool,
    drop_index: usize,
    marker_x: i32,
}

/// One taskbar button position: a pinned app without windows, or a window (optionally belonging
/// to a pinned app, in which case it is drawn at the pin's position — never combined).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Pin(usize),
    Window { task: usize, pin: Option<usize> },
}

/// Win7 never-combine merge: every pin in order, replaced by its running windows (matched by
/// process image key) when it has any; unpinned windows follow in their stable order.
pub(crate) fn plan_slots(pin_keys: &[&str], task_keys: &[&str]) -> Vec<Slot> {
    let mut used = vec![false; task_keys.len()];
    let mut out = Vec::with_capacity(pin_keys.len() + task_keys.len());
    for (pi, pk) in pin_keys.iter().enumerate() {
        let mut any = false;
        if !pk.is_empty() {
            for (ti, tk) in task_keys.iter().enumerate() {
                if !used[ti] && tk == pk {
                    used[ti] = true;
                    any = true;
                    out.push(Slot::Window { task: ti, pin: Some(pi) });
                }
            }
        }
        if !any {
            out.push(Slot::Pin(pi));
        }
    }
    out.extend((0..task_keys.len()).filter(|&ti| !used[ti]).map(|ti| Slot::Window { task: ti, pin: None }));
    out
}

/// Insertion index (among the pins without the dragged one) for a drop at `x`, given each pin
/// group's `(pin index, left, right)` in display order.
pub(crate) fn drop_index_for(groups: &[(usize, i32, i32)], dragged: usize, x: i32) -> usize {
    groups
        .iter()
        .filter(|(pi, _, _)| *pi != dragged)
        .filter(|(_, l, r)| (l + r) / 2 < x)
        .count()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarHit {
    StartButton,
    QuickExplorer,
    TaskBtn(usize),
    PinBtn(usize),
    /// The list of what has no room.
    MoreBtn,
    ThirdPartyTray(usize),
    ImeBtn,
    NetBtn,
    BtBtn,
    BatteryBtn,
    VolBtn,
    ClockBtn,
    ShowDesktop,
}

struct TaskbarState {
    hwnd: HWND,
    shell_hook_msg: u32,
    dpi: i32,
    screen_w: i32,
    centered: bool,
    screen_h: i32,
    bar_h: i32,
    is_dark: bool,
    tokens: ThemeTokens,
    explorer_icon: HICON,
    tasks: Vec<TaskItem>,
    task_icons: super::menu_icons::MenuIcons,
    tray_icons: tray::Icons,
    /// The icon that has the pressed mouse button.
    tray_press: Option<tray::Who>,
    hits: Vec<(RECT, BarHit)>,
    hover: Option<usize>,
    ime_label: String,
    last_foreground: Option<Window>,
    vol_pct: u32,
    vol_muted: bool,
    last_vol_tick: u32,
    bt_present: bool,
    bat_status: Option<(u8, bool)>,
    pins: Vec<PinButton>,
    /// `(pin index, rect)` of every pin group drawn in the last paint (display order).
    pin_groups: Vec<(usize, RECT)>,
    /// What had no room in the last paint.
    more: Vec<Slot>,
    press: Option<Press>,
    /// The keyboard is on the taskbar.
    walk: Option<walk::Walk>,
    /// The keyboard went from there into a menu or a panel, and into no other window since.
    opened_from: Option<walk::Walk>,
    tick: u32,
    last_minute: u16,
    last_glyph: Option<net_flyout::NetGlyph>,
}

impl Drop for TaskbarState {
    fn drop(&mut self) {
        if !self.explorer_icon.is_null() {
            unsafe {
                let _ = DestroyIcon(self.explorer_icon);
            }
        }
    }
}

thread_local! {
    static RELEASE_CHORD: Cell<Option<PendingChord>> = const {Cell::new(None)};
    static RETURN_FOCUS: Cell<Option<super::foreground::ReturnFocus>> = const {Cell::new(None)};
    /// Threads that did not answer during this show-desktop request. Each is asked only once.
    static SILENT: RefCell<Vec<u32>> = const {RefCell::new(Vec::new())};
    static FRAME_TASKS: RefCell<HashMap<Window, (String, String)>> = RefCell::new(HashMap::new());
    static SHOW_DESKTOP: WindowCycle = const { WindowCycle::new() };
    static OTHERS: WindowCycle = const { WindowCycle::new() };
    static MINIMIZE_KEYS: Cell<minimize_keys::Bindings> = const { Cell::new(minimize_keys::Bindings::None) };
    static RESTORE_MINIMIZED_LAYOUT: Cell<bool> = const { Cell::new(false) };
    static SYNC_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TASKBAR: RefCell<Option<TaskbarState>> = const { RefCell::new(None) };
}

static WIN_KEY_TRAY_HWND: AtomicUsize = AtomicUsize::new(0);

/// Open or close Start for a key. Every route ends here.
fn start_request(hwnd: HWND, source: super::start_keys::Source, time: u32) {
    let again = match source {
        super::start_keys::Source::Key => (super::start_keys::BY_KEY, time as LPARAM),
        super::start_keys::Source::System => (0, 0),
    };
    if shell_loop::leave_menu(hwnd, WM_APP_S2C_TOGGLE_START, again.0, again.1) {
        return;
    }
    if super::start_keys::accept(source, time) {
        cancel_chord(hwnd);
        start_menu::toggle_by_key();
        super::start_keys::finished();
        // SAFETY: redraw the Start button of the live taskbar.
        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
    }
    super::start_keys::keyboard_settled();
}

pub(super) fn owns_primary_tray(hwnd: HWND) -> bool {
    !hwnd.is_null() && WIN_KEY_TRAY_HWND.load(Ordering::Acquire) == hwnd as usize
}

/// A menu closed and nothing was chosen in it.
pub(super) fn menu_left(owner: HWND) {
    if owns_primary_tray(owner)
        // SAFETY: the window of this thread that has the keyboard.
        && unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() }.0 == owner
    {
        walk::again(owner);
    }
}

/// `SHQueryUserNotificationState` asks the taskbar with this message and gives its answer to the
/// program. Without one the program gets 0, which stands for nothing, and may never notify.
const WM_NOTIFICATION_STATE: u32 = 0x4EF;

fn notification_state(present: bool, full_screen: bool) -> LRESULT {
    use windows::Win32::UI::Shell::{QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY, QUNS_NOT_PRESENT};
    let state = if !present {
        QUNS_NOT_PRESENT
    } else if full_screen {
        QUNS_BUSY
    } else {
        QUNS_ACCEPTS_NOTIFICATIONS
    };
    state.0 as LRESULT
}

/// Confirm taskbar ownership after the runtime and the shell windows are ready.
pub fn reassert_taskman_ownership() {
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    if !tray.is_null() && unsafe { IsWindow(tray) != 0 } && get_taskman_window() != tray {
        let _ = set_taskman_window(tray);
    }
}

/// Reserved chords must reach USER32 as a whole. Swallowing X or Space
/// alone turns Win-up into a bare Windows key in the shell broker.
fn observe_reserved(id: i32) -> bool {
    matches!(id, HK_WIN_SPACE | HK_WIN_X)
}

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

pub(super) fn centered() -> bool {
    super::ffi::reg_read_dword(
        super::ffi::HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        "TaskbarAl",
    ).unwrap_or(1) == 1
}

fn apply_work_area(screen_w: i32, screen_h: i32, bar_h: i32) {
    let mut wa = RECT {
        left: 0,
        top: 0,
        right: screen_w,
        bottom: (screen_h - bar_h).max(200),
    };
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, (&raw mut wa).cast(), SPIF_SENDCHANGE);
    }
}

fn resync_taskbar_metrics(hwnd: HWND, forced_dpi: Option<i32>) {
    let dpi = forced_dpi
        .filter(|d| (96..=480).contains(d))
        .unwrap_or_else(|| super::security_cli::live_window_dpi(hwnd));
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    let bar_h = s(dpi, TASKBAR_HEIGHT_DIP);
    let geom_changed = TASKBAR.with(|c| {
        let mut b = c.borrow_mut();
        let Some(st) = b.as_mut() else {
            return false;
        };
        let changed = st.dpi != dpi || st.screen_w != sw || st.screen_h != sh || st.bar_h != bar_h;
        st.dpi = dpi;
        st.screen_w = sw;
        st.screen_h = sh;
        st.bar_h = bar_h;
        changed
    });
    if geom_changed {
        apply_work_area(sw, sh, bar_h);
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, sh - bar_h, sw, bar_h, SWP_SHOWWINDOW | super::ffi::SWP_NOACTIVATE);
        }
        fullscreen::raised();
        fullscreen::follow(hwnd);
    }
    unsafe {
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Windows otherwise draws a caption for every minimized task just above the
/// tray. ARW_HIDE is the documented way to suppress these captions without
/// hiding apps from the task list, mutating restore rectangles or moving live
/// windows. Only the desktop owner sets it, for this session, never the profile.
/// https://learn.microsoft.com/windows/win32/api/winuser/ns-winuser-minimizedmetrics
fn taskbar_minimized_layout(install: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        ARW_HIDE, MINIMIZEDMETRICS, SPI_GETMINIMIZEDMETRICS, SPI_SETMINIMIZEDMETRICS,
    };
    if (install && !super::is_shell_owner()) || (!install && !RESTORE_MINIMIZED_LAYOUT.get()) {
        return;
    }
    let size = size_of::<MINIMIZEDMETRICS>() as u32;
    let mut metrics = MINIMIZEDMETRICS { cbSize: size, ..Default::default() };
    // SAFETY: user32 fills the exact, initialized MINIMIZEDMETRICS structure.
    if unsafe { SystemParametersInfoW(SPI_GETMINIMIZEDMETRICS.0, size, (&raw mut metrics).cast(), 0) } == 0 {
        log::warn!("s2c-shell: cannot read minimized layout: {}", std::io::Error::last_os_error());
        return;
    }
    let before = metrics.iArrange.0;
    if install { metrics.iArrange.0 |= ARW_HIDE; } else { metrics.iArrange.0 &= !ARW_HIDE; }
    let after = metrics.iArrange.0;
    if before == after {
        log::info!("s2c-shell: minimized layout already 0x{before:x}");
        return;
    }
    // SAFETY: preserve current sizes, spacing and direction. No SPIF_UPDATEINIFILE.
    if unsafe { SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS.0, size, (&raw mut metrics).cast(), 0) } != 0 {
        RESTORE_MINIMIZED_LAYOUT.set(install);
        log::info!("s2c-shell: minimized layout 0x{before:x} -> 0x{after:x}");
    } else {
        log::warn!("s2c-shell: cannot set minimized layout: {}", std::io::Error::last_os_error());
    }
}

pub fn create_taskbar_window() -> HWND {
    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("Shell_TrayWnd");
    let title = wide("");
    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: 0x0003 | CS_DBLCLKS,
        lpfn_wnd_proc: Some(taskbar_wnd_proc),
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

    let mut dpi = super::security_cli::live_window_dpi(null_mut());
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    let mut bar_h = s(dpi, TASKBAR_HEIGHT_DIP);
    let is_dark = !is_light_system_theme();

    // A no-activate top-level window cannot receive normal mouse activation.
    // Only an actual Start click can request activation via WM_MOUSEACTIVATE.
    // Keep both initial placement and DPI changes nonactivating.
    let start_click = super::installation::coexisting() || super::installation::native_desktop();
    let passive = if start_click { 0 } else { WS_EX_NOACTIVATE };
    // SAFETY: the registered class and window text live through creation on this thread.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | passive,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | (if start_click { 0 } else { WS_VISIBLE }) | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0,
            sh - bar_h,
            sw,
            bar_h,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return null_mut();
    }
    dpi = super::security_cli::live_window_dpi(hwnd);
    bar_h = s(dpi, TASKBAR_HEIGHT_DIP);

    set_window_dark_and_round(hwnd, is_dark, false);
    apply_work_area(sw, sh, bar_h);
    let _ = set_taskman_window(hwnd);
    taskbar_minimized_layout(true);
    WIN_KEY_TRAY_HWND.store(hwnd as usize, Ordering::Release);
    unsafe {
        let _ = RegisterShellHookWindow(hwnd);
    }
    let shell_hook_msg = unsafe { RegisterWindowMessageW(wide("SHELLHOOK").as_ptr()) };

    let mut registered = EARLY_REGISTERED.get();
    // win32k answers Win+Space itself, so it is always read from the key stream.
    let mut replaced = vec![super::start_keys::Chord { id: HK_WIN_SPACE, vk: 0x20, shared: true }];
    for (id, vk) in SHELL_HOTKEYS {
        // SAFETY: a fixed ID on the taskbar window this thread has just created.
        if registered & (1usize << id) != 0
            || unsafe { RegisterHotKey(hwnd, id, MOD_WIN | MOD_NOREPEAT, vk) } != 0
        {
            registered |= 1usize << id;
        } else {
            log::info!("s2c-shell: hotkey id={id} not granted, read from the key stream: {}", std::io::Error::last_os_error());
            replaced.push(super::start_keys::Chord { id, vk, shared: observe_reserved(id) });
        }
    }
    replaced.extend(more_keys::register_late(hwnd));
    super::start_keys::hook::start(hwnd, !super::installation::has_inbox_start(), replaced);
    // The native runtime has already had its opportunity. Never add N to
    // SHELL_HOTKEYS: an unavailable notification key must stay with its owner.
    action_center::register(hwnd);
    log::info!("s2c-shell: registered hotkeys mask={registered:#x}");
    // Ask USER32 after tray creation. Do not use the compatibility handler
    // for either M chord if the system or another application already owns it.
    let bindings = minimize_keys::Bindings::acquire(
        |id, flags, key| {
            // SAFETY: this thread created the tray and owns this distinct ID.
            let ok = unsafe { RegisterHotKey(hwnd, id, flags, key) } != 0;
            if !ok {
                log::info!("s2c-shell: minimize key id={id} unavailable error={}", std::io::Error::last_os_error());
            }
            ok
        },
        |id| release_minimize_key(hwnd, id),
    );
    MINIMIZE_KEYS.set(bindings);
    log::info!("s2c-shell: minimize keys {bindings:?}");
    super::ffi::allow_uipi_reload_messages(hwnd);

    let explorer_icon = get_path_icon(&super::installation::shell_icon(), false, false);
    let caps = start_menu::capabilities::initial();
    let (vol_pct, vol_muted) = (100, false);

    TASKBAR.with(|c| {
        *c.borrow_mut() = Some(TaskbarState {
            hwnd,
            shell_hook_msg,
            dpi,
            screen_w: sw,
            centered: centered(),
            screen_h: sh,
            bar_h,
            is_dark,
            tokens: ThemeTokens::for_mode(is_dark, false),
            explorer_icon,
            tasks: Vec::new(),
            task_icons: super::menu_icons::MenuIcons::default(),
            tray_icons: tray::Icons::default(),
            tray_press: None,
            hits: Vec::new(),
            hover: None,
            ime_label: detect_ime_label(),
            last_foreground: None,
            vol_pct,
            vol_muted,
            last_vol_tick: 0,
            bt_present: caps.bluetooth,
            bat_status: flyouts::query_battery_status(),
            pins: Vec::new(),
            pin_groups: Vec::new(),
            more: Vec::new(),
            press: None,
            walk: None,
            opened_from: None,
            tick: 0,
            last_minute: u16::MAX,
            last_glyph: None,
        });
    });

    if super::ffi::current_process_elevation() == Some(false) {
        // Do not make a high-integrity shell receptive to lower-integrity messages.
        unsafe {
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_S2C_TASKBAR_PINS_CHANGED, MSGFLT_ALLOW, null_mut());
        }
    }
    // SAFETY: the tray owns this HWND until destroy_taskbar. No UIPI exception
    // for file drops: the regular shell only accepts same-integrity drops.
    unsafe { windows::Win32::UI::Shell::DragAcceptFiles(windows::Win32::Foundation::HWND(hwnd), true) };
    super::app_catalog::refresh(hwnd, true);
    request_pin_reload(hwnd);
    start_pin_watcher(hwnd);
    net_flyout::request_tray_probe();
    taskband::attach(hwnd);
    sync_task_windows();

    // SAFETY: our window is initialized and all coordinates are in screen pixels.
    unsafe {
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, 0, sh - bar_h, sw, bar_h, SWP_SHOWWINDOW | super::ffi::SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, super::ffi::SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(hwnd);
        let _ = SetTimer(hwnd, TIMER_SYNC, shell_loop::TICK_MS, null());
    }
    fullscreen::raised();
    hwnd
}

fn release_minimize_key(hwnd: HWND, id: i32) -> bool {
    // SAFETY: the ID has a successful registration on the current tray.
    let ok = unsafe { UnregisterHotKey(hwnd, id) } != 0;
    if !ok {
        log::warn!("s2c-shell: release minimize key id={id} error={}", std::io::Error::last_os_error());
    }
    ok
}

pub fn destroy_taskbar() {
    // Destroys the window behind the early hotkeys, which ends their registration.
    super::start_keys::release();
    let early = EARLY_REGISTERED.replace(0);
    super::restore_stack::cancel();
    taskbar_minimized_layout(false);
    WIN_KEY_TRAY_HWND.store(0, Ordering::Release);
    let hwnd = TASKBAR.with(|c| c.borrow_mut().take().map(|st| st.hwnd));
    let bindings = MINIMIZE_KEYS.replace(minimize_keys::Bindings::None);
    if let Some(h) = hwnd
        && !h.is_null()
        && unsafe { IsWindow(h) != 0 }
    {
        picker::shutdown(h);
        switcher::close();
        more_keys::release(h);
        action_center::release(h);
        bubble::close_all();
        taskband::detach();
        bindings.release(|id| {
            release_minimize_key(h, id);
        });
        unsafe {
            let _ = KillTimer(h, TIMER_SYNC);
            let _ = KillTimer(h, TIMER_FOCUS);
            let _ = KillTimer(h, TIMER_CHORD);
            RELEASE_CHORD.set(None);
            for (id, _) in SHELL_HOTKEYS {
                if early & (1usize << id) == 0 {
                    let _ = UnregisterHotKey(h, id);
                }
            }
            let _ = DeregisterShellHookWindow(h);
            let _ = DestroyWindow(h);
        }
    }
}

fn input_windows() -> (HWND, HWND) {
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    let saved = TASKBAR.with(|c| c.try_borrow().ok()
        .and_then(|b| b.as_ref().and_then(|state| state.last_foreground)));
    let prior = saved.map_or(null_mut(), |window| window.hwnd as HWND);
    let prior = if super::foreground::window(prior) == saved { prior } else { null_mut() };
    (tray, prior)
}

/// WM_MOUSEACTIVATE can briefly make GetForegroundWindow null, followed by
/// the tray. Retain a verified application identity before opening the menu.
pub(super) fn start_return_target(front: HWND) -> Option<Window> {
    let (tray, prior) = input_windows();
    let candidate = if front.is_null() || front == tray { prior } else { front };
    let target = super::foreground::window(candidate)?;
    if !is_taskbar_window(candidate) || ShellDesktop.is_minimized(target) != Some(false) {
        return None;
    }
    // A stale or hidden app must not take input when the menu is dismissed.
    let first = task_windows().into_iter().find(|&hwnd| {
        hwnd != super::desktop::desktop_hwnd()
            // SAFETY: the handle can close during this observation.
            && unsafe { IsIconic(hwnd) == 0 }
    });
    (first == Some(candidate)).then_some(target)
}

pub(super) fn return_from_start(menu: HWND, target: Window) {
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    let current = super::foreground::current();
    if current == target.hwnd as HWND {
        return;
    }
    let visible = if is_window_cloaked(current) { null_mut() } else { current };
    if super::start_focus::may_return(visible as usize, menu as usize, tray as usize,
            super::desktop::desktop_hwnd() as usize)
        && ShellDesktop.is_minimized(target) == Some(false)
        && is_taskbar_window(target.hwnd as HWND)
        && super::foreground::current() == current
    {
        ShellDesktop.focus(target);
        log::info!("s2c-start: keyboard returned to target={:#x} observed={:#x}",
            target.hwnd, super::foreground::current() as usize);
    }
}

fn detect_ime_label() -> String {
    let (tray, prior) = input_windows();
    super::keyboard::label(tray, prior)
}

fn cancel_chord(tray: HWND) {
    if RELEASE_CHORD.take().is_some() {
        // SAFETY: kill only the timer attached to our live tray.
        unsafe { let _ = KillTimer(tray, TIMER_CHORD); }
    }
}

fn after_chord(tray: HWND, goal: ChordGoal) {
    // SAFETY: no owner or application is modified by these queries.
    let origin = ShellDesktop.foreground();
    let now = unsafe { GetTickCount64() };
    RELEASE_CHORD.set(Some(PendingChord::new(goal, origin, now)));
    // SAFETY: no callback. All state lives on the taskbar thread.
    if unsafe { SetTimer(tray,TIMER_CHORD,24,null()) } == 0 {
        RELEASE_CHORD.set(None);
        log::warn!("s2c-chord: timer unavailable goal={goal:?}");
    }
}

fn poll_chord(tray: HWND) {
    let Some(mut pending) = RELEASE_CHORD.take() else { return; };
    // SAFETY: query key state from this timer, outside the low-level callback.
    let (held,front,now) = unsafe {
        let win_down = GetAsyncKeyState(VK_LWIN as i32)<0 || GetAsyncKeyState(VK_RWIN as i32)<0;
        let key = match pending.goal { ChordGoal::Menu=>i32::from(b'X'),ChordGoal::KeepInput=>0x20 };
        (win_down || GetAsyncKeyState(key)<0,GetForegroundWindow(),GetTickCount64())
    };
    let visible = if front.is_null() || is_window_cloaked(front) {None} else {ShellDesktop::identify(front)};
    let step = pending.poll(now,held,visible,ShellDesktop::identify(tray));
    let retry = match step {
        ChordStep::Wait => true,
        ChordStep::Focus(win) => {
            let target = win.hwnd as HWND;
            if ShellDesktop.is_minimized(win)==Some(false) && !is_window_cloaked(target) {
                // SAFETY: only a still-visible, unchanged target with no
                // other visible foreground may receive this correction.
                unsafe {
                    if GetForegroundWindow()==front {
                        let _ = SetForegroundWindow(target);
                    }
                }
                true
            } else {false}
        }
        ChordStep::CheckLayout => {
            if let Some(before)=super::start_keys::hook::take_layout() {
                let (bar, prior)=input_windows();
                super::keyboard::complete_switch(before,bar,prior);
            }
            true
        }
        ChordStep::Open => {
            // SAFETY: the tray owns this pending user-requested menu. A
            // rejected request must not enter a background popup loop.
            unsafe {
                if GetForegroundWindow()==front {
                    let _=SetForegroundWindow(tray);
                }
            }
            if unsafe { GetForegroundWindow() } == tray {
                // End the pending action before the menu pumps messages.
                unsafe { let _ = KillTimer(tray,TIMER_CHORD); }
                log::info!("s2c-chord: menu owner={:#x} verified=true",tray as usize);
                show_winx_menu(tray, pending.origin);
                return;
            }
            true
        }
        ChordStep::Done | ChordStep::Cancel => false,
    };
    // A reentrant action has priority over the previous one.
    if RELEASE_CHORD.get().is_some() {return;}
    if retry {
        RELEASE_CHORD.set(Some(pending));
    } else {
        // SAFETY: disarm this taskbar timer, not another window's timer.
        unsafe { let _=KillTimer(tray,TIMER_CHORD); }
        log::info!("s2c-chord: goal={:?} step={step:?} target={:?} foreground={:#x}",pending.goal,pending.origin,front as usize);
    }
}

fn cycle_keyboard_layout() {
    let (tray, prior) = input_windows();
    super::keyboard::cycle(tray, prior);
}

/// A titled, visible and unowned top-level window can be an ordinary task
/// without WS_EX_APPWINDOW. A manager's zero-size proxy is checked separately.
fn manager_has_surface(rect: &RECT) -> bool {
    rect.right > rect.left && rect.bottom > rect.top
}

pub(crate) fn should_show_on_taskbar(
    cls: &str,
    style: u32,
    ex: u32,
    has_owner: bool,
    has_title: bool,
) -> bool {
    if !has_title || (style & WS_VISIBLE) == 0 {
        return false;
    }
    if (ex & WS_EX_TOOLWINDOW) != 0 && (ex & WS_EX_APPWINDOW) == 0 {
        return false;
    }
    if has_owner && (ex & WS_EX_APPWINDOW) == 0 {
        return false;
    }
    if matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "S2CClassicStartMenu"
            | "S2CArgusPowerFlyout"
            | "S2CClassicFlyout"
            | "DummyDWMListenerWindow"
            | "EdgeUiInputTopWndClass"
            | "Shell_InputSwitchTopLevelWindow"
            | "Windows.UI.Core.CoreWindow"
    ) {
        return false;
    }
    true
}

pub(super) fn is_taskbar_window(hwnd: HWND) -> bool {
    if hwnd.is_null() || unsafe { IsWindowVisible(hwnd) == 0 } {
        return false;
    }
    if is_window_cloaked(hwnd) {
        return false;
    }
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 };
    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    let has_owner = !unsafe { GetWindow(hwnd, GW_OWNER) }.is_null();
    let mut cls_buf = [0u16; 64];
    let clen = unsafe { GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32) };
    let cls = if clen > 0 {
        String::from_utf16_lossy(&cls_buf[..(clen as usize)])
    } else {
        String::new()
    };
    // Reject owned dialogs, tools and shell surfaces before reading captions.
    // For a same-process STA, GetWindowTextW sends a synchronous WM_GETTEXT.
    if !should_show_on_taskbar(&cls, style, ex, has_owner, true) {
        return false;
    }
    if cls == "TaskManagerWindow" {
        let mut rect = RECT::default();
        // SAFETY: the RECT is ours. A destroyed window fails this read.
        if unsafe { super::ffi::GetWindowRect(hwnd, &mut rect) } == 0
            || !manager_has_surface(&rect)
        {
            return false;
        }
    }
    let mut title_buf = [0u16; 256];
    // SAFETY: the buffer remains live for this call.
    unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) > 0 }
}

/// The windows with a button: those of [`task_windows`], unless a program said otherwise about its
/// own window through `ITaskbarList`.
fn windows_with_button() -> Vec<HWND> {
    let mut windows = task_windows();
    windows.retain(|&hwnd| taskband::wish(hwnd) != Some(false));
    for hwnd in taskband::wanted() {
        if has_button(hwnd) && !windows.contains(&hwnd) {
            windows.push(hwnd);
        }
    }
    windows
}

fn has_button(hwnd: HWND) -> bool {
    match taskband::wish(hwnd) {
        // SAFETY: a query for a handle that may be stale.
        Some(true) => (unsafe { IsWindowVisible(hwnd) } != 0) && !is_window_cloaked(hwnd),
        Some(false) => false,
        None => is_taskbar_window(hwnd),
    }
}

/// Resolves an exe path whose built-in Win32 icon serves as fallback for UWP `ApplicationFrameWindow`
/// windows that return NULL for `WM_GETICON` / `GCLP_HICONSM` (such as Windows Settings).
pub(crate) fn fallback_uwp_icon_source(class_name: &str, title: &str) -> Option<&'static str> {
    if !class_name.eq_ignore_ascii_case("ApplicationFrameWindow") {
        return None;
    }
    let trimmed = title.trim();
    if trimmed.eq_ignore_ascii_case("Settings")
        || trimmed == "设置"
        || trimmed == "設定"
        || trimmed == "설정"
        || trimmed.eq_ignore_ascii_case("Einstellungen")
        || trimmed.eq_ignore_ascii_case("Paramètres")
    {
        return Some(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe");
    }
    None
}

/// [`fallback_uwp_icon_source`] for a window that has no icon.
fn fallback_icon(hwnd: HWND, title: &str) -> Option<&'static str> {
    let mut class = [0u16; 64];
    // SAFETY: a buffer with its length.
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]);
    fallback_uwp_icon_source(&class, title)
}

thread_local! {
    /// pid → (image path, normalized key); pruned when processes go away.
    static PID_EXE: RefCell<HashMap<u32, (String, String)>> = RefCell::new(HashMap::new());
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetApplicationUserModelId(process: super::ffi::HANDLE, length: *mut u32, id: *mut u16) -> i32;
}

fn process_image_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let hp = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if hp.is_null() {
        return None;
    }
    let mut id = [0u16; 132];
    let mut n = id.len() as u32;
    // SAFETY: query-only handle with writable WCHAR storage, no process mutation.
    let appid = unsafe { GetApplicationUserModelId(hp, &mut n, id.as_mut_ptr()) };
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(hp, 0, buf.as_mut_ptr(), &mut len) };
    unsafe {
        let _ = CloseHandle(hp);
    }
    if appid == 0 && let Some(target) = s2c_app_catalog::launch_target(&from_wide_nul(&id)) {
        return Some(target);
    }
    (ok != 0 && len > 0).then(|| String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]))
}

/// `(image path, key)` of the process owning `hwnd` (cached per pid).
fn window_exe(hwnd: HWND) -> (String, String) {
    // Window minimization can detach an app's CoreWindow. Never exchange
    // unrelated pinned identities just because both use ApplicationFrameHost.
    let frame = super::foreground::frame_child(hwnd);
    let owner = frame.and_then(|_| super::foreground::window(hwnd));
    let previous = owner.and_then(|key| FRAME_TASKS.with(|cache| cache.borrow().get(&key).cloned()));
    let hwnd = match frame {
        Some(child) if child.is_null() => return previous.unwrap_or_default(),
        Some(child) => child,
        None => hwnd,
    };
    let mut pid = 0u32;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return (String::new(), String::new());
    }
    let identity = PID_EXE.with(|c| {
        if let Some(v) = c.borrow().get(&pid) {
            return v.clone();
        }
        let path = process_image_path(pid).unwrap_or_default();
        let key = if path.is_empty() { String::new() } else { taskbar_pins::normalize_key(Path::new(&path)) };
        let v = (path, key);
        if !v.0.is_empty() { c.borrow_mut().insert(pid, v.clone()); }
        v
    });
    if let Some(key)=owner {
        if identity.0.is_empty() { return previous.unwrap_or_default(); }
        if previous.as_ref()!=Some(&identity) {
            FRAME_TASKS.with(|cache| cache.borrow_mut().insert(key,identity.clone()));
        }
    }
    identity
}

fn task_windows() -> Vec<HWND> {
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        if hwnd == super::desktop::desktop_hwnd() || is_taskbar_window(hwnd) {
            let list = unsafe { &mut *(lparam as *mut Vec<HWND>) };
            list.push(hwnd);
        }
        1
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    // SAFETY: EnumWindows is synchronous. The callback receives our live local Vec
    // only for the duration of the call and never holds its borrow across USER32.
    if unsafe { EnumWindows(enum_cb, (&raw mut hwnds) as LPARAM) } == 0 {
        log::warn!("s2c-shell: EnumWindows failed: {}", std::io::Error::last_os_error());
    }
    let desktop=super::desktop::desktop_hwnd();
    if let Some(pos)=hwnds.iter().position(|h|*h==desktop) {
        hwnds.remove(pos);
        if hwnds[pos..].iter().any(|h| unsafe { IsIconic(*h) == 0 }) {
            super::desktop::lower_desktop();
        }
    }
    hwnds
}

fn sampled_volume(refresh:bool) -> Option<(u32,bool)> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
    if refresh && !BUSY.swap(true,Ordering::AcqRel) {
        let started=std::thread::Builder::new().name("s2c-volume-probe".into()).spawn(||{
            let _com=taskbar_pins::ComGuard::init();
            // Without an output device, or its service, there is no sound: the crossed-out icon.
            let (level,mute)=flyouts::query_master_volume().unwrap_or((0,true));
            LAST.store(level.min(100) | (u32::from(mute)<<8),Ordering::Release);
            BUSY.store(false,Ordering::Release);
        });
        if started.is_err(){BUSY.store(false,Ordering::Release);}
    }
    let last=LAST.load(Ordering::Acquire);
    (last!=u32::MAX).then_some((last&255,last&256!=0))
}

fn sync_task_windows() {
    // Questions to windows and window positioning can synchronously notify the shell.
    // Coalesce nested refreshes. The repeating timer reconciles subsequent changes.
    if SYNC_ACTIVE.replace(true) {
        return;
    }
    let started = std::time::Instant::now();
    sync_task_windows_once();
    SYNC_ACTIVE.set(false);
    if started.elapsed().as_millis() > 400 {
        log::warn!("s2c-shell: slow task refresh elapsed_ms={}", started.elapsed().as_millis());
    }
}

/// Time only known UI stages. No titles, paths or user input are collected.
pub(super) struct UiTimer(std::time::Instant);
impl UiTimer {
    pub(super) fn start() -> Self {
        Self(std::time::Instant::now())
    }
    pub(super) fn stage(&mut self, phase: &'static str) {
        let elapsed = self.0.elapsed().as_millis();
        if elapsed > 400 {
            log::warn!("s2c-shell: slow UI phase={phase} elapsed_ms={elapsed}");
        }
        self.0 = std::time::Instant::now();
    }
}

fn sync_task_windows_once() {
    let mut timer = UiTimer::start();
    let fg = unsafe { GetForegroundWindow() };
    let mut collected: Vec<TaskItem> = Vec::new();
    taskband::reading();
    let windows = windows_with_button();
    let mut icons = window_icon::Round::default();
    timer.stage("task.enumerate");
    for h in windows {
        let mut tbuf = [0u16; 256];
        let tlen = unsafe { GetWindowTextW(h, tbuf.as_mut_ptr(), tbuf.len() as i32) };
        timer.stage("task.caption");
        if tlen <= 0 {
            continue;
        }
        let title = String::from_utf16_lossy(&tbuf[..(tlen as usize)]);
        let icon = icons.icon(h, &title);
        let fallback_icon = icon.is_none().then(|| fallback_icon(h, &title)).flatten();
        timer.stage("task.icon");
        let minimized = unsafe { IsIconic(h) != 0 };
        let (exe_path, exe_key) = window_exe(h);
        timer.stage("task.identity");
        collected.push(TaskItem {
            hwnd: h,
            title,
            icon,
            fallback_icon,
            active: h == fg && !minimized,
            minimized,
            exe_path,
            exe_key,
        });
    }
    icons.end();

    FRAME_TASKS.with(|cache| cache.borrow_mut().retain(|key,_| collected.iter().any(|item|item.hwnd as usize == key.hwnd)));
    let tick = TASKBAR.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|st| st.tick)).unwrap_or(0));
    // COM / IO probes run BEFORE borrowing the state (CoCreateInstance may pump messages).
    let vol = sampled_volume(tick.is_multiple_of(8));
    let bat = tick.is_multiple_of(8).then(flyouts::query_battery_status);
    if tick.is_multiple_of(16) {
        net_flyout::request_tray_probe();
    }
    if super::package_events::fallback_due(tick)
        || (tick.is_multiple_of(4) && super::managed_shortcut::confirmation_due())
    {
        refresh_catalog(false);
    }
    if tick.is_multiple_of(240) {
        // Prune pid cache entries of exited processes (pids can be reused).
        let live: Vec<u32> = collected
            .iter()
            .map(|t| {
                let mut pid = 0u32;
                unsafe {
                    let _ = GetWindowThreadProcessId(t.hwnd, &mut pid);
                }
                pid
            })
            .collect();
        PID_EXE.with(|c| c.borrow_mut().retain(|pid, _| live.contains(pid)));
    }
    timer.stage("task.devices");
    let alignment = tick.is_multiple_of(4).then(centered);
    let fg_cloaked = !fg.is_null() && is_window_cloaked(fg);
    let fg_owner = super::foreground::window(fg);
    let ime = detect_ime_label();
    timer.stage("task.foreground");
    let glyph = net_flyout::tray_glyph();
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };

    let mut fg_changed_to = None;
    let mut new_buttons = Vec::new();
    TASKBAR.with(|c| {
        let Ok(mut b) = c.try_borrow_mut() else {
            return;
        };
        let Some(st) = b.as_mut() else {
            return;
        };
        st.tick = st.tick.wrapping_add(1);
        // Preserve stable button order for existing windows (classic Windows taskbar muscle memory!)
        let mut next_tasks: Vec<TaskItem> = Vec::with_capacity(collected.len());
        for old in &st.tasks {
            if let Some(pos) = collected.iter().position(|x| x.hwnd == old.hwnd) {
                next_tasks.push(collected.remove(pos));
            }
        }
        new_buttons.extend(collected.iter().map(|item| item.hwnd));
        next_tasks.extend(collected);
        let mut changed = next_tasks != st.tasks;
        if let Some(value) = alignment && value != st.centered {
            st.centered = value;
            st.press = None;
            st.hover = None;
            changed = true;
            log::info!("s2c-shell: taskbar centered={value} via registry");
        }
        st.tasks = next_tasks;
        if st.tasks.iter().any(|task| task.hwnd == fg) || fg == super::desktop::desktop_hwnd() {
            // The keyboard went on to a window: no menu or panel gives it back to the taskbar.
            st.opened_from = None;
        }
        // Prune dead third-party tray icon owners
        changed |= st
            .tray_icons
            .keep_living(|owner| unsafe { IsWindow(owner) != 0 });
        if !fg.is_null() && fg != st.hwnd && !fg_cloaked {
            if fg_owner != st.last_foreground {
                fg_changed_to = Some(fg);
            }
            st.last_foreground = fg_owner;
        }
        if st.ime_label != ime {
            st.ime_label = ime;
            changed = true;
        }
        st.last_vol_tick = st.last_vol_tick.wrapping_add(1);
        if let Some((v, m)) = vol
            && (v, m) != (st.vol_pct, st.vol_muted)
        {
            st.vol_pct = v;
            st.vol_muted = m;
            changed = true;
        }
        if let Some(bs) = bat
            && bs != st.bat_status
        {
            st.bat_status = bs;
            changed = true;
        }
        if st.last_glyph != Some(glyph) {
            st.last_glyph = Some(glyph);
            changed = true;
        }
        let minute = now.w_hour * 60 + now.w_minute;
        if st.last_minute != minute {
            st.last_minute = minute;
            changed = true;
        }
        if changed {
            unsafe {
                let _ = InvalidateRect(st.hwnd, null(), 0);
            }
        }
    });
    if let Some(fg) = fg_changed_to {
        start_menu::auto_hide_on_external_activation(fg);
    }
    taskband::made_buttons(&new_buttons);
    taskband::in_front(fg);
    taskband::tidy();
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    if !tray.is_null() {
        fullscreen::follow(tray);
        bubble::next(tray);
    }
    timer.stage("task.publish");
}

fn face_of(st: &TaskbarState) -> bubble::Face {
    bubble::Face {
        dpi: st.dpi,
        dark: st.is_dark,
        tokens: st.tokens,
    }
}

/// None while the state is in use.
fn face() -> Option<bubble::Face> {
    TASKBAR.with(|c| c.try_borrow().ok()?.as_ref().map(face_of))
}

/// The name of what is under the pointer, where the taskbar does not show it.
fn hint_under_pointer() -> Option<(tray::Hint, RECT, bubble::Face)> {
    TASKBAR.with(|c| {
        let state = c.try_borrow().ok()?;
        let st = state.as_ref()?;
        let (rect, hit) = st.hits.get(st.hover?)?;
        let face = face_of(st);
        let name = match *hit {
            BarHit::ThirdPartyTray(index) => {
                return Some((st.tray_icons.hint(index)?, *rect, face));
            }
            BarHit::PinBtn(index) => st.pins.get(index)?.title.clone(),
            BarHit::TaskBtn(index) => {
                let title = &st.tasks.get(index)?.title;
                // The icon and the space around it and the text. A small button has no text.
                let room = rect.width() - s(st.dpi, 36);
                if rect.width() >= s(st.dpi, 60) && bubble::width(title, &face) <= room {
                    return None;
                }
                title.clone()
            }
            BarHit::MoreBtn => l10n::tr("r3t.more_windows").to_owned(),
            _ => return None,
        };
        Some((tray::Hint::Text(name), *rect, face))
    })
}

// ───────────────────────────── Pinned items (loaded off the UI thread) ─────────────────────────────

struct LoadedPin {
    entry: taskbar_pins::PinEntry,
    icon: usize,
}

fn destroy_loaded(list: Vec<LoadedPin>) {
    for p in list {
        if p.icon != 0 {
            unsafe {
                let _ = DestroyIcon(p.icon as HICON);
            }
        }
    }
}

static PIN_RESULT: Mutex<Option<Vec<LoadedPin>>> = Mutex::new(None);
// One transition hands off work to the pending pass or releases the
// worker. No taskbar or filesystem calls are made with this lock held.
static PIN_LOAD: Mutex<super::app_catalog::Scan> = Mutex::new(super::app_catalog::Scan::Idle);
static PIN_WATCHER_STARTED: AtomicBool = AtomicBool::new(false);

pub(super) fn refresh_catalog(force: bool) {
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    if !tray.is_null() { super::app_catalog::refresh(tray, force); }
}

pub(super) fn pointer_over_taskbar(origin: HWND, x: i32, y: i32) -> bool {
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    if tray.is_null() { return false; }
    let mut pt = POINT { x, y };
    let mut rect = RECT::default();
    // SAFETY: live tray and desktop clients, no UI-state borrow.
    unsafe {
        ClientToScreen(origin, &mut pt) != 0 && super::ffi::GetWindowRect(tray, &mut rect) != 0
            && rect.contains(pt.x, pt.y)
    }
}

/// Re-reads the pin folder + icons on a worker thread, then posts [`WM_S2C_PINS_LOADED`].
fn request_pin_reload(tray: HWND) {
    if !PIN_LOAD.lock().request(true) {
        return;
    }
    let tray_u = tray as usize;
    let spawned = std::thread::Builder::new().name("s2c-pin-load".into()).spawn(move || {
        loop {
            let mut filter=super::app_catalog::PinFilter::current();
            let loaded: Vec<LoadedPin> = PinStore::user()
                .entries()
                .into_iter()
                .filter(|entry| !entry.info.target.as_deref()
                    .is_some_and(|target| super::update_entries::hidden(target, &entry.info.args)))
                .filter(|entry| filter.accept(entry.info.target.as_deref()))
                .map(|entry| {
                    let hint = entry.info.target.as_deref()
                        .filter(|p| super::activation::package_id(p).is_some())
                        .unwrap_or(&entry.lnk);
                    let icon = get_path_icon(&hint.to_string_lossy(), false, true) as usize;
                    LoadedPin { entry, icon }
                })
                .collect();
            let stale = PIN_RESULT.lock().replace(loaded);
            if let Some(old) = stale {
                destroy_loaded(old);
            }
            // SAFETY: the result is owned by PIN_RESULT. No borrowed pointers
            // or file names are passed through the message queue.
            if unsafe { PostMessageW(tray_u as HWND, WM_S2C_PINS_LOADED, 0, 0) } == 0 {
                super::app_catalog::retry_pins();
                log::warn!("s2c-shell: pin notification failed, retry on next scan");
            }
            if !PIN_LOAD.lock().finish() {
                break;
            }
        }
    });
    if let Err(error) = spawned {
        *PIN_LOAD.lock() = super::app_catalog::Scan::Idle;
        super::app_catalog::retry_pins();
        log::error!("s2c-shell: pin worker creation failed: {error}");
    }
}

/// UI thread: swaps in the pins loaded by [`request_pin_reload`].
fn apply_loaded_pins(hwnd: HWND) {
    let dragging = TASKBAR.with(|c| {
        c.try_borrow()
            .map(|b| b.as_ref().is_none_or(|st| st.press.is_some_and(|p| p.dragging)))
            .unwrap_or(true)
    });
    if dragging {
        // Never reshuffle under the user's finger; the drop re-requests a reload.
        return;
    }
    let Some(loaded) = PIN_RESULT.lock().take() else { return };
    let new_pins: Vec<PinButton> = loaded
        .into_iter()
        .map(|p| PinButton {
            lnk: p.entry.lnk,
            name: p.entry.name,
            title: p.entry.title,
            target: p.entry.info.target,
            args: p.entry.info.args,
            key: p.entry.target_key,
            icon: p.icon as HICON,
        })
        .collect();
    let old = TASKBAR.with(|c| {
        let mut b = c.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        Some(std::mem::replace(&mut st.pins, new_pins))
    });
    // `old` (or the unused new list when the state was busy) drops here, destroying its icons.
    drop(old);
    unsafe {
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Watches the pin folder (`FindFirstChangeNotificationW`) so pins made by any process or by
/// copying `.lnk` files show up instantly.
fn start_pin_watcher(tray: HWND) {
    if PIN_WATCHER_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let tray_u = tray as usize;
    let spawned = std::thread::Builder::new().name("s2c-pin-watch".into()).spawn(move || {
        let dir = taskbar_pins::pins_dir();
        let wdir = wide(&dir.to_string_lossy());
        'outer: loop {
            if unsafe { IsWindow(tray_u as HWND) } == 0 {
                break;
            }
            let _ = std::fs::create_dir_all(&dir);
            let h = unsafe {
                FindFirstChangeNotificationW(wdir.as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE)
            };
            if h.is_null() || h as isize == -1 {
                std::thread::sleep(std::time::Duration::from_secs(10));
                continue;
            }
            loop {
                let r = unsafe { WaitForSingleObject(h, 5000) };
                if unsafe { IsWindow(tray_u as HWND) } == 0 {
                    unsafe {
                        let _ = FindCloseChangeNotification(h);
                    }
                    break 'outer;
                }
                if r == WAIT_OBJECT_0 {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    unsafe {
                        let _ = PostMessageW(tray_u as HWND, WM_S2C_TASKBAR_PINS_CHANGED, 0, 0);
                    }
                    if unsafe { FindNextChangeNotification(h) } == 0 {
                        break;
                    }
                } else if r != WAIT_TIMEOUT {
                    break;
                }
            }
            unsafe {
                let _ = FindCloseChangeNotification(h);
            }
        }
        PIN_WATCHER_STARTED.store(false, Ordering::Release);
    });
    if spawned.is_err() {
        PIN_WATCHER_STARTED.store(false, Ordering::Release);
    }
}

fn draw_windows_start_glyph(hdc: super::ffi::HDC, rc: RECT, color: u32, dpi: i32) {
    let sz = s(dpi, 16);
    let gap = s(dpi, 2).max(1);
    let half = (sz - gap) / 2;
    let x0 = rc.left + (rc.width() - sz) / 2;
    let y0 = rc.top + (rc.height() - sz) / 2;
    let br = unsafe { CreateSolidBrush(color) };
    let panes = [
        RECT { left: x0, top: y0, right: x0 + half, bottom: y0 + half },
        RECT { left: x0 + half + gap, top: y0, right: x0 + sz, bottom: y0 + half },
        RECT { left: x0, top: y0 + half + gap, right: x0 + half, bottom: y0 + sz },
        RECT { left: x0 + half + gap, top: y0 + half + gap, right: x0 + sz, bottom: y0 + sz },
    ];
    for p in panes {
        unsafe { let _ = FillRect(hdc, &p, br); }
    }
    unsafe { let _ = DeleteObject(br); }
}

fn paint_taskbar(hwnd: HWND) {
    TASKBAR.with(|c| {
        let mut b = c.borrow_mut();
        let Some(st) = b.as_mut() else {
            return;
        };
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        // For windows without an icon: the one of their program.
        st.task_icons.ensure_paths(
            hwnd,
            st.tasks
                .iter()
                .filter(|item| item.icon.is_none())
                .map(TaskItem::icon_source),
        );
        let mut crc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut crc) };
        let (w, h) = (crc.right, crc.bottom);
        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
        unsafe { SetBkMode(mem_dc, TRANSPARENT) };

        let t = st.tokens;
        let dpi = st.dpi;
        let bg = ThemeTokens::to_colorref(t.taskbar);
        let card = ThemeTokens::to_colorref(t.card);
        let hover = ThemeTokens::to_colorref(t.wash);
        let active_bg = ThemeTokens::to_colorref(t.wash_strong);
        let line = ThemeTokens::to_colorref(t.line);
        let ink = ThemeTokens::to_colorref(t.ink);
        let ink2 = ThemeTokens::to_colorref(t.ink2);
        let accent = ThemeTokens::to_colorref(t.accent);
        let (fill, edge) = taskband::asking(&t);
        let asking = (
            ThemeTokens::to_colorref(fill),
            ThemeTokens::to_colorref(edge),
        );

        let f_btn = make_font(s(dpi, 12), FW_NORMAL);
        let f_btn_act = make_font(s(dpi, 12), FW_MEDIUM);
        let f_tray = make_font(s(dpi, 12), FW_SEMIBOLD);
        let f_ico = super::ffi::make_icon_font(s(dpi, 15));
        let f_clock = make_font(s(dpi, 12), FW_NORMAL);
        let f_date = make_font(s(dpi, 11), FW_NORMAL);
        let f_bold = make_font(s(dpi, 11), FW_BOLD);

        // Taskbar background + crisp 1px top hairline
        unsafe {
            let br = CreateSolidBrush(bg);
            FillRect(mem_dc, &crc, br);
            DeleteObject(br);
            let pen = CreatePen(PS_SOLID, 1, line);
            let old_p = SelectObject(mem_dc, pen);
            MoveToEx(mem_dc, 0, 0, null_mut());
            LineTo(mem_dc, w, 0);
            SelectObject(mem_dc, old_p);
            DeleteObject(pen);
        }

        st.hits.clear();

        // === RIGHT SIDE: Show Desktop + Clock + Vol + BT + Net + IME + Third-Party Tray ===
        let mut rx = w;
        let show_desk_w = s(dpi, 6);
        let sd_rc = RECT { left: rx - show_desk_w, top: 1, right: rx, bottom: h };
        let sd_id = st.hits.len();
        st.hits.push((sd_rc, BarHit::ShowDesktop));
        if st.hover == Some(sd_id) {
            fill_round_rect(mem_dc, sd_rc, 0, hover, None);
        }
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, line);
            let old_p = SelectObject(mem_dc, pen);
            MoveToEx(mem_dc, sd_rc.left, s(dpi, 8), null_mut());
            LineTo(mem_dc, sd_rc.left, h - s(dpi, 8));
            SelectObject(mem_dc, old_p);
            DeleteObject(pen);
        }
        rx = sd_rc.left - s(dpi, 2);

        // Clock & Date block
        let clock_w = s(dpi, 76);
        let clock_rc = RECT { left: rx - clock_w, top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
        let clk_id = st.hits.len();
        st.hits.push((clock_rc, BarHit::ClockBtn));
        if st.hover == Some(clk_id) {
            fill_round_rect(mem_dc, clock_rc, s(dpi, 5), hover, None);
        }
        let mut now = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut now) };
        draw_text_line(
            mem_dc,
            &format!("{:02}:{:02}", now.w_hour, now.w_minute),
            RECT { top: clock_rc.top + s(dpi, 1), bottom: clock_rc.top + s(dpi, 18), ..clock_rc },
            ink,
            f_clock,
            DT_CENTER,
        );
        draw_text_line(
            mem_dc,
            &format!("{}/{:02}/{:02}", now.w_year, now.w_month, now.w_day),
            RECT { top: clock_rc.top + s(dpi, 18), bottom: clock_rc.bottom - s(dpi, 1), ..clock_rc },
            ink2,
            f_date,
            DT_CENTER,
        );
        rx = clock_rc.left - s(dpi, 2);

        // Volume button (native Segoe Fluent Icons: E767 Speaker / E74F Muted)
        let ind_w = s(dpi, 32);
        let vol_rc = RECT { left: rx - ind_w, top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
        let vol_id = st.hits.len();
        st.hits.push((vol_rc, BarHit::VolBtn));
        if st.hover == Some(vol_id) {
            fill_round_rect(mem_dc, vol_rc, s(dpi, 5), hover, None);
        }
        draw_text_line(
            mem_dc,
            if st.vol_muted || st.vol_pct == 0 { "\u{E74F}" } else { "\u{E767}" },
            vol_rc,
            ink,
            f_ico,
            DT_CENTER,
        );
        rx = vol_rc.left - s(dpi, 2);

        // Laptop Battery indicator (native Segoe Fluent Icons: EA93 Charging / E83F Battery + %)
        if let Some((pct, on_ac)) = st.bat_status {
            let bat_w = s(dpi, 48);
            let bat_rc = RECT { left: rx - bat_w, top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
            let bat_id = st.hits.len();
            st.hits.push((bat_rc, BarHit::BatteryBtn));
            if st.hover == Some(bat_id) {
                fill_round_rect(mem_dc, bat_rc, s(dpi, 5), hover, None);
            }
            let glyph = if on_ac { "\u{EA93}" } else { "\u{E83F}" };
            draw_text_line(
                mem_dc,
                glyph,
                RECT { left: bat_rc.left + s(dpi, 2), right: bat_rc.left + s(dpi, 20), ..bat_rc },
                if !on_ac && pct <= 20 { accent } else { ink },
                f_ico,
                DT_CENTER,
            );
            draw_text_line(
                mem_dc,
                &format!("{pct}%"),
                RECT { left: bat_rc.left + s(dpi, 19), right: bat_rc.right - s(dpi, 2), ..bat_rc },
                ink2,
                f_date,
                DT_CENTER,
            );
            rx = bat_rc.left - s(dpi, 2);
        }

        // Network button (native Segoe Fluent Icons: E839 Wired Ethernet)
        let net_rc = RECT { left: rx - ind_w, top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
        let net_id = st.hits.len();
        st.hits.push((net_rc, BarHit::NetBtn));
        if st.hover == Some(net_id) {
            fill_round_rect(mem_dc, net_rc, s(dpi, 5), hover, None);
        }
        net_flyout::draw_tray_glyph(
            mem_dc,
            net_rc,
            dpi,
            net_flyout::tray_glyph(),
            ink,
            ThemeTokens::to_colorref(t.line_strong),
            f_ico,
        );
        rx = net_rc.left - s(dpi, 2);

        // Bluetooth button (native Segoe Fluent Icons: E702 Bluetooth) — shown only when BT stack exists
        if st.bt_present {
            let bt_rc = RECT { left: rx - ind_w, top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
            let bt_id = st.hits.len();
            st.hits.push((bt_rc, BarHit::BtBtn));
            if st.hover == Some(bt_id) {
                fill_round_rect(mem_dc, bt_rc, s(dpi, 5), hover, None);
            }
            draw_text_line(mem_dc, "\u{E702}", bt_rc, ink, f_ico, DT_CENTER);
            rx = bt_rc.left - s(dpi, 2);
        }

        // IME indicator (`中` / `英`)
        let ime_rc = RECT { left: rx - s(dpi, 28), top: s(dpi, 4), right: rx, bottom: h - s(dpi, 4) };
        let ime_id = st.hits.len();
        st.hits.push((ime_rc, BarHit::ImeBtn));
        if st.hover == Some(ime_id) {
            fill_round_rect(mem_dc, ime_rc, s(dpi, 5), hover, None);
        }
        draw_text_line(mem_dc, &st.ime_label, ime_rc, ink, f_tray, DT_CENTER);
        rx = ime_rc.left - s(dpi, 4);

        // Real third-party tray icons (`EnableAutoTray = 0` — all visible!)
        for (i, entry) in st.tray_icons.iter().enumerate() {
            if entry.hidden {
                continue;
            }
            let trc = RECT { left: rx - s(dpi, 26), top: s(dpi, 6), right: rx, bottom: h - s(dpi, 6) };
            let tid = st.hits.len();
            st.hits.push((trc, BarHit::ThirdPartyTray(i)));
            if st.hover == Some(tid) {
                fill_round_rect(mem_dc, trc, s(dpi, 4), hover, None);
            }
            let picture = entry.picture();
            if !picture.is_null() {
                let sz = s(dpi, 16);
                let ix = trc.left + (trc.width() - sz) / 2;
                let iy = trc.top + (trc.height() - sz) / 2;
                unsafe {
                    let _ = DrawIconEx(mem_dc, ix, iy, picture, sz, sz, 0, null_mut(), DI_NORMAL);
                }
            }
            rx = trc.left - s(dpi, 2);
        }

        // Allocate Start, Explorer, pins and windows together after measuring the tray.
        let pin_keys: Vec<&str> = st.pins.iter().map(|p| p.key.as_str()).collect();
        let task_keys: Vec<&str> = st.tasks.iter().map(|t| t.exe_key.as_str()).collect();
        let slots = plan_slots(&pin_keys, &task_keys);
        let pins = slots.iter().filter(|x| matches!(x, Slot::Pin(_))).count();
        let layout = super::taskbar_layout::buttons(dpi, w, rx, st.centered, pins, slots.len() - pins);
        let mut lx = layout.start_x;
        let start_rc = RECT { left: lx, top: s(dpi, 4), right: lx + s(dpi, 38), bottom: h - s(dpi, 4) };
        let st_id = st.hits.len();
        st.hits.push((start_rc, BarHit::StartButton));
        if start_menu::is_open() {
            fill_round_rect(mem_dc, start_rc, s(dpi, 5), active_bg, Some(line));
        } else if st.hover == Some(st_id) {
            fill_round_rect(mem_dc, start_rc, s(dpi, 5), hover, None);
        }
        draw_windows_start_glyph(mem_dc, start_rc, accent, dpi);
        lx = start_rc.right + s(dpi, 4);

        // Quick-launch File Explorer button (ZERO "Quit" menu — pure native launcher!)
        let exp_rc = RECT { left: lx, top: s(dpi, 4), right: lx + s(dpi, 36), bottom: h - s(dpi, 4) };
        let exp_id = st.hits.len();
        st.hits.push((exp_rc, BarHit::QuickExplorer));
        if st.hover == Some(exp_id) {
            fill_round_rect(mem_dc, exp_rc, s(dpi, 5), hover, None);
        }
        if !st.explorer_icon.is_null() {
            let sz = s(dpi, 20);
            let ix = exp_rc.left + (exp_rc.width() - sz) / 2;
            let iy = exp_rc.top + (exp_rc.height() - sz) / 2;
            unsafe {
                let _ = DrawIconEx(mem_dc, ix, iy, st.explorer_icon, sz, sz, 0, null_mut(), DI_NORMAL);
            }
        }
        lx = exp_rc.right + s(dpi, 6);

        // Subtle separator between quick-launch and open window tabs
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, line);
            let old_p = SelectObject(mem_dc, pen);
            MoveToEx(mem_dc, lx, s(dpi, 10), null_mut());
            LineTo(mem_dc, lx, h - s(dpi, 10));
            SelectObject(mem_dc, old_p);
            DeleteObject(pen);
        }
        lx += s(dpi, 6);

        let mut pin_groups: Vec<(usize, RECT)> = Vec::new();
        st.more.clear();
        if !slots.is_empty() {
            let gap = layout.gap;
            let pin_w = layout.pin_width;
            let btn_w = layout.task_width;
            let min_btn_w = s(dpi, 30);
            let widths: Vec<i32> = slots
                .iter()
                .map(|slot| {
                    if matches!(slot, Slot::Pin(_)) {
                        pin_w
                    } else {
                        btn_w
                    }
                })
                .collect();
            let shown = super::taskbar_layout::fitting(&widths, lx, rx - s(dpi, 4), gap, min_btn_w);
            let (shown, hidden) = slots.split_at(shown);
            st.more.extend_from_slice(hidden);
            for slot in shown {
                let (r, group_pin) = match *slot {
                    Slot::Pin(pi) => {
                        let Some(pin) = st.pins.get(pi) else { continue };
                        let r = RECT { left: lx, top: s(dpi, 4), right: lx + pin_w, bottom: h - s(dpi, 4) };
                        let bid = st.hits.len();
                        st.hits.push((r, BarHit::PinBtn(pi)));
                        let pressed = st.press.is_some_and(|p| matches!(p.hit, BarHit::PinBtn(x) if x == pi));
                        if pressed {
                            fill_round_rect(mem_dc, r, s(dpi, 5), active_bg, Some(line));
                        } else if st.hover == Some(bid) {
                            fill_round_rect(mem_dc, r, s(dpi, 5), hover, Some(line));
                        }
                        let sz = s(dpi, 24);
                        let ix = r.left + (r.width() - sz) / 2;
                        let iy = r.top + (r.height() - sz) / 2;
                        if pin.icon.is_null() {
                            let initial: String = pin.title.chars().take(1).collect();
                            fill_round_rect(
                                mem_dc,
                                RECT { left: ix, top: iy, right: ix + sz, bottom: iy + sz },
                                s(dpi, 5),
                                card,
                                Some(line),
                            );
                            draw_text_line(
                                mem_dc,
                                &initial,
                                RECT { left: ix, top: iy, right: ix + sz, bottom: iy + sz },
                                ink,
                                f_btn_act,
                                DT_CENTER,
                            );
                        } else {
                            unsafe {
                                let _ = DrawIconEx(mem_dc, ix, iy, pin.icon, sz, sz, 0, null_mut(), DI_NORMAL);
                            }
                        }
                        (r, Some(pi))
                    }
                    Slot::Window { task, pin } => {
                        let Some(item) = st.tasks.get(task) else { continue };
                        let r = RECT {
                            left: lx,
                            top: s(dpi, 4),
                            right: (lx + btn_w).min(rx - s(dpi, 4)),
                            bottom: h - s(dpi, 4),
                        };
                        let bid = st.hits.len();
                        st.hits.push((r, BarHit::TaskBtn(task)));

                        let look = taskband::look(item.hwnd);
                        let (fill, edge) = if item.active {
                            (active_bg, line)
                        } else if look.asks {
                            asking
                        } else if st.hover == Some(bid) {
                            (hover, line)
                        } else {
                            (card, line)
                        };
                        fill_round_rect(mem_dc, r, s(dpi, 5), fill, Some(edge));

                        // The progress of the program, or the mark of the window in front.
                        let lower = RECT {
                            left: r.left + s(dpi, 6),
                            top: r.bottom - s(dpi, 4),
                            right: r.right - s(dpi, 6),
                            bottom: r.bottom - s(dpi, 1),
                        };
                        if let Some(bar) = taskband::bar(&look, lower, &t) {
                            for (rect, color) in
                                [(bar.track, bar.track_color), (bar.done, bar.color)]
                            {
                                super::ffi::fill_solid(
                                    mem_dc,
                                    rect,
                                    ThemeTokens::to_colorref(color),
                                );
                            }
                        } else if item.active {
                            let bar = RECT {
                                left: r.left + s(dpi, 10),
                                top: r.bottom - s(dpi, 3),
                                right: r.right - s(dpi, 10),
                                bottom: r.bottom,
                            };
                            fill_round_rect(mem_dc, bar, s(dpi, 2), accent, None);
                        }

                        let mut text_x = r.left + s(dpi, 8);
                        let icon = if let Some(own) = &item.icon {
                            own.icon()
                        } else {
                            pin.and_then(|pi| st.pins.get(pi)).map(|p| p.icon)
                                .filter(|ico| !ico.is_null())
                                .unwrap_or_else(|| st.task_icons.of_program(item.icon_source()))
                        };
                        if !icon.is_null() {
                            let ico_sz = s(dpi, 16);
                            let iy = r.top + (r.height() - ico_sz) / 2;
                            if r.width() < s(dpi, 60) {
                                text_x = r.left + (r.width() - ico_sz) / 2;
                            }
                            unsafe {
                                let _ = DrawIconEx(mem_dc, text_x, iy, icon, ico_sz, ico_sz, 0, null_mut(), DI_NORMAL);
                            }
                            if !look.overlay.is_null() {
                                let small = s(dpi, 11);
                                let (x, y) = (
                                    text_x + ico_sz - small + s(dpi, 3),
                                    iy + ico_sz - small + s(dpi, 3),
                                );
                                unsafe {
                                    let _ = DrawIconEx(
                                        mem_dc,
                                        x,
                                        y,
                                        look.overlay,
                                        small,
                                        small,
                                        0,
                                        null_mut(),
                                        DI_NORMAL,
                                    );
                                }
                            }
                            text_x += ico_sz + s(dpi, 6);
                        }
                        if r.width() >= s(dpi, 60) || icon.is_null() {
                            draw_text_line(
                                mem_dc,
                                &item.title,
                                RECT { left: text_x, top: r.top, right: r.right - s(dpi, 6), bottom: r.bottom },
                                if item.active { ink } else { ink2 },
                                if item.active { f_btn_act } else { f_btn },
                                DT_LEFT,
                            );
                        }
                        (r, pin)
                    }
                };
                if let Some(pi) = group_pin {
                    match pin_groups.last_mut() {
                        Some((last, gr)) if *last == pi => gr.right = r.right,
                        _ => pin_groups.push((pi, r)),
                    }
                }
                lx = r.right + gap;
            }
            let end = lx + min_btn_w;
            if !hidden.is_empty() && end <= rx - s(dpi, 4) {
                let r = RECT {
                    left: lx,
                    top: s(dpi, 4),
                    right: end,
                    bottom: h - s(dpi, 4),
                };
                let bid = st.hits.len();
                st.hits.push((r, BarHit::MoreBtn));
                let windows = hidden.iter().filter_map(|slot| match *slot {
                    Slot::Window { task, .. } => st.tasks.get(task),
                    Slot::Pin(_) => None,
                });
                let (mut has_active, mut asks) = (false, false);
                for item in windows {
                    has_active |= item.active;
                    asks |= taskband::look(item.hwnd).asks;
                }
                if asks {
                    fill_round_rect(mem_dc, r, s(dpi, 5), asking.0, Some(asking.1));
                } else if has_active {
                    fill_round_rect(mem_dc, r, s(dpi, 5), active_bg, Some(line));
                } else if st.hover == Some(bid) {
                    fill_round_rect(mem_dc, r, s(dpi, 5), hover, None);
                }
                draw_text_line(mem_dc, "\u{E712}", r, ink, f_ico, DT_CENTER);
            }
        }
        // Drag-to-reorder insertion marker
        if let Some(p) = st.press.filter(|p| p.dragging) {
            let mk = RECT {
                left: p.marker_x - s(dpi, 1),
                top: s(dpi, 6),
                right: p.marker_x + s(dpi, 2),
                bottom: h - s(dpi, 6),
            };
            fill_round_rect(mem_dc, mk, s(dpi, 1), accent, None);
        }
        st.pin_groups = pin_groups;
        walk::draw(st, mem_dc);

        unsafe {
            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            let _ = DeleteObject(f_btn);
            let _ = DeleteObject(f_btn_act);
            let _ = DeleteObject(f_tray);
            let _ = DeleteObject(f_ico);
            let _ = DeleteObject(f_clock);
            let _ = DeleteObject(f_date);
            let _ = DeleteObject(f_bold);
            let _ = EndPaint(hwnd, &ps);
        }
    });
}

struct ShellDesktop;

impl ShellDesktop {
    /// The window of any program. The desktop shows itself behind those of other accounts too, and
    /// of Windows itself, as far as Windows lets the shell move them.
    fn identify(hwnd: HWND) -> Option<Window> {
        super::foreground::window(hwnd)
    }

    fn answers(window: Window) -> bool {
        if SILENT.with_borrow(|threads| threads.contains(&window.tid)) {
            return false;
        }
        // No borrow is held while other windows may call back.
        let answers = super::foreground::answers(window.hwnd as HWND);
        if !answers {
            SILENT.with_borrow_mut(|threads| threads.push(window.tid));
        }
        answers
    }

    fn change(window: Window, command: i32) {
        let hwnd = window.hwnd as HWND;
        if Self::identify(hwnd) == Some(window) {
            // A request in the queue would change the window when the transaction is over. The
            // window of a program that hangs stays as it is, like one that refuses.
            if !Self::answers(window) {
                log::warn!(
                    "s2c-shell: show-desktop leaves hwnd={:#x} pid={} tid={}, no answer, cmd={command}",
                    window.hwnd,
                    window.pid,
                    window.tid
                );
                return;
            }
            // No taskbar borrow spans this synchronous, reentrant operation.
            let last = super::foreground::change(hwnd, command);
            let actual = Self.is_minimized(window);
            log::info!("s2c-shell: show-desktop hwnd={:#x} pid={} tid={} cmd={command} iconic={actual:?}",
                window.hwnd, window.pid, window.tid);
            if actual != Some(command == SW_MINIMIZE) {
                log::warn!(
                    "s2c-shell: show-desktop unchanged pid={} tid={} hwnd={:#x} cmd={command} iconic={actual:?} last_error={last}",
                    window.pid,
                    window.tid,
                    window.hwnd
                );
            }
        }
    }
}

impl Desktop for ShellDesktop {
    fn begin(&self) {
        super::restore_stack::cancel();
        RETURN_FOCUS.set(None);
        SILENT.with_borrow_mut(Vec::clear);
    }

    fn windows(&self) -> Vec<Window> {
        task_windows().into_iter().filter_map(Self::identify).collect()
    }

    fn foreground(&self) -> Option<Window> {
        // SAFETY: no preconditions or ownership transfer.
        let fg=unsafe { GetForegroundWindow() };
        let (tray,prior)=input_windows();
        if (fg.is_null() || fg==tray || is_window_cloaked(fg))
            && !prior.is_null() && is_taskbar_window(prior) {
            Self::identify(prior)
        } else {
            Self::identify(fg)
        }
    }

    fn is_minimized(&self, win: Window) -> Option<bool> {
        let hwnd = win.hwnd as HWND;
        // SAFETY: these USER32 queries tolerate a window closing after identity validation.
        if Self::identify(hwnd) != Some(win) || unsafe { IsWindowVisible(hwnd) } == 0 {
            return None;
        }
        // SAFETY: the handle belongs to the captured top-level task window.
        Some(unsafe { IsIconic(hwnd) } != 0)
    }

    fn minimize(&self, window: Window) { Self::change(window, SW_MINIMIZE); }
    fn restore(&self, window: Window) { Self::change(window, SW_RESTORE); }

    fn check_restored(&self, ordered: Vec<Window>, unchanged: Vec<Window>) {
        if RETURN_FOCUS.get().is_some() {
            super::restore_stack::watch(ordered, unchanged);
        }
    }

    fn focus(&self, win: Window) {
        super::desktop::lower_desktop();
        if self.is_minimized(win) != Some(false) { return; }
        watch_focus(win);
        if !is_taskbar_window(win.hwnd as HWND) { return; }
        let target = super::foreground::keyboard_of(win.hwnd as HWND);
        // SAFETY: the transaction rechecks the window owner immediately before focus.
        if unsafe { SetForegroundWindow(target) } == 0 {
            log::debug!("s2c-shell: foreground not granted for {:?}", win);
        }
    }
}

fn watch_focus(win:Window) {
    super::restore_stack::cancel();
    let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
    if !tray.is_null() {
        RETURN_FOCUS.set(Some(super::foreground::ReturnFocus::new(win)));
        // SAFETY: refresh only this taskbar's short-lived verification timer.
        unsafe { let _=SetTimer(tray,TIMER_FOCUS,70,null()); }
    }
}

fn toggle_show_desktop() {
    change_desktop(Request::Toggle);
}

fn change_desktop(request: Request) {
    let result = SHOW_DESKTOP.with(|cycle| cycle.apply(&ShellDesktop, request));
    if matches!(result, Transition::Unchanged | Transition::Reentrant) {
        log::info!("s2c-shell: show-desktop {result:?} request={request:?}");
        return;
    }
    if let Transition::Hidden(_) = result {
        let desktop = super::desktop::desktop_hwnd();
        let tray = WIN_KEY_TRAY_HWND.load(Ordering::Acquire) as HWND;
        // SW_MINIMIZE can leave an iconic window as the foreground window.
        // Do not steal focus from a newly opened or non-minimizable application.
        // SAFETY: the owner thread keeps Progman alive during the transaction.
        let foreground = unsafe { GetForegroundWindow() };
        if !desktop.is_null()
            && (foreground.is_null() || foreground == tray || is_window_cloaked(foreground)
                || unsafe { IsWindowVisible(foreground) == 0 || IsIconic(foreground) != 0 })
        {
            if let Some(owner)=ShellDesktop::identify(desktop) {watch_focus(owner);}
            // SAFETY: no RefCell is held. Progman stays at HWND_BOTTOM.
            if unsafe { SetForegroundWindow(desktop) } != 0 {
                // SAFETY: both windows belong to the current desktop shell thread.
                unsafe { let _ = super::ffi::SetFocus(desktop); }
            }
        }
    }
    super::desktop::lower_desktop();
    // SAFETY: no handle ownership is transferred by the snapshot.
    let fg = unsafe { GetForegroundWindow() } as usize;
    log::info!("s2c-shell: show-desktop {result:?} foreground={fg:#x} request={request:?}");
    sync_task_windows();
}

/// Win+Home.
fn toggle_others() {
    let Some(front) = ShellDesktop.foreground() else {
        return;
    };
    // SAFETY: follows owners, with null for a stale handle.
    let owner = unsafe {
        let root = windows::Win32::UI::WindowsAndMessaging::GA_ROOTOWNER.0;
        super::ffi::GetAncestor(front.hwnd as HWND, root)
    };
    let owner = ShellDesktop::identify(owner).unwrap_or(front);
    let desktop = Others {
        desktop: &ShellDesktop,
        front,
        owner,
    };
    let result = OTHERS.with(|cycle| cycle.apply(&desktop, Request::Toggle));
    log::info!(
        "s2c-shell: other windows {result:?} front={:#x}",
        front.hwnd
    );
    sync_task_windows();
}

fn run_key(hwnd: HWND, key: more_keys::Key) {
    use more_keys::Key;
    let program = |name: &str, params: &str| {
        let file = super::session::system_directory().map(|dir| format!(r"{dir}\{name}"));
        match file {
            Ok(file) => taskbar_pins::launch_async(file, params.to_owned()),
            Err(error) => log::warn!("s2c-keys: {name}: {error}"),
        }
    };
    match key {
        Key::Program { place, another } => numbers::press(hwnd, place, another),
        Key::Others => toggle_others(),
        Key::Buttons => walk::start(hwnd, walk::Part::Buttons),
        Key::Corner => walk::start(hwnd, walk::Part::Corner),
        Key::Piece => program("SnippingTool.exe", "/clip"),
        Key::Signs => program("charmap.exe", ""),
        Key::Windows { back, stays } => switcher::press(back, stays),
    }
}

fn show_winx_menu(hwnd: HWND, previous: Option<Window>) {
    cancel_chord(hwnd);
    let show_features = !super::native_tools::applies()
        || start_menu::StartMenuCapabilities::detect_live().optional_features;
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    sync_uxtheme_menu_mode(hwnd, is_dark);
    let mut pt = POINT { x: 8, y: 0 };
    unsafe {
        let _ = ClientToScreen(hwnd, &mut pt);
    }
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("app.file_explorer")).as_ptr());
        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("app.task_manager")).as_ptr());
        AppendMenuW(menu, MF_STRING, 14, wide(l10n::tr("place.settings")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("tb.winx_terminal")).as_ptr());
        AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("tb.winx_cmd_admin")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let pwr_lbl = match l10n::current_lang() {
            l10n::ShellLang::ZhHans | l10n::ShellLang::ZhHant => "电源选项",
            l10n::ShellLang::Ja => "電源オプション",
            l10n::ShellLang::Ko => "전원 옵션",
            l10n::ShellLang::En => "Power Options",
        };
        AppendMenuW(menu, MF_STRING, 15, wide(pwr_lbl).as_ptr());
        AppendMenuW(menu, MF_STRING, 16, wide(l10n::tr("tb.winx_system")).as_ptr());
        AppendMenuW(menu, MF_STRING, 5, wide(l10n::tr("place.device_manager")).as_ptr());
        AppendMenuW(menu, MF_STRING, 6, wide(l10n::tr("tb.winx_diskmgmt")).as_ptr());
        AppendMenuW(menu, MF_STRING, 7, wide(l10n::tr("tb.winx_net")).as_ptr());
        AppendMenuW(menu, MF_STRING, 8, wide(l10n::tr("place.control_panel")).as_ptr());
        if show_features {
            AppendMenuW(menu, MF_STRING, 9, wide(l10n::tr("place.windows_features")).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 10, wide(l10n::tr("place.run")).as_ptr());
        AppendMenuW(menu, MF_STRING, 11, wide(l10n::tr("power.lock")).as_ptr());
        AppendMenuW(menu, MF_STRING, 12, wide(l10n::tr("power.restart")).as_ptr());
        AppendMenuW(menu, MF_STRING, 13, wide(l10n::tr("power.shutdown")).as_ptr());

        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() != hwnd {
            DestroyMenu(menu);
            log::warn!("s2c-chord: Win+X owner foreground denied");
            return;
        }
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        // WM_NULL after tracking prevents a repeated tray popup being
        // dismissed immediately (TrackPopupMenu documentation).
        let _ = PostMessageW(hwnd, 0, 0, 0);
        sel
    };
    if cmd == 0 {
        // Escape closes the native popup. Keep any other visible app chosen
        // while it was tracking, even if that app shares the original PID.
        if let Some(win) = previous
            && win.hwnd != hwnd as usize
            && ShellDesktop.is_minimized(win) == Some(false)
            && is_taskbar_window(win.hwnd as HWND)
            // SAFETY: no borrowed state spans this last foreground check.
            && unsafe { GetForegroundWindow() } == hwnd
        {
            ShellDesktop.focus(win);
            log::info!("s2c-chord: dismissed menu return={:#x}", win.hwnd);
        }
        return;
    }
    let caps = start_menu::StartMenuCapabilities::detect_live();
    match cmd {
        1 => super::open_arke_home(),
        2 => super::installation::open_manager_for(super::installation::ManagerSource::WinX),
        3 => {
            if caps.powershell {
                shell_launch(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", "");
            } else {
                shell_launch(r"C:\Windows\System32\cmd.exe", "");
            }
        }
        4 => shell_launch_verb("runas", r"C:\Windows\System32\cmd.exe", "", None),
        5 => {
            if caps.mmc_devmgmt {
                shell_launch(r"C:\Windows\System32\mmc.exe", r"C:\Windows\System32\devmgmt.msc");
            } else if caps.s2c_control {
                shell_launch(r"C:\Windows\System32\s2c-control.exe", "--applet devmgmt");
            }
        }
        6 => shell_launch(r"C:\Windows\System32\mmc.exe", r"C:\Windows\System32\diskmgmt.msc"),
        7 => {
            if caps.ncpa_cpl {
                shell_launch(r"C:\Windows\System32\control.exe", "ncpa.cpl");
            } else {
                super::control_route::Setting::Network.open();
            }
        }
        8 => {
            if caps.s2c_control {
                shell_launch(r"C:\Windows\System32\s2c-control.exe", "");
            } else {
                shell_launch(r"C:\Windows\System32\control.exe", "");
            }
        }
        9 => {
            if let Some(file) = super::native_tools::features(&caps) {
                shell_launch(&file, "");
            }
        }
        10 => open_run_dialog(null_mut()),
        11 => session::dispatch(PowerAction::Lock),
        12 => session::dispatch(PowerAction::Restart),
        13 => session::dispatch(PowerAction::Shutdown),
        14 => super::control_route::Setting::Home.open(),
        15 => super::control_route::open_power(),
        16 => super::control_route::Setting::About.open(),
        _ => {}
    }
}

fn show_quick_explorer_menu(hwnd: HWND, pt: POINT) {
    // STRICTLY NO "Quit / 退出" item! Pure native Windows File Explorer jump menu.
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    sync_uxtheme_menu_mode(hwnd, is_dark);
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("tb.qe_home")).as_ptr());
        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("tb.qe_c")).as_ptr());
        AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("tb.qe_user")).as_ptr());
        AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("tb.qe_recycle")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 5, wide(super::folder_options_dialog::title()).as_ptr());
        super::fm_view::menu(menu);
        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        1 => super::open_arke_home(),
        2 => super::open_arke_path(std::path::PathBuf::from(r"C:\")),
        3 => {
            let prof = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Administrator".into());
            super::open_arke_path(std::path::PathBuf::from(prof));
        }
        4 => super::open_arke_recycle_bin(),
        6 | 7 => super::fm_view::select_from_taskbar(cmd == 7),
        5 => {
            if let Ok(exe) = std::env::current_exe() {
                taskbar_pins::launch_async(
                    exe.to_string_lossy().into_owned(), super::folder_options::FLAG.to_owned(),
                );
            }
        }
        _ => {}
    }
}

/// Exe file name stem (`C:\x\Foo.exe` → `Foo`) for menu labels.
fn exe_display_name(path: &str) -> String {
    if let Some(title) = super::app_catalog::package_title(Path::new(path)) { return title; }
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Pins / unpins on a worker thread (COM shortcut creation, file IO); the store notifies us.
pub(super) fn pin_async(path: PathBuf, pin: bool) {
    taskbar_pins::spawn_com_task("s2c-pin", move || {
        let r = if pin {
            taskbar_pins::pin_from_shell(&path)
        } else {
            taskbar_pins::unpin_from_taskbar(&path)
        };
        if let Err(e) = r {
            log::warn!("s2c-shell: {} {}: {e}", if pin { "pin" } else { "unpin" }, path.display());
        }
    });
}

fn receive_dropped_pins(w: WPARAM) {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
    let drop_handle = HDROP(w as *mut std::ffi::c_void);
    if drop_handle.0.is_null() { return; }
    let mut files = Vec::new();
    // SAFETY: WM_DROPFILES transfers HDROP to this window. Query sizes before
    // allocating, copy every string into owned memory and release exactly once.
    let count = unsafe { DragQueryFileW(drop_handle, u32::MAX, None) };
    for index in 0..count.min(512) {
        // SAFETY: index belongs to the bounded list, not yet released.
        let n = unsafe { DragQueryFileW(drop_handle, index, None) };
        if !(1..32_768).contains(&n) { continue; }
        let mut path = vec![0u16; n as usize + 1];
        // SAFETY: n+1 WCHARs hold the complete NUL-terminated path.
        if unsafe { DragQueryFileW(drop_handle, index, Some(&mut path)) } == n {
            files.push(PathBuf::from(OsString::from_wide(&path[..n as usize])));
        }
    }
    // SAFETY: all paths are owned, the drop handle has one recipient.
    unsafe { DragFinish(drop_handle) };
    taskbar_pins::spawn_com_task("s2c-drop-pins", move || {
        let pins = PinStore::user();
        for path in files {
            if taskbar_pins::is_pinnable(&path) && let Err(err) = pins.pin(&path) {
                log::warn!("s2c-shell: dropped pin failed: {err}");
            }
        }
        taskbar_pins::notify_tray();
    });
}

fn open_file_location(path: &Path) {
    let target = taskbar_pins::file_location_target(path);
    if let Some(parent) = target.parent() {
        super::open_arke_select(parent.to_path_buf(), target.clone());
    } else {
        super::open_arke_path(target);
    }
}

fn show_task_item_menu(hwnd: HWND, target_hwnd: HWND, pt: POINT) {
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    sync_uxtheme_menu_mode(hwnd, is_dark);
    // Snapshot everything the menu needs; no borrow is held across TrackPopupMenu.
    let info = TASKBAR.with(|c| {
        c.try_borrow().ok().and_then(|b| {
            b.as_ref().map(|st| {
                let task = st.tasks.iter().find(|t| t.hwnd == target_hwnd);
                let exe_path = task.map(|t| t.exe_path.clone()).unwrap_or_default();
                let exe_key = task.map(|t| t.exe_key.clone()).unwrap_or_default();
                let pin = st
                    .pins
                    .iter()
                    .find(|p| !exe_key.is_empty() && p.key == exe_key)
                    .map(|p| (p.lnk.clone(), p.title.clone()));
                let same_app = st.tasks.iter().filter(|t| !exe_key.is_empty() && t.exe_key == exe_key).count();
                (exe_path, pin, same_app)
            })
        })
    });
    let (exe_path, pin, same_app) = info.unwrap_or_default();
    let exe = (!exe_path.is_empty()).then(|| PathBuf::from(&exe_path));
    let pinnable = exe.as_deref().is_some_and(taskbar_pins::is_pinnable);
    let app_label = pin.as_ref().map(|(_, t)| t.clone()).unwrap_or_else(|| exe_display_name(&exe_path));
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        if exe.is_some() && !app_label.is_empty() {
            AppendMenuW(menu, MF_STRING, 20, wide(&menu_text(&app_label)).as_ptr());
            if exe.as_deref().is_some_and(taskbar_pins::can_run_as_admin) {
                AppendMenuW(menu, MF_STRING, 21, wide(l10n::tr("r3t.run_as_admin")).as_ptr());
            }
            if pin.is_some() {
                AppendMenuW(menu, MF_STRING, 23, wide(l10n::tr("r3t.unpin")).as_ptr());
            } else if pinnable {
                AppendMenuW(menu, MF_STRING, 22, wide(l10n::tr("r3t.pin")).as_ptr());
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("tb.restore")).as_ptr());
        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("tb.minimize")).as_ptr());
        AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("tb.maximize")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("r3t.close_window")).as_ptr());
        if same_app > 1 {
            AppendMenuW(menu, MF_STRING, 24, wide(l10n::tr("r3t.close_all_windows")).as_ptr());
        }
        AppendMenuW(menu, MF_STRING, 5, wide(l10n::tr("tb.end_task")).as_ptr());
        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        20 => {
            if let Some((lnk, _)) = &pin {
                taskbar_pins::launch_async(lnk.to_string_lossy().into_owned(), String::new());
            } else if let Some(e) = &exe {
                taskbar_pins::launch_async(e.to_string_lossy().into_owned(), String::new());
            }
        }
        21 => {
            if let Some((lnk, _)) = &pin {
                taskbar_pins::run_as_admin_async(lnk.clone(), String::new());
            } else if let Some(e) = exe {
                taskbar_pins::run_as_admin_async(e, String::new());
            }
        }
        22 => {
            if let Some(e) = exe {
                pin_async(e, true);
            }
        }
        23 => {
            if let Some((lnk, _)) = pin {
                pin_async(lnk, false);
            }
        }
        24 => {
            let all: Vec<HWND> = TASKBAR.with(|c| {
                c.try_borrow().ok().map_or_else(Vec::new, |b| {
                    b.as_ref().map_or_else(Vec::new, |st| {
                        let key = st.tasks.iter().find(|t| t.hwnd == target_hwnd).map(|t| t.exe_key.clone()).unwrap_or_default();
                        st.tasks.iter().filter(|t| !key.is_empty() && t.exe_key == key).map(|t| t.hwnd).collect()
                    })
                })
            });
            for h in all {
                super::foreground::close(h);
            }
        }
        1 => unsafe {
            let _ = PostMessageW(target_hwnd, WM_SYSCOMMAND, SC_RESTORE, 0);
            let _ = SetForegroundWindow(target_hwnd);
        },
        2 => unsafe {
            let _ = PostMessageW(target_hwnd, WM_SYSCOMMAND, SC_MINIMIZE, 0);
        },
        3 => unsafe {
            let _ = PostMessageW(target_hwnd, WM_SYSCOMMAND, SC_MAXIMIZE, 0);
            let _ = SetForegroundWindow(target_hwnd);
        },
        4 => super::foreground::close(target_hwnd),
        // `TaskbarEndTask = 1`
        5 => super::foreground::end_task(target_hwnd),
        _ => {}
    }
    sync_task_windows();
}

/// Right-click on a pinned app that has no window.
fn show_pin_menu(hwnd: HWND, pin_idx: usize, pt: POINT) {
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    sync_uxtheme_menu_mode(hwnd, is_dark);
    let info = TASKBAR.with(|c| {
        c.try_borrow().ok().and_then(|b| {
            b.as_ref()
                .and_then(|st| st.pins.get(pin_idx).map(|p| (p.lnk.clone(), p.title.clone(),
                    p.target.as_deref().and_then(super::activation::package_id).is_some())))
        })
    });
    let Some((lnk, title, packaged)) = info else { return };
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide(&menu_text(&title)).as_ptr());
        if !packaged { AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("r3t.run_as_admin")).as_ptr()); }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("r3t.unpin")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("r3t.open_location")).as_ptr());
        AppendMenuW(menu, MF_STRING, 5, wide(l10n::tr("r3t.properties")).as_ptr());
        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        1 => taskbar_pins::launch_async(lnk.to_string_lossy().into_owned(), String::new()),
        2 => {
            // Elevate the shortcut itself so its arguments / working directory are honoured.
            taskbar_pins::run_as_admin_async(lnk, String::new());
        }
        3 => pin_async(lnk, false),
        4 => open_file_location(&lnk),
        5 => {
            let _ = super::security_cli::spawn_native_properties(&lnk, None);
        }
        _ => {}
    }
}

/// Right-click on the network tray button.
fn show_net_menu(hwnd: HWND, pt: POINT) {
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    let native_wlan = net_flyout::native_wlan_flyout_available();
    sync_uxtheme_menu_mode(hwnd, is_dark);
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        if native_wlan {
            AppendMenuW(menu, MF_STRING, 5, wide(l10n::tr("r3t.net.native_panel")).as_ptr());
            AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("r3t.net.builtin_flyout")).as_ptr());
        } else {
            AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("r3t.net.open_flyout")).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("r3t.net.settings")).as_ptr());
        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("r3t.net.adapters")).as_ptr());
        if !super::update_entries::applies() {
            AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("r3t.net.troubleshoot")).as_ptr());
        }
        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        1 => net_flyout::launch_network_target("settings", ""),
        2 => net_flyout::launch_network_target("ncpa", ""),
        3 if !super::update_entries::applies() => net_flyout::launch_network_target("troubleshoot", ""),
        4 => flyouts::toggle(FlyoutKind::Network),
        5 => net_flyout::launch_network_target("native_wlan", ""),
        _ => {}
    }
}

/// The windows and pinned programs that have no room in the row.
fn show_more_menu(hwnd: HWND) {
    enum Entry {
        Window(HWND),
        Pin(PathBuf),
    }
    let listed = TASKBAR.with(|c| {
        let state = c.try_borrow().ok()?;
        let st = state.as_ref()?;
        let (rect, _) = st
            .hits
            .iter()
            .find(|(_, hit)| matches!(hit, BarHit::MoreBtn))?;
        let entry = |slot: &Slot| match *slot {
            Slot::Window { task, .. } => {
                let item = st.tasks.get(task)?;
                Some((Entry::Window(item.hwnd), item.title.clone(), item.active))
            }
            Slot::Pin(index) => {
                let pin = st.pins.get(index)?;
                Some((Entry::Pin(pin.lnk.clone()), pin.title.clone(), false))
            }
        };
        let entries: Vec<_> = st.more.iter().filter_map(entry).collect();
        Some((
            entries,
            POINT {
                x: rect.left,
                y: rect.top,
            },
            st.is_dark,
        ))
    });
    let Some((entries, mut pt, is_dark)) = listed else {
        return;
    };
    sync_uxtheme_menu_mode(hwnd, is_dark);
    // SAFETY: a menu of our own. No borrow is held while it is open.
    let choice = unsafe {
        ClientToScreen(hwnd, &mut pt);
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (index, (_, title, active)) in entries.iter().enumerate() {
            const MF_CHECKED: u32 = 8;
            let flags = MF_STRING | if *active { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, index + 1, wide(&menu_text(title)).as_ptr());
        }
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON;
        let choice = shell_loop::track_menu(menu, flags, pt, hwnd);
        DestroyMenu(menu);
        choice
    };
    let index = usize::try_from(choice)
        .ok()
        .and_then(|choice| choice.checked_sub(1));
    match index.and_then(|index| entries.into_iter().nth(index)) {
        Some((Entry::Window(target), ..)) => {
            // The menu took the foreground, so a window that was in front is not any more.
            if super::foreground::window(target).is_some() {
                // SAFETY: only asks. The window may be gone.
                if unsafe { IsIconic(target) } != 0 {
                    super::foreground::show(target, SW_RESTORE);
                }
                unsafe {
                    let _ = SetForegroundWindow(target);
                }
            }
            sync_task_windows();
        }
        Some((Entry::Pin(lnk), ..)) => {
            taskbar_pins::launch_async(lnk.to_string_lossy().into_owned(), String::new());
        }
        None => {}
    }
}

/// A title as it is, without letters that become shortcuts, and not wider than a menu should be.
fn menu_text(title: &str) -> String {
    const LONGEST: usize = 70;
    let mut text: String = title.chars().take(LONGEST).collect();
    if title.chars().nth(LONGEST).is_some() {
        text.push('…');
    }
    text.replace('\t', " ").replace('&', "&&")
}

/// Pin index the task at `task_idx` belongs to (matching process image), if any.
fn pin_of_task(st: &TaskbarState, task_idx: usize) -> Option<usize> {
    let key = &st.tasks.get(task_idx)?.exe_key;
    if key.is_empty() {
        return None;
    }
    st.pins.iter().position(|p| &p.key == key)
}

/// Fast "is `path` pinned?" for context menus on the shell thread: answers from the taskbar's
/// in-memory pins (no folder scan); falls back to [`taskbar_pins::is_pinned`] elsewhere.
pub(crate) fn is_pinned_cached(path: &Path) -> bool {
    let is_lnk = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let key = if is_lnk {
        taskbar_pins::resolve_shortcut(path)
            .and_then(|i| i.target)
            .map(|t| taskbar_pins::normalize_key(&t))
            .unwrap_or_default()
    } else {
        taskbar_pins::normalize_key(path)
    };
    let lnk_key = taskbar_pins::normalize_key(path);
    let answer = TASKBAR.with(|c| {
        let b = c.try_borrow().ok()?;
        let st = b.as_ref()?;
        Some(st.pins.iter().any(|p| {
            (!key.is_empty() && p.key == key)
                || taskbar_pins::normalize_key(&p.lnk) == lnk_key
                || (is_lnk && key.is_empty() && p.name.to_lowercase() == name)
        }))
    });
    answer.unwrap_or_else(|| taskbar_pins::is_pinned(path))
}

/// Click (on release) of a task / pin button.
fn activate_button(hwnd: HWND, hit: BarHit, new_instance: bool) {
    match hit {
        BarHit::PinBtn(pi) => {
            let lnk = TASKBAR.with(|c| {
                c.try_borrow().ok().and_then(|b| b.as_ref().and_then(|st| st.pins.get(pi).map(|p| p.lnk.clone())))
            });
            if let Some(lnk) = lnk {
                taskbar_pins::launch_async(lnk.to_string_lossy().into_owned(), String::new());
            }
        }
        BarHit::TaskBtn(idx) => {
            let task = TASKBAR.with(|c| {
                c.try_borrow().ok().and_then(|b| {
                    b.as_ref().and_then(|st| {
                        st.tasks.get(idx).map(|t| {
                            let lnk = pin_of_task(st, idx).and_then(|pi| st.pins.get(pi)).map(|p| p.lnk.clone());
                            (t.clone(), lnk)
                        })
                    })
                })
            });
            let Some((t, lnk)) = task else { return };
            if new_instance {
                // Its program would start with the rights of the desktop.
                if !super::desktop_actor::destination(t.hwnd) {
                    log::info!(
                        "s2c-shell: hwnd={:#x} belongs to another account, no second instance",
                        t.hwnd as usize
                    );
                    return;
                }
                if let Some(l) = lnk {
                    taskbar_pins::launch_async(l.to_string_lossy().into_owned(), String::new());
                } else if !t.exe_path.is_empty() {
                    taskbar_pins::launch_async(t.exe_path, String::new());
                }
                return;
            }
            if t.active && !t.minimized {
                super::foreground::show(t.hwnd, SW_MINIMIZE);
            } else {
                if t.minimized {
                    super::foreground::show(t.hwnd, SW_RESTORE);
                } else if unsafe { IsZoomed(t.hwnd) == 0 } {
                    super::foreground::show(t.hwnd, SW_SHOW);
                }
                unsafe {
                    let _ = SetForegroundWindow(super::foreground::keyboard_of(t.hwnd));
                }
            }
            sync_task_windows();
        }
        BarHit::MoreBtn => show_more_menu(hwnd),
        _ => {}
    }
    unsafe {
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Ends a drag: persists the new pin order (worker thread) and reloads.
fn commit_pin_drag(hwnd: HWND, press: Press) {
    let names = TASKBAR.with(|c| {
        let mut b = c.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        let from = press.pin?;
        if from >= st.pins.len() {
            return None;
        }
        let item = st.pins.remove(from);
        let to = press.drop_index.min(st.pins.len());
        st.pins.insert(to, item);
        Some(st.pins.iter().map(|p| p.name.clone()).collect::<Vec<String>>())
    });
    if let Some(names) = names {
        let tray = hwnd as usize;
        let _ = std::thread::Builder::new().name("s2c-pin-order".into()).spawn(move || {
            if !PinStore::user().set_order(&names) {
                log::warn!("s2c-shell: could not persist taskbar pin order");
            }
            unsafe {
                let _ = PostMessageW(tray as HWND, WM_S2C_TASKBAR_PINS_CHANGED, 0, 0);
            }
        });
    }
    unsafe {
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

fn show_taskbar_empty_menu(hwnd: HWND, pt: POINT) {
    let is_dark = TASKBAR.with(|c| c.borrow().as_ref().map_or(!is_light_system_theme(), |st| st.is_dark));
    sync_uxtheme_menu_mode(hwnd, is_dark);
    let cmd = unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("tb.taskmgr")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("tb.show_desktop")).as_ptr());
        AppendMenuW(menu, MF_STRING, 3, wide(l10n::tr("tb.refresh_shell")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 4, wide(l10n::tr("tb.taskbar_settings")).as_ptr());
        AppendMenuW(menu, MF_STRING, 5, wide(l10n::tr("place.control_panel")).as_ptr());
        super::fm_view::menu(menu);
        let _ = SetForegroundWindow(hwnd);
        let sel = shell_loop::track_menu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON, pt, hwnd);
        DestroyMenu(menu);
        sel
    };
    match cmd {
        1 => super::installation::open_manager_for(super::installation::ManagerSource::Taskbar),
        2 => toggle_show_desktop(),
        3 => {
            refresh_catalog(true);
            super::desktop::refresh_desktop();
            sync_task_windows();
        }
        4 => super::control_route::Setting::Taskbar.open(),
        5 => super::desktop::open_control_panel(),
        6 | 7 => super::fm_view::select_from_taskbar(cmd == 7),
        _ => {}
    }
}

fn pointer_start_event(l: LPARAM) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::HTCLIENT;
    let event = l as u32;
    event & 0xffff == HTCLIENT && (event >> 16) == WM_LBUTTONDOWN
}

fn pointer_activation(hwnd: HWND, l: LPARAM) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{MA_ACTIVATE, MA_NOACTIVATE};
    if !pointer_start_event(l) || start_menu::is_open()
        || !(super::installation::coexisting() || super::installation::native_desktop())
    {
        return MA_NOACTIVATE as LRESULT;
    }
    let mut point = POINT::default();
    let mut bar = RECT::default();
    // SAFETY: only query our own borderless tray and the current pointer.
    if unsafe { super::ffi::GetCursorPos(&mut point) == 0
        || super::ffi::GetWindowRect(hwnd, &mut bar) == 0 } {
        return MA_NOACTIVATE as LRESULT;
    }
    let start = TASKBAR.with(|cell| cell.try_borrow().is_ok_and(|state|
        state.as_ref().is_some_and(|tray| tray.hwnd == hwnd
            && tray.hits.iter().any(|(rect, hit)| matches!(hit, BarHit::StartButton)
                && rect.contains(point.x - bar.left, point.y - bar.top)))));
    if !start {
        return MA_NOACTIVATE as LRESULT;
    }
    // SAFETY: a physical click on Start only. USER32 performs the activation
    // itself and still delivers the click. Do not link two input queues.
    let front = unsafe { GetForegroundWindow() };
    let activate = super::start_focus::system_or_inactive(front)
        && super::foreground::current() == front;
    log::info!("s2c-start: mouse activate={activate} foreground={:#x}", front as usize);
    if activate { MA_ACTIVATE as LRESULT } else { MA_NOACTIVATE as LRESULT }
}

// SAFETY: registered only as the window procedure of the current thread's taskbar.
unsafe extern "system" fn taskbar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if let Some(result) = super::session_lifecycle::surface(hwnd, msg, w, l) {
        return result;
    }
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_MOUSEACTIVATE {
        return pointer_activation(hwnd, l);
    }
    if msg == WM_NOTIFICATION_STATE {
        return notification_state(super::startup_gate::in_use(), fullscreen::active());
    }
    if super::session::surface_command(hwnd, msg, w) {
        return 0;
    }
    // A synchronous nested notification can arrive during BeginPaint, COM
    // activation or icon extraction. Never panic across the window procedure.
    let Some(shell_hook_msg) = TASKBAR.with(|c| {
        c.try_borrow_mut().ok().map(|b| b.as_ref().map_or(0, |st| st.shell_hook_msg))
    }) else {
        log::debug!("s2c-shell: nested taskbar message 0x{msg:04x} while updating state");
        if msg == WM_SETTINGCHANGE {
            // SAFETY: defer the refresh without retaining the sender's transient lParam.
            unsafe { PostMessageW(hwnd, WM_SETTINGCHANGE, w, 0); }
            return 0;
        }
        // SAFETY: hwnd and message parameters are passed straight from USER32.
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    };
    if shell_hook_msg != 0 && msg == shell_hook_msg {
        let code = w & 0x7FFF;
        const HSHELL_TASKMAN: usize = 7;
        const HSHELL_APPCOMMAND: usize = 12;
        if code == HSHELL_APPCOMMAND {
            match app_command::command(l) {
                Some(app_command::Command::Search) => {
                    start_request(
                        hwnd,
                        super::start_keys::Source::System,
                        super::start_keys::sent_at(),
                    );
                }
                Some(command) => app_command::run(hwnd, command),
                None => {}
            }
            return 0;
        }
        if code == HSHELL_TASKMAN {
            start_request(hwnd, super::start_keys::Source::System, super::start_keys::sent_at());
            return 1;
        }
        if w & 0xFFFF == HSHELL_FLASH {
            // SAFETY: a plain query.
            taskband::flash(l as HWND, unsafe { GetForegroundWindow() });
        }
        if code == HSHELL_REDRAW {
            window_icon::changed(l as HWND);
        }
        if code == HSHELL_WINDOWDESTROYED {
            FRAME_TASKS.with(|cache| cache.borrow_mut().retain(|key,_| key.hwnd != l as usize));
        }
        if matches!(
            code,
            HSHELL_WINDOWCREATED
                | HSHELL_WINDOWDESTROYED
                | HSHELL_WINDOWACTIVATED
                | HSHELL_REDRAW
                | HSHELL_FLASH
                | HSHELL_RUDEAPPACTIVATED
        ) {
            sync_task_windows();
        }
        return 0;
    }
    if tray::mouse(hwnd, msg, l) {
        return 0;
    }

    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_taskbar(hwnd);
            0
        }
        app_command::WM_S2C_VOLUME => {
            let (level, muted) = (w.min(100) as u32, l != 0);
            TASKBAR.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    (st.vol_pct, st.vol_muted) = (level, muted);
                }
            });
            // SAFETY: draws the sign of the volume again.
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
            // The flyout shows it by itself.
            if !flyouts::is_open(FlyoutKind::Volume) {
                bubble::volume(hwnd, level, muted);
            }
            0
        }
        WM_TIMER => {
            if w == picker::TIMER {
                picker::timer(hwnd);
            } else if w == TIMER_SYNC {
                shell_loop::tick();
                sync_task_windows();
            } else if w == TIMER_CHORD {
                poll_chord(hwnd);
            } else if w == bubble::REST_TIMER {
                bubble::rested(hwnd);
            } else if w == bubble::NOTE_TIMER {
                bubble::time_over(hwnd);
            } else if w == bubble::LEVEL_TIMER {
                bubble::close_volume(hwnd);
            } else if w == TIMER_FOCUS {
                super::restore_stack::tick();
                let pending=RETURN_FOCUS.take();
                if let Some(check)=pending && check.poll() {
                    if RETURN_FOCUS.get().is_none() {RETURN_FOCUS.set(Some(check));}
                } else if RETURN_FOCUS.get().is_none() {
                    super::restore_stack::cancel();
                    // SAFETY: this is the timer on this live taskbar.
                    unsafe { let _=KillTimer(hwnd,TIMER_FOCUS); }
                }
            }
            0
        }
        WM_COPYDATA => {
            if l != 0 {
                let cds = unsafe { &*(l as *const COPYDATASTRUCT) };
                return tray::receive(hwnd, cds);
            }
            0
        }
        taskband::WM_LIST_CHANGED => {
            sync_task_windows();
            0
        }
        WM_SYSCOMMAND => {
            if (w & 0xFFF0) == SC_TASKLIST {
                start_request(hwnd, super::start_keys::Source::System, super::start_keys::sent_at());
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        // The layout switch belongs to the window in front and leaves a menu open.
        WM_HOTKEY if w != HK_WIN_SPACE as usize && shell_loop::leave_menu(hwnd, msg, w, l) => 0,
        WM_HOTKEY => {
            if w != HK_WIN_SPACE as usize { picker::close(hwnd); }
            let more = more_keys::pressed(w, l);
            if !matches!(more, Some(more_keys::Key::Windows { .. })) {
                switcher::close();
            }
            if let Some(key) = more {
                cancel_chord(hwnd);
                start_menu::hide();
                flyouts::hide();
                run_key(hwnd, key);
                return 0;
            }
            if super::start_keys::accepts_search(w, l) {
                cancel_chord(hwnd);
                flyouts::hide();
                log::info!("s2c-search: desktop hotkey id={w}");
                start_menu::show_search();
                super::start_keys::finished();
                // SAFETY: redraw the Start button of the live taskbar.
                unsafe { InvalidateRect(hwnd, null(), 0); }
                return 0;
            }
            if w == action_center::COMMAND {
                if action_center::accepts(hwnd, w, l) {
                    cancel_chord(hwnd);
                    start_menu::hide();
                    flyouts::hide();
                    action_center::open();
                }
                return 0;
            }
            if matches!(w, minimize_keys::MINIMIZE | minimize_keys::RESTORE) {
                if let Some(request) = MINIMIZE_KEYS.get().request(w, l) {
                    cancel_chord(hwnd);
                    start_menu::hide();
                    flyouts::hide();
                    change_desktop(request);
                }
                return 0;
            }
            cancel_chord(hwnd);
            log::info!("s2c-shell: hotkey id={w} system={} foreground={:#x}", l != 0, unsafe { GetForegroundWindow() } as usize);
            match w as i32 {
                HK_WIN_SPACE => {
                    if picker::enabled() {
                        // The hook looked before USER32 could act on the chord.
                        picker::space(hwnd, super::start_keys::hook::take_layout());
                    } else {
                        after_chord(hwnd, ChordGoal::KeepInput);
                    }
                }
                HK_WIN_E => {
                    start_menu::hide();
                    flyouts::hide();
                    super::open_arke_home();
                }
                HK_WIN_R => {
                    start_menu::hide();
                    flyouts::hide();
                    unsafe {
                        let _ = SetForegroundWindow(hwnd);
                    }
                    open_run_dialog(hwnd);
                }
                HK_WIN_D => {
                    start_menu::hide();
                    flyouts::hide();
                    toggle_show_desktop();
                }
                HK_WIN_X => {
                    start_menu::hide();
                    flyouts::hide();
                    if l==0 {
                        after_chord(hwnd, ChordGoal::Menu);
                        // Request foreground during the actual key gesture.
                        // The pending timer verifies ownership before opening.
                        unsafe { let _=SetForegroundWindow(hwnd); }
                    } else {
                        show_winx_menu(hwnd, ShellDesktop.foreground());
                    }
                }
                HK_WIN_I => {
                    start_menu::hide();
                    flyouts::hide();
                    super::control_route::Setting::Home.open();
                }
                HK_WIN_PAUSE => super::control_route::open_system(),
                _ => {}
            }
            0
        }
        WM_APP_S2C_OPEN_START if shell_loop::leave_menu(hwnd, msg, w, l) => 1,
        WM_APP_S2C_OPEN_START => {
            // wParam low nibble: 0=auto, 1=dark, 2=light; bit 0x10 = open All Programs view.
            // lParam: stay_open_ms (0=normal).
            let force_dark = match w & 0x0F {
                1 => Some(true),
                2 => Some(false),
                _ => None,
            };
            let open_all = (w & 0x10) != 0;
            let stay_ms = if l > 0 { Some(l as u32) } else { None };
            flyouts::hide();
            start_menu::show_with_options(force_dark, stay_ms, open_all);
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            1
        }
        WM_APP_S2C_TOGGLE_START => {
            use super::start_keys::{BY_KEY, DISMISS, Source};
            match w {
                DISMISS => start_menu::dismiss_rejected_open(),
                BY_KEY => start_request(hwnd, Source::Key, l as u32),
                // The command line waits for the answer.
                _ => start_request(hwnd, Source::System, super::start_keys::sent_at()),
            }
            1
        }
        WM_APP_S2C_REFRESH_DESKTOP => {
            let mut timer = UiTimer::start();
            reassert_taskman_ownership();
            timer.stage("refresh.taskman");
            resync_taskbar_metrics(hwnd, None);
            timer.stage("refresh.metrics");
            refresh_catalog(true);
            let bt = start_menu::StartMenuCapabilities::detect_live().bluetooth;
            TASKBAR.with(|c| {
                if let Some(st) = c.borrow_mut().as_mut() {
                    st.bt_present = bt;
                }
            });
            start_menu::reload_capabilities();
            timer.stage("refresh.capabilities");
            super::desktop::refresh_desktop();
            timer.stage("refresh.desktop");
            sync_task_windows();
            timer.stage("refresh.tasks");
            1
        }
        WM_APP_S2C_PROBE_TRAY_COUNT => {
            TASKBAR.with(|c| c.borrow().as_ref().map_or(0, |st| st.tray_icons.len() as isize))
        }
        WM_APP_S2C_TOGGLE_THEME => {
            let dark = w == 1;
            set_light_theme(!dark);
            TASKBAR.with(|c| {
                if let Some(st) = c.borrow_mut().as_mut() {
                    st.is_dark = dark;
                    st.tokens = ThemeTokens::for_mode(dark, false);
                }
            });
            start_menu::reload_capabilities();
            set_window_dark_and_round(hwnd, dark, false);
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            1
        }
        super::security_cli::WM_DPICHANGED => {
            picker::close(hwnd);
            resync_taskbar_metrics(hwnd, Some(((w as u32) & 0xFFFF) as i32));
            0
        }
        WM_SETTINGCHANGE => {
            picker::close(hwnd);
            super::environment::settings_changed();
            refresh_catalog(false);
            let alignment = centered();
            let is_dark = !is_light_system_theme();
            let bt = start_menu::StartMenuCapabilities::detect_live().bluetooth;
            TASKBAR.with(|c| {
                if let Some(st) = c.borrow_mut().as_mut() {
                    st.is_dark = is_dark;
                    st.tokens = ThemeTokens::for_mode(is_dark, false);
                    st.bt_present = bt;
                    if st.centered != alignment {
                        st.centered = alignment;
                        st.press = None;
                        st.hover = None;
                        log::info!("s2c-shell: taskbar centered={alignment} via WM_SETTINGCHANGE");
                    }
                }
            });
            resync_taskbar_metrics(hwnd, None);
            start_menu::reload_capabilities();
            set_window_dark_and_round(hwnd, is_dark, false);
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DROPFILES => {
            receive_dropped_pins(w);
            0
        }
        WM_DISPLAYCHANGE => {
            picker::close(hwnd);
            resync_taskbar_metrics(hwnd, None);
            0
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let drag_px = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4);
            let mut over = None;
            let mut sign = false;
            let changed = TASKBAR.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else { return false };
                let Some(st) = b.as_mut() else { return false };
                let mut changed = false;
                if let Some(mut p) = st.press
                    && let Some(dragged) = p.pin
                {
                    if !p.dragging && (x - p.x).abs() >= drag_px {
                        p.dragging = true;
                    }
                    if p.dragging {
                        let groups: Vec<(usize, i32, i32)> =
                            st.pin_groups.iter().map(|(pi, r)| (*pi, r.left, r.right)).collect();
                        p.drop_index = drop_index_for(&groups, dragged, x);
                        let others: Vec<&(usize, i32, i32)> = groups.iter().filter(|g| g.0 != dragged).collect();
                        p.marker_x = match others.get(p.drop_index) {
                            Some(g) => g.1 - s(st.dpi, 2),
                            None => others.last().map_or(x, |g| g.2 + s(st.dpi, 2)),
                        };
                        changed = true;
                    }
                    st.press = Some(p);
                }
                let hit = st.hits.iter().position(|(r, _)| r.contains(x, y));
                sign = hit.is_some_and(|n| matches!(st.hits[n].1, BarHit::ImeBtn));
                if hit != st.hover {
                    st.hover = hit;
                    over = Some(hit.is_some());
                    changed = true;
                }
                changed
            });
            picker::hover(hwnd, sign);
            if let Some(something) = over {
                bubble::moved(hwnd, something);
            }
            if changed {
                unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let taken = TASKBAR.with(|c| {
                let mut b = c.try_borrow_mut().ok()?;
                let st = b.as_mut()?;
                let press = st.press.take()?;
                let up_hit = st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h);
                Some((press, up_hit))
            });
            unsafe {
                let _ = ReleaseCapture();
            }
            if let Some((press, up_hit)) = taken {
                if press.dragging {
                    commit_pin_drag(hwnd, press);
                } else {
                    let same = match (press.hit, up_hit) {
                        (BarHit::TaskBtn(a), Some(BarHit::TaskBtn(b))) | (BarHit::PinBtn(a), Some(BarHit::PinBtn(b))) => a == b,
                        (BarHit::MoreBtn, Some(BarHit::MoreBtn)) => true,
                        _ => false,
                    };
                    if same {
                        activate_button(hwnd, press.hit, press.shift);
                    } else {
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            let had = TASKBAR.with(|c| {
                c.try_borrow_mut().ok().and_then(|mut b| b.as_mut().and_then(|st| st.press.take())).is_some()
            });
            if had {
                unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            }
            0
        }
        WM_MBUTTONUP => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let hit = TASKBAR.with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().and_then(|st| st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)))
            });
            if let Some(h @ (BarHit::TaskBtn(_) | BarHit::PinBtn(_))) = hit {
                activate_button(hwnd, h, true);
            }
            0
        }
        m if m == WM_S2C_TASKBAR_PINS_CHANGED => {
            request_pin_reload(hwnd);
            0
        }
        start_menu::capabilities::READY => {
            let caps = start_menu::StartMenuCapabilities::detect_live();
            TASKBAR.with(|cell| {
                if let Ok(mut state) = cell.try_borrow_mut()
                    && let Some(st) = state.as_mut()
                {
                    st.bt_present = caps.bluetooth;
                }
            });
            start_menu::reload_capabilities();
            // SAFETY: request a repaint after dropping all state borrows.
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            0
        }
        super::app_catalog::WM_CATALOG_READY => {
            start_menu::catalog_ready();
            if w != 0 {
                TASKBAR.with(|c| {
                    if let Ok(mut state)=c.try_borrow_mut() && let Some(st)=state.as_mut() {
                        st.task_icons.invalidate();
                    }
                });
                request_pin_reload(hwnd);
                // SAFETY: new registration may supply a formerly missing icon.
                unsafe { let _=InvalidateRect(hwnd,null(),0); }
            }
            0
        }
        WM_S2C_PINS_LOADED => {
            apply_loaded_pins(hwnd);
            0
        }
        WM_MOUSELEAVE => {
            picker::hover(hwnd, false);
            bubble::moved(hwnd, false);
            let changed = TASKBAR.with(|c| {
                let mut b = c.borrow_mut();
                let Some(st) = b.as_mut() else { return false };
                if st.hover.is_some() {
                    st.hover = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let hit = TASKBAR.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|st| st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h))
            });
            if let Some(h) = hit {
                match h {
                    BarHit::StartButton => {
                        flyouts::hide();
                        if !start_menu::is_open() {
                            // Keep ordinary editors as the previous foreground.
                            // The tray may already have received real activation.
                            // SAFETY: the shell thread owns the tray. Do not hold a
                            // taskbar borrow while USER32 may re-enter its procedure.
                            let front = unsafe { GetForegroundWindow() };
                            if super::start_focus::system_or_inactive(front)
                                && super::foreground::current() == front
                            {
                                // SAFETY: the target is the current window only.
                                let accepted = unsafe { SetForegroundWindow(hwnd) } != 0;
                                log::info!("s2c-start: pointer foreground={:#x} tray_accepted={accepted}", front as usize);
                            }
                        }
                        start_menu::toggle();
                    }
                    BarHit::QuickExplorer => {
                        start_menu::hide();
                        flyouts::hide();
                        super::open_arke_home();
                    }
                    BarHit::TaskBtn(_) | BarHit::PinBtn(_) | BarHit::MoreBtn => {
                        start_menu::hide();
                        flyouts::hide();
                        let pressed = TASKBAR.with(|c| {
                            let mut b = c.try_borrow_mut().ok()?;
                            let st = b.as_mut()?;
                            let pin = match h {
                                BarHit::PinBtn(pi) => Some(pi),
                                BarHit::TaskBtn(ti) => pin_of_task(st, ti),
                                _ => None,
                            };
                            st.press = Some(Press {
                                hit: h,
                                x,
                                pin,
                                shift: (w & MK_SHIFT) != 0,
                                dragging: false,
                                drop_index: 0,
                                marker_x: x,
                            });
                            Some(())
                        });
                        if pressed.is_some() {
                            unsafe {
                                let _ = SetCapture(hwnd);
                            }
                        }
                    }
                    // `tray::mouse` had it before.
                    BarHit::ThirdPartyTray(_) => {}
                    BarHit::ImeBtn => {
                        if picker::enabled() {
                            let (tray, prior) = input_windows();
                            picker::click(tray, prior);
                        } else {
                            cycle_keyboard_layout();
                            sync_task_windows();
                        }
                    }
                    BarHit::NetBtn => {
                        start_menu::hide();
                        net_flyout::open_preferred_network_ui();
                    }
                    BarHit::BtBtn => {
                        start_menu::hide();
                        flyouts::toggle(FlyoutKind::Bluetooth);
                    }
                    BarHit::BatteryBtn => {
                        start_menu::hide();
                        flyouts::toggle(FlyoutKind::Battery);
                    }
                    BarHit::VolBtn => {
                        start_menu::hide();
                        flyouts::toggle(FlyoutKind::Volume);
                    }
                    BarHit::ClockBtn => {
                        start_menu::hide();
                        flyouts::toggle(FlyoutKind::Calendar);
                    }
                    BarHit::ShowDesktop => {
                        start_menu::hide();
                        flyouts::hide();
                        toggle_show_desktop();
                    }
                }
                unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            }
            0
        }
        WM_RBUTTONUP => {
            start_menu::hide();
            flyouts::hide();
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let mut pt = POINT { x, y };
            unsafe { let _ = ClientToScreen(hwnd, &mut pt); }
            let hit = TASKBAR.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|st| st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h))
            });
            match hit {
                Some(BarHit::StartButton) => show_winx_menu(hwnd, None),
                Some(BarHit::QuickExplorer) => show_quick_explorer_menu(hwnd, pt),
                Some(BarHit::TaskBtn(idx)) => {
                    let th = TASKBAR.with(|c| c.borrow().as_ref().and_then(|st| st.tasks.get(idx).map(|t| t.hwnd)));
                    if let Some(target_hwnd) = th {
                        show_task_item_menu(hwnd, target_hwnd, pt);
                    }
                }
                Some(BarHit::PinBtn(pi)) => show_pin_menu(hwnd, pi, pt),
                Some(BarHit::ImeBtn) if super::installation::native_desktop() => {
                    taskbar_pins::launch_async("ms-settings:regionlanguage".to_owned(), String::new());
                }
                Some(BarHit::NetBtn) => show_net_menu(hwnd, pt),
                _ => show_taskbar_empty_menu(hwnd, pt),
            }
            0
        }
        super::ffi::WM_KEYDOWN if walk::key(hwnd, w) => 0,
        super::ffi::WM_SYSKEYDOWN if w == walk::F10 && walk::key(hwnd, w) => 0,
        windows::Win32::UI::WindowsAndMessaging::WM_KILLFOCUS => {
            walk::end(hwnd);
            0
        }
        // `w` had the keyboard before.
        windows::Win32::UI::WindowsAndMessaging::WM_SETFOCUS if flyouts::is_panel(w as HWND) => {
            walk::again(hwnd);
            0
        }
        WM_EXPLORER_EXIT => {
            // wParam != 0 (e.g. `WM_S2C_RELOAD_WPARAM = 0x5332_4352` from `s2c_ui_core::broadcast_shell_reload()`):
            // live capability & theme reload of taskbar + Start Menu + desktop without restarting explorer.exe!
            // wParam == 0: standard Windows / Argus Task Manager graceful Explorer exit (`0x5B4`).
            if w != 0 {
                if !start_menu::should_accept_shell_reload_wparam(w) {
                    return 0;
                }
                refresh_catalog(true);
                let is_dark = !is_light_system_theme();
                let bt = start_menu::StartMenuCapabilities::detect_live().bluetooth;
                TASKBAR.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.is_dark = is_dark;
                        st.tokens = ThemeTokens::for_mode(is_dark, false);
                        st.bt_present = bt;
                    }
                });
                start_menu::reload_capabilities();
                super::desktop::refresh_desktop();
                sync_task_windows();
                unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                return 1;
            }
            log::info!("s2c-shell: received 0x5B4 graceful exit request");
            super::request_shell_quit();
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_DESTROY => {
            picker::shutdown(hwnd);
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

#[cfg(test)]
mod tests {
    use super::super::ffi::WM_RBUTTONDOWN;
    use super::*;

    fn shell_chord(key: u8) -> Option<i32> {
        SHELL_HOTKEYS.iter().find_map(|&(id, vk)| (vk == u32::from(key)).then_some(id))
    }

    #[test]
    fn search_notification_and_minimize_keys_never_use_the_key_stream() {
        for key in *b"SQNM" {
            assert_eq!(shell_chord(key), None);
        }
        assert!(![minimize_keys::MINIMIZE, minimize_keys::RESTORE].contains(&action_center::COMMAND));
        for id in [minimize_keys::MINIMIZE, minimize_keys::RESTORE, action_center::COMMAND] {
            assert!(id < 0xc000);
            assert!(SHELL_HOTKEYS.iter().all(|(other, _)| *other as usize != id));
        }
    }

    #[test]
    fn programs_may_notify_unless_nobody_looks_or_a_film_runs() {
        use windows::Win32::UI::Shell as shell;
        assert_eq!(
            notification_state(true, false),
            shell::QUNS_ACCEPTS_NOTIFICATIONS.0 as LRESULT
        );
        assert_eq!(
            notification_state(true, true),
            shell::QUNS_BUSY.0 as LRESULT
        );
        for full_screen in [false, true] {
            let away = notification_state(false, full_screen);
            assert_eq!(away, shell::QUNS_NOT_PRESENT.0 as LRESULT);
        }
    }

    #[test]
    fn mouse_activation_preserves_right_click_hover_and_other_surfaces() {
        let event = |hit, msg| ((msg as usize) << 16 | hit as usize) as LPARAM;
        assert!(pointer_start_event(event(1, WM_LBUTTONDOWN)));
        assert!(!pointer_start_event(event(0, WM_LBUTTONDOWN)));
        assert!(!pointer_start_event(event(1, WM_RBUTTONDOWN)));
        assert!(!pointer_start_event(event(1, WM_MOUSEMOVE)));
        assert!(!pointer_start_event(event(1, WM_LBUTTONUP)));
    }

    #[test]
    fn safemode_taskmanager_window_with_appwindow_appears_on_taskbar_while_proxy_is_hidden() {
        assert!(
            should_show_on_taskbar(
                "TaskManagerWindow",
                WS_VISIBLE,
                WS_EX_APPWINDOW,
                false,
                true
            ),
            "Safe Mode Win32 fallback TaskManagerWindow (WS_EX_APPWINDOW) must show on taskbar"
        );
        assert!(should_show_on_taskbar("TaskManagerWindow", WS_VISIBLE, 0, false, true));
        // Inbox Task Manager on a complete client uses WS_EX_WINDOWEDGE.
        assert!(should_show_on_taskbar("TaskManagerWindow", 0x14cf_0000, 0x100, false, true));
        assert!(!should_show_on_taskbar("TaskManagerWindow", WS_VISIBLE, 0, true, true));
        assert!(!should_show_on_taskbar("TaskManagerWindow", WS_VISIBLE, 0, false, false));
        assert!(!should_show_on_taskbar("TaskManagerWindow", WS_VISIBLE, WS_EX_TOOLWINDOW, false, true));
        assert!(!should_show_on_taskbar("TaskManagerWindow", 0, WS_EX_APPWINDOW, false, true));
        assert!(should_show_on_taskbar("ApplicationFrameWindow", WS_VISIBLE, 0, false, true));
        assert!(!should_show_on_taskbar("Shell_TrayWnd", WS_VISIBLE, 0, false, true));
        assert!(!should_show_on_taskbar("Progman", WS_VISIBLE, 0, false, true));
    }

    #[test]
    fn manager_surface_uses_real_extent_even_on_a_negative_monitor() {
        let mut rect = RECT { left: 182, top: 166, right: 962, bottom: 756 };
        assert!(manager_has_surface(&rect));
        rect.left -= 1920;
        rect.right -= 1920;
        assert!(manager_has_surface(&rect));
        rect.right = rect.left;
        assert!(!manager_has_surface(&rect));
        rect.right = rect.left + 780;
        rect.bottom = rect.top;
        assert!(!manager_has_surface(&rect));
        assert!(!manager_has_surface(&RECT::default()));
    }

    #[test]
    fn uwp_settings_window_resolves_system_settings_icon_fallback() {
        assert_eq!(
            fallback_uwp_icon_source("ApplicationFrameWindow", "设置"),
            Some(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe")
        );
        assert_eq!(
            fallback_uwp_icon_source("ApplicationFrameWindow", "설정"),
            Some(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe")
        );
        assert_eq!(
            fallback_uwp_icon_source("ApplicationFrameWindow", "Settings"),
            Some(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe")
        );
        assert_eq!(fallback_uwp_icon_source("CabinetWClass", "设置"), None);
        assert_eq!(
            fallback_uwp_icon_source("ApplicationFrameWindow", "Other App"),
            None
        );
    }

    #[test]
    fn pinned_apps_merge_with_their_windows_never_combined_and_unpinned_follow() {
        // pins: notepad, cmd, paint ; windows: cmd#1, explorer, cmd#2, notepad
        let pins = ["c:\\windows\\notepad.exe", "c:\\windows\\system32\\cmd.exe", "c:\\windows\\system32\\mspaint.exe"];
        let tasks = [
            "c:\\windows\\system32\\cmd.exe",
            "c:\\tools\\other.exe",
            "c:\\windows\\system32\\cmd.exe",
            "c:\\windows\\notepad.exe",
            "",
        ];
        let plan = plan_slots(&pins, &tasks);
        assert_eq!(
            plan,
            vec![
                Slot::Window { task: 3, pin: Some(0) },
                Slot::Window { task: 0, pin: Some(1) },
                Slot::Window { task: 2, pin: Some(1) },
                Slot::Pin(2),
                Slot::Window { task: 1, pin: None },
                Slot::Window { task: 4, pin: None },
            ]
        );
        // A pin without a resolvable target never swallows windows with an unknown image.
        assert_eq!(plan_slots(&[""], &[""]), vec![Slot::Pin(0), Slot::Window { task: 0, pin: None }]);
        // Duplicate pins of the same app: the first one owns the windows.
        assert_eq!(
            plan_slots(&["a", "a"], &["a"]),
            vec![Slot::Window { task: 0, pin: Some(0) }, Slot::Pin(1)]
        );
    }

    #[test]
    fn drag_drop_index_counts_groups_left_of_the_cursor_excluding_the_dragged_pin() {
        let groups = [(0, 0, 40), (1, 44, 84), (2, 88, 300)];
        assert_eq!(drop_index_for(&groups, 0, 5), 0);
        assert_eq!(drop_index_for(&groups, 0, 70), 1);
        assert_eq!(drop_index_for(&groups, 0, 400), 2);
        assert_eq!(drop_index_for(&groups, 2, 10), 0);
        assert_eq!(drop_index_for(&groups, 2, 50), 1);
    }

    #[test]
    fn winx_and_input_chords_keep_both_key_transitions() {
        for id in [HK_WIN_X, HK_WIN_SPACE] {
            assert!(observe_reserved(id));
        }
        for id in [HK_WIN_D, HK_WIN_R, HK_WIN_I, HK_WIN_E, HK_WIN_PAUSE] {
            assert!(!observe_reserved(id));
        }
    }

    #[test]
    fn shell_chords_cover_run_explorer_desktop_settings_and_leave_the_rest_to_windows() {
        assert_eq!(shell_chord(b'R'), Some(HK_WIN_R));
        assert_eq!(shell_chord(b'E'), Some(HK_WIN_E));
        assert_eq!(shell_chord(b'D'), Some(HK_WIN_D));
        assert_eq!(shell_chord(b'X'), Some(HK_WIN_X));
        assert_eq!(shell_chord(b'I'), Some(HK_WIN_I));
        assert!(SHELL_HOTKEYS.contains(&(HK_WIN_PAUSE, VK_PAUSE)));
        // Lock, snap and the layout switch belong to win32k. Asking for the last one is what
        // left error 1409 in the log of every start.
        for vk in [u32::from(b'L'), 0x25, 0x26, 0x27, 0x28, 0x20] {
            assert!(SHELL_HOTKEYS.iter().all(|(_, other)| *other != vk));
        }
        assert!(EARLY_HOTKEYS.iter().all(|id| SHELL_HOTKEYS.iter().any(|(other, _)| other == id)));
    }
}
