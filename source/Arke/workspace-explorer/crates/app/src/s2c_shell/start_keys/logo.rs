//! USER32 can notify the ordinary taskbar about the left or right Windows
//! key, even when the older VK=0 registration is reserved. A notification
//! alone never changes focus. It can only confirm the same physical tap that
//! the existing bare-Win coordinator saw. All chords remain with their owners.
use super::super::{ffi, installation};
use super::{Gesture, physical, scope, search::Bindings};
use std::cell::Cell;

const KEYS: [(usize, u8); 2] = [(0x53d3, ffi::VK_LWIN as u8), (0x53d4, ffi::VK_RWIN as u8)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    Held { vk: u32, notified: bool },
    Released(u32),
}

impl Phase {
    fn pressed(vk: u32, flags: u32) -> Self {
        if matches!(vk, ffi::VK_LWIN | ffi::VK_RWIN) && physical(flags) {
            Self::Held {
                vk,
                notified: false,
            }
        } else {
            Self::Idle
        }
    }

    fn observed(self, key: u32) -> Self {
        match self {
            Self::Held { vk, .. } if vk == key => Self::Held { vk, notified: true },
            _ => self,
        }
    }

    fn released(self, key: u32, flags: u32, time: u32, gesture: Gesture) -> Self {
        match self {
            Self::Held { vk, notified: true }
                if key == vk && physical(flags) && gesture == Gesture::Tap =>
            {
                Self::Released(time)
            }
            _ => Self::Idle,
        }
    }
}

thread_local! {
    static BINDINGS: Cell<Bindings> = const { Cell::new(Bindings::new(KEYS)) };
    static PHASE: Cell<Phase> = const { Cell::new(Phase::Idle) };
}

pub(in crate::s2c_shell) fn update(hwnd: ffi::HWND, enabled: bool) {
    let active = enabled
        && !hwnd.is_null()
        && !super::INBOX.get()
        && !super::OWNED.get()[0]
        && installation::native_desktop()
        && super::super::is_shell_owner()
        && super::super::desktop_actor::eligible()
        && scope::standard_input();
    if !active {
        PHASE.set(Phase::Idle);
    }
    let mut keys = BINDINGS.get();
    let mut refresh = || {
        keys.update(
            active,
            |id, flags, vk| {
                // SAFETY: same thread that created the live taskbar. The two
                // fixed registration IDs are independent of ordinary Win chords.
                let ok = unsafe { ffi::RegisterHotKey(hwnd, id, flags, vk) } != 0;
                if ok {
                    log::info!("s2c-start: explicit id={id} registered=true");
                } else {
                    log::warn!(
                        "s2c-start: explicit id={id} registered=false error={}",
                        std::io::Error::last_os_error()
                    );
                }
                ok
            },
            |id| {
                // SAFETY: release only an ID we own on the same live taskbar.
                let ok = unsafe { ffi::UnregisterHotKey(hwnd, id) } != 0;
                if !ok {
                    log::warn!(
                        "s2c-start: explicit id={id} unregister error={}",
                        std::io::Error::last_os_error()
                    );
                }
                ok
            },
        );
        keys.retry_release()
    };
    if refresh() && !active {
        refresh();
    }
    BINDINGS.set(keys);
}

pub(in crate::s2c_shell) fn down(key: u32, flags: u32) {
    super::activation::disarm();
    PHASE.set(Phase::pressed(key, flags));
}

pub(in crate::s2c_shell) fn notify(id: usize, code: isize) -> bool {
    if !BINDINGS.get().accepts(id, code) {
        return false;
    }
    let old = PHASE.get();
    let next = old.observed(code as u32 >> 16);
    PHASE.set(next);
    if next != old {
        super::activation::registered_press();
    }
    true
}

pub(in crate::s2c_shell) fn up(key: u32, flags: u32, time: u32, gesture: Gesture) {
    PHASE.set(PHASE.get().released(key, flags, time, gesture));
}

pub(super) fn paired(time: u32) -> bool {
    PHASE.get() == Phase::Released(time)
}

pub(in crate::s2c_shell) fn confirmed(time: u32) -> bool {
    PHASE.replace(Phase::Idle) == Phase::Released(time)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notification(key: u32) -> isize {
        ((key << 16) | ffi::MOD_WIN) as isize
    }
    #[test]
    fn the_system_notification_cannot_open_the_menu_by_itself() {
        let mut bindings = Bindings::new(KEYS);
        bindings.update(
            true,
            |_, flags, vk| {
                assert_eq!(flags, ffi::MOD_WIN | ffi::MOD_NOREPEAT);
                assert!(matches!(vk, ffi::VK_LWIN | ffi::VK_RWIN));
                true
            },
            |_| unreachable!(),
        );
        BINDINGS.set(bindings);
        for (id, key) in KEYS {
            let vk = u32::from(key);
            let msg = notification(vk);
            assert!(notify(id, msg));
            up(vk, 0x80, 12, Gesture::Tap);
            assert!(!confirmed(12));
            down(vk, 0);
            assert!(!notify(0x53d1, msg));
            assert!(!notify(id, msg | ffi::MOD_CONTROL as isize));
            assert!(notify(id, msg));
            up(vk, 0x80, 13, Gesture::Tap);
            assert!(confirmed(13));
            assert!(!confirmed(13));
        }
        BINDINGS.set(Bindings::new(KEYS));
    }

    #[test]
    fn no_consent_from_chords_other_sides_or_injected_transitions() {
        for vk in [ffi::VK_LWIN, ffi::VK_RWIN] {
            let other = if vk == ffi::VK_LWIN {
                ffi::VK_RWIN
            } else {
                ffi::VK_LWIN
            };
            for (down_flags, up_flags, gesture, released, notified) in [
                (0, 0x80, Gesture::Chord, vk, vk),
                (0, 0x80, Gesture::Tap, other, vk),
                (0, 0x80, Gesture::Tap, vk, other),
                (0x10, 0x80, Gesture::Tap, vk, vk),
                (0, 0x90, Gesture::Tap, vk, vk),
                (2, 0x80, Gesture::Tap, vk, vk),
            ] {
                assert_eq!(
                    Phase::pressed(vk, down_flags)
                        .observed(notified)
                        .released(released, up_flags, 3, gesture),
                    Phase::Idle
                );
            }
        }
    }
    #[test]
    fn uncontested_ids_only_and_failed_unregister_is_retried() {
        let mut owned = Bindings::new(KEYS);
        let mut ids = vec![];
        owned.update(true, |id, _, _| id == KEYS[0].0 as i32, |_| unreachable!());
        assert!(owned.accepts(KEYS[0].0, notification(ffi::VK_LWIN)));
        assert!(!owned.accepts(KEYS[1].0, notification(ffi::VK_RWIN)));
        for ok in [false, true] {
            owned.update(
                false,
                |_, _, _| unreachable!(),
                |id| {
                    ids.push(id);
                    ok
                },
            );
            assert!(!owned.accepts(KEYS[0].0, notification(ffi::VK_LWIN)));
            assert_eq!(owned.retry_release(), !ok);
        }
        assert_eq!(ids, [KEYS[0].0 as i32; 2]);
    }
}
