//! One show-desktop transaction per shell thread. Windows may call the shell
//! synchronously from any operation, including enumeration. Never borrow the
//! taskbar state or a transaction snapshot while inside USER32.
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Window {
    pub hwnd: usize,
    pub pid: u32,
    pub tid: u32,
}

pub(super) trait Desktop {
    /// The live, visible task windows in front-to-back Z order.
    fn windows(&self) -> Vec<Window>;
    fn foreground(&self) -> Option<Window>;
    /// None when the window is gone, not a task any more or has a new owner.
    fn is_minimized(&self, window: Window) -> Option<bool>;
    fn minimize(&self, window: Window);
    fn restore(&self, window: Window);
    fn focus(&self, window: Window);
    /// Supersede any pending focus or stack correction only for a real change.
    fn begin(&self) {}
    fn check_restored(&self, _ordered: Vec<Window>, _unchanged: Vec<Window>) {}
}

/// All windows but the one in front, which stays where it is.
pub(super) struct Others<'a, D> {
    pub desktop: &'a D,
    pub front: Window,
    /// The window that a dialog in front belongs to, or the one in front itself. A dialog goes
    /// with its window.
    pub owner: Window,
}

impl<D: Desktop> Desktop for Others<'_, D> {
    fn windows(&self) -> Vec<Window> {
        let mut all = self.desktop.windows();
        all.retain(|window| ![self.front, self.owner].contains(window));
        all
    }

    fn foreground(&self) -> Option<Window> {
        None
    }

    fn is_minimized(&self, window: Window) -> Option<bool> {
        self.desktop.is_minimized(window)
    }

    fn minimize(&self, window: Window) {
        self.desktop.minimize(window);
    }

    fn restore(&self, window: Window) {
        self.desktop.restore(window);
    }

    /// Whichever window came back, the user stays where they are.
    fn focus(&self, _: Window) {
        self.desktop.focus(self.owner);
    }

    fn begin(&self) {
        self.desktop.begin();
    }
}

struct Snapshot {
    // The full original order, including non-minimizable anchor windows.
    // Neither a pre-minimized task nor a disappearing window belongs here.
    ordered: Vec<Window>,
    // A protected or non-minimizable window can stay visible across an entire
    // hide/restore pair. It must not invalidate an otherwise valid snapshot.
    unchanged: Vec<Window>,
    foreground: Option<Window>,
}

enum Phase {
    Visible,
    Busy,
    Hidden(Snapshot),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Transition {
    Hidden(usize),
    Restored(usize),
    Unchanged,
    Reentrant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Request {
    Toggle,
    Minimize,
    Restore,
}

pub(super) struct WindowCycle(Cell<Phase>);

impl WindowCycle {
    pub const fn new() -> Self {
        Self(Cell::new(Phase::Visible))
    }

    pub fn apply(&self, desktop: &impl Desktop, request: Request) -> Transition {
        let previous = self.0.replace(Phase::Busy);
        if matches!(previous, Phase::Busy) {
            return Transition::Reentrant;
        }
        if request == Request::Restore && matches!(previous, Phase::Visible) {
            self.0.set(previous);
            return Transition::Unchanged;
        }
        let windows = desktop.windows();
        let phase = match previous {
            Phase::Hidden(saved) if request != Request::Restore => {
                // A fresh minimize or toggle acts on the visible tasks. If
                // no task has surfaced, repeated Win+M must preserve the snapshot.
                if windows.iter().any(|w| {
                    !saved.unchanged.contains(w) && desktop.is_minimized(*w) == Some(false)
                }) {
                    Phase::Visible
                } else if request == Request::Minimize {
                    self.0.set(Phase::Hidden(saved));
                    return Transition::Unchanged;
                } else {
                    Phase::Hidden(saved)
                }
            }
            phase => phase,
        };
        desktop.begin();
        match phase {
            Phase::Busy => Transition::Reentrant,
            Phase::Visible => {
                let foreground = desktop.foreground();
                let mut ordered = Vec::new();
                let mut unchanged = Vec::new();
                for win in windows {
                    if desktop.is_minimized(win) == Some(false) {
                        desktop.minimize(win);
                        // ShowWindow reports previous visibility. Only a confirmed
                        // state change authorizes a future restore or Z-order move.
                        if let Some(iconic) = desktop.is_minimized(win) {
                            ordered.push(win);
                            if !iconic {
                                unchanged.push(win);
                            }
                        }
                    }
                }
                let count = ordered.len() - unchanged.len();
                self.0.set(if count == 0 {
                    Phase::Visible
                } else {
                    Phase::Hidden(Snapshot {
                        ordered,
                        unchanged,
                        foreground,
                    })
                });
                Transition::Hidden(count)
            }
            Phase::Hidden(saved) => {
                let mut count = 0;
                // An explicit restore must never minimize a new task. Preserve
                // the focus of a new or manually restored visible foreground.
                let current = if request == Request::Restore {
                    desktop.foreground().filter(|win| {
                        windows.contains(win) && desktop.is_minimized(*win) == Some(false)
                    })
                } else {
                    None
                };
                // A task that rejected minimization may still be in front.
                // Remember it only while the same HWND, PID, TID and foreground
                // survive. Do not issue a restore command to a visible window.
                let mut focus = saved.foreground.filter(|win| {
                    saved.unchanged.contains(win)
                        && windows.contains(win)
                        && desktop.foreground() == Some(*win)
                        && desktop.is_minimized(*win) == Some(false)
                });
                let mut frontmost_restored = None;
                // SW_RESTORE activates each window. Restore back-to-front so
                // overlapping applications end up in their original order.
                for win in saved.ordered.iter().copied().rev() {
                    if windows.contains(&win)
                        && !saved.unchanged.contains(&win)
                        && desktop.is_minimized(win) == Some(true)
                    {
                        desktop.restore(win);
                        if desktop.is_minimized(win) == Some(false) {
                            count += 1;
                            frontmost_restored = Some(win);
                            if Some(win) == saved.foreground {
                                focus = Some(win);
                            }
                        }
                    }
                }
                // A corner click, the Run dialog, or an invisible broker can
                // have foreground ownership when the snapshot was captured.
                if count > 0
                    && let Some(win) = current
                        .filter(|w| desktop.is_minimized(*w) == Some(false))
                        .or(focus)
                        .filter(|w| desktop.is_minimized(*w) == Some(false))
                        .or(frontmost_restored)
                    && desktop.is_minimized(win) == Some(false)
                {
                    desktop.focus(win);
                    if count + saved.unchanged.len() == saved.ordered.len()
                        && saved.ordered.first() == Some(&win)
                    {
                        desktop.check_restored(saved.ordered, saved.unchanged);
                    }
                }
                self.0.set(Phase::Visible);
                Transition::Restored(count)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    fn win(n: u32) -> Window {
        Window {
            hwnd: n as usize,
            pid: n,
            tid: 1,
        }
    }

    struct Model {
        state: WindowCycle,
        begun: Cell<usize>,
        tasks: RefCell<Vec<(Window, bool)>>,
        events: RefCell<Vec<(&'static str, Window)>>,
        fixed: Vec<Window>,
        checked: RefCell<Option<(Vec<Window>, Vec<Window>)>>,
    }
    impl Model {
        fn new(tasks: Vec<(Window, bool)>) -> Self {
            Self {
                state: WindowCycle::new(),
                begun: Cell::default(),
                tasks: RefCell::new(tasks),
                events: RefCell::default(),
                fixed: Vec::new(),
                checked: RefCell::default(),
            }
        }
        fn toggle(&self) -> Transition {
            self.state.apply(self, Request::Toggle)
        }
        fn change(&self, win: Window, hidden: bool) {
            // Model an immediate WM_* notification and an overlapping toggle.
            assert_eq!(self.toggle(), Transition::Reentrant);
            assert_eq!(
                self.state.apply(self, Request::Minimize),
                Transition::Reentrant
            );
            assert_eq!(
                self.state.apply(self, Request::Restore),
                Transition::Reentrant
            );
            let mut tasks = self.tasks.borrow_mut();
            self.events
                .borrow_mut()
                .push((if hidden { "min" } else { "restore" }, win));
            if !self.fixed.contains(&win)
                && let Some(t) = tasks.iter_mut().find(|t| t.0 == win)
            {
                t.1 = hidden;
            }
        }
    }
    impl Desktop for Model {
        fn begin(&self) {
            self.begun.set(self.begun.get() + 1);
        }
        fn windows(&self) -> Vec<Window> {
            self.tasks.borrow().iter().map(|t| t.0).collect()
        }
        fn foreground(&self) -> Option<Window> {
            self.tasks.borrow().iter().find(|t| !t.1).map(|t| t.0)
        }
        fn is_minimized(&self, win: Window) -> Option<bool> {
            self.tasks.borrow().iter().find(|t| t.0 == win).map(|t| t.1)
        }
        fn minimize(&self, win: Window) {
            self.change(win, true);
        }
        fn restore(&self, win: Window) {
            self.change(win, false);
        }
        fn check_restored(&self, ordered: Vec<Window>, unchanged: Vec<Window>) {
            self.checked.replace(Some((ordered, unchanged)));
        }
        fn focus(&self, win: Window) {
            self.events.borrow_mut().push(("focus", win));
        }
    }

    #[test]
    fn minimize_and_restore_are_directional_and_repeatable() {
        let desk = Model::new(vec![(win(1), false), (win(2), true), (win(3), false)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Unchanged
        );
        for cycle in 0..25 {
            assert_eq!(
                desk.state.apply(&desk, Request::Minimize),
                Transition::Hidden(2)
            );
            for _ in 0..4 {
                assert_eq!(
                    desk.state.apply(&desk, Request::Minimize),
                    Transition::Unchanged
                );
            }
            assert_eq!(
                desk.state.apply(&desk, Request::Restore),
                Transition::Restored(2)
            );
            assert_eq!(
                desk.state.apply(&desk, Request::Restore),
                Transition::Unchanged
            );
            assert_eq!(desk.begun.get(), 2 * (cycle + 1));
            assert_eq!(desk.events.borrow().len(), 5 * (cycle + 1));
            assert_eq!(
                *desk.tasks.borrow(),
                [(win(1), false), (win(2), true), (win(3), false)]
            );
        }
        assert!(desk.events.borrow().iter().all(|(_, w)| *w != win(2)));
    }

    #[test]
    fn the_others_go_and_come_back_behind_the_window_in_front() {
        let desk = Model::new(vec![
            (win(1), false),
            (win(2), false),
            (win(3), true),
            (win(4), false),
        ]);
        let others = Others {
            desktop: &desk,
            front: win(9),
            owner: win(1),
        };
        assert_eq!(
            desk.state.apply(&others, Request::Toggle),
            Transition::Hidden(2)
        );
        assert_eq!(*desk.events.borrow(), [("min", win(2)), ("min", win(4))]);
        desk.events.borrow_mut().clear();
        assert_eq!(
            desk.state.apply(&others, Request::Toggle),
            Transition::Restored(2)
        );
        assert_eq!(
            *desk.events.borrow(),
            [("restore", win(4)), ("restore", win(2)), ("focus", win(1))]
        );
        assert_eq!(desk.is_minimized(win(3)), Some(true));
        // The window in front is not one of those whose order is checked.
        assert!(desk.checked.borrow().is_none());
    }

    #[test]
    fn minimize_and_toggle_share_one_snapshot() {
        let desk = Model::new(vec![(win(1), false), (win(2), true)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(1)
        );
        assert_eq!(desk.toggle(), Transition::Restored(1));
        assert_eq!(desk.toggle(), Transition::Hidden(1));
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Unchanged
        );
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(1)
        );
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Unchanged
        );
        assert_eq!(*desk.tasks.borrow(), [(win(1), false), (win(2), true)]);
    }

    #[test]
    fn minimize_never_restores_a_previously_refused_window() {
        let mut desk = Model::new(vec![(win(1), false), (win(2), false)]);
        desk.fixed.push(win(1));
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(1)
        );
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Unchanged
        );
        assert_eq!(desk.events.borrow().len(), 2);
        desk.tasks.borrow_mut()[0].1 = true;
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(1)
        );
        assert_eq!(*desk.tasks.borrow(), [(win(1), true), (win(2), false)]);
        assert!(!desk.events.borrow().contains(&("restore", win(1))));
    }

    #[test]
    fn minimize_newly_visible_workspace_does_not_inherit_old_minimized_windows() {
        let desk = Model::new(vec![(win(1), false), (win(2), false)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(2)
        );
        desk.tasks.borrow_mut().insert(0, (win(3), false));
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(1)
        );
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(1)
        );
        assert_eq!(
            *desk.tasks.borrow(),
            [(win(3), false), (win(1), true), (win(2), true)]
        );
    }

    #[test]
    fn restore_preserves_a_new_foreground_without_targeting_it_for_minimize() {
        let desk = Model::new(vec![(win(1), false), (win(2), false)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(2)
        );
        desk.tasks.borrow_mut().insert(0, (win(3), false));
        desk.events.borrow_mut().clear();
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(2)
        );
        assert_eq!(
            *desk.events.borrow(),
            [("restore", win(2)), ("restore", win(1)), ("focus", win(3))]
        );
        assert!(desk.checked.borrow().is_none());
    }

    #[test]
    fn restore_skips_manual_reopens_and_reused_handles() {
        let desk = Model::new(vec![(win(1), false), (win(2), false), (win(3), false)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(3)
        );
        let changed = Window { tid: 8, ..win(1) };
        desk.tasks
            .replace(vec![(win(3), false), (changed, true), (win(2), true)]);
        desk.events.borrow_mut().clear();
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(1)
        );
        assert_eq!(
            *desk.events.borrow(),
            [("restore", win(2)), ("focus", win(3))]
        );
        assert!(desk.is_minimized(changed).unwrap());
    }

    #[test]
    fn restore_with_no_remaining_window_does_not_focus_a_replacement() {
        let desk = Model::new(vec![(win(1), false)]);
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(1)
        );
        let changed = Window { pid: 314, ..win(1) };
        desk.tasks.replace(vec![(changed, false)]);
        desk.events.borrow_mut().clear();
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Restored(0)
        );
        assert!(desk.events.borrow().is_empty());
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Unchanged
        );
        assert_eq!(*desk.tasks.borrow(), [(changed, false)]);
    }

    #[test]
    fn all_refused_or_preminimized_means_no_restore_authority() {
        let mut desk = Model::new(vec![(win(1), false), (win(2), true)]);
        desk.fixed.push(win(1));
        assert_eq!(
            desk.state.apply(&desk, Request::Minimize),
            Transition::Hidden(0)
        );
        assert_eq!(
            desk.state.apply(&desk, Request::Restore),
            Transition::Unchanged
        );
        assert_eq!(*desk.events.borrow(), [("min", win(1))]);
        assert_eq!(*desk.tasks.borrow(), [(win(1), false), (win(2), true)]);
    }

    #[test]
    fn empty_and_pre_minimized_desktops_never_leave_pending_work() {
        let desk = Model::new(Vec::new());
        assert_eq!(desk.toggle(), Transition::Hidden(0));
        desk.tasks.borrow_mut().push((win(1), true));
        assert_eq!(desk.toggle(), Transition::Hidden(0));
        desk.tasks.borrow_mut().push((win(2), false));
        for _ in 0..100 {
            assert_eq!(desk.toggle(), Transition::Hidden(1));
            assert_eq!(desk.toggle(), Transition::Restored(1));
        }
        assert_eq!(*desk.tasks.borrow(), [(win(1), true), (win(2), false)]);
    }

    #[test]
    fn unrelated_frames_on_one_host_restore_independently() {
        let calculator = Window {
            hwnd: 0x602fa,
            pid: 6808,
            tid: 1,
        };
        let store = Window {
            hwnd: 0x50300,
            ..calculator
        };
        let desk = Model::new(vec![(calculator, false), (store, false)]);
        assert_eq!(desk.toggle(), Transition::Hidden(2));
        assert_eq!(desk.toggle(), Transition::Restored(2));
        assert_eq!(
            *desk.events.borrow(),
            [
                ("min", calculator),
                ("min", store),
                ("restore", store),
                ("restore", calculator),
                ("focus", calculator)
            ]
        );
        let desk = Model::new(vec![(calculator, true), (store, false)]);
        assert_eq!(desk.toggle(), Transition::Hidden(1));
        assert_eq!(desk.toggle(), Transition::Restored(1));
        assert_eq!(*desk.tasks.borrow(), [(calculator, true), (store, false)]);
    }

    #[test]
    fn nested_messages_preserve_focus_and_reverse_z_order() {
        let desk = Model::new(vec![
            (win(1), false),
            (win(2), true),
            (win(3), false),
            (win(4), false),
        ]);
        assert_eq!(desk.toggle(), Transition::Hidden(3));
        assert_eq!(desk.toggle(), Transition::Restored(3));
        assert_eq!(
            *desk.events.borrow(),
            [
                ("min", win(1)),
                ("min", win(3)),
                ("min", win(4)),
                ("restore", win(4)),
                ("restore", win(3)),
                ("restore", win(1)),
                ("focus", win(1))
            ]
        );
    }

    #[test]
    fn absent_foreground_falls_back_to_frontmost_restored_task() {
        let desk = Model::new(vec![(win(1), false), (win(2), false), (win(3), false)]);
        assert_eq!(desk.toggle(), Transition::Hidden(3));
        desk.tasks.borrow_mut().remove(0);
        assert_eq!(desk.toggle(), Transition::Restored(2));
        assert_eq!(
            desk.events.borrow().last().copied(),
            Some(("focus", win(2)))
        );
    }

    #[test]
    fn closed_and_reused_handles_are_excluded_from_a_fresh_cycle() {
        let desk = Model::new(vec![(win(1), false), (win(2), false), (win(3), false)]);
        assert_eq!(desk.toggle(), Transition::Hidden(3));
        desk.tasks.replace(vec![
            (Window { pid: 55, ..win(1) }, true),
            (win(2), false),
            (win(4), false),
        ]);
        assert_eq!(desk.toggle(), Transition::Hidden(2));
        assert_eq!(desk.events.borrow().len(), 5);
        assert_eq!(desk.toggle(), Transition::Restored(2));
        assert_eq!(
            *desk.tasks.borrow(),
            [
                (Window { pid: 55, ..win(1) }, true),
                (win(2), false),
                (win(4), false)
            ]
        );
    }

    #[test]
    fn a_newly_launched_frame_starts_a_fresh_cycle() {
        let desk = Model::new(vec![(win(1), false), (win(2), false)]);
        assert_eq!(desk.toggle(), Transition::Hidden(2));
        desk.tasks.borrow_mut().insert(0, (win(3), false));
        assert_eq!(desk.toggle(), Transition::Hidden(1));
        assert_eq!(desk.toggle(), Transition::Restored(1));
        assert_eq!(
            *desk.tasks.borrow(),
            [(win(3), false), (win(1), true), (win(2), true)]
        );
        assert_eq!(
            desk.events.borrow().last().copied(),
            Some(("focus", win(3)))
        );
    }

    #[test]
    fn preserved_z_order_keeps_the_middle_anchor_and_excludes_preminimized_tasks() {
        let [front, anchor, back, iconic] = [0x2021e, 0x902c4, 0x1029a, 0x4516].map(win);
        let mut desk = Model::new(vec![
            (front, false),
            (anchor, false),
            (iconic, true),
            (back, false),
        ]);
        desk.fixed.push(anchor);
        assert_eq!(desk.toggle(), Transition::Hidden(2));
        assert_eq!(desk.toggle(), Transition::Restored(2));
        assert_eq!(
            desk.checked.take(),
            Some((vec![front, anchor, back], vec![anchor]))
        );
        assert_eq!(
            *desk.events.borrow(),
            [
                ("min", front),
                ("min", anchor),
                ("min", back),
                ("restore", back),
                ("restore", front),
                ("focus", front)
            ]
        );
    }

    #[test]
    fn a_manually_minimized_anchor_has_no_restore_permission() {
        let [front, anchor, back] = [1, 2, 3].map(win);
        let mut desk = Model::new(vec![(front, false), (anchor, false), (back, false)]);
        desk.fixed.push(anchor);
        assert_eq!(desk.toggle(), Transition::Hidden(2));
        desk.fixed.clear();
        desk.tasks.borrow_mut()[1].1 = true;
        assert_eq!(desk.toggle(), Transition::Restored(2));
        assert!(desk.is_minimized(anchor).unwrap());
        assert!(!desk.events.borrow().contains(&("restore", anchor)));
    }

    #[test]
    fn unminimizable_windows_do_not_block_a_restore() {
        let desk = Model::new(vec![(win(1), false), (win(2), true)]);
        desk.state.0.set(Phase::Hidden(Snapshot {
            ordered: vec![win(1), win(2)],
            unchanged: vec![win(1)],
            foreground: Some(win(2)),
        }));
        assert_eq!(desk.toggle(), Transition::Restored(1));
        assert_eq!(*desk.tasks.borrow(), [(win(1), false), (win(2), false)]);
    }

    #[test]
    fn still_visible_original_foreground_survives_an_unrelated_restore() {
        let elevated = Window {
            hwnd: 0xa00a0,
            pid: 5340,
            tid: 17,
        };
        let task = Window {
            hwnd: 0x70220,
            pid: 7236,
            tid: 18,
        };
        let desk = Model::new(vec![(elevated, false), (task, true)]);
        desk.state.0.set(Phase::Hidden(Snapshot {
            ordered: vec![elevated, task],
            unchanged: vec![elevated],
            foreground: Some(elevated),
        }));
        assert_eq!(desk.toggle(), Transition::Restored(1));
        assert_eq!(
            *desk.events.borrow(),
            [("restore", task), ("focus", elevated)]
        );
        assert_eq!(*desk.tasks.borrow(), [(elevated, false), (task, false)]);
    }

    #[test]
    fn old_foreground_is_not_reclaimed_when_minimized_or_replaced() {
        let changed = Window { pid: 7, ..win(1) };
        for current in [vec![(win(1), true)], vec![(changed, true)], vec![]] {
            let desk = Model::new(current);
            desk.tasks.borrow_mut().push((win(2), true));
            desk.state.0.set(Phase::Hidden(Snapshot {
                ordered: vec![win(1), win(2)],
                unchanged: vec![win(1)],
                foreground: Some(win(1)),
            }));
            assert_eq!(desk.toggle(), Transition::Restored(1));
            assert_eq!(
                *desk.events.borrow(),
                [("restore", win(2)), ("focus", win(2))]
            );
        }
    }

    #[test]
    #[should_panic(expected = "RefCell already mutably borrowed")]
    fn legacy_borrow_reproduces_fault_with_synchronous_reentry() {
        let state = RefCell::new(vec![win(1)]);
        let old_wndproc = || drop(state.borrow());
        let mut outer = state.borrow_mut();
        outer.push(win(2));
        old_wndproc();
    }
}
