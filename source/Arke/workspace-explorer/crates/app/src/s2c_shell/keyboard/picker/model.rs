//! Pure layout selection logic. Indices are positions in a single immutable
//! HKL snapshot. The platform adapter revalidates the target and this list.
pub(super) const RESULT_MS: u64 = 960;
pub(super) const SHOW_MS: u64 = 175;
pub(super) const GRACE_MS: u64 = 135;
pub(super) const VERIFY_MS: u64 = 720;
/// The timer looks every 32 ms. After a longer pause the desktop thread was busy, the user has
/// typed on, and a switch would change the layout in the middle of other text (issue #1337).
const LATE_MS: u64 = 1500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    Menu,
    Preview,
    Confirmed,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Hide,
    Wait,
    Show(View),
    Post(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Browse,
    Hold { released: Option<u64>, native: bool },
    Await,
    Result(View),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Selection {
    pub(super) selected: usize,
    pub(super) origin: usize,
    len: usize,
    since: u64,
    seen: u64,
    phase: Phase,
}

impl Selection {
    /// `asked` is the time of the chord or the click, not the time its message was handled.
    pub(super) fn new(len: usize, current: usize, asked: u64, menu: bool) -> Option<Self> {
        if !(1..=4096).contains(&len) || current >= len || (len == 1 && !menu) {
            return None;
        }
        let phase = if menu {
            Phase::Browse
        } else {
            Phase::Hold {
                released: None,
                native: false,
            }
        };
        Some(Self {
            selected: if menu { current } else { (current + 1) % len },
            origin: current,
            len,
            since: asked,
            seen: asked,
            phase,
        })
    }
    pub(super) fn late(self, now: u64) -> bool {
        now.saturating_sub(self.seen) >= LATE_MS
    }
    pub(super) fn menu(self) -> bool {
        self.phase == Phase::Browse
    }
    pub(super) fn pending(self) -> bool {
        self.phase == Phase::Await
    }
    pub(super) fn hold(self) -> bool {
        matches!(self.phase, Phase::Hold { .. })
    }
    pub(super) fn advance(&mut self, actual: usize) {
        if let Phase::Hold { released, native } = &mut self.phase {
            if actual != self.origin {
                *native = true;
            }
            // One physical key-down per WM_HOTKEY. Never issue a second
            // request while the OS has already taken over this gesture.
            self.selected = if *native {
                actual
            } else {
                (self.selected + 1) % self.len
            };
            *released = None;
        }
    }
    pub(super) fn choose(&mut self, index: usize, now: u64, actual: usize) -> Action {
        if !self.menu() || index >= self.len || actual != self.origin || self.late(now) {
            return Action::Hide;
        }
        self.selected = index;
        self.commit(now)
    }
    fn finish(&mut self, now: u64, actual: usize, view: View) -> Action {
        self.selected = actual;
        self.phase = Phase::Result(view);
        self.since = now;
        Action::Show(view)
    }
    fn commit(&mut self, now: u64) -> Action {
        if self.selected == self.origin {
            return self.finish(now, self.origin, View::Confirmed);
        }
        self.phase = Phase::Await;
        self.since = now;
        Action::Post(self.selected)
    }
    pub(super) fn poll(&mut self, now: u64, held: bool, actual: usize, cancel: bool) -> Action {
        if cancel || now < self.since || actual >= self.len || self.late(now) {
            return Action::Hide;
        }
        self.seen = now;
        let elapsed = now - self.since;
        match self.phase {
            Phase::Browse => {
                if elapsed < 15_000 && self.origin == actual {
                    Action::Show(View::Menu)
                } else {
                    Action::Hide
                }
            }
            Phase::Hold { released, native } => {
                if elapsed >= 10_000 {
                    return Action::Hide;
                }
                let native = native || actual != self.origin;
                if native {
                    self.selected = actual;
                }
                if held {
                    if released.is_some() {
                        return Action::Hide;
                    }
                    self.phase = Phase::Hold {
                        released: None,
                        native,
                    };
                    if elapsed >= SHOW_MS {
                        Action::Show(View::Preview)
                    } else {
                        Action::Wait
                    }
                } else {
                    let up = released.unwrap_or(now);
                    self.phase = Phase::Hold {
                        released: Some(up),
                        native,
                    };
                    if now.saturating_sub(up) < GRACE_MS {
                        Action::Wait
                    } else if native {
                        self.finish(now, actual, View::Confirmed)
                    } else {
                        self.commit(now)
                    }
                }
            }
            Phase::Await => {
                if actual == self.selected {
                    self.finish(now, actual, View::Confirmed)
                } else if actual != self.origin {
                    // An independent change is authoritative. Never retry.
                    Action::Hide
                } else if elapsed >= VERIFY_MS {
                    self.finish(now, actual, View::Unchanged)
                } else {
                    Action::Wait
                }
            }
            Phase::Result(view) => {
                if actual == self.selected && elapsed < RESULT_MS {
                    Action::Show(view)
                } else {
                    Action::Hide
                }
            }
        }
    }
}

pub(super) fn identity(hkl: usize) -> u32 {
    hkl as u32
}

pub(super) fn unique(ids: &[usize]) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    ids.iter()
        .copied()
        .filter(|id| identity(*id) != 0 && seen.insert(identity(*id)))
        .collect()
}

pub(super) fn page(len: usize, slots: usize, selected: usize) -> usize {
    if slots == 0 || len <= slots {
        return 0;
    }
    (selected.min(len - 1) / slots) * slots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Win+Space at 0 with two layouts, the first one active.
    fn chord() -> Selection {
        Selection::new(2, 0, 0, false).unwrap()
    }

    #[test]
    fn a_chord_sends_one_switch_after_its_release() {
        let mut s = chord();
        assert_eq!(s.poll(10, true, 0, false), Action::Wait);
        assert_eq!(s.poll(SHOW_MS, true, 0, false), Action::Show(View::Preview));
        assert_eq!(s.poll(300, false, 0, false), Action::Wait);
        assert_eq!(s.poll(300 + GRACE_MS, false, 0, false), Action::Post(1));
        assert_eq!(s.poll(500, false, 0, false), Action::Wait);
        assert_eq!(s.poll(520, false, 1, false), Action::Show(View::Confirmed));
    }

    #[test]
    fn a_switch_is_never_sent_late() {
        // The message of the chord waited behind other work.
        let mut s = chord();
        assert_eq!(s.poll(LATE_MS, false, 0, false), Action::Hide);
        // The desktop thread stopped while the key was held.
        let mut s = chord();
        assert_eq!(s.poll(32, true, 0, false), Action::Wait);
        assert_eq!(s.poll(32 + LATE_MS, false, 0, false), Action::Hide);
        // The click on an entry waited.
        let mut s = Selection::new(2, 0, 0, true).unwrap();
        assert_eq!(s.poll(32, false, 0, false), Action::Show(View::Menu));
        assert_eq!(s.choose(1, 32 + LATE_MS, 0), Action::Hide);
        assert_eq!(s.choose(1, 31 + LATE_MS, 0), Action::Post(1));
    }

    #[test]
    fn a_long_hold_is_not_late() {
        let mut s = chord();
        for tick in 1..100 {
            assert_ne!(s.poll(tick * 32, true, 0, false), Action::Hide);
        }
        assert_eq!(s.poll(3200, false, 0, false), Action::Wait);
        assert_eq!(s.poll(3200 + GRACE_MS, false, 0, false), Action::Post(1));
    }

    #[test]
    fn a_layout_that_changed_by_itself_gets_no_second_switch() {
        let mut s = chord();
        assert_eq!(s.poll(10, true, 1, false), Action::Wait);
        assert_eq!(s.poll(40, false, 1, false), Action::Wait);
        assert_eq!(
            s.poll(40 + GRACE_MS, false, 1, false),
            Action::Show(View::Confirmed)
        );
        // Another window came in front: the adapter reports it as cancelled.
        let mut s = chord();
        assert_eq!(s.poll(10, false, 0, true), Action::Hide);
    }
}
