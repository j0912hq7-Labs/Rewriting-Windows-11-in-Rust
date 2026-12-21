//! In the compatibility path the system can briefly switch to a cloaked
//! window on release of the Windows key. Do not enter a modal popup loop
//! while the release is pending. Keep the original input target by identity.
use super::window_cycle::Window;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Goal {
    Menu,
    KeepInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Wait,
    Focus(Window),
    CheckLayout,
    Open,
    Done,
    Cancel,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Pending {
    pub(super) goal: Goal,
    pub(super) origin: Option<Window>,
    since: u64,
    released_at: Option<u64>,
    layout_checked: bool,
}

impl Pending {
    pub(super) fn new(goal: Goal, origin: Option<Window>, now: u64) -> Self {
        Self {
            goal,
            origin,
            since: now,
            released_at: None,
            layout_checked: false,
        }
    }

    /// A missing foreground includes both NULL and a DWM-cloaked broker.
    /// Never redirect an action to a new visible window chosen by the user.
    pub(super) fn poll(
        &mut self,
        now: u64,
        held: bool,
        front: Option<Window>,
        tray: Option<Window>,
    ) -> Step {
        if now.saturating_sub(self.since) > 10_000 {
            return Step::Cancel;
        }
        if front.is_some() && front != self.origin && !(self.goal == Goal::Menu && front == tray) {
            return Step::Cancel;
        }
        if held {
            return if self.released_at.is_none() {
                Step::Wait
            } else {
                Step::Cancel
            };
        }
        let elapsed = now.saturating_sub(*self.released_at.get_or_insert(now));
        match self.goal {
            Goal::KeepInput => match self.origin {
                None => Step::Cancel,
                Some(_) if elapsed >= 560 => {
                    if front == self.origin {
                        Step::Done
                    } else {
                        Step::Cancel
                    }
                }
                Some(target) if front.is_none() => Step::Focus(target),
                Some(_) if elapsed >= 105 && !self.layout_checked => {
                    self.layout_checked = true;
                    Step::CheckLayout
                }
                Some(_) => Step::Wait,
            },
            // A native popup owned by a background tray can ignore Escape
            // and survive clicks in unrelated apps. Allow Win-up to settle
            // before claiming foreground. Retry a short time if USER32 is busy.
            Goal::Menu if elapsed >= 640 => Step::Cancel,
            Goal::Menu if elapsed >= 160 => Step::Open,
            Goal::Menu => Step::Wait,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOTE: Window = Window {
        hwnd: 0x10266,
        pid: 1,
        tid: 2,
    };
    const OTHER: Window = Window {
        hwnd: 3,
        pid: 1,
        tid: 2,
    };
    const TRAY: Window = Window {
        hwnd: 0x100dc,
        pid: 7,
        tid: 8,
    };

    #[test]
    fn menu_waits_for_physical_release_and_broker_transition() {
        let mut x = Pending::new(Goal::Menu, Some(NOTE), 0);
        assert_eq!(x.poll(900, true, Some(NOTE), Some(TRAY)), Step::Wait);
        assert_eq!(x.poll(920, false, Some(NOTE), Some(TRAY)), Step::Wait);
        assert_eq!(x.poll(960, false, None, Some(TRAY)), Step::Wait);
        assert_eq!(x.poll(1080, false, None, Some(TRAY)), Step::Open);
        assert_eq!(x.poll(1100, false, Some(TRAY), Some(TRAY)), Step::Open);
        assert_eq!(x.poll(1650, false, None, Some(TRAY)), Step::Cancel);
    }
    #[test]
    fn keyboard_focus_is_returned_only_over_a_missing_or_cloaked_foreground() {
        let mut space = Pending::new(Goal::KeepInput, Some(NOTE), 0);
        assert_eq!(space.poll(0, false, Some(NOTE), Some(TRAY)), Step::Wait);
        assert_eq!(space.poll(100, false, None, Some(TRAY)), Step::Focus(NOTE));
        assert_eq!(
            space.poll(125, false, Some(NOTE), Some(TRAY)),
            Step::CheckLayout
        );
        assert_eq!(space.poll(175, false, Some(NOTE), Some(TRAY)), Step::Wait);
        assert_eq!(space.poll(600, false, Some(NOTE), Some(TRAY)), Step::Done);
    }
    #[test]
    fn another_visible_window_or_a_new_chord_cancels_pending_work() {
        for goal in [Goal::Menu, Goal::KeepInput] {
            let mut p = Pending::new(goal, Some(NOTE), 0);
            assert_eq!(p.poll(0, false, Some(NOTE), Some(TRAY)), Step::Wait);
            assert_eq!(p.poll(160, false, Some(OTHER), Some(TRAY)), Step::Cancel);
            assert_eq!(p.poll(160, true, None, Some(TRAY)), Step::Cancel);
            assert_eq!(p.poll(10_001, false, None, Some(TRAY)), Step::Cancel);
        }
    }
}
