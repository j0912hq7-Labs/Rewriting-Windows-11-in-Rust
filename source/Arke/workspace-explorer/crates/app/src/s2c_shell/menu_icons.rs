//! A slow shortcut or package icon handler must not block Start's window
//! procedure. Only owner-managed HICON values leave the worker. No window,
//! borrowed menu state or COM interface is transferred across apartments.
use super::ffi::{self, HICON, HWND};
use super::start_menu::MenuItem;
use std::collections::{HashMap, HashSet};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DrawIconEx, HICON as IconHandle, IDI_APPLICATION, LoadIconW,
};

const MAX_PENDING: usize = 32;
const MAX_CACHED: usize = 256;

/// The Shell transfers ownership of these icons. Unlike a COM object, a
/// process-local icon handle can be drawn or destroyed by another thread.
struct Icon(usize);
impl Icon {
    /// Null when there is none, or none that can be seen.
    fn load(path: &str) -> Self {
        let icon = Self(ffi::get_path_icon(path, false, true) as usize);
        if shows(icon.0 as HICON) {
            icon
        } else {
            Self(0)
        }
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: the last owner releases the extracted icon exactly once.
            unsafe {
                let _ = ffi::DestroyIcon(self.0 as HICON);
            }
        }
    }
}

/// Whether anything is to be seen of `icon`. Some windows and packages name one that is
/// transparent all over, and one that is gone shows nothing either.
pub(super) fn shows(icon: HICON) -> bool {
    const SIDE: i32 = 32;
    /// No icon has this colour everywhere.
    const GROUND: u32 = 0x003A_7D5B;
    const COUNT: usize = (SIDE * SIDE) as usize;
    if icon.is_null() {
        return false;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE,
            biHeight: SIDE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    // SAFETY: a picture of our own, of which GDI is done before its pixels are read. It is
    // released with its device context at the end. Windows checks the icon's handle.
    unsafe {
        let dc = CreateCompatibleDC(None);
        let Ok(bitmap) = CreateDIBSection(
            Some(dc),
            &raw const info,
            DIB_RGB_COLORS,
            &raw mut bits,
            None,
            0,
        ) else {
            // Nobody knows, then.
            let _ = DeleteDC(dc);
            return true;
        };
        let bits = bits.cast::<u32>();
        std::slice::from_raw_parts_mut(bits, COUNT).fill(GROUND);
        let before = SelectObject(dc, bitmap.into());
        let drawn = DrawIconEx(dc, 0, 0, IconHandle(icon), SIDE, SIDE, 0, None, DI_NORMAL).is_ok();
        let _ = GdiFlush();
        let shows = std::slice::from_raw_parts(bits, COUNT)
            .iter()
            .any(|pixel| pixel & 0x00FF_FFFF != GROUND);
        SelectObject(dc, before);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        drawn && shows
    }
}

type Request = (u64, String);
type Reply = (u64, String, Icon);
struct Worker {
    send: SyncSender<Request>,
    ready: Receiver<Reply>,
}
impl Worker {
    fn new(hwnd: HWND) -> std::io::Result<Self> {
        let target = hwnd as usize;
        let (send, jobs) = sync_channel::<Request>(MAX_PENDING);
        let (done, ready) = sync_channel::<Reply>(MAX_PENDING);
        std::thread::Builder::new()
            .name("s2c-menu-icons".into())
            .spawn(move || {
                let _apartment = super::taskbar_pins::ComGuard::init();
                while let Ok((generation, key)) = jobs.recv() {
                    let icon = Icon::load(&key);
                    // On menu destruction the receiver disconnects and the icon is
                    // destroyed here. A full response channel can never block the UI.
                    if done.send((generation, key, icon)).is_err() {
                        break;
                    }
                    // SAFETY: paint notification has no pointer payload.
                    unsafe {
                        let _ = ffi::InvalidateRect(target as HWND, null(), 0);
                    }
                }
            })?;
        Ok(Self { send, ready })
    }
}

#[derive(Default)]
pub(super) struct MenuIcons {
    entries: HashMap<String, Icon>,
    pending: HashSet<String>,
    generation: u64,
    worker: Option<Worker>,
}

impl MenuIcons {
    pub(super) fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending.clear();
        self.entries.clear();
    }

    fn accept(&mut self, (generation, key, icon): Reply) {
        if generation != self.generation {
            return;
        }
        self.pending.remove(&key);
        if self.entries.len() >= MAX_CACHED {
            self.entries.clear();
        }
        self.entries.insert(key, icon);
    }

    pub(super) fn ensure(&mut self, hwnd: HWND, visible: &[MenuItem]) {
        self.ensure_paths(hwnd, visible.iter().map(|item| item.icon_hint.as_str()));
    }

    /// A missing WM_GETICON can also occur for a running task. The taskbar
    /// and Start have independent caches and window lifetimes, with the same
    /// ownership and bounded, non-blocking extraction rules.
    pub(super) fn ensure_paths<'a>(&mut self, hwnd: HWND, paths: impl Iterator<Item = &'a str>) {
        while let Some(reply) = self
            .worker
            .as_ref()
            .and_then(|worker| worker.ready.try_recv().ok())
        {
            self.accept(reply);
        }
        for key in paths {
            if key.is_empty() || self.entries.contains_key(key) || self.pending.contains(key) {
                continue;
            }
            if hwnd.is_null() {
                // Headless preview rendering has no follow-up WM_PAINT.
                self.entries.insert(key.to_owned(), Icon::load(key));
                continue;
            }
            if self.pending.len() == MAX_PENDING {
                break;
            }
            if self.worker.is_none() {
                match Worker::new(hwnd) {
                    Ok(worker) => self.worker = Some(worker),
                    Err(e) => {
                        log::error!("s2c-shell: cannot start icon worker: {e}");
                        break;
                    }
                }
            }
            if let Some(worker) = self.worker.as_ref() {
                match worker.send.try_send((self.generation, key.to_owned())) {
                    Ok(()) => {
                        self.pending.insert(key.to_owned());
                    }
                    Err(std::sync::mpsc::TrySendError::Full(_)) => break,
                    Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                        self.worker = None;
                        self.pending.clear();
                        break;
                    }
                }
            }
        }
    }

    pub(super) fn icon(&self, key: &str) -> HICON {
        self.entries
            .get(key)
            .map_or(null_mut(), |icon| icon.0 as HICON)
    }

    /// The icon of a program for one of its windows. Without one, or when nobody knows which
    /// program it is, the one that Windows has for such programs. Null while it is being read.
    pub(super) fn of_program(&self, key: &str) -> HICON {
        let icon = self.icon(key);
        if !icon.is_null() || !(key.is_empty() || self.entries.contains_key(key)) {
            return icon;
        }
        // SAFETY: an icon of USER32, which nobody destroys.
        unsafe { LoadIconW(None, IDI_APPLICATION) }.map_or(null_mut(), |icon| icon.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_shortcut_icon_cannot_replace_reinstalled_application() {
        let mut cache = MenuIcons::default();
        let path = r"shell:AppsFolder\Vendor.Product_abcdef!App".to_string();
        cache.invalidate();
        cache.pending.insert(path.clone());
        cache.accept((0, path.clone(), Icon(0)));
        assert!(cache.entries.is_empty());
        assert!(cache.pending.contains(&path));
        cache.accept((1, path.clone(), Icon(0)));
        assert!(cache.entries.contains_key(&path));
        assert!(cache.pending.is_empty());
        assert!(cache.icon(&path).is_null());
    }

    #[test]
    fn running_task_and_menu_can_share_a_key_without_sharing_ownership() {
        let mut tray = MenuIcons::default();
        let mut menu = MenuIcons::default();
        let key = r"shell:AppsFolder\Vendor.App_abcdef!App";
        tray.accept((0, key.to_owned(), Icon(0)));
        menu.accept((0, key.to_owned(), Icon(0)));
        tray.ensure_paths(null_mut(), ["", key, key].into_iter());
        assert!(tray.worker.is_none());
        assert_eq!(tray.entries.len(), 1);
        tray.invalidate();
        assert!(tray.entries.is_empty());
        assert!(menu.entries.contains_key(key));
    }

    #[test]
    fn a_program_without_an_icon_has_the_one_of_windows() {
        let mut cache = MenuIcons::default();
        let key = r"C:\Windows\System32\ShellHost.exe";
        assert!(cache.of_program(key).is_null(), "still to be read");
        cache.accept((0, key.to_owned(), Icon(0)));
        assert!(cache.icon(key).is_null(), "Start draws a sign of its own");
        for key in [key, ""] {
            assert!(shows(cache.of_program(key)), "{key}");
        }
        let own = std::env::temp_dir().join("s2c-no-such-program.exe");
        assert_eq!(Icon::load(&own.to_string_lossy()).0, 0);
    }

    #[test]
    fn scrolling_does_not_keep_unbounded_gdi_resources() {
        let mut cache = MenuIcons::default();
        for id in 0..1024 {
            cache.accept((0, format!("item-{id}"), Icon(0)));
            assert!(cache.entries.len() <= MAX_CACHED);
        }
        assert!(cache.entries.contains_key("item-1023"));
    }
}
