//! Presentation only. Keep the package snapshot complete for activation,
//! uninstall bookkeeping, link reconciliation and all unrelated user files.
use std::path::Path;

const UI_IDS: &[&str] = &[
    "Microsoft.MicrosoftOfficeHub_8wekyb3d8bbwe!Microsoft.MicrosoftOfficeHub",
    "MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy!ClickToDoApp",
];

const INBOX: [(&str, &str, &str); 6] = [
    (
        "Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI",
        "Microsoft.SecHealthUI_1000.29716.1001.0_x64__8wekyb3d8bbwe",
        "SecHealthUI.exe",
    ),
    (
        "Microsoft.Copilot_8wekyb3d8bbwe!App",
        r"Microsoft.Copilot_0.25061.2.0_x64__8wekyb3d8bbwe",
        "CopilotNative.exe",
    ),
    (
        "Microsoft.YourPhone_8wekyb3d8bbwe!App",
        r"Microsoft.YourPhone_1.26062.148.0_x64__8wekyb3d8bbwe",
        "PhoneExperienceHost.exe",
    ),
    (
        "Microsoft.BingNews_8wekyb3d8bbwe!AppexNews",
        r"Microsoft.BingNews_4.56.13101.0_x64__8wekyb3d8bbwe",
        "Microsoft.Msn.News.exe",
    ),
    (
        "MicrosoftWindows.Client.WebExperience_cw5n1h2txyewy!Widgets",
        r"MicrosoftWindows.Client.WebExperience_526.21100.40.9_x64__cw5n1h2txyewy",
        r"Dashboard\Widgets.exe",
    ),
    (
        "MicrosoftWindows.Client.WebExperience_cw5n1h2txyewy!Global.WidgetBoard",
        r"MicrosoftWindows.Client.WebExperience_526.21100.40.9_x64__cw5n1h2txyewy",
        "WidgetBoard.exe",
    ),
];

pub(in crate::s2c_shell) fn package(id: &str) -> bool {
    super::applies()
        && (INBOX.iter().any(|row| row.0.eq_ignore_ascii_case(id))
            || UI_IDS.iter().any(|ui| ui.eq_ignore_ascii_case(id)))
}

pub(super) fn executable(name: &str) -> bool {
    name.eq_ignore_ascii_case("OneDriveSetup.exe")
        || name.eq_ignore_ascii_case("ClickToDo.exe")
        || INBOX.iter().any(|row| {
            row.2.rsplit('\\').next().is_some_and(|leaf| leaf.eq_ignore_ascii_case(name))
        })
}

pub(super) fn image(path: &Path, system: &Path) -> bool {
    let Some(volume) = system.parent().and_then(Path::parent) else {
        return false;
    };
    if !system.is_absolute()
        || volume.parent().is_some()
        || volume.as_os_str().as_encoded_bytes().len() != 3
        || !path.is_absolute()
    {
        return false;
    }
    if let Some(root) = system.parent()
        && path.as_os_str().eq_ignore_ascii_case(
            root.join(r"SystemApps\MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy\ClickToDo.exe").as_os_str(),
        )
    {
        return true;
    }
    let apps = volume.join(r"Program Files\WindowsApps");
    path.as_os_str().eq_ignore_ascii_case(system.join("OneDriveSetup.exe").as_os_str())
        || INBOX.iter().any(|row| {
        let image = apps.join(row.1).join(row.2);
        path.as_os_str().eq_ignore_ascii_case(image.as_os_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_ai_launcher_is_identified_by_the_full_path() {
        let sys = Path::new(r"D:\Windows\System32");
        let leaf = r"SystemApps\MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy\ClickToDo.exe";
        assert!(executable("clicktodo.exe"));
        assert!(image(&Path::new(r"D:\Windows").join(leaf), sys));
        assert!(!image(&Path::new(r"E:\Windows").join(leaf), sys));
        assert!(!image(&Path::new(r"D:\Users\demo").join(leaf), sys));
        assert!(!image(&sys.join("ClickToDo.exe"), sys));
    }

    #[test]
    fn filter_is_full_application_identity_only() {
        if !super::super::applies() {
            return;
        }
        for id in UI_IDS {
            assert!(package(&id.to_ascii_lowercase()));
            assert!(!package(&format!("{id}.Other")));
        }
        for (id, _, _) in INBOX {
            assert!(package(id));
            assert!(package(&id.to_ascii_lowercase()));
            assert!(!package(&format!("{id}Preview")));
            assert!(!package(&format!("user.{id}")));
        }
        for other in [
            "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
            "Microsoft.MicrosoftOfficeHub_8wekyb3d8bbwe!Other",
            "Microsoft.EdgeWebView2Runtime_8wekyb3d8bbwe!App",
            "Microsoft.WidgetsPlatformRuntime_8wekyb3d8bbwe!App",
            "MicrosoftWindows.Client.WebExperience_cw5n1h2txyewy!Global.WidgetPicker",
            "Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.WidgetsApp",
            "Microsoft.BingNews_8wekyb3d8bbwe!App",
            "Microsoft.YourPhone_other!App",
            "Microsoft.Copilot_8wekyb3d8bbwe!Other",
            "Copilot",
            "Phone Link",
            "手机连接",
        ] {
            assert!(!package(other));
        }
    }

    #[test]
    fn only_exact_inbox_images_on_the_windows_volume_match() {
        let system = Path::new(r"C:\Windows\System32");
        assert!(image(&system.join("OneDriveSetup.exe"), system));
        assert!(!image(Path::new(r"C:\Users\qa\Downloads\OneDriveSetup.exe"), system));
        assert!(!image(Path::new(r"D:\Windows\System32\OneDriveSetup.exe"), system));
        for (_, full, name) in INBOX {
            assert!(executable(name.rsplit('\\').next().unwrap()));
            let relative = format!(r"Program Files\WindowsApps\{full}\{name}");
            let full = format!(r"C:\{relative}");
            assert!(image(Path::new(&full.to_uppercase()), system));
            for other in [
                format!(r"D:\{relative}"),
                format!(r"C:\Users\qa\{relative}"),
                format!(r"C:\Users\qa\Desktop\{name}"),
                format!(r"{full}.txt"),
                format!(r"\\server\share\{relative}"),
                format!(r"C:\Users\..\{relative}"),
                relative,
            ] {
                assert!(!image(Path::new(&other), system));
            }
        }
    }
}
