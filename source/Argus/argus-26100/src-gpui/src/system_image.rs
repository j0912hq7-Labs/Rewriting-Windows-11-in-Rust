//! Only the system image supplies or replaces this copy of Task Manager.
//! Unit tests still exercise the standalone code in an isolated identifier.
use crate::settings::{Settings, SettingsStore};

pub(crate) const MANAGED: bool = cfg!(all(s2c_managed, not(test)));

/// Never reinterpret a standalone installer or an isolated UI test as a normal launch.
/// Match whole switches, leaving application paths and arguments to the task helpers alone.
pub(crate) fn standalone_option(arg: &str) -> bool {
    matches!(
        arg,
        "--test"
            | "--fixture"
            | "--identifier"
            | "--control-stdin"
            | "--updated"
            | "--argus-updater-check"
            | "--argus-verify-update"
            | "--argus-installer-copy"
            | "--argus-installer-folder"
            | "--argus-build-info"
            | "--argus-compare-version"
            | "--argus-refresh-icons"
            | "--argus-launch-installed"
            | "--argus-close-copies"
            | "--argus-service"
            | "--argus-service-manage"
            | "--argus-service-remove"
            | "--argus-service-refresh"
            | "--argus-sensor-setup-remove"
            | "--argus-sensor-driver-manage"
            | "--argus-sensor-driver-replace"
            | "--argus-portable-cleanup"
            | "--argus-admin-manage"
            | "--argus-admin-run"
            | "--argus-admin-standard"
            | "--argus-admin-refresh"
            | "--argus-admin-remove"
            | "--argus-taskmgr-manage"
            | "--argus-taskmgr-native"
            | "--argus-taskmgr-uninstall"
    )
}

/// The settings the system copy has whatever its file says: closing the window
/// ends it, it puts nothing in the notification area or on the taskbar, and
/// neither greets, updates nor tells of versions.
fn fix_settings(settings: &mut Settings) {
    settings.close_to_tray = false;
    settings.tray_visible = false;
    settings.tray_card = false;
    settings.taskbar_monitor.enabled = false;
    settings.onboarding = settings.onboarding.max(99);
    if settings.seen_version.is_empty() {
        settings.seen_version = env!("ARGUS_VERSION").to_owned();
    }
    settings.update_check = false;
    settings.update_notify = false;
    settings.whats_new = false;
}

/// Puts these settings in place before anything reads them, in memory: no
/// start waits for the disk. A file that says otherwise is written once the
/// window is there (`flush_settings`, at the first frame and at the end); one
/// that agrees is left alone.
pub(crate) fn hold_settings(store: &SettingsStore) {
    let found = store.get();
    let mut fixed = found.clone();
    fix_settings(&mut fixed);
    // As the file has them, which leaves no value out.
    if serde_json::to_value(&found).ok() != serde_json::to_value(&fixed).ok() {
        let _ = store.change(fix_settings);
    }
}

/// The pages of the project that tell of versions the image does not take, and
/// the chats its About page does not lead to.
pub(crate) fn standalone_page(page: &str) -> bool {
    matches!(page, "download" | "releases" | "changelog" | "discord")
}

pub(crate) fn can_offer_sensors(managed: bool, connected: bool) -> bool {
    !managed || connected
}

/// Where the version in the status bar leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VersionLink {
    /// The notes of this version (the "whatsnew" dialog).
    Notes,
    /// The About page.
    About,
}

impl VersionLink {
    /// The image keeps the notes shut (`standalone_dialog`): a click on the
    /// version did nothing there, under a hint that promised them.
    pub(crate) const fn of(managed: bool) -> Self {
        if managed { Self::About } else { Self::Notes }
    }

    /// The hint that says so, with `{version}` and `{build}`.
    pub(crate) const fn hint(self) -> &'static str {
        match self {
            Self::Notes => "shell.status.versionHint",
            Self::About => "shell.status.versionAbout",
        }
    }
}

/// The dialogs of an installation of its own: setting it up, updating it,
/// removing a portable copy, and what its tray icon and background run ask.
pub(crate) fn standalone_dialog(kind: &str) -> bool {
    matches!(
        kind,
        "proxy"
            | "update"
            | "onboarding"
            | "whatsnew"
            | "taskmgr"
            | "privilege"
            | "portableCleanup"
            | "hideTray"
            | "closeQuit"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use argus_core::i18n::{Locale, text_in};

    #[test]
    fn installed_system_task_manager_has_no_standalone_setup_route() {
        for arg in [
            "--argus-updater-check",
            "--argus-verify-update",
            "--argus-installer-copy",
            "--argus-installer-folder",
            "--argus-launch-installed",
            "--argus-service-remove",
            "--argus-service-refresh",
            "--argus-service-manage",
            "--argus-sensor-setup-remove",
            "--argus-sensor-driver-manage",
            "--argus-sensor-driver-replace",
            "--argus-portable-cleanup",
            "--argus-admin-manage",
            "--argus-admin-run",
            "--argus-admin-standard",
            "--argus-admin-refresh",
            "--argus-admin-remove",
            "--argus-taskmgr-manage",
            "--argus-taskmgr-native",
            "--argus-taskmgr-uninstall",
            "--test",
            "--fixture",
            "--identifier",
            "--control-stdin",
            "--updated",
        ] {
            assert!(standalone_option(arg), "{arg}");
        }
        for dialog in [
            "update",
            "proxy",
            "whatsnew",
            "onboarding",
            "privilege",
            "taskmgr",
            "portableCleanup",
            "hideTray",
            "closeQuit",
        ] {
            assert!(standalone_dialog(dialog), "{dialog}");
        }
    }

    #[test]
    fn a_start_writes_the_fixed_settings_once_and_never_waits_for_them() {
        let folder =
            std::env::temp_dir().join(format!("argus-fixed-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("settings.json");
        std::fs::write(&file, r#"{"theme":"dark","minimizedInterval":2000}"#).unwrap();
        let start = || {
            let store = SettingsStore::load(file.clone());
            hold_settings(&store);
            let held = store.get();
            assert!(!held.close_to_tray && !held.tray_visible && !held.tray_card);
            assert!(!held.taskbar_monitor.enabled && held.onboarding >= 99);
            assert!(!held.update_check && !held.update_notify && !held.whats_new);
            assert_eq!(held.minimized_interval, 2000);
            store
        };
        let before = std::fs::read(&file).unwrap();
        let first = start();
        // The start itself left the file alone; it is saved afterwards.
        assert_eq!(std::fs::read(&file).unwrap(), before);
        first.flush().unwrap();
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(
            saved.contains("closeToTray") && saved.contains("dark"),
            "{saved}"
        );
        // The next start finds what it would write: nothing is written.
        let second = start();
        std::fs::remove_file(&file).unwrap();
        second.flush().unwrap();
        assert!(!file.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn image_keeps_help_and_connected_sensors_without_offering_installers() {
        for key in ["download", "releases", "changelog", "discord"] {
            assert!(standalone_page(key));
        }
        for key in ["guide", "issues", "discussions"] {
            assert!(!standalone_page(key));
        }
        assert!(!can_offer_sensors(true, false));
        assert!(can_offer_sensors(true, true));
        assert!(can_offer_sensors(false, false));
    }

    #[test]
    fn the_version_leads_somewhere_in_the_image_too() {
        for managed in [false, true] {
            let link = VersionLink::of(managed);
            let notes_shut = managed && standalone_dialog("whatsnew");
            assert_eq!(link == VersionLink::About, notes_shut, "{link:?}");
        }
        crate::catalog::register();
        for locale in Locale::ALL {
            let [notes, about] = [VersionLink::Notes, VersionLink::About].map(|link| {
                let hint = text_in(locale, link.hint());
                assert!(
                    hint.contains("{version}") && hint.contains("{build}"),
                    "{locale:?}: {hint}"
                );
                hint
            });
            assert_ne!(notes, about, "{locale:?}: each says what its click does");
        }
    }

    #[test]
    fn process_workers_and_normal_app_operations_are_preserved() {
        for arg in [
            "/Startup",
            "/6",
            "--startup",
            "--argus-run-task",
            "--argus-run-task-elevated",
            "--argus-reveal",
            "--argus-restart-explorer",
            "--argus-process-inspect",
            "--argus-handle-scan",
            "--argus-standard-once",
            "--after-exit",
            "--probe-hwnd-presentation",
            "--page",
            r"C:\Programs\--test.exe",
        ] {
            assert!(!standalone_option(arg), "{arg}");
        }
        for dialog in ["runTask", "terminate", "uninstall", "program", "service"] {
            assert!(!standalone_dialog(dialog), "{dialog}");
        }
    }
}
