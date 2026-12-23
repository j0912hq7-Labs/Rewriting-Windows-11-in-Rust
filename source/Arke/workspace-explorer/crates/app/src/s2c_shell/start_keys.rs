//! Shell keys by owner.
//! * win32k owns a lone Windows key, Ctrl+Esc and Win+Space. `hook` reads them.
//! * `RegisterHotKey` grants the other chords. The taskbar window holds most of them. Win+X,
//!   Win+I, Win+S and Win+Q have to be registered before the immersive runtime starts, or it
//!   takes them, and at that time there is no taskbar yet. A hidden window collects them. It is
//!   a window and not the thread, because the message loop of a menu drops thread messages.
use super::ffi::{self, HWND, LPARAM, LRESULT, WM_HOTKEY, WPARAM, wide};
use std::cell::Cell;
use std::ptr::null_mut;
use windows::Win32::UI::WindowsAndMessaging::{GetMessageTime, InSendMessage};

mod gesture;
pub(super) mod hook;
mod search;

pub(super) use gesture::Chord;

/// `wParam` of `WM_APP_S2C_TOGGLE_START`: the hook recognised the Windows key or Ctrl+Esc and
/// `lParam` is the tick count of that key. Zero stays with the command line.
pub(super) const BY_KEY: usize = 1;
/// `wParam` of `WM_APP_S2C_TOGGLE_START`: Escape while Start has no keyboard.
pub(super) const DISMISS: usize = 2;

thread_local! {
    static INBOX: Cell<HWND> = const { Cell::new(null_mut()) };
    static SEARCH: Cell<search::Bindings> = const { Cell::new(search::Bindings::EMPTY) };
    static FINISHED: Cell<Option<u32>> = const { Cell::new(None) };
    static SERVING: Cell<Option<u32>> = const { Cell::new(None) };
}

/// Who asks for Start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// The hook read the Windows key or Ctrl+Esc.
    Key,
    /// `SC_TASKLIST`, `HSHELL_TASKMAN` or the command line. win32k sends the first two for a key
    /// it handled itself, which needs both the hook and the immersive listener to be absent.
    /// Other programs use them to open Start.
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    /// Pressed while the previous request was still being carried out. The user saw nothing yet
    /// and pressed again. Toggling twice would close the menu at once.
    Impatient,
    /// The desktop thread was busy for so long that the menu would come as a surprise.
    Late,
    /// The same press on the other route.
    Echo,
}

const LATE_MS: i32 = 5_000;
const ECHO_MS: u32 = 200;

/// `time` is when the key was read or the message was sent.
fn judge(source: Source, time: u32, finished: Option<u32>, now: u32) -> Result<(), Refusal> {
    if now.wrapping_sub(time).cast_signed() > LATE_MS {
        return Err(Refusal::Late);
    }
    match finished {
        Some(end) if end.wrapping_sub(time).cast_signed() >= 0 => Err(Refusal::Impatient),
        Some(end) if source == Source::System && now.wrapping_sub(end) < ECHO_MS => {
            Err(Refusal::Echo)
        }
        _ => Ok(()),
    }
}

fn tick() -> u32 {
    // SAFETY: reads the monotonic tick count. The truncated value matches message times.
    unsafe { ffi::GetTickCount64() as u32 }
}

/// When the message in work was posted. One that was sent counts as new.
pub(super) fn sent_at() -> u32 {
    // SAFETY: both read the state of the message this thread is handling.
    unsafe {
        if InSendMessage().as_bool() {
            tick()
        } else {
            GetMessageTime().cast_unsigned()
        }
    }
}

/// Whether this request opens or closes Start. A refusal always leaves a line in the log.
pub(super) fn accept(source: Source, time: u32) -> bool {
    SERVING.set(Some(time));
    if let Err(reason) = judge(source, time, FINISHED.get(), tick()) {
        log::info!("s2c-start: request from {source:?} ignored, {reason:?}");
        return false;
    }
    super::startup_gate::start_allowed()
}

/// The keyboard is where this request wants it. What the user typed since then may follow.
pub(super) fn keyboard_settled() {
    if let Some(time) = SERVING.take() {
        hook::served(time);
    }
}

/// The menu has been opened or closed on a request from the keyboard.
pub(super) fn finished() {
    FINISHED.set(Some(tick()));
}

/// Hand a key message to the taskbar, which carries out all of them.
pub(super) fn forward(msg: u32, w: WPARAM, l: LPARAM) {
    let tray = hook::tray();
    // SAFETY: a message without pointers between two windows of this thread. Before the
    // taskbar exists there is nothing to open, and a null window must not be posted to.
    if !tray.is_null() && unsafe { ffi::PostMessageW(tray, msg, w, l) } == 0 {
        log::warn!(
            "s2c-start: key message {msg:#x} id={w:#x} not delivered: {}",
            std::io::Error::last_os_error()
        );
    }
}

// SAFETY: USER32 calls it for the one window of its class.
unsafe extern "system" fn inbox_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_HOTKEY {
        forward(msg, w, l);
        return 0;
    }
    // SAFETY: forwards the original parameters of this window.
    unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) }
}

/// The hidden window that holds the early registrations of this thread.
pub(super) fn inbox() -> HWND {
    if !INBOX.get().is_null() {
        return INBOX.get();
    }
    let class = wide("S2CShellKeys");
    // SAFETY: class name and structure live through both calls. The window belongs to the
    // desktop thread and is destroyed in `release`.
    let hwnd = unsafe {
        let instance = ffi::GetModuleHandleW(std::ptr::null());
        let mut info: ffi::WNDCLASSEXW = std::mem::zeroed();
        info.cb_size = size_of::<ffi::WNDCLASSEXW>() as u32;
        info.lpfn_wnd_proc = Some(inbox_proc);
        info.h_instance = instance;
        info.lpsz_class_name = class.as_ptr();
        let _ = ffi::RegisterClassExW(&raw const info);
        ffi::CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            ffi::HWND_MESSAGE,
            null_mut(),
            instance,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        log::warn!(
            "s2c-start: no window for early hotkeys: {}",
            std::io::Error::last_os_error()
        );
    }
    INBOX.set(hwnd);
    hwnd
}

fn update_search(active: bool) {
    let hwnd = inbox();
    if hwnd.is_null() {
        return;
    }
    let mut keys = SEARCH.get();
    keys.update(
        active,
        |id, flags, vk| {
            // SAFETY: a fixed ID on this thread's own window.
            let registered = unsafe { ffi::RegisterHotKey(hwnd, id, flags, vk) } != 0;
            if registered {
                log::info!("s2c-search: id={id} registered=true");
            } else {
                log::warn!(
                    "s2c-search: id={id} registered=false error={}",
                    std::io::Error::last_os_error()
                );
            }
            registered
        },
        |id| {
            // SAFETY: this same window registered the ID.
            let released = unsafe { ffi::UnregisterHotKey(hwnd, id) } != 0;
            if !released {
                log::warn!(
                    "s2c-search: cannot release id={id} error={}",
                    std::io::Error::last_os_error()
                );
            }
            released
        },
    );
    SEARCH.set(keys);
}

pub(super) fn accepts_search(id: usize, code: isize) -> bool {
    SEARCH.get().accepts(id, code)
}

/// Before the immersive runtime starts.
pub(super) fn register() {
    if super::installation::has_inbox_start() {
        log::info!("s2c-start: coexisting shell with local Start handling");
    } else if env!("S2C_WINDOWS_BUILD") == "29716" {
        update_search(true);
    }
}

pub(super) fn release() {
    hook::stop();
    if !INBOX.get().is_null() {
        update_search(false);
        // SAFETY: created by this thread. Destroying it drops any registration left on it.
        unsafe {
            let _ = ffi::DestroyWindow(INBOX.replace(null_mut()));
        }
    }
    FINISHED.set(None);
    SERVING.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_request_after_start_up_is_always_accepted() {
        for source in [Source::Key, Source::System] {
            for time in [0, 7, u32::MAX] {
                assert_eq!(judge(source, time, None, time), Ok(()));
            }
        }
    }

    #[test]
    fn a_second_press_while_the_menu_is_opening_does_not_close_it() {
        // Pressed at 1000, the menu stood at 1400, pressed again at 1200.
        let key = |time, end, now| judge(Source::Key, time, Some(end), now);
        assert_eq!(key(1200, 1400, 1405), Err(Refusal::Impatient));
        // A press the user made after seeing the menu closes it, however soon.
        assert_eq!(key(1401, 1400, 1402), Ok(()));
        // The tick count can wrap between the two.
        assert_eq!(key(u32::MAX - 5, 20, 30), Err(Refusal::Impatient));
        assert_eq!(key(25, u32::MAX - 5, 30), Ok(()));
    }

    #[test]
    fn a_request_from_a_long_hang_is_dropped_but_a_slow_sign_in_is_not() {
        for source in [Source::Key, Source::System] {
            assert_eq!(judge(source, 1_000, None, 6_000), Ok(()));
            assert_eq!(judge(source, 1_000, None, 6_001), Err(Refusal::Late));
            // Two clocks that disagree by a tick are not a wrap.
            assert_eq!(judge(source, 1_016, None, 1_000), Ok(()));
        }
    }

    #[test]
    fn one_press_cannot_arrive_on_both_routes() {
        // The hook was first, the system message waited in the queue behind it.
        assert_eq!(
            judge(Source::System, 4_990, Some(5_000), 5_001),
            Err(Refusal::Impatient)
        );
        // Closing takes no time at all, so the message can also come a moment later.
        assert_eq!(
            judge(Source::System, 5_002, Some(5_000), 5_003),
            Err(Refusal::Echo)
        );
        // The other order.
        assert_eq!(
            judge(Source::Key, 4_990, Some(5_000), 5_010),
            Err(Refusal::Impatient)
        );
        // Without a hook every press comes from the system. The next one counts.
        assert_eq!(judge(Source::System, 5_200, Some(5_000), 5_201), Ok(()));
    }

    #[test]
    fn key_messages_to_other_windows_reach_the_taskbar_unchanged_and_once() {
        use crate::s2c_shell::desktop::progman_wnd_proc_inner;
        use std::sync::atomic::Ordering;
        use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW};

        let code = (i32::from(b'X') << 16 | ffi::MOD_WIN as i32) as LPARAM;
        // The low four bits of a system command belong to Windows.
        let list = (ffi::WM_SYSCOMMAND, ffi::SC_TASKLIST | 2, 0);
        let early = inbox();
        assert!(!early.is_null());
        assert_eq!(early, inbox(), "one window for the life of the shell");
        let class = wide("STATIC");
        // SAFETY: two invisible message-only windows of this thread, destroyed below.
        unsafe {
            // Too early: there is no taskbar to open anything.
            assert_eq!(ffi::SendMessageW(early, WM_HOTKEY, 4, code), 0);
            let tray = ffi::CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                ffi::HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!tray.is_null());
            hook::TRAY.store(tray as usize, Ordering::Release);
            assert_eq!(ffi::SendMessageW(early, WM_HOTKEY, 4, code), 0);
            // win32k asks the shell window for Start when nobody listens for the key.
            assert_eq!(
                progman_wnd_proc_inner(null_mut(), list.0, list.1, list.2),
                0
            );
            hook::TRAY.store(0, Ordering::Release);
            let mut msg = MSG::default();
            let owner = windows::Win32::Foundation::HWND(tray);
            for sent in [(WM_HOTKEY, 4, code), list] {
                let mut next = || {
                    PeekMessageW(&raw mut msg, Some(owner), sent.0, sent.0, PM_REMOVE)
                        .as_bool()
                        .then_some((msg.message, msg.wParam.0, msg.lParam.0))
                };
                assert_eq!(next(), Some(sent));
                assert_eq!(next(), None, "one press, one message");
            }
            let _ = ffi::DestroyWindow(tray);
            let _ = ffi::DestroyWindow(INBOX.replace(null_mut()));
        }
    }

    #[test]
    fn only_registered_search_chords_are_accepted() {
        let mut keys = search::Bindings::EMPTY;
        let mut ids = vec![];
        keys.update(
            true,
            |id, _, key| {
                ids.push((id, key));
                true
            },
            |_| unreachable!(),
        );
        SEARCH.set(keys);
        for (id, key) in ids {
            let code = |flags: u32| (key << 16 | flags) as isize;
            assert!(accepts_search(id as usize, code(ffi::MOD_WIN)));
            assert!(!accepts_search(
                id as usize,
                code(ffi::MOD_WIN | ffi::MOD_SHIFT)
            ));
        }
        SEARCH.set(search::Bindings::EMPTY);
    }
}
