//! Resolve Control Panel subpages before the container, including the nested
//! namespace path Windows uses to open an item from a category.
use super::{VirtualAction, session, taskbar_pins, uses_rust_management};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Page {
    Home,
    System,
    Power,
    Fonts,
    Network,
    FolderOptions,
    Settings(Setting),
}

/// Internal pages owned by the desktop. A client may retain a stock
/// ms-settings protocol handler even when the product uses Rust management.
/// Keep these destinations typed, separate from arbitrary user-supplied URIs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Setting {
    Home,
    Taskbar,
    Display,
    Personalization,
    Network,
    Bluetooth,
    About,
    Power,
}

impl Setting {
    fn uri(self) -> &'static str {
        match self {
            Self::Home => "ms-settings:",
            Self::Taskbar => "ms-settings:taskbar",
            Self::Display => "ms-settings:display",
            Self::Personalization => "ms-settings:personalization",
            Self::Network => "ms-settings:network",
            Self::Bluetooth => "ms-settings:bluetooth",
            Self::About => "ms-settings:about",
            Self::Power => "ms-settings:powersleep",
        }
    }

    pub(super) fn open(self) {
        if let VirtualAction::Launch { app, args } = current(Page::Settings(self)) {
            taskbar_pins::launch_async(app, args);
        }
    }
}

// Exact leaf names supported by the Rust settings application. URI parameters,
// unimplemented pages, and other applications' command lines belong to Windows.
fn managed_leaf(raw: &str) -> Option<&'static str> {
    let text = raw.trim_matches(' ');
    let uri = text
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(text);
    const PAGES: &[&str] = &[
        "ms-settings:",
        "ms-settings:system",
        "ms-settings:display",
        "ms-settings:sound",
        "ms-settings:powersleep",
        "ms-settings:storagesense",
        "ms-settings:network",
        "ms-settings:network-wifi",
        "ms-settings:network-ethernet",
        "ms-settings:bluetooth",
        "ms-settings:taskbar",
        "ms-settings:personalization-taskbar",
        "ms-settings:personalization",
        "ms-settings:personalization-background",
        "ms-settings:personalization-colors",
        "ms-settings:colors",
        "ms-settings:themes",
        "ms-settings:optionalfeatures",
        "ms-settings:appsfeatures",
        "ms-settings:app-recovery",
        "ms-settings:regionlanguage",
        "ms-settings:keyboard",
        "ms-settings:dateandtime",
        "ms-settings:gaming",
        "ms-settings:gaming-gamemode",
        "ms-settings:about",
    ];
    PAGES
        .iter()
        .copied()
        .find(|page| page.eq_ignore_ascii_case(uri))
}

pub(super) fn managed_settings(raw: &str) -> Option<VirtualAction> {
    if !uses_rust_management() {
        return None;
    }
    let uri = managed_leaf(raw)?;
    let system = session::system_directory().ok()?;
    let app = Path::new(&system).join("s2c-settings.exe");
    if !app.is_absolute() || !app.is_file() {
        return None;
    }
    Some(VirtualAction::Launch {
        app: app.into_os_string().into_string().ok()?,
        args: uri.to_owned(),
    })
}

fn page(raw: &str) -> Option<Page> {
    let value = raw.trim().trim_matches('"').to_ascii_lowercase();
    let normalized = value.strip_prefix("shell:").unwrap_or(&value);
    let leaf = if normalized.starts_with("::{") {
        normalized.rsplit('\\').next()?
    } else {
        normalized
    };
    Some(match leaf {
        "::{bb06c0e4-d293-4f75-8a90-cb05b6477eee}" | "microsoft.system" => Page::System,
        "::{025a5937-a6be-4686-a844-36fe4bec8b6d}" | "microsoft.poweroptions" | "poweroptions" => {
            Page::Power
        }
        "::{6dfd7c5c-2451-11d3-a299-00c04f8ef6af}"
        | "microsoft.folderoptions"
        | "folderoptions" => Page::FolderOptions,
        "::{93412589-74d4-4e4e-ad0e-e0cb621440fd}"
        | "::{bd84b380-6554-11d0-a611-00aa0058a668}"
        | "microsoft.fonts" => Page::Fonts,
        "fonts" if normalized != value => Page::Fonts,
        "::{8e908fc9-becc-40f6-915b-f4ca0e70d03d}"
        | "::{f02c1a0d-be21-4350-88b0-7367fc96ef3c}"
        | "microsoft.networkandsharingcenter"
        | "networkplacesfolder" => Page::Network,
        "::{26ee0668-a00a-44d7-9371-beb064c98683}"
        | "::{21ec2020-3aea-1069-a2dd-08002b30309d}"
        | "controlpanelfolder"
        | "controlpanel" => Page::Home,
        _ => return None,
    })
}

fn destination(page: Page, rust: bool, system: &Path) -> VirtualAction {
    let root = system.parent().unwrap_or(system);
    let system_app = |name: &str, args: &str| VirtualAction::Launch {
        app: system.join(name).to_string_lossy().into_owned(),
        args: args.to_owned(),
    };
    match page {
        Page::Home => system_app(
            if rust {
                "s2c-control.exe"
            } else {
                "control.exe"
            },
            "",
        ),
        // The classic System page in a Control Panel window; `factory.rs` keeps ExplorerFrame.dll
        // from sending it to the Settings app. The Rust management product has no Windows Control
        // Panel, so it shows sysdm.cpl, or its own About page without that (bug 7).
        Page::System if rust && system.join("sysdm.cpl").is_file() => {
            system_app("rundll32.exe", "shell32.dll,Control_RunDLL sysdm.cpl")
        }
        Page::System if rust => destination(Page::Settings(Setting::About), rust, system),
        Page::System => system_app("control.exe", "/name Microsoft.System"),
        Page::Power => destination(Page::Settings(Setting::Power), rust, system),
        Page::Settings(page) if rust => system_app("s2c-settings.exe", page.uri()),
        Page::Settings(page) => VirtualAction::Launch {
            app: page.uri().into(),
            args: String::new(),
        },
        Page::Fonts if rust => VirtualAction::Folder(root.join("Fonts")),
        Page::Fonts => system_app("control.exe", "fonts"),
        Page::Network if rust => system_app("s2c-settings.exe", Setting::Network.uri()),
        Page::Network => system_app("control.exe", "/name Microsoft.NetworkAndSharingCenter"),
        Page::FolderOptions => VirtualAction::Launch {
            app: super::installation::shell_at(root)
                .to_string_lossy()
                .into_owned(),
            args: "--s2c-folder-options general".into(),
        },
    }
}

fn current(page: Page) -> VirtualAction {
    match session::system_directory() {
        Ok(system) => destination(page, uses_rust_management(), Path::new(&system)),
        Err(e) => {
            log::error!("s2c-shell: cannot determine System32 for {page:?}: {e}");
            VirtualAction::Blocked
        }
    }
}

pub(super) fn route(value: &str) -> Option<VirtualAction> {
    page(value).map(current)
}

pub(super) fn home() -> VirtualAction {
    current(Page::Home)
}

pub(super) fn open_power() {
    Setting::Power.open();
}

/// 此电脑 → 属性, Alt+Enter on This PC and Win+Pause: the classic System page
/// ("查看有关计算机的基本信息"), never `ms-settings:about`. Returns at once; a worker starts the program.
pub(super) fn open_system() {
    if let VirtualAction::Launch { app, args } = current(Page::System) {
        taskbar_pins::launch_async(app, args);
    }
}

/// [`open_system`] for Arke's own windows, which show the error. On a background thread.
pub(super) fn show_system() -> std::io::Result<()> {
    let VirtualAction::Launch { app, args } = current(Page::System) else {
        return Err(std::io::ErrorKind::NotFound.into());
    };
    let _com = taskbar_pins::ComGuard::init();
    super::ffi::shell_launch_quiet(&app, &args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The image shows Settings' About page again: no internal page is sent elsewhere.
    #[test]
    fn every_internal_setting_opens_its_own_page_on_29716() {
        if uses_rust_management() {
            return;
        }
        assert_eq!(managed_settings("ms-settings:about"), None);
        assert_eq!(managed_settings("ms-settings:optionalfeatures"), None);
        for setting in [
            Setting::Home,
            Setting::Taskbar,
            Setting::Display,
            Setting::Network,
            Setting::Personalization,
            Setting::Bluetooth,
            Setting::About,
            Setting::Power,
        ] {
            assert_eq!(current(Page::Settings(setting)), VirtualAction::Launch {
                app: setting.uri().to_owned(),
                args: String::new(),
            });
        }
    }

    #[test]
    fn every_name_of_the_classic_system_page_opens_it_in_control_panel() {
        let system = Path::new(r"D:\Windows\System32");
        for name in [
            "shell:::{BB06C0E4-D293-4f75-8A90-CB05B6477EEE}",
            "::{bb06c0e4-d293-4f75-8a90-cb05b6477eee}",
            r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::{BB06C0E4-D293-4F75-8A90-CB05B6477EEE}",
            r"shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}\5\::{BB06C0E4-D293-4F75-8A90-CB05B6477EEE}",
            "\"shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}\\::{BB06C0E4-D293-4F75-8A90-CB05B6477EEE}\"",
            "Microsoft.System",
        ] {
            assert_eq!(page(name), Some(Page::System), "{name}");
        }
        assert_eq!(
            destination(Page::System, false, system),
            VirtualAction::Launch {
                app: r"D:\Windows\System32\control.exe".into(),
                args: "/name Microsoft.System".into(),
            }
        );
        // Neighbours of the page and longer names are not it.
        for name in [
            "ms-settings:about",
            r"D:\Work\Microsoft.System",
            "shell:::{BB06C0E4-D293-4f75-8A90-CB05B6477EEE}x",
            "Microsoft.SystemRestore",
        ] {
            assert_ne!(page(name), Some(Page::System), "{name}");
        }
    }

    #[test]
    fn the_rust_product_shows_this_pc_properties_without_a_control_panel() {
        let tmp = tempfile::tempdir().unwrap();
        let system = tmp.path();
        let launch = |name: &str, args: &str| VirtualAction::Launch {
            app: system.join(name).to_str().unwrap().to_owned(),
            args: args.to_owned(),
        };
        assert_eq!(
            destination(Page::System, true, system),
            launch("s2c-settings.exe", "ms-settings:about")
        );
        std::fs::write(system.join("sysdm.cpl"), b"inert test fixture").unwrap();
        assert_eq!(
            destination(Page::System, true, system),
            launch("rundll32.exe", "shell32.dll,Control_RunDLL sysdm.cpl")
        );
    }

    #[test]
    fn managed_pages_require_an_exact_single_uri_for_the_rust_product() {
        for uri in [
            "ms-settings:",
            "ms-settings:regionlanguage",
            "ms-settings:taskbar",
            "ms-settings:display",
            "ms-settings:app-recovery",
            "ms-settings:about",
        ] {
            assert_eq!(managed_leaf(uri), Some(uri));
            assert_eq!(
                managed_leaf(&format!("  \"{}\" ", uri.to_ascii_uppercase())),
                Some(uri)
            );
            if !uses_rust_management() {
                assert_eq!(managed_settings(uri), None);
            }
        }
        for raw in [
            "ms-settings:regionlanguage-custom",
            "ms-settings:fonts",
            "ms-settings:regionlanguage?x=1",
            "ms-settings:display#test",
            "ms-settings:display --test",
            "ms-settings:regionlanguage\t",
            "ms-settings:network & echo",
            "\"ms-settings:about\" x",
            "cmd /c start ms-settings:about",
            "ms-settings:about\0",
            "ms-settings:about\"",
            "shell:ms-settings:about",
            "ms-settings:about\n",
        ] {
            assert_eq!(managed_leaf(raw), None);
        }
    }

    #[test]
    fn internal_settings_follow_the_product_even_with_a_stock_protocol_handler() {
        let system = Path::new(r"D:\Windows\System32");
        for (page, suffix) in [
            (Setting::Home, ""),
            (Setting::Display, "display"),
            (Setting::Taskbar, "taskbar"),
            (Setting::Personalization, "personalization"),
            (Setting::Bluetooth, "bluetooth"),
            (Setting::Network, "network"),
            (Setting::About, "about"),
            (Setting::Power, "powersleep"),
        ] {
            let uri = format!("ms-settings:{suffix}");
            assert_eq!(
                destination(Page::Settings(page), true, system),
                VirtualAction::Launch {
                    app: r"D:\Windows\System32\s2c-settings.exe".into(),
                    args: uri.clone()
                }
            );
            assert_eq!(
                destination(Page::Settings(page), false, system),
                VirtualAction::Launch {
                    app: uri,
                    args: String::new()
                }
            );
        }
        assert_eq!(route("ms-settings:custom --other"), None);
    }

    #[test]
    fn power_routes_respect_build_and_never_open_the_classic_cpl() {
        let system = Path::new(r"D:\Windows\System32");
        for name in [
            r"shell:::{025A5937-A6BE-4686-A844-36FE4BEC8B6D}",
            r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::{025A5937-A6BE-4686-A844-36FE4BEC8B6D}",
            "shell:PowerOptions",
            "Microsoft.PowerOptions",
        ] {
            let resolved = page(name).unwrap();
            assert_eq!(resolved, Page::Power);
            assert_eq!(
                destination(resolved, true, system),
                VirtualAction::Launch {
                    app: r"D:\Windows\System32\s2c-settings.exe".into(),
                    args: "ms-settings:powersleep".into(),
                }
            );
            assert_eq!(
                destination(resolved, false, system),
                VirtualAction::Launch {
                    app: "ms-settings:powersleep".into(),
                    args: String::new(),
                }
            );
        }
    }

    #[test]
    fn control_root_folder_options_and_fonts_do_not_loop() {
        let system = Path::new(r"D:\Windows\System32");
        assert_eq!(page("shell:ControlPanelFolder"), Some(Page::Home));
        assert_eq!(page("shell:fonts"), Some(Page::Fonts));
        assert_eq!(
            page("shell:::{93412589-74D4-4E4E-AD0E-E0CB621440FD}"),
            Some(Page::Fonts)
        );
        assert_eq!(
            page("::{8E908FC9-BECC-40F6-915B-F4CA0E70D03D}"),
            Some(Page::Network)
        );
        assert_eq!(page(r"D:\Work\Microsoft.PowerOptions"), None);
        assert_eq!(page("https://example.invalid/PowerOptions"), None);
        assert_eq!(
            destination(Page::Home, true, system),
            VirtualAction::Launch {
                app: r"D:\Windows\System32\s2c-control.exe".into(),
                args: String::new(),
            }
        );
        assert_eq!(
            destination(Page::Fonts, true, system),
            VirtualAction::Folder(r"D:\Windows\Fonts".into())
        );
        let folder = page(
            r"::{26EE0668-A00A-44D7-9371-BEB064C98683}\0\::{6DFD7C5C-2451-11D3-A299-00C04F8EF6AF}",
        )
        .unwrap();
        for rust in [true, false] {
            assert_eq!(
                destination(folder, rust, system),
                VirtualAction::Launch {
                    app: r"D:\Windows\explorer.exe".into(),
                    args: "--s2c-folder-options general".into(),
                }
            );
        }
    }
}
