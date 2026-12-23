//! The chords of Explorer beside those of `SHELL_HOTKEYS` and `minimize_keys`: the programs on the
//! taskbar by their number, the windows behind the one in front, the taskbar itself, a piece of
//! the screen, signs to type, and the list of windows. Without an owner the last key of a chord is
//! typed into the program in front.
//!
//! The immersive runtime has a Win+Tab of its own that shows nothing here and takes the keyboard.
//! So these are registered before it starts, on the window of `start_keys::inbox`.
use std::cell::Cell;

use super::super::ffi::{self, HWND, LPARAM, WPARAM};
use super::super::ffi::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};
use super::super::start_keys::Chord;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    /// A program by its place on the taskbar, counted from 0. `another`: one more window of it.
    Program {
        place: usize,
        another: bool,
    },
    /// All windows but the one in front, away and back.
    Others,
    /// The keyboard goes to the buttons, or to the signs beside the clock.
    Buttons,
    Corner,
    /// A piece of the screen for the clipboard.
    Piece,
    /// Signs that no key has.
    Signs,
    /// The list of windows. `stays`: open until something is chosen, and not only while Alt is
    /// held.
    Windows {
        back: bool,
        stays: bool,
    },
}

/// The first of the IDs. They follow each other in the order of `keys`.
const FIRST: usize = 0x5400;
const COUNT: usize = 32;
/// One bit for each key.
type Set = u64;

const TAB: u32 = ffi::VK_TAB as u32;
const HOME: u32 = ffi::VK_HOME as u32;
/// The key with `;` on it, and the one with the full stop.
const SEMICOLON: u32 = 0xBA;
const PERIOD: u32 = 0xBE;

fn keys() -> [(u32, u32, Key); COUNT] {
    std::array::from_fn(|at| {
        let place = at % 10;
        let digit = u32::from(b'0') + (place as u32 + 1) % 10;
        let list = |back, stays| Key::Windows { back, stays };
        match at {
            0..10 => {
                let another = false;
                (MOD_WIN, digit, Key::Program { place, another })
            }
            10..20 => {
                let another = true;
                (MOD_WIN | MOD_SHIFT, digit, Key::Program { place, another })
            }
            20 => (MOD_WIN, HOME, Key::Others),
            21 => (MOD_WIN, u32::from(b'T'), Key::Buttons),
            22 => (MOD_WIN, u32::from(b'B'), Key::Corner),
            23 => (MOD_WIN | MOD_SHIFT, u32::from(b'S'), Key::Piece),
            24 => (MOD_WIN, PERIOD, Key::Signs),
            25 => (MOD_WIN, SEMICOLON, Key::Signs),
            26 => (MOD_ALT, TAB, list(false, false)),
            27 => (MOD_ALT | MOD_SHIFT, TAB, list(true, false)),
            28 => (MOD_ALT | MOD_CONTROL, TAB, list(false, true)),
            29 => (MOD_ALT | MOD_CONTROL | MOD_SHIFT, TAB, list(true, true)),
            30 => (MOD_WIN, TAB, list(false, true)),
            _ => (MOD_WIN | MOD_SHIFT, TAB, list(true, true)),
        }
    })
}

/// A held key goes on through the list of windows while Alt is held too, and nowhere else. Win+Tab
/// opens the list and closes it again: held down it would do both in turns.
fn repeats(flags: u32, key: Key) -> bool {
    flags & MOD_ALT != 0 && matches!(key, Key::Windows { .. })
}

/// Asks for every key that is not in `held`. Returns those that were granted.
fn ask(held: Set, mut register: impl FnMut(i32, u32, u32) -> bool) -> Set {
    let mut granted = 0;
    for (at, (flags, vk, key)) in keys().into_iter().enumerate() {
        let once = if repeats(flags, key) { 0 } else { MOD_NOREPEAT };
        if held & (1 << at) == 0 && register((FIRST + at) as i32, flags | once, vk) {
            granted |= 1 << at;
        }
    }
    granted
}

/// The chords without an owner that `start_keys::hook` can read from the key stream.
fn left(held: Set) -> Vec<Chord> {
    keys()
        .into_iter()
        .enumerate()
        .filter(|(at, (flags, ..))| held & (1 << at) == 0 && *flags == MOD_WIN)
        .map(|(at, (_, vk, _))| Chord {
            id: (FIRST + at) as i32,
            vk,
            shared: false,
        })
        .collect()
}

/// The key of a `WM_HOTKEY`. `code` is 0 when it was read from the key stream.
pub(super) fn pressed(id: WPARAM, code: LPARAM) -> Option<Key> {
    let at = id.checked_sub(FIRST).filter(|at| *at < COUNT)?;
    let (flags, vk, key) = keys()[at];
    let code = u32::try_from(code).ok()?;
    let own = code == 0 || (code >> 16 == vk && code & 0xffff & !MOD_NOREPEAT == flags);
    own.then_some(key)
}

thread_local! {
    static EARLY: Cell<Set> = const { Cell::new(0) };
    static LATE: Cell<Set> = const { Cell::new(0) };
}

fn register(hwnd: HWND, held: Set, when: &str) -> Set {
    let granted = ask(held, |id, flags, vk| {
        // SAFETY: a fixed ID on a window of this thread.
        let done = unsafe { ffi::RegisterHotKey(hwnd, id, flags, vk) } != 0;
        if !done {
            let error = std::io::Error::last_os_error();
            log::info!("s2c-keys: {when} id={id:#x} vk={vk:#x} flags={flags:#x}: {error}");
        }
        done
    });
    log::info!("s2c-keys: {when} granted={granted:#x} before={held:#x}");
    granted
}

/// Before the immersive runtime starts.
pub(super) fn register_early(inbox: HWND) {
    EARLY.set(register(inbox, 0, "early"));
}

/// On the taskbar. Returns what only the key stream has.
pub(super) fn register_late(tray: HWND) -> Vec<Chord> {
    let early = EARLY.get();
    let late = register(tray, early, "late");
    LATE.set(late);
    left(early | late)
}

/// The early ones end with their window.
pub(super) fn release(tray: HWND) {
    EARLY.set(0);
    let late = LATE.take();
    for at in (0..COUNT).filter(|at| late & (1 << at) != 0) {
        // SAFETY: registered above on the same window.
        unsafe { ffi::UnregisterHotKey(tray, (FIRST + at) as i32) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(flags: u32, vk: u32) -> LPARAM {
        (vk << 16 | flags) as LPARAM
    }

    fn of(flags: u32, vk: u32) -> Option<Key> {
        let at = keys()
            .into_iter()
            .position(|(f, v, _)| (f, v) == (flags, vk))?;
        pressed(FIRST + at, code(flags, vk))
    }

    #[test]
    fn each_chord_is_there_once() {
        let mut seen: Vec<_> = keys().into_iter().map(|(f, v, _)| (f, v)).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), COUNT);
        const { assert!(FIRST + COUNT < 0xc000) };
        for other in super::super::SHELL_HOTKEYS {
            assert!(!seen.contains(&(MOD_WIN, other.1)), "{other:?}");
        }
        // The lock, the places of a window on the screen and the switch of the keyboard are of
        // win32k, and search, notifications and minimize have an owner here.
        for vk in [
            b'L'.into(),
            b'S'.into(),
            b'Q'.into(),
            b'N'.into(),
            b'M'.into(),
            0x20,
            0x25,
            0x26,
            0x27,
            0x28,
        ] {
            assert!(!seen.contains(&(MOD_WIN, vk)), "{vk:#x}");
        }
    }

    #[test]
    fn a_digit_is_the_place_on_the_taskbar_and_zero_is_the_tenth() {
        let program = |place, another| Some(Key::Program { place, another });
        assert_eq!(of(MOD_WIN, b'1'.into()), program(0, false));
        assert_eq!(of(MOD_WIN, b'9'.into()), program(8, false));
        assert_eq!(of(MOD_WIN, b'0'.into()), program(9, false));
        assert_eq!(of(MOD_WIN | MOD_SHIFT, b'2'.into()), program(1, true));
    }

    #[test]
    fn a_held_key_goes_on_through_the_windows_while_alt_is_held() {
        let mut asked = Vec::new();
        ask(0, |_, flags, vk| {
            asked.push((flags, vk));
            true
        });
        assert!(asked.contains(&(MOD_ALT, TAB)));
        assert!(asked.contains(&(MOD_ALT | MOD_CONTROL, TAB)));
        // Win+Tab opens and closes the list.
        assert!(asked.contains(&(MOD_WIN | MOD_NOREPEAT, TAB)));
        assert!(asked.contains(&(MOD_WIN | MOD_NOREPEAT, b'1'.into())));
        assert!(
            asked
                .iter()
                .all(|(flags, _)| (flags & MOD_ALT != 0) == (flags & MOD_NOREPEAT == 0))
        );
    }

    #[test]
    fn a_refused_chord_is_asked_for_again_and_then_read_from_the_keys() {
        let home = keys()
            .into_iter()
            .position(|(_, vk, _)| vk == HOME)
            .unwrap();
        let early = ask(0, |id, _, _| {
            id as usize != FIRST + home && id as usize != FIRST + 10
        });
        assert_eq!(early.count_ones() as usize, COUNT - 2);
        let mut again = Vec::new();
        let late = ask(early, |id, _, _| {
            again.push(id as usize - FIRST);
            false
        });
        assert_eq!((late, again), (0, vec![10, home]));
        // The hook knows chords of the Windows key alone.
        let chords = left(early | late);
        assert_eq!(chords.len(), 1);
        assert_eq!(pressed(chords[0].id as WPARAM, 0), Some(Key::Others));
    }

    #[test]
    fn a_message_of_something_else_is_no_key() {
        assert_eq!(pressed(FIRST - 1, 0), None);
        assert_eq!(pressed(FIRST + COUNT, 0), None);
        assert_eq!(pressed(FIRST, code(MOD_WIN, b'2'.into())), None);
        assert_eq!(pressed(FIRST, code(MOD_WIN | MOD_SHIFT, b'1'.into())), None);
        assert_eq!(pressed(FIRST, -1), None);
    }
}
