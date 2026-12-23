//! Tells the desktop when a file type went to another program. Windows' own dialogs, 设置 and the
//! programs themselves all end in the registry, and `SHCNE_ASSOCCHANGED` does not come from every
//! one of them, so the places there are watched. A change is only a hint: these keys also hold
//! much that has nothing to do with icons, so the icons' places are compared before anyone moves.

use std::ops::ControlFlow;
use std::sync::Once;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, REG_OPTION_NON_VOLATILE, RegCreateKeyExW, RegNotifyChangeKeyValue,
    RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
use windows::core::PCWSTR;

use super::super::ffi::wide;
use super::super::open_rules::registry::Key;
use super::super::{taskbar_pins::ComGuard, type_icon};

/// Posted to the desktop: some type has another icon now.
pub(super) const MOVED: u32 = super::WM_APP + 0x268;

/// What a person chose for a type, what is registered for them, what is registered for everybody.
const KEYS: [(HKEY, &str); 3] = [
    (
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts",
    ),
    (HKEY_CURRENT_USER, r"Software\Classes"),
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\Classes"),
];

/// A choice is several values, an installation thousands. Looked at when nothing was written for
/// that long, or after [`AT_LATEST`] all the same.
const QUIET: Duration = Duration::from_millis(400);
const AT_LATEST: Duration = Duration::from_secs(2);

/// Begins to watch, once in this process.
pub(super) fn watch() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("s2c-type-watch".into())
            .spawn(|| {
                let _com = ComGuard::init();
                run(&KEYS, || {
                    if type_icon::moved() {
                        super::post_self(MOVED, 0, 0);
                    }
                    ControlFlow::Continue(())
                });
                log::warn!("s2c-desktop: nobody watches the file types any more");
            });
        if let Err(err) = spawned {
            log::warn!("s2c-desktop: nobody can watch the file types: {err}");
        }
    });
}

/// A key with everything below it, and the event that says something in it was written.
struct Watched {
    key: Key,
    event: HANDLE,
}

impl Watched {
    fn open(root: HKEY, sub: &str) -> Option<Self> {
        let sub = wide(sub);
        let mut key = HKEY::default();
        // A new account has no `FileExts` yet, and the first choice makes it: made here, it can be
        // watched from the start. The keys for everybody are there and are only opened.
        // SAFETY: the name outlives the call; `key` is a valid out pointer.
        let opened = unsafe {
            if root == HKEY_LOCAL_MACHINE {
                RegOpenKeyExW(root, PCWSTR(sub.as_ptr()), None, KEY_NOTIFY, &raw mut key)
            } else {
                RegCreateKeyExW(
                    root,
                    PCWSTR(sub.as_ptr()),
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_NOTIFY,
                    None,
                    &raw mut key,
                    None,
                )
            }
        };
        if let Err(err) = opened.ok() {
            log::warn!("s2c-desktop: a key with file types can't be watched: {err}");
            return None;
        }
        let key = Key::own(key);
        // SAFETY: an unnamed event of our own that goes back by itself.
        let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }.ok()?;
        let watched = Self { key, event };
        watched.arm().then_some(watched)
    }

    /// Asks for the next change. Always on the thread that waits: the registry ends the request
    /// with the thread that made it.
    fn arm(&self) -> bool {
        // SAFETY: an open key with the right to be told, and an event that lives as long.
        let asked = unsafe {
            RegNotifyChangeKeyValue(
                self.key.raw(),
                true,
                REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                Some(self.event),
                true,
            )
        };
        asked.is_ok()
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        // SAFETY: our own event. The request on it ends when the key is closed or the thread ends.
        let _ = unsafe { CloseHandle(self.event) };
    }
}

/// Waits for changes below `keys` and calls `look` after each burst of them, until it breaks off
/// or nothing can be watched any more.
fn run(keys: &[(HKEY, &str)], mut look: impl FnMut() -> ControlFlow<()>) {
    let mut watched: Vec<Watched> = keys
        .iter()
        .filter_map(|(root, sub)| Watched::open(*root, sub))
        .collect();
    let mut burst: Option<Instant> = None;
    while !watched.is_empty() {
        let events: Vec<HANDLE> = watched.iter().map(|w| w.event).collect();
        let wait = burst.map_or(INFINITE, |since| {
            QUIET
                .min(AT_LATEST.saturating_sub(since.elapsed()))
                .as_millis() as u32
        });
        // SAFETY: open events of our own, and fewer than 64.
        let woken = unsafe { WaitForMultipleObjects(&events, false, wait) };
        let which = (woken.0.wrapping_sub(WAIT_OBJECT_0.0)) as usize;
        if let Some(changed) = watched.get(which) {
            burst.get_or_insert_with(Instant::now);
            if !changed.arm() {
                watched.swap_remove(which);
            }
        } else if woken != WAIT_TIMEOUT {
            return;
        }
        let over = burst.is_some_and(|since| woken == WAIT_TIMEOUT || since.elapsed() >= AT_LATEST);
        if over {
            burst = None;
            if look().is_break() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::open_rules::registry::TestKey;
    use super::*;
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};

    /// The dialog writes a choice as a deleted key, a new one and several values: one look, soon
    /// after the last of them, and none while nothing is written.
    #[test]
    fn a_choice_is_looked_at_once_and_soon() {
        let key = TestKey::new("type_watch");
        let below = key.path("FileExts");
        let (tell, told) = sync_channel(16);
        let (end, ended) = sync_channel::<()>(1);
        let watcher = std::thread::spawn(move || {
            // The key isn't there yet, as in a new account.
            run(&[(HKEY_CURRENT_USER, &below)], || {
                tell.send(Instant::now()).unwrap();
                if ended.try_recv().is_ok() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            });
        });
        let ready = Instant::now();
        while super::super::super::open_rules::registry::open(
            HKEY_CURRENT_USER,
            &key.path("FileExts"),
        )
        .is_none()
        {
            assert!(ready.elapsed() < Duration::from_secs(5), "nobody watches");
            std::thread::sleep(Duration::from_millis(5));
        }
        // The request follows the opening by microseconds.
        std::thread::sleep(Duration::from_millis(50));
        let nothing = told.recv_timeout(QUIET * 2);
        assert_eq!(
            nothing.err(),
            Some(RecvTimeoutError::Timeout),
            "nothing was written"
        );

        let choose = |program: &str| {
            key.remove(r"FileExts\.jpg\UserChoice");
            key.set(r"FileExts\.jpg\UserChoice", Some("ProgId"), program);
            key.set(r"FileExts\.jpg\UserChoice", Some("Hash"), "KqnWydCg77E=");
            Instant::now()
        };
        let written = choose("PBrush");
        let seen = told.recv_timeout(AT_LATEST * 2).unwrap();
        assert!(seen >= written, "before the last value");
        assert!(seen - written < AT_LATEST, "after {:?}", seen - written);
        assert!(told.recv_timeout(QUIET * 2).is_err(), "more than one look");

        // The next choice is seen as well.
        end.send(()).unwrap();
        choose("PhotoViewer");
        told.recv_timeout(AT_LATEST * 2).unwrap();
        watcher.join().unwrap();
    }

    /// An installation writes for minutes. The desktop doesn't wait for its end.
    #[test]
    fn a_long_burst_is_looked_at_in_between() {
        let key = TestKey::new("type_watch_burst");
        key.set("Classes", None, "");
        let below = key.path("Classes");
        let (tell, told) = sync_channel(16);
        let watcher = std::thread::spawn(move || {
            run(&[(HKEY_CURRENT_USER, &below)], || {
                tell.send(()).unwrap();
                ControlFlow::Break(())
            });
        });
        std::thread::sleep(Duration::from_millis(100));
        let began = Instant::now();
        let mut n = 0u32;
        while told.try_recv().is_err() {
            assert!(began.elapsed() < AT_LATEST * 3, "never looked at");
            key.set(r"Classes\App", Some("n"), &n.to_string());
            n += 1;
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(began.elapsed() + Duration::from_millis(200) >= AT_LATEST);
        watcher.join().unwrap();
    }

    #[test]
    fn a_key_that_cannot_be_opened_does_not_keep_a_thread() {
        run(
            &[(HKEY_LOCAL_MACHINE, r"SOFTWARE\S2C-SV09-Test-not-there")],
            || panic!("nothing to look at"),
        );
    }
}
