use std::sync::Mutex;

pub use argus_app::settings::*;
pub type SettingsView = argus_app::settings::SettingsView<crate::hotkey::HotkeyError>;

#[derive(Default)]
pub(crate) struct HostGraphicsPort;

impl argus_app::ports::GraphicsPort for HostGraphicsPort {
    fn apply(&self, settings: &Settings) {
        apply_graphics_settings(settings);
    }

    fn list_adapters(&self, refresh: bool) -> Vec<SelectedAdapter> {
        if refresh {
            list_graphics_adapters()
        } else {
            graphics_adapters()
        }
    }
}

static GRAPHICS_ADAPTERS: Mutex<Vec<SelectedAdapter>> = Mutex::new(Vec::new());

/// Applies `hardware_acceleration` and `graphics_adapter` to the Windows renderer.
pub fn apply_graphics_settings(settings: &Settings) {
    #[cfg(target_os = "windows")]
    {
        let request = if !settings.hardware_acceleration {
            gpui_kit::gpui::WindowsGraphicsRequest::Software
        } else {
            match &settings.graphics_adapter {
                GraphicsAdapter::Auto => gpui_kit::gpui::WindowsGraphicsRequest::Auto,
                GraphicsAdapter::Adapter(adapter) => {
                    gpui_kit::gpui::WindowsGraphicsRequest::Adapter(
                        gpui_kit::gpui::WindowsAdapterTarget {
                            vendor_id: adapter.vendor_id,
                            device_id: adapter.device_id,
                            sub_sys_id: adapter.sub_sys_id,
                            pci: adapter.pci,
                        },
                    )
                }
            }
        };
        gpui_kit::gpui::set_windows_graphics_request(request);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = settings;
}

/// Numeric adapter identifier safe for diagnostic logs.
pub fn graphics_adapter_log(adapter: &GraphicsAdapter) -> String {
    match adapter {
        GraphicsAdapter::Auto => "auto".into(),
        GraphicsAdapter::Adapter(adapter) => {
            format!("0x{:04X}:0x{:04X}", adapter.vendor_id, adapter.device_id)
        }
    }
}

/// The selectable hardware graphics adapters as listed last; none before they
/// are listed for the first time. The interface takes them at start and with
/// the answers to its settings commands, some of them on its own thread, and
/// must not wait for a graphics driver there.
pub fn graphics_adapters() -> Vec<SelectedAdapter> {
    GRAPHICS_ADAPTERS.lock().unwrap().clone()
}

/// Lists the selectable hardware graphics adapters from DXGI. Whether one is
/// selectable can take the graphics driver's profile, which is slow to read
/// for the first time: for the background only.
pub fn list_graphics_adapters() -> Vec<SelectedAdapter> {
    let fresh = gpui_kit::gpui::windows_graphics_adapters()
        .into_iter()
        .map(|info| SelectedAdapter {
            vendor_id: info.target.vendor_id,
            device_id: info.target.device_id,
            sub_sys_id: info.target.sub_sys_id,
            pci: info.target.pci,
            name: info.name,
        })
        .collect::<Vec<_>>();
    GRAPHICS_ADAPTERS.lock().unwrap().clone_from(&fresh);
    fresh
}

#[cfg(test)]
mod tests {
    use super::{graphics_adapters, list_graphics_adapters};
    use crate::native_runtime::Host;
    use std::sync::Mutex;
    use std::thread::{ThreadId, current};

    /// Whether an adapter is usable takes the graphics driver's answer. The
    /// window's first picture and the answers to settings commands came only
    /// after it.
    #[test]
    fn the_interface_never_waits_for_the_adapters() {
        static LISTED_BY: Mutex<Vec<ThreadId>> = Mutex::new(Vec::new());
        gpui_kit::gpui::register_windows_graphics_enumerator(|| {
            LISTED_BY.lock().unwrap().push(current().id());
            vec![gpui_kit::gpui::WindowsAdapterInfo {
                target: gpui_kit::gpui::WindowsAdapterTarget {
                    vendor_id: 0x10de,
                    device_id: 0x2684,
                    sub_sys_id: Some(1),
                    pci: Some((1, 0, 0)),
                },
                name: "Contoso Graphics".into(),
            }]
        });
        let listed_here = || LISTED_BY.lock().unwrap().contains(&current().id());
        let folder = std::env::temp_dir().join(format!("argus-adapters-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let host = Host::for_test("dev.argus.test.adapters", &folder);

        crate::commands::settings_view(&host);
        crate::commands::set_whats_new(&host, false).unwrap();
        assert!(!listed_here());

        let listed = list_graphics_adapters();
        assert!(listed_here());
        assert_eq!(listed[0].name, "Contoso Graphics");
        assert_eq!(graphics_adapters(), listed);
        assert_eq!(
            crate::commands::settings_view(&host).graphics_adapters,
            listed
        );
        drop(host);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
