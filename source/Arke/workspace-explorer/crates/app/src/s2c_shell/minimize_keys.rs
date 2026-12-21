//! The two directional commands share the taskbar's show-desktop transaction.
//! They are available only as a complete pair registered by the tray window.
//! They are deliberately absent from the compatibility key mapper.
use super::ffi::{MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};
use super::window_cycle::Request;

pub(super) const MINIMIZE: usize = 0x53b9;
pub(super) const RESTORE: usize = 0x53ba;
const KEY: u32 = b'M' as u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bindings {
    None,
    Both,
    // If the window is being torn down, retry cleanup when releasing our IDs.
    Cleanup,
}

impl Bindings {
    pub(super) fn acquire(
        mut register: impl FnMut(i32, u32, u32) -> bool,
        mut release: impl FnMut(i32) -> bool,
    ) -> Self {
        let modifiers = MOD_WIN | MOD_NOREPEAT;
        if !register(MINIMIZE as i32, modifiers, KEY) {
            return Self::None;
        }
        if register(RESTORE as i32, modifiers | MOD_SHIFT, KEY) {
            Self::Both
        } else if release(MINIMIZE as i32) {
            Self::None
        } else {
            Self::Cleanup
        }
    }

    pub(super) fn release(self, mut unregister: impl FnMut(i32)) {
        if self == Self::Both {
            unregister(RESTORE as i32);
        }
        if self != Self::None {
            unregister(MINIMIZE as i32);
        }
    }

    pub(super) fn request(self, id: usize, code: isize) -> Option<Request> {
        if self != Self::Both {
            return None;
        }
        let code = u32::try_from(code).ok()?;
        if code >> 16 != KEY {
            return None;
        }
        let modifiers = code & (0xffff & !MOD_NOREPEAT);
        match id {
            MINIMIZE if modifiers == MOD_WIN => Some(Request::Minimize),
            RESTORE if modifiers == (MOD_WIN | MOD_SHIFT) => Some(Request::Restore),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(key: u8, flags: u32) -> isize {
        ((u32::from(key) << 16) | flags) as isize
    }

    #[test]
    fn complete_pair_registers_once_and_releases_only_its_own_ids() {
        let mut recorded = Vec::new();
        let bindings = Bindings::acquire(
            |id, modifiers, key| {
                recorded.push((id, modifiers, key));
                true
            },
            |_| panic!("unexpected rollback"),
        );
        assert_eq!(bindings, Bindings::Both);
        assert_eq!(
            recorded,
            [
                (MINIMIZE as i32, MOD_NOREPEAT | MOD_WIN, KEY),
                (RESTORE as i32, MOD_NOREPEAT | MOD_WIN | MOD_SHIFT, KEY),
            ]
        );
        let mut released = Vec::new();
        bindings.release(|id| released.push(id));
        assert_eq!(released, [RESTORE as i32, MINIMIZE as i32]);
    }

    #[test]
    fn occupied_chords_leave_no_active_partial_pair() {
        for failure in [MINIMIZE, RESTORE] {
            let mut requested = Vec::new();
            let mut rolled_back = Vec::new();
            let bindings = Bindings::acquire(
                |id, _, _| {
                    requested.push(id as usize);
                    id as usize != failure
                },
                |id| {
                    rolled_back.push(id as usize);
                    true
                },
            );
            assert_eq!(bindings, Bindings::None);
            if failure == MINIMIZE {
                assert_eq!(requested, [MINIMIZE]);
                assert!(rolled_back.is_empty());
            } else {
                assert_eq!(requested, [MINIMIZE, RESTORE]);
                assert_eq!(rolled_back, [MINIMIZE]);
            }
            bindings.release(|_| panic!("nothing held"));
            assert_eq!(bindings.request(MINIMIZE, code(b'M', MOD_WIN)), None);
        }
    }

    #[test]
    fn failed_rollback_is_retried_without_enabling_the_shortcut() {
        let bindings = Bindings::acquire(|id, _, _| id == MINIMIZE as i32, |_| false);
        assert_eq!(bindings, Bindings::Cleanup);
        assert_eq!(bindings.request(MINIMIZE, code(b'M', MOD_WIN)), None);
        assert_eq!(
            bindings.request(RESTORE, code(b'M', MOD_WIN | MOD_SHIFT)),
            None
        );
        let mut released = Vec::new();
        bindings.release(|id| released.push(id));
        assert_eq!(released, [MINIMIZE as i32]);
    }

    #[test]
    fn requires_both_identifier_and_exact_chord() {
        for option in [0, MOD_NOREPEAT] {
            let flags = MOD_WIN | option;
            for modifiers in 0..16 {
                let message = code(b'M', option | modifiers);
                let expected = (modifiers == MOD_WIN).then_some(Request::Minimize);
                assert_eq!(Bindings::Both.request(MINIMIZE, message), expected);
                let expected = (modifiers == (MOD_WIN | MOD_SHIFT)).then_some(Request::Restore);
                assert_eq!(Bindings::Both.request(RESTORE, message), expected);
            }
            assert_eq!(Bindings::Both.request(0, code(b'M', flags)), None);
            for key in 0..=u8::MAX {
                if key != b'M' {
                    assert_eq!(Bindings::Both.request(MINIMIZE, code(key, flags)), None);
                }
            }
        }
        assert_eq!(Bindings::Both.request(MINIMIZE, 0), None);
        assert_eq!(Bindings::Both.request(MINIMIZE, -1), None);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            Bindings::Both.request(MINIMIZE, (1isize << 32) | code(b'M', MOD_WIN)),
            None
        );
    }
}
