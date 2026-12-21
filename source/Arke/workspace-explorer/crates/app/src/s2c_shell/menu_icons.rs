//! A slow shortcut or package icon handler must not block Start's window
//! procedure. Only owner-managed HICON values leave the worker. No window,
//! borrowed menu state or COM interface is transferred across apartments.
use super::ffi::{self, HICON, HWND};
use super::start_menu::MenuItem;
use std::collections::{HashMap, HashSet};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

const MAX_PENDING: usize = 32;
const MAX_CACHED: usize = 256;

/// The Shell transfers ownership of these icons. Unlike a COM object, a
/// process-local icon handle can be drawn or destroyed by another thread.
struct Icon(usize);
impl Icon {
    fn load(path: &str) -> Self {
        Self(ffi::get_path_icon(path, false, true) as usize)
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
    fn scrolling_does_not_keep_unbounded_gdi_resources() {
        let mut cache = MenuIcons::default();
        for id in 0..1024 {
            cache.accept((0, format!("item-{id}"), Icon(0)));
            assert!(cache.entries.len() <= MAX_CACHED);
        }
        assert!(cache.entries.contains_key("item-1023"));
    }
}
