//! Only the system image supplies or replaces this copy of Task Manager.
//! Unit tests still exercise the standalone code in an isolated identifier.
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
            | "--argus-admin-manage"
            | "--argus-admin-run"
            | "--argus-taskmgr-manage"
            | "--argus-taskmgr-native"
    )
}

pub(crate) fn standalone_page(page: &str) -> bool {
    matches!(page, "download" | "releases" | "changelog")
}

pub(crate) fn can_offer_sensors(managed: bool, connected: bool) -> bool {
    !managed || connected
}

pub(crate) fn standalone_dialog(kind: &str) -> bool {
    matches!(
        kind,
        "proxy" | "update" | "onboarding" | "whatsnew" | "taskmgr" | "privilege"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "--argus-taskmgr-manage",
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
        ] {
            assert!(standalone_dialog(dialog), "{dialog}");
        }
    }

    #[test]
    fn image_keeps_help_and_connected_sensors_without_offering_installers() {
        for key in ["download", "releases", "changelog"] {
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
