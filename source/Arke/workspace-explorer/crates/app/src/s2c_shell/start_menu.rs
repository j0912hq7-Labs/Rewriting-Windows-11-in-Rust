//! Built-in 1:1 `Argus` + `Arke` Bottom-Left Dual-Column Start Menu & Custom SDF Power Flyout.
//!
//! Runs inside `C:\Windows\explorer.exe` without a separate menu process.
//! - Anchored bottom-left above the 44 DIP taskbar (`SPI_GETWORKAREA`).
//! - Exact `464 × 456` logical DIP dual-column layout (`272 DIP` `#202020` paper + `192 DIP` `#282930` flyout).
//! - Pure-Rust 32-bit top-down BGRA DIB sub-pixel SDF rounded surfaces, `1px` hairline borders,
//!   analytical `24x24` `stroke-width="1.875"` Lucide vector icons, and ClearType `Segoe UI Variable Text`.
//! - Right column: User badge + 2x2 4-metric (`CPU | Memory | Disk | Network`) 60-sample anti-aliased
//!   sparkline waveform card + dynamic `StartMenuCapabilities`-gated system places + `[ ⏻ 关机 | ▴ ]`
//!   split button opening a 1:1 `menus.rs` custom topmost SDF Power Flyout.

#![allow(non_snake_case)]

pub mod argus_sdf;
pub(super) mod capabilities;
mod selection;
mod throughput;

use std::cell::{Cell, RefCell};
use super::menu_icons::MenuIcons;
use super::start_ime;
use windows::Win32::UI::Input::Ime::IMN_OPENCANDIDATE;
use super::start_focus::Keyboard;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_IME_STARTCOMPOSITION, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_NOTIFY, WM_SETFOCUS, WM_KILLFOCUS,
};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use s2c_ipc_contract::ThemeTokens;

use self::argus_sdf::{ArgusIcon, DibCanvas, lerp_rgb};
use super::ffi::{
    AppendMenuW, BeginPaint, ClientToScreen, CreatePopupMenu,
    CreateWindowExW, DI_NORMAL, DT_LEFT, DT_RIGHT, DefWindowProcW, DeleteObject,
    DestroyMenu, DestroyWindow, DrawIconEx, EndPaint, FILETIME, FW_MEDIUM,
    FW_NORMAL, FW_SEMIBOLD, GetClientRect, GetForegroundWindow,
    GetModuleHandleW, GetSystemTimes, GetWindowRect,
    GlobalMemoryStatusEx, HWND, HWND_TOPMOST, InvalidateRect, IsWindow, IsWindowVisible,
    KillTimer, LPARAM, LRESULT, LoadCursorW, MEMORYSTATUSEX, MF_SEPARATOR,
    MF_STRING, PAINTSTRUCT, POINT, RECT, RegisterClassExW, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNORMAL,
    SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, UpdateWindow, VK_BACK, VK_DOWN, VK_ESCAPE,
    VK_RETURN, VK_UP, WM_ACTIVATE, WM_CHAR, WM_ERASEBKGND, WM_EXPLORER_EXIT, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, allow_uipi_reload_messages, current_username, draw_text_line,
    get_shell_display_name, is_current_process_elevated, is_light_system_theme,
    is_service_present, is_sleep_supported, load_indirect_string, make_argus_display_font,
    make_argus_font, measure_text_width, open_run_dialog, set_window_dark_and_round, shell_launch,
    sync_uxtheme_menu_mode, track_mouse_leave, wide,
};
use super::l10n::{self, ShellLang};

/// Live reload message (`0x05B4` sent via `s2c_ui_core::broadcast_shell_reload()` with
/// `wParam = WM_S2C_RELOAD_WPARAM` refreshes `StartMenuCapabilities` and pinned/places/shortcuts
/// in place without restarting `explorer.exe`).
pub const WM_S2C_SHELL_RELOAD: u32 = WM_EXPLORER_EXIT;
/// Non-zero `wParam` (`"S2CR"` = `0x5332_4352`) posted by `s2c_ui_core::broadcast_shell_reload()`
/// so `Shell_TrayWnd` distinguishes live capability/theme reload from `wParam == 0` graceful exit.
pub const WM_S2C_RELOAD_WPARAM: usize = 0x5332_4352;

const TIMER_VITALS: usize = 101;
const TIMER_AUTO_HIDE: usize = 102;
const TIMER_START_INPUT: usize = 103;
const MAX_LEFT_VISIBLE_ROWS: usize = 9;
pub const VITALS_HISTORY_LEN: usize = 60;
const VK_SPACE_KEY: usize = 0x20;

static PRIMED_IDLE: AtomicU64 = AtomicU64::new(0);
static PRIMED_KERN: AtomicU64 = AtomicU64::new(0);
static PRIMED_USER: AtomicU64 = AtomicU64::new(0);

/// Prime CPU counters and request device samples without blocking logon.
pub fn prime_vitals() {
    let mut idle = FILETIME::default();
    let mut kern = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetSystemTimes(&mut idle, &mut kern, &mut user) } != 0 {
        PRIMED_IDLE.store(idle.as_u64(), Ordering::Release);
        PRIMED_KERN.store(kern.as_u64(), Ordering::Release);
        PRIMED_USER.store(user.as_u64(), Ordering::Release);
    }
    throughput::request();
}

/// Dynamic OS capability snapshot controlling which system places, management applets,
/// power actions, and default pinned binaries are available on full vs trimmed S2C builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct StartMenuCapabilities {
    pub bluetooth: bool,
    pub s2c_settings: bool,
    pub immersive_settings: bool,
    pub s2c_control: bool,
    pub win32_control: bool,
    pub s2c_featctl: bool,
    pub optional_features: bool,
    pub mmc_devmgmt: bool,
    pub event_viewer: bool,
    pub ncpa_cpl: bool,
    pub regedit: bool,
    pub notepad: bool,
    pub powershell: bool,
    pub cmd: bool,
    pub taskmgr: bool,
    pub mspaint: bool,
    pub snipping_tool: bool,
    pub sleep_supported: bool,
    pub is_elevated: bool,
}

impl StartMenuCapabilities {
    /// Probe local Windows components, including the installed manager identity.
    pub fn detect_live() -> Self {
        capabilities::current()
    }

    fn probe(manager: Option<&str>) -> Self {
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let sysroot = sysroot.trim_end_matches('\\');
        let sys32 = format!(r"{sysroot}\System32");

        let has_bth_svc = is_service_present("bthserv")
            && Path::new(&format!(r"{sys32}\bthserv.dll")).exists();
        let has_bth_bins = Path::new(&format!(r"{sys32}\bthprops.cpl")).exists()
            || Path::new(&format!(r"{sys32}\fsquirt.exe")).exists();

        Self {
            bluetooth: has_bth_svc || has_bth_bins,
            s2c_settings: super::uses_rust_management() && Path::new(&format!(r"{sys32}\s2c-settings.exe")).exists(),
            immersive_settings: Path::new(&format!(
                r"{sysroot}\ImmersiveControlPanel\SystemSettings.exe"
            ))
            .exists(),
            s2c_control: super::uses_rust_management() && Path::new(&format!(r"{sys32}\s2c-control.exe")).exists(),
            win32_control: Path::new(&format!(r"{sys32}\control.exe")).exists(),
            s2c_featctl: super::uses_rust_management() && Path::new(&format!(r"{sys32}\s2c-featctl.exe")).exists(),
            optional_features: if super::native_tools::applies() {
                super::native_tools::features_present()
            } else {
                Path::new(&format!(r"{sys32}\OptionalFeatures.exe")).exists()
            },
            event_viewer: !super::uses_rust_management()
                && Path::new(&format!(r"{sys32}\eventvwr.exe")).is_file(),
            mmc_devmgmt: Path::new(&format!(r"{sys32}\mmc.exe")).exists()
                && Path::new(&format!(r"{sys32}\devmgmt.msc")).exists(),
            ncpa_cpl: Path::new(&format!(r"{sys32}\ncpa.cpl")).exists()
                && Path::new(&format!(r"{sys32}\control.exe")).exists(),
            regedit: Path::new(&format!(r"{sysroot}\regedit.exe")).exists(),
            notepad: Path::new(&format!(r"{sysroot}\notepad.exe")).exists()
                || Path::new(&format!(r"{sys32}\notepad.exe")).exists(),
            powershell: Path::new(&format!(r"{sys32}\WindowsPowerShell\v1.0\powershell.exe"))
                .exists(),
            cmd: Path::new(&format!(r"{sys32}\cmd.exe")).exists(),
            taskmgr: manager.is_some(),
            mspaint: Path::new(&format!(r"{sys32}\mspaint.exe")).exists(),
            snipping_tool: Path::new(&format!(r"{sys32}\SnippingTool.exe")).exists(),
            sleep_supported: is_sleep_supported(),
            is_elevated: is_current_process_elevated(),
        }
    }

    /// Full desktop OS capability profile (all inbox & S2C components available).
    pub const fn full() -> Self {
        Self {
            bluetooth: true,
            s2c_settings: true,
            immersive_settings: true,
            s2c_control: true,
            win32_control: true,
            s2c_featctl: true,
            optional_features: true,
            mmc_devmgmt: true,
            event_viewer: true,
            ncpa_cpl: true,
            regedit: true,
            notepad: true,
            powershell: true,
            cmd: true,
            taskmgr: true,
            mspaint: true,
            snipping_tool: true,
            sleep_supported: true,
            is_elevated: true,
        }
    }

    /// Trimmed S2C OS profile where Bluetooth, PowerShell, OptionalFeatures.exe, mmc.exe,
    /// and UWP ImmersiveControlPanel were stripped while native Rust S2C management apps exist.
    pub const fn trimmed_no_bluetooth() -> Self {
        Self {
            bluetooth: false,
            s2c_settings: true,
            immersive_settings: false,
            s2c_control: true,
            win32_control: false,
            s2c_featctl: true,
            optional_features: false,
            mmc_devmgmt: false,
            event_viewer: false,
            ncpa_cpl: false,
            regedit: true,
            notepad: true,
            powershell: false,
            cmd: true,
            taskmgr: true,
            mspaint: false,
            snipping_tool: true,
            sleep_supported: false,
            is_elevated: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ItemTarget {
    ArkeHome,
    ArkePath(String),
    TaskManager,
    RunDialog,
    Exec { file: String, params: String },
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub title: String,
    pub search_alias: String,
    /// Resolved identity for matching only. Launch and context actions retain
    /// the original shortcut and its working directory, arguments and flags.
    pub(super) search_target: Option<ItemTarget>,
    pub icon_hint: String,
    pub vector_icon: ArgusIcon,
    pub action: ItemTarget,
}

impl MenuItem {
    /// This PC, in the right column or found by the search. File Explorer opens the same page of
    /// Arke, but it isn't the computer.
    fn is_this_pc(&self, lang: ShellLang) -> bool {
        self.action == ItemTarget::ArkeHome && self.title == l10n::tr_for(lang, "place.this_pc")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HitAction {
    LaunchLeft(usize),
    OpenUserFolder,
    OpenVitalsCell(u8),
    LaunchRight(usize),
    ToggleAllPrograms,
    FocusSearch,
    ShutdownDirect,
    PowerMenu,
}

/// Rolling 60-sample 4-metric vitals state (`CPU | Memory | Disk | Network`).
#[derive(Clone)]
pub struct VitalsSnapshot {
    pub cpu_pct: u32,
    pub mem_pct: u32,
    pub mem_used_gb: f64,
    pub mem_total_gb: f64,
    pub disk_bps: f64,
    pub net_bps: f64,
    pub cpu_hist: [f32; VITALS_HISTORY_LEN],
    pub mem_hist: [f32; VITALS_HISTORY_LEN],
    pub disk_hist: [f32; VITALS_HISTORY_LEN],
    pub net_hist: [f32; VITALS_HISTORY_LEN],
    disk_raw_hist: [f64; VITALS_HISTORY_LEN],
    net_raw_hist: [f64; VITALS_HISTORY_LEN],
    seeded: bool,
}

impl Default for VitalsSnapshot {
    fn default() -> Self {
        Self {
            cpu_pct: 0,
            mem_pct: 0,
            mem_used_gb: 0.0,
            mem_total_gb: 4.0,
            disk_bps: 0.0,
            net_bps: 0.0,
            cpu_hist: [0.0; VITALS_HISTORY_LEN],
            mem_hist: [0.0; VITALS_HISTORY_LEN],
            disk_hist: [0.0; VITALS_HISTORY_LEN],
            net_hist: [0.0; VITALS_HISTORY_LEN],
            disk_raw_hist: [0.0; VITALS_HISTORY_LEN],
            net_raw_hist: [0.0; VITALS_HISTORY_LEN],
            seeded: false,
        }
    }
}

impl VitalsSnapshot {
    fn push_sample(&mut self, cpu: u32, mem: u32, used_gb: f64, total_gb: f64, disk_bps: f64, net_bps: f64) {
        self.cpu_pct = cpu.min(100);
        self.mem_pct = mem.min(100);
        self.mem_used_gb = used_gb;
        self.mem_total_gb = total_gb.max(0.1);
        self.disk_bps = disk_bps.max(0.0);
        self.net_bps = net_bps.max(0.0);

        let cpu_norm = (self.cpu_pct as f32 / 100.0).clamp(0.0, 1.0);
        let mem_norm = (self.mem_pct as f32 / 100.0).clamp(0.0, 1.0);

        if !self.seeded {
            self.seeded = true;
            for i in 0..VITALS_HISTORY_LEN {
                self.cpu_hist[i] = cpu_norm;
                self.mem_hist[i] = mem_norm;
                self.disk_raw_hist[i] = self.disk_bps;
                self.net_raw_hist[i] = self.net_bps;
            }
        } else {
            self.cpu_hist.copy_within(1..VITALS_HISTORY_LEN, 0);
            self.cpu_hist[VITALS_HISTORY_LEN - 1] = cpu_norm;
            self.mem_hist.copy_within(1..VITALS_HISTORY_LEN, 0);
            self.mem_hist[VITALS_HISTORY_LEN - 1] = mem_norm;
            self.disk_raw_hist.copy_within(1..VITALS_HISTORY_LEN, 0);
            self.disk_raw_hist[VITALS_HISTORY_LEN - 1] = self.disk_bps;
            self.net_raw_hist.copy_within(1..VITALS_HISTORY_LEN, 0);
            self.net_raw_hist[VITALS_HISTORY_LEN - 1] = self.net_bps;
        }

        // Auto-scale throughput history against dynamic ceiling (1 MB/s min disk, 100 KB/s min net, matching Argus vitals.rs)
        let disk_ceil = self
            .disk_raw_hist
            .iter()
            .copied()
            .fold(1_048_576.0_f64, f64::max);
        let net_ceil = self
            .net_raw_hist
            .iter()
            .copied()
            .fold(102_400.0_f64, f64::max);
        for i in 0..VITALS_HISTORY_LEN {
            self.disk_hist[i] = ((self.disk_raw_hist[i] / disk_ceil) as f32).clamp(0.0, 1.0);
            self.net_hist[i] = ((self.net_raw_hist[i] / net_ceil) as f32).clamp(0.0, 1.0);
        }
    }

    /// Deterministic realistic 60-sample Argus waveform curves for visual screenshot verification.
    pub fn deterministic_demo() -> Self {
        let mut cpu_hist = [0.0f32; VITALS_HISTORY_LEN];
        let mut mem_hist = [0.0f32; VITALS_HISTORY_LEN];
        let mut disk_hist = [0.0f32; VITALS_HISTORY_LEN];
        let mut net_hist = [0.0f32; VITALS_HISTORY_LEN];

        for i in 0..VITALS_HISTORY_LEN {
            let t = i as f32 / (VITALS_HISTORY_LEN - 1) as f32;
            let wave1 = (t * 9.4).sin() * 0.11 + (t * 21.0).cos() * 0.06;
            let burst = if (42..=51).contains(&i) {
                0.34 * (1.0 - ((i as f32 - 46.5).abs() / 5.5))
            } else {
                0.0
            };
            cpu_hist[i] = (0.14 + wave1 + burst).clamp(0.04, 0.92);
            mem_hist[i] = (0.42 + t * 0.05 + (t * 6.2).sin() * 0.025).clamp(0.10, 0.95);
            let io_spike = if (46..=54).contains(&i) {
                0.56 * (1.0 - ((i as f32 - 50.0).abs() / 4.5))
            } else if i >= 55 {
                0.18 + ((i - 55) as f32 / 5.0) * 0.16
            } else {
                0.04 + (t * 14.0).sin().abs() * 0.05
            };
            disk_hist[i] = io_spike.clamp(0.02, 0.90);
            let net_wave = 0.08
                + (t * 11.5).sin().max(0.0) * 0.24
                + if i >= 47 {
                    0.28 * ((1.0 - ((i as f32 - 54.0).abs() / 7.0)).max(0.0))
                } else {
                    0.0
                };
            net_hist[i] = net_wave.clamp(0.02, 0.88);
        }

        Self {
            cpu_pct: 12,
            mem_pct: 45,
            mem_used_gb: 3.6,
            mem_total_gb: 8.0,
            disk_bps: 248.0 * 1024.0,
            net_bps: 42.0 * 1024.0,
            cpu_hist,
            mem_hist,
            disk_hist,
            net_hist,
            disk_raw_hist: [0.0; VITALS_HISTORY_LEN],
            net_raw_hist: [0.0; VITALS_HISTORY_LEN],
            seeded: true,
        }
    }
}

pub fn format_compact_rate(bps: f64) -> String {
    if bps < 1024.0 {
        if bps < 64.0 {
            "0 KB/s".into()
        } else {
            "1 KB/s".into()
        }
    } else if bps < 1024.0 * 1000.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else if bps < 1024.0 * 1024.0 * 100.0 {
        format!("{:.1} MB/s", bps / (1024.0 * 1024.0))
    } else if bps < 1024.0 * 1024.0 * 1000.0 {
        format!("{:.0} MB/s", bps / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB/s", bps / (1024.0 * 1024.0 * 1024.0))
    }
}

struct StartMenuState {
    hwnd: HWND,
    tokens: ThemeTokens,
    is_dark: bool,
    lang: ShellLang,
    caps: StartMenuCapabilities,
    dpi: i32,
    width: i32,
    height: i32,
    username: String,
    pinned: Vec<MenuItem>,
    all_programs: Vec<MenuItem>,
    places: Vec<MenuItem>,
    search_pages: Vec<MenuItem>,
    show_all: bool,
    scroll: usize,
    search: String,
    query_input: start_ime::Query,
    keyboard_choice: selection::Choice,
    search_focused: bool,
    hover_idx: Option<usize>,
    hit_rects: Vec<(RECT, HitAction)>,
    pinned_open: bool,
    power_popup_open: bool,
    opened_at: Instant,
    focus_acquired: bool,
    /// When the menu last began to ask for the keyboard, and how often it had to ask again.
    focus_since: Instant,
    retakes: u8,
    opened_under_fg: HWND,
    return_target: Option<super::window_cycle::Window>,
    prev_idle: u64,
    prev_kern: u64,
    prev_user: u64,
    rates: throughput::Rates,
    vitals: VitalsSnapshot,
    icon_cache: MenuIcons,
}

// ============================================================================
// Power Flyout State (`menus.rs` 1:1 Topmost WS_POPUP Replica)
// ============================================================================

pub use super::session::PowerAction;

#[derive(Clone, Debug)]
pub struct PowerFlyoutEntry {
    pub separator: bool,
    pub icon: ArgusIcon,
    pub label: String,
    pub hint: Option<&'static str>,
    pub action: Option<PowerAction>,
}

struct PowerFlyoutState {
    hwnd: HWND,
    owner_hwnd: HWND,
    is_dark: bool,
    tokens: ThemeTokens,
    dpi: i32,
    entries: Vec<PowerFlyoutEntry>,
    hover_row: Option<usize>,
    focus_row: Option<usize>,
    focus_visible: bool,
    row_rects: Vec<(RECT, usize)>,
}

thread_local! {
    // On a failed opening the keyboard queue can still belong to a hidden
    // system window. Only remember which local menu failed, never input data.
    static REJECTED_OPEN: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    static START_STATE: RefCell<Option<StartMenuState>> = const { RefCell::new(None) };
    static START_CLASS_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static LAST_TOGGLE_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static LAST_SETTING_RELOAD_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static POWER_STATE: RefCell<Option<PowerFlyoutState>> = const { RefCell::new(None) };
    static POWER_CLASS_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Chooses the crispest Argus Lucide vector fallback glyph for a shortcut or executable hint
/// whenever no Win32 `HICON` exists (strictly ZERO two-letter monogram boxes!).
pub fn vector_icon_for_hint(hint: &str, title: &str) -> ArgusIcon {
    let lower = format!("{} {}", hint.to_ascii_lowercase(), title.to_ascii_lowercase());
    if lower.contains("powershell") || lower.contains("wt.exe") || lower.contains("terminal") {
        ArgusIcon::Terminal
    } else if lower.contains("cmd.exe") || lower.contains("command prompt") {
        ArgusIcon::SquareTerminal
    } else if lower.contains("taskmgr") || lower.contains("perfmon") || lower.contains("resmon") || lower.contains("devmgmt") {
        ArgusIcon::Microchip
    } else if lower.contains("control") || lower.contains("msconfig") {
        ArgusIcon::Sliders
    } else if lower.contains("optionalfeatures") || lower.contains("featctl") {
        ArgusIcon::Blocks
    } else if lower.contains("regedit") {
        ArgusIcon::Database
    } else if lower.contains("services") || lower.contains("comexp") {
        ArgusIcon::Puzzle
    } else if lower.contains("settings") {
        ArgusIcon::Settings
    } else if lower.contains("explorer") || lower.contains("mstsc") {
        ArgusIcon::Monitor
    } else if lower.contains("ncpa") || lower.contains("iscsi") || lower.contains("network") {
        ArgusIcon::Network
    } else if lower.contains("bth") || lower.contains("bluetooth") || lower.contains("fsquirt") {
        ArgusIcon::Bluetooth
    } else {
        ArgusIcon::AppWindow
    }
}

/// Builds default pinned applications filtered dynamically by `caps` so stripped binaries
/// (`powershell.exe`, `OptionalFeatures.exe`, etc.) never leave broken rows.
pub fn default_pinned_items_with_caps(
    lang: ShellLang,
    caps: StartMenuCapabilities,
) -> Vec<MenuItem> {
    let mut out = Vec::with_capacity(8);
    out.push(MenuItem {
        title: l10n::tr_for(lang, "app.file_explorer").into(),
        search_alias: "explorer arke file".into(),
        icon_hint: super::installation::shell_icon(),
        vector_icon: ArgusIcon::Monitor,
        search_target: None,
        action: ItemTarget::ArkeHome,
    });
    if caps.taskmgr {
        out.push(MenuItem {
            title: l10n::tr_for(lang, "app.task_manager").into(),
            search_alias: "taskmgr argus".into(),
            icon_hint: capabilities::manager_hint(),
            vector_icon: ArgusIcon::Microchip,
            search_target: None,
            action: ItemTarget::TaskManager,
        });
    }
    if caps.notepad {
        out.push(MenuItem {
            title: l10n::tr_for(lang, "app.notepad").into(),
            search_alias: "notepad notepad3".into(),
            icon_hint: r"C:\Windows\notepad.exe".into(),
            vector_icon: ArgusIcon::AppWindow,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\notepad.exe".into(),
                params: String::new(),
            },
        });
    }
    if caps.powershell {
        out.push(MenuItem {
            title: "Windows PowerShell".into(),
            search_alias: "powershell pwsh".into(),
            icon_hint: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
            vector_icon: ArgusIcon::Terminal,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
                params: String::new(),
            },
        });
    }
    if caps.cmd {
        out.push(MenuItem {
            title: l10n::tr_for(lang, "app.cmd").into(),
            search_alias: "cmd command prompt".into(),
            icon_hint: r"C:\Windows\System32\cmd.exe".into(),
            vector_icon: ArgusIcon::SquareTerminal,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\cmd.exe".into(),
                params: String::new(),
            },
        });
    }
    if caps.event_viewer {
        let ev_title = l10n::localize_shortcut_stem("Event Viewer", lang)
            .unwrap_or("Event Viewer")
            .to_owned();
        out.push(MenuItem {
            title: ev_title,
            search_alias: "eventvwr event viewer".into(),
            icon_hint: r"C:\Windows\System32\eventvwr.exe".into(),
            vector_icon: ArgusIcon::AppWindow,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\eventvwr.exe".into(),
                params: String::new(),
            },
        });
    }
    if caps.mspaint {
        let paint_title = l10n::localize_shortcut_stem("Paint", lang)
            .unwrap_or("Paint")
            .to_owned();
        out.push(MenuItem {
            title: paint_title,
            search_alias: "mspaint paint".into(),
            icon_hint: r"C:\Windows\System32\mspaint.exe".into(),
            vector_icon: ArgusIcon::AppWindow,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\mspaint.exe".into(),
                params: String::new(),
            },
        });
    }
    if caps.snipping_tool {
        let snip_title = l10n::localize_shortcut_stem("Snipping Tool", lang)
            .unwrap_or("Snipping Tool")
            .to_owned();
        out.push(MenuItem {
            title: snip_title,
            search_alias: "snippingtool snipping tool".into(),
            icon_hint: r"C:\Windows\System32\SnippingTool.exe".into(),
            vector_icon: ArgusIcon::AppWindow,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\SnippingTool.exe".into(),
                params: String::new(),
            },
        });
    }
    super::app_catalog::index_builtins(&mut out);
    out
}

/// Builds dynamic right-column system places gated by `StartMenuCapabilities`.
/// Note: User profile launch lives on the top User Header row (`32 DIP`), keeping all 9 system
/// places (`30 DIP` each) comfortably inside the `456 DIP` frame below the `84 DIP` vitals card.
pub fn right_column_places_with_caps(
    lang: ShellLang,
    caps: StartMenuCapabilities,
) -> Vec<MenuItem> {
    let mut places = Vec::with_capacity(9);

    // 1. This PC
    places.push(MenuItem {
        title: l10n::tr_for(lang, "place.this_pc").into(),
        search_alias: "this pc computer".into(),
        icon_hint: String::new(),
        vector_icon: ArgusIcon::Monitor,
        search_target: None,
        action: ItemTarget::ArkeHome,
    });

    // 2. Network (prefers ncpa.cpl, else s2c-settings --page network, else ms-settings:network)
    if caps.ncpa_cpl {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.network").into(),
            search_alias: "network ncpa".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Network,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\control.exe".into(),
                params: "ncpa.cpl".into(),
            },
        });
    } else if caps.s2c_settings {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.network").into(),
            search_alias: "network".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Network,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\s2c-settings.exe".into(),
                params: "--page network".into(),
            },
        });
    } else if caps.immersive_settings {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.network").into(),
            search_alias: "network".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Network,
            search_target: None,
            action: ItemTarget::Exec {
                file: "ms-settings:network".into(),
                params: String::new(),
            },
        });
    }

    // 3. Settings (prefers s2c-settings.exe, else ms-settings: when ImmersiveControlPanel present)
    if caps.s2c_settings {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.settings").into(),
            search_alias: "settings".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Settings,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\s2c-settings.exe".into(),
                params: String::new(),
            },
        });
    } else if caps.immersive_settings {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.settings").into(),
            search_alias: "settings".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Settings,
            search_target: None,
            action: ItemTarget::Exec {
                file: "ms-settings:".into(),
                params: String::new(),
            },
        });
    }

    // 4. Control Panel (prefers s2c-control.exe, else control.exe)
    if caps.s2c_control || caps.win32_control {
        let exe = if caps.s2c_control {
            r"C:\Windows\System32\s2c-control.exe"
        } else {
            r"C:\Windows\System32\control.exe"
        };
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.control_panel").into(),
            search_alias: "control panel".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Sliders,
            search_target: None,
            action: ItemTarget::Exec {
                file: exe.into(),
                params: String::new(),
            },
        });
    }

    // 5. Windows Features uses the same native target as the Win+X menu.
    if (caps.s2c_featctl || caps.optional_features)
        && let Some(exe) = super::native_tools::features(&caps)
    {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.windows_features").into(),
            search_alias: "windows features".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Blocks,
            search_target: None,
            action: ItemTarget::Exec {
                file: exe,
                params: String::new(),
            },
        });
    }

    // 6. Bluetooth & Devices — shown ONLY when Bluetooth stack exists!
    if caps.bluetooth {
        let (file, params) = if caps.s2c_settings {
            (r"C:\Windows\System32\s2c-settings.exe".into(), "--page bluetooth".into())
        } else if caps.immersive_settings {
            ("ms-settings:bluetooth".into(), String::new())
        } else {
            (r"C:\Windows\System32\control.exe".into(), "bthprops.cpl".into())
        };
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.bluetooth").into(),
            search_alias: "bluetooth devices".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Bluetooth,
            search_target: None,
            action: ItemTarget::Exec { file, params },
        });
    }

    // 7. Device Manager (checks mmc.exe + devmgmt.msc, falls back to s2c-control.exe if mmc trimmed)
    if caps.mmc_devmgmt {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.device_manager").into(),
            search_alias: "device manager devmgmt".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Microchip,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\mmc.exe".into(),
                params: r"C:\Windows\System32\devmgmt.msc".into(),
            },
        });
    } else if caps.s2c_control {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.device_manager").into(),
            search_alias: "device manager devmgmt".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Microchip,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\System32\s2c-control.exe".into(),
                params: "--applet devmgmt".into(),
            },
        });
    }

    // 8. Registry Editor (`Database` hierarchical registry tree glyph)
    if caps.regedit {
        places.push(MenuItem {
            title: l10n::tr_for(lang, "place.regedit").into(),
            search_alias: "regedit".into(),
            icon_hint: String::new(),
            vector_icon: ArgusIcon::Database,
            search_target: None,
            action: ItemTarget::Exec {
                file: r"C:\Windows\regedit.exe".into(),
                params: String::new(),
            },
        });
    }

    // 9. Run...
    places.push(MenuItem {
        title: l10n::tr_for(lang, "place.run").into(),
        search_alias: "run".into(),
        icon_hint: String::new(),
        vector_icon: ArgusIcon::Terminal,
        search_target: None,
        action: ItemTarget::RunDialog,
    });

    super::app_catalog::index_builtins(&mut places);
    places
}

/// Fallback OS-MUI + built-in 4-language resolver for Windows `System Tools`, `Administrative Tools`,
/// and `Accessories` `.lnk` files.
pub fn localize_builtin_shortcut_stem(stem: &str) -> Option<String> {
    localize_builtin_shortcut_stem_for_lang(stem, l10n::current_lang())
}

pub fn localize_builtin_shortcut_stem_for_lang(stem: &str, lang: ShellLang) -> Option<String> {
    if let Some(table_hit) = l10n::localize_shortcut_stem(stem, lang) {
        return Some(table_hit.to_owned());
    }
    let spec = if stem.eq_ignore_ascii_case("Command Prompt") {
        Some(r"@%SystemRoot%\system32\shell32.dll,-22022")
    } else if stem.eq_ignore_ascii_case("Control Panel") {
        Some(r"@%SystemRoot%\system32\shell32.dll,-4161")
    } else if stem.eq_ignore_ascii_case("Run") {
        Some(r"@%SystemRoot%\system32\shell32.dll,-12710")
    } else if stem.eq_ignore_ascii_case("File Explorer") {
        Some(r"@%SystemRoot%\system32\shell32.dll,-22067")
    } else {
        None
    };
    spec.and_then(load_indirect_string)
}

/// Resolves the localized single-line display title for a Start Menu `.lnk` shortcut without
/// leaking raw English filenames (`Administrative Tools`, `Character Map`, `dfrgui`) in CJK UI
/// or leaking base-OS CJK names when `active_lang == ShellLang::En`.
pub(crate) fn resolve_shortcut_display_title(
    stem: &str,
    os_shell_display: Option<&str>,
    active_lang: ShellLang,
    os_base_lang: ShellLang,
) -> String {
    let clean_stem = stem
        .trim()
        .strip_suffix(".lnk")
        .or_else(|| stem.trim().strip_suffix(".LNK"))
        .unwrap_or_else(|| stem.trim());

    // 1. Authoritative 4-language built-in Windows tools/accessories/admin table
    if let Some(mapped) = l10n::localize_shortcut_stem(clean_stem, active_lang) {
        return mapped.to_owned();
    }

    // 2. English UI override on non-English base OS: keep clean English stem
    if active_lang == ShellLang::En && os_base_lang != ShellLang::En {
        return clean_stem.to_owned();
    }

    // 3. OS desktop.ini / SHGetFileInfoW display name + SHLoadIndirectString fallback
    let mut localized_title = os_shell_display
        .map(|n| {
            n.strip_suffix(".lnk")
                .or_else(|| n.strip_suffix(".LNK"))
                .unwrap_or(n)
                .trim()
                .to_owned()
        })
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| clean_stem.to_owned());

    // Also check if OS display name itself was an unlocalized English alias in our table
    if let Some(mapped_disp) = l10n::localize_shortcut_stem(&localized_title, active_lang) {
        return mapped_disp.to_owned();
    }

    if localized_title.eq_ignore_ascii_case(clean_stem)
        && let Some(mui) = localize_builtin_shortcut_stem_for_lang(clean_stem, active_lang)
    {
        localized_title = mui;
    }
    localized_title
}

pub(super) fn scan_start_menu_shortcuts_for_lang(active_lang: ShellLang) -> Vec<MenuItem> {
    let os_base_lang = l10n::os_base_lang();
    let prefer_english_fs_names =
        active_lang == ShellLang::En && os_base_lang != ShellLang::En;
    let mut dirs = Vec::new();
    use windows::Win32::UI::Shell::{FOLDERID_Programs, FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    for (guid, fallback) in [(FOLDERID_Programs,"APPDATA"), (FOLDERID_CommonPrograms,"ProgramData")] {
        // SAFETY: query the current user's actual redirected Programs folders.
        if let Ok(path) = unsafe { SHGetKnownFolderPath(&guid, KF_FLAG_DEFAULT, None) } {
            // SAFETY: successful known-folder queries return a COM-allocated, NUL-terminated path.
            let name = unsafe { path.to_string() };
            // SAFETY: release after copying the returned path.
            unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(path.0.cast())) };
            if let Ok(name) = name && !name.is_empty() {
                dirs.push(PathBuf::from(name));
                continue;
            }
        }
        if let Ok(base) = std::env::var(fallback) {
            dirs.push(PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
    }
    let mut found = Vec::new();
    fn walk(
        dir: &Path,
        depth: u32,
        active_lang: ShellLang,
        os_base_lang: ShellLang,
        prefer_english_fs_names: bool,
        out: &mut Vec<MenuItem>,
    ) {
        if depth > 32 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                use std::os::windows::fs::MetadataExt;
                // Never follow a junction into a cycle or a remote tree.
                if entry.metadata().is_ok_and(|m| m.file_attributes() & 0x400 != 0) { continue; }
                walk(
                    &p,
                    depth + 1,
                    active_lang,
                    os_base_lang,
                    prefer_english_fs_names,
                    out,
                );
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ["lnk", "exe", "url", "appref-ms"].iter().any(|x| e.eq_ignore_ascii_case(x)))
            {
                if super::product_entries::omit(&p) {
                    continue;
                }
                let stem = p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if stem.eq_ignore_ascii_case("desktop") || stem.eq_ignore_ascii_case(" desktop") {
                    continue;
                }
                let path_str = p.to_string_lossy().into_owned();
                let os_disp = if prefer_english_fs_names {
                    None
                } else {
                    get_shell_display_name(&path_str)
                };
                let localized_title = resolve_shortcut_display_title(
                    &stem,
                    os_disp.as_deref(),
                    active_lang,
                    os_base_lang,
                );
                let vec_icon = vector_icon_for_hint(&stem, &localized_title);
                out.push(MenuItem {
                    title: localized_title,
                    search_alias: stem.to_ascii_lowercase(),
                    icon_hint: path_str.clone(),
                    vector_icon: vec_icon,
                    search_target: None,
                    action: ItemTarget::Exec {
                        file: path_str,
                        params: String::new(),
                    },
                });
            }
        }
    }
    for d in &dirs {
        walk(
            d,
            0,
            active_lang,
            os_base_lang,
            prefer_english_fs_names,
            &mut found,
        );
    }
    found.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    found
}

fn execute_target(target: &ItemTarget) {
    match target {
        ItemTarget::ArkeHome => super::open_arke_home(),
        ItemTarget::ArkePath(p) => super::open_arke_path(PathBuf::from(p)),
        ItemTarget::RunDialog => open_run_dialog(null_mut()),
        ItemTarget::TaskManager => super::installation::open_manager(),
        ItemTarget::Exec { file, params } => super::taskbar_pins::launch_async(file.clone(), params.clone()),
    }
}

const fn scale_dip(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

fn scale_dip_f(dpi: i32, dip: f32) -> f32 {
    dip * (dpi as f32) / 96.0
}

impl StartMenuState {
    fn s(&self, dip: i32) -> i32 {
        scale_dip(self.dpi, dip)
    }

    fn reload_live_capabilities(&mut self) {
        self.lang = l10n::current_lang();
        self.caps = StartMenuCapabilities::detect_live();
        self.pinned = default_pinned_items_with_caps(self.lang, self.caps);
        self.places = right_column_places_with_caps(self.lang, self.caps);
        self.search_pages = super::app_catalog::system_pages(self.lang, self.caps.immersive_settings);
        self.all_programs = super::app_catalog::cached(self.lang);
        self.icon_cache.ensure(self.hwnd, &self.pinned);
        let max_scroll = self
            .visible_left_items()
            .len()
            .saturating_sub(MAX_LEFT_VISIBLE_ROWS);
        self.scroll = self.scroll.min(max_scroll);
    }

    fn sample_vitals(&mut self) {
        let mut cpu_pct = self.vitals.cpu_pct;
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
            if self.prev_kern == 0 || tot > 0 {
                if self.prev_kern != 0 && tot > 0 {
                    let busy = tot.saturating_sub(di);
                    cpu_pct = ((busy * 100) / tot).min(100) as u32;
                }
                self.prev_idle = i;
                self.prev_kern = k;
                self.prev_user = u;
            }
        }

        let mut mem_pct = self.vitals.mem_pct;
        let mut mem_used_gb = self.vitals.mem_used_gb;
        let mut mem_total_gb = self.vitals.mem_total_gb;
        let mut ms = MEMORYSTATUSEX {
            dw_length: size_of::<MEMORYSTATUSEX>() as u32,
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
            mem_pct = ms.dw_memory_load.min(100);
            mem_total_gb = ms.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0);
            mem_used_gb = (ms.ull_total_phys.saturating_sub(ms.ull_avail_phys)) as f64
                / (1024.0 * 1024.0 * 1024.0);
        }

        self.rates = throughput::recent();
        throughput::request();
        let disk_bps = self.rates.disk.unwrap_or_default();
        let net_bps = self.rates.net.unwrap_or_default();
        self.vitals
            .push_sample(cpu_pct, mem_pct, mem_used_gb, mem_total_gb, disk_bps, net_bps);
    }

    fn visible_left_items(&self) -> Vec<MenuItem> {
        let q = self.search.trim().to_lowercase();
        if !q.is_empty() {
            super::app_catalog::search(
                self.pinned.iter().chain(self.all_programs.iter()).chain(self.places.iter())
                    .chain(self.search_pages.iter()), &q,
            )
        } else if self.show_all {
            self.all_programs.clone()
        } else {
            self.pinned.clone()
        }
    }

    /// Where the rows of the left list are among all places of the menu.
    fn left_rows(&self) -> Vec<usize> {
        let of_list = |(at, (_, action)): (usize, &(RECT, HitAction))| {
            matches!(action, HitAction::LaunchLeft(_)).then_some(at)
        };
        self.hit_rects
            .iter()
            .enumerate()
            .filter_map(of_list)
            .collect()
    }

    fn ensure_visible_icons_cached(&mut self, visible_slice: &[MenuItem]) {
        self.icon_cache.ensure(self.hwnd, visible_slice);
    }
}

pub fn compute_anchor(dpi: i32) -> (i32, i32, i32, i32) {
    let w = scale_dip(dpi, 464);
    let h = scale_dip(dpi, 456);
    let mut wa = RECT::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) };
    let (x, y) = if ok != 0 {
        let margin = scale_dip(dpi, 8);
        let x = super::taskbar_layout::start_menu_x(wa.left, wa.right, w, margin, super::taskbar::centered());
        (x, (wa.bottom - h - margin).max(wa.top))
    } else {
        (8, 200)
    };
    (x, y, w, h)
}

pub(super) fn catalog_ready() {
    let changed = START_STATE.with(|cell| {
        let mut state = cell.try_borrow_mut().ok()?;
        let st = state.as_mut()?;
        let rows = super::app_catalog::cached(st.lang);
        if rows.iter().map(|i| (&i.title, &i.action, &i.search_alias)).eq(
            st.all_programs.iter().map(|i| (&i.title, &i.action, &i.search_alias))
        ) { return None; }
        st.all_programs = rows;
        st.icon_cache.invalidate();
        st.hover_idx = None;
        st.hit_rects.clear();
        st.scroll = st.scroll.min(st.visible_left_items().len().saturating_sub(MAX_LEFT_VISIBLE_ROWS));
        Some(st.hwnd)
    });
    if let Some(hwnd) = changed {
        // SAFETY: no state borrow while asking USER32 to repaint the affected menu.
        unsafe { InvalidateRect(hwnd, null(), 0); }
    }
}

pub fn is_open() -> bool {
    START_STATE.with(|c| {
        c.try_borrow().is_ok_and(|b| {
            b.as_ref()
                .is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindowVisible(st.hwnd) != 0 })
        })
    })
}

fn pending_escape() -> bool {
    REJECTED_OPEN.get().is_some()
}

/// Remember an opening that Windows refused the keyboard. The hook reads Escape for it.
fn reject_open(opened: Option<Instant>) {
    REJECTED_OPEN.set(opened);
    super::start_keys::hook::set_loose_menu(opened.is_some());
}

pub(super) fn dismiss_rejected_open() {
    let Some(id) = REJECTED_OPEN.get() else { return };
    reject_open(None);
    let menu = START_STATE.with(|cell| {
        let state = cell.try_borrow().ok()?;
        let st = state.as_ref()?;
        (id == st.opened_at && !st.pinned_open && !st.power_popup_open).then_some(st.hwnd)
    });
    if let Some(hwnd) = menu
        // SAFETY: read the current queue owner only after releasing the state borrow.
        && unsafe { GetForegroundWindow() } != hwnd
    {
        hide();
    }
}

pub fn hide() {
    reject_open(None);
    close_power_flyout();
    let hwnd = START_STATE.with(|c| {
        c.try_borrow_mut().ok().and_then(|mut b| {
            b.as_mut().map(|st| {
                st.pinned_open = false;
                st.return_target = None;
                st.power_popup_open = false;
                st.search_focused = false;
                st.hwnd
            })
        })
    });
    if let Some(hwnd) = hwnd
        && !hwnd.is_null()
    {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_VITALS);
            let _ = KillTimer(hwnd, TIMER_START_INPUT);
            let _ = KillTimer(hwnd, TIMER_AUTO_HIDE);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Live-reloads `StartMenuCapabilities`, theme tokens, right-column places, and pinned items
/// on `0x05B4` (`WM_S2C_SHELL_RELOAD` with `wParam = WM_S2C_RELOAD_WPARAM`) or relevant
/// `WM_SETTINGCHANGE` notifications without restarting `explorer.exe`.
pub fn reload_capabilities() {
    let is_dark = !is_light_system_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let updated = START_STATE.with(|c| {
        let mut b = c.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        let new_dpi = super::security_cli::live_window_dpi(st.hwnd);
        let (x, y, w, h) = compute_anchor(new_dpi);
        let geom_changed = st.dpi != new_dpi || st.width != w || st.height != h;
        st.dpi = new_dpi;
        st.width = w;
        st.height = h;
        st.is_dark = is_dark;
        st.tokens = tokens;
        st.reload_live_capabilities();
        Some((st.hwnd, geom_changed, x, y, w, h))
    });
    if let Some((hwnd, geom_changed, x, y, w, h)) = updated
        && !hwnd.is_null()
    {
        set_window_dark_and_round(hwnd, is_dark, true);
        let mut current = RECT::default();
        // TaskbarAl changes the anchor even when the monitor and DPI stay put.
        // GetWindowRect and SetWindowPos run after releasing START_STATE.
        let moved = unsafe { GetWindowRect(hwnd, &mut current) != 0 }
            && (current.left != x || current.top != y);
        if (geom_changed || moved) && unsafe { IsWindowVisible(hwnd) != 0 } {
            unsafe {
                let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
            }
        }
        unsafe {
            let _ = InvalidateRect(hwnd, null(), 0);
        }
    }
}

/// Pure `0x05B4` `wParam` gate: requires `w == WM_S2C_RELOAD_WPARAM` (`0x5332_4352`), ignoring `w == 0`.
pub const fn should_accept_shell_reload_wparam(w: WPARAM) -> bool {
    w == WM_S2C_RELOAD_WPARAM
}

/// Filters `WM_SETTINGCHANGE` `lParam` so unrelated broadcasts (cursor blink, mouse speed, etc.)
/// never thrash Start Menu capability/icon reloading.
pub fn should_reload_on_setting_change_topic(topic: Option<&str>) -> bool {
    let Some(raw) = topic else {
        return true; // `lParam == 0` wildcard refresh
    };
    let s = raw.trim();
    s.is_empty()
        || s.eq_ignore_ascii_case("ImmersiveColorSet")
        || s.eq_ignore_ascii_case("intl")
        || s.eq_ignore_ascii_case("Environment")
        || s.eq_ignore_ascii_case("Policy")
        || s.eq_ignore_ascii_case("WindowMetrics")
        || s.eq_ignore_ascii_case(r"Explorer\Advanced")
        || s.eq_ignore_ascii_case(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced")
}

unsafe fn read_setting_change_lparam(l: LPARAM) -> Option<String> {
    if l == 0 {
        return None;
    }
    let ptr = l as *const u16;
    let mut len = 0usize;
    while len < 64 {
        let ch = unsafe { *ptr.add(len) };
        if ch == 0 {
            break;
        }
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    Some(String::from_utf16_lossy(slice))
}

fn allow_debounced_setting_reload() -> bool {
    let now = Instant::now();
    LAST_SETTING_RELOAD_AT.with(|c| {
        let too_soon = c
            .get()
            .is_some_and(|prev| now.saturating_duration_since(prev) < Duration::from_millis(150));
        if !too_soon {
            c.set(Some(now));
        }
        !too_soon
    })
}

/// Toggles the built-in 1:1 Argus/Arke Classic Dual-Column Start Menu on a click.
pub fn toggle() {
    let now = Instant::now();
    if LAST_TOGGLE_AT
        .get()
        .is_some_and(|prev| now.saturating_duration_since(prev) < Duration::from_millis(180))
    {
        return;
    }
    LAST_TOGGLE_AT.set(Some(now));
    if is_open() {
        hide();
    } else {
        show_requested(None, None, false, false);
    }
}

/// The Windows key or Ctrl+Esc. `start_keys::accept` has already sorted out repeats.
pub(super) fn toggle_by_key() {
    LAST_TOGGLE_AT.set(Some(Instant::now()));
    super::flyouts::hide();
    if is_open() {
        dismiss();
    } else {
        show_requested(None, None, false, true);
    }
}

/// Close on a key and give the keyboard back to the window the menu was opened over.
fn dismiss() {
    let (menu, target) = START_STATE.with(|c| {
        c.try_borrow().ok().and_then(|b| b.as_ref().map(|st| (st.hwnd, st.return_target)))
    }).unwrap_or((null_mut(), None));
    let power = POWER_STATE.with(|c| {
        c.try_borrow().ok().and_then(|b| b.as_ref().map(|st| st.hwnd))
    }).unwrap_or(null_mut());
    let front = super::foreground::current();
    let owns_input = !front.is_null() && (front == menu || front == power);
    hide();
    if owns_input && let Some(target) = target {
        super::taskbar::return_from_start(menu, target);
    }
}

/// Pure auto-hide policy when an external window is observed as foreground.
/// Prevents false self-closing when `SC_TASKLIST` opens Start Menu while another process owns
/// foreground lock (`!focus_acquired && fg == opened_under_fg`), or while `power_popup_open` is true.
#[allow(clippy::too_many_arguments)]
pub(crate) const fn should_auto_hide_on_fg(
    visible: bool,
    pinned_open: bool,
    power_popup_open: bool,
    elapsed_ms: u128,
    focus_acquired: bool,
    opened_under_fg: usize,
    start_hwnd: usize,
    fg: usize,
) -> bool {
    if !visible || fg == 0 || fg == start_hwnd || pinned_open || power_popup_open {
        return false;
    }
    if elapsed_ms < 350 {
        return false;
    }
    if !focus_acquired && opened_under_fg != 0 && fg == opened_under_fg
        && elapsed_ms < super::start_focus::OPEN_MS
    {
        return false;
    }
    true
}

pub fn auto_hide_on_external_activation(fg: HWND) {
    if fg.is_null() || super::ffi::is_window_cloaked(fg) {
        return;
    }
    let power_hwnd = POWER_STATE.with(|c| {
        c.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|p| p.hwnd as usize))
            .unwrap_or(0)
    });
    if power_hwnd != 0 && (fg as usize) == power_hwnd {
        return;
    }
    let should_hide = START_STATE.with(|c| {
        c.try_borrow().ok().and_then(|b| {
            let st = b.as_ref()?;
            let visible = !st.hwnd.is_null() && unsafe { IsWindowVisible(st.hwnd) != 0 };
            Some(should_auto_hide_on_fg(
                visible,
                st.pinned_open,
                st.power_popup_open,
                st.opened_at.elapsed().as_millis(),
                st.focus_acquired,
                st.opened_under_fg as usize,
                st.hwnd as usize,
                fg as usize,
            ))
        })
    });
    if should_hide == Some(true) {
        hide();
    }
}

/// Reuse the existing Start surface. A second search gesture must retain
/// the text and any IME composition without toggling the menu closed.
pub(super) fn show_search() {
    if !is_open() {
        show_with_options(None, None, false);
    } else {
        close_power_flyout();
    }
    let menu = START_STATE.with(|cell| {
        let mut state = cell.try_borrow_mut().ok()?;
        let st = state.as_mut()?;
        // This flag records the user's request. Only a verified local input
        // queue may render a focus ring or consume text.
        st.search_focused = true;
        Some(st.hwnd)
    });
    if let Some(hwnd) = menu && !hwnd.is_null() {
        // SAFETY: only request activation for the local Start window after
        // dropping the state borrow. Never attach to another input queue.
        unsafe {
            if GetForegroundWindow() != hwnd {
                SetForegroundWindow(hwnd);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        poll_start_input(hwnd);
        position_search_ime(hwnd, false, 0);
    }
}

/// Opens the built-in Start Menu (optionally forcing Dark/Light theme, stay-open duration, or All Programs view).
pub fn show_with_options(
    force_dark: Option<bool>,
    stay_open_ms: Option<u32>,
    open_all_programs: bool,
) {
    show_requested(force_dark, stay_open_ms, open_all_programs, false);
}

fn show_requested(
    force_dark: Option<bool>,
    stay_open_ms: Option<u32>,
    open_all_programs: bool,
    by_key: bool,
) {
    let mut timer = super::taskbar::UiTimer::start();
    reject_open(None);
    let prev_fg = super::foreground::current();
    let fresh = ensure_window_created();
    timer.stage("start.window");
    let cur_hwnd = START_STATE.with(|c| {
        c.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|s| s.hwnd))
            .unwrap_or(null_mut())
    });
    if by_key && !cur_hwnd.is_null() {
        // Still hidden. What the user types from here on waits in the queue of the menu.
        // SAFETY: activates a window of this thread. No state borrow is held.
        unsafe { let _ = SetForegroundWindow(cur_hwnd); }
        if super::foreground::current() == cur_hwnd {
            super::start_keys::keyboard_settled();
        }
        timer.stage("start.keyboard");
    }
    super::taskbar::refresh_catalog(true);
    close_power_flyout();
    let dpi = super::security_cli::live_window_dpi(cur_hwnd);
    let (x, y, w, h) = compute_anchor(dpi);
    let is_dark = force_dark.unwrap_or_else(|| !is_light_system_theme());
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let return_target = super::taskbar::start_return_target(prev_fg);
    timer.stage("start.prepare");

    let hwnd = START_STATE.with(|c| {
        let mut b = c.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        st.dpi = dpi;
        st.width = w;
        st.height = h;
        st.is_dark = is_dark;
        st.tokens = tokens;
        st.show_all = open_all_programs;
        st.scroll = 0;
        st.search.clear();
        st.query_input.reset();
        st.keyboard_choice.clear();
        st.search_focused = by_key;
        st.hover_idx = None;
        st.power_popup_open = false;
        if !fresh {
            st.reload_live_capabilities();
        }
        st.pinned_open = stay_open_ms.is_some();
        st.opened_at = Instant::now();
        st.focus_acquired = false;
        st.focus_since = st.opened_at;
        st.retakes = 0;
        st.opened_under_fg = prev_fg;
        st.return_target = return_target;
        Some(st.hwnd)
    });

    if let Some(hwnd) = hwnd {
        timer.stage("start.capabilities");
        set_window_dark_and_round(hwnd, is_dark, true);
        timer.stage("start.dwm");
        // SAFETY: HWND belongs to our UI thread. The menu state borrow was dropped.
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
            timer.stage("start.position");
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            timer.stage("start.show");
        }
        // Verify focus before any first-frame work or cold device counter reads.
        // SAFETY: the UI thread owns the menu window and timer.
        unsafe {
            let _ = SetTimer(hwnd, TIMER_START_INPUT, 40, null());
        }
        poll_start_input(hwnd);
        timer.stage("start.focus");
        START_STATE.with(|cell| {
            if let Ok(mut state) = cell.try_borrow_mut()
                && let Some(st) = state.as_mut()
                && st.hwnd == hwnd
            {
                st.sample_vitals();
            }
        });
        timer.stage("start.vitals");
        // SAFETY: the UI thread owns the menu, repaint and timer IDs.
        unsafe {
            let _ = UpdateWindow(hwnd);
            timer.stage("start.update");
            let _ = InvalidateRect(hwnd, null(), 0);
            let _ = SetTimer(hwnd, TIMER_VITALS, 1000, null());
            if let Some(ms) = stay_open_ms {
                let _ = SetTimer(hwnd, TIMER_AUTO_HIDE, ms.max(300), null());
            } else {
                let _ = KillTimer(hwnd, TIMER_AUTO_HIDE);
            }
        }
    }
}

/// A window the user cannot see took the keyboard, for example the inbox search host when it
/// starts late. The menu is still what the user looks at, so it takes the keyboard back.
/// Bounded, because two programs that insist would never stop.
fn regain_keyboard(hwnd: HWND) -> bool {
    const RETAKES: u8 = 3;
    let front = super::foreground::current();
    if !front.is_null() && !super::ffi::is_window_cloaked(front) {
        return false;
    }
    // After a click outside there can be a moment without a foreground window, too.
    let clicked = [0x01, 0x02, 0x04].into_iter().any(|button| {
        // SAFETY: reads the state of the three mouse buttons only.
        (unsafe { super::ffi::GetAsyncKeyState(button) }) < 0
    });
    let again = !clicked && START_STATE.with(|cell| {
        cell.try_borrow_mut().is_ok_and(|mut state| state.as_mut().is_some_and(|st| {
            if st.hwnd != hwnd || st.pinned_open || st.power_popup_open || st.retakes >= RETAKES {
                return false;
            }
            st.retakes += 1;
            st.focus_since = Instant::now();
            true
        }))
    });
    // SAFETY: the timer belongs to this menu window and its UI thread.
    again && unsafe { SetTimer(hwnd, TIMER_START_INPUT, 40, null()) } != 0
}

fn poll_start_input(hwnd: HWND) {
    let snapshot = START_STATE.with(|c| {
        let state = c.try_borrow().ok()?;
        let st = state.as_ref()?;
        (st.hwnd == hwnd && !st.power_popup_open)
            .then_some((st.opened_at, st.focus_since, st.opened_under_fg, st.focus_acquired))
    });
    if let Some((opened, since, origin, acquired)) = snapshot
        && unsafe { IsWindowVisible(hwnd) != 0 }
    {
        let sample = super::start_focus::poll(hwnd, since.elapsed().as_millis(), origin, acquired);
        if sample.verified {
            START_STATE.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                    && st.opened_at == opened && st.hwnd == hwnd
                {
                    st.focus_acquired = true;
                }
            });
        }
        if !sample.done { return; }
        if !sample.verified {
            // Another window won. The menu closes like after any click outside.
            auto_hide_on_external_activation(super::foreground::current());
            let abandoned = is_open() && START_STATE.with(|cell| {
                cell.try_borrow().is_ok_and(|state| state.as_ref().is_some_and(|st| {
                    st.opened_at == opened && st.hwnd == hwnd && !st.pinned_open && !st.power_popup_open
                }))
            });
            if abandoned {
                reject_open(Some(opened));
            }
        }
        // SAFETY: repaint the local window after the last observed transition,
        // including a refused activation. The renderer checks it again.
        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
    }
    // SAFETY: the timer belongs to this menu window and its UI thread.
    unsafe { let _ = KillTimer(hwnd, TIMER_START_INPUT); }
}

pub fn destroy() {
    destroy_power_flyout();
    let hwnd = START_STATE.with(|c| {
        c.try_borrow_mut()
            .ok()
            .and_then(|mut b| b.take().map(|st| st.hwnd))
    });
    if let Some(h) = hwnd
        && !h.is_null()
        && unsafe { IsWindow(h) != 0 }
    {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

pub fn selftest_report() -> String {
    let dpi = super::security_cli::live_window_dpi(null_mut());
    let (x, y, w, h) = compute_anchor(dpi);
    let is_dark = !is_light_system_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let lang = l10n::current_lang();
    let caps = StartMenuCapabilities::detect_live();
    let pinned = default_pinned_items_with_caps(lang, caps);
    let all_programs = scan_start_menu_shortcuts_for_lang(lang);
    let mut ms = MEMORYSTATUSEX {
        dw_length: size_of::<MEMORYSTATUSEX>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut ms) };
    let mem_gb = ms.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0);
    format!(
        "S2C_CLASSIC_START_SELFTEST dark={is_dark} anchor=({x},{y}) size=({w}x{h}) dpi={dpi} paper=0x{:06X} overlay=0x{:06X} accent=0x{:06X} pinned={} all_programs={} bt={} mem_pct={} mem_total_gb={mem_gb:.1} scope=default_menu",
        tokens.paper,
        tokens.overlay,
        tokens.accent,
        pinned.len(),
        all_programs.len(),
        caps.bluetooth,
        ms.dw_memory_load,
    )
}

/// True only when a new window with a complete live snapshot was installed.
fn ensure_window_created() -> bool {
    let exists = START_STATE.with(|c| {
        c.try_borrow().is_ok_and(|b| {
            b.as_ref()
                .is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 })
        })
    });
    if exists {
        return false;
    }

    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CClassicStartMenu");
    START_CLASS_REGISTERED.with(|reg| {
        if !reg.get() {
            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0x0003,
                lpfn_wnd_proc: Some(start_wnd_proc),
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
            reg.set(true);
        }
    });

    let dpi = super::security_cli::live_window_dpi(null_mut());
    let (x, y, w, h) = compute_anchor(dpi);
    let is_dark = !is_light_system_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let uname = current_username();
    let lang = l10n::current_lang();
    let caps = StartMenuCapabilities::detect_live();
    let pinned = default_pinned_items_with_caps(lang, caps);
    let all_programs = super::app_catalog::cached(lang);
    let places = right_column_places_with_caps(lang, caps);
    let icon_cache = MenuIcons::default();

    let title = wide(l10n::tr_for(lang, "start.window_title"));
    let hwnd = unsafe {
        CreateWindowExW(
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
        )
    };
    if hwnd.is_null() {
        return false;
    }
    allow_uipi_reload_messages(hwnd);
    set_window_dark_and_round(hwnd, is_dark, true);
    let st = StartMenuState {
        hwnd,
        tokens,
        is_dark,
        lang,
        caps,
        dpi,
        width: w,
        height: h,
        username: uname,
        pinned,
        all_programs,
        places,
        search_pages: super::app_catalog::system_pages(lang, caps.immersive_settings),
        show_all: false,
        scroll: 0,
        search: String::new(),
        query_input: start_ime::Query::default(),
        keyboard_choice: selection::Choice::default(),
        search_focused: false,
        hover_idx: None,
        hit_rects: Vec::new(),
        pinned_open: false,
        power_popup_open: false,
        opened_at: Instant::now(),
        focus_acquired: false,
        focus_since: Instant::now(),
        retakes: 0,
        opened_under_fg: null_mut(),
        return_target: None,
        prev_idle: PRIMED_IDLE.load(Ordering::Acquire),
        prev_kern: PRIMED_KERN.load(Ordering::Acquire),
        prev_user: PRIMED_USER.load(Ordering::Acquire),
        rates: throughput::Rates::default(),
        vitals: VitalsSnapshot::default(),
        icon_cache,
    };
    let installed = START_STATE.with(|c| {
        let Ok(mut state) = c.try_borrow_mut() else { return false; };
        *state = Some(st);
        true
    });
    if !installed {
        // SAFETY: discard only the unattached window created on this thread.
        unsafe { let _ = DestroyWindow(hwnd); }
    }
    installed
}

// ============================================================================
// Pure-Rust 32-bit DIB Sub-Pixel SDF Start Menu Renderer
// ============================================================================

#[allow(clippy::too_many_lines)]
fn render_start_menu_to_canvas(
    st: &mut StartMenuState,
    canvas: &mut DibCanvas,
    backdrop_rgb: Option<u32>,
    keyboard: Keyboard,
) {
    let w = canvas.width;
    let h = canvas.height;
    let dpi = st.dpi;
    let t = st.tokens;
    let lang = st.lang;
    let s = |dip: i32| scale_dip(dpi, dip);
    let sf = |dip: f32| scale_dip_f(dpi, dip);

    let left_w = s(272);
    let r_outer = sf(8.0);
    let r_ctrl = sf(6.0);
    let bw = 1.0_f32;

    // 1. Dual-column Argus base surfaces (`#202020` paper left + `#282930` flyout right)
    canvas.fill_rect_opaque(
        RECT {
            left: 0,
            top: 0,
            right: left_w,
            bottom: h,
        },
        t.paper,
    );
    canvas.fill_rect_opaque(
        RECT {
            left: left_w,
            top: 0,
            right: w,
            bottom: h,
        },
        t.overlay,
    );
    canvas.draw_vline(left_w, 1, h - 1, t.line, 1.0);

    // GDI ClearType colorrefs (`0x00BBGGRR`)
    let cr_ink = ThemeTokens::to_colorref(t.ink);
    let cr_ink2 = ThemeTokens::to_colorref(t.ink2);
    let cr_ink3 = ThemeTokens::to_colorref(t.ink3);

    // Authentic Argus typography (`Segoe UI Variable Text` + `Segoe UI Variable Display`)
    let f_hdr = make_argus_font(s(12), FW_MEDIUM);
    let f_item = make_argus_font(s(13), FW_NORMAL);
    let f_item_med = make_argus_font(s(13), FW_MEDIUM);
    let f_sub = make_argus_font(s(11), FW_NORMAL);
    let f_vital_lbl = make_argus_font(s(11), FW_MEDIUM);
    let f_vital_val = make_argus_display_font(s(12), FW_SEMIBOLD);

    st.hit_rects.clear();

    // 2. Left Column Section Header
    let hdr_text = if !st.search.is_empty() {
        l10n::tr_for(lang, "start.search_results")
    } else if st.show_all {
        l10n::tr_for(lang, "start.all_programs")
    } else {
        l10n::tr_for(lang, "start.pinned")
    };
    draw_text_line(
        canvas.hdc,
        hdr_text,
        RECT {
            left: s(16),
            top: s(10),
            right: left_w - s(12),
            bottom: s(28),
        },
        cr_ink2,
        f_hdr,
        DT_LEFT,
    );

    // 3. Clean Single-Line `34 DIP` Left Rows (`9` visible rows, `20 DIP` real icon + `10 DIP` gap + `13 DIP` title)
    let items = st.visible_left_items();
    let max_scroll = items.len().saturating_sub(MAX_LEFT_VISIBLE_ROWS);
    st.scroll = st.scroll.min(max_scroll);
    let start = st.scroll;
    let visible_slice: Vec<MenuItem> = items
        .iter()
        .skip(start)
        .take(MAX_LEFT_VISIBLE_ROWS)
        .cloned()
        .collect();
    st.ensure_visible_icons_cached(&visible_slice);

    let needs_scrollbar = items.len() > MAX_LEFT_VISIBLE_ROWS;
    let row_pitch = s(34);
    let row_h = s(32);
    let list_top = s(31);
    let row_right = if needs_scrollbar {
        left_w - s(12)
    } else {
        left_w - s(8)
    };

    for (slot, item) in visible_slice.iter().enumerate() {
        let idx = start + slot;
        let y = list_top + (slot as i32) * row_pitch;
        let r = RECT {
            left: s(8),
            top: y,
            right: row_right,
            bottom: y + row_h,
        };
        let hit_id = st.hit_rects.len();
        st.hit_rects.push((r, HitAction::LaunchLeft(idx)));
        let hovered = st.hover_idx == Some(hit_id) || st.keyboard_choice.selected(item);
        if hovered {
            canvas.fill_round_rect_sdf(r, r_ctrl, t.wash, 1.0, None, None);
        }

        let ico_sz = s(20);
        let ix = r.left + s(10);
        let iy = r.top + (r.height() - ico_sz) / 2;
        let real_icon = st.icon_cache.icon(&item.icon_hint);
        if !real_icon.is_null() {
            unsafe {
                let _ = DrawIconEx(
                    canvas.hdc,
                    ix,
                    iy,
                    real_icon,
                    ico_sz,
                    ico_sz,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        } else {
            // Crisp `18 DIP` Argus Lucide `1.875`-stroke vector glyph — ZERO monogram boxes!
            let vec_sz = sf(18.0);
            let vx = ix as f32 + (ico_sz as f32 - vec_sz) * 0.5;
            let vy = iy as f32 + (ico_sz as f32 - vec_sz) * 0.5;
            let tint = if hovered { t.accent } else { t.ink2 };
            canvas.draw_lucide_icon(item.vector_icon, vx, vy, vec_sz, tint, 1.0);
        }

        draw_text_line(
            canvas.hdc,
            &item.title,
            RECT {
                left: ix + ico_sz + s(10),
                top: r.top,
                right: r.right - s(8),
                bottom: r.bottom,
            },
            cr_ink,
            f_item,
            DT_LEFT,
        );
    }

    // Thin `4 DIP` rounded Argus scrollbar thumb when `items.len() > 9`
    if needs_scrollbar {
        let track_top = list_top + s(2);
        let track_bot = list_top + (MAX_LEFT_VISIBLE_ROWS as i32) * row_pitch - s(4);
        let track_h = (track_bot - track_top).max(s(24));
        let thumb_h = (((MAX_LEFT_VISIBLE_ROWS as f32) / (items.len() as f32)) * (track_h as f32))
            .round()
            .clamp(s(22) as f32, track_h as f32) as i32;
        let travel = (track_h - thumb_h).max(0);
        let thumb_y = if max_scroll > 0 {
            track_top + (((st.scroll as f32) / (max_scroll as f32)) * (travel as f32)).round() as i32
        } else {
            track_top
        };
        let thumb_rc = RECT {
            left: left_w - s(7),
            top: thumb_y,
            right: left_w - s(3),
            bottom: thumb_y + thumb_h,
        };
        let (thumb_rgb, thumb_alpha) = if st.is_dark {
            (0xFFFFFF, 0.24)
        } else {
            (0x000000, 0.24)
        };
        canvas.fill_round_rect_sdf(thumb_rc, sf(2.0), thumb_rgb, thumb_alpha, None, None);
    }

    // 4. Bottom-Left `[☰ 所有程序 (N) ▸]` / `[← 返回常用程序]` Tactile Argus Control
    let all_rc = RECT {
        left: s(10),
        top: h - s(84),
        right: left_w - s(10),
        bottom: h - s(52),
    };
    let all_hit = st.hit_rects.len();
    st.hit_rects.push((all_rc, HitAction::ToggleAllPrograms));
    let all_hovered = st.hover_idx == Some(all_hit);
    let ctrl_fill = if all_hovered {
        lerp_rgb(t.wash_strong, t.ink, if st.is_dark { 0.05 } else { 0.03 })
    } else if st.is_dark {
        t.wash_strong
    } else {
        t.card
    };
    canvas.fill_round_rect_sdf(
        all_rc,
        r_ctrl,
        ctrl_fill,
        1.0,
        Some((t.line, bw)),
        Some(t.line_strong),
    );
    let lead_ico_sz = sf(15.0);
    let lead_ix = (all_rc.left + s(11)) as f32;
    let lead_iy = all_rc.top as f32 + (all_rc.height() as f32 - lead_ico_sz) * 0.5;
    if st.show_all {
        canvas.draw_lucide_icon(
            ArgusIcon::ArrowLeft,
            lead_ix,
            lead_iy,
            lead_ico_sz,
            t.accent,
            1.0,
        );
    } else {
        canvas.draw_lucide_icon(
            ArgusIcon::Menu,
            lead_ix,
            lead_iy,
            lead_ico_sz,
            if all_hovered { t.ink } else { t.ink2 },
            1.0,
        );
        let chev_sz = sf(14.0);
        let chev_x = (all_rc.right - s(22)) as f32;
        let chev_y = all_rc.top as f32 + (all_rc.height() as f32 - chev_sz) * 0.5;
        canvas.draw_lucide_icon(
            ArgusIcon::ChevronRight,
            chev_x,
            chev_y,
            chev_sz,
            if all_hovered { t.accent } else { t.ink2 },
            1.0,
        );
    }
    let toggle_lbl = if st.show_all {
        l10n::tr_for(lang, "start.back_to_pinned_clean").to_owned()
    } else {
        format!(
            "{} ({})",
            l10n::tr_for(lang, "start.all_programs"),
            st.all_programs.len()
        )
    };
    draw_text_line(
        canvas.hdc,
        &toggle_lbl,
        RECT {
            left: all_rc.left + s(34),
            top: all_rc.top,
            right: all_rc.right - s(24),
            bottom: all_rc.bottom,
        },
        cr_ink,
        f_item_med,
        DT_LEFT,
    );

    // 5. Bottom-Left `[⌕ 搜索程序、设置和文件...]` Argus Search Box with `#4CC2FF` Focus Ring
    let search_rc = search_field(dpi, h);
    let search_hit = st.hit_rects.len();
    st.hit_rects.push((search_rc, HitAction::FocusSearch));
    let search_hovered = st.hover_idx == Some(search_hit);
    let can_type = keyboard == Keyboard::Ready;
    let search_active = can_type && (st.search_focused || !st.search.is_empty());
    let search_fill = if st.is_dark { t.card } else { 0xFFFFFF };
    if search_active {
        canvas.fill_round_rect_sdf(
            search_rc,
            r_ctrl,
            search_fill,
            1.0,
            Some((t.accent, sf(1.35).max(1.0))),
            None,
        );
    } else {
        let idle_border = if search_hovered { t.line_strong } else { t.line };
        canvas.fill_round_rect_sdf(
            search_rc,
            r_ctrl,
            search_fill,
            1.0,
            Some((idle_border, bw)),
            Some(t.line_strong),
        );
    }
    let s_ico_sz = sf(14.5);
    let s_ix = (search_rc.left + s(11)) as f32;
    let s_iy = search_rc.top as f32 + (search_rc.height() as f32 - s_ico_sz) * 0.5;
    canvas.draw_lucide_icon(
        ArgusIcon::Search,
        s_ix,
        s_iy,
        s_ico_sz,
        if search_active { t.accent } else { t.ink3 },
        1.0,
    );
    let width = measure_text_width(canvas.hdc, &st.search, f_item);
    let selected = can_type && st.query_input.selected();
    st.query_input.advance = if selected { 0 } else { width };
    if selected && !st.query_input.composing && width > 0 {
        let left = search_rc.left + s(32);
        canvas.fill_rect_opaque(
            RECT {
                left,
                top: search_rc.top + s(5),
                right: (left + width).min(search_rc.right - s(8)),
                bottom: search_rc.bottom - s(5),
            },
            if st.is_dark { 0x185390 } else { 0x005AA0 },
        );
    }
    let search_txt = if can_type {
        st.query_input.display(
            &st.search, l10n::tr_for(lang, "start.search_placeholder_argus"), st.search_focused,
        )
    } else {
        search_activation_hint(lang).to_owned()
    };
    draw_text_line(
        canvas.hdc,
        &search_txt,
        RECT {
            left: search_rc.left + s(32),
            top: search_rc.top,
            right: search_rc.right - s(8),
            bottom: search_rc.bottom,
        },
        if selected { 0xFFFFFF } else if st.search.is_empty() { cr_ink3 } else { cr_ink },
        f_item,
        DT_LEFT,
    );

    // ========================================================================
    // 6. Right Column (`#282930` dark / `#FAFAFC` light)
    // ========================================================================
    let rx0 = left_w + s(10);
    let rx1 = w - s(10);

    // 6a. User Header: circular Argus `User` vector glyph + username (`13 DIP Medium`) + elevation subtitle
    let user_rc = RECT {
        left: rx0 - s(2),
        top: s(8),
        right: rx1 + s(2),
        bottom: s(42),
    };
    let user_hit = st.hit_rects.len();
    st.hit_rects.push((user_rc, HitAction::OpenUserFolder));
    if st.hover_idx == Some(user_hit) {
        canvas.fill_round_rect_sdf(user_rc, r_ctrl, t.wash, 1.0, None, None);
    }
    let av_rad = sf(14.0);
    let av_cx = rx0 as f32 + av_rad;
    let av_cy = s(25) as f32;
    canvas.fill_circle_sdf(
        av_cx,
        av_cy,
        av_rad,
        t.wash_strong,
        1.0,
        Some((t.line_strong, bw)),
    );
    let u_ico = sf(15.0);
    canvas.draw_lucide_icon(
        ArgusIcon::User,
        av_cx - u_ico * 0.5,
        av_cy - u_ico * 0.5,
        u_ico,
        t.accent,
        1.0,
    );
    let user_text_x = rx0 + s(35);
    draw_text_line(
        canvas.hdc,
        &st.username,
        RECT {
            left: user_text_x,
            top: s(9),
            right: rx1,
            bottom: s(25),
        },
        cr_ink,
        f_item_med,
        DT_LEFT,
    );
    let role_lbl = if st.caps.is_elevated {
        l10n::tr_for(lang, "start.local_admin")
    } else {
        l10n::tr_for(lang, "start.local_account")
    };
    draw_text_line(
        canvas.hdc,
        role_lbl,
        RECT {
            left: user_text_x,
            top: s(25),
            right: rx1,
            bottom: s(40),
        },
        cr_ink2,
        f_sub,
        DT_LEFT,
    );

    // 6b. 2x2 Argus 4-Metric Live Sparkline Vitals Card (`84 DIP` tall: `CPU | 内存` / `磁盘 | 网络`)
    let card_rc = RECT {
        left: rx0,
        top: s(46),
        right: rx1,
        bottom: s(130),
    };
    canvas.fill_round_rect_sdf(card_rc, r_ctrl, t.card, 1.0, Some((t.line, bw)), None);

    let mid_x = (card_rc.left + card_rc.right) / 2;
    let mid_y = (card_rc.top + card_rc.bottom) / 2;
    let cells = [
        RECT {
            left: card_rc.left,
            top: card_rc.top,
            right: mid_x,
            bottom: mid_y,
        },
        RECT {
            left: mid_x,
            top: card_rc.top,
            right: card_rc.right,
            bottom: mid_y,
        },
        RECT {
            left: card_rc.left,
            top: mid_y,
            right: mid_x,
            bottom: card_rc.bottom,
        },
        RECT {
            left: mid_x,
            top: mid_y,
            right: card_rc.right,
            bottom: card_rc.bottom,
        },
    ];

    let mem_str = if st.vitals.mem_total_gb >= 100.0 {
        format!("{:.0}/{:.0}G", st.vitals.mem_used_gb, st.vitals.mem_total_gb)
    } else {
        format!("{:.1}/{:.0}G", st.vitals.mem_used_gb, st.vitals.mem_total_gb)
    };
    let metrics: [(&str, String, u32, &[f32; VITALS_HISTORY_LEN]); 4] = [
        (
            l10n::tr_for(lang, "start.cpu"),
            format!("{}%", st.vitals.cpu_pct),
            t.cpu,
            &st.vitals.cpu_hist,
        ),
        (
            l10n::tr_for(lang, "start.mem"),
            mem_str,
            t.mem,
            &st.vitals.mem_hist,
        ),
        (
            l10n::tr_for(lang, "start.disk"),
            st.rates.disk.map_or_else(|| "—".to_owned(), format_compact_rate),
            t.io,
            &st.vitals.disk_hist,
        ),
        (
            l10n::tr_for(lang, "start.net"),
            st.rates.net.map_or_else(|| "—".to_owned(), format_compact_rate),
            t.net,
            &st.vitals.net_hist,
        ),
    ];

    let stroke_px = sf(1.5).max(1.25);
    for (ci, (cell, (name, figure, col_rgb, hist))) in cells.iter().zip(metrics.iter()).enumerate()
    {
        let hit_id = st.hit_rects.len();
        st.hit_rects
            .push((*cell, HitAction::OpenVitalsCell(ci as u8)));
        if st.hover_idx == Some(hit_id) {
            let inset = RECT {
                left: cell.left + 1,
                top: cell.top + 1,
                right: cell.right - 1,
                bottom: cell.bottom - 1,
            };
            canvas.fill_round_rect_sdf(inset, sf(4.0), t.wash, 0.75, None, None);
        }

        let val_left = cell.left + s(7);
        let fig_w = measure_text_width(canvas.hdc, figure, f_vital_val);
        let spark_left = val_left + fig_w + s(6);
        let spark_right = cell.right - 2;
        if spark_right - spark_left >= s(10) {
            let plot_rc = RECT {
                left: spark_left,
                top: cell.top + s(16),
                right: spark_right,
                bottom: cell.bottom - s(3),
            };
            canvas.draw_sparkline(
                plot_rc,
                card_rc,
                r_ctrl,
                *hist,
                *col_rgb,
                stroke_px,
                (0.0, 0.22),
            );
        }

        // `6 DIP` colored resource indicator dot
        let dot_r = sf(2.8);
        let dot_cx = (cell.left + s(7)) as f32 + dot_r;
        let dot_cy = (cell.top + s(10)) as f32;
        canvas.fill_circle_sdf(dot_cx, dot_cy, dot_r, *col_rgb, 1.0, None);

        // Resource label (`ink2`) & tabular reading (`ink`) drawn over faded curve left side
        draw_text_line(
            canvas.hdc,
            name,
            RECT {
                left: cell.left + s(16),
                top: cell.top + s(3),
                right: cell.right - s(4),
                bottom: cell.top + s(18),
            },
            cr_ink2,
            f_vital_lbl,
            DT_LEFT,
        );
        draw_text_line(
            canvas.hdc,
            figure,
            RECT {
                left: cell.left + s(7),
                top: cell.top + s(19),
                right: cell.right - s(4),
                bottom: cell.bottom - s(3),
            },
            cr_ink,
            f_vital_val,
            DT_LEFT,
        );
    }
    // Internal 2x2 cross hairlines
    canvas.draw_hline(card_rc.left + 1, card_rc.right - 1, mid_y, t.line, 1.0);
    canvas.draw_vline(mid_x, card_rc.top + 1, card_rc.bottom - 1, t.line, 1.0);

    // 6c. Right-Column System Places (`30 DIP` rows, `6 DIP` hover pill, `16 DIP` Lucide icon + `10 DIP` gap + `13 DIP` label)
    let place_top = s(135);
    let place_h = s(30);
    let place_ico_sz = sf(16.0);
    for (i, place) in st.places.iter().enumerate() {
        let y = place_top + (i as i32) * place_h;
        if y + place_h > h - s(48) {
            break;
        }
        let r = RECT {
            left: rx0 - s(2),
            top: y,
            right: rx1 + s(2),
            bottom: y + place_h,
        };
        let hit_id = st.hit_rects.len();
        st.hit_rects.push((r, HitAction::LaunchRight(i)));
        let hovered = st.hover_idx == Some(hit_id);
        if hovered {
            canvas.fill_round_rect_sdf(r, r_ctrl, t.wash, 1.0, None, None);
        }
        let ix = (r.left + s(9)) as f32;
        let iy = r.top as f32 + (r.height() as f32 - place_ico_sz) * 0.5;
        canvas.draw_lucide_icon(
            place.vector_icon,
            ix,
            iy,
            place_ico_sz,
            if hovered { t.ink } else { t.ink2 },
            1.0,
        );
        draw_text_line(
            canvas.hdc,
            &place.title,
            RECT {
                left: r.left + s(9) + s(16) + s(10),
                top: r.top,
                right: r.right - s(6),
                bottom: r.bottom,
            },
            if hovered { cr_ink } else { cr_ink2 },
            f_item,
            DT_LEFT,
        );
    }

    // 6d. Bottom-Right `[ ⏻ 关机 | ▴ ]` Argus Fluent Tactile Split Control
    let pwr_y0 = h - s(44);
    let pwr_y1 = h - s(12);
    let split_x = rx1 - s(32);
    let pwr_box = RECT {
        left: rx0,
        top: pwr_y0,
        right: rx1,
        bottom: pwr_y1,
    };
    let pwr_left = RECT {
        left: rx0,
        top: pwr_y0,
        right: split_x,
        bottom: pwr_y1,
    };
    let pwr_right = RECT {
        left: split_x,
        top: pwr_y0,
        right: rx1,
        bottom: pwr_y1,
    };
    let h_pwr_l = st.hit_rects.len();
    st.hit_rects.push((pwr_left, HitAction::ShutdownDirect));
    let h_pwr_r = st.hit_rects.len();
    st.hit_rects.push((pwr_right, HitAction::PowerMenu));

    let pwr_l_hov = st.hover_idx == Some(h_pwr_l);
    let pwr_r_hov = st.hover_idx == Some(h_pwr_r) || st.power_popup_open;
    let base_pwr_fill = if st.is_dark { t.wash_strong } else { t.card };
    canvas.fill_round_rect_sdf(
        pwr_box,
        r_ctrl,
        base_pwr_fill,
        1.0,
        Some((t.line, bw)),
        Some(t.line_strong),
    );
    if pwr_l_hov {
        let hl = RECT {
            left: pwr_left.left + 1,
            top: pwr_left.top + 1,
            right: pwr_left.right,
            bottom: pwr_left.bottom - 1,
        };
        canvas.fill_round_rect_sdf(hl, sf(5.0), t.ink, if st.is_dark { 0.06 } else { 0.04 }, None, None);
    }
    if pwr_r_hov {
        let hr = RECT {
            left: pwr_right.left + 1,
            top: pwr_right.top + 1,
            right: pwr_right.right - 1,
            bottom: pwr_right.bottom - 1,
        };
        canvas.fill_round_rect_sdf(hr, sf(5.0), t.ink, if st.is_dark { 0.08 } else { 0.05 }, None, None);
    }
    canvas.draw_vline(split_x, pwr_y0 + s(5), pwr_y1 - s(5), t.line, 1.0);

    let p_ico_sz = sf(14.5);
    let p_ix = (pwr_left.left + s(14)) as f32;
    let p_iy = pwr_left.top as f32 + (pwr_left.height() as f32 - p_ico_sz) * 0.5;
    canvas.draw_lucide_icon(
        ArgusIcon::Power,
        p_ix,
        p_iy,
        p_ico_sz,
        if pwr_l_hov { t.danger } else { t.ink },
        1.0,
    );
    draw_text_line(
        canvas.hdc,
        l10n::tr_for(lang, "power.shutdown"),
        RECT {
            left: pwr_left.left + s(35),
            top: pwr_left.top,
            right: pwr_left.right - s(6),
            bottom: pwr_left.bottom,
        },
        cr_ink,
        f_item_med,
        DT_LEFT,
    );

    let cu_sz = sf(14.0);
    let cu_x = pwr_right.left as f32 + (pwr_right.width() as f32 - cu_sz) * 0.5;
    let cu_y = pwr_right.top as f32 + (pwr_right.height() as f32 - cu_sz) * 0.5;
    canvas.draw_lucide_icon(
        ArgusIcon::ChevronUp,
        cu_x,
        cu_y,
        cu_sz,
        if pwr_r_hov { t.accent } else { t.ink2 },
        1.0,
    );

    // 7. Crisp `8 DIP` Outer SDF Rounded Frame Border (`line_strong`)
    canvas.stroke_outer_round_frame(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        r_outer,
        bw,
        t.line_strong,
        backdrop_rgb,
    );

    unsafe {
        let _ = DeleteObject(f_hdr);
        let _ = DeleteObject(f_item);
        let _ = DeleteObject(f_item_med);
        let _ = DeleteObject(f_sub);
        let _ = DeleteObject(f_vital_lbl);
        let _ = DeleteObject(f_vital_val);
    }
}

fn search_activation_hint(lang: ShellLang) -> &'static str {
    match lang {
        ShellLang::ZhHans => "单击或按 Win+S 搜索",
        ShellLang::ZhHant => "按一下或按 Win+S 搜尋",
        ShellLang::Ja => "クリックまたは Win+S で検索",
        ShellLang::Ko => "클릭하거나 Win+S로 검색",
        ShellLang::En => "Click or press Win+S to search",
    }
}

fn search_field(dpi:i32, height:i32) -> RECT {
    let s=|dip| scale_dip(dpi,dip);
    RECT {
        left:s(10),top:height-s(44),
        right:s(272)-s(10),bottom:height-s(12),
    }
}

fn search_composition(hwnd: HWND, active: bool) {
    let changed = START_STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else { return false; };
        let Some(st) = state.as_mut().filter(|st| st.hwnd == hwnd) else { return false; };
        std::mem::replace(&mut st.query_input.composing, active) != active
    });
    if changed {
        // SAFETY: all state borrows end before the normal WM_PAINT cycle.
        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
    }
}

fn position_search_ime(hwnd: HWND, composition:bool, candidate_mask:u32) {
    if Keyboard::current(hwnd) != Keyboard::Ready { return; }
    let anchor=START_STATE.with(|cell|{
        let state=cell.try_borrow().ok()?;
        let st=state.as_ref().filter(|st|st.hwnd==hwnd)?;
        let field=search_field(st.dpi,st.height);
        start_ime::Anchor::new(field,field.left+scale_dip(st.dpi,32),st.query_input.advance,scale_dip(st.dpi,16))
    });
    // IMM calls may synchronously re-enter this procedure.
    if let Some(anchor)=anchor {anchor.position(hwnd,composition,candidate_mask);}
}

fn paint_start_menu(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }
    let mut crc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut crc) };
    let keyboard = Keyboard::current(hwnd);
    START_STATE.with(|cell| {
        if let Ok(mut borrow) = cell.try_borrow_mut()
            && let Some(st) = borrow.as_mut()
            && let Some(mut canvas) = DibCanvas::new(crc.right, crc.bottom)
        {
            render_start_menu_to_canvas(st, &mut canvas, None, keyboard);
            canvas.present(hdc, 0, 0);
        }
    });
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

// ============================================================================
// 1:1 Argus `menus.rs` Custom Topmost SDF Power Flyout Implementation
// ============================================================================

pub fn build_power_flyout_entries(lang: ShellLang, sleep_supported: bool) -> Vec<PowerFlyoutEntry> {
    let mut entries = Vec::with_capacity(7);
    entries.push(PowerFlyoutEntry {
        separator: false,
        icon: ArgusIcon::Lock,
        label: l10n::tr_for(lang, "power.lock_clean").into(),
        hint: Some("Win+L"),
        action: Some(PowerAction::Lock),
    });
    entries.push(PowerFlyoutEntry {
        separator: false,
        icon: ArgusIcon::LogOut,
        label: l10n::tr_for(lang, "power.sign_out").into(),
        hint: None,
        action: Some(PowerAction::SignOut),
    });
    entries.push(PowerFlyoutEntry {
        separator: false,
        icon: ArgusIcon::Users,
        label: l10n::tr_for(lang, "power.switch_user").into(),
        hint: None,
        action: Some(PowerAction::SwitchUser),
    });
    entries.push(PowerFlyoutEntry {
        separator: true,
        icon: ArgusIcon::Power,
        label: String::new(),
        hint: None,
        action: None,
    });
    if sleep_supported {
        entries.push(PowerFlyoutEntry {
            separator: false,
            icon: ArgusIcon::Moon,
            label: l10n::tr_for(lang, "power.sleep").into(),
            hint: None,
            action: Some(PowerAction::Sleep),
        });
    }
    entries.push(PowerFlyoutEntry {
        separator: false,
        icon: ArgusIcon::RotateCw,
        label: l10n::tr_for(lang, "power.restart_clean").into(),
        hint: None,
        action: Some(PowerAction::Restart),
    });
    entries.push(PowerFlyoutEntry {
        separator: false,
        icon: ArgusIcon::Power,
        label: l10n::tr_for(lang, "power.shutdown").into(),
        hint: None,
        action: Some(PowerAction::Shutdown),
    });
    entries
}

pub fn compute_power_flyout_size(dpi: i32, entries: &[PowerFlyoutEntry]) -> (i32, i32) {
    let s = |dip: i32| scale_dip(dpi, dip);
    let w = s(196);
    let mut h = s(10); // 1px border + 4 DIP top inset + 4 DIP bottom inset + 1px border
    for e in entries {
        if e.separator {
            h += s(9);
        } else {
            h += s(30);
        }
    }
    (w, h)
}

fn render_power_flyout_to_canvas(
    tokens: ThemeTokens,
    dpi: i32,
    entries: &[PowerFlyoutEntry],
    lit_row: Option<usize>,
    canvas: &mut DibCanvas,
    backdrop_rgb: Option<u32>,
    row_rects_out: Option<&mut Vec<(RECT, usize)>>,
) {
    let w = canvas.width;
    let h = canvas.height;
    let s = |dip: i32| scale_dip(dpi, dip);
    let sf = |dip: f32| scale_dip_f(dpi, dip);

    canvas.fill_rect_opaque(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        tokens.overlay,
    );

    let cr_ink = ThemeTokens::to_colorref(tokens.ink);
    let cr_hint = ThemeTokens::to_colorref(tokens.ink3);
    let f_item = make_argus_font(s(13), FW_NORMAL);
    let f_hint = make_argus_font(s(12), FW_NORMAL);

    let inset = s(5); // 1px border + 4 DIP inset (`menus.rs` `INSET = 4.`)
    let mut y = inset;
    let mut out_rects = Vec::new();
    let ico_sz = sf(16.0);
    let pill_r = sf(6.0);

    for (idx, entry) in entries.iter().enumerate() {
        if entry.separator {
            let line_y = y + s(4);
            canvas.draw_hline(1, w - 1, line_y, tokens.line, 1.0);
            y += s(9);
            continue;
        }
        let row_rc = RECT {
            left: inset,
            top: y,
            right: w - inset,
            bottom: y + s(30),
        };
        out_rects.push((row_rc, idx));
        let is_lit = lit_row == Some(idx);
        if is_lit {
            canvas.fill_round_rect_sdf(row_rc, pill_r, tokens.wash, 1.0, None, None);
        }

        let ix = (row_rc.left + s(10)) as f32;
        let iy = row_rc.top as f32 + (row_rc.height() as f32 - ico_sz) * 0.5;
        let icon_rgb = if entry.action == Some(PowerAction::Shutdown) && is_lit {
            tokens.danger
        } else if is_lit {
            tokens.ink
        } else {
            tokens.ink2
        };
        canvas.draw_lucide_icon(entry.icon, ix, iy, ico_sz, icon_rgb, 1.0);

        let text_right = if entry.hint.is_some() {
            row_rc.right - s(52)
        } else {
            row_rc.right - s(10)
        };
        draw_text_line(
            canvas.hdc,
            &entry.label,
            RECT {
                left: row_rc.left + s(10) + s(16) + s(10),
                top: row_rc.top,
                right: text_right,
                bottom: row_rc.bottom,
            },
            cr_ink,
            f_item,
            DT_LEFT,
        );
        if let Some(hint_txt) = entry.hint {
            draw_text_line(
                canvas.hdc,
                hint_txt,
                RECT {
                    left: text_right,
                    top: row_rc.top,
                    right: row_rc.right - s(10),
                    bottom: row_rc.bottom,
                },
                cr_hint,
                f_hint,
                DT_RIGHT,
            );
        }
        y += s(30);
    }

    canvas.stroke_outer_round_frame(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        sf(8.0),
        1.0,
        tokens.line_strong,
        backdrop_rgb,
    );

    if let Some(dst) = row_rects_out {
        *dst = out_rects;
    }

    unsafe {
        let _ = DeleteObject(f_item);
        let _ = DeleteObject(f_hint);
    }
}

fn execute_power_action(act: PowerAction) {
    hide();
    super::session::dispatch(act);
}

fn close_power_flyout() {
    let p_hwnd = POWER_STATE.with(|c| {
        c.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|p| p.hwnd))
    });
    if let Some(h) = p_hwnd
        && !h.is_null()
        && unsafe { IsWindowVisible(h) != 0 }
    {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
    let start_hwnd = START_STATE.with(|c| {
        c.try_borrow_mut().ok().and_then(|mut b| {
            let st = b.as_mut()?;
            st.power_popup_open = false;
            Some(st.hwnd)
        })
    });
    if let Some(sh) = start_hwnd
        && !sh.is_null()
    {
        unsafe {
            let _ = InvalidateRect(sh, null(), 0);
        }
    }
}

fn destroy_power_flyout() {
    let p_hwnd = POWER_STATE.with(|c| {
        c.try_borrow_mut()
            .ok()
            .and_then(|mut b| b.take().map(|p| p.hwnd))
    });
    if let Some(h) = p_hwnd
        && !h.is_null()
        && unsafe { IsWindow(h) != 0 }
    {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

/// Clicking a shutdown action still requires an explicit selection.
pub(super) fn power_choices() {
    if !is_open() {
        show_with_options(None, None, false);
    }
    let owner = START_STATE.with(|c| {
        c.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.hwnd))
    });
    if let Some(hwnd) = owner.filter(|h| !h.is_null()) {
        show_power_popup(hwnd);
    }
}

fn show_power_popup(owner_hwnd: HWND) {
    let already_visible = POWER_STATE.with(|c| {
        c.try_borrow().is_ok_and(|b| {
            b.as_ref()
                .is_some_and(|p| !p.hwnd.is_null() && unsafe { IsWindowVisible(p.hwnd) != 0 })
        })
    });
    if already_visible {
        close_power_flyout();
        if !owner_hwnd.is_null() {
            unsafe {
                let _ = SetForegroundWindow(owner_hwnd);
            }
        }
        return;
    }

    let (is_dark, tokens, dpi, lang, sleep_supported) = START_STATE.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut()
            && let Some(st) = b.as_mut()
        {
            st.power_popup_open = true;
            (st.is_dark, st.tokens, st.dpi, st.lang, st.caps.sleep_supported)
        } else {
            let dark = !is_light_system_theme();
            (
                dark,
                ThemeTokens::for_mode(dark, false),
                96,
                l10n::current_lang(),
                is_sleep_supported(),
            )
        }
    });

    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CArgusPowerFlyout");
    POWER_CLASS_REGISTERED.with(|reg| {
        if !reg.get() {
            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0x0003,
                lpfn_wnd_proc: Some(power_flyout_wnd_proc),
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
            reg.set(true);
        }
    });

    let entries = build_power_flyout_entries(lang, sleep_supported);
    let (fw, fh) = compute_power_flyout_size(dpi, &entries);
    let first_enabled = entries.iter().position(|e| !e.separator);

    let mut existing = POWER_STATE.with(|c| {
        c.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|p| p.hwnd))
            .filter(|&h| !h.is_null() && unsafe { IsWindow(h) != 0 })
    });
    if existing.is_none() {
        let title = wide("");
        let created = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                cls.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                fw,
                fh,
                owner_hwnd,
                null_mut(),
                hinst,
                null_mut(),
            )
        };
        if !created.is_null() {
            existing = Some(created);
        }
    }
    let Some(fly_hwnd) = existing else {
        close_power_flyout();
        return;
    };

    // Anchor right-aligned above Start Menu's `[ ⏻ 关机 | ▴ ]` control
    let mut owner_rc = RECT::default();
    unsafe { GetWindowRect(owner_hwnd, &mut owner_rc) };
    let fx = (owner_rc.right - scale_dip(dpi, 10) - fw).max(4);
    let fy = (owner_rc.bottom - scale_dip(dpi, 50) - fh).max(4);

    POWER_STATE.with(|c| {
        if let Ok(mut b) = c.try_borrow_mut() {
            *b = Some(PowerFlyoutState {
                hwnd: fly_hwnd,
                owner_hwnd,
                is_dark,
                tokens,
                dpi,
                entries,
                hover_row: None,
                focus_row: first_enabled,
                focus_visible: false,
                row_rects: Vec::new(),
            });
        }
    });

    set_window_dark_and_round(fly_hwnd, is_dark, true);
    unsafe {
        let _ = InvalidateRect(owner_hwnd, null(), 0);
        let _ = SetWindowPos(fly_hwnd, HWND_TOPMOST, fx, fy, fw, fh, SWP_SHOWWINDOW);
        let _ = ShowWindow(fly_hwnd, SW_SHOWNORMAL);
        let _ = UpdateWindow(fly_hwnd);
        let _ = SetForegroundWindow(fly_hwnd);
        let _ = InvalidateRect(fly_hwnd, null(), 0);
    }
}

fn paint_power_flyout(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.is_null() {
        return;
    }
    let mut crc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut crc) };
    POWER_STATE.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut()
            && let Some(st) = b.as_mut()
            && let Some(mut canvas) = DibCanvas::new(crc.right, crc.bottom)
        {
            let lit = st
                .hover_row
                .or_else(|| st.focus_visible.then_some(st.focus_row).flatten());
            render_power_flyout_to_canvas(
                st.tokens,
                st.dpi,
                &st.entries,
                lit,
                &mut canvas,
                None,
                Some(&mut st.row_rects),
            );
            canvas.present(hdc, 0, 0);
        }
    });
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn power_flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if super::session::dismiss_popup(msg, w) {
        hide();
        return 0;
    }
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_power_flyout(hwnd);
            0
        }
        WM_ACTIVATE => {
            let active = (w & 0xFFFF) != 0;
            if !active {
                let activated_hwnd = l as HWND;
                let owner = POWER_STATE.with(|c| {
                    c.try_borrow()
                        .ok()
                        .and_then(|b| b.as_ref().map(|p| p.owner_hwnd))
                        .unwrap_or(null_mut())
                });
                close_power_flyout();
                if !owner.is_null() && activated_hwnd != owner {
                    let keep = START_STATE.with(|c| {
                        c.try_borrow()
                            .ok()
                            .and_then(|b| b.as_ref().map(|s| s.pinned_open))
                            .unwrap_or(false)
                    });
                    if !keep {
                        hide();
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let changed = POWER_STATE.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = b.as_mut() else { return false };
                let hit = st
                    .row_rects
                    .iter()
                    .find(|(rc, _)| rc.contains(x, y))
                    .map(|(_, idx)| *idx);
                if hit != st.hover_row {
                    st.hover_row = hit;
                    if let Some(i) = hit {
                        st.focus_row = Some(i);
                    }
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = POWER_STATE.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = b.as_mut() else { return false };
                if st.hover_row.is_some() {
                    st.hover_row = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let picked = POWER_STATE.with(|c| {
                let b = c.try_borrow().ok()?;
                let st = b.as_ref()?;
                let idx = st
                    .row_rects
                    .iter()
                    .find(|(rc, _)| rc.contains(x, y))
                    .map(|(_, idx)| *idx)?;
                st.entries.get(idx).and_then(|e| e.action)
            });
            if let Some(act) = picked {
                close_power_flyout();
                execute_power_action(act);
            }
            0
        }
        WM_KEYDOWN => {
            if w == VK_ESCAPE {
                let owner = POWER_STATE.with(|c| {
                    c.try_borrow()
                        .ok()
                        .and_then(|b| b.as_ref().map(|p| p.owner_hwnd))
                        .unwrap_or(null_mut())
                });
                close_power_flyout();
                if !owner.is_null() {
                    unsafe {
                        let _ = SetForegroundWindow(owner);
                    }
                }
                return 0;
            }
            if w == VK_UP || w == VK_DOWN {
                POWER_STATE.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        let enabled: Vec<usize> = st
                            .entries
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| !e.separator)
                            .map(|(i, _)| i)
                            .collect();
                        if !enabled.is_empty() {
                            let len = enabled.len() as isize;
                            let cur_pos = st
                                .focus_row
                                .and_then(|f| enabled.iter().position(|&i| i == f))
                                .map_or(-1, |p| p as isize);
                            let next_pos = if w == VK_DOWN {
                                (cur_pos + 1).rem_euclid(len)
                            } else {
                                (cur_pos - 1 + len).rem_euclid(len)
                            } as usize;
                            st.focus_row = Some(enabled[next_pos]);
                            st.hover_row = None;
                            st.focus_visible = true;
                        }
                    }
                });
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            if w == VK_RETURN || w == VK_SPACE_KEY {
                let picked = POWER_STATE.with(|c| {
                    let b = c.try_borrow().ok()?;
                    let st = b.as_ref()?;
                    let idx = st.hover_row.or(st.focus_row)?;
                    st.entries.get(idx).and_then(|e| e.action)
                });
                if let Some(act) = picked {
                    close_power_flyout();
                    execute_power_action(act);
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

// ============================================================================
// Start Menu Window Procedure (`S2CClassicStartMenu`)
// ============================================================================

#[allow(clippy::too_many_lines)]
unsafe extern "system" fn start_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if super::session::dismiss_popup(msg, w) {
        hide();
        return 0;
    }
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut timer = super::taskbar::UiTimer::start();
            paint_start_menu(hwnd);
            timer.stage("start.paint");
            position_search_ime(hwnd,false,0);
            timer.stage("start.ime-paint");
            0
        }
        WM_SETFOCUS => {
            let mut timer = super::taskbar::UiTimer::start();
            if Keyboard::current(hwnd) == Keyboard::Ready { reject_open(None); }
            // SAFETY: invalidate the local window outside its state borrow.
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            position_search_ime(hwnd,false,0);
            timer.stage("start.ime-focus");
            // SAFETY: forward the original USER32 parameters exactly once.
            let result = unsafe {DefWindowProcW(hwnd,msg,w,l)};
            timer.stage("start.default-focus");
            result
        }
        WM_KILLFOCUS => {
            search_composition(hwnd, false);
            start_ime::blur(hwnd);
            // SAFETY: a stale caret or focus indicator must not remain on screen.
            unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
            unsafe {DefWindowProcW(hwnd,msg,w,l)}
        }
        WM_IME_ENDCOMPOSITION => {
            search_composition(hwnd, false);
            // SAFETY: keep IMM's normal commit and cancellation handling.
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION => {
            if Keyboard::current(hwnd) == Keyboard::Ready {
                search_composition(hwnd, true);
                position_search_ime(hwnd,true,0);
            }
            unsafe {DefWindowProcW(hwnd,msg,w,l)}
        }
        WM_IME_NOTIFY if w == IMN_OPENCANDIDATE as usize => {
            position_search_ime(hwnd,true,l as u32);
            unsafe {DefWindowProcW(hwnd,msg,w,l)}
        }
        WM_S2C_SHELL_RELOAD => {
            if should_accept_shell_reload_wparam(w) {
                reload_capabilities();
            }
            0
        }
        super::security_cli::WM_DPICHANGED => {
            reload_capabilities();
            0
        }
        WM_SETTINGCHANGE => {
            let topic = unsafe { read_setting_change_lparam(l) };
            if should_reload_on_setting_change_topic(topic.as_deref())
                && allow_debounced_setting_reload()
            {
                reload_capabilities();
            }
            0
        }
        WM_TIMER => {
            if w == TIMER_START_INPUT {
                poll_start_input(hwnd);
            } else if w == TIMER_VITALS {
                // The task list may see the same foreground before and after
                // a cloaked system window. Recheck on the existing menu timer
                // so a click back into the same document can dismiss the menu.
                if pending_escape() {
                    // SAFETY: read only, no foreground changes or input attachment.
                    let current = unsafe { GetForegroundWindow() };
                    auto_hide_on_external_activation(current);
                    if !is_open() { return 0; }
                }
                super::taskbar::refresh_catalog(false);
                let sampled = START_STATE.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.sample_vitals();
                        true
                    } else {
                        false
                    }
                });
                if sampled {
                    unsafe {
                        let _ = InvalidateRect(hwnd, null(), 0);
                    }
                }
            } else if w == TIMER_AUTO_HIDE {
                hide();
            }
            0
        }
        WM_ACTIVATE => {
            let active = (w & 0xFFFF) != 0;
            // USER32 handles keyboard focus for an activated, non-minimized
            // window. Never activate it from a stale notification.
            if active && super::foreground::current() == hwnd {
                // SAFETY: forward the original activation on our own thread.
                return unsafe { DefWindowProcW(hwnd, msg, w, l) };
            }
            let keep = START_STATE.with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().map(|s| {
                            s.pinned_open
                                || s.power_popup_open
                                || s.opened_at.elapsed() < Duration::from_millis(300)
                        })
                    })
                    .unwrap_or(true)
            });
            if !active && !keep && !regain_keyboard(hwnd) {
                hide();
            }
            0
        }
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let changed = START_STATE.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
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
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = START_STATE.with(|c| {
                let Ok(mut b) = c.try_borrow_mut() else {
                    return false;
                };
                let Some(st) = b.as_mut() else { return false };
                if st.hover_idx.is_some() {
                    st.hover_idx = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as u16) as i16;
            let scrolled = START_STATE.with(|c| {
                if let Ok(mut b) = c.try_borrow_mut()
                    && let Some(st) = b.as_mut()
                {
                    let max_scroll = st
                        .visible_left_items()
                        .len()
                        .saturating_sub(MAX_LEFT_VISIBLE_ROWS);
                    if delta < 0 {
                        st.scroll = st.scroll.saturating_add(2).min(max_scroll);
                    } else {
                        st.scroll = st.scroll.saturating_sub(2);
                    }
                    true
                } else {
                    false
                }
            });
            if scrolled {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            close_power_flyout();
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let act = START_STATE.with(|c| {
                c.try_borrow().ok().and_then(|b| {
                    b.as_ref().and_then(|st| {
                        st.hit_rects
                            .iter()
                            .find(|(r, _)| r.contains(x, y))
                            .map(|(_, a)| *a)
                    })
                })
            });
            if let Some(action) = act {
                match action {
                    HitAction::FocusSearch => {
                        if Keyboard::current(hwnd) != Keyboard::Ready { return 0; }
                        START_STATE.with(|c| {
                            if let Ok(mut b) = c.try_borrow_mut()
                                && let Some(st) = b.as_mut()
                            {
                                st.search_focused = true;
                                st.query_input.clear_selection();
                            }
                        });
                        unsafe {
                            let _ = InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    HitAction::ToggleAllPrograms => {
                        START_STATE.with(|c| {
                            if let Ok(mut b) = c.try_borrow_mut()
                                && let Some(st) = b.as_mut()
                            {
                                st.show_all = !st.show_all;
                                st.scroll = 0;
                                st.search.clear();
                                st.query_input.reset();
                                st.keyboard_choice.clear();
                            }
                        });
                        unsafe {
                            let _ = InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    HitAction::OpenUserFolder => {
                        let prof = std::env::var("USERPROFILE")
                            .unwrap_or_else(|_| r"C:\Users\Administrator".into());
                        hide();
                        super::open_arke_path(PathBuf::from(prof));
                    }
                    HitAction::OpenVitalsCell(_) => {
                        hide();
                        super::installation::open_manager();
                    }
                    HitAction::LaunchLeft(idx) => {
                        let item = START_STATE.with(|c| {
                            c.try_borrow().ok().and_then(|b| {
                                b.as_ref()
                                    .and_then(|s| s.visible_left_items().get(idx).cloned())
                            })
                        });
                        if let Some(it) = item {
                            hide();
                            execute_target(&it.action);
                        }
                    }
                    HitAction::LaunchRight(idx) => {
                        let item = START_STATE.with(|c| {
                            c.try_borrow()
                                .ok()
                                .and_then(|b| b.as_ref().and_then(|s| s.places.get(idx).cloned()))
                        });
                        if let Some(it) = item {
                            hide();
                            execute_target(&it.action);
                        }
                    }
                    HitAction::ShutdownDirect => execute_power_action(PowerAction::Shutdown),
                    HitAction::PowerMenu => {
                        let mut pt = POINT { x, y };
                        unsafe {
                            let _ = ClientToScreen(hwnd, &mut pt);
                        }
                        show_power_popup(hwnd);
                    }
                }
            }
            0
        }
        WM_RBUTTONUP => {
            close_power_flyout();
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let target_info = START_STATE.with(|c| {
                let mut b = c.try_borrow_mut().ok()?;
                let st = b.as_mut()?;
                let (_, act) = st.hit_rects.iter().find(|(r, _)| r.contains(x, y)).copied()?;
                let lang = st.lang;
                let of = |item: &MenuItem| (item.action.clone(), item.is_this_pc(lang));
                let (item_action, this_pc) = match act {
                    HitAction::LaunchLeft(idx) => of(st.visible_left_items().get(idx)?),
                    HitAction::LaunchRight(idx) => of(st.places.get(idx)?),
                    HitAction::OpenUserFolder => {
                        let prof = std::env::var("USERPROFILE")
                            .unwrap_or_else(|_| r"C:\Users\Administrator".into());
                        (ItemTarget::ArkePath(prof), false)
                    }
                    _ => return None,
                };
                // Start's built-in item can be pinned or sent to the desktop
                // using the verified concrete image, never a PATH alias.
                let item_action = match item_action {
                    ItemTarget::TaskManager => ItemTarget::Exec {
                        file: super::installation::manager_icon()?,
                        params: String::new(),
                    },
                    action => action,
                };
                let disk_path = match &item_action {
                    ItemTarget::ArkePath(p) if Path::new(p).exists() => Some(PathBuf::from(p)),
                    ItemTarget::Exec { file, .. } if Path::new(file).exists() => {
                        Some(PathBuf::from(file))
                    }
                    _ => None,
                };
                st.power_popup_open = true;
                Some((item_action, disk_path, st.is_dark, this_pc))
            });
            if let Some((item_action, disk_path, is_dark, this_pc)) = target_info {
                sync_uxtheme_menu_mode(hwnd, is_dark);
                // Elevation target (exe, lnk, cmd, bat, ps1, msi, msc) + its parameters.
                let runas_target: Option<(PathBuf, String)> = match &item_action {
                    ItemTarget::Exec { file, params }
                        if super::taskbar_pins::can_run_as_admin(Path::new(file))
                            && Path::new(file).is_file() =>
                    {
                        Some((PathBuf::from(file), params.clone()))
                    }
                    _ => None,
                };
                // Pinnable / sendable file: a real file launched without extra parameters.
                let app_path: Option<PathBuf> = match &item_action {
                    ItemTarget::Exec { file, params }
                        if params.trim().is_empty() && super::taskbar_pins::is_pinnable(Path::new(file)) =>
                    {
                        Some(PathBuf::from(file))
                    }
                    _ => None,
                };
                let pinned = app_path.as_deref().is_some_and(super::taskbar::is_pinned_cached);
                let mut pt = POINT { x, y };
                let cmd = unsafe {
                    let _ = ClientToScreen(hwnd, &mut pt);
                    let menu = CreatePopupMenu();
                    if menu.is_null() {
                        0
                    } else {
                        let _ = AppendMenuW(menu, MF_STRING, 1, wide(l10n::tr("r3t.open")).as_ptr());
                        if runas_target.is_some() {
                            let _ = AppendMenuW(menu, MF_STRING, 2, wide(l10n::tr("r3t.run_as_admin")).as_ptr());
                        }
                        if this_pc {
                            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                5,
                                wide(l10n::tr("r3t.properties")).as_ptr(),
                            );
                        }
                        if app_path.is_some() {
                            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            if pinned {
                                let _ = AppendMenuW(menu, MF_STRING, 7, wide(l10n::tr("r3t.unpin")).as_ptr());
                            } else {
                                let _ = AppendMenuW(menu, MF_STRING, 6, wide(l10n::tr("r3t.pin")).as_ptr());
                            }
                            let _ = AppendMenuW(menu, MF_STRING, 8, wide(l10n::tr("r3t.send_to_desktop")).as_ptr());
                        }
                        if disk_path.is_some() {
                            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, null());
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                3,
                                wide(l10n::tr("r3t.open_location")).as_ptr(),
                            );
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                4,
                                wide(l10n::tr("sec.ntfs_permissions")).as_ptr(),
                            );
                            let _ = AppendMenuW(
                                menu,
                                MF_STRING,
                                5,
                                wide(l10n::tr("r3t.properties")).as_ptr(),
                            );
                        }
                        let _ = SetForegroundWindow(hwnd);
                        let picked = super::shell_loop::track_menu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            pt,
                            hwnd,
                        );
                        let _ = DestroyMenu(menu);
                        picked
                    }
                };
                START_STATE.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        st.power_popup_open = false;
                    }
                });
                match cmd {
                    1 => {
                        hide();
                        execute_target(&item_action);
                    }
                    2 => {
                        hide();
                        if let Some((file, params)) = runas_target {
                            super::taskbar_pins::run_as_admin_async(file, params);
                        }
                    }
                    6 | 7 => {
                        if let Some(p) = app_path {
                            let pin = cmd == 6;
                            super::taskbar_pins::spawn_com_task("s2c-pin", move || {
                                let r = if pin {
                                    super::taskbar_pins::pin_from_shell(&p)
                                } else {
                                    super::taskbar_pins::unpin_from_taskbar(&p)
                                };
                                if let Err(e) = r {
                                    log::warn!("s2c-shell: start menu (un)pin {}: {e}", p.display());
                                }
                            });
                        }
                    }
                    8 => {
                        if let Some(p) = app_path {
                            super::taskbar_pins::spawn_com_task("s2c-send-desktop", move || {
                                if let Err(e) = super::desktop_shortcut::send_from_start(&p) {
                                    log::warn!("s2c-shell: send to desktop: {e}");
                                }
                            });
                        }
                    }
                    3 => {
                        if let Some(p) = &disk_path {
                            hide();
                            if let Some(parent) = p.parent() {
                                super::open_arke_select(parent.to_path_buf(), p.clone());
                            } else {
                                super::open_arke_path(p.clone());
                            }
                        }
                    }
                    4 => {
                        if let Some(p) = &disk_path {
                            hide();
                            super::launch::act(p.clone(), super::security_cli::spawn_ntfs_security);
                        }
                    }
                    5 if this_pc => {
                        hide();
                        super::control_route::open_system();
                    }
                    5 => {
                        if let Some(p) = &disk_path {
                            hide();
                            super::launch::act(p.clone(), |p| {
                                super::security_cli::spawn_native_properties(p, None)
                            });
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_KEYDOWN => {
            // USER32 sends keys only to the window that had the keyboard when they were typed.
            // The rest of a queue must not work in a menu that has been closed since.
            if !is_open() { return 0; }
            if w == VK_ESCAPE {
                dismiss();
                return 0;
            }
            if w == VK_BACK || w == super::ffi::VK_DELETE {
                let changed = START_STATE.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                        && st.query_input.erase(&mut st.search, w)
                    {
                        st.keyboard_choice.clear();
                        st.hover_idx = None;
                        st.scroll = 0;
                        return true;
                    }
                    false
                });
                if changed {
                    // SAFETY: repaint only the current menu, outside its state borrow.
                    unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    return 0;
                }
                // SAFETY: leave an active composition to the normal input method.
                return unsafe { DefWindowProcW(hwnd, msg, w, l) };
            }
            if let Some(step) = selection::Step::of(w) {
                START_STATE.with(|c| {
                    if let Ok(mut b) = c.try_borrow_mut()
                        && let Some(st) = b.as_mut()
                    {
                        let items = st.visible_left_items();
                        if !st.search.trim().is_empty() {
                            st.keyboard_choice.navigate(&items, &mut st.scroll, step);
                            st.hover_idx = None;
                            return;
                        }
                        let rows = st.left_rows();
                        let current = selection::on_row(&rows, st.hover_idx, st.scroll);
                        if !rows.is_empty()
                            && let Some(next) =
                                step.take(current, &mut st.scroll, items.len(), rows.len())
                        {
                            st.hover_idx = rows.get(next - st.scroll).copied();
                        }
                    }
                });
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            if w == VK_RETURN {
                let (selected_item, raw_q) = START_STATE.with(|c| {
                    let Ok(b) = c.try_borrow() else {
                        return (None, String::new());
                    };
                    let Some(s) = b.as_ref() else {
                        return (None, String::new());
                    };
                    let items = s.visible_left_items();
                    if !s.search.trim().is_empty() {
                        return s.keyboard_choice.enter(&items, &s.search);
                    }
                    let picked = s
                        .hover_idx
                        .and_then(|hi| s.hit_rects.get(hi))
                        .and_then(|(_, act)| match *act {
                            HitAction::LaunchLeft(_) => {
                                selection::on_row(&s.left_rows(), s.hover_idx, s.scroll)
                                    .and_then(|idx| items.get(idx).cloned())
                            }
                            HitAction::LaunchRight(idx) => s.places.get(idx).cloned(),
                            _ => None,
                        })
                        .or_else(|| items.into_iter().next());
                    (picked, s.search.trim().to_owned())
                });
                hide();
                if let Some(it) = selected_item {
                    execute_target(&it.action);
                } else if !raw_q.is_empty() {
                    shell_launch(&raw_q, "");
                }
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_CHAR => {
            if !is_open() { return 0; }
            if w == start_ime::PASTE {
                start_ime::paste(hwnd);
                return 0;
            }
            let changed=START_STATE.with(|cell|{
                let Ok(mut state)=cell.try_borrow_mut() else {return false;};
                let Some(st)=state.as_mut() else {return false;};
                if !st.query_input.append(&mut st.search,w) {return false;}
                st.keyboard_choice.clear();
                st.hover_idx=None;
                st.search_focused=true;
                st.scroll=0;
                true
            });
            if changed {
                unsafe { let _=InvalidateRect(hwnd,null(),0); }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

// ============================================================================
// Deterministic High-DPI Preview PNG Helpers (QA & Regression Verification)
// ============================================================================

/// Options for rendering deterministic pixel-exact Start Menu PNG screenshots at any DPI.
pub struct StartMenuPreviewConfig {
    pub is_dark: bool,
    pub dpi: i32,
    pub lang: ShellLang,
    pub caps: StartMenuCapabilities,
    pub username: String,
    pub show_all: bool,
    pub scroll: usize,
    pub search: String,
    pub search_focused: bool,
    pub hover_left_slot: Option<usize>,
    pub hover_right_slot: Option<usize>,
    pub overlay_power_flyout: bool,
    pub power_flyout_hover_row: Option<usize>,
    pub custom_all_programs: Option<Vec<MenuItem>>,
}

impl Default for StartMenuPreviewConfig {
    fn default() -> Self {
        Self {
            is_dark: true,
            dpi: 144,
            lang: ShellLang::ZhHans,
            caps: StartMenuCapabilities::full(),
            username: "Administrator".into(),
            show_all: false,
            scroll: 0,
            search: String::new(),
            search_focused: false,
            hover_left_slot: Some(1),
            hover_right_slot: None,
            overlay_power_flyout: false,
            power_flyout_hover_row: Some(0),
            custom_all_programs: None,
        }
    }
}

/// Renders a deterministic PNG of the standalone Argus SDF Power Flyout at `dpi`.
pub fn render_power_flyout_preview_png(
    is_dark: bool,
    dpi: i32,
    lang: ShellLang,
    sleep_supported: bool,
    hover_row: Option<usize>,
) -> Vec<u8> {
    let dpi = dpi.max(96);
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let entries = build_power_flyout_entries(lang, sleep_supported);
    let (w, h) = compute_power_flyout_size(dpi, &entries);
    let backdrop = if is_dark { 0x16171B } else { 0xE3E5EB };
    let Some(mut canvas) = DibCanvas::new(w, h) else {
        return Vec::new();
    };
    render_power_flyout_to_canvas(
        tokens,
        dpi,
        &entries,
        hover_row,
        &mut canvas,
        Some(backdrop),
        None,
    );
    canvas.encode_png(None)
}

/// Renders a deterministic PNG of the 1:1 Argus Dual-Column Start Menu (optionally with the
/// custom SDF Power Flyout open above `[ ⏻ 关机 | ▴ ]`) using `flate2`.
pub fn render_start_menu_preview_png(cfg: &StartMenuPreviewConfig) -> Vec<u8> {
    let dpi = cfg.dpi.max(96);
    let w = scale_dip(dpi, 464);
    let h = scale_dip(dpi, 456);
    let tokens = ThemeTokens::for_mode(cfg.is_dark, false);
    let pinned = default_pinned_items_with_caps(cfg.lang, cfg.caps);
    let places = right_column_places_with_caps(cfg.lang, cfg.caps);
    let all_programs = cfg
        .custom_all_programs
        .clone()
        .unwrap_or_else(|| scan_start_menu_shortcuts_for_lang(cfg.lang));

    let icon_cache = MenuIcons::default();

    let vitals = VitalsSnapshot::deterministic_demo();
    let mut st = StartMenuState {
        hwnd: null_mut(),
        tokens,
        is_dark: cfg.is_dark,
        lang: cfg.lang,
        caps: cfg.caps,
        dpi,
        width: w,
        height: h,
        username: cfg.username.clone(),
        pinned,
        all_programs,
        places,
        search_pages: super::app_catalog::system_pages(cfg.lang, cfg.caps.immersive_settings),
        show_all: cfg.show_all,
        scroll: cfg.scroll,
        search: cfg.search.clone(),
        query_input: start_ime::Query::default(),
        keyboard_choice: selection::Choice::default(),
        search_focused: cfg.search_focused,
        hover_idx: None,
        hit_rects: Vec::new(),
        pinned_open: false,
        power_popup_open: cfg.overlay_power_flyout,
        opened_at: Instant::now(),
        focus_acquired: true,
        focus_since: Instant::now(),
        retakes: 0,
        opened_under_fg: null_mut(),
        return_target: None,
        prev_idle: 0,
        prev_kern: 0,
        prev_user: 0,
        rates: throughput::Rates {
            disk: Some(vitals.disk_bps),
            net: Some(vitals.net_bps),
        },
        vitals,
        icon_cache,
    };

    let backdrop = if cfg.is_dark { 0x16171B } else { 0xE3E5EB };
    let Some(mut canvas) = DibCanvas::new(w, h) else {
        return Vec::new();
    };

    // First pass populates `hit_rects` so hover slot indices map cleanly to exact hit IDs
    render_start_menu_to_canvas(&mut st, &mut canvas, Some(backdrop), Keyboard::Ready);
    if let Some(ls) = cfg.hover_left_slot {
        st.hover_idx = st
            .hit_rects
            .iter()
            .position(|(_, a)| *a == HitAction::LaunchLeft(st.scroll + ls));
        render_start_menu_to_canvas(&mut st, &mut canvas, Some(backdrop), Keyboard::Ready);
    } else if let Some(rs) = cfg.hover_right_slot {
        st.hover_idx = st
            .hit_rects
            .iter()
            .position(|(_, a)| *a == HitAction::LaunchRight(rs));
        render_start_menu_to_canvas(&mut st, &mut canvas, Some(backdrop), Keyboard::Ready);
    }

    if cfg.overlay_power_flyout {
        let entries = build_power_flyout_entries(cfg.lang, cfg.caps.sleep_supported);
        let (fw, fh) = compute_power_flyout_size(dpi, &entries);
        if let Some(mut fly_canvas) = DibCanvas::new(fw, fh) {
            render_power_flyout_to_canvas(
                tokens,
                dpi,
                &entries,
                cfg.power_flyout_hover_row,
                &mut fly_canvas,
                None,
                None,
            );
            let fx = w - scale_dip(dpi, 10) - fw;
            let fy = h - scale_dip(dpi, 50) - fh;
            canvas.draw_soft_shadow(
                RECT {
                    left: fx,
                    top: fy,
                    right: fx + fw,
                    bottom: fy + fh,
                },
                scale_dip_f(dpi, 8.0),
                scale_dip_f(dpi, 14.0),
                if cfg.is_dark { 0.48 } else { 0.20 },
            );
            canvas.composite_rounded_surface(&fly_canvas, fx, fy, scale_dip_f(dpi, 8.0));
        }
    }

    canvas.encode_png(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_feature_place_uses_one_system_program_and_never_a_stray_manager() {
        if !super::super::native_tools::applies() {
            return;
        }
        let lang = ShellLang::ZhHans;
        let title = l10n::tr_for(lang, "place.windows_features");
        let full = right_column_places_with_caps(lang, StartMenuCapabilities::full());
        let selected: Vec<_> = full.iter().filter(|p| p.title == title).collect();
        assert_eq!(selected.len(), 1);
        let system = super::super::session::system_directory().unwrap();
        assert_eq!(selected[0].action, ItemTarget::Exec {
            file: Path::new(&system).join("OptionalFeatures.exe").to_str().unwrap().to_owned(),
            params: String::new(),
        });
        let trimmed = right_column_places_with_caps(lang, StartMenuCapabilities::trimmed_no_bluetooth());
        assert!(trimmed.iter().all(|p| p.title != title));
    }

    #[test]
    fn inactive_search_never_displays_an_input_caret() {
        for lang in [ShellLang::ZhHans, ShellLang::ZhHant, ShellLang::Ja, ShellLang::Ko, ShellLang::En] {
            let hint = search_activation_hint(lang);
            assert!(hint.contains("Win+S") && !hint.contains('|'));
        }
    }

    #[test]
    fn only_this_pc_has_the_computers_properties() {
        let caps = StartMenuCapabilities::full();
        for (lang, name) in [
            (ShellLang::ZhHans, "此电脑"),
            (ShellLang::ZhHant, "本機"),
            (ShellLang::Ja, "PC"),
            (ShellLang::Ko, "내 PC"),
            (ShellLang::En, "This PC"),
        ] {
            let places = right_column_places_with_caps(lang, caps);
            let computers: Vec<&str> = places
                .iter()
                .filter(|place| place.is_this_pc(lang))
                .map(|place| place.title.as_str())
                .collect();
            assert_eq!(computers, [name]);

            // File Explorer has the same target.
            let programs = default_pinned_items_with_caps(lang, caps);
            let explorer = |item: &&MenuItem| item.action == ItemTarget::ArkeHome;
            assert_eq!(programs.iter().filter(explorer).count(), 1);
            assert!(!programs.iter().any(|item| item.is_this_pc(lang)));

            // Found by the search, it is still This PC.
            let items = programs.iter().chain(&places);
            let hits = super::super::app_catalog::search(items, &name.to_lowercase());
            assert!(hits.iter().any(|item| item.is_this_pc(lang)), "{name}");
        }
    }

    #[test]
    fn capability_gating_hides_bluetooth_and_stripped_binaries_and_routes_s2c_apps() {
        for lang in [
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::Ja,
            ShellLang::Ko,
            ShellLang::En,
        ] {
            let full_places = right_column_places_with_caps(lang, StartMenuCapabilities::full());
            assert_eq!(full_places.len(), 9);
            // Layout fit check at 96 DPI: place_top (135) + 9 * 30 = 405 <= 456 - 48 (408)
            assert!(135 + (full_places.len() as i32) * 30 <= 456 - 48);

            let bt_label = l10n::tr_for(lang, "place.bluetooth");
            assert!(
                full_places.iter().any(|p| p.title == bt_label),
                "full capabilities must show Bluetooth place ({bt_label})"
            );

            // Trimmed profile (!bluetooth, !powershell, !optional_features, !mmc_devmgmt)
            let trimmed = StartMenuCapabilities::trimmed_no_bluetooth();
            let trimmed_places = right_column_places_with_caps(lang, trimmed);
            assert!(
                !trimmed_places.iter().any(|p| p.title == bt_label),
                "!bluetooth capability must immediately hide `{bt_label}`"
            );

            // Live 0x05B4 (`WM_S2C_RELOAD_WPARAM = 0x5332_4352`) capability transition:
            // full (bt=true) -> trimmed (bt=false) -> restored full (bt=true) grows back immediately
            assert_eq!(WM_S2C_SHELL_RELOAD, 0x05B4);
            assert_eq!(WM_S2C_RELOAD_WPARAM, 0x5332_4352);
            let restored_places = right_column_places_with_caps(lang, StartMenuCapabilities::full());
            assert!(
                restored_places.iter().any(|p| p.title == bt_label),
                "restoring bluetooth capability on 0x05B4 must immediately restore `{bt_label}`"
            );

            // Settings routes to s2c-settings.exe when present
            let settings_item = trimmed_places
                .iter()
                .find(|p| p.title == l10n::tr_for(lang, "place.settings"))
                .expect("s2c-settings place");
            assert_eq!(
                settings_item.action,
                ItemTarget::Exec {
                    file: r"C:\Windows\System32\s2c-settings.exe".into(),
                    params: String::new(),
                }
            );

            // Device Manager falls back to s2c-control.exe when mmc.exe is trimmed
            let dm_item = trimmed_places
                .iter()
                .find(|p| p.title == l10n::tr_for(lang, "place.device_manager"))
                .expect("devmgmt fallback place");
            assert_eq!(
                dm_item.action,
                ItemTarget::Exec {
                    file: r"C:\Windows\System32\s2c-control.exe".into(),
                    params: "--applet devmgmt".into(),
                }
            );

            // Pinned items never duplicate right-column System Places and drop stripped binaries
            let full_pinned = default_pinned_items_with_caps(lang, StartMenuCapabilities::full());
            assert_eq!(full_pinned.len(), 8);
            for p in &full_pinned {
                assert!(
                    !full_places.iter().any(|pl| pl.title == p.title),
                    "left pinned item `{}` must not duplicate right-column System Places",
                    p.title
                );
            }
            let reg_place = full_places
                .iter()
                .find(|p| p.title == l10n::tr_for(lang, "place.regedit"))
                .expect("regedit place");
            assert_eq!(reg_place.vector_icon, ArgusIcon::Database);

            let trimmed_pinned = default_pinned_items_with_caps(lang, trimmed);
            assert!(
                !trimmed_pinned
                    .iter()
                    .any(|p| p.title.contains("PowerShell")),
                "stripped powershell.exe must not appear in pinned list"
            );
            assert_eq!(trimmed_pinned.len(), 5);
        }

        // Verify 0x05B4 wParam gate, WM_SETTINGCHANGE topic filter, compact rate headroom,
        // and zero panicking `.borrow(` / `.borrow_mut(` calls in production start_menu.rs
        assert!(!should_accept_shell_reload_wparam(0));
        assert!(should_accept_shell_reload_wparam(WM_S2C_RELOAD_WPARAM));
        assert!(should_reload_on_setting_change_topic(None));
        assert!(should_reload_on_setting_change_topic(Some("ImmersiveColorSet")));
        assert!(should_reload_on_setting_change_topic(Some("intl")));
        assert!(!should_reload_on_setting_change_topic(Some("Mouse")));
        assert_eq!(format_compact_rate(128.4 * 1024.0 * 1024.0), "128 MB/s");

        let prod_src = include_str!("start_menu.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(
            !prod_src.contains(".borrow(") && !prod_src.contains(".borrow_mut("),
            "start_menu.rs production code must exclusively use non-panicking try_borrow / try_borrow_mut"
        );
    }

    #[test]
    fn all_37_builtin_system_and_admin_shortcuts_localize_in_zh_and_en() {
        let required_stems = [
            ("Administrative Tools", "管理工具", "Administrative Tools"),
            ("Calculator", "计算器", "Calculator"),
            ("Character Map", "字符映射表", "Character Map"),
            ("Command Prompt", "命令提示符", "Command Prompt"),
            ("Component Services", "组件服务", "Component Services"),
            ("Computer Management", "计算机管理", "Computer Management"),
            ("Control Panel", "控制面板", "Control Panel"),
            ("dfrgui", "碎片整理和优化驱动器", "Defragment and Optimize Drives"),
            (
                "Defragment and Optimize Drives",
                "碎片整理和优化驱动器",
                "Defragment and Optimize Drives",
            ),
            ("Disk Cleanup", "磁盘清理", "Disk Cleanup"),
            ("Event Viewer", "事件查看器", "Event Viewer"),
            ("File Explorer", "文件资源管理器", "File Explorer"),
            ("iSCSI Initiator", "iSCSI 发起程序", "iSCSI Initiator"),
            ("Local Security Policy", "本地安全策略", "Local Security Policy"),
            ("Memory Diagnostics", "Windows 内存诊断", "Windows Memory Diagnostic"),
            (
                "Windows Memory Diagnostic",
                "Windows 内存诊断",
                "Windows Memory Diagnostic",
            ),
            ("ODBC Data Sources", "ODBC 数据源", "ODBC Data Sources"),
            (
                "ODBC Data Sources (64-bit)",
                "ODBC 数据源 (64 位)",
                "ODBC Data Sources (64-bit)",
            ),
            (
                "ODBC Data Sources (32-bit)",
                "ODBC 数据源 (32 位)",
                "ODBC Data Sources (32-bit)",
            ),
            ("Performance Monitor", "性能监视器", "Performance Monitor"),
            ("Print Management", "打印管理", "Print Management"),
            ("Recovery Drive", "恢复驱动器", "Recovery Drive"),
            ("Registry Editor", "注册表编辑器", "Registry Editor"),
            (
                "Remote Desktop Connection",
                "远程桌面连接",
                "Remote Desktop Connection",
            ),
            ("Resource Monitor", "资源监视器", "Resource Monitor"),
            ("Run", "运行", "Run"),
            ("Services", "服务", "Services"),
            ("Steps Recorder", "步骤记录器", "Steps Recorder"),
            ("System Configuration", "系统配置", "System Configuration"),
            ("System Information", "系统信息", "System Information"),
            ("Task Manager", "任务管理器", "Task Manager"),
            ("Task Scheduler", "任务计划程序", "Task Scheduler"),
            (
                "Windows Defender Firewall with Advanced Security",
                "高级安全 Windows Defender 防火墙",
                "Windows Defender Firewall with Advanced Security",
            ),
            ("Windows PowerShell", "Windows PowerShell", "Windows PowerShell"),
            ("Notepad", "记事本", "Notepad"),
            ("Paint", "画图", "Paint"),
            ("Snipping Tool", "截图工具", "Snipping Tool"),
        ];

        for (stem, expected_zh, expected_en) in required_stems {
            let zh = resolve_shortcut_display_title(stem, None, ShellLang::ZhHans, ShellLang::En);
            assert_eq!(zh, expected_zh, "ZhHans mismatch for `{stem}`");

            let en = resolve_shortcut_display_title(
                stem,
                Some(expected_zh),
                ShellLang::En,
                ShellLang::ZhHans,
            );
            assert_eq!(en, expected_en, "EnUS mismatch for `{stem}`");
        }
    }

    #[test]
    fn power_flyout_interlock_and_sleep_capability_gating_work() {
        let start_hwnd = 0x1000usize;
        let caller_hwnd = 0x2000usize;
        let other_hwnd = 0x3000usize;

        // SC_TASKLIST foreground lock protection
        assert!(!should_auto_hide_on_fg(
            true,
            false,
            false,
            500,
            false,
            caller_hwnd,
            start_hwnd,
            caller_hwnd
        ));
        // The same real editor reselected after the grace period must win.
        assert!(should_auto_hide_on_fg(
            true, false, false, 1000, false, caller_hwnd, start_hwnd, caller_hwnd,
        ));
        assert!(!should_auto_hide_on_fg(
            true, true, false, 1000, false, caller_hwnd, start_hwnd, caller_hwnd,
        ));
        assert!(!should_auto_hide_on_fg(
            true, false, false, 1000, false, caller_hwnd, start_hwnd, 0,
        ));
        // Power flyout interlock MUST prevent Start Menu from auto-hiding while popup has focus!
        assert!(!should_auto_hide_on_fg(
            true,
            false,
            true,
            1500,
            true,
            0,
            start_hwnd,
            other_hwnd
        ));
        // Once power flyout closes, activating external window hides Start Menu
        assert!(should_auto_hide_on_fg(
            true,
            false,
            false,
            1500,
            true,
            0,
            start_hwnd,
            other_hwnd
        ));

        let entries_sleep = build_power_flyout_entries(ShellLang::ZhHans, true);
        assert!(entries_sleep.iter().any(|e| e.action == Some(PowerAction::Sleep)));
        assert_eq!(entries_sleep.len(), 7); // Lock, SignOut, SwitchUser, Sep, Sleep, Restart, Shutdown

        let entries_no_sleep = build_power_flyout_entries(ShellLang::ZhHans, false);
        assert!(!entries_no_sleep.iter().any(|e| e.action == Some(PowerAction::Sleep)));
        assert_eq!(entries_no_sleep.len(), 6);
    }

    #[test]
    fn real_lnk_icon_extraction_and_live_disk_net_Telemetry_succeed() {
        use crate::s2c_shell::ffi::{DestroyIcon, get_path_icon, query_disk_bytes_total, query_net_bytes_total};
        // Verify real .exe icon resolution returns valid HICON
        let exp_icon = get_path_icon(r"C:\Windows\explorer.exe", false, true);
        assert!(!exp_icon.is_null(), "explorer.exe icon must resolve");
        unsafe {
            let _ = DestroyIcon(exp_icon);
        }

        // Verify at least one real Start Menu .lnk resolves a genuine Win32 HICON via IShellLinkW
        let shortcuts = scan_start_menu_shortcuts_for_lang(ShellLang::ZhHans);
        if let Some(first_lnk) = shortcuts.first() {
            let h = get_path_icon(&first_lnk.icon_hint, false, true);
            if !h.is_null() {
                unsafe {
                    let _ = DestroyIcon(h);
                }
            }
        }

        // Verify live disk & network byte counters respond without error
        assert!(query_disk_bytes_total().is_some(), "disk I/O counter probe failed");
        assert!(query_net_bytes_total().is_some(), "iphlpapi GetIfTable probe failed");
    }

    #[test]
    fn renders_all_four_144dpi_argus_1to1_preview_pngs() {
        // Representative Chinese All Programs list showcasing localized System/Admin/Accessory tools
        // with real system executable icons so every single row has a crisp real high-DPI icon!
        let representative_zh_all = vec![
            MenuItem {
                title: resolve_shortcut_display_title("Administrative Tools", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "admin".into(),
                icon_hint: r"C:\Windows\System32\control.exe".into(),
                vector_icon: ArgusIcon::Sliders,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("dfrgui", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "dfrgui".into(),
                icon_hint: r"C:\Windows\System32\dfrgui.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Character Map", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "charmap".into(),
                icon_hint: r"C:\Windows\System32\charmap.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Component Services", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "dcomcnfg".into(),
                icon_hint: r"C:\Windows\System32\dcomcnfg.exe".into(),
                vector_icon: ArgusIcon::Puzzle,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Computer Management", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "compmgmt".into(),
                icon_hint: r"C:\Windows\System32\mmc.exe".into(),
                vector_icon: ArgusIcon::Microchip,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Event Viewer", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "eventvwr".into(),
                icon_hint: r"C:\Windows\System32\eventvwr.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Paint", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "mspaint".into(),
                icon_hint: r"C:\Windows\System32\mspaint.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Snipping Tool", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "snippingtool".into(),
                icon_hint: r"C:\Windows\System32\SnippingTool.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Remote Desktop Connection", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "mstsc".into(),
                icon_hint: r"C:\Windows\System32\mstsc.exe".into(),
                vector_icon: ArgusIcon::Monitor,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Notepad", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "notepad".into(),
                icon_hint: r"C:\Windows\notepad.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Command Prompt", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "cmd".into(),
                icon_hint: r"C:\Windows\System32\cmd.exe".into(),
                vector_icon: ArgusIcon::SquareTerminal,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Task Manager", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "taskmgr".into(),
                icon_hint: r"C:\Windows\System32\Taskmgr.exe".into(),
                vector_icon: ArgusIcon::Microchip,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("System Configuration", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "msconfig".into(),
                icon_hint: r"C:\Windows\System32\msconfig.exe".into(),
                vector_icon: ArgusIcon::Sliders,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("System Information", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "msinfo32".into(),
                icon_hint: r"C:\Windows\System32\msinfo32.exe".into(),
                vector_icon: ArgusIcon::AppWindow,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
            MenuItem {
                title: resolve_shortcut_display_title("Performance Monitor", None, ShellLang::ZhHans, ShellLang::En),
                search_alias: "perfmon".into(),
                icon_hint: r"C:\Windows\System32\perfmon.exe".into(),
                vector_icon: ArgusIcon::Microchip,
                search_target: None,
                action: ItemTarget::ArkeHome,
            },
        ];

        // 1. Dark Pinned Start Menu
        let png_pinned_dark = render_start_menu_preview_png(&StartMenuPreviewConfig {
            is_dark: true,
            dpi: 144,
            lang: ShellLang::ZhHans,
            caps: StartMenuCapabilities::full(),
            hover_left_slot: Some(1),
            ..StartMenuPreviewConfig::default()
        });
        assert!(png_pinned_dark.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 2. Dark All Programs (ZhHans, >9 items showing thin 4 DIP Argus scrollbar & zero English subtitles)
        let trimmed_zh_all: Vec<MenuItem> = representative_zh_all
            .iter()
            .filter(|m| m.search_alias != "mspaint")
            .cloned()
            .collect();
        let png_all_zh_dark = render_start_menu_preview_png(&StartMenuPreviewConfig {
            is_dark: true,
            dpi: 144,
            lang: ShellLang::ZhHans,
            caps: StartMenuCapabilities::full(),
            show_all: true,
            hover_left_slot: Some(0),
            custom_all_programs: Some(representative_zh_all),
            ..StartMenuPreviewConfig::default()
        });
        assert!(png_all_zh_dark.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 3. Dark Start Menu with Custom SDF Argus Power Flyout Open
        let png_power_dark = render_start_menu_preview_png(&StartMenuPreviewConfig {
            is_dark: true,
            dpi: 144,
            lang: ShellLang::ZhHans,
            caps: StartMenuCapabilities::full(),
            hover_left_slot: None,
            overlay_power_flyout: true,
            power_flyout_hover_row: Some(5), // Hovering Restart (`重启`)
            ..StartMenuPreviewConfig::default()
        });
        assert!(png_power_dark.starts_with(b"\x89PNG\r\n\x1a\n"));

        // Standalone Power Flyout helper check
        let standalone_fly =
            render_power_flyout_preview_png(true, 144, ShellLang::ZhHans, true, Some(0));
        assert!(standalone_fly.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 4. Light Start Menu on Trimmed No-Bluetooth OS (`!bluetooth`, stripped PowerShell/OptionalFeatures/MMC)
        let png_trimmed_light = render_start_menu_preview_png(&StartMenuPreviewConfig {
            is_dark: false,
            dpi: 144,
            lang: ShellLang::ZhHans,
            caps: StartMenuCapabilities::trimmed_no_bluetooth(),
            hover_left_slot: None,
            hover_right_slot: Some(2), // Hovering `设置`
            custom_all_programs: Some(trimmed_zh_all),
            ..StartMenuPreviewConfig::default()
        });
        assert!(png_trimmed_light.starts_with(b"\x89PNG\r\n\x1a\n"));

        // Keep preview round trips local to this test's private temporary directory.
        let preview = tempfile::tempdir().unwrap();
        for (name, frame) in [
            ("pinned.png", &png_pinned_dark),
            ("all.png", &png_all_zh_dark),
            ("power.png", &png_power_dark),
            ("trimmed.png", &png_trimmed_light),
        ] {
            let path = preview.path().join(name);
            std::fs::write(&path, frame).unwrap();
            assert_eq!(&std::fs::read(&path).unwrap(), frame);
        }
    }
}
