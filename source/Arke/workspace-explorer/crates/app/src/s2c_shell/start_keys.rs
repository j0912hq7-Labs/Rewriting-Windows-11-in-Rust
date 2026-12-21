//! Start shortcut ownership belongs to the shell message queue. Register before
//! the immersive runtime opens its own UI. The modifier-only VK=0 registration
//! is optional. Retain the observed Win-up fallback when it is unsupported.
use super::ffi::{
    self, HWND, MOD_CONTROL, MOD_NOREPEAT, MOD_WIN, MSG, VK_ESCAPE, VK_LWIN, VK_RWIN,
    WM_APP_S2C_TOGGLE_START, WM_HOTKEY,
};
use std::cell::Cell;
use std::ptr::null_mut;

use super::window_cycle::Window;
pub(super) mod activation;
pub(super) mod logo;
mod scope;
mod search;

pub(super) fn physical(flags: u32) -> bool {
    scope::physical(flags)
}

pub(super) fn ordinary_origin(window: Window) -> bool {
    scope::ordinary_window(window).is_some()
}

pub(super) fn hidden_search(window: Window) -> bool {
    scope::cloaked_search(window).is_some()
}

pub(super) const EXACT_START: usize = 3;
#[derive(Clone, Copy)]
struct Request {
    origin: Window,
    time: u32,
}
impl Request {
    fn accepts(self, posted: u32, now: u32, current: Option<Window>) -> bool {
        self.time == posted && now.wrapping_sub(posted) <= WINDOW_MS && current == Some(self.origin)
    }
}

fn pressed(key: u32) -> bool {
    // SAFETY: check known modifier states, never translate or inspect text.
    unsafe { ffi::GetAsyncKeyState(key as i32) < 0 }
}
fn exact_ctrl_esc(held: impl Fn(u32) -> bool) -> bool {
    held(0x11) && ![0x10, 0x12, VK_LWIN, VK_RWIN].into_iter().any(held)
}
fn queue(tray: HWND, origin: Window, time: u32) -> bool {
    if tray.is_null()
        || super::foreground::window(tray).is_none_or(|owner| owner.pid != std::process::id())
    {
        return false;
    }
    // SAFETY: the existing hook runs on the tray thread. The queued command
    // contains only a fixed action and timestamp. Never send to a foreign HWND.
    let accepted =
        unsafe { ffi::PostMessageW(tray, WM_APP_S2C_TOGGLE_START, EXACT_START, time as isize) }
            != 0;
    if accepted {
        EXACT.set(Some(Request { origin, time }));
    }
    accepted
}
pub(super) fn take_exact(time: u32) -> Option<Window> {
    // SAFETY: GetTickCount64 takes no pointer arguments.
    let now = unsafe { ffi::GetTickCount64() } as u32;
    let request = EXACT.get().filter(|r| r.time == time)?;
    EXACT.set(None);
    // Retain the physical origin while USER32 is transferring the foreground.
    // The handoff revalidates both parties, input stamp and age before use.
    if now.wrapping_sub(time) > WINDOW_MS {
        log::info!("s2c-start: exact Ctrl+Esc rejected=Expired");
        return None;
    }
    if super::installation::native_desktop() && super::is_shell_owner() {
        return Some(request.origin);
    }
    request
        .accepts(time, now, scope::current())
        .then_some(request.origin)
}

/// Native shell notifications can acknowledge a genuine Ctrl+Esc command
/// before release. They never create a physical request by themselves.
pub(super) fn pending_exact() -> Option<u32> {
    EXACT.get().map(|event| event.time)
}

fn released_ctrl_escape(
    held: Option<Request>,
    time: u32,
    current: Option<Window>,
) -> Option<Window> {
    let held = held?;
    held.accepts(held.time, time, current)
        .then_some(held.origin)
}

/// Both transitions stay with USER32. On 29716, by Escape-up the foreground
/// can already be the cloaked search broker. Queue only the first exact down
/// from an ordinary foreground. No release, repeat or injected input can add
/// another activation. A failed enqueue has a same-queue release fallback.
fn observe_escape(tray: HWND, down: bool, time: u32) {
    if down {
        if ESCAPE_HELD.get() || !exact_ctrl_esc(pressed) {
            return;
        }
        if let Some(origin) = scope::current() {
            ESCAPE_HELD.set(true);
            let posted = queue(tray, origin, time);
            DEFERRED_ESCAPE.set((!posted).then_some(Request { origin, time }));
            if posted {
                activation::exact_escape(tray, origin, time);
            } else {
                ESCAPE_NOTICE.set(Some("initial-queue-unavailable"));
            }
        } else {
            ESCAPE_NOTICE.set(Some("no-verified-foreground"));
        }
        return;
    }
    if !ESCAPE_HELD.replace(false) {
        return;
    }
    let pending = DEFERRED_ESCAPE.take();
    if pending.is_some()
        && exact_ctrl_esc(pressed)
        && let Some(origin) = released_ctrl_escape(pending, time, scope::current())
    {
        let _ = queue(tray, origin, time);
    }
}

/// Only a physical Escape in a clean Ctrl+Esc gesture qualifies. The in-place
/// shell lets USER32 receive both transitions. A preceding Shift always leaves
/// Ctrl+Shift+Esc with Task Manager.
pub(super) fn escape(tray: HWND, down: bool, flags: u32, time: u32) -> bool {
    if OWNED.get()[1] || !scope::physical(flags) {
        return false;
    }
    if super::installation::native_desktop() && super::is_shell_owner() {
        observe_escape(tray, down, time);
        return false;
    }
    if !down {
        return ESCAPE_HELD.replace(false) && scope::current().is_some();
    }
    if ESCAPE_HELD.get() {
        let held = exact_ctrl_esc(pressed) && scope::current().is_some();
        ESCAPE_HELD.set(held);
        return held;
    }
    if !exact_ctrl_esc(pressed) {
        return false;
    }
    let Some(origin) = scope::current() else {
        return false;
    };
    let accepted = queue(tray, origin, time);
    ESCAPE_HELD.set(accepted);
    accepted
}

const WIN: i32 = 0x53a9;
const CTRL_ESC: i32 = 0x53aa;
const SHORTCUTS: [(i32, u32, u32, &str); 2] = [
    (WIN, MOD_WIN, 0, "Win"),
    (CTRL_ESC, MOD_CONTROL, VK_ESCAPE as u32, "Ctrl+Esc"),
];
const WINDOW_MS: u32 = 320;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gesture {
    Tap,
    Chord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WinState {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug)]
struct Release {
    time: u32,
    gesture: Gesture,
}

thread_local! {
    static SEARCH: Cell<search::Bindings> = const { Cell::new(search::Bindings::EMPTY) };
    static INBOX: Cell<bool> = const { Cell::new(false) };
    static OWNED: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    static LAST: Cell<Option<Release>> = const { Cell::new(None) };
    static FALLBACK: Cell<Option<u32>> = const { Cell::new(None) };
    static EXACT: Cell<Option<Request>>=const{Cell::new(None)};
    static DEFERRED_ESCAPE: Cell<Option<Request>>=const{Cell::new(None)};
    static ESCAPE_HELD:Cell<bool>=const{Cell::new(false)};
    static ESCAPE_NOTICE: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// Coalesce a fixed diagnostic outside the existing input callback.
fn report_escape_notice() {
    if let Some(reason) = ESCAPE_NOTICE.take() {
        log::info!("s2c-start: exact Ctrl+Esc pending_note={reason}");
    }
}

fn update_search(active: bool) {
    let mut keys = SEARCH.get();
    keys.update(
        active,
        |id, flags, vk| {
            // SAFETY: desktop thread registration, no cross-process input.
            let registered = unsafe { ffi::RegisterHotKey(null_mut(), id, flags, vk) } != 0;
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
            // SAFETY: this same thread previously registered this ID.
            let released = unsafe { ffi::UnregisterHotKey(null_mut(), id) } != 0;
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

pub(super) fn register() {
    let native = super::installation::has_inbox_start();
    INBOX.set(native);
    if native {
        log::info!("s2c-start: coexisting shell with local Start handling");
        return;
    }
    if env!("S2C_WINDOWS_BUILD") == "29716" {
        update_search(true);
    }
    let mut owned = [false; 2];
    for (i, (id, modifiers, vk, name)) in SHORTCUTS.into_iter().enumerate() {
        // SAFETY: each process-local id targets only our desktop thread's queue.
        let status = unsafe { ffi::RegisterHotKey(null_mut(), id, modifiers | MOD_NOREPEAT, vk) };
        owned[i] = status != 0;
        if owned[i] {
            log::info!("s2c-start: thread {name} registered=true");
        } else {
            log::info!(
                "s2c-start: thread {name} registered=false error={}",
                std::io::Error::last_os_error()
            );
        }
    }
    OWNED.set(owned);
}

pub(super) fn release() {
    activation::clear();
    update_search(false);
    if SEARCH.get().retry_release() {
        update_search(false);
    }
    INBOX.set(false);
    EXACT.set(None);
    DEFERRED_ESCAPE.set(None);
    ESCAPE_HELD.set(false);
    LAST.set(None);
    FALLBACK.set(None);
    let owned = OWNED.replace([false; 2]);
    for (i, (id, _, _, _)) in SHORTCUTS.into_iter().enumerate() {
        if owned[i] {
            // SAFETY: these IDs were registered by this thread.
            unsafe {
                let _ = ffi::UnregisterHotKey(null_mut(), id);
            }
        }
    }
}

/// Only the Windows modifier's release timestamp is retained. A compatibility
/// chord may have consumed its letter, making the final Win-up look bare to
/// USER32. In that case the observed chord takes precedence.
pub(super) fn win_up(time: u32, gesture: Gesture) {
    LAST.set(Some(Release { time, gesture }));
    FALLBACK.set((!INBOX.get() && gesture == Gesture::Tap).then_some(time));
}

pub(super) fn pending(time: u32) -> bool {
    FALLBACK.get() == Some(time)
}

pub(super) fn take_pending() -> bool {
    FALLBACK.take().is_some()
}

fn matches_key(id: i32, key: u32) -> bool {
    let (modifiers, vk) = (key & (0xffff & !MOD_NOREPEAT), key >> 16);
    match id {
        WIN => modifiers == MOD_WIN && matches!(vk, 0 | VK_LWIN | VK_RWIN),
        CTRL_ESC => modifiers == MOD_CONTROL && vk == VK_ESCAPE as u32,
        _ => false,
    }
}

fn is_bare(release: Option<Release>, time: u32, state: WinState) -> bool {
    if state == WinState::Down {
        // A VK=0 sent on key-down cannot yet distinguish a chord. Wait for
        // the ordinary Win-up fallback.
        return false;
    }
    match release {
        Some(up) if time.wrapping_sub(up.time) <= WINDOW_MS => up.gesture == Gesture::Tap,
        _ => true,
    }
}

pub(super) fn route(msg: &mut MSG, tray: HWND, state: WinState) {
    if msg.message != WM_HOTKEY || !msg.hwnd.is_null() || tray.is_null() {
        return;
    }
    if accepts_search(msg.w_param, msg.l_param) {
        FALLBACK.set(None);
        activation::registered_search(tray, msg.time);
        msg.hwnd = tray;
        return;
    }
    let Some(i) = SHORTCUTS
        .iter()
        .position(|(id, ..)| *id as usize == msg.w_param)
    else {
        return;
    };
    if !OWNED.get()[i] {
        return;
    }
    let (id, _, _, name) = SHORTCUTS[i];
    let code = msg.l_param as u32;
    let accepted =
        matches_key(id, code) && (id == CTRL_ESC || is_bare(LAST.get(), msg.time, state));
    log::info!("s2c-start: thread {name} received={code:#x} accepted={accepted}");
    if accepted {
        FALLBACK.set(None);
        msg.hwnd = tray;
        msg.message = WM_APP_S2C_TOGGLE_START;
        msg.w_param = 0;
        msg.l_param = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_search_uses_only_the_shell_thread_and_cancels_a_pending_tap() {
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
        let tray = std::ptr::without_provenance_mut(13);
        let other = std::ptr::without_provenance_mut(14);
        for (id, key) in ids {
            for (origin, flags, accepted) in [
                (other, MOD_WIN, false),
                (null_mut(), MOD_WIN | ffi::MOD_SHIFT, false),
                (null_mut(), MOD_WIN, true),
            ] {
                FALLBACK.set(Some(25));
                let mut msg = MSG {
                    hwnd: origin,
                    message: WM_HOTKEY,
                    w_param: id as usize,
                    l_param: (key << 16 | flags) as isize,
                    time: 26,
                    pt: ffi::POINT { x: 0, y: 0 },
                    l_private: 0,
                };
                route(&mut msg, tray, WinState::Down);
                assert_eq!(msg.hwnd == tray, accepted);
                assert_eq!(msg.message, WM_HOTKEY);
                assert_eq!(pending(25), !accepted);
            }
        }
        SEARCH.set(search::Bindings::EMPTY);
        FALLBACK.set(None);
    }

    #[test]
    fn only_the_replacement_shell_posts_a_bare_key_fallback() {
        for (inbox, gesture, forwarded) in [
            (true, Gesture::Tap, false),
            (true, Gesture::Chord, false),
            (false, Gesture::Chord, false),
            (false, Gesture::Tap, true),
        ] {
            INBOX.set(inbox);
            win_up(250, gesture);
            assert_eq!(pending(250), forwarded);
            assert_eq!(take_pending(), forwarded);
            assert!(!take_pending());
        }
        LAST.set(None);
    }

    #[test]
    fn no_start_with_another_modifying_key_or_consumed_letter() {
        assert!(matches_key(WIN, MOD_WIN));
        for key in [VK_LWIN, VK_RWIN] {
            assert!(matches_key(WIN, key << 16 | MOD_WIN | MOD_NOREPEAT));
        }
        let esc = (VK_ESCAPE as u32) << 16 | MOD_CONTROL;
        assert!(matches_key(CTRL_ESC, esc));
        assert!(!matches_key(CTRL_ESC, esc | ffi::MOD_SHIFT));
        assert!(!matches_key(WIN, esc));
        assert!(!matches_key(WIN, 0x0044_0008));
        assert!(!matches_key(WIN, MOD_CONTROL | MOD_WIN));
        assert!(!is_bare(None, 20, WinState::Down));
        let chord = Some(Release {
            time: u32::MAX - 7,
            gesture: Gesture::Chord,
        });
        assert!(!is_bare(chord, 12, WinState::Up));
        assert!(is_bare(chord, 5000, WinState::Up));
    }

    #[test]
    fn registered_message_consumes_one_release_and_no_other_queue() {
        let tray = std::ptr::without_provenance_mut(3);
        for (owned, owner, id, modifiers, held, bare, accepted) in [
            (false, null_mut(), WIN, MOD_WIN, false, true, false),
            (true, null_mut(), WIN, MOD_WIN, false, false, false),
            (true, null_mut(), WIN, MOD_WIN, true, true, false),
            (true, tray, WIN, MOD_WIN, false, true, false),
            (true, null_mut(), WIN, MOD_WIN, false, true, true),
            (true, null_mut(), CTRL_ESC, 0x001b_0002, false, false, true),
            (true, null_mut(), CTRL_ESC, 0x001b_0006, false, true, false),
        ] {
            OWNED.set([owned; 2]);
            win_up(125, if bare { Gesture::Tap } else { Gesture::Chord });
            let mut msg = MSG {
                hwnd: owner,
                message: WM_HOTKEY,
                w_param: id as usize,
                l_param: modifiers as isize,
                time: 125,
                pt: ffi::POINT { x: 0, y: 0 },
                l_private: 0,
            };
            route(
                &mut msg,
                tray,
                if held { WinState::Down } else { WinState::Up },
            );
            assert_eq!(msg.message == WM_APP_S2C_TOGGLE_START, accepted);
            if accepted {
                assert_eq!(msg.hwnd, tray);
            }
            assert_eq!(pending(125), bare && !accepted);
            assert!(!pending(124));
            assert_eq!(take_pending(), bare && !accepted);
            assert!(!take_pending());
        }
        OWNED.set([false; 2]);
        LAST.set(None);
    }

    #[test]
    fn ctrl_escape_preserves_every_other_modifier_combination() {
        let keys = [0x11, 0x10, 0x12, VK_LWIN, VK_RWIN];
        for modifiers in 0..32u32 {
            let held = |key| {
                keys.iter()
                    .position(|k| *k == key)
                    .is_some_and(|i| modifiers & (1 << i) != 0)
            };
            assert_eq!(exact_ctrl_esc(held), modifiers == 1, "mask={modifiers}");
        }
    }
    #[test]
    fn expire_on_focus_change_or_stale_message() {
        let origin = Window {
            hwnd: 30,
            pid: 31,
            tid: 32,
        };
        let q = Request {
            origin,
            time: u32::MAX - 11,
        };
        assert!(q.accepts(q.time, 18, Some(origin)));
        assert!(!q.accepts(q.time, 420, Some(origin)));
        assert!(!q.accepts(2, 18, Some(origin)));
        assert!(!q.accepts(q.time, 18, None));
        for changed in [
            Window { hwnd: 2, ..origin },
            Window { pid: 2, ..origin },
            Window { tid: 2, ..origin },
        ] {
            assert!(!q.accepts(q.time, 18, Some(changed)));
        }
    }
    #[test]
    fn native_ctrl_escape_requires_the_original_queue_and_a_fresh_release() {
        let origin = Window {
            hwnd: 30,
            pid: 31,
            tid: 32,
        };
        let held = Some(Request {
            origin,
            time: u32::MAX - 20,
        });
        assert_eq!(released_ctrl_escape(held, 1, Some(origin)), Some(origin));
        for (request, time, current) in [
            (held, 310, Some(origin)),
            (None, 2, Some(origin)),
            (held, 2, None),
            (held, 1, Some(Window { pid: 42, ..origin })),
            (held, 1, Some(Window { tid: 42, ..origin })),
            (held, 1, Some(Window { hwnd: 42, ..origin })),
        ] {
            assert_eq!(released_ctrl_escape(request, time, current), None);
        }
        EXACT.set(held);
        assert_eq!(pending_exact(), Some(u32::MAX - 20));
        EXACT.set(None);
        assert!(pending_exact().is_none());
    }

    #[test]
    fn an_injected_escape_is_not_consumed_by_either_path() {
        INBOX.set(true);
        for down in [false, true] {
            for flags in [0x10, 0x12, 0x82] {
                assert!(!escape(null_mut(), down, flags, 37));
            }
        }
        INBOX.set(false);
        assert!(!escape(null_mut(), true, 0, 37));
        assert!(EXACT.get().is_none());
        assert!(!ESCAPE_HELD.get());
    }
}
