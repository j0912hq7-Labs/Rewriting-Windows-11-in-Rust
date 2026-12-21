//! Invalidate the per-user application snapshot at package deployment
//! boundaries, even if the Settings or Store UI belongs to another process.
//! Events carry no authority to add/remove a pin. Only a fresh catalog
//! enumeration decides which existing links are currently launchable.
use super::{managed_shortcut::program_events, taskbar};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use windows::ApplicationModel::{
    PackageCatalog, PackageInstallingEventArgs, PackageUninstallingEventArgs,
    PackageUpdatingEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{Ref, Result as WinResult};

static SUBSCRIBED: AtomicBool = AtomicBool::new(false);

pub(super) fn fallback_due(tick: u32) -> bool {
    tick != 0
        && tick.is_multiple_of(if SUBSCRIBED.load(Ordering::Acquire) {
            240
        } else {
            40
        })
}

struct Subscription {
    catalog: PackageCatalog,
    added: Option<i64>,
    changed: Option<i64>,
    removed: Option<i64>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        SUBSCRIBED.store(false, Ordering::Release);
        if let Some(token) = self.added.take() {
            let _ = self.catalog.RemovePackageInstalling(token);
        }
        if let Some(token) = self.changed.take() {
            let _ = self.catalog.RemovePackageUpdating(token);
        }
        if let Some(token) = self.removed.take() {
            let _ = self.catalog.RemovePackageUninstalling(token);
        }
    }
}

fn notify(kind: &str, complete: bool) {
    if complete {
        log::info!("s2c-shell: current-user package {kind} completed, invalidating catalog");
        // refresh_catalog coalesces concurrent notifications. It reads the
        // current tray handle atomically, and does all COM work on a worker.
        taskbar::refresh_catalog(true);
    }
}

impl Subscription {
    fn open() -> WinResult<Self> {
        let mut sub = Self {
            catalog: PackageCatalog::OpenForCurrentUser()?,
            added: None,
            changed: None,
            removed: None,
        };
        sub.added = Some(sub.catalog.PackageInstalling(&TypedEventHandler::new(
            |_, args: Ref<PackageInstallingEventArgs>| {
                if let Some(a) = args.as_ref() {
                    notify("install", a.IsComplete()?);
                }
                Ok(())
            },
        ))?);
        sub.changed = Some(sub.catalog.PackageUpdating(&TypedEventHandler::new(
            |_, args: Ref<PackageUpdatingEventArgs>| {
                if let Some(a) = args.as_ref() {
                    notify("update", a.IsComplete()?);
                }
                Ok(())
            },
        ))?);
        sub.removed = Some(sub.catalog.PackageUninstalling(&TypedEventHandler::new(
            |_, args: Ref<PackageUninstallingEventArgs>| {
                if let Some(a) = args.as_ref() {
                    notify("uninstall", a.IsComplete()?);
                }
                Ok(())
            },
        ))?);
        SUBSCRIBED.store(true, Ordering::Release);
        Ok(sub)
    }
}

/// Dropping the returned sender signals teardown. No UI-thread waiting during
/// Winlogon startup, shutdown or when a trimmed image lacks this WinRT class.
pub(super) fn observe() -> Option<Sender<()>> {
    let (stop, rx) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name("s2c-package-events".into())
        .spawn(move || {
            // SAFETY: a dedicated thread, balanced after all WinRT objects drop.
            if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                log::warn!("s2c-shell: package events MTA unavailable: {error}");
                program_events::observe(&rx);
                return;
            }
            let package_events = match Subscription::open() {
                Ok(sub) => {
                    log::info!("s2c-shell: current-user package events subscribed");
                    Some(sub)
                }
                Err(error) => {
                    log::warn!("s2c-shell: package events unavailable, polling: {error}");
                    None
                }
            };
            program_events::observe(&rx);
            drop(package_events);
            // SAFETY: event tokens and the catalog are now released on this thread.
            unsafe {
                RoUninitialize();
            }
        });
    if let Err(error) = worker {
        log::error!("s2c-shell: cannot create package observer: {error}");
        return None;
    }
    Some(stop)
}


// The old IME preference controls cloud candidates, not the Bing introduction.
// Only seed the two "already shown" booleans for a fresh local-only profile.
// Never modify the IME toggle, a policy, a package hive or an existing choice.
fn fresh_local_pinyin(cloud: Option<u32>, panel: bool, tip: bool) -> bool {
    cloud == Some(0) && !panel && !tip
}

fn local_pinyin() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut value = 0u32;
    let mut length = 4u32;
    // SAFETY: typed DWORD in this user's hive. No default when absent or invalid.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\InputMethod\Settings\CHS"),
            w!("Enable Cloud Candidate"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&raw mut length),
        )
    };
    (status.is_ok() && length == 4).then_some(value)
}

fn suggest_defaults() -> WinResult<&'static str> {
    use windows::Foundation::{IPropertyValue, PropertyValue};
    use windows::Management::Core::ApplicationDataManager;
    use windows::core::{Interface, h};

    let package = h!("MicrosoftWindows.Client.CBS_cw5n1h2txyewy");
    let panel = h!("SuggestionTurnOnPanelShown");
    let tip = h!("SuggestionTeachingTipShown");
    let data = ApplicationDataManager::CreateForPackageFamily(package)?;
    let values = data.LocalSettings()?.Values()?;
    if !fresh_local_pinyin(local_pinyin(), values.HasKey(panel)?, values.HasKey(tip)?) {
        return Ok("existing choice");
    }
    let shown = PropertyValue::CreateBoolean(true)?;
    let mut written = 0u8;
    for key in [panel, tip] {
        if values.HasKey(key)? || local_pinyin() != Some(0) {
            return Ok(if written == 0 { "choice changed" } else { "partial write" });
        }
        let replaced = match values.Insert(key, &shown) {
            Ok(replaced) => replaced,
            Err(_) if written != 0 => return Ok("partial write"),
            Err(error) => return Err(error),
        };
        if replaced {
            return Ok("concurrent change");
        }
        written += 1;
    }
    for key in [panel, tip] {
        let value = values.Lookup(key)?.cast::<IPropertyValue>()?;
        if !value.GetBoolean()? {
            return Ok("settings changed");
        }
    }
    Ok("both flags verified")
}

/// Only the installed desktop on the interactive user's account. A fresh
/// worker owns all WinRT references. No wait on the UI or on the Store.
pub(super) fn prepare_local_pinyin() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if !super::installation::native_desktop()
        || !super::is_shell_owner()
        || super::is_quitting()
        || !super::desktop_actor::eligible()
        || STARTED.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let result = std::thread::Builder::new()
        .name("s2c-pinyin-defaults".into())
        .spawn(|| {
            // SAFETY: worker thread has no prior COM apartment.
            if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                log::info!("s2c-pinyin: cannot prepare local preferences: {error}");
                return;
            }
            for attempt in 0..8 {
                if !super::is_shell_owner() || super::is_quitting() {
                    break;
                }
                match local_pinyin() {
                    Some(0) => {}
                    Some(_) => break,
                    None if attempt == 7 => break,
                    None => {
                        std::thread::sleep(std::time::Duration::from_millis(750));
                        continue;
                    }
                }
                match suggest_defaults() {
                    Ok(outcome) => {
                        log::info!("s2c-pinyin: {outcome}");
                        break;
                    }
                    Err(error) if attempt == 7 => {
                        log::info!("s2c-pinyin: preferences not ready: {error}");
                        break;
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(750)),
                }
            }
            // SAFETY: matching successful initialization. WinRT references dropped.
            unsafe { RoUninitialize() };
        });
    if let Err(error) = result {
        STARTED.store(false, Ordering::Release);
        log::warn!("s2c-pinyin: worker unavailable: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_candidates_and_initial_profile_allow_a_tip_default() {
        assert!(fresh_local_pinyin(Some(0), false, false));
        for cloud in [Some(1), Some(2), None] {
            assert!(!fresh_local_pinyin(cloud, false, false));
        }
        for (panel, tip) in [(true, false), (false, true), (true, true)] {
            assert!(!fresh_local_pinyin(Some(0), panel, tip));
        }
    }

    #[test]
    fn missing_event_server_keeps_a_bounded_periodic_rescan() {
        assert!(!fallback_due(0));
        assert!(!fallback_due(39));
        assert!(fallback_due(40));
        assert!(fallback_due(240));
    }
}
