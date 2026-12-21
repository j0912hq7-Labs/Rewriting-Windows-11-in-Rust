//! Watch local per-user and machine application registration boundaries.
//! Events are hints only. No path or uninstall value from an event is used
//! to launch a program, change a shortcut, or establish ownership.
use super::super::app_catalog;
use super::{Directory, FileId, known};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_NOTIFY_CHANGE_NAME, RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Programs, SHCNE_UPDATEDIR, SHCNF_PATHW, SHChangeNotify,
};
use windows::core::{HSTRING, PCWSTR, w};

const POLL: Duration = Duration::from_millis(250);
const QUIET: Duration = Duration::from_millis(500);
const MAX_BATCH: Duration = Duration::from_secs(2);
const SETTLE: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Source {
    Personal,
    Common,
    User,
    Machine64,
    Machine32,
}
impl Source {
    const ALL: [Self; 5] = [
        Self::Personal,
        Self::Common,
        Self::User,
        Self::Machine64,
        Self::Machine32,
    ];
    fn flag(self) -> u8 {
        1 << (self as u8)
    }
}

#[derive(Default)]
struct Batch {
    dirty: u8,
    first: Duration,
    latest: Duration,
    follow_up: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Invalidate {
    Changed(u8),
    Settled,
}

impl Batch {
    fn note(&mut self, source: Source, now: Duration) {
        if self.dirty == 0 {
            self.first = now;
        }
        self.latest = now;
        self.dirty |= source.flag();
        self.follow_up = true;
    }
    fn take(&mut self, now: Duration) -> Option<Invalidate> {
        let quiet = now.saturating_sub(self.latest);
        if self.dirty != 0 {
            if quiet >= QUIET || now.saturating_sub(self.first) >= MAX_BATCH {
                return Some(Invalidate::Changed(std::mem::take(&mut self.dirty)));
            }
        } else if self.follow_up && quiet >= SETTLE {
            self.follow_up = false;
            return Some(Invalidate::Settled);
        }
        None
    }
}

// SHCNF_PATHW supports only a MAX_PATH string including the terminator.
// Only report the changed, still-identical local parent. Never broadcast
// the private receipt directory, a possibly reused child name, or a
// system-wide association reset.
fn notify_name(path: &Path) -> Option<HSTRING> {
    let name = path.to_str()?;
    if !path.is_absolute() || name.contains('\0') || name.encode_utf16().count() >= 260 {
        return None;
    }
    Some(HSTRING::from(name))
}

pub(super) fn notify_parent(path: &Path, identity: &FileId) -> bool {
    let Some(wide) = notify_name(path) else {
        return false;
    };
    let Ok(hold) = Directory::open(path) else {
        return false;
    };
    if hold.identity().ok().as_ref() != Some(identity) {
        return false;
    }
    // SAFETY: a live NUL-terminated directory path. No second item, flush,
    // callback under a catalog lock, or synchronous wait for other windows.
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR,
            SHCNF_PATHW,
            Some(wide.as_ptr().cast()),
            None,
        );
    };
    true
}

struct Folder {
    handle: HANDLE,
    path: PathBuf,
    id: FileId,
}

impl Folder {
    fn open(source: Source) -> Option<Self> {
        let path = known(match source {
            Source::Personal => &FOLDERID_Programs,
            Source::Common => &FOLDERID_CommonPrograms,
            _ => return None,
        })?;
        // Reject non-local volumes, reparse points and redirected ancestors
        // before following the root. Release all holds once armed, allowing
        // a user or installer to rename or replace the directory normally.
        let held = Directory::open(&path).ok()?;
        let id = held.identity().ok()?;
        let flags = FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: known local directory, held during setup. This API returns
        // only a change bit, never filenames or their contents.
        let handle =
            unsafe { FindFirstChangeNotificationW(&HSTRING::from(path.to_str()?), true, flags) }
                .ok()?;
        Some(Self { handle, path, id })
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        // SAFETY: sole owner, released with the matching notification API.
        let _ = unsafe { FindCloseChangeNotification(self.handle) };
    }
}

struct Registration {
    key: HKEY,
    event: HANDLE,
}
impl Registration {
    fn arm(&self) -> bool {
        // SAFETY: same thread for the subscription lifetime. Only direct
        // child-key names matter, never arbitrary per-application values.
        unsafe {
            RegNotifyChangeKeyValue(
                self.key,
                false,
                REG_NOTIFY_CHANGE_NAME,
                Some(self.event),
                true,
            )
        }
        .is_ok()
    }

    fn open(source: Source) -> Option<Self> {
        let (root, access) = match source {
            Source::User => (HKEY_CURRENT_USER, KEY_NOTIFY),
            Source::Machine64 => (HKEY_LOCAL_MACHINE, KEY_NOTIFY | KEY_WOW64_64KEY),
            Source::Machine32 => (HKEY_LOCAL_MACHINE, KEY_NOTIFY | KEY_WOW64_32KEY),
            _ => return None,
        };
        let mut key = HKEY::default();
        // SAFETY: fixed path and valid output. No key creation, value reads
        // or writes, including on installations without this per-user key.
        unsafe {
            RegOpenKeyExW(
                root,
                w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
                None,
                access,
                &mut key,
            )
        }
        .ok()
        .ok()?;
        // SAFETY: unnamed, non-inheritable auto-reset event for this key.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
            // SAFETY: opened above, no pending event yet.
            let _ = unsafe { RegCloseKey(key) };
            return None;
        };
        let subscription = Self { key, event };
        subscription.arm().then_some(subscription)
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: close the key and its outstanding notification first.
        // This worker alone owns the event and never waits during teardown.
        unsafe {
            let _ = RegCloseKey(self.key);
            let _ = CloseHandle(self.event);
        }
    }
}

enum Watch {
    Folder(Folder),
    Registration(Registration),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Signal {
    Idle,
    Changed,
    Lost,
}

impl Watch {
    fn open(source: Source) -> Option<Self> {
        match source {
            Source::Personal | Source::Common => Folder::open(source).map(Self::Folder),
            _ => Registration::open(source).map(Self::Registration),
        }
    }
    fn poll(&self) -> Signal {
        let handle = match self {
            Self::Folder(dir) => dir.handle,
            Self::Registration(reg) => reg.event,
        };
        // SAFETY: handle owned here; nonblocking and polled only from the
        // original worker. No rearm until the preceding signal was consumed.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_TIMEOUT => Signal::Idle,
            WAIT_OBJECT_0 => {
                let armed = match self {
                    Self::Folder(dir) => {
                        // SAFETY: the successful wait consumed this signal.
                        unsafe { FindNextChangeNotification(dir.handle) }.is_ok()
                    }
                    Self::Registration(reg) => reg.arm(),
                };
                if armed { Signal::Changed } else { Signal::Lost }
            }
            _ => Signal::Lost,
        }
    }
}

struct Slot {
    source: Source,
    watch: Option<Watch>,
    retry_at: Duration,
}

impl Slot {
    fn new(source: Source) -> Self {
        Self {
            source,
            watch: Watch::open(source),
            retry_at: RETRY,
        }
    }

    fn retry(&mut self, now: Duration) {
        if self.watch.is_none() && now >= self.retry_at {
            self.watch = Watch::open(self.source);
            self.retry_at = now + RETRY;
            if self.watch.is_some() {
                log::info!("s2c-programs: observer restored {:?}", self.source);
            }
        }
    }
    fn lost(&mut self, now: Duration) {
        self.watch = None;
        self.retry_at = now + RETRY;
        log::warn!(
            "s2c-programs: observer lost {:?}, periodic rescan retained",
            self.source
        );
    }
    fn sample(&mut self, batch: &mut Batch, now: Duration) {
        self.retry(now);
        if let Some(watch) = self.watch.as_ref() {
            let signal = watch.poll();
            if signal != Signal::Idle {
                // A lost handle may have coincided with a final real change.
                // Conservatively rescan, but never infer absence from a signal.
                batch.note(self.source, now);
                if signal == Signal::Lost {
                    self.lost(now);
                }
            }
        }
    }

    fn publish(&mut self, mask: u8, now: Duration) -> bool {
        if mask & self.source.flag() == 0 {
            return false;
        }
        if let Some(Watch::Folder(dir)) = &self.watch {
            if notify_name(&dir.path).is_none() {
                return false;
            }
            if notify_parent(&dir.path, &dir.id) {
                return true;
            }
            // A reparented or newly redirected folder requires a new anchor.
            self.lost(now);
        }
        false
    }
}

/// Piggyback on the lifetime of the existing package observer. It remains
/// useful if WinRT package subscriptions are missing on a reduced image.
/// Shutdown disconnects the sender, with no polling or waiting on the UI.
pub(in super::super) fn observe(stop: &Receiver<()>) {
    let mut watches = Source::ALL.map(Slot::new);
    let active = watches
        .iter()
        .filter(|slot| slot.watch.is_some())
        .fold(0, |mask, slot| mask | slot.source.flag());
    log::info!("s2c-programs: subscribed={active:02x}, periodic rescan retained");
    let start = Instant::now();
    let mut batch = Batch::default();
    while matches!(stop.recv_timeout(POLL), Err(RecvTimeoutError::Timeout)) {
        let now = start.elapsed();
        for slot in &mut watches {
            slot.sample(&mut batch, now);
        }
        if let Some(why) = batch.take(now) {
            let mut notified = 0;
            if let Invalidate::Changed(mask) = why {
                for slot in &mut watches {
                    if slot.publish(mask, now) {
                        notified |= slot.source.flag();
                    }
                }
            }
            log::info!(
                "s2c-programs: catalog invalidated cause={why:?} parent_notifications={notified:02x}"
            );
            // The catalog worker serializes scans and retains one pending
            // forced rerun. Only its complete snapshots can retire a link.
            app_catalog::programs_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn no_event_never_schedules_work() {
        let mut batch = Batch::default();
        for now in [0, 250, 500, 2000, 5000, 60000] {
            assert_eq!(batch.take(t(now)), None);
        }
    }

    #[test]
    fn changes_for_one_install_are_coalesced_by_origin() {
        let mut batch = Batch::default();
        batch.note(Source::Machine64, t(0));
        batch.note(Source::Common, t(250));
        batch.note(Source::Common, t(500));
        assert_eq!(batch.take(t(999)), None);
        assert_eq!(batch.take(t(1000)), Some(Invalidate::Changed(10)));
        assert_eq!(batch.take(t(1001)), None);
        assert_eq!(batch.take(t(5499)), None);
        assert_eq!(batch.take(t(5500)), Some(Invalidate::Settled));
        assert_eq!(batch.take(t(60000)), None);
    }

    #[test]
    fn install_spanning_two_windows_replaces_the_settle_deadline() {
        let mut batch = Batch::default();
        batch.note(Source::Machine32, t(5));
        assert_eq!(batch.take(t(505)), Some(Invalidate::Changed(16)));
        batch.note(Source::Personal, t(4900));
        assert_eq!(batch.take(t(5005)), None);
        assert_eq!(batch.take(t(5400)), Some(Invalidate::Changed(1)));
        assert_eq!(batch.take(t(9900)), Some(Invalidate::Settled));
    }

    #[test]
    fn continuous_notifications_have_a_bounded_rate_and_latency() {
        let mut batch = Batch::default();
        let mut work = Vec::new();
        for tick in 0..40 {
            let now = t(tick * 250);
            batch.note(Source::User, now);
            if let Some(why) = batch.take(now) {
                assert_eq!(why, Invalidate::Changed(4));
                work.push(tick);
            }
        }
        assert_eq!(work, [8, 17, 26, 35]);
        assert_eq!(batch.take(t(10250)), Some(Invalidate::Changed(4)));
        assert_eq!(batch.take(t(14750)), Some(Invalidate::Settled));
    }

    #[test]
    fn a_worker_only_owns_its_session_and_its_own_follow_up() {
        let mut first = Batch::default();
        let mut second = Batch::default();
        first.note(Source::Personal, t(100));
        second.note(Source::User, t(170));
        assert_eq!(first.take(t(700)), Some(Invalidate::Changed(1)));
        assert_eq!(second.take(t(700)), Some(Invalidate::Changed(4)));
        assert_eq!(first.take(t(5100)), Some(Invalidate::Settled));
        assert_eq!(second.take(t(5100)), None);
        assert_eq!(second.take(t(5170)), Some(Invalidate::Settled));
    }

    #[test]
    fn an_unavailable_registration_never_publishes_a_shell_event() {
        let mut slot = Slot {
            source: Source::Machine32,
            watch: None,
            retry_at: RETRY,
        };
        let mut batch = Batch::default();
        slot.sample(&mut batch, t(0));
        assert_eq!(batch.take(t(5000)), None);
        assert!(!slot.publish(31, t(5000)));
        slot.lost(t(7000));
        assert_eq!(slot.retry_at, t(67000));
        assert!(slot.watch.is_none());
    }

    #[test]
    fn parent_notification_requires_one_complete_utf16_path() {
        assert!(notify_name(Path::new(r"Programs\A")).is_none());
        assert!(notify_name(Path::new("C:\\a\0b")).is_none());
        let prefix = r"C:\";
        assert!(notify_name(Path::new(&format!("{prefix}{}", "😀".repeat(128)))).is_some());
        assert!(notify_name(Path::new(&format!("{prefix}{}a", "😀".repeat(128)))).is_none());
    }
}
