//! The shell takes one pre-message-loop snapshot. Subsequent service,
//! registry, version resource and file probes run on the catalog worker.
//! The manager's icon is only a hint. Launch still rechecks the target.
use super::super::{ffi, installation};
use super::StartMenuCapabilities;
use parking_lot::Mutex;

pub(in crate::s2c_shell) const READY: u32 = ffi::WM_APP + 0x27a;

#[derive(Clone, PartialEq, Eq)]
struct Snapshot {
    caps: StartMenuCapabilities,
    manager: Option<String>,
}

impl Snapshot {
    fn read() -> Self {
        let manager = installation::manager_icon();
        Self {
            caps: StartMenuCapabilities::probe(manager.as_deref()),
            manager,
        }
    }
}

static LATEST: Mutex<Option<Snapshot>> = Mutex::new(None);

fn publish(slot: &Mutex<Option<Snapshot>>, snapshot: Snapshot) -> bool {
    let mut latest = slot.lock();
    if latest.as_ref() == Some(&snapshot) {
        return false;
    }
    *latest = Some(snapshot);
    true
}

pub(in crate::s2c_shell) fn initial() -> StartMenuCapabilities {
    let snapshot = Snapshot::read();
    let caps = snapshot.caps;
    if installation::native_desktop() {
        publish(&LATEST, snapshot);
    }
    caps
}

pub(in crate::s2c_shell) fn refresh(tray: usize) {
    if !installation::native_desktop() {
        return;
    }
    let started = std::time::Instant::now();
    let snapshot = Snapshot::read();
    let elapsed = started.elapsed().as_millis();
    if elapsed > 400 {
        log::warn!("s2c-shell: slow capability worker elapsed_ms={elapsed}");
    }
    if publish(&LATEST, snapshot) {
        // SAFETY: invalidate the presentation only. No worker pointers,
        // executable paths or externally supplied command arguments.
        unsafe {
            let _ = ffi::PostMessageW(tray as ffi::HWND, READY, 0, 0);
        }
    }
}

pub(super) fn current() -> StartMenuCapabilities {
    let known = LATEST.lock().as_ref().map(|entry| entry.caps);
    known.unwrap_or_else(|| Snapshot::read().caps)
}

pub(super) fn manager_hint() -> String {
    let known = LATEST.lock().as_ref().map(|entry| entry.manager.clone());
    known
        .unwrap_or_else(installation::manager_icon)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_changes_are_published_once() {
        let slot = Mutex::new(None);
        let snapshot = Snapshot {
            caps: StartMenuCapabilities::full(),
            manager: Some(r"C:\Windows\System32\Taskmgr.exe".to_owned()),
        };
        assert!(publish(&slot, snapshot.clone()));
        assert!(!publish(&slot, snapshot.clone()));
        let mut missing = snapshot.clone();
        missing.manager = None;
        missing.caps.taskmgr = false;
        assert!(publish(&slot, missing));
        assert!(!slot.lock().as_ref().unwrap().caps.taskmgr);
        assert!(publish(&slot, snapshot));
        assert!(slot.lock().as_ref().unwrap().caps.taskmgr);
    }
}
