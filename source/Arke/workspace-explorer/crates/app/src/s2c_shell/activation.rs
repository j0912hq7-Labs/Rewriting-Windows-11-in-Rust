//! Package activation shared by search, Start, running tasks and persisted pins.
//! Only explicit AppsFolder targets reach the activation manager. In particular,
//! failure to activate one app must never launch another app with the same name.

use s2c_app_catalog::{aumid_from_target, launch_target};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoAllowSetForegroundWindow, CoCreateInstance, CoTaskMemFree,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, IApplicationActivationManager, IShellLinkW,
    SHGetNameFromIDList, SHParseDisplayName, SIGDN_DESKTOPABSOLUTEPARSING,
};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromIDList};
use windows::core::{Interface, PCWSTR, Result as WinResult};

use super::ffi::wide;

pub(super) fn package_id(path: &Path) -> Option<&str> {
    aumid_from_target(path.to_str()?)
}

pub(super) fn shortcut_target(path: &Path, args: &str) -> Option<PathBuf> {
    if !super::installation::shortcut_runner(path) {
        return None;
    }
    let id = aumid_from_target(args.trim().trim_matches('"'))?;
    launch_target(id).map(PathBuf::from)
}

fn activate(id: &str) -> WinResult<u32> {
    let text = wide(id);
    // SAFETY: the caller owns the COM apartment. Request the documented activation
    // server without passing an outer unknown or calling a package executable.
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) }?;
    // SAFETY: grant foreground permission only to this specific activation server.
    let _ = unsafe { CoAllowSetForegroundWindow(&manager, None) };
    // SAFETY: ID has been validated, arguments are absent and the buffer is live.
    unsafe { manager.ActivateApplication(PCWSTR(text.as_ptr()), PCWSTR::null(), AO_NONE) }
}

pub(super) fn launch_package(target: &str) -> Option<bool> {
    let id = aumid_from_target(target)?;
    let _apartment = super::taskbar_pins::ComGuard::init();
    let user = super::foreground::Intent::capture();
    match activate(id) {
        Ok(pid) => {
            log::info!("s2c-shell: activation aumid={id} pid={pid}");
            user.confirm(pid, id);
            Some(true)
        }
        Err(error) => {
            log::error!("s2c-shell: activation aumid={id} failed: {error}");
            let title = wide(id);
            let message = wide(&error.to_string());
            use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
            // SAFETY: user-visible diagnostics use two local UTF-16 strings.
            unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(message.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    MB_OK | MB_ICONERROR,
                );
            }
            Some(false)
        }
    }
}

/// Called with COM initialized on a worker. Preserve Win32 shortcut metadata
/// (working directory, command line and icon) by launching the original link.
pub(super) fn launch(file: &str, params: &str) {
    if params.is_empty() {
        if launch_package(file).is_some() {
            return;
        }
        let path = Path::new(file);
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && let Some(target) = super::taskbar_pins::resolve_shortcut(path).and_then(|s| s.target)
            && launch_package(&target.to_string_lossy()).is_some()
        {
            return;
        }
    }
    super::launch::run(&super::launch::Order::new(file, params));
}

fn parse_item_name(name: &str) -> Option<PathBuf> {
    if let Some(id) = aumid_from_target(name) {
        return launch_target(id).map(PathBuf::from);
    }
    // Only names obtained from an AppsFolder PIDL are interpreted here,
    // never raw user commands or arbitrary filesystem names.
    if let Some(target) = launch_target(name) {
        return Some(PathBuf::from(target));
    }
    let (folder, id) = name.split_once('\\')?;
    if !folder.eq_ignore_ascii_case("::{4234d49b-0245-4df3-b780-3893943456e1}")
        && !folder.eq_ignore_ascii_case("shell:::{4234d49b-0245-4df3-b780-3893943456e1}")
    {
        return None;
    }
    launch_target(id).map(PathBuf::from)
}

/// A virtual link has no file-system path. Read its AppsFolder PIDL without
/// resolving remote paths or running an executable.
pub(super) fn virtual_link(link: &IShellLinkW, virtual_only: bool) -> Option<PathBuf> {
    let key = PKEY_AppUserModel_ID;
    // Explicit AppUserModelID on a real Win32 launcher is a grouping hint,
    // never permission to change the shortcut's launch command.
    if virtual_only && let Ok(store)=link.cast::<IPropertyStore>()
        // SAFETY: the key and the interface are valid until the call returns.
        && let Ok(id)=unsafe {store.GetValue(&raw const key)}
        && let Some(target)=launch_target(&id.to_string())
    {
        return Some(PathBuf::from(target));
    }
    // SAFETY: link is loaded and owns a valid COM interface on this thread.
    let pidl = unsafe { link.GetIDList() }.ok()?;
    if pidl.is_null() {
        return None;
    }
    let owned_name = |value: windows::core::PWSTR| {
        if value.is_null() {
            return None;
        }
        // SAFETY: shell returned a NUL-terminated, COM-allocated string.
        let text = unsafe { value.to_string() };
        // SAFETY: release after conversion, also on UTF-16 errors.
        unsafe { CoTaskMemFree(Some(value.0.cast())) };
        text.ok()
    };
    // SAFETY: the absolute PIDL lives through both queries.
    let name = unsafe { SHGetNameFromIDList(pidl, SIGDN_DESKTOPABSOLUTEPARSING) }
        .ok()
        .and_then(owned_name);
    let mut target = name.as_deref().and_then(parse_item_name);
    // Keep exact Windows settings and Control Panel links identifiable in the catalog.
    if virtual_only && let Some(uri) = name.as_deref().filter(|s| super::update_entries::virtual_entry(s)) {
        target = Some(PathBuf::from(uri));
    }
    if target.is_none() && virtual_only
        // SAFETY: read the identity of a virtual item on this COM worker.
        && let Ok(item)=unsafe {SHCreateItemFromIDList::<IShellItem2>(pidl)}
        // SAFETY: the returned property string is immediately copied and freed.
        && let Ok(value)=unsafe {item.GetString(&raw const key)}
        && let Some(id)=owned_name(value)
    {
        target = launch_target(&id).map(PathBuf::from);
    }
    // SAFETY: release the copy returned by IShellLinkW.
    unsafe { CoTaskMemFree(Some(pidl.cast())) };
    target
}

pub(super) fn set_package_item(link: &IShellLinkW, target: &str) -> WinResult<()> {
    let id = aumid_from_target(target).ok_or_else(|| {
        windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG)
    })?;
    let target = wide(target);
    let mut pidl = null_mut();
    // SAFETY: a validated AppsFolder path, no caller-supplied bind context.
    unsafe { SHParseDisplayName(PCWSTR(target.as_ptr()), None, &mut pidl, 0, None) }?;
    if pidl.is_null() {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x8007_0002u32 as i32,
        )));
    }
    // SAFETY: SetIDList copies the item into the shell link.
    let result = unsafe { link.SetIDList(pidl) };
    // SAFETY: free the original regardless of SetIDList result.
    unsafe { CoTaskMemFree(Some(pidl.cast())) };
    result?;
    // Persist the same identity as the running CoreWindow. On systems
    // lacking this property the PIDL is still the authoritative target.
    if let Err(error) = arke_platform::windows::app_id::set_for_link(link, id) {
        log::warn!("s2c-pin: package property unavailable: {error}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_appsfolder_pidl_or_explorer_shortcut_is_a_packaged_target() {
        let item = r"::{4234d49b-0245-4df3-b780-3893943456e1}\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        let target = parse_item_name(item).unwrap();
        assert_eq!(
            package_id(&target),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
        );
        assert_eq!(
            shortcut_target(Path::new("Explorer.EXE"), target.to_str().unwrap()),
            Some(target.clone())
        );
        assert!(shortcut_target(Path::new("notepad.exe"), target.to_str().unwrap()).is_none());
        assert!(parse_item_name(r"X:\A_B!App").is_none());
        assert_eq!(
            parse_item_name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            Some(target.clone())
        );
        assert_eq!(parse_item_name(&format!("shell:{item}")), Some(target));
        assert!(parse_item_name("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App extra").is_none());
    }
}
