//! Unified Pure-Rust Windows Desktop Shell (`C:\Windows\explorer.exe`) Coordinator.
//!
//! Integrates:
//! - `/factory,{CLSID}` (`ExplorerFrame.dll` `CLSID_ExplorerHostCreator` for Control Panel / `ncpa.cpl` / Fonts / Printers)
//! - Winlogon synchronization (`Local\ExplorerIsShellMutex`, `ShellReadyEvent`, `TaskbarCreated`, Active Setup, Run/Startup)
//! - `Progman` desktop (`SetShellWindow` + `SetProgmanWindow` + wallpaper + 5 classic no-arrow icons + live files + single-layer menus)
//! - `Shell_TrayWnd` left-aligned never-combine taskbar (`SetTaskmanWindow` + `RegisterShellHookWindow` + `SPI_SETWORKAREA` + `WM_COPYDATA` tray + `0x5B4`)
//! - Built-in 1:1 `Arke`/`Argus` bottom-left classic dual-column Start Menu (Start click + bare `Win` / `Ctrl+Esc` via `SC_TASKLIST`, ZERO `StartMenuExperienceHost.exe`!)
//! - Built-in 1:1 `Arke`/`Argus` Calendar+Clock / Core Audio Volume / Bluetooth flyouts
//! - Zero Arke/Argus tray icons, zero "Quit" menus, single `explorer.exe` process!

#![allow(
    clippy::allow_attributes,
    clippy::allow_attributes_without_reason,
    unreachable_pub,
    dead_code,
    non_snake_case,
    non_camel_case_types,
    clippy::undocumented_unsafe_blocks,
    clippy::multiple_unsafe_ops_per_block,
    clippy::missing_safety_doc,
    clippy::borrow_as_ptr,
    clippy::ref_as_ptr,
    clippy::ptr_as_ptr,
    clippy::cast_ptr_alignment,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_lossless,
    clippy::upper_case_acronyms,
    clippy::match_same_arms,
    clippy::if_not_else,
    clippy::items_after_statements,
    clippy::similar_names,
    clippy::missing_const_for_thread_local,
    clippy::bool_to_int_with_if,
    clippy::chunks_exact_to_as_chunks,
    clippy::manual_midpoint,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::or_fun_call,
    clippy::map_unwrap_or,
    clippy::struct_field_names,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::unnecessary_sort_by,
    clippy::redundant_closure_for_method_calls,
    clippy::struct_excessive_bools,
    clippy::fn_params_excessive_bools,
    clippy::print_stdout,
    clippy::doc_lazy_continuation,
    clippy::manual_range_contains,
    clippy::collapsible_match,
    clippy::collapsible_if,
    clippy::assigning_clones,
    clippy::question_mark,
    clippy::verbose_bit_mask,
    clippy::inline_always,
    clippy::let_underscore_must_use,
    clippy::redundant_pub_crate,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assertions_on_constants,
    reason = "Win32 FFI desktop shell implementation"
)]

mod activation;
mod app_catalog;
mod package_events;
mod desktop_actor;
pub mod desktop;
pub mod desktop_layout;
pub mod desktop_shortcut;
pub mod factory;
pub mod fallback_explorer;
pub(crate) mod environment;
mod file_commands;
mod recycled_view;
pub mod ffi;
pub mod flyouts;
pub(crate) mod folder_options;
mod folder_options_dialog;
pub mod gpu_probe;
mod fm_recovery;
mod fm_scroll;
mod fm_view;
pub mod immersive;
pub mod l10n;
mod l10n_ko;
pub mod l10n_r3_desktop;
pub mod l10n_r3_misc;
pub mod l10n_r3_taskbar;
pub mod net_flyout;
pub mod open_with_dialog;
pub mod security_cli;
mod startup_gate;
mod machine_once;
mod managed_shortcut;
mod control_route;
mod power_flyout;
mod menu_icons;
pub(crate) mod product_entries;
mod keyboard;
mod start_ime;
mod start_focus;
mod start_handoff;
mod shell_surface;
mod minimize_keys;
mod start_keys;
mod restore_stack;
mod chord_release;
mod foreground;
mod package_link;
mod run_focus;
mod run_launch;
mod session;
mod session_lifecycle;
mod installation;
pub(crate) mod user_folders;
mod update_entries;

/// Only the 26100 line ships Rust settings/control/feature management.
/// Keep native 29716 protocols even if stray binaries survive a development image.
pub(crate) fn uses_rust_management() -> bool {
    env!("S2C_WINDOWS_BUILD") == "26100"
}
mod native_tools;
pub mod start_menu;
pub mod taskbar;
mod taskbar_layout;
pub mod taskbar_pins;
pub mod wallpaper_com;
mod window_cycle;
pub mod winlogon;

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::cli::Args;
use crate::instance::{self, OpenRequest, Page, Request, SendOutcome};
use ffi::{
    COPYDATASTRUCT, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, FindWindowW, GetMessageW, GetModuleHandleW, GetShellWindow, GetSystemMetrics,
    HWND, HWND_MESSAGE, LPARAM, LRESULT, MSG, RECT, RegisterClassExW,
    SM_CLEANBOOT, SPI_GETWORKAREA, SendMessageTimeoutW, SendMessageW, SMTO_ABORTIFHUNG,
    SystemParametersInfoW, TranslateMessage, WM_APP_S2C_OPEN_START, WM_APP_S2C_PROBE_TRAY_COUNT,
    WM_APP_S2C_REFRESH_DESKTOP, WM_APP_S2C_TOGGLE_START, WM_APP_S2C_TOGGLE_THEME, WM_COPYDATA,
    WNDCLASSEXW, WPARAM, wide,
};
use gpu_probe::RenderBackend;

/// Report only observed window ownership. An unopened or destroyed menu
/// has no owner available to this probe and must never count as success.
fn start_window_ownership(desktop: u32, tray: u32, start: u32) -> &'static str {
    if desktop == 0 || tray == 0 || start == 0 {
        "unobserved"
    } else if desktop == tray && tray == start {
        "true"
    } else {
        "false"
    }
}

static SHELL_OWNER: AtomicBool = AtomicBool::new(false);
static SHELL_QUITTING: AtomicBool = AtomicBool::new(false);
static FORCE_WIN32_FALLBACK: AtomicBool = AtomicBool::new(false);
static WORKER_SUPERVISOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static COM_MTA_SERVER_CLAIMED: AtomicBool = AtomicBool::new(false);
static LAST_FM_SPEC: Mutex<Option<FmLaunchSpec>> = Mutex::new(None);

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MSGFLT_ALLOW: u32 = 1;
const S2C_FM_SUPERVISOR_CLASS: &str = "S2C_FmSupervisorWnd";
const S2C_FM_LAUNCH_COPYDATA_MAGIC: usize = 0x5332_4346;

/// Target specification for launching or forwarding a File Manager request to Tier-2
/// (`C:\Windows\explorer.exe --s2c-fm-worker`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FmLaunchSpec {
    pub path: Option<PathBuf>,
    pub select: Option<PathBuf>,
    pub page: Option<Page>,
    pub search: Option<String>,
    pub new_window: bool,
    pub background: bool,
    pub force_env: Option<String>,
    pub simulate_dx_fail: bool,
}

pub fn is_shell_owner() -> bool {
    SHELL_OWNER.load(Ordering::Acquire)
}

pub fn is_quitting() -> bool {
    SHELL_QUITTING.load(Ordering::Acquire)
}

pub fn is_safe_mode() -> bool {
    unsafe { GetSystemMetrics(SM_CLEANBOOT) != 0 }
}

pub fn force_win32_fallback() {
    FORCE_WIN32_FALLBACK.store(true, Ordering::Release);
}

pub fn is_win32_fallback_forced() -> bool {
    FORCE_WIN32_FALLBACK.load(Ordering::Acquire)
}

/// Returns `true` when file/drive browsing must use the pure-Win32 zero-DirectX fallback
/// (`SM_CLEANBOOT != 0` Safe Mode, `--s2c-win32-fallback`, or `!gpui_windows::is_gpu_available()`).
pub fn should_use_fallback_explorer() -> bool {
    is_safe_mode() || is_win32_fallback_forced() || !gpui_windows::is_gpu_available()
}

/// Native mode includes the desktop owner and each installed shell worker.
/// Both client releases can keep the Windows copy of Explorer alongside Arke.
pub fn is_native_shell_exe() -> bool {
    is_shell_owner() || installation::is_installed()
}

/// Handles `/factory,{CLSID}` and `--s2c-*` shell control / probe flags BEFORE Arke initializes.
pub fn try_handle_early_cli(args: &[String]) -> Option<std::process::ExitCode> {
    if let Some(code) = machine_once::handle_cli(args) {
        return Some(code);
    }
    if let Some(page) = folder_options::page(args) {
        return Some(folder_options_dialog::run(page));
    }
    if let [_, target] = args
        && let Some(ok) = activation::launch_package(target)
    {
        return Some(if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE });
    }
    // R3 (Bug 8): `--s2c-open-with "<path>" [--set-default]`, or the IFEO debugger launch of
    // `OpenWith.exe`: Arke's own Win32 "Open with" dialog, before any singleton / GPUI start.
    if let Some(code) = open_with_dialog::try_handle_cli(args) {
        return Some(code);
    }

    // 0. S2C NTFS ACL / Native Properties Keep-Alive / Take Ownership / Admin CLI contract
    if let Some(code) = security_cli::try_handle_cli(args) {
        return Some(code);
    }

    // 1. Native `/factory,{CLSID}` host for Control Panel (`control.exe`), `ncpa.cpl`, Fonts, Printers!
    if let Some(clsid) = factory::parse_factory_clsid(args) {
        return Some(factory::run_factory_host(&clsid));
    }

    // 1b. Isolated short-lived DirectX 11 / WARP / DirectComposition probe (`--s2c-gpu-probe [--warp] [--out <file>]`).
    if args.iter().any(|a| a == "--s2c-gpu-probe") {
        gpu_probe::run_gpu_probe_cli(args);
    }

    // 2. `--s2c-start-selftest [--out <file>]`
    if args.iter().any(|a| a == "--s2c-start-selftest") {
        let report = format!("{}\n", start_menu::selftest_report());
        write_or_print(args, &report);
        return Some(std::process::ExitCode::SUCCESS);
    }

    // 3. `--s2c-open-start [--theme dark|light] [--all-programs] [--stay-open <ms>]`
    if args.iter().any(|a| a == "--s2c-open-start") {
        let mut theme_w: WPARAM = match arg_value(args, "--theme").as_deref() {
            Some("dark") => 1,
            Some("light") => 2,
            _ => 0,
        };
        if args.iter().any(|a| a == "--all-programs") {
            theme_w |= 0x10;
        }
        let stay_ms: LPARAM = arg_value(args, "--stay-open")
            .and_then(|v| v.parse::<isize>().ok())
            .unwrap_or(0);
        let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
        if !tray.is_null() {
            let _ = unsafe { SendMessageW(tray, WM_APP_S2C_OPEN_START, theme_w, stay_ms) };
            return Some(std::process::ExitCode::SUCCESS);
        }
        return Some(std::process::ExitCode::FAILURE);
    }

    // 4. `--s2c-toggle-start`
    if args.iter().any(|a| a == "--s2c-toggle-start") {
        let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
        if !tray.is_null() {
            let _ = unsafe { SendMessageW(tray, WM_APP_S2C_TOGGLE_START, 0, 0) };
            return Some(std::process::ExitCode::SUCCESS);
        }
        return Some(std::process::ExitCode::FAILURE);
    }

    // 5. `--s2c-set-theme dark|light`
    if let Some(t) = arg_value(args, "--s2c-set-theme") {
        let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
        if !tray.is_null() {
            let w: WPARAM = if t.eq_ignore_ascii_case("dark") { 1 } else { 0 };
            let _ = unsafe { SendMessageW(tray, WM_APP_S2C_TOGGLE_THEME, w, 0) };
            return Some(std::process::ExitCode::SUCCESS);
        }
    }

    // 6. `--s2c-refresh-desktop`
    if args.iter().any(|a| a == "--s2c-refresh-desktop") {
        let tray = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
        if !tray.is_null() {
            let _ = unsafe { SendMessageW(tray, WM_APP_S2C_REFRESH_DESKTOP, 0, 0) };
            return Some(std::process::ExitCode::SUCCESS);
        }
    }

    // 7. `--s2c-shell-probe [--out <file>]`
    if args.iter().any(|a| a == "--s2c-shell-probe") {
        // SAFETY: read-only observation of USER32's optional shell broker.
        let shell_hwnd = unsafe { GetShellWindow() };
        let shell_pid = foreground::window(shell_hwnd).map_or(0, |w| w.pid);
        let capture = shell_surface::snapshot();
        let tray_hwnd = capture.tray.hwnd as HWND;
        let owner = start_window_ownership(capture.desktop.pid, capture.tray.pid, capture.menu.pid);
        let same_thread = start_window_ownership(capture.desktop.tid, capture.tray.tid, capture.menu.tid);
        let mut count = 0usize;
        // A hung tray must not hang its own diagnostic.
        let tray_icons = if !tray_hwnd.is_null()
            // SAFETY: the result buffer is writable for the entire synchronous call.
            && unsafe {
                SendMessageTimeoutW(
                    tray_hwnd, WM_APP_S2C_PROBE_TRAY_COUNT, 0, 0, SMTO_ABORTIFHUNG, 1000, &mut count,
                )
            } != 0
        {
            count as isize
        } else {
            -1
        };
        let mut wa = RECT::default();
        // SAFETY: SPI_GETWORKAREA expects a writable RECT.
        let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) };
        let report = format!(
            "S2C_SHELL_PROBE shell_hwnd={} shell_pid={} progman_hwnd={} tray_hwnd={} tray_pid={} tray_icons={} workarea=({},{},{},{}) start_hwnd={} start_pid={} start_visible={} start_integrated={owner} progman_pid={} progman_tid={} tray_tid={} start_tid={} same_thread={same_thread} foreground_hwnd={} focus_hwnd={} start_focused={} progman_count={} tray_count={} start_count={}\n",
            shell_hwnd as usize,
            shell_pid,
            capture.desktop.hwnd,
            tray_hwnd as usize,
            capture.tray.pid,
            tray_icons,
            wa.left,
            wa.top,
            wa.right,
            wa.bottom,
            capture.menu.hwnd, capture.menu.pid, capture.menu_visible,
            capture.desktop.pid, capture.desktop.tid, capture.tray.tid, capture.menu.tid,
            capture.foreground, capture.focus, capture.menu_focused, capture.desktops,
            capture.trays, capture.menus,
        );
        write_or_print(args, &report);
        return Some(std::process::ExitCode::SUCCESS);
    }

    // 8. `--s2c-probe-immersive [--out <file>]`
    if args.iter().any(|a| a == "--s2c-probe-immersive") {
        let com = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED
                    | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
            )
        };
        let hr = immersive::probe_immersive_shell_com();
        if com.is_ok() {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
        let report = format!(
            "S2C_IMMERSIVE_PROBE CLSID_ImmersiveShell_HR=0x{:08X} ok={}\n",
            hr as u32,
            hr >= 0
        );
        write_or_print(args, &report);
        return Some(if hr >= 0 {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        });
    }

    // 9. `--s2c-win32-fallback [--selftest [--out <file>]] [path]`
    if args.iter().any(|a| a == "--s2c-win32-fallback") {
        force_win32_fallback();
        if args
            .iter()
            .any(|a| a == "--selftest" || a == "--s2c-selftest")
        {
            let report = fallback_explorer::selftest_report();
            write_or_print(args, &report);
            return Some(std::process::ExitCode::SUCCESS);
        }
        // Tier-2 `--s2c-fm-worker --s2c-win32-fallback` proceeds into `app_main` so it binds
        // the `instance::listen()` IPC pipe and reuses windows across subsequent launches.
        if !args.iter().any(|a| a == "--s2c-fm-worker") {
            let is_bg = args.iter().any(|a| {
                a.eq_ignore_ascii_case("--background")
                    || a.eq_ignore_ascii_case("-embedding")
                    || a.eq_ignore_ascii_case("/embedding")
            });
            let opt_path = fallback_cli_path_arg(args);
            let shell_already_up =
                winlogon::is_desktop_shell_running() || !unsafe { GetShellWindow() }.is_null();
            if !is_bg && (opt_path.is_some() || shell_already_up) {
                let code = fallback_explorer::run_modal(opt_path, None);
                return Some(if code == 0 {
                    std::process::ExitCode::SUCCESS
                } else {
                    std::process::ExitCode::FAILURE
                });
            }
        }
    }

    None
}

fn fallback_cli_path_arg(args: &[String]) -> Option<PathBuf> {
    let mut skip_next = false;
    for arg in args.iter().skip(1) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "--out" || arg == "--theme" || arg == "--stay-open" {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--") {
            continue;
        }
        if !arg.trim().is_empty() {
            return Some(PathBuf::from(arg.trim().trim_matches('"')));
        }
    }
    None
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn write_or_print(args: &[String], text: &str) {
    if let Some(out) = arg_value(args, "--out") {
        let _ = std::fs::write(out, text);
    } else {
        print!("{text}");
    }
}

/// Attempts to claim Tier-1 Desktop Shell ownership when `explorer.exe` is started with no folder/page args.
/// Returns `Some(guard)` if this process should run as the pure-Win32 GDI Tier-1 Desktop Shell!
pub fn try_claim_desktop_shell(has_explicit_args: bool) -> Option<winlogon::ShellMutexGuard> {
    if has_explicit_args {
        return None;
    }
    let guard = winlogon::try_acquire_shell_mutex()?;
    SHELL_OWNER.store(true, Ordering::Release);
    Some(guard)
}

unsafe extern "system" fn fm_supervisor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if msg == WM_COPYDATA && l != 0 {
        let cds = unsafe { &*(l as *const COPYDATASTRUCT) };
        if cds.dw_data == S2C_FM_LAUNCH_COPYDATA_MAGIC
            && !cds.lp_data.is_null()
            && cds.cb_data <= 65_536
        {
            let bytes =
                unsafe { std::slice::from_raw_parts(cds.lp_data.cast::<u8>(), cds.cb_data as usize) };
            if let Some(spec) = decode_fm_launch_spec(bytes) {
                dispatch_fm_spec_async(spec);
                return 1;
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn create_fm_supervisor_message_window() -> HWND {
    let cls = wide(S2C_FM_SUPERVISOR_CLASS);
    let hinst = unsafe { GetModuleHandleW(null()) };
    let wc = WNDCLASSEXW {
        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfn_wnd_proc: Some(fm_supervisor_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: null_mut(),
        h_cursor: null_mut(),
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: null_mut(),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            wide("").as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            hinst,
            null_mut(),
        );
        if !hwnd.is_null() && ffi::current_process_elevation() == Some(false) {
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, null_mut());
        }
        hwnd
    }
}

/// Runs the immortal Tier-1 pure-Win32 GDI Desktop Shell main process (`Progman` + `Shell_TrayWnd` +
/// 1:1 Argus Dual-Column Start Menu + Tray Flyouts + `ShellAppRuntime` hidden hosting + Win+E hotkey).
///
/// Strictly NEVER initializes GPUI, DXGI, Direct3D 11, DirectComposition, or `resident::enter`!
/// Holds `Local\ExplorerIsShellMutex` and `Local\S2CShellOwnerPid_<PID>` until graceful `0x05B4`
/// (`wParam == 0`) shutdown.
pub fn run_tier1_desktop_shell(guard: winlogon::ShellMutexGuard) {
    let _guard = guard;
    let qos_ok = ffi::enforce_tier1_shell_qos();
    crate::crashlog::init();
    log::info!("s2c-shell: build={} source={}", env!("S2C_WINDOWS_BUILD"), env!("ARKE_COMMIT"));
    log::info!("s2c-shell: installed={} coexisting={} image={}",
        installation::is_installed(), installation::coexisting(), installation::shell_icon());
    session_lifecycle::enter();
    environment::initialize();
    rust_i18n::set_locale(&crate::platform::sys::ui_locale());
    log::info!(
        "s2c-shell: Tier-1 pure-Win32 GDI desktop shell started (pid={}, qos_enforced={qos_ok}, zero_dx=true)",
        std::process::id()
    );

    taskbar::register_shell_chords();
    start_keys::register();
    factory::set_explorer_server_mode(3);
    // Permanently register pure-MTA COM `S2C_CLSID` (`{7E4B9A10-3C2D-4F58-9B1A-2D8E6F0C4A91}`)
    // in Tier-1 (zero DirectX, zero GPUI) so DelegateExecute folder opens immediately after
    // boot or in Safe Mode / pure-Win32 mode never hit `E_FAIL` and dispatch cleanly to Tier-2!
    let _ = crate::platform::takeover::serve();

    let com = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED
                | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE,
        )
    };

    // ShellAppRuntime needs the first opportunity to publish ImmersiveShell.
    // Publishing our Progman first broke both native settings and AppX activation
    // on cold logon. Bound the wait so a damaged runtime cannot block Winlogon.
    let before = std::time::Instant::now();
    let immersive_hr = immersive::prepare_before_desktop();
    log::info!(
        "s2c-shell: pre-desktop immersive runtime hr=0x{:08X} elapsed_ms={}",
        immersive_hr as u32, before.elapsed().as_millis()
    );
    let elapsed = || before.elapsed().as_millis();
    wallpaper_com::start_desktop_wallpaper_com_server();
    let h_sup = create_fm_supervisor_message_window();
    log::info!("s2c-boot: supervisor elapsed_ms={}", elapsed());
    let h_desk = desktop::create_desktop_window();
    let mut owner_retry = startup_gate::PendingOwner::before_check();
    desktop_actor::initialize();
    if owner_retry.is_some() && desktop_actor::eligible() {
        owner_retry = None;
    }
    log::info!("s2c-boot: desktop elapsed_ms={}", elapsed());
    let h_tray = taskbar::create_taskbar_window();
    session_lifecycle::observe(h_tray);
    log::info!("s2c-boot: taskbar elapsed_ms={} immersive_hr=0x{:08X}",
        elapsed(), immersive::last_start_hr() as u32);
    log::info!(
        "s2c-shell: Tier-1 GDI windows ready (desk=0x{:X}, tray=0x{:X}, sup=0x{:X})",
        h_desk as usize,
        h_tray as usize,
        h_sup as usize
    );
    ffi::sync_uxtheme_menu_mode(h_desk, !ffi::is_light_apps_theme());
    start_menu::prime_vitals();
    winlogon::signal_winlogon_ready();
    winlogon::broadcast_taskbar_created();
    taskbar::reassert_taskman_ownership();
    winlogon::run_session_startup_once();
    let package_subscription = package_events::observe();
    package_events::prepare_local_pinyin();
    // Settings search uses the preselected 29716 catalog on first use.
    log::info!("s2c-boot: message loop elapsed_ms={} immersive_hr=0x{:08X}",
        elapsed(), immersive::last_start_hr() as u32);

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        if owner_retry.is_some()
            && msg.message == ffi::WM_TIMER
            && !h_tray.is_null()
            && msg.hwnd == h_tray
            && startup_gate::PendingOwner::take_ready(&mut owner_retry)
            && is_shell_owner()
            && !is_quitting()
            && installation::native_desktop()
        {
            // Re-run the original full check exactly once. Do not repeat
            // logon, autoruns, RunOnce, consent or readiness notifications.
            log::info!("s2c-shell: OOBE complete, rechecking interactive owner");
            desktop_actor::initialize();
            if desktop_actor::eligible() {
                taskbar::refresh_logo_registration(h_tray);
                package_events::prepare_local_pinyin();
            }
        }
        taskbar::route_thread_hotkey(&mut msg, h_tray);
        let dispatched = std::time::Instant::now();
        unsafe {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
        if dispatched.elapsed().as_millis() >= 750 {
            log::warn!("s2c-shell: slow dispatch hwnd={:#x} message={:#x} elapsed_ms={}",
                msg.hwnd as usize,msg.message,dispatched.elapsed().as_millis());
        }
    }

    log::info!("s2c-desktop: loop ended message={:#x} quit_requested={}", msg.message, is_quitting());
    session_lifecycle::release(h_tray);
    let _ = crate::crashlog::flush(Duration::from_millis(100));
    drop(package_subscription);
    if !h_sup.is_null() {
        unsafe {
            let _ = DestroyWindow(h_sup);
        }
    }
    flyouts::destroy();
    start_menu::destroy();
    taskbar::destroy_taskbar();
    desktop::destroy_desktop();

    if com.is_ok() {
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
}

/// Configures the Tier-2 `--s2c-fm-worker` process's render backend BEFORE GPUI `application()` starts.
pub fn configure_fm_worker_process(args: &Args) -> RenderBackend {
    environment::initialize();
    if args.simulate_dx_fail {
        gpui_windows::set_simulate_dx_fail(true);
    }
    if is_safe_mode() || is_win32_fallback_forced() {
        force_win32_fallback();
        return RenderBackend::Win32;
    }
    if args.force_warp {
        gpui_windows::set_force_warp(true);
        return RenderBackend::Warp;
    }
    let backend = gpu_probe::resolve_render_backend(None, args.simulate_dx_fail);
    match backend {
        RenderBackend::Hardware => {}
        RenderBackend::Warp => gpui_windows::set_force_warp(true),
        RenderBackend::Win32 => force_win32_fallback(),
    }
    backend
}

pub fn is_hw_only_fail_simulated() -> bool {
    gpu_probe::parse_force_directive(gpu_probe::current_force_env().as_deref(), false)
        == Some(gpu_probe::ForceDirective::SimulateHwFail)
}

/// Builds the command-line arguments for spawning a Tier-2 `explorer.exe --s2c-fm-worker` process.
pub fn build_fm_worker_args(spec: &FmLaunchSpec, backend: RenderBackend) -> Vec<String> {
    let mut out = vec!["--s2c-fm-worker".to_owned()];
    match backend {
        RenderBackend::Hardware => {}
        RenderBackend::Warp => out.push("--s2c-force-warp".to_owned()),
        RenderBackend::Win32 => out.push("--s2c-win32-fallback".to_owned()),
    }
    if spec.simulate_dx_fail && backend != RenderBackend::Win32 {
        out.push("--s2c-simulate-dx-fail".to_owned());
    }
    if spec.background {
        out.push("--background".to_owned());
    }
    if spec.new_window {
        out.push("--new-window".to_owned());
    }
    if let Some(ref query) = spec.search {
        out.push("--search".to_owned());
        out.push(query.clone());
    } else if let Some(ref sel) = spec.select {
        out.push(format!("/select,{}", sel.display()));
    } else if let Some(page) = spec.page {
        match page {
            Page::Home => out.push("--s2c-this-pc".to_owned()),
            Page::RecycleBin => out.push("--s2c-recycle-bin".to_owned()),
        }
    } else if let Some(ref dir) = spec.path {
        out.push(dir.to_string_lossy().into_owned());
    }
    out
}

pub fn encode_fm_launch_spec(spec: &FmLaunchSpec) -> Vec<u8> {
    let mut fields: Vec<String> = Vec::with_capacity(9);
    fields.push("s2c_fm_v1".into());
    fields.push(
        spec.path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    fields.push(
        spec.select
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    fields.push(match spec.page {
        None => String::new(),
        Some(Page::Home) => "home".into(),
        Some(Page::RecycleBin) => "recycle".into(),
    });
    fields.push(spec.search.clone().unwrap_or_default());
    fields.push(if spec.new_window { "1" } else { "0" }.into());
    fields.push(if spec.background { "1" } else { "0" }.into());
    fields.push(spec.force_env.clone().unwrap_or_default());
    fields.push(if spec.simulate_dx_fail { "1" } else { "0" }.into());

    let mut bytes = Vec::new();
    for f in fields {
        bytes.extend_from_slice(f.as_bytes());
        bytes.push(0);
    }
    bytes
}

pub fn decode_fm_launch_spec(bytes: &[u8]) -> Option<FmLaunchSpec> {
    let mut it = bytes.split(|&b| b == 0);
    if std::str::from_utf8(it.next()?).ok()? != "s2c_fm_v1" {
        return None;
    }
    let next_str = |it: &mut std::slice::Split<'_, u8, _>| -> Option<String> {
        Some(std::str::from_utf8(it.next()?).ok()?.to_owned())
    };
    let path_s = next_str(&mut it)?;
    let sel_s = next_str(&mut it)?;
    let page_s = next_str(&mut it)?;
    let search_s = next_str(&mut it)?;
    let new_win_s = next_str(&mut it)?;
    let bg_s = next_str(&mut it)?;
    let env_s = next_str(&mut it)?;
    let sim_s = next_str(&mut it)?;

    Some(FmLaunchSpec {
        path: (!path_s.is_empty()).then(|| PathBuf::from(path_s)),
        select: (!sel_s.is_empty()).then(|| PathBuf::from(sel_s)),
        page: match page_s.as_str() {
            "home" => Some(Page::Home),
            "recycle" => Some(Page::RecycleBin),
            _ => None,
        },
        search: (!search_s.is_empty()).then_some(search_s),
        new_window: new_win_s == "1",
        background: bg_s == "1",
        force_env: (!env_s.is_empty()).then_some(env_s),
        simulate_dx_fail: sim_s == "1",
    })
}

fn spec_from_cli_args(args: &Args) -> FmLaunchSpec {
    let select = match (&args.path, &args.select) {
        (Some(folder), Some(item)) => Some(folder.join(item)),
        _ => None,
    };
    let mut page = args.page;
    if page.is_none()
        && args.path.is_none()
        && args.search.is_none()
        && !args.background
        && !args.embedding
    {
        page = Some(Page::Home);
    }
    FmLaunchSpec {
        path: args.path.clone(),
        select,
        page,
        search: args.search.clone(),
        new_window: args.new_window,
        background: args.background,
        force_env: gpu_probe::current_force_env(),
        simulate_dx_fail: args.simulate_dx_fail,
    }
}

fn try_deliver_to_live_worker(spec: &FmLaunchSpec) -> bool {
    if spec.simulate_dx_fail || spec.force_env.is_some() {
        if instance::resident_exists() {
            let _ = instance::send(&Request::Quit, Duration::from_secs(2));
            let deadline = Instant::now() + Duration::from_millis(800);
            while instance::resident_exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
        return false;
    }
    if spec.background {
        return instance::resident_exists();
    }
    let req = if let Some(ref text) = spec.search {
        Request::Search(text.clone())
    } else {
        Request::Open(OpenRequest {
            path: spec.path.clone(),
            bench: None,
            bench_out: None,
            launched_unix_ms: crate::open_request::unix_ms_now(),
            page: spec.page,
            new_window: spec.new_window,
        })
    };
    if instance::send(&req, instance::OPEN_TIMEOUT) == SendOutcome::Delivered {
        if let (Some(folder), Some(item)) = (&spec.path, &spec.select) {
            let _ = instance::send(
                &Request::Select {
                    folder: folder.clone(),
                    items: vec![item.clone()],
                },
                instance::OPEN_TIMEOUT,
            );
        }
        *LAST_FM_SPEC.lock() = Some(spec.clone());
        return true;
    }
    false
}

fn try_delegate_to_tier1_supervisor(spec: &FmLaunchSpec) -> bool {
    let cls = wide(S2C_FM_SUPERVISOR_CLASS);
    let hwnd = unsafe {
        ffi::FindWindowExW(HWND_MESSAGE, null_mut(), cls.as_ptr(), null())
    };
    if hwnd.is_null() {
        return false;
    }
    let payload = encode_fm_launch_spec(spec);
    let cds = COPYDATASTRUCT {
        dw_data: S2C_FM_LAUNCH_COPYDATA_MAGIC,
        cb_data: payload.len() as u32,
        lp_data: payload.as_ptr().cast(),
    };
    let mut res = 0usize;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            0,
            (&raw const cds) as LPARAM,
            SMTO_ABORTIFHUNG,
            2000,
            &mut res,
        )
    };
    ok != 0 && res == 1
}

fn build_fm_worker_command(spec: &FmLaunchSpec, backend: RenderBackend) -> Option<Command> {
    environment::before_launch();
    let exe = std::env::current_exe().ok()?;
    let mut cmd = Command::new(exe);
    for arg in build_fm_worker_args(spec, backend) {
        cmd.arg(arg);
    }
    if let Some(ref val) = spec.force_env {
        cmd.env(gpu_probe::ENV_FORCE_RENDER_BACKEND, val);
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    Some(cmd)
}

/// A user stop is final. Retry an unexplained startup failure in memory only.
/// Only the worker's own graphics failure protocol can change the saved backend.
fn next_backend(
    current: RenderBackend,
    failure: fm_recovery::Failure,
    overridden: bool,
) -> Option<RenderBackend> {
    let next = current.downgrade()?;
    match failure {
        fm_recovery::Failure::Stop => None,
        fm_recovery::Failure::Graphics if !overridden => {
            Some(gpu_probe::persist_downgraded_backend(current))
        }
        _ => Some(next),
    }
}

fn diagnostic_render_override(spec: &FmLaunchSpec) -> bool {
    spec.simulate_dx_fail || spec.force_env.is_some() || gpu_probe::current_force_env().is_some()
}

/// Lifetime supervisor for the desktop's file-manager child.
fn supervise_fm_worker_lifetime(initial_spec: FmLaunchSpec) {
    *LAST_FM_SPEC.lock() = Some(initial_spec.clone());
    if WORKER_SUPERVISOR_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        // A supervisor is already starting `--s2c-fm-worker`; wait briefly for its pipe and deliver.
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline && !is_quitting() {
            if instance::resident_exists() && try_deliver_to_live_worker(&initial_spec) {
                return;
            }
            std::thread::sleep(Duration::from_millis(35));
        }
        return;
    }

    let mut backend = if is_safe_mode() {
        RenderBackend::Win32
    } else {
        gpu_probe::resolve_render_backend(
            initial_spec.force_env.as_deref(),
            initial_spec.simulate_dx_fail,
        )
    };
    let mut consecutive_crashes = 0u32;

    loop {
        if is_quitting() {
            break;
        }
        let mut active_spec = LAST_FM_SPEC
            .lock()
            .clone()
            .unwrap_or_else(|| initial_spec.clone());
        if consecutive_crashes > 0 && active_spec.background {
            // If a background worker crashed after receiving an open request, restore Home/path visibly.
            if active_spec.path.is_none() && active_spec.page.is_none() {
                active_spec.page = Some(Page::Home);
            }
            active_spec.background = false;
        }

        let Some(mut cmd) = build_fm_worker_command(&active_spec, backend) else {
            break;
        };
        let started = Instant::now();
        let exit_code = match cmd.spawn() {
            Ok(mut child) => {
                fm_recovery::watching(child.id());
                let result = child.wait();
                fm_recovery::watching(0);
                match result {
                    Ok(status) => status.code(),
                    Err(err) => {
                        log::warn!("s2c-shell: file worker wait failed ({err})");
                        None
                    }
                }
            }
            Err(err) => {
                log::error!("s2c-shell: failed to spawn --s2c-fm-worker: {err}");
                break;
            }
        };

        if is_quitting() {
            break;
        }

        let elapsed = started.elapsed();
        let reason = fm_recovery::failure(exit_code, elapsed);
        log::info!(
            "s2c-shell: --s2c-fm-worker (backend={}) exit={exit_code:?} elapsed_ms={} action={reason:?}",
            backend.as_reg_str(), elapsed.as_millis()
        );
        if reason == fm_recovery::Failure::Stop {
            break;
        }
        consecutive_crashes += 1;
        let overridden = diagnostic_render_override(&initial_spec)
            || diagnostic_render_override(&active_spec);
        if let Some(next) = next_backend(backend, reason, overridden) {
            backend = next;
            continue;
        }
        log::warn!("s2c-shell: no lower file-worker backend available");
        break;
    }

    WORKER_SUPERVISOR_ACTIVE.store(false, Ordering::Release);
}

/// Standalone CLI startup supervisor used only when Tier-1 Desktop Shell's `S2C_FmSupervisorWnd`
/// is not present in the session: spawns `--s2c-fm-worker`, downgrading `Hardware -> Warp -> Win32`
/// if it crashes during startup, and returns once the worker pipe is up and stable.
fn spawn_fm_worker_from_standalone_cli(spec: &FmLaunchSpec) {
    let mut backend = if is_safe_mode() {
        RenderBackend::Win32
    } else {
        gpu_probe::resolve_render_backend(spec.force_env.as_deref(), spec.simulate_dx_fail)
    };
    for _attempt in 0..3 {
        let Some(mut cmd) = build_fm_worker_command(spec, backend) else {
            return;
        };
        let Ok(mut child) = cmd.spawn() else {
            return;
        };
        let started = Instant::now();
        let deadline = started + Duration::from_millis(2500);
        let mut reason = fm_recovery::Failure::Stop;
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return,
                Ok(Some(status)) => {
                    reason = fm_recovery::failure(status.code(), started.elapsed());
                    break;
                }
                Ok(None) => {
                    if instance::resident_exists() {
                        // Give DX window init 250ms more to confirm it didn't exit(2) right after pipe bind.
                        std::thread::sleep(Duration::from_millis(250));
                        if let Ok(Some(st)) = child.try_wait()
                            && !st.success()
                        {
                            reason = fm_recovery::failure(st.code(), started.elapsed());
                            break;
                        }
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(_) => return,
            }
        }
        let Some(next) = next_backend(backend, reason, diagnostic_render_override(spec)) else {
            return;
        };
        backend = next;
    }
}

// True means the dispatch thread owns this request. Never replay it.
fn dispatch_fm_spec_async(spec: FmLaunchSpec) -> bool {
    std::thread::Builder::new()
        .name("s2c-shell-dispatch".into())
        .spawn(move || {
            if try_deliver_to_live_worker(&spec) {
                return;
            }
            if is_shell_owner() {
                supervise_fm_worker_lifetime(spec);
            } else if try_delegate_to_tier1_supervisor(&spec) {
                let deadline = Instant::now() + Duration::from_secs(4);
                while !instance::resident_exists() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(25));
                }
            } else {
                spawn_fm_worker_from_standalone_cli(&spec);
            }
        })
        .is_ok()
}

fn dispatch_fm_spec_sync(spec: FmLaunchSpec) {
    if try_deliver_to_live_worker(&spec) {
        return;
    }
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
        return;
    }
    if try_delegate_to_tier1_supervisor(&spec) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while !instance::resident_exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(25));
        }
        return;
    }
    spawn_fm_worker_from_standalone_cli(&spec);
}

/// Dispatches an external CLI `explorer.exe [args]` launch to a live or newly spawned Tier-2
/// `explorer.exe --s2c-fm-worker` process.
pub(crate) fn dispatch_cli_args_to_fm_worker(args: &Args) {
    let spec = spec_from_cli_args(args);
    dispatch_fm_spec_sync(spec);
}

/// Ensures a background Tier-2 `--s2c-fm-worker --background` is running to service COM `-Embedding`
/// folder activations without loading DirectX in the `-Embedding` forwarder process.
pub fn ensure_background_fm_worker() {
    if instance::resident_exists() {
        return;
    }
    let spec = FmLaunchSpec {
        background: true,
        force_env: gpu_probe::current_force_env(),
        ..FmLaunchSpec::default()
    };
    dispatch_fm_spec_sync(spec);
}

pub fn try_claim_com_mta_server() -> bool {
    COM_MTA_SERVER_CLAIMED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

pub(crate) fn dispatch_folder_com_open(path: Option<PathBuf>, page: Option<Page>) {
    let spec = FmLaunchSpec {
        path,
        page,
        ..FmLaunchSpec::default()
    };
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
    } else {
        dispatch_fm_spec_sync(spec);
    }
}

pub(crate) fn dispatch_folder_com_select(folder: PathBuf, items: Vec<PathBuf>) {
    if let Some(first) = items.first().cloned() {
        open_arke_select(folder, first);
    } else {
        open_arke_path(folder);
    }
}

pub fn open_arke_home() {
    let spec = FmLaunchSpec {
        page: Some(Page::Home),
        ..FmLaunchSpec::default()
    };
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
    } else {
        dispatch_fm_spec_sync(spec);
    }
}

pub fn open_arke_recycle_bin() {
    let spec = FmLaunchSpec {
        page: Some(Page::RecycleBin),
        ..FmLaunchSpec::default()
    };
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
    } else {
        dispatch_fm_spec_sync(spec);
    }
}

pub fn open_arke_path(path: PathBuf) {
    let spec = FmLaunchSpec {
        path: Some(path),
        ..FmLaunchSpec::default()
    };
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
    } else {
        dispatch_fm_spec_sync(spec);
    }
}

pub fn open_arke_select(folder: PathBuf, item: PathBuf) {
    let spec = FmLaunchSpec {
        path: Some(folder),
        select: Some(item),
        ..FmLaunchSpec::default()
    };
    if is_shell_owner() {
        dispatch_fm_spec_async(spec);
    } else {
        dispatch_fm_spec_sync(spec);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VirtualRoute {
    /// Resolved to a real filesystem directory for Arke to open directly.
    Folder(PathBuf),
    /// Handled by launching a native Win32 applet / settings URI / in-process page.
    Handled,
    /// No supported target was bound. Callers must not re-submit it to explorer.exe.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum VirtualAction {
    Folder(PathBuf),
    OpenHome,
    OpenRecycleBin,
    AppsFolder,
    ActivatePackage(String),
    Launch { app: String, args: String },
    Blocked,
}

fn classify_virtual_target(target: &str) -> VirtualAction {
    let trimmed = target.trim().trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();

    if matches!(
        lower.as_str(),
        "shell:appsfolder"
            | "shell:::{4234d49b-0245-4df3-b780-3893943456e1}"
            | "::{4234d49b-0245-4df3-b780-3893943456e1}"
    ) {
        return VirtualAction::AppsFolder;
    }
    if lower.starts_with(r"shell:appsfolder\") {
        return if activation::package_id(std::path::Path::new(trimmed)).is_some() {
            VirtualAction::ActivatePackage(trimmed.to_owned())
        } else {
            VirtualAction::Blocked
        };
    }
    if lower.starts_with("ms-settings:") {
        if let Some(managed) = control_route::managed_settings(target) {
            return managed;
        }
        return VirtualAction::Launch {
            app: trimmed.to_owned(),
            args: String::new(),
        };
    }

    // "此电脑" / MyComputerFolder
    if lower.contains("20d04fe0-3aea-1069-a2d8-08002b30309d")
        || lower.contains("mycomputerfolder")
        || lower == "shell:thispc"
        || lower == "shell:thispcdesktopfolder"
    {
        return VirtualAction::OpenHome;
    }

    // "回收站" / RecycleBinFolder
    if lower.contains("645ff040-5081-101b-9f08-00aa002f954e")
        || lower.contains("recyclebinfolder")
    {
        return VirtualAction::OpenRecycleBin;
    }

    let userprofile =
        std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Administrator".into());

    // User profile / UsersFilesFolder
    if lower.contains("59031a47-3f72-44a7-89c5-5595fe6b30ee")
        || lower.contains("usersfilesfolder")
        || lower == "shell:profile"
    {
        return VirtualAction::Folder(PathBuf::from(userprofile));
    }

    if let Some(route) = control_route::route(trimmed) {
        return route;
    }
    // Specific Control Panel sub-applets MUST be matched BEFORE generic Control Panel CLSIDs
    // (`::{26EE0668-...}\0\::{A8A91A66-...}`) so Printers/Devices routes to `ms-settings:bluetooth`
    // and never triggers `shell:::{A8A91A66-...}` `"没有注册类"`!
    if lower.contains("2227a280-3aea-1069-a2de-08002b30309d")
        || lower.contains("a8a91a66-3a7d-4424-8d24-04e180695c7a")
        || lower.contains("printersfolder")
    {
        return VirtualAction::Launch {
            app: "ms-settings:bluetooth".into(),
            args: String::new(),
        };
    }
    if lower.contains("5ea4f148-308c-46d7-98a9-49041b1dd468")
        || lower.contains("mobilitycenter")
    {
        return VirtualAction::Launch {
            app: r"C:\Windows\System32\mblctr.exe".into(),
            args: "/open".into(),
        };
    }
    if lower.contains("7007acc7-3202-11d1-aad2-00805fc1270e")
        || lower.contains("connectionsfolder")
    {
        return VirtualAction::Launch {
            app: "control.exe".into(),
            args: "ncpa.cpl".into(),
        };
    }
    if lower.contains("26ee0668-a00a-44d7-9371-beb064c98683")
        || lower.contains("21ec2020-3aea-1069-a2dd-08002b30309d")
        || lower.contains("controlpanel")
    {
        return control_route::home();
    }

    if let Some(rest) = lower.strip_prefix("shell:") {
        let appdata =
            std::env::var("APPDATA").unwrap_or_else(|_| format!(r"{userprofile}\AppData\Roaming"));
        let local = std::env::var("LOCALAPPDATA")
            .unwrap_or_else(|_| format!(r"{userprofile}\AppData\Local"));
        let progdata = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
        let public_dir = std::env::var("PUBLIC").unwrap_or_else(|_| r"C:\Users\Public".into());
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let progfiles =
            std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let progfiles_x86 =
            std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());

        let mapped = match rest.trim() {
            "profile" | "usersfilesfolder" => Some(PathBuf::from(&userprofile)),
            "desktop" => Some(PathBuf::from(format!(r"{userprofile}\Desktop"))),
            "common desktop" => Some(PathBuf::from(format!(r"{public_dir}\Desktop"))),
            "documents" | "personal" => Some(PathBuf::from(format!(r"{userprofile}\Documents"))),
            "common documents" => Some(PathBuf::from(format!(r"{public_dir}\Documents"))),
            "downloads" => Some(PathBuf::from(format!(r"{userprofile}\Downloads"))),
            "my pictures" | "pictures" => Some(PathBuf::from(format!(r"{userprofile}\Pictures"))),
            "my music" | "music" => Some(PathBuf::from(format!(r"{userprofile}\Music"))),
            "my video" | "videos" => Some(PathBuf::from(format!(r"{userprofile}\Videos"))),
            "savedgames" | "saved games" => {
                Some(PathBuf::from(format!(r"{userprofile}\Saved Games")))
            }
            "startup" => Some(PathBuf::from(format!(
                r"{appdata}\Microsoft\Windows\Start Menu\Programs\Startup"
            ))),
            "common startup" => Some(PathBuf::from(format!(
                r"{progdata}\Microsoft\Windows\Start Menu\Programs\Startup"
            ))),
            "programs" => Some(PathBuf::from(format!(
                r"{appdata}\Microsoft\Windows\Start Menu\Programs"
            ))),
            "common programs" => Some(PathBuf::from(format!(
                r"{progdata}\Microsoft\Windows\Start Menu\Programs"
            ))),
            "start menu" => Some(PathBuf::from(format!(
                r"{appdata}\Microsoft\Windows\Start Menu"
            ))),
            "common start menu" => Some(PathBuf::from(format!(
                r"{progdata}\Microsoft\Windows\Start Menu"
            ))),
            "administrative tools" => Some(PathBuf::from(format!(
                r"{appdata}\Microsoft\Windows\Start Menu\Programs\Administrative Tools"
            ))),
            "common administrative tools" => Some(PathBuf::from(format!(
                r"{progdata}\Microsoft\Windows\Start Menu\Programs\Administrative Tools"
            ))),
            "appdata" => Some(PathBuf::from(appdata)),
            "local appdata" | "localappdata" => Some(PathBuf::from(&local)),
            "cache" => Some(PathBuf::from(format!(
                r"{local}\Microsoft\Windows\INetCache"
            ))),
            "sendto" => Some(PathBuf::from(format!(r"{appdata}\Microsoft\Windows\SendTo"))),
            "recent" => Some(PathBuf::from(format!(r"{appdata}\Microsoft\Windows\Recent"))),
            "programfiles" | "program files" => Some(PathBuf::from(progfiles)),
            "programfilesx86" | "program files x86" => Some(PathBuf::from(progfiles_x86)),
            "windows" => Some(PathBuf::from(&sysroot)),
            "system" => Some(PathBuf::from(format!(r"{sysroot}\System32"))),
            "systemx86" => {
                let wow = PathBuf::from(format!(r"{sysroot}\SysWOW64"));
                if wow.exists() {
                    Some(wow)
                } else {
                    Some(PathBuf::from(format!(r"{sysroot}\System32")))
                }
            }
            _ => None,
        };
        if let Some(dir) = mapped {
            return VirtualAction::Folder(dir);
        }
    }

    // Never recursively spawn C:\Windows\explorer.exe on unhandled `shell:` / `::` targets.
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return VirtualAction::Launch {
            app: trimmed.to_owned(),
            args: String::new(),
        };
    }
    VirtualAction::Blocked
}

/// Resolves virtual shell namespaces (`shell:startup`, `shell:::{CLSID}`, `ms-settings:*`,
/// Control Panel, etc.) without recursively spawning `C:\Windows\explorer.exe` or triggering
/// `"没有注册类"` (`REGDB_E_CLASSNOTREG`).
pub fn resolve_virtual_target(target: &str) -> VirtualRoute {
    match classify_virtual_target(target) {
        VirtualAction::Folder(dir) => VirtualRoute::Folder(dir),
        VirtualAction::OpenHome => {
            open_arke_home();
            VirtualRoute::Handled
        }
        VirtualAction::OpenRecycleBin => {
            open_arke_recycle_bin();
            VirtualRoute::Handled
        }
        VirtualAction::Launch { app, args } => {
            ffi::shell_launch(&app, &args);
            VirtualRoute::Handled
        }
        VirtualAction::AppsFolder => {
            let target = "shell:AppsFolder";
            if matches!(crate::open_request::hand_back(target), arke_core::takeover::Repeat::Go)
                && crate::platform::windows::open_in_explorer(target)
            {
                VirtualRoute::Handled
            } else {
                log::warn!("folder COM: native AppsFolder binding unavailable");
                VirtualRoute::Failed
            }
        }
        VirtualAction::ActivatePackage(target) => {
            if activation::launch_package(&target) == Some(true) {
                VirtualRoute::Handled
            } else {
                VirtualRoute::Failed
            }
        }
        VirtualAction::Blocked => VirtualRoute::Failed,
    }
}

pub fn request_shell_quit() {
    if SHELL_QUITTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("s2c-shell-quit".into())
        .spawn(|| {
            let _ = instance::send(&Request::Quit, Duration::from_secs(2));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the matching in-place Argus PE"]
    fn verify_in_place_manager_resource_and_reject_native_task_manager() {
        let path = std::path::PathBuf::from(std::env::var_os("S2C_QA_INPLACE_ARGUS").unwrap());
        assert!(installation::local_file(&path));
        assert!(installation::argus_identity(&path, "Taskmgr.exe").is_some());
        assert!(installation::argus_identity(&path, "argus.exe").is_none());
        let native = std::path::PathBuf::from(session::system_directory().unwrap()).join("Taskmgr.exe");
        assert!(installation::local_file(&native));
        assert!(installation::argus_identity(&native, "Taskmgr.exe").is_none());
    }

    #[test]
    fn menu_probe_requires_all_three_observed_owners() {
        assert_eq!(start_window_ownership(0, 0, 0), "unobserved");
        assert_eq!(start_window_ownership(20, 20, 0), "unobserved");
        assert_eq!(start_window_ownership(20, 20, 40), "false");
        assert_eq!(start_window_ownership(20, 30, 20), "false");
        assert_eq!(start_window_ownership(20, 20, 20), "true");
    }

    #[test]
    fn start_menu_anchor_and_selftest_are_valid() {
        let (x, y, w, h) = start_menu::compute_anchor(96);
        assert_eq!((w, h), (464, 456));
        assert!(x >= 0 && y >= 0);
        let rep = start_menu::selftest_report();
        assert!(rep.contains("scope=default_menu"));
        assert!(rep.contains("pinned=8"));
    }

    #[test]
    fn parses_all_explorer_factory_clsids() {
        for clsid in [
            "{5BD95610-9434-43C2-886C-57852CC8A120}",
            "{75dff2b7-6936-4c06-a8bb-676a7b00b24b}",
            "{ceff45ee-c862-41de-aee2-a022c81eda92}",
            "{682159d9-c321-47ca-b3f1-30e36b2ec8b9}",
        ] {
            let args = vec![
                "C:\\Windows\\explorer.exe".to_owned(),
                format!("/factory,{clsid}"),
                "-Embedding".to_owned(),
            ];
            assert!(factory::parse_factory_clsid(&args).is_some());
        }
    }

    #[test]
    fn virtual_apps_folder_distinguishes_root_activations_and_unknown_names() {
        for target in ["shell:AppsFolder", "shell:::{4234D49B-0245-4DF3-B780-3893943456E1}"] {
            assert_eq!(classify_virtual_target(target), VirtualAction::AppsFolder);
        }
        let app = r"shell:AppsFolder\Microsoft.WindowsStore_8wekyb3d8bbwe!App";
        assert_eq!(classify_virtual_target(app), VirtualAction::ActivatePackage(app.into()));
        for target in [r"shell:AppsFolder\..\explorer.exe", r"shell:AppsFolder\unknown",
            "shell:NotAnActualWindowsFolder"] {
            assert_eq!(classify_virtual_target(target), VirtualAction::Blocked);
        }
    }

    #[test]
    fn virtual_target_routes_eliminate_class_not_registered() {
        assert_eq!(
            classify_virtual_target("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
            VirtualAction::OpenHome
        );
        assert_eq!(
            classify_virtual_target("shell:MyComputerFolder"),
            VirtualAction::OpenHome
        );
        assert_eq!(
            classify_virtual_target("::{645FF040-5081-101B-9F08-00AA002F954E}"),
            VirtualAction::OpenRecycleBin
        );
        assert_eq!(
            classify_virtual_target("shell:RecycleBinFolder"),
            VirtualAction::OpenRecycleBin
        );
        assert!(matches!(
            classify_virtual_target("::{59031A47-3F72-44A7-89C5-5595FE6B30EE}"),
            VirtualAction::Folder(_)
        ));
        assert!(matches!(
            classify_virtual_target("shell:UsersFilesFolder"),
            VirtualAction::Folder(_)
        ));
        assert!(matches!(
            classify_virtual_target("shell:profile"),
            VirtualAction::Folder(_)
        ));
        assert_eq!(
            classify_virtual_target(
                r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::{A8A91A66-3A7D-4424-8D24-04E180695C7A}"
            ),
            VirtualAction::Launch {
                app: "ms-settings:bluetooth".into(),
                args: String::new(),
            }
        );
        assert_eq!(
            classify_virtual_target("shell:PrintersFolder"),
            VirtualAction::Launch {
                app: "ms-settings:bluetooth".into(),
                args: String::new(),
            }
        );
        assert_eq!(
            classify_virtual_target("ms-settings:display"),
            control_route::managed_settings("ms-settings:display").unwrap_or_else(|| {
                VirtualAction::Launch {
                    app: "ms-settings:display".into(),
                    args: String::new(),
                }
            })
        );
        for name in [
            "shell:programfiles",
            "shell:programfilesx86",
            "shell:system",
            "shell:systemx86",
            "shell:windows",
            "shell:common desktop",
            "shell:common documents",
            "shell:administrative tools",
            "shell:common administrative tools",
            "shell:savedgames",
            "shell:cache",
        ] {
            assert!(
                matches!(classify_virtual_target(name), VirtualAction::Folder(_)),
                "expected Folder route for {name}"
            );
        }
    }

    #[test]
    fn fm_launch_spec_codec_and_worker_args_roundtrip() {
        let spec = FmLaunchSpec {
            path: Some(PathBuf::from(r"C:\Windows\System32")),
            select: Some(PathBuf::from(r"C:\Windows\System32\notepad.exe")),
            page: None,
            search: None,
            new_window: true,
            background: false,
            force_env: Some("warp".into()),
            simulate_dx_fail: true,
        };
        let wire = encode_fm_launch_spec(&spec);
        let decoded = decode_fm_launch_spec(&wire).unwrap();
        assert_eq!(decoded, spec);

        let hw_args = build_fm_worker_args(&spec, RenderBackend::Hardware);
        assert!(hw_args.contains(&"--s2c-fm-worker".to_owned()));
        assert!(hw_args.contains(&"--s2c-simulate-dx-fail".to_owned()));
        assert!(hw_args.contains(&"/select,C:\\Windows\\System32\\notepad.exe".to_owned()));
        assert!(!hw_args.contains(&"--s2c-win32-fallback".to_owned()));

        let warp_args = build_fm_worker_args(&spec, RenderBackend::Warp);
        assert!(warp_args.contains(&"--s2c-force-warp".to_owned()));

        let win32_args = build_fm_worker_args(&spec, RenderBackend::Win32);
        assert!(win32_args.contains(&"--s2c-win32-fallback".to_owned()));
        assert!(!win32_args.contains(&"--s2c-simulate-dx-fail".to_owned()));

        assert_eq!(
            winlogon::owner_pid_mutex_name(4242),
            r"Local\S2CShellOwnerPid_4242"
        );
    }
}
