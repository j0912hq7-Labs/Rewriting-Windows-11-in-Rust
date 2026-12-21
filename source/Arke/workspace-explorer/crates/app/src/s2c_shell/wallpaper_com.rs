//! Pure-Rust `CLSID_DesktopWallpaper` (`{C2CF3110-460E-4FC1-B9D0-8A1C0C9CC4BD}`) COM Local Server.
//!
//! Windows 11 `SystemSettings.exe` (`ms-settings:system` hero monitor preview and
//! `ms-settings:personalization-background`) queries the active desktop wallpaper by calling
//! `CoCreateInstance(CLSID_DesktopWallpaper, NULL, CLSCTX_LOCAL_SERVER, IID_IDesktopWallpaper)`.
//! Stock Microsoft `explorer.exe` registers this class dynamically at runtime (`AppId`
//! `{8B30085D-A3E3-44e3-AE7F-B03A1340EBED}`, `RunAs = Interactive User`, no static `LocalServer32`);
//! `ShellAppRuntime.exe` only registers `CLSID_ImmersiveShell`. Registering `IDesktopWallpaper`
//! inside our pure-Rust `explorer.exe` turns the `Settings -> System` hero monitor thumbnail from
//! a blank black rectangle into the live desktop wallpaper and lets Windows Settings change our
//! pure-Rust desktop wallpaper seamlessly.
//!
//! R3 (solid-colour background): `SetWallpaper("")` / `Enable(FALSE)` switch to solid-colour mode
//! (`WallPaper` = ""), `SetBackgroundColor` writes `HKCU\Control Panel\Colors\Background` and the
//! live `COLOR_DESKTOP`, `SetPosition` persists `WallpaperStyle`/`TileWallpaper`, and every change
//! posts `WM_S2C_DESKTOP_REFRESH` to `Progman` (the desktop coalesces and rebuilds off-borrow).

#![allow(clippy::inline_always, clippy::ref_as_ptr)]

use std::sync::atomic::{AtomicBool, Ordering};
use parking_lot::Mutex;
use std::sync::OnceLock;

use windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, COLORREF, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, RECT,
};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject,
    CoTaskMemAlloc, IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Shell::{
    DESKTOP_SLIDESHOW_DIRECTION, DESKTOP_SLIDESHOW_OPTIONS, DESKTOP_SLIDESHOW_STATE,
    DESKTOP_WALLPAPER_POSITION, IDesktopWallpaper, IDesktopWallpaper_Impl, IShellItemArray,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, PWSTR, Ref, implement};

use super::desktop::{self, WpStyle};
use super::desktop_shortcut;
use super::ffi::{
    GetSystemMetrics, HKEY_CURRENT_USER, SM_CLEANBOOT, SM_CXSCREEN, SM_CYSCREEN, reg_read_string,
    reg_write_string,
};

#[link(name = "user32")]
unsafe extern "system" {
    fn SetSysColors(c_elements: i32, lpa_elements: *const i32, lpa_rgb_values: *const u32) -> i32;
}

/// `COLOR_DESKTOP` / `COLOR_BACKGROUND`.
const COLOR_DESKTOP: i32 = 1;

/// `CLSID_DesktopWallpaper` (`{C2CF3110-460E-4FC1-B9D0-8A1C0C9CC4BD}`).
pub const CLSID_DESKTOP_WALLPAPER: GUID =
    GUID::from_u128(0xc2cf_3110_460e_4fc1_b9d0_8a1c_0c9c_c4bd);

const SYNTHETIC_MONITOR_ID: &str =
    r"\\?\DISPLAY#S2C_MONITOR#0#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";

const DESKTOP_KEY: &str = r"Control Panel\Desktop";
const COLORS_KEY: &str = r"Control Panel\Colors";

static STARTED: OnceLock<()> = OnceLock::new();
static WALLPAPER_ENABLED: AtomicBool = AtomicBool::new(true);
/// Image path remembered by `Enable(FALSE)` so `Enable(TRUE)` can restore it.
static DISABLED_WALLPAPER: Mutex<Option<String>> = Mutex::new(None);

/// Allocates a `CoTaskMemAlloc` NUL-terminated UTF-16 buffer suitable for COM `[out] LPWSTR` return values.
fn alloc_com_pwstr(s: &str) -> windows::core::Result<PWSTR> {
    let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = units.len() * std::mem::size_of::<u16>();
    let raw = unsafe { CoTaskMemAlloc(byte_len) };
    if raw.is_null() {
        return Err(E_OUTOFMEMORY.into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(units.as_ptr(), raw.cast::<u16>(), units.len());
    }
    Ok(PWSTR(raw.cast::<u16>()))
}

fn pcwstr_to_string(p: &PCWSTR) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { p.to_string() }.unwrap_or_default()
    }
}

/// Tells every `Progman` to re-read wallpaper/colour settings (coalesced on the desktop side).
fn notify_desktop() {
    desktop_shortcut::post_desktop_refresh();
}

/// Solid-colour mode: `WallPaper` present but empty.
fn set_solid_mode() {
    let _ = reg_write_string(HKEY_CURRENT_USER, DESKTOP_KEY, "WallPaper", "");
}

/// Persists `WallpaperStyle` / `TileWallpaper` for a style.
pub(super) fn persist_style(style: WpStyle) {
    let (ws, tile) = style.registry_values();
    let _ = reg_write_string(HKEY_CURRENT_USER, DESKTOP_KEY, "WallpaperStyle", ws);
    let _ = reg_write_string(HKEY_CURRENT_USER, DESKTOP_KEY, "TileWallpaper", tile);
}

/// Writes `Colors\Background` ("R G B") and the live `COLOR_DESKTOP`.
pub(super) fn persist_background_color(colorref: u32) {
    let _ = reg_write_string(
        HKEY_CURRENT_USER,
        COLORS_KEY,
        "Background",
        &desktop::format_rgb_triplet(colorref),
    );
    let idx = [COLOR_DESKTOP];
    let val = [colorref & 0x00FF_FFFF];
    unsafe {
        let _ = SetSysColors(1, idx.as_ptr(), val.as_ptr());
    }
}

#[implement(IDesktopWallpaper)]
struct DesktopWallpaperServer;

impl IDesktopWallpaper_Impl for DesktopWallpaperServer_Impl {
    fn SetWallpaper(&self, _monitorid: &PCWSTR, wallpaper: &PCWSTR) -> windows::core::Result<()> {
        let new_path = pcwstr_to_string(wallpaper);
        let trimmed = new_path.trim();
        if trimmed.is_empty() {
            // `SetWallpaper(NULL/"")` => solid colour.
            set_solid_mode();
        } else {
            if !std::path::Path::new(trimmed).is_file() {
                return Err(E_INVALIDARG.into());
            }
            let _ = reg_write_string(HKEY_CURRENT_USER, DESKTOP_KEY, "WallPaper", trimmed);
            WALLPAPER_ENABLED.store(true, Ordering::Release);
            desktop::sync_transcoded_wallpaper_async(trimmed, true);
        }
        notify_desktop();
        Ok(())
    }

    fn GetWallpaper(&self, _monitorid: &PCWSTR) -> windows::core::Result<PWSTR> {
        // "" in solid-colour mode.
        let wp = desktop::resolve_wallpaper_path();
        alloc_com_pwstr(&wp)
    }

    fn GetMonitorDevicePathAt(&self, monitorindex: u32) -> windows::core::Result<PWSTR> {
        if monitorindex == 0 {
            alloc_com_pwstr(SYNTHETIC_MONITOR_ID)
        } else {
            Err(E_INVALIDARG.into())
        }
    }

    fn GetMonitorDevicePathCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }

    fn GetMonitorRECT(&self, _monitorid: &PCWSTR) -> windows::core::Result<RECT> {
        let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1280);
        let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(800);
        Ok(RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        })
    }

    fn SetBackgroundColor(&self, color: COLORREF) -> windows::core::Result<()> {
        persist_background_color(color.0);
        notify_desktop();
        Ok(())
    }

    fn GetBackgroundColor(&self) -> windows::core::Result<COLORREF> {
        Ok(COLORREF(desktop::desktop_background_color()))
    }

    fn SetPosition(&self, position: DESKTOP_WALLPAPER_POSITION) -> windows::core::Result<()> {
        let Some(style) = WpStyle::from_dwpos(position.0) else {
            return Err(E_INVALIDARG.into());
        };
        persist_style(style);
        notify_desktop();
        Ok(())
    }

    fn GetPosition(&self) -> windows::core::Result<DESKTOP_WALLPAPER_POSITION> {
        Ok(DESKTOP_WALLPAPER_POSITION(desktop::current_wallpaper_style().to_dwpos()))
    }

    fn SetSlideshow(&self, _items: Ref<IShellItemArray>) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetSlideshow(&self) -> windows::core::Result<IShellItemArray> {
        Err(E_NOTIMPL.into())
    }

    fn SetSlideshowOptions(
        &self,
        _options: DESKTOP_SLIDESHOW_OPTIONS,
        _slideshowtick: u32,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn GetSlideshowOptions(
        &self,
        options: *mut DESKTOP_SLIDESHOW_OPTIONS,
        slideshowtick: *mut u32,
    ) -> windows::core::Result<()> {
        if !options.is_null() {
            unsafe {
                *options = DESKTOP_SLIDESHOW_OPTIONS(0);
            }
        }
        if !slideshowtick.is_null() {
            unsafe {
                *slideshowtick = 1_800_000;
            }
        }
        Ok(())
    }

    fn AdvanceSlideshow(
        &self,
        _monitorid: &PCWSTR,
        _direction: DESKTOP_SLIDESHOW_DIRECTION,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn GetStatus(&self) -> windows::core::Result<DESKTOP_SLIDESHOW_STATE> {
        let state = if WALLPAPER_ENABLED.load(Ordering::Acquire)
            && !desktop::resolve_wallpaper_path().is_empty()
        {
            2 // DSS_ENABLED
        } else {
            0
        };
        Ok(DESKTOP_SLIDESHOW_STATE(state))
    }

    fn Enable(&self, enable: BOOL) -> windows::core::Result<()> {
        let on = enable.as_bool();
        WALLPAPER_ENABLED.store(on, Ordering::Release);
        let current = reg_read_string(HKEY_CURRENT_USER, DESKTOP_KEY, "WallPaper").unwrap_or_default();
        if on {
            let prev = DISABLED_WALLPAPER.lock().take();
            if current.trim().is_empty()
                && let Some(p) = prev
                && std::path::Path::new(p.trim()).is_file()
            {
                let _ = reg_write_string(HKEY_CURRENT_USER, DESKTOP_KEY, "WallPaper", p.trim());
            }
        } else {
            if !current.trim().is_empty() {
                *DISABLED_WALLPAPER.lock() = Some(current);
            }
            set_solid_mode();
        }
        notify_desktop();
        Ok(())
    }
}

#[implement(IClassFactory)]
struct DesktopWallpaperFactory;

impl IClassFactory_Impl for DesktopWallpaperFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = DesktopWallpaperServer.into();
        unsafe { unknown.query(riid, object) }.ok()
    }

    fn LockServer(&self, _flock: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Registers `CLSID_DesktopWallpaper` on a long-lived COM MTA thread so `SystemSettings.exe`
/// (`ms-settings:system` & `ms-settings:personalization`) renders the active wallpaper preview.
pub fn start_desktop_wallpaper_com_server() {
    if unsafe { GetSystemMetrics(SM_CLEANBOOT) } != 0 {
        return;
    }
    if STARTED.set(()).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("s2c-wallpaper-com".into())
        .spawn(|| {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_err() {
                log::warn!("s2c-shell: wallpaper COM MTA init failed: {hr:?}");
                return;
            }
            let factory: IClassFactory = DesktopWallpaperFactory.into();
            match unsafe {
                CoRegisterClassObject(
                    &CLSID_DESKTOP_WALLPAPER,
                    &factory,
                    CLSCTX_LOCAL_SERVER,
                    REGCLS_MULTIPLEUSE,
                )
            } {
                Ok(cookie) => {
                    log::info!(
                        "s2c-shell: registered CLSID_DesktopWallpaper (cookie={cookie})"
                    );
                    loop {
                        std::thread::park();
                    }
                }
                Err(err) => {
                    log::warn!("s2c-shell: CoRegisterClassObject(CLSID_DesktopWallpaper) failed: {err}");
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE,
    };

    #[test]
    fn alloc_com_pwstr_roundtrips_utf16_wallpaper_path() {
        let sample = r"C:\Windows\Web\Wallpaper\Windows\img0.jpg";
        let pw = alloc_com_pwstr(sample).expect("CoTaskMemAlloc succeeded");
        assert!(!pw.is_null());
        let back = unsafe { pw.to_string() }.expect("valid UTF-16");
        unsafe {
            CoTaskMemFree(Some(pw.0.cast_const().cast()));
        }
        assert_eq!(back, sample);
    }

    #[test]
    fn desktop_wallpaper_dwpos_maps_to_registry_style_and_back() {
        for (pos, ws, tile) in [
            (DWPOS_CENTER, "0", "0"),
            (DWPOS_TILE, "0", "1"),
            (DWPOS_STRETCH, "2", "0"),
            (DWPOS_FIT, "6", "0"),
            (DWPOS_FILL, "10", "0"),
            (DWPOS_SPAN, "22", "0"),
        ] {
            let style = WpStyle::from_dwpos(pos.0).expect("known DWPOS");
            assert_eq!(style.registry_values(), (ws, tile));
            assert_eq!(style.to_dwpos(), pos.0);
            assert_eq!(WpStyle::from_registry(Some(ws), Some(tile)), style);
        }
        assert!(WpStyle::from_dwpos(99).is_none());
    }
}
