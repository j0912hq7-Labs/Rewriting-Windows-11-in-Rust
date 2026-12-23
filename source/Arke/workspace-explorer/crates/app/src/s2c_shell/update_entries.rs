//! Presentation policy only. Generic launch, URI handling and file access are unchanged.
use std::path::Path;

mod inbox;
mod system;
pub(super) use inbox::package;

pub(super) fn applies() -> bool {
    env!("S2C_WINDOWS_BUILD") == "29716"
}

pub(super) const EXTRA_HITS: usize = system::EXTRA_HITS;

pub(super) fn indexed_name(name: &str) -> bool {
    applies() && (system::tool(name) || inbox::executable(name))
}

/// File search may surface a dedicated Windows utility without a shortcut.
/// The basename alone is never sufficient, and mixed-use tools remain searchable.
pub(super) fn indexed_tool(target: &Path) -> bool {
    target.file_name().and_then(|s| s.to_str()).is_some_and(indexed_name)
        && super::session::system_directory()
            .is_ok_and(|sys| {
                let sys = Path::new(&sys);
                system::system_file(target, sys) || inbox::image(target, sys)
            })
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(text)
}

/// URI-only virtual links have no target file. A command line containing
/// arbitrary extra arguments is not an OS settings URI.
pub(super) fn update_uri(text: &str) -> bool {
    if !applies() {
        return false;
    }
    let Some(page) = unquote(text).split(['?', '#']).next() else {
        return false;
    };
    let page = page.to_ascii_lowercase();
    let Some(name) = page.strip_prefix("ms-settings:") else {
        return false;
    };
    name == "update"
        || include_str!("update_entries/hidden_pages.txt")
            .trim()
            .strip_prefix("hide:")
            .is_some_and(|list| list.split(';').any(|entry| entry == name))
}

// Dedicated Start / search links only. Never intercept activation or notifications.
fn dedicated_ui(text: &str) -> bool {
    let item = unquote(text);
    let Some((scheme, _)) = item.split_once(':') else {
        return false;
    };
    !item.contains([' ', '\t', '\n', '\r', '"'])
        && ["windowsdefender", "ms-copilot", "microsoft-copilot", "ms-clicktodo"]
            .iter()
            .any(|name| scheme.eq_ignore_ascii_case(name))
}

pub(super) fn virtual_entry(text: &str) -> bool {
    applies()
        && (update_uri(text)
            || dedicated_ui(text)
            || system::network_diagnostics(text)
            || system::namespace(text)
            || s2c_app_catalog::aumid_from_target(unquote(text)).is_some_and(package))
}

fn shell_command(target: &Path, args: &str, sys: &Path) -> bool {
    let Some(root) = sys.parent() else {
        return false;
    };
    let named = |path: &Path| target.as_os_str().eq_ignore_ascii_case(path.as_os_str());
    let args = args.trim();
    let first_arg = args
        .split_ascii_whitespace()
        .map(unquote)
        .find(|arg| {
            ![
                "--relaunched",
                "--background",
                "--s2c-fm-worker",
                "--no-resident",
            ]
            .iter()
            .any(|flag| arg.eq_ignore_ascii_case(flag))
        })
        .unwrap_or_default();
    let self_action = crate::cli::legacy_product_action(first_arg);
    if named(&root.join("explorer.exe"))
        || named(&root.join(r"SysWOW64\explorer.exe"))
        || named(&root.join("Arke.exe"))
        || target.as_os_str().eq_ignore_ascii_case("explorer.exe")
    {
        return self_action || virtual_entry(args);
    }
    if named(&sys.join("Taskmgr.exe"))
        || named(&root.join(r"SysWOW64\Taskmgr.exe"))
        || named(&sys.join("Argus.exe"))
    {
        return self_action || system::manager_flag(first_arg);
    }
    if target.as_os_str().eq_ignore_ascii_case("control.exe") {
        return system::control(args, sys);
    }
    inbox::image(target, sys) || system::action(target, args, sys)
}

fn internet_shortcut(path: &Path) -> bool {
    use std::io::Read as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("url"))
        || !path.is_absolute()
        || path.as_os_str().to_string_lossy().starts_with(r"\\")
    {
        return false;
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
    else {
        return false;
    };
    let mut bytes = Vec::new();
    if file.take(8193).read_to_end(&mut bytes).is_err() || bytes.len() > 8192 {
        return false;
    }
    let decoded = if let Some(raw) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let (pairs, trailing) = raw.as_chunks::<2>();
        if !trailing.is_empty() {
            return false;
        }
        String::from_utf16_lossy(
            &pairs
                .iter()
                .map(|p| u16::from_le_bytes(*p))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let mut active = false;
    for line in decoded
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
    {
        if line.starts_with('[') {
            active = line.eq_ignore_ascii_case("[InternetShortcut]");
        } else if active
            && let Some((key, uri)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("url")
        {
            return virtual_entry(uri);
        }
    }
    false
}

pub(super) fn hidden(target: &Path, args: &str) -> bool {
    if !applies() {
        return false;
    }
    if target.to_str().is_some_and(virtual_entry) || internet_shortcut(target) {
        return true;
    }
    if !target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return false;
    }
    super::session::system_directory().is_ok_and(|sys| shell_command(target, args, Path::new(&sys)))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod recovery;

    #[test]
    fn dedicated_ui_exact_targets_in_search() {
        if !applies() {
            return;
        }
        for link in [
            "windowsdefender:",
            r#""WINDOWSDEFENDER://threat""#,
            "MS-clicktodo:",
            "ms-copilot://",
            "microsoft-copilot:",
            "::{BB64F8A7-BEE7-4E1A-AB8D-7D8273F7FDB6}",
            r"shell:AppsFolder\Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI",
            r"shell:AppsFolder\MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy!ClickToDoApp",
            r"shell:AppsFolder\Microsoft.MicrosoftOfficeHub_8wekyb3d8bbwe!Microsoft.MicrosoftOfficeHub",
        ] {
            assert!(virtual_entry(link), "{link}");
        }
        for link in [
            "windowsdefender: --other",
            "third-party-windowsdefender:",
            "ms-clicktodo-other:",
            "ms-actioncenter:",
            "ms-settings:keyboard",
            r"C:\Users\demo\Windows Defender.txt",
            "https://example.com/?next=ms-copilot:",
            r"shell:AppsFolder\Microsoft.SecHealthUI_8wekyb3d8bbwe!Other",
            r"shell:AppsFolder\MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy!Global.Feedback",
        ] {
            assert!(!virtual_entry(link), "{link}");
        }
    }

    #[test]
    fn nn_visibility_matches_only_explicit_pages_and_package_identities() {
        if !applies() {
            return;
        }
        let pages = include_str!("update_entries/hidden_pages.txt")
            .trim()
            .strip_prefix("hide:")
            .unwrap();
        assert_eq!(pages.split(';').count(), 39);
        assert_eq!(pages.split(';').collect::<std::collections::BTreeSet<_>>().len(), 39);
        assert_eq!(pages, concat!("windowsupdate;windowsupdate-action;windowsupdate-activehours;windowsupdate-anotheruser;windowsupdate-history;windowsupdate-ipu;windowsupdate-optionalupdates;windowsupdate-options;windowsupdate-restartoptions;windowsupdate-uninstallupdates;windowsupdate-seekerondemand;windowsupdate-ux;windowsupdate-allowupdateservice;windowsinsider;windowsinsider-optin;delivery-optimization;delivery-optimization-activity;delivery-optimization-advanced;recovery;troubleshoot;a9;recall;recall-advanced;clicktodo;aicomponents;personalization-copilot;personalization-textinput-copilot-hardwarekey;privacy-backgroundaitasks;agenttools;privacy-agenttools;maps;maps-downloadmaps",";windowsdefender;findmydevice",";privacy-systemaimodels;appactions;security-baseline;security-virusandthreatprotection;security-deviceprotection"));
        for hidden in ["ms-settings:windowsdefender", "MS-SETTINGS:FindMyDevice?source=Control"] {
            assert!(virtual_entry(hidden), "{hidden}");
        }
        for kept in [
            "windowsdefender-alt:", "ms-windows-store://downloadsandupdates",
            "ms-settings:display", "ms-settings:regionlanguage", "ms-settings:optionalfeatures",
            "ms-settings:typing", "ms-settings:windowsdefender-other", "ms-settings:findmydevice-extra",
            "ms-settings:about", "ms-settings:crossdevice", "ms-settings:mobile-devices",
            "ms-settings:mobile-devices-addphone", "ms-settings:mobile-devices-addphone-direct",
            "ms-settings:system-resume", r"shell:AppsFolder\Microsoft.YourPhone_8wekyb3d8bbwe!App",
        ] {
            assert!(!virtual_entry(kept), "{kept}");
        }
        for name in pages.split(';') {
            assert!(virtual_entry(&format!("ms-settings:{name}?from=Start")));
            assert!(!virtual_entry(&format!("ms-settings:{name}-unrelated")));
        }
        let copilot = r"shell:AppsFolder\Microsoft.Copilot_8wekyb3d8bbwe!App";
        assert!(virtual_entry(copilot));
        assert!(!virtual_entry(&format!("{copilot} --settings")));
        assert!(!virtual_entry(r"C:\Users\qa\Microsoft.Copilot.txt"));
        for id in ["Microsoft.WindowsStore", "Microsoft.GamingApp", "MSTeams", "Microsoft.MicrosoftOfficeHub"] {
            assert!(!virtual_entry(&format!(r"shell:AppsFolder\{id}_8wekyb3d8bbwe!App")));
        }
    }

    #[test]
    fn update_shortcuts_are_omitted_without_hiding_maintenance_or_the_store() {
        if env!("S2C_WINDOWS_BUILD") != "29716" {
            return;
        }
        let system = Path::new(r"D:\Windows\System32");
        let launcher = Path::new(r"D:\Windows\Explorer.exe");
        for uri in [
            "ms-settings:windowsupdate",
            "ms-settings:windowsupdate-history?src=Start",
            "\"MS-SETTINGS:WindowsUpdate-action\"",
            "ms-settings:windowsupdate-optionalupdates",
            "ms-settings:windowsupdate-anotheruser",
            "ms-settings:windowsupdate-ipu",
            "ms-settings:windowsupdate-ux",
            "ms-settings:windowsupdate-allowupdateservice",
            "ms-settings:windowsinsider",
            "ms-settings:windowsinsider-optin",
            "ms-settings:delivery-optimization",
            "ms-settings:delivery-optimization-activity",
            "ms-settings:delivery-optimization-advanced",
        ] {
            assert!(update_uri(uri), "{uri}");
            assert!(shell_command(launcher, uri, system), "{uri}");
        }
        for uri in [
            "ms-settings:optionalfeatures",
            "ms-settings:regionlanguage",
            "ms-settings:keyboard",
            "ms-settings:regionlanguage-adddisplaylanguage",
            "ms-settings:regionlanguage-setdisplaylanguage",
            "ms-settings:regionlanguage-languageoptions",
            "ms-settings:appsfeatures",
            "ms-settings:windowsupdate-my-app",
            "ms-windows-store://downloadsandupdates",
            r"shell:AppsFolder\Microsoft.WindowsStore_8wekyb3d8bbwe!App",
            r"/select,D:\Files\Windows Update.exe",
        ] {
            assert!(!update_uri(uri));
            assert!(!shell_command(launcher, uri, system), "{uri}");
        }
        assert!(shell_command(launcher, "--uninstall", system));
        assert!(shell_command(
            &system.join("control.exe"),
            "/name Microsoft.WindowsUpdate",
            system
        ));
        assert!(!shell_command(
            &system.join("control.exe"),
            "appwiz.cpl",
            system
        ));
        assert!(!shell_command(
            Path::new(r"D:\Tools\explorer.exe"),
            "--uninstall",
            system
        ));
        assert!(!shell_command(
            Path::new(r"D:\Tools\Update.exe"),
            "--update",
            system
        ));
    }

    #[test]
    fn launcher_maintenance_and_wow64_relays_do_not_hide_third_party_commands() {
        let system = Path::new(r"D:\Windows\System32");
        for action in [
            "--after-update 0",
            "--relaunched --from-setup",
            "--background --AFTER-UPDATE=4242",
            "--check-for-updates",
            "--uninstall",
        ] {
            for name in [
                r"D:\Windows\explorer.exe",
                r"D:\Windows\SysWOW64\explorer.exe",
                r"D:\Windows\System32\Taskmgr.exe",
                r"D:\Windows\SysWOW64\Taskmgr.exe",
            ] {
                assert!(shell_command(Path::new(name), action, system));
            }
            assert!(!shell_command(
                Path::new(r"D:\Tools\Argus.exe"),
                action,
                system
            ));
        }
        assert!(!shell_command(
            Path::new(r"D:\Windows\explorer.exe"),
            "--search --update",
            system
        ));
    }

    #[test]
    fn url_file_catalog_filter_is_bounded_and_does_not_alter_links() {
        if env!("S2C_WINDOWS_BUILD") != "29716" {
            return;
        }
        let path = std::env::temp_dir().join(format!("s2c-{}-shortcuts.url", std::process::id()));
        for (entry, expected) in [
            ("ms-settings:windowsupdate-action", true),
            ("ms-windows-store://downloadsandupdates", false),
            ("https://example.invalid/#ms-settings:windowsupdate", false),
        ] {
            let text = format!("[InternetShortcut]\r\nURL={entry}\r\n");
            let mut utf16 = vec![0xff, 0xfe];
            utf16.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            for content in [text.as_bytes(), utf16.as_slice()] {
                std::fs::write(&path, content).unwrap();
                assert_eq!(hidden(&path, ""), expected);
                assert_eq!(std::fs::read(&path).unwrap(), content);
            }
        }
        std::fs::remove_file(path).unwrap();
    }
}
