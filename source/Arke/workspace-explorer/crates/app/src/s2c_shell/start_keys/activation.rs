//! Handle the normal desktop activation opportunity before USER32 routes a
//! completed shortcut to a native broker. A key-down alone cannot activate
//! anything. No alternate input queue, synthetic events, or foreground locks.
use super::super::{ffi, foreground, installation, start_handoff, taskbar, window_cycle::Window};
use super::{INBOX, OWNED, SHORTCUTS, logo, scope};
use std::cell::Cell;
use std::ptr::null_mut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press {
    origin: Window,
    input: u32,
}

impl Press {
    fn matches(
        self,
        paired: Option<Window>,
        current: Option<Window>,
        input: Option<u32>,
        released: u32,
    ) -> bool {
        paired == Some(self.origin)
            && current == paired
            && input.is_some_and(|stamp| stamp == self.input || stamp == released)
    }
}

#[derive(Clone, Copy, Debug)]
struct Attempt {
    kind: start_handoff::Cause,
    time: u32,
    accepted: bool,
    immediately_active: bool,
}

thread_local! {
    static ARMED: Cell<Option<Press>> = const {Cell::new(None)};
    static ATTEMPT: Cell<Option<Attempt>> = const {Cell::new(None)};
    static CHECKED: Cell<bool> = const {Cell::new(false)};
    static REQUESTING: Cell<bool> = const {Cell::new(false)};
}

pub(super) fn disarm() {
    ARMED.set(None);
}

pub(super) fn clear() {
    disarm();
    ATTEMPT.set(None);
    CHECKED.set(false);
}

fn eligible() -> bool {
    installation::native_desktop()
        && super::super::is_shell_owner()
        && !super::super::is_quitting()
        && !INBOX.get()
}

/// WM_HOTKEY is not authentication. Pair it only with our own outstanding
/// physical Windows-key press. Do the identity and token checks here,
/// outside the keyboard callback.
pub(super) fn registered_press() {
    disarm();
    let Some(origin) = start_handoff::held_origin() else {
        return;
    };
    if !eligible() || scope::current() != Some(origin) {
        return;
    }
    if let Some(input) = foreground::input_stamp() {
        ARMED.set(Some(Press { origin, input }));
    }
}

pub(in crate::s2c_shell) fn paired_tap(tray: ffi::HWND, time: u32) {
    let Some(pressed) = ARMED.take() else {
        return;
    };
    if logo::paired(time)
        && super::pending(time)
        && pressed.matches(
            start_handoff::paired_origin(time),
            foreground::window(foreground::current()),
            foreground::input_stamp(),
            time,
        )
    {
        request(tray, pressed.origin, time, start_handoff::Cause::Win);
    }
}

/// Called only on the first exact physical Ctrl+Esc. Its existing current()
/// check has just verified the ordinary original foreground.
pub(super) fn exact_escape(tray: ffi::HWND, origin: Window, time: u32) {
    if super::pending_exact() == Some(time) {
        request(tray, origin, time, start_handoff::Cause::CtrlEscape);
    }
}

fn fresh(event: u32, now: u32, stamp: Option<u32>) -> bool {
    now.wrapping_sub(event) <= super::WINDOW_MS
        && stamp.is_some_and(|value| i32::try_from(event.wrapping_sub(value)).is_ok())
}

/// The corresponding toggle must already be queued. Keep the physical
/// event path bounded to a single request on this thread's primary tray.
/// No dialogs, posted key events, COM, logging, file access or waits here.
fn request(tray: ffi::HWND, origin: Window, time: u32, kind: start_handoff::Cause) {
    let Some(target) = foreground::window(tray) else {
        return;
    };
    // SAFETY: scalar thread ID and tick count, no pointers.
    let (tid, now) = unsafe { (ffi::GetCurrentThreadId(), ffi::GetTickCount64() as u32) };
    if !taskbar::owns_primary_tray(tray)
        || !eligible()
        || target.pid != std::process::id()
        || target.tid != tid
        || target == origin
        || super::super::start_menu::is_open()
        || !fresh(time, now, foreground::input_stamp())
        || foreground::window(foreground::current()) != Some(origin)
        || REQUESTING.replace(true)
    {
        return;
    }
    // SAFETY: a same-thread window verified above. Windows can deny this
    // ordinary request. Neither a success code nor this observation proves
    // the final state. The menu still has to verify actual keyboard focus.
    let accepted = unsafe { ffi::SetForegroundWindow(tray) } != 0;
    REQUESTING.set(false);
    ATTEMPT.set(Some(Attempt {
        kind,
        time,
        accepted,
        immediately_active: foreground::current() == tray,
    }));
}

pub(in crate::s2c_shell) fn report(time: u32) {
    if let Some(attempt) = ATTEMPT.get().filter(|event| event.time == time) {
        ATTEMPT.set(None);
        log::info!(
            "s2c-start: physical {:?} early tray accepted={} immediate={} foreground={:#x}",
            attempt.kind,
            attempt.accepted,
            attempt.immediately_active,
            foreground::current() as usize
        );
    }
}

/// The registered Win+S/Q command is already complete at WM_HOTKEY.
/// If its physical modifier is still held, request the tray before the
/// slower menu population work. A posted message alone cannot qualify.
pub(super) fn registered_search(tray: ffi::HWND, time: u32) {
    let Some(origin) = start_handoff::held_origin() else {
        return;
    };
    if !eligible()
        || super::super::start_menu::is_open()
        || !taskbar::owns_primary_tray(tray)
        || scope::current() != Some(origin)
    {
        return;
    }
    // SAFETY: only the shell thread owning this taskbar may request it.
    let (tid, now) = unsafe { (ffi::GetCurrentThreadId(), ffi::GetTickCount64() as u32) };
    if !fresh(time, now, foreground::input_stamp())
        || foreground::window(tray).is_none_or(|w| w.tid != tid || w.pid != std::process::id())
        || foreground::window(foreground::current()) != Some(origin)
    {
        return;
    }
    // SAFETY: local HWND, with normal foreground checks. No input sent.
    let accepted = unsafe { ffi::SetForegroundWindow(tray) } != 0;
    log::info!(
        "s2c-search: registered tray early accepted={accepted} foreground={:#x}",
        foreground::current() as usize
    );
}

fn missing(
    mut owned: [bool; 2],
    mut acquire: impl FnMut(i32, u32, u32, &str) -> bool,
) -> [bool; 2] {
    for (slot, (id, flags, key, name)) in owned.iter_mut().zip(SHORTCUTS) {
        if !*slot {
            *slot = acquire(id, flags | ffi::MOD_NOREPEAT, key, name);
        }
    }
    owned
}

/// RegisterHotKey documents that some predefined OS shortcuts can be
/// available when our own windows are foreground. Check once in that state.
/// Do not activate a window to get a registration, or unregister any system ID.
pub(in crate::s2c_shell) fn register_on_foreground(tray: ffi::HWND) {
    super::report_escape_notice();
    if CHECKED.get() || !eligible() || OWNED.get() == [true; 2] {
        return;
    }
    let front = foreground::current();
    if front.is_null()
        || (front != super::super::desktop::desktop_hwnd() && front != tray)
        || !taskbar::owns_primary_tray(tray)
        || scope::current()
            .is_none_or(|window| window.hwnd != front as usize || window.pid != std::process::id())
        || super::EXACT.get().is_some()
        || start_handoff::held_origin().is_some()
        || super::ESCAPE_HELD.get()
    {
        return;
    }
    CHECKED.set(true);
    let before = OWNED.get();
    let after = missing(before, |id, flags, vk, name| {
        if foreground::current() != front {
            return false;
        }
        // SAFETY: same desktop thread, fixed local ID with no live registration.
        let ok = unsafe { ffi::RegisterHotKey(null_mut(), id, flags, vk) } != 0;
        let error = if ok {
            Some(0)
        } else {
            std::io::Error::last_os_error().raw_os_error()
        };
        log::info!("s2c-start: foreground {name} registered={ok} error={error:?}");
        ok
    });
    OWNED.set(after);
    if !before[0] && after[0] {
        logo::update(tray, false);
        disarm();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_release_requires_a_complete_unchanged_pair() {
        let origin = Window {
            hwnd: 3,
            pid: 4,
            tid: 5,
        };
        let candidate = Press { origin, input: 51 };
        for stamp in [51, 66] {
            assert!(candidate.matches(Some(origin), Some(origin), Some(stamp), 66));
        }
        for stamp in [None, Some(0), Some(52), Some(65), Some(67)] {
            assert!(!candidate.matches(Some(origin), Some(origin), stamp, 66));
        }
        let others = [
            None,
            Some(Window { hwnd: 7, ..origin }),
            Some(Window { pid: 6, ..origin }),
            Some(Window { tid: 9, ..origin }),
        ];
        for other in others {
            assert!(!candidate.matches(Some(origin), other, Some(51), 66));
            assert!(!candidate.matches(other, Some(origin), Some(51), 66));
        }
    }

    #[test]
    fn a_prepared_press_is_one_shot_even_if_no_tap_is_requested() {
        let origin = Window {
            hwnd: 3,
            pid: 4,
            tid: 5,
        };
        ARMED.set(Some(Press { origin, input: 2 }));
        paired_tap(null_mut(), 3);
        assert!(ARMED.get().is_none());
        ARMED.set(Some(Press { origin, input: 2 }));
        clear();
        assert!(ARMED.get().is_none());
    }

    #[test]
    fn new_input_and_old_requests_are_rejected_over_a_tick_wrap() {
        for event in [0, 7, u32::MAX - 8, u32::MAX] {
            assert!(fresh(event, event.wrapping_add(320), Some(event)));
            assert!(fresh(event, event, Some(event.wrapping_sub(3))));
            assert!(!fresh(event, event.wrapping_add(321), Some(event)));
            assert!(!fresh(event, event, Some(event.wrapping_add(1))));
            assert!(!fresh(event, event, None));
        }
    }

    #[test]
    fn a_second_registration_cannot_duplicate_or_disable_owned_ids() {
        for owned in [[true, false], [false, true], [false, false], [true, true]] {
            let mut attempts = Vec::new();
            assert_eq!(
                missing(owned, |id, flags, key, name| {
                    attempts.push((id, flags, key, name.to_owned()));
                    false
                }),
                owned
            );
            let expected: Vec<_> = SHORTCUTS
                .into_iter()
                .zip(owned)
                .filter_map(|((id, flags, key, name), active)| {
                    (!active).then_some((id, flags | ffi::MOD_NOREPEAT, key, name.to_owned()))
                })
                .collect();
            assert_eq!(attempts, expected);
            assert_eq!(missing(owned, |_, _, _, _| true), [true, true]);
        }
    }
}
