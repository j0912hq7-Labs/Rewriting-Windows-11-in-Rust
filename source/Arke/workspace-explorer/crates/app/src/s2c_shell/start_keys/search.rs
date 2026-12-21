//! Pairwise ownership of exact desktop shortcuts. Search uses the desktop
//! thread, while explicit Windows-key notifications belong to the tray.
use super::super::ffi::{MOD_NOREPEAT, MOD_WIN};

const FIND: usize = 0x53d1;
const QUERY: usize = 0x53d2;
const PAIRS: [(usize, u8); 2] = [(FIND, b'S'), (QUERY, b'Q')];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Available,
    Owned,
    Reserved,
    Releasing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Bindings([State; 2], [(usize, u8); 2]);

impl Bindings {
    pub(super) const EMPTY: Self = Self::new(PAIRS);

    pub(super) const fn new(keys: [(usize, u8); 2]) -> Self {
        Self([State::Available; 2], keys)
    }

    /// The installed shell owns these shortcuts for its interactive desktop.
    /// Never keep retrying a registration denied by Windows or another app.
    pub(super) fn update(
        &mut self,
        eligible: bool,
        mut register: impl FnMut(i32, u32, u32) -> bool,
        mut unregister: impl FnMut(i32) -> bool,
    ) {
        for ((id, key), slot) in self.1.into_iter().zip(&mut self.0) {
            match (*slot, eligible) {
                (State::Available, true) => {
                    *slot = if register(id as i32, MOD_NOREPEAT | MOD_WIN, key.into()) {
                        State::Owned
                    } else {
                        State::Reserved
                    };
                }
                (State::Owned, false) | (State::Releasing, _) => {
                    *slot = if unregister(id as i32) {
                        State::Available
                    } else {
                        State::Releasing
                    };
                }
                _ => {}
            }
        }
    }

    pub(super) fn accepts(self, id: usize, code: isize) -> bool {
        let Ok(bits) = u32::try_from(code) else {
            return false;
        };
        let flags = bits & (0xffff & !MOD_NOREPEAT);
        flags == MOD_WIN
            && self
                .1
                .into_iter()
                .zip(self.0)
                .any(|((expected, key), slot)| {
                    id == expected && slot == State::Owned && bits >> 16 == u32::from(key)
                })
    }

    pub(super) fn retry_release(self) -> bool {
        self.0.contains(&State::Releasing)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn message(key: u8, modifiers: u32) -> isize {
        ((u32::from(key) << 16) | modifiers) as isize
    }

    #[test]
    fn each_chord_is_independent_and_only_bound_once() {
        for deny in [FIND, QUERY] {
            let mut requests = vec![];
            let mut releases = vec![];
            let mut keys = Bindings::EMPTY;
            for active in [false, true, true, false, false, true] {
                keys.update(
                    active,
                    |id, flags, key| {
                        assert_eq!(flags, MOD_WIN | MOD_NOREPEAT);
                        requests.push((id as usize, key as u8));
                        id as usize != deny
                    },
                    |id| {
                        releases.push(id as usize);
                        true
                    },
                );
                for (id, key) in PAIRS {
                    assert_eq!(
                        keys.accepts(id, message(key, MOD_WIN)),
                        active && id != deny
                    );
                }
            }
            let free = PAIRS.into_iter().find(|(id, _)| *id != deny).unwrap();
            assert_eq!(requests, [PAIRS[0], PAIRS[1], free]);
            assert_eq!(releases, [free.0]);
        }
    }

    #[test]
    fn denied_chords_remain_with_the_current_owner() {
        let mut slots = Bindings::EMPTY;
        let mut calls = 0;
        for active in [false, true, false, true, true, false] {
            slots.update(
                active,
                |_, _, _| {
                    calls += 1;
                    false
                },
                |_| panic!("not registered"),
            );
        }
        assert_eq!(calls, 2);
        for (id, key) in PAIRS {
            assert!(!slots.accepts(id, message(key, MOD_WIN)));
        }
    }

    #[test]
    fn failed_release_disables_delivery_and_retries_cleanup() {
        let mut slots = Bindings::EMPTY;
        slots.update(true, |_, _, _| true, |_| unreachable!());
        slots.update(false, |_, _, _| unreachable!(), |id| id as usize == QUERY);
        assert!(slots.retry_release());
        for (id, key) in PAIRS {
            assert!(!slots.accepts(id, message(key, MOD_WIN)));
        }
        slots.update(
            false,
            |_, _, _| unreachable!(),
            |id| {
                assert_eq!(id as usize, FIND);
                true
            },
        );
        assert!(!slots.retry_release());
        assert_eq!(slots, Bindings::EMPTY);
    }

    #[test]
    fn does_not_claim_other_commands_or_modified_shortcuts() {
        let mut slots = Bindings::EMPTY;
        slots.update(true, |_, _, _| true, |_| unreachable!());
        for (id, key) in PAIRS {
            for mask in 0..=15 {
                for extra in [0, MOD_NOREPEAT] {
                    for candidate in [b'S', b'Q', b'M', b'R', b'D', 27] {
                        assert_eq!(
                            slots.accepts(id, message(candidate, mask | extra)),
                            mask == MOD_WIN && candidate == key
                        );
                    }
                }
            }
            assert!(!slots.accepts(id, -1));
            assert!(!slots.accepts(id, 0));
            assert!(!slots.accepts(id + 2, message(key, MOD_WIN)));
            #[cfg(target_pointer_width = "64")]
            assert!(!slots.accepts(id, message(key, MOD_WIN) | (1isize << 32)));
        }
    }
}
