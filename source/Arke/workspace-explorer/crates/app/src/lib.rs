//! Arke: a file explorer for Windows that never hangs.
//!
//! Usage:
//!   arke [path]
//!   arke --new-window [path]    a window of its own even when Settings › "Single window" is on
//!   arke <path> --bench startup|scroll|scroll-grid [--bench-out file]
//!   arke --bench index [--bench-out file]   build the search index headless, report time and
//!                                           memory (see `bench_index.rs`)
//!   arke [folder] --bench list [--bench-out file]   list and sort 100,000 items headless
//!                                           (see `bench_list.rs`)
//!   arke --check-listing <folder> [--out file]   (Windows) compare how Arke lists every folder
//!                                           below it with how std does (see `check_listing.rs`)
//!   arke --no-resident [path]   don't use or become the resident process
//!   arke --quit                 quit the resident process
//!   arke --api <json>           an integration API request; prints the JSON reply (see `api.rs`
//!                               and `docs/integration.md`)
//!   arke --home                 what Win+E runs while "Open folders in Arke" is on: opens a window
//!                               like starting Arke (Settings › "New windows open to")
//!   arke --search <text>        a new window searching the whole computer for <text>
//!   arke --restore-explorer     undo the folder handler registration and turn the setting off
//!   arke --uninstall [--keep-settings] [--quiet] [--dry-run]
//!                               remove Arke from this PC (see `uninstall.rs`)
//!   arke --shell-host           (internal) hidden context menu process, see `shell_host.rs`
//!   arke --thumb-host           (internal) hidden video thumbnail process, see `thumb_host.rs`
//!   arke --video-host           (internal) hidden process playing Quick Look's videos, see `video_host.rs`
//!   arke --phone-host           (internal) hidden process reaching phones and other portable
//!                               devices, see `phone_host.rs`
//!   arke --pick-file            (internal) one file dialog for Settings, see `platform/src/windows/picker.rs`
//!   arke --admin-helper         (internal, Linux, started by pkexec as root) runs one operation as
//!                               administrator, see `platform/linux/admin.rs`
//!   arke --polkit-policy        (Linux) prints the polkit action the packages install for it
//!   arke -Embedding             (internal) COM starts Arke for the folder verbs, see
//!                               `platform/windows/folder_com.rs`
//!   arke --com-check            (internal) whether COM reaches that class
//!   arke --register-elevated "<exe>" / --unregister-elevated "<exe>"
//!                               (internal, run as administrator) that class for programs running
//!                               as administrator, see `platform/windows/machine_class.rs`
//!
//! With `ARKE_OLD_LISTING=1` in the environment folders are listed the way they were before 0.14
//! (`arke_core::fs::old_listing`), for a PC where the new way goes wrong.
//!
//! By default the first Arke stays in the background after its last window closes, so later
//! launches only open a window without reinitializing the GPU. See `instance.rs`.

// Tests may unwrap and panic.
#![cfg_attr(
    test,
    expect(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::unwrap_in_result,
        clippy::panic,
        reason = "a failing test should stop right there"
    )
)]

// First, so the `tn!` macro is visible in every module below.
#[macro_use]
mod plural;

// The design system and widgets live in arke-ui; they keep their paths here (`crate::theme`).
use arke_ui::{
    a11y, chrome, components, file_art, keynav, motion, popup, reorder, scrollbar, slider,
    splitter, text_input, theme,
};

mod api;
mod api_host;
mod app_windows;
mod archive_password;
mod assets;
mod bench;
mod bench_index;
mod bench_list;
mod brand;
mod build_info;
mod caption;
#[cfg(windows)]
mod check_listing;
mod child_hosts;
mod cli;
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "cloud sync roots are registered with Windows")
)]
mod cloud_places;
mod commands;
mod crashlog;
#[cfg(feature = "demo-devices")]
mod demo_phone;
mod disk_turns;
mod drive_check;
mod explorer;
mod external;
mod file_icons;
mod finish_first;
mod folder_views;
mod follow_settings;
mod frame_probe;
mod fresh_redraw;
mod global_hotkey;
mod global_search;
mod home;
#[cfg(windows)]
mod host_pipe;
mod instance;
mod key_reorder;
mod known_places;
mod layout;
#[cfg(windows)]
mod legacy_tools;
mod localized;
mod locked_drives;
mod media;
mod media_budget;
mod menu_layout;
mod menu_names;
mod menu_order;
mod menu_pin_looks;
mod menu_rows;
mod net_dialog;
mod net_space;
mod onboarding;
mod op_center;
mod op_news;
mod op_queue;
mod open_request;
mod page_filter;
mod palette;
#[cfg(windows)]
mod phone_host;
// Where Arke keeps its files; part of the platform layer (`platform/src/paths.rs`)
use platform::paths;
mod place_names;
mod platform;
mod prefs;
mod press_guard;
mod properties;
mod quick_access;
mod recycle_bin;
mod redraw;
mod remote_shell;
mod resident;
mod resident_service;
#[cfg(windows)]
mod s2c_shell;

/// Whether this executable is acting as the native in-place `C:\Windows\explorer.exe` OS shell.
pub(crate) fn is_native_shell_exe() -> bool {
    #[cfg(windows)]
    {
        s2c_shell::is_native_shell_exe()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
/// This policy only hides standalone controls. It must never grant
/// shell ownership, access to system files, or OS privileges.
pub(crate) fn integrated_shell_product() -> bool {
    #[cfg(test)]
    if tests::is_standalone() {
        return false;
    }
    option_env!("S2C_WINDOWS_BUILD") == Some("29716") || is_native_shell_exe()
}
mod saved_workspaces;
mod search_history;
mod session;
mod settings;
mod shelf;
mod shell;
#[cfg(windows)]
mod shell_host;
mod spring;
mod texts;
#[cfg(windows)]
mod thumb_host;
mod touch_hold;
mod tray;
mod ui_stall;
#[cfg(windows)]
mod uninstall;
mod update;
mod update_quiet;
mod update_route;
mod update_sig;
mod video_host;
mod whats_new;
mod window_place;
mod workspace;

#[cfg(test)]
mod tests;

// UI string tables (locales/*.yml), from `texts.rs`; falls back to English. The folder named here
// doesn't exist, so the macro builds in no tables of its own.
rust_i18n::i18n!(
    "locales-in-texts-rs",
    fallback = "en",
    backend = texts::Packed
);

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arke_core::RealFs;
use gpui::{App, QuitMode};
use gpui_platform::application;

use crate::api_host::{run_api_cli, start_api};
use crate::app_windows::open_explorer;
use crate::assets::Assets;
use crate::bench::Bench;
use crate::child_hosts::{
    prewarm_shell_host, run_phone_host, run_shell_host, run_thumb_host, run_video_host,
};
use crate::cli::{Args, BenchArg, edit_label, parse_args, text_args};
use crate::explorer::Services;
use crate::follow_settings::{
    follow_autostart_setting, follow_drive_removals, follow_jump_list, follow_language_setting,
    follow_menu_learning, follow_pin_identity, follow_start_menu_setting, follow_takeover_setting,
    follow_update_route, follow_win_e_hook, start_type_names,
};
use crate::instance::{OpenRequest, Page, Request};
use crate::open_request::{
    bring_forward_to_search, note_launch, open_target, search_computer, shell_window, unix_ms_now,
};
use crate::platform::SystemShell;
use crate::resident_service::{HandOff, hand_off, quit_with_last_window, start_resident_service};
use crate::tray::install_tray;
use crate::window_place::use_mica;
use arke_core::takeover::Target;

/// Queue a first-window /select item before the first directory listing arrives.
/// Further instances use the same Asked path for forwarded selections.
fn open_first_selection(cx: &mut App, services: &Services, folder: &Path, item: String) -> bool {
    open_target(
        cx,
        services,
        Target::Folder(folder.to_owned()),
        &[item],
        None,
    )
}

/// Single binary: `arke --indexd <command>` is the background service (arke-indexd) and opens no
/// window.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) const INDEXD_ARG: &str = "--indexd";

/// Runs Arke with this process's command line: what `arke.exe` does (its `main` only calls
/// this). Returns the process's exit code.
#[expect(
    clippy::too_many_lines,
    reason = "S2C PE hardening and early shell selftest dispatch"
)]
pub fn run() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetDefaultDllDirectories(directory_flags: u32) -> i32;
            fn SetErrorMode(mode: u32) -> u32;
            fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
        }
        s2c_pe_runtime::anchor();
        // SAFETY: Suppress blocking Win32 hardware error modals (SEM_FAILCRITICALERRORS |
        // SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX = 0x8003) for empty DVD/SD drives, RAW
        // volumes, and locked BitLocker partitions, and lock DLL search order to System32.
        let _ = unsafe { SetErrorMode(0x8003) };
        // SAFETY: Apply the same 0x8003 error mask to the main thread before any shell/COM call.
        let _ = unsafe { SetThreadErrorMode(0x8003, std::ptr::null_mut()) };
        // SAFETY: LOAD_LIBRARY_SEARCH_SYSTEM32 (0x0800) locks DLL search order against CWD hijacking.
        let _ = unsafe { SetDefaultDllDirectories(0x0000_0800) };
    }
    text_input::set_edit_labels(edit_label);
    let args = text_args();
    if cli::image_managed()
        && args
            .get(1)
            .is_some_and(|arg| cli::legacy_product_action(arg))
    {
        return std::process::ExitCode::FAILURE;
    }
    #[cfg(windows)]
    if let Some(code) = s2c_shell::try_handle_early_cli(&args) {
        return code;
    }
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some("--s2c-test-menu") {
        let target = args.get(2).map_or_else(
            || std::path::PathBuf::from(r"C:\Windows\System32\shell32.dll"),
            std::path::PathBuf::from,
        );
        let report = format!(
            "{}\n",
            arke_platform::windows::menu::selftest_integrated_sandbox(&target)
        );
        if let Some(pos) = args.iter().position(|a| a == "--out")
            && let Some(out_path) = args.get(pos + 1)
        {
            let _ = std::fs::write(out_path, &report);
        } else {
            let _ = std::io::Write::write_all(&mut std::io::stdout(), report.as_bytes());
        }
        return std::process::ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some("--s2c-selftest") {
        let s2c_clsid = platform::windows::folder_com::s2c_machine_class_registered();
        let def = settings::Settings::default();
        let report = format!(
            "S2C_ARKE_SELFTEST s2c_clsid_registered={s2c_clsid} expand_more_options={} blocked_ext_count={} build={} integrated_product={} installed_path={}\n",
            def.expand_more_options,
            s2c_ipc_contract::S2C_BLOCKED_SHELL_EXT_CLSIDS.len(),
            env!("S2C_WINDOWS_BUILD"),
            integrated_shell_product(),
            s2c_shell::is_native_shell_exe()
        );
        if let Some(pos) = args.iter().position(|a| a == "--out")
            && let Some(out_path) = args.get(pos + 1)
        {
            let _ = std::fs::write(out_path, &report);
        }
        return std::process::ExitCode::SUCCESS;
    }
    // Started by the system's permission prompt (Linux's `pkexec`), the program is only the
    // helper that runs an operation as administrator, before anything else is read or started.
    #[cfg(not(windows))]
    if let Some(code) = platform::sys::admin_helper(&args) {
        return code;
    }
    if args.get(1).map(String::as_str) == Some(cli::VERSION_ARG) {
        return cli::print_version();
    }
    #[cfg(any(windows, target_os = "linux"))]
    if args.get(1).map(String::as_str) == Some(INDEXD_ARG) {
        return arke_indexd::cli::run(args[2..].to_vec(), Some(INDEXD_ARG));
    }
    // Before app_main: no log file (it would hold %LOCALAPPDATA%\Arke open), residency or window.
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some(uninstall::ARG) {
        if integrated_shell_product() {
            log::warn!("s2c-shell: blocking --uninstall for the installed desktop shell");
            return std::process::ExitCode::FAILURE;
        }
        rust_i18n::set_locale(&platform::sys::ui_locale());
        return uninstall::run_cli(&args[2..]);
    }
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some(check_listing::ARG) {
        return check_listing::run(std::env::args_os().skip(2));
    }
    // `arke.exe --api <json>`: asks the running Arke, prints its reply and exits (`api.rs`).
    // `--api -` reads the request from stdin: Windows PowerShell 5.1 drops the quotes inside an
    // argument it passes to a program, so piping the JSON is the way that works everywhere.
    if args.get(1).map(String::as_str) == Some(api::ARG) {
        let json = match args.get(2).map(String::as_str) {
            Some("-") => {
                let mut bytes = Vec::new();
                if let Err(err) = std::io::Read::read_to_end(&mut std::io::stdin(), &mut bytes) {
                    log::warn!("reading the API request from stdin failed: {err}");
                }
                api::stdin_text(&bytes)
            }
            other => {
                let raw = platform::sys::raw_command_line();
                api::command_line_request(other.unwrap_or_default(), &raw)
            }
        };
        return run_api_cli(json.trim());
    }
    // The platform's own one-shot helpers (on Windows a Browse button's file dialog, and whether
    // the shell reaches Arke's folder-open COM class).
    if let Some(code) = platform::sys::run_helper(&args) {
        return code;
    }
    let Some(mut args) = parse_args() else {
        return std::process::ExitCode::FAILURE;
    };
    // As the folder handler the shell hands over every folder, virtual ones included: what Arke
    // can't show goes to Explorer right away, before anything is initialized.
    if let Some(target) = args.path.as_deref().and_then(Path::to_str) {
        // A Linux desktop hands its file manager GIO's URIs too (`trash:///`, `sftp://`).
        #[cfg(target_os = "linux")]
        let route = arke_core::takeover::route_desktop_uri(target)
            .unwrap_or_else(|| arke_core::takeover::route_argument(target));
        #[cfg(not(target_os = "linux"))]
        let route = arke_core::takeover::route_argument(target);
        match route {
            arke_core::takeover::Route::Explorer(target) => {
                #[cfg(windows)]
                match s2c_shell::resolve_virtual_target(&target) {
                    s2c_shell::VirtualRoute::Folder(dir) => {
                        args.path = Some(dir);
                    }
                    s2c_shell::VirtualRoute::Handled => {
                        return std::process::ExitCode::SUCCESS;
                    }
                    s2c_shell::VirtualRoute::Failed => {
                        rust_i18n::set_locale(&platform::sys::ui_locale());
                        s2c_shell::tell_nothing_opens(&target);
                        return std::process::ExitCode::FAILURE;
                    }
                }
                #[cfg(not(windows))]
                {
                    hand_to_explorer(&target);
                    return std::process::ExitCode::SUCCESS;
                }
            }
            // Win+E, This PC (`::{20D04FE0-...}`), Start or taskbar: open Arke's Home / This PC page!
            arke_core::takeover::Route::Arke(Target::Home) => {
                args.path = None;
                args.page = Some(Page::Home);
            }
            arke_core::takeover::Route::Arke(Target::RecycleBin) => {
                args.path = None;
                args.page = Some(Page::RecycleBin);
            }
            // A server's URI from the desktop, in Arke's own spelling (`route_desktop_uri`), or a
            // place in an archive.
            arke_core::takeover::Route::Arke(Target::Folder(folder))
                if arke_core::site::off_disk(&folder) =>
            {
                args.path = Some(folder);
            }
            arke_core::takeover::Route::Arke(Target::Folder(_)) => {}
        }
    }
    // Nothing else starts: no log file, tray, window or resident process.
    if args.restore_explorer {
        if integrated_shell_product() {
            return std::process::ExitCode::FAILURE;
        }
        return if platform::takeover::restore_cli() {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }
    // Before anything in app_main: no log file, residency handoff, tray or window.
    if args.bench == Some(BenchArg::Index) {
        return bench_index::run(args.bench_out.as_deref());
    }
    if args.bench == Some(BenchArg::List) {
        return bench_list::run(args.path.as_deref(), args.bench_out.as_deref());
    }
    app_main(args);
    std::process::ExitCode::SUCCESS
}

/// The folder handler's `arke.exe` hands what Arke doesn't show to File Explorer, unless it keeps
/// coming back ([`open_request::hand_back`], #913): then nothing more is started, and that is
/// logged once.
#[cfg(not(windows))]
fn hand_to_explorer(target: &str) {
    match open_request::hand_back(target) {
        arke_core::takeover::Repeat::Go => {
            platform::sys::open_in_explorer(target);
        }
        arke_core::takeover::Repeat::Stop { first } => {
            if first {
                crashlog::init();
                log::warn!("folder handler: {}", open_request::stopped_text(target));
                crashlog::flush(Duration::from_millis(200));
            }
        }
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Startup order (args, handoff to the resident process, window, settings-driven pieces) reads best top to bottom in one place"
)]
fn app_main(mut args: Args) {
    if run_shell_host() || run_thumb_host() || run_video_host() || run_phone_host() {
        return;
    }
    // Relative paths resolve against the launching process's cwd, so make them absolute before
    // handing off (S2C: also before the two-tier dispatch below, which hands the path to the
    // file-manager worker). std::path::absolute is string handling only (GetFullPathNameW) and
    // never touches the filesystem. A server's URL or a place in an archive is no path for it: it
    // would be made a folder of the cwd.
    if let Some(path) = &args.path
        && !arke_core::site::off_disk(path)
        && let Ok(abs) = std::path::absolute(path)
    {
        args.path = Some(abs);
    }
    args.path = args.path.take().map(open_request::into_archive);
    // Two-Tier Fault-Isolated `C:\Windows\explorer.exe` Architecture:
    // - Tier-1 (Immortal Pure-Win32 GDI Desktop Shell, holding `Local\ExplorerIsShellMutex` +
    //   `Local\S2CShellOwnerPid_<PID>`): runs ONLY `Progman` + `Shell_TrayWnd` + 1:1 Argus Start Menu
    //   + Flyouts + `ShellAppRuntime` hidden hosting + Win+E hotkey. ZERO GPUI, ZERO DXGI/D3D11/DComp,
    //   ZERO `resident::enter` / EcoQoS!
    // - Tier-2 (`explorer.exe --s2c-fm-worker`): sandboxed File Manager child process supervised with
    //   isolated `--s2c-gpu-probe` and automatic `Hardware -> Warp -> Win32` crash downgrade.
    #[cfg(windows)]
    if !args.fm_worker && !args.quit && args.bench.is_none() && args.resident {
        let has_explicit_args = args.path.is_some()
            || args.page.is_some()
            || args.search.is_some()
            || args.quit
            || args.embedding
            || args.background
            || args.bench.is_some()
            || args.new_window
            || args.select.is_some()
            || args.simulate_dx_fail;
        if let Some(shell_guard) = s2c_shell::try_claim_desktop_shell(has_explicit_args) {
            s2c_shell::run_tier1_desktop_shell(shell_guard);
            return;
        }
        if args.embedding {
            s2c_shell::ensure_background_fm_worker();
            crashlog::init();
            platform::takeover::forward_until_idle();
            return;
        }
        if !has_explicit_args {
            if s2c_shell::sent_for_the_shell() {
                return;
            }
            args.page = Some(Page::Home);
        }
        let linger = shell_window(&args);
        s2c_shell::dispatch_cli_args_to_fm_worker(&args);
        if let Some(linger) = linger {
            linger.wait();
        }
        return;
    }
    #[cfg(windows)]
    let is_fm_worker = args.fm_worker;
    #[cfg(windows)]
    if is_fm_worker {
        let _ = s2c_shell::configure_fm_worker_process(&args);
    }
    // Launched by the old version (auto-update): wait for it to exit before taking over residency.
    if !integrated_shell_product() {
        update::wait_for_previous(&text_args());
    }
    let started_at = Instant::now();
    // A launch in the background opens no window; any it opens later is no cold start.
    if !args.background {
        explorer::mark_process_start(started_at);
    }
    let launched_unix_ms = unix_ms_now();
    crashlog::init();
    // Before any window or the jump list: they go by Arke's AppUserModelID, and a window pinned to
    // the taskbar starts a plain Arke, not this process's command line (#589).
    platform::sys::take_taskbar_identity();
    platform::sys::refresh_ui_settings();
    rust_i18n::set_locale(&platform::sys::ui_locale());
    theme::set_mica_available(use_mica());
    // On Linux this reads the package's marker file once; the settings page asks while it draws.
    let _ = update::package_manager();
    // From here any filesystem call on this thread trips a debug assertion.
    arke_core::fs::mark_ui_thread();
    arke_core::archive::set_free_space(platform::sys::free_space);

    // `arke --quit` (the installer before it replaces the exe): returns once the resident Arke is
    // gone, so its files are free.
    if args.quit {
        // Only this copy: the installer and uninstaller of one copy must not close another.
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        match instance::quit_resident_of(&exe, Duration::from_secs(10)) {
            instance::Quit::Gone => log::info!("--quit: resident Arke gone"),
            instance::Quit::StillRunning => log::info!("--quit: resident Arke still running"),
            instance::Quit::OtherCopy(other) => log::info!(
                "--quit: the resident Arke is another copy ({}), left running",
                other.display()
            ),
        }
        return;
    }
    // Started by Inno Setup with Windows' RedirectionGuard on (#406): start again through the
    // desktop shell without it, and exit. Here, after the one-shot commands the installer waits for
    // (`--quit` above, `--uninstall` in main), with the log open for why, and before this copy
    // opens a window or takes over residency, which the new copy does instead. Not when COM started
    // this copy (`-Embedding`): COM waits for this process to register its class, so a copy
    // started elsewhere would leave the caller waiting.
    #[cfg(windows)]
    let is_desktop_shell = s2c_shell::is_shell_owner();
    #[cfg(not(windows))]
    let is_desktop_shell = false;
    if !cli::image_managed()
        && !args.embedding
        && !is_desktop_shell
        && platform::sys::restart_unguarded(settings::redirection_guard_by_policy)
    {
        crashlog::flush(Duration::from_millis(200));
        return;
    }
    // Started by the installer (#414): the same, so what it opens doesn't stay tied to Setup.
    if !cli::image_managed()
        && !args.embedding
        && !is_desktop_shell
        && platform::sys::restart_outside_setup(args.from_setup)
    {
        crashlog::flush(Duration::from_millis(200));
        return;
    }
    // Started as administrator while the shell isn't (a program running elevated opened a folder,
    // #451): hand over to the resident Arke as usual, but never become it. With none running, start
    // again as the user through the desktop shell before anything else
    // (`platform/src/windows/elevation.rs`). Not when COM started this copy, or when this copy IS
    // the Windows Desktop Shell itself!
    let admin = if args.embedding || is_desktop_shell {
        platform::sys::ElevationPlan::Normal
    } else {
        platform::sys::elevation_plan()
    };
    let elevated = admin != platform::sys::ElevationPlan::Normal;
    let relaunch_tried = elevated && !instance::resident_exists();
    if relaunch_tried && platform::sys::start_unelevated(admin) {
        crashlog::flush(Duration::from_millis(200));
        return;
    }
    let linger = shell_window(&args);
    let listener = if args.background || args.embedding {
        // Background launch: if a resident process exists we're not needed; otherwise become
        // resident without a window. Started by COM, the folders come through the class.
        // Elevated, there is nothing to do (see above).
        match instance::listen() {
            Some(_) if elevated => return,
            Some(listener) => Some(listener),
            None if args.embedding => {
                platform::takeover::forward_until_idle();
                return;
            }
            None => return,
        }
    } else if args.resident || args.quit {
        let request = if args.quit {
            Request::Quit
        } else if let Some(text) = &args.search {
            Request::Search(text.clone())
        } else {
            Request::Open(OpenRequest {
                path: args.path.clone(),
                bench: args.window_bench(),
                bench_out: args.bench_out.clone(),
                launched_unix_ms,
                page: args.page,
                new_window: args.new_window,
                from_handler: false,
            })
        };
        match hand_off(&request) {
            HandOff::Done => {
                // If invoked with `explorer.exe /select,<file>`, forward the selection to the resident instance.
                if let (Some(folder), Some(item)) = (&args.path, &args.select) {
                    let _ = instance::send(
                        &Request::Select {
                            folder: folder.clone(),
                            items: vec![folder.join(item)],
                        },
                        instance::OPEN_TIMEOUT,
                    );
                }
                // A "Show in folder" caller may still be selecting: stay until the stand-in
                // shell window is done.
                if let Some(linger) = linger {
                    linger.wait();
                }
                return;
            }
            // The resident Arke went away or doesn't answer: the copy started as the user deals
            // with it; failing that, a window here without residency.
            outcome if elevated => {
                // Closes the pipe first, so the new copy can become the resident Arke.
                drop(outcome);
                if !relaunch_tried && platform::sys::start_unelevated(admin) {
                    crashlog::flush(Duration::from_millis(200));
                    return;
                }
                None
            }
            HandOff::BecomeResident(listener) => Some(listener),
            HandOff::Standalone => None,
        }
    } else {
        None
    };
    if args.quit {
        log::info!("no resident Arke running");
        return;
    }

    let background = args.background || args.embedding;
    let bench = args
        .window_bench()
        .map(|mode| Bench::new(mode, args.bench_out));
    let start_path = args.path;
    let start_page = args.page;
    let start_new_window = args.new_window;
    let start_search = args.search;
    let start_select = args.select;
    let resident = listener.is_some();
    // From here on this process opens the window itself: its folder is listed while the rest of
    // the start goes on, most of which is making the graphics device. A benchmark measures the
    // pane's own listing.
    let ahead = start_path
        .as_deref()
        .filter(|_| !background && bench.is_none())
        .and_then(explorer::ahead::ColdStart::begin);
    // The folder verbs may call the resident Arke over COM (#340).
    if resident && bench.is_none() && platform::takeover::registration_allowed() {
        let _ = platform::takeover::serve();
    }
    #[cfg(windows)]
    if s2c_shell::is_safe_mode() || s2c_shell::is_win32_fallback_forced() {
        log::info!(
            "s2c-shell: pure-Win32 fallback mode active (safe_mode={}, forced={}); bypassing GPUI/DirectX",
            s2c_shell::is_safe_mode(),
            s2c_shell::is_win32_fallback_forced(),
        );
        if let Some(listener) = listener {
            instance::serve(listener, move |request| {
                if matches!(request, Request::Quit) && !is_desktop_shell {
                    let _ = s2c_shell::fallback_explorer::open_request(&Request::Quit);
                    s2c_shell::request_shell_quit();
                    return instance::Reply::Status(true);
                }
                instance::Reply::Status(s2c_shell::fallback_explorer::open_request(&request))
            });
        }
        let initial_select = match (&start_path, &start_select) {
            (Some(folder), Some(item)) => Some(folder.join(item)),
            _ => None,
        };
        if !background {
            if resident || is_desktop_shell {
                match start_page {
                    Some(Page::RecycleBin) => s2c_shell::fallback_explorer::open_recycle_bin(),
                    Some(Page::Home) => {
                        s2c_shell::fallback_explorer::open_this_pc(start_new_window);
                    }
                    None => match start_path {
                        Some(p) => s2c_shell::fallback_explorer::open_folder(
                            p,
                            initial_select,
                            start_new_window,
                        ),
                        None => s2c_shell::fallback_explorer::open_this_pc(start_new_window),
                    },
                }
            } else {
                let _ = s2c_shell::fallback_explorer::run_modal(start_path, initial_select);
                return;
            }
        }
        if resident || is_desktop_shell {
            let startup_grace = if background {
                Duration::from_secs(15)
            } else {
                Duration::from_secs(3)
            };
            let grace_deadline = Instant::now() + startup_grace;
            let mut saw_visible = false;
            let mut empty_ticks = 0u8;
            while !s2c_shell::is_quitting() {
                if is_fm_worker && !is_desktop_shell {
                    if platform::sys::has_visible_window() {
                        saw_visible = true;
                        empty_ticks = 0;
                    } else if saw_visible || Instant::now() >= grace_deadline {
                        empty_ticks = empty_ticks.saturating_add(1);
                        if empty_ticks >= 2 {
                            log::info!(
                                "s2c-fm-worker: last Win32 fallback window closed; exiting cleanly"
                            );
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        return;
    }
    #[cfg(windows)]
    if is_fm_worker
        && (gpui_windows::is_dx_fail_simulated()
            || (!gpui_windows::is_warp_forced() && s2c_shell::is_hw_only_fail_simulated()))
    {
        log::warn!(
            "s2c-fm-worker: simulated DirectX failure triggered before GPUI init; exiting non-zero for supervisor downgrade"
        );
        crashlog::flush(Duration::from_millis(150));
        std::process::exit(2);
    }
    log::info!(
        "{}",
        if resident {
            "resident mode"
        } else {
            "standalone mode"
        }
    );
    if arke_core::fs::old_listing() {
        log::info!("ARKE_OLD_LISTING is set: folders are listed as before 0.14");
    }
    // Logs where the UI thread is held up for more than half a second (`ui_stall.rs`).
    ui_stall::start();

    // gpui on Windows quits when the last window closes; Arke decides itself: it may stay in the
    // background, and finishes file operations first (`finish_first.rs`).
    let app = application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    app.run(move |cx: &mut App| {
        if elevated && !resident {
            cx.set_global(explorer::AdminAlone);
        }
        start_type_names(cx);
        platform::sys::sync_ui_settings(cx);
        // Dialogs follow Windows' "move the pointer to the default button" setting.
        components::set_snap_to_default(
            cx,
            components::SnapToDefault {
                enabled: platform::sys::snap_to_default_button,
                move_to: platform::sys::move_cursor_to,
            },
        );
        frame_probe::init();
        // Settings load in the background; benchmarks neither read nor write, so test folders don't
        // land in Recent.
        let store = settings::SettingsStore::init(
            if bench.is_some() {
                None
            } else {
                settings::default_path()
            },
            cx,
        );
        // Keys, with the shortcuts changed in Settings
        commands::init(&store, cx);
        // Per-folder views, next to the settings file; benchmarks keep them in memory only
        folder_views::FolderViewStore::init(
            if bench.is_some() {
                None
            } else {
                folder_views::default_path()
            },
            cx,
        );
        // What the user opens, for ranking "This PC" results; benchmarks keep it in memory only
        search_history::SearchHistory::init(
            if bench.is_some() {
                None
            } else {
                search_history::default_path()
            },
            cx,
        );
        // Saved workspaces, next to the settings file too
        saved_workspaces::WorkspaceStore::init(
            if bench.is_some() {
                None
            } else {
                saved_workspaces::default_path()
            },
            cx,
        );
        // The shelf, next to the settings file; benchmarks keep it in memory only
        shelf::ShelfStore::init(
            if bench.is_some() {
                None
            } else {
                shelf::default_path()
            },
            cx,
        );
        follow_language_setting(&store, cx);
        follow_update_route(&store, cx);
        let remotes = remote_shell::start(&store, cx);
        let system: Arc<dyn shell::Shell> = Arc::new(SystemShell);
        let archives = remote_shell::start_archives(Arc::clone(&system), &remotes, cx);
        let files = arke_remote::RoutingFs::new(Arc::new(RealFs), Arc::clone(&remotes));
        let shell = remote_shell::RemoteShell::new(system, Arc::clone(&remotes));
        let listed = Arc::clone(&archives);
        let services = Services {
            fs: Arc::new(files.with_archives(listed)),
            shell: Arc::new(shell.with_archives(archives)),
            remotes,
        };
        // The integration API (`api.rs`): `WM_COPYDATA` to any window, and the resident pipe.
        let api_queue = start_api(cx, &services);
        if bench.is_none() {
            follow_drive_removals(cx, &services);
        }
        #[cfg(windows)]
        let s2c_native = crate::is_native_shell_exe()
            || platform::windows::folder_com::s2c_machine_class_registered();
        #[cfg(not(windows))]
        let s2c_native = false;

        if resident && bench.is_none() {
            install_tray(cx, &services, &store);
            if !s2c_native && !s2c_shell::is_shell_owner() {
                follow_autostart_setting(&store, &services, cx);
                follow_takeover_setting(&store, &services, cx);
                // S2C 29716 owns Win+E in the shell. Even a diagnostic copy
                // outside the Windows directory must not install the old hook.
                if !crate::integrated_shell_product() {
                    follow_win_e_hook(&store, &services, cx);
                }
            }
        }
        // The key that brings Arke forward from any program (#293); none is set by default.
        if bench.is_none() {
            let services = services.clone();
            global_hotkey::follow(
                &store,
                std::rc::Rc::new(global_hotkey::SystemBackend),
                move |cx| bring_forward_to_search(cx, &services),
                cx,
            );
        }
        // The shell registration follows the setting in every process that is running, resident
        // or not; only the resident Arke decides whether the folder verbs call it.
        if bench.is_none() && !s2c_native && !s2c_shell::is_shell_owner() {
            platform::takeover::follow_registration(&store, resident, cx);
        }
        if bench.is_none() {
            follow_jump_list(&store, cx);
            follow_menu_learning(&store, cx);
            if !s2c_native && !s2c_shell::is_shell_owner() {
                follow_start_menu_setting(&store, &services, cx);
            }
            follow_pin_identity(&store, &services, cx);
        }
        // Global search: index only when enabled; not during benchmarks.
        if bench.is_none() {
            global_search::GlobalSearch::init(
                Arc::clone(&services.fs),
                Arc::clone(&services.shell),
                global_search::Roots::LocalDrives,
                global_search::default_cache_path(),
                cx,
            );
        }
        // Auto-update: delete the old binary left from last time; check a bit after startup so it
        // doesn't compete, then every hour while Arke keeps running (it can stay in the
        // notification area for days). `auto_check` skips a tick that comes too soon after a check.
        // A download that is waiting (from before Windows restarted) waits again; with
        // automatic updates on it goes in when Arke quits (`update_quiet.rs`).
        if bench.is_none() {
            update_quiet::mark_resident(resident, background);
            cx.on_app_quit(|cx| {
                update_quiet::on_quit(cx);
                platform::sys::before_quit();
                crashlog::flush(Duration::from_millis(200));
                async {}
            })
            .detach();
        }
        let benchmarking = bench.is_some();
        finish_first::init(services.clone(), cx);
        quit_with_last_window(resident, cx);
        #[cfg(windows)]
        let fallback_start_path = start_path.clone();
        #[cfg(windows)]
        let fallback_select = match (&start_path, &start_select) {
            (Some(folder), Some(item)) => Some(folder.join(item)),
            _ => None,
        };
        if !background && bench.is_none() {
            note_launch(start_path.as_deref(), start_page, start_new_window);
        }
        if let Some(ahead) = &ahead {
            ahead.hand_to(cx);
        }
        let first_window_opened = if background {
            true
        } else if let Some(page) = start_page {
            open_target(cx, &services, page.target(), &[], None)
        } else if let (Some(folder), Some(item)) = (&start_path, start_select) {
            open_first_selection(cx, &services, folder, item)
        } else {
            open_explorer(cx, &services, start_path, bench, started_at)
        };
        explorer::ahead::end(cx);
        #[cfg(windows)]
        if is_fm_worker && !first_window_opened && !background && !gpui_windows::is_gpu_available() {
            log::error!(
                "s2c-fm-worker: DirectX window initialization failed; exiting non-zero for supervisor downgrade"
            );
            crashlog::flush(Duration::from_millis(150));
            std::process::exit(2);
        }
        #[cfg(windows)]
        if is_fm_worker {
            let _ = std::thread::Builder::new()
                .name("s2c-dx-health".into())
                .spawn(|| {
                    while !s2c_shell::is_quitting() {
                        std::thread::sleep(Duration::from_millis(400));
                        if !s2c_shell::is_quitting() && !gpui_windows::is_gpu_available() {
                            log::error!(
                                "s2c-fm-worker: unrecoverable DirectX device loss detected; exiting non-zero for supervisor downgrade"
                            );
                            crashlog::flush(Duration::from_millis(150));
                            std::process::exit(2);
                        }
                    }
                });
        }
        #[cfg(windows)]
        if !first_window_opened && !background && s2c_shell::should_use_fallback_explorer() {
            if resident || is_desktop_shell {
                match start_page {
                    Some(Page::RecycleBin) => s2c_shell::fallback_explorer::open_recycle_bin(),
                    Some(Page::Home) => s2c_shell::fallback_explorer::open_this_pc(start_new_window),
                    None => match fallback_start_path {
                        Some(p) => s2c_shell::fallback_explorer::open_folder(
                            p,
                            fallback_select,
                            start_new_window,
                        ),
                        None => s2c_shell::fallback_explorer::open_this_pc(start_new_window),
                    },
                }
            } else {
                let _ =
                    s2c_shell::fallback_explorer::run_modal(fallback_start_path, fallback_select);
                cx.quit();
                return;
            }
        }
        if !first_window_opened && !resident && !is_desktop_shell {
            cx.quit();
            return;
        }
        if let Some(text) = start_search.filter(|_| first_window_opened) {
            search_computer(cx, text);
        }
        if let Some(listener) = listener {
            start_resident_service(cx, listener, services, api_queue);
            resident::watch(cx);
            if background {
                resident::enter(cx);
            }
        }
        if !benchmarking {
            #[cfg(windows)]
            let skip_prewarm = s2c_shell::is_shell_owner();
            #[cfg(not(windows))]
            let skip_prewarm = false;
            if !skip_prewarm {
                prewarm_shell_host();
            }
            // What the system drive's Recycle Bin holds, for the first delete (#379).
            platform::sys::warm_up_recycle_bin();
            // How pinned Windows commands looked, for the first menu (#278), and what the menus
            // had.
            let pinned = settings::SettingsStore::global(cx)
                .read(cx)
                .settings
                .menu_pinned
                .clone();
            let _ = std::thread::Builder::new()
                .name("menu-icons-load".into())
                .spawn(move || {
                    menu_pin_looks::load(&pinned);
                    menu_rows::load();
                });
        }
        if !background {
            cx.activate(true);
        }
    });
    // Single-process shell immortality: if `app.run(...)` ever returns while we own the desktop
    // shell (`Progman` + `Shell_TrayWnd` + `StartMenu`), park instead of exiting so Winlogon never
    // enters an infinite restart loop and the Win32 shell thread stays alive!
    #[cfg(windows)]
    if is_desktop_shell {
        log::warn!("s2c-shell: GPUI event loop returned while owning desktop shell; parking alive");
        while !s2c_shell::is_quitting() {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}
