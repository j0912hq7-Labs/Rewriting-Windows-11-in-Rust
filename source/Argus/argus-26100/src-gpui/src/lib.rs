#![cfg_attr(target_env = "gnu", allow(clippy::missing_const_for_thread_local))]

mod activation;
mod admin;
mod app_command;
mod async_runtime;
mod autostart;
mod catalog;
mod commands;

mod diagnostics;
mod disk_reads;
mod errors;
mod explorer;
mod frontend;
mod help;
mod hotkey;
mod installer;
mod instance;
mod leftovers;
mod logging;
mod memory_pressure;
mod native_runtime;
mod packaging;
mod platform;
mod regional;
mod restart;
#[cfg(windows)]
mod s2c_shim;
mod sampler;
mod settings;
mod shell;
mod subclass;
#[cfg(target_os = "windows")]
mod system_fonts;
mod system_image;
mod tasks;
mod tray_anchor;
mod update_check;
mod update_signature;
mod update_state;
mod update_transport;
mod updater;
mod window_motion;
mod window_picker;
mod window_state;

include!(concat!(env!("OUT_DIR"), "/taskmgr-assets.rs"));

use argus_core::{Collector, MetaStore, Snapshot, services::ServiceCatalog};
use argus_service::RuleRunner;
use native_runtime::{Channel, Host, HostEvent};
use sampler::{Control, Sampler};
use settings::SettingsStore;
use std::{
    path::PathBuf,
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
static TASKMGR_COMPLETED: AtomicBool = AtomicBool::new(false);
static NETWORK_OWNED: AtomicBool = AtomicBool::new(false);
static NETWORK_SESSION: OnceLock<String> = OnceLock::new();
pub(crate) fn stop_network_session() {
    if NETWORK_OWNED.swap(false, Ordering::AcqRel)
        && let Some(session) = NETWORK_SESSION.get()
    {
        argus_core::net_process::stop_session(session);
    }
}
pub struct HistoryDir {
    path: RwLock<PathBuf>,
    default: PathBuf,
    recording_allowed: bool,
}
impl HistoryDir {
    fn read(&self) -> std::sync::RwLockReadGuard<'_, PathBuf> {
        self.path.read().unwrap_or_else(|e| e.into_inner())
    }
}
pub struct AppState {
    sampler: Sampler,
    elevated: bool,
    task_manager_start: bool,
    meta: Arc<MetaStore>,
    services: ServiceCatalog,
    rules: Arc<RuleRunner>,
}
#[derive(Default)]
pub struct Latest(pub RwLock<Option<Arc<Snapshot>>>);
#[derive(Clone)]
pub struct Options {
    pub hidden: bool,
    pub identifier: String,
    pub fixture: Option<PathBuf>,
    pub page: String,
    pub stop_after: Option<u64>,
    pub test: bool,
    pub control_stdin: bool,
    pub width: f32,
    pub height: f32,
}
impl Options {
    fn parse() -> Self {
        let args: Vec<_> = std::env::args().collect();
        let value = |name: &str| {
            args.iter()
                .position(|s| s == name)
                .and_then(|i| args.get(i + 1))
                .cloned()
        };
        let fixture = value("--fixture").map(PathBuf::from);
        let identifier = value("--identifier").unwrap_or_else(default_identifier);
        let window = &argus_app::config::manifest()["window"];
        Self {
            hidden: args.iter().any(|s| s == "--hidden"),
            test: args.iter().any(|s| s == "--test") || fixture.is_some(),
            control_stdin: args.iter().any(|s| s == "--control-stdin"),
            identifier,
            fixture,
            page: value("--page").unwrap_or_default(),
            stop_after: value("--stop-after").and_then(|s| s.parse().ok()),
            width: value("--width")
                .and_then(|s| s.parse().ok())
                .unwrap_or(window["width"].as_f64().expect("configured window width") as f32),
            height: value("--height")
                .and_then(|s| s.parse().ok())
                .unwrap_or(window["height"].as_f64().expect("configured window height") as f32),
        }
    }
}

/// The identifier this program has without `--identifier`.
pub(crate) fn default_identifier() -> String {
    if cfg!(debug_assertions) {
        argus_app::config::development_identifier(env!("CARGO_MANIFEST_DIR"))
    } else {
        argus_app::config::identifier().into()
    }
}

pub fn run() -> anyhow::Result<()> {
    // Anchor PE LoadConfig/CFG/DelayLoad + harden DLL search + handle --s2c-* probes BEFORE helper modes.
    #[cfg(windows)]
    if let Some(code) = s2c_shim::early_init_and_probes() {
        std::process::exit(code);
    }

    // A servicing switch must not fall through to GUI startup or test identity selection.
    if system_image::MANAGED
        && std::env::args()
            .skip(1)
            .any(|arg| system_image::standalone_option(&arg))
    {
        std::process::exit(50); // ERROR_NOT_SUPPORTED
    }

    // The system copy never installs the per-account administrator grant.
    argus_service::admin::configure_support(false);
    // CRITICAL: Internal Argus helper modes (--argus-reveal "Open file location", explorer restart,
    // run new task, handles/inspector workers) MUST run BEFORE s2c_shim::pre_start() to keep the GUI
    // startup path separate from non-interactive helpers.
    if !system_image::MANAGED {
        for mode in [
            updater::run_mode,
            update_check::run_mode,
            packaging::run_mode,
            installer::run_mode,
        ] {
            if let Some(code) = mode() {
                std::process::exit(code);
            }
        }
    }
    for mode in [
        explorer::run_mode,
        tasks::run_mode,
        argus_app::reveal::run_mode,
    ] {
        if let Some(code) = mode() {
            std::process::exit(code);
        }
    }
    // Zero-IFEO: argus_service::taskmgr::run_mode permanently omitted (in-place System32\Taskmgr.exe).
    if let Some(code) = argus_service::run_mode() {
        std::process::exit(code);
    }
    let mut options = Options::parse();
    if !system_image::MANAGED
        && let Some(code) = argus_service::admin::run_mode(&options.identifier)
    {
        std::process::exit(code);
    }
    if std::env::args().any(|a| leftovers::is_close_arg(&a)) {
        leftovers::close_copies(&options.identifier);
        return Ok(());
    }

    // S2C Scheme B Zero-IFEO / Zero-LPE pre-start gate (GUI launches only):
    // DisableTaskMgr policy -> 19 native CLI switches -> -lkmd -> 4-way Win32 fallback -> TaskManagerWindow proxy
    #[cfg(windows)]
    let s2c_cli = match s2c_shim::pre_start() {
        Ok(cli) => Some(cli),
        Err(code) => std::process::exit(code),
    };
    #[cfg(not(windows))]
    let s2c_cli: Option<()> = None;

    #[cfg(windows)]
    if let Some(ref cli) = s2c_cli {
        if options.page.is_empty()
            && let Some(pg) = cli.page()
        {
            options.page = pg.as_str().to_owned();
        }
        if cli.minimized {
            options.hidden = true;
        }
    }
    anyhow::ensure!(
        !options.test
            || (!options
                .identifier
                .eq_ignore_ascii_case(argus_app::config::identifier())
                && !options.identifier.eq_ignore_ascii_case(
                    &argus_app::config::development_identifier(env!("CARGO_MANIFEST_DIR"))
                )),
        "tests require an isolated identifier"
    );
    anyhow::ensure!(
        argus_app::config::valid_identifier(&options.identifier),
        "invalid application identifier"
    );
    anyhow::ensure!(
        options.width.is_finite()
            && options.height.is_finite()
            && options.width > 0.
            && options.height > 0.,
        "invalid window dimensions"
    );
    restart::record_identity(&options);
    let _ = NETWORK_SESSION.set(format!(
        "{} Network ({})",
        argus_app::config::product_name(),
        options.identifier
    ));
    let paths = native_runtime::Paths::new(options.identifier.clone());
    if !options.test {
        // Elevate scheduling priority at the start of GUI launch so
        // admin/instance/settings steps do not starve under 100% CPU load.
        argus_core::privilege::raise_self_priority();
    }
    let launch_args = std::env::args().collect::<Vec<_>>();
    restart::wait_for_previous(&launch_args);
    if !restart::has_after_exit(&launch_args) && admin::route(&options.identifier, &launch_args) {
        return Ok(());
    }
    let _owner = match instance::acquire(&options.identifier, &launch_args) {
        Ok(Some(owner)) => owner,
        Ok(None) => return Ok(()),
        Err(error) => {
            error.report();
            return Err(anyhow::anyhow!(
                "single-instance startup failed: HRESULT={:#x}",
                error.code().0
            ));
        }
    };
    catalog::register();
    platform::register_view_providers();
    // A start that shows no window waits longer for a file another program
    // holds: mostly the start at sign-in, which no one waits for.
    let settings = SettingsStore::load_waiting(
        paths.app_config_dir()?.join("settings.json"),
        SettingsStore::read_patience(options.hidden),
    );
    // S2C Scheme B Native System Task Manager invariants:
    // NEVER create a third-party system-tray icon, NEVER stay hidden on X close,
    // NEVER show third-party onboarding or GitHub auto-update popups!
    if !options.test {
        let _ = settings.update(|s| {
            s.close_to_tray = false;
            s.tray_visible = false;
            s.tray_card = false;
            s.taskbar_monitor.enabled = false;
            s.onboarding = s.onboarding.max(99);
            if s.seen_version.is_empty() {
                s.seen_version = env!("ARGUS_VERSION").to_owned();
            }
            s.update_check = false;
            s.update_notify = false;
            s.whats_new = false;
        });
    }
    let initial_settings = settings.get();
    catalog::set_locale(initial_settings.language.resolve());
    // Before the event loop creates the graphics device.
    settings::apply_graphics_settings(&initial_settings);
    // A test instance answers its test controls alone: the pointer of whoever
    // uses the desktop neither hovers, clicks, scrolls nor activates it.
    gpui_kit::gpui::set_windows_system_pointer_ignored(options.test);
    logging::init(
        paths.app_log_dir()?.join("diagnostics"),
        std::env::args().any(|arg| arg == "--startup-trace"),
    )?;
    // Read before the log opened, the failure was not logged then.
    if let Some(failure) = settings.start_failure() {
        argus_core::diagnostics::warn("read settings", failure);
        log::warn!("settings: not read at start; this run uses the defaults and saves nothing");
    }
    log::info!(
        "Argus {} started; renderer=GPUI; hardware_acceleration={}; graphics_adapter={}; hidden={}; isolated_test={}",
        env!("ARGUS_VERSION"),
        initial_settings.hardware_acceleration,
        settings::graphics_adapter_log(&initial_settings.graphics_adapter),
        options.hidden,
        options.test
    );
    let elevated = argus_core::privilege::is_elevated();
    diagnostics::log_environment(elevated);
    if let Err(session) = platform::require_interactive_desktop() {
        log::error!(
            "cannot start desktop interface: window station is not interactive; session={}; station_flags={}",
            session.session_label(),
            session.station_flags_label(),
        );
        log::logger().flush();
        return Err(anyhow::anyhow!("{session}"));
    }
    if !options.test {
        diagnostics::log_privileged_state();
    }
    if !options.test && elevated {
        argus_core::privilege::enable_debug_privilege();
    }
    let meta = argus_core::diagnostics::startup_phase("host.metadata", MetaStore::new);
    let rules = Arc::new(RuleRunner::spawn(elevated));
    let sampler = if options.fixture.is_some() {
        log::info!(target: "argus_startup", "phase=host.sampler; fixture=true; native_collection=false");
        Sampler::inactive()
    } else {
        Sampler::spawn(
            {
                let meta = meta.clone();
                let test = options.test;
                move || {
                    let mut collector =
                        argus_core::diagnostics::startup_phase("collector.construct", || {
                            Collector::new(meta)
                        });
                    if !test {
                        let owned = collector.enable_process_network(
                            NETWORK_SESSION.get().expect("network identity initialized"),
                        );
                        NETWORK_OWNED.store(owned, Ordering::Release);
                    }
                    collector
                }
            },
            rules.clone(),
        )
    };
    let task_manager_start =
        argus_service::taskmgr::ready::queue(&std::env::args().collect::<Vec<_>>());
    options.hidden |= task_manager_start;
    let app_state = AppState {
        sampler,
        elevated,
        task_manager_start,
        meta,
        services: ServiceCatalog::default(),
        rules,
    };
    let local_data = paths.app_local_data_dir()?;
    let saved = settings.get();
    let default = local_data.join("history");
    let configured = saved.history_dir.as_deref().unwrap_or(&default);
    // Settings that could not be read say where history goes and whether it
    // is recorded: nothing is this run, and no folder is made for the
    // defaults standing in.
    let unread = settings.unread();
    let history = if unread {
        configured.to_owned()
    } else {
        match argus_core::history::prepare_directory(&default, saved.history_dir.as_deref()) {
            Ok(actual) => {
                if actual != configured
                    && let Err(e) = settings.update(|s| s.history_dir = Some(actual.clone()))
                {
                    argus_core::diagnostics::file_failure("history save directory", &actual, &e);
                }
                actual
            }
            Err(e) => {
                argus_core::diagnostics::file_failure("history prepare directory", configured, &e);
                configured.to_owned()
            }
        }
    };
    let record_history = !unread
        && (!options.test || std::env::var_os("ARGUS_TEST_HISTORY").is_some_and(|v| v == "1"));
    // Before the interface restores a disk's details page and reads for it.
    disk_reads::install(&local_data);
    let history_dir = HistoryDir {
        path: RwLock::new(history.clone()),
        default,
        recording_allowed: record_history,
    };
    let (updates, update_worker) = updater::init_updates(&options.identifier, unread);
    let host = Host::new(
        options.identifier.clone(),
        app_state,
        settings,
        hotkey::HotkeyState::default(),
        Latest::default(),
        history_dir,
        updates,
    );
    let state = host.app();
    if record_history {
        state.sampler.send(Control::SetHistoryOptions(
            history.clone(),
            saved.history_options(),
        ));
        state
            .sampler
            .send(Control::SetHistoryDir(saved.history.then_some(history)));
    }
    if !options.test {
        state.rules.set_rules(saved.rules.clone());
        if platform::KERNEL_SENSORS_SUPPORTED {
            state
                .sampler
                .send(Control::SetKernelSensors(saved.kernel_sensors));
        }
    }
    state.sampler.send(saved.background_intervals());
    state.sampler.send(Control::Subscribe(Channel::new({
        let host = host.clone();
        let test = options.test;
        // Failures the window has heard of: the sampler records history
        // before it sends the sample on, so a new one shows here.
        let failures_heard = AtomicU64::new(argus_core::history::write_failures_begun());
        let failure_changes_heard = AtomicU64::new(argus_core::history::write_failures_changed());
        move |snapshot: Snapshot| {
            diagnostics::log_hardware_once(&snapshot);
            if !test || shell::test_tray_delay().is_some() {
                let mem = snapshot.system.mem_used as f64 / snapshot.system.mem_total.max(1) as f64
                    * 100.;
                shell::set_tray_reading(f64::from(snapshot.system.cpu), mem);
            }
            *host.latest().0.write().unwrap() = Some(Arc::new(snapshot));
            let begun = argus_core::history::write_failures_begun();
            let changed = argus_core::history::write_failures_changed();
            let began = failures_heard.swap(begun, Ordering::AcqRel) != begun;
            let moved = failure_changes_heard.swap(changed, Ordering::AcqRel) != changed;
            match argus_core::history::latest_write_failure() {
                Some(failure) if began => host.emit(HostEvent::HistoryNotSaved(failure)),
                _ if began || moved => host.emit(HostEvent::HistorySavingChanged),
                _ => {}
            }
            host.wake();
            Ok(())
        }
    })));
    if task_manager_start && !options.test {
        let host = host.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(15));
            if !TASKMGR_COMPLETED.load(Ordering::Acquire) {
                log::error!("task manager launch timed out before first frame");
                host.exit(1);
                // Hard-exit backstop in case DirectX/UI thread init is wedged
                // before the GPUI event loop can drain `host.exit(1)`.
                std::thread::sleep(std::time::Duration::from_secs(2));
                if !TASKMGR_COMPLETED.load(Ordering::Acquire) {
                    stop_network_session();
                    log::logger().flush();
                    std::process::exit(1);
                }
            }
        });
    }
    if update_worker && options.test {
        updater::start(&host);
    }
    if !system_image::MANAGED {
        options.hidden |= updater::take_relaunch_hidden(&host);
    }
    if let Some(seconds) = options.stop_after {
        let host = host.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(seconds));
            host.exit(0);
        });
    }
    let output = argus_core::diagnostics::startup_phase("graphics.event-loop", || {
        frontend::run(host.clone(), options)
    });
    shutdown_all(&host);
    stop_network_session();
    #[cfg(windows)]
    if output.is_err() {
        // Gate 4 fallback: if D3D11 + WARP GPUI loop fails, seamlessly drop to <3 MiB Win32 fallback!
        let rc = s2c_win32_fallback::run_win32_fallback_taskmgr(
            s2c_win32_fallback::FallbackReason::GpuInitFailed,
        );
        if rc == 0 {
            return Ok(());
        }
    }
    output
}

/// Writes the settings changed on the interface thread and not yet saved
/// (they are saved in the background), waiting for a save in progress.
/// Every exit comes here: the quit handlers, the end of `run`, `exit_now`.
pub(crate) fn flush_settings(host: &native_runtime::HostServices) {
    // A failure is logged where the file is written.
    let _ = host.settings().flush();
}

/// Leaves the process at once. `std::process::exit` skips the handlers of an
/// ordinary quit, so what they write and stop is written and stopped here.
pub(crate) fn exit_now(host: &Host) -> ! {
    window_state::flush();
    disk_reads::finish();
    shutdown_all(host);
    stop_network_session();
    frontend::flush_preferences();
    log::logger().flush();
    std::process::exit(0)
}

pub fn shutdown_all(host: &native_runtime::HostServices) {
    flush_settings(host);
    host.app().sampler.shutdown();
    shell::shutdown(host);
    instance::shutdown(host);
}
