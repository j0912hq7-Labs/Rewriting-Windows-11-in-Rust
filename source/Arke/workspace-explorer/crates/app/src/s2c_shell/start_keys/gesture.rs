//! What the stream of keyboard events means to the shell: a lone Windows key, Ctrl+Esc, or a
//! chord the shell has to stand in for. No USER32 call and no clock in here. The hook thread
//! hands in the event, the modifiers and the time, so every rule has a test.
use super::super::ffi::{VK_ESCAPE, VK_LWIN, VK_RWIN};

/// A held key repeats after one second at most (the slowest keyboard delay Windows offers).
/// A "down" that comes later is a new press whose release went elsewhere, for example to the
/// lock screen after Win+L.
const REPEAT_MS: u32 = 1500;

const ESCAPE: u32 = VK_ESCAPE as u32;

/// The modifiers USER32 had before the event. Inside a low-level hook that is what
/// `GetAsyncKeyState` answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) ctrl: bool,
    pub(super) alt: bool,
    pub(super) shift: bool,
    pub(super) left_win: bool,
    pub(super) right_win: bool,
}

impl Held {
    fn modified(self) -> bool {
        self.ctrl || self.alt || self.shift
    }

    fn win(self) -> bool {
        self.left_win || self.right_win
    }

    /// Ctrl+Shift+Esc is Task Manager and Ctrl+Alt+Esc belongs to nobody we know.
    fn only_ctrl(self) -> bool {
        self.ctrl && !self.alt && !self.shift && !self.win()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) vk: u32,
    pub(super) down: bool,
    pub(super) time: u32,
}

/// A Win+key chord that `RegisterHotKey` did not grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::s2c_shell) struct Chord {
    pub(in crate::s2c_shell) id: i32,
    pub(in crate::s2c_shell) vk: u32,
    /// Windows acts on this chord too, so the key still goes to it.
    pub(in crate::s2c_shell) shared: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Not ours.
    Pass,
    /// The repeat or the release of a key that was taken.
    Swallow,
    /// Tell the shell. Windows still gets the key.
    Report(Chord),
    /// Tell the shell. Windows does not get the key.
    Chord(Chord),
    /// Open or close Start. The value is the Windows key whose release is held back until the
    /// sender has masked it, or none for Ctrl+Esc.
    Start(Option<u32>),
}

#[derive(Clone, Copy, Debug)]
struct Press {
    vk: u32,
    last: u32,
    lone: bool,
}

#[derive(Clone, Copy, Debug)]
struct Taken {
    vk: u32,
    last: u32,
    shared: bool,
}

pub(super) struct Gesture {
    /// False beside a Windows that has its own Start menu. That one keeps its keys.
    own_start: bool,
    chords: Vec<Chord>,
    win: Option<Press>,
    taken: Option<Taken>,
}

fn is_win(vk: u32) -> bool {
    matches!(vk, VK_LWIN | VK_RWIN)
}

/// A key that a game, a full-screen remote desktop or another launcher may have claimed with a
/// hook of its own. The hook asks the rest of the chain before it judges one of these.
pub(super) fn contested(key: Key, held: Held) -> bool {
    is_win(key.vk) || (key.down && key.vk == ESCAPE && held.only_ctrl())
}

/// Bare Escape, which may close a Start menu that Windows refused the keyboard.
pub(super) fn bare_escape(key: Key, held: Held) -> bool {
    key.down && key.vk == ESCAPE && held == Held::default()
}

impl Gesture {
    pub(super) const fn new(own_start: bool, chords: Vec<Chord>) -> Self {
        Self {
            own_start,
            chords,
            win: None,
            taken: None,
        }
    }

    /// Another program kept the key. Windows never saw it, so it is not held.
    pub(super) fn refused(&mut self, key: Key) {
        if is_win(key.vk) {
            self.win = None;
        }
    }

    /// Escape for a list of the shell that is open without the keyboard. The program in front
    /// gets neither the press nor its repeats and its release.
    pub(super) fn keep_escape(&mut self, key: Key, held: Held) -> bool {
        let ours = bare_escape(key, held);
        if ours {
            self.take(key, false);
        }
        ours
    }

    pub(super) fn win_held(&self) -> bool {
        self.win.is_some()
    }

    pub(super) fn feed(&mut self, key: Key, held: Held) -> Verdict {
        match (is_win(key.vk), key.down) {
            (true, true) => {
                self.win_down(key, held);
                Verdict::Pass
            }
            (true, false) => self.win_up(key),
            (false, true) => self.other_down(key, held),
            (false, false) => match self.taken {
                Some(taken) if taken.vk == key.vk => {
                    self.taken = None;
                    taken.verdict()
                }
                // A letter released after Win went down says nothing about Win. It is the
                // tail of fast typing, and dropping the press for it felt like a dead key.
                _ => Verdict::Pass,
            },
        }
    }

    fn win_down(&mut self, key: Key, held: Held) {
        let (same, other) = if key.vk == VK_LWIN {
            (held.left_win, held.right_win)
        } else {
            (held.right_win, held.left_win)
        };
        if same
            && let Some(press) = &mut self.win
            && press.vk == key.vk
            && key.time.wrapping_sub(press.last) < REPEAT_MS
        {
            press.last = key.time;
            return;
        }
        self.win = Some(Press {
            vk: key.vk,
            last: key.time,
            lone: !held.modified() && !other,
        });
    }

    fn win_up(&mut self, key: Key) -> Verdict {
        match self.win.take() {
            Some(press) if press.vk == key.vk && press.lone && self.own_start => {
                Verdict::Start(Some(key.vk))
            }
            _ => Verdict::Pass,
        }
    }

    fn other_down(&mut self, key: Key, held: Held) -> Verdict {
        if let Some(press) = &mut self.win {
            press.lone = false;
        }
        if let Some(taken) = &mut self.taken
            && taken.vk == key.vk
        {
            if key.time.wrapping_sub(taken.last) < REPEAT_MS {
                taken.last = key.time;
                return taken.verdict();
            }
            self.taken = None;
        }
        if key.vk == ESCAPE && self.own_start && held.only_ctrl() {
            self.take(key, false);
            return Verdict::Start(None);
        }
        // Both views have to agree. After Win+L only ours still says "held", and while the
        // masked release is on its way only the one of USER32 does.
        if self.win.is_some()
            && held.win()
            && !held.modified()
            && let Some(chord) = self.chords.iter().copied().find(|c| c.vk == key.vk)
        {
            self.take(key, chord.shared);
            return if chord.shared {
                Verdict::Report(chord)
            } else {
                Verdict::Chord(chord)
            };
        }
        Verdict::Pass
    }

    fn take(&mut self, key: Key, shared: bool) {
        self.taken = Some(Taken {
            vk: key.vk,
            last: key.time,
            shared,
        });
    }
}

impl Taken {
    fn verdict(self) -> Verdict {
        if self.shared {
            Verdict::Pass
        } else {
            Verdict::Swallow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: Chord = Chord {
        id: 1,
        vk: b'E' as u32,
        shared: false,
    };
    const SPACE: Chord = Chord {
        id: 8,
        vk: 0x20,
        shared: true,
    };
    const LWIN: Held = Held {
        ctrl: false,
        alt: false,
        shift: false,
        left_win: true,
        right_win: false,
    };
    const NONE: Held = Held {
        left_win: false,
        ..LWIN
    };
    const CTRL: Held = Held { ctrl: true, ..NONE };

    fn shell() -> Gesture {
        Gesture::new(true, vec![E, SPACE])
    }

    fn down(vk: u32, time: u32) -> Key {
        Key {
            vk,
            down: true,
            time,
        }
    }

    fn up(vk: u32, time: u32) -> Key {
        Key {
            vk,
            down: false,
            time,
        }
    }

    #[test]
    fn the_very_first_lone_press_opens_start_with_either_key() {
        for vk in [VK_LWIN, VK_RWIN] {
            let mut keys = shell();
            assert_eq!(keys.feed(down(vk, 10), NONE), Verdict::Pass);
            assert!(keys.win_held());
            assert_eq!(keys.feed(up(vk, 90), LWIN), Verdict::Start(Some(vk)));
            assert!(!keys.win_held());
        }
    }

    #[test]
    fn escape_for_an_open_list_reaches_nobody_else() {
        let mut keys = shell();
        assert!(keys.keep_escape(down(ESCAPE, 10), NONE));
        // Held down, and released after the list is closed.
        assert_eq!(keys.feed(down(ESCAPE, 510), NONE), Verdict::Swallow);
        assert_eq!(keys.feed(up(ESCAPE, 560), NONE), Verdict::Swallow);
        // The next press is the program's again.
        assert_eq!(keys.feed(down(ESCAPE, 900), NONE), Verdict::Pass);
        assert_eq!(keys.feed(up(ESCAPE, 950), NONE), Verdict::Pass);
    }

    #[test]
    fn a_list_keeps_nothing_but_escape_alone() {
        let mut keys = shell();
        for (key, held) in [
            (down(u32::from(b'A'), 0), NONE),
            (up(ESCAPE, 0), NONE),
            (down(ESCAPE, 0), CTRL),
            (down(ESCAPE, 0), LWIN),
        ] {
            assert!(!keys.keep_escape(key, held));
        }
        assert_eq!(keys.feed(down(ESCAPE, 5), CTRL), Verdict::Start(None));
    }

    #[test]
    fn holding_the_key_repeats_but_opens_once_on_release() {
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        for time in (500..4000).step_by(33) {
            assert_eq!(keys.feed(down(VK_LWIN, time), LWIN), Verdict::Pass);
        }
        assert_eq!(
            keys.feed(up(VK_LWIN, 4010), LWIN),
            Verdict::Start(Some(VK_LWIN))
        );
        assert_eq!(keys.feed(up(VK_LWIN, 4020), NONE), Verdict::Pass);
    }

    #[test]
    fn any_other_key_makes_it_a_chord_that_stays_with_windows() {
        for vk in [b'D' as u32, 0x10, 0x11, 0x12, 0x25, 0x70, ESCAPE, 0xAD] {
            let mut keys = shell();
            keys.feed(down(VK_LWIN, 0), NONE);
            assert_eq!(keys.feed(down(vk, 20), LWIN), Verdict::Pass);
            // The Windows key can go on repeating or be released first.
            assert_eq!(keys.feed(down(VK_LWIN, 40), LWIN), Verdict::Pass);
            assert_eq!(keys.feed(up(VK_LWIN, 60), LWIN), Verdict::Pass);
            assert_eq!(keys.feed(up(vk, 80), NONE), Verdict::Pass);
        }
    }

    #[test]
    fn releasing_a_letter_typed_just_before_does_not_drop_the_press() {
        let mut keys = shell();
        keys.feed(down(b'A' as u32, 0), NONE);
        keys.feed(down(VK_LWIN, 10), NONE);
        assert_eq!(keys.feed(up(b'A' as u32, 20), LWIN), Verdict::Pass);
        assert_eq!(
            keys.feed(up(VK_LWIN, 60), LWIN),
            Verdict::Start(Some(VK_LWIN))
        );
    }

    #[test]
    fn a_modifier_held_first_or_the_second_windows_key_is_not_a_lone_press() {
        for held in [
            CTRL,
            Held { alt: true, ..NONE },
            Held {
                shift: true,
                ..NONE
            },
        ] {
            let mut keys = shell();
            keys.feed(down(VK_LWIN, 0), held);
            assert_eq!(keys.feed(up(VK_LWIN, 50), held), Verdict::Pass);
        }
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        keys.feed(down(VK_RWIN, 20), LWIN);
        assert_eq!(keys.feed(up(VK_RWIN, 40), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(up(VK_LWIN, 60), LWIN), Verdict::Pass);
    }

    #[test]
    fn a_release_lost_to_the_lock_screen_never_costs_the_next_press() {
        // Win+L: the release of both keys goes to the other desktop. USER32 knows they are up.
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        keys.feed(down(b'L' as u32, 30), LWIN);
        keys.feed(down(VK_LWIN, 900), NONE);
        assert_eq!(
            keys.feed(up(VK_LWIN, 950), LWIN),
            Verdict::Start(Some(VK_LWIN))
        );
        // The same when USER32 still believes the key is down.
        keys.feed(down(VK_LWIN, 2_000), NONE);
        keys.feed(down(b'L' as u32, 2_030), LWIN);
        keys.feed(down(VK_LWIN, 60_000), LWIN);
        assert_eq!(
            keys.feed(up(VK_LWIN, 60_050), LWIN),
            Verdict::Start(Some(VK_LWIN))
        );
        // A letter typed after unlocking is a letter, not Win+E.
        keys.feed(down(VK_LWIN, 70_000), NONE);
        keys.feed(down(b'L' as u32, 70_030), LWIN);
        assert_eq!(keys.feed(down(E.vk, 90_000), NONE), Verdict::Pass);
    }

    #[test]
    fn the_tick_counter_may_wrap_during_a_press() {
        let mut keys = shell();
        keys.feed(down(VK_LWIN, u32::MAX - 100), NONE);
        keys.feed(down(b'R' as u32, u32::MAX - 50), LWIN);
        // Still the same press: a repeat after the wrap must not look like a new one.
        keys.feed(down(VK_LWIN, 200), LWIN);
        assert_eq!(keys.feed(up(VK_LWIN, 250), LWIN), Verdict::Pass);
    }

    #[test]
    fn ctrl_escape_is_taken_once_with_its_repeats_and_its_release() {
        let mut keys = shell();
        assert_eq!(keys.feed(down(ESCAPE, 0), CTRL), Verdict::Start(None));
        for time in [500, 533, 566] {
            assert_eq!(keys.feed(down(ESCAPE, time), CTRL), Verdict::Swallow);
        }
        // Ctrl can be released first.
        assert_eq!(keys.feed(down(ESCAPE, 600), NONE), Verdict::Swallow);
        assert_eq!(keys.feed(up(ESCAPE, 620), NONE), Verdict::Swallow);
        assert_eq!(keys.feed(down(ESCAPE, 700), NONE), Verdict::Pass);
        assert_eq!(keys.feed(up(ESCAPE, 720), NONE), Verdict::Pass);
        assert_eq!(keys.feed(down(ESCAPE, 800), CTRL), Verdict::Start(None));
        // Its release went to another desktop. A later Escape belongs to the program in front.
        assert_eq!(keys.feed(down(ESCAPE, 9000), NONE), Verdict::Pass);
        assert_eq!(keys.feed(up(ESCAPE, 9050), NONE), Verdict::Pass);
    }

    #[test]
    fn only_plain_ctrl_escape_is_ours() {
        for mask in 0..32u32 {
            let held = Held {
                ctrl: mask & 1 != 0,
                alt: mask & 2 != 0,
                shift: mask & 4 != 0,
                left_win: mask & 8 != 0,
                right_win: mask & 16 != 0,
            };
            let key = down(ESCAPE, 5);
            let ours = mask == 1;
            assert_eq!(shell().feed(key, held) == Verdict::Start(None), ours);
            assert_eq!(contested(key, held), ours);
            assert_eq!(bare_escape(key, held), mask == 0);
        }
        assert!(contested(up(VK_LWIN, 0), LWIN));
        assert!(contested(down(VK_RWIN, 0), NONE));
        assert!(!contested(up(ESCAPE, 0), CTRL));
        assert!(!bare_escape(up(ESCAPE, 0), NONE));
    }

    #[test]
    fn a_key_claimed_by_a_game_or_remote_desktop_is_left_alone() {
        let mut keys = shell();
        let press = down(VK_LWIN, 0);
        assert!(contested(press, NONE));
        keys.refused(press);
        assert!(!keys.win_held());
        assert_eq!(keys.feed(up(VK_LWIN, 50), NONE), Verdict::Pass);
        // Another launcher may let the press through and keep only the release.
        keys.feed(down(VK_LWIN, 100), NONE);
        keys.refused(up(VK_LWIN, 130));
        assert!(!keys.win_held());
    }

    #[test]
    fn windows_own_start_menu_keeps_its_keys() {
        let mut keys = Gesture::new(false, vec![E]);
        keys.feed(down(VK_LWIN, 0), NONE);
        assert_eq!(keys.feed(up(VK_LWIN, 50), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(down(ESCAPE, 60), CTRL), Verdict::Pass);
        keys.feed(down(VK_LWIN, 100), NONE);
        assert_eq!(keys.feed(down(E.vk, 120), LWIN), Verdict::Chord(E));
    }

    #[test]
    fn only_chords_windows_refused_are_replaced_and_each_press_counts_once() {
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        assert_eq!(keys.feed(down(E.vk, 20), LWIN), Verdict::Chord(E));
        assert_eq!(keys.feed(down(E.vk, 520), LWIN), Verdict::Swallow);
        assert_eq!(keys.feed(up(E.vk, 540), LWIN), Verdict::Swallow);
        assert_eq!(keys.feed(down(E.vk, 560), LWIN), Verdict::Chord(E));
        assert_eq!(keys.feed(up(E.vk, 580), LWIN), Verdict::Swallow);
        // A registered chord never reaches this list and passes as a whole.
        assert_eq!(keys.feed(down(b'R' as u32, 600), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(up(b'R' as u32, 620), LWIN), Verdict::Pass);
        // With another modifier it is a different chord.
        let shifted = Held {
            shift: true,
            ..LWIN
        };
        assert_eq!(keys.feed(down(E.vk, 640), shifted), Verdict::Pass);
        assert_eq!(keys.feed(up(VK_LWIN, 660), shifted), Verdict::Pass);
        assert_eq!(keys.feed(down(E.vk, 700), NONE), Verdict::Pass);
    }

    #[test]
    fn win_space_is_reported_once_and_still_reaches_windows() {
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        assert_eq!(keys.feed(down(SPACE.vk, 20), LWIN), Verdict::Report(SPACE));
        assert_eq!(keys.feed(down(SPACE.vk, 520), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(up(SPACE.vk, 540), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(down(SPACE.vk, 560), LWIN), Verdict::Report(SPACE));
        assert_eq!(keys.feed(up(SPACE.vk, 580), LWIN), Verdict::Pass);
        assert_eq!(keys.feed(up(VK_LWIN, 600), LWIN), Verdict::Pass);
    }

    #[test]
    fn a_letter_that_overtakes_the_masked_release_is_not_a_chord() {
        // An automation tool sends Win down, Win up, E down without a pause. USER32 still has
        // Win down because the masked release is only being sent.
        let mut keys = shell();
        keys.feed(down(VK_LWIN, 0), NONE);
        assert_eq!(
            keys.feed(up(VK_LWIN, 0), LWIN),
            Verdict::Start(Some(VK_LWIN))
        );
        assert_eq!(keys.feed(down(E.vk, 0), LWIN), Verdict::Pass);
    }
}
