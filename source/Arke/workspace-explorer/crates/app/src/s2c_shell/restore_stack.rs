//! A frame host can finish activating a secondary window after another app
//! received SW_RESTORE. Check only the exact group the shell just restored.
//! Never borrow thread state across user32 or activate a background window.
use super::window_cycle::Window;
use super::{ffi, foreground, taskbar};
use std::cell::Cell;
use std::collections::HashSet;
use std::time::Instant;
use windows::Win32::Foundation::{SetLastError, WIN32_ERROR};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
};

const LIMIT_MS: u128 = 540;
const CHECK_AFTER_MS: u128 = 95;
// Observe the first mixed result on the first 70-ms timer tick. Keep the
// request threshold and the two independent observations unchanged.
const MIXED_SAMPLE_MS: u128 = 45;
const RELEASE_MS: u128 = 260;
const FINISH_AFTER_MS: u128 = 340;
const MIXED_FINISH_MS: u128 = 495;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Move {
    target: Window,
    after: Window,
}

#[derive(Debug, PartialEq, Eq)]
enum Order {
    Matched,
    Changed,
    Misplaced(Move),
}

fn order(expected: &[Window], current: &[Window]) -> Order {
    if expected.len() != current.len() || expected.first() != current.first() || expected.len() < 3
    {
        return Order::Changed;
    }
    let mut handles = HashSet::with_capacity(expected.len());
    let mut remaining: HashSet<_> = expected.iter().copied().collect();
    if expected.iter().any(|win| !handles.insert(win.hwnd))
        || current.iter().any(|win| !remaining.remove(win))
        || !remaining.is_empty()
    {
        return Order::Changed;
    }
    for (pair, actual) in expected.windows(2).zip(&current[1..]) {
        if &pair[1] != actual {
            return Order::Misplaced(Move {
                target: pair[1],
                after: pair[0],
            });
        }
    }
    Order::Matched
}

/// An application that stayed visible can be used as an insertion point.
/// It is never a target. Preserve the relative order of all such anchors and
/// reject any change to their identities or order during the transaction.
fn anchored_order(expected: &[Window], current: &[Window], anchors: &[Window]) -> Order {
    let ordinary = order(expected, current);
    if anchors.is_empty() || ordinary == Order::Changed {
        return ordinary;
    }
    if !expected
        .iter()
        .filter(|win| anchors.contains(win))
        .eq(anchors)
        || !current
            .iter()
            .filter(|win| anchors.contains(win))
            .eq(anchors)
    {
        return Order::Changed;
    }
    if ordinary == Order::Matched {
        return ordinary;
    }
    // At the last immutable boundary, only crossing to the wrong side
    // needs correction. If a task is already below it, order the other
    // restored tasks around that task without naming the fixed HWND.
    for pair in expected.windows(2) {
        if anchors.last() == Some(&pair[0])
            && current.iter().position(|w| *w == pair[0])
                < current.iter().position(|w| *w == pair[1])
        {
            continue;
        }
        if !anchors.contains(&pair[1]) && !current.windows(2).any(|seen| seen == pair) {
            return Order::Misplaced(Move {
                target: pair[1],
                after: pair[0],
            });
        }
    }
    Order::Changed
}

impl Move {
    // A different integrity level can reject a request even when the other
    // app is only an insertion point. Moving our restored task to the bottom
    // crosses the final anchor without passing its HWND to SetWindowPos.
    fn insert_after(self, anchors: &[Window]) -> ffi::HWND {
        if anchors.last() == Some(&self.after) {
            ffi::HWND_BOTTOM
        } else {
            self.after.hwnd as ffi::HWND
        }
    }

    fn projected(self, current: &[Window], anchors: &[Window]) -> Option<Vec<Window>> {
        let mut result = current.to_vec();
        let source = result.iter().position(|task| *task == self.target)?;
        result.remove(source);
        let after = result.iter().position(|task| *task == self.after)?;
        if anchors.last() == Some(&self.after) {
            result.push(self.target);
        } else {
            result.insert(after + 1, self.target);
        }
        Some(result)
    }
}

type Position = (i32, i32);

fn cursor() -> Option<Position> {
    let mut point = ffi::POINT::default();
    // SAFETY: the output is a local POINT initialized before calling USER32.
    (unsafe { ffi::GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Trigger {
    buttons: u8,
    point: Position,
}

fn trigger() -> Option<Trigger> {
    let point = cursor()?;
    let mut buttons = 0;
    for (i, key) in [ffi::VK_LWIN, ffi::VK_RWIN, 0x44, 0x01]
        .into_iter()
        .enumerate()
    {
        // SAFETY: only query the down bits of the taskbar action's own keys.
        if unsafe { ffi::GetAsyncKeyState(key as i32) < 0 } {
            buttons |= 1 << i;
        }
    }
    Some(Trigger { buttons, point })
}

fn release_edge(
    began: Option<Trigger>,
    now: Option<Trigger>,
    before: Option<u32>,
    latest: Option<u32>,
    elapsed: u128,
) -> bool {
    let (Some(start), Some(end), Some(previous), Some(stamp)) = (began, now, before, latest) else {
        return false;
    };
    // GetLastInputInfo before WM_HOTKEY can still refer to the earlier input.
    // Budget the observed edge by the monotonic transaction clock. Accept
    // only a strict subset of the originally held keys at the same point.
    let delta = stamp.wrapping_sub(previous);
    start.point == end.point
        && start.buttons != end.buttons
        && start.buttons & end.buttons == end.buttons
        && elapsed <= RELEASE_MS
        && delta > 0
        && delta < 1 << 31
}

struct Check {
    expected: Vec<Window>,
    anchors: Vec<Window>,
    // After every accepted request, await *exactly* its expected result
    // before considering a second correction for another restored task.
    projected: Option<Vec<Window>>,
    moved: Vec<Move>,
    input: Option<u32>,
    release_at: Option<Trigger>,
    relower_desktop: bool,
    started: Instant,
    prior: Option<Move>,
}

thread_local! {
    static PENDING: Cell<Option<Check>> = const { Cell::new(None) };
    static GENERATION: Cell<u32> = const { Cell::new(0) };
}

pub(super) fn cancel() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    PENDING.set(None);
}

pub(super) fn watch(expected: Vec<Window>, anchors: Vec<Window>) {
    cancel();
    if expected.len() >= 3 {
        PENDING.set(Some(Check {
            expected,
            input: foreground::input_stamp(),
            release_at: if anchors.is_empty() { None } else { trigger() },
            relower_desktop: false,
            started: Instant::now(),
            prior: None,
            anchors,
            projected: None,
            moved: Vec::new(),
        }));
    }
}

fn eligible(win: Window) -> bool {
    let hwnd = win.hwnd as ffi::HWND;
    if !super::desktop_actor::accepts(win) { return false; }
    if foreground::window(hwnd) != Some(win) || !taskbar::is_taskbar_window(hwnd) {
        return false;
    }
    // SAFETY: read attributes of the observed top-level window. Special
    // bands, owned dialogs and minimized windows must keep their own order.
    unsafe {
        ffi::GetWindow(hwnd, ffi::GW_OWNER).is_null()
            && ffi::IsIconic(hwnd) == 0
            && (ffi::GetWindowLongW(hwnd, ffi::GWL_EXSTYLE) as u32 & ffi::WS_EX_TOPMOST) == 0
    }
}

fn visible_order() -> Vec<Window> {
    foreground::top_level()
        .into_iter()
        .filter(|win| {
            let hwnd = win.hwnd as ffi::HWND;
            // SAFETY: IsIconic tolerates a window closing during enumeration.
            unsafe { ffi::IsIconic(hwnd) == 0 && taskbar::is_taskbar_window(hwnd) }
        })
        .collect()
}

fn can_request(
    elapsed: u128,
    input: Option<u32>,
    now: Option<u32>,
    candidate: Move,
    prior: Option<Move>,
    requested: Option<Move>,
    deadline: u128,
) -> bool {
    (CHECK_AFTER_MS..deadline).contains(&elapsed)
        && input.is_some()
        && input == now
        && prior == Some(candidate)
        && requested.is_none()
}

impl Check {
    fn poll(&mut self, generation: u32) -> bool {
        // An asynchronous move may complete after the requesting thread
        // already lowered its own Progman. Repeat on the next timer tick.
        if std::mem::take(&mut self.relower_desktop) {
            super::desktop::lower_desktop();
        }
        let elapsed = self.started.elapsed().as_millis();
        let first_sample = if self.anchors.is_empty() {
            CHECK_AFTER_MS
        } else {
            MIXED_SAMPLE_MS
        };
        if elapsed < first_sample {
            return true;
        }
        if elapsed >= LIMIT_MS
            || foreground::window(foreground::current()).as_ref() != self.expected.first()
            || GENERATION.get() != generation
        {
            if !self.anchors.is_empty() {
                log::info!(
                    "s2c-stack: mixed stopped before sample elapsed_ms={elapsed} moves={}",
                    self.moved.len()
                );
            }
            return false;
        }
        let input = foreground::input_stamp();
        if !self.anchors.is_empty() && self.input != input {
            let live = trigger();
            if !self.moved.is_empty()
                || !release_edge(self.release_at, live, self.input, input, elapsed)
            {
                log::info!(
                    "s2c-stack: mixed input changed elapsed_ms={elapsed} moves={}",
                    self.moved.len()
                );
                return false;
            }
            self.release_at = live;
            self.input = input;
            // A release between samples starts a fresh pair of observations.
            self.prior = None;
            log::info!("s2c-stack: mixed release observed elapsed_ms={elapsed}");
        }
        let current = visible_order();
        let result = anchored_order(&self.expected, &current, &self.anchors);
        let deadline = if self.anchors.is_empty() {
            FINISH_AFTER_MS
        } else {
            MIXED_FINISH_MS
        };
        if elapsed >= deadline || result == Order::Changed {
            log::info!(
                "s2c-stack: tasks={} result={result:?} requested={} elapsed_ms={elapsed}",
                self.expected.len(),
                !self.moved.is_empty()
            );
            return false;
        }
        let Order::Misplaced(candidate) = result else {
            self.prior = None;
            return true;
        };
        let previous = self.prior.replace(candidate);
        // Two independent observations of a stable mismatch precede each
        // operation. For ordinary frames keep the original one-move budget.
        if self
            .projected
            .as_ref()
            .is_some_and(|wanted| wanted != &current)
            || self.anchors.contains(&candidate.target)
            || self.anchors.is_empty() && !self.moved.is_empty()
        {
            self.prior = None;
            return true;
        }
        // Recheck identity, input and transaction before changing Z order.
        if !can_request(
            elapsed,
            self.input,
            foreground::input_stamp(),
            candidate,
            previous,
            self.moved
                .iter()
                .copied()
                .find(|old| old.target == candidate.target),
            deadline,
        ) || !self.expected.iter().copied().all(eligible)
            || foreground::window(foreground::current()).as_ref() != self.expected.first()
            || foreground::input_stamp() != self.input
            || GENERATION.get() != generation
            || self.started.elapsed().as_millis() >= deadline
        {
            return true;
        }
        let flags =
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        let Some(wanted) = candidate.projected(&current, &self.anchors) else {
            return false;
        };
        self.projected = Some(wanted);
        self.moved.push(candidate);
        self.prior = None;
        let after = candidate.insert_after(&self.anchors);
        let bottom = after == ffi::HWND_BOTTOM;
        // SAFETY: both handles have their original owner PID and TID, and
        // neither has an owner or belongs to the topmost band. For a separate
        // input queue, post the operation rather than waiting for its handler.
        let accepted = unsafe {
            SetLastError(WIN32_ERROR(0));
            ffi::SetWindowPos(
                candidate.target.hwnd as ffi::HWND,
                after,
                0,
                0,
                0,
                0,
                flags.0,
            )
        } != 0;
        let last_error = if accepted {
            0
        } else {
            // SAFETY: read the return status on this thread before any other API.
            unsafe { ffi::GetLastError() }
        };
        if accepted && bottom {
            super::desktop::lower_desktop();
            self.relower_desktop = true;
        }
        log::info!(
            "s2c-stack: {candidate:?} accepted={accepted} bottom={bottom} last_error={last_error} elapsed_ms={elapsed}"
        );
        accepted
    }
}

/// Use the existing, bounded return-focus timer. Reentrant shell callbacks
/// can start a new transaction while we poll, so never reinstall a stale one.
pub(super) fn tick() {
    let generation = GENERATION.get();
    if let Some(mut check) = PENDING.take()
        && check.poll(generation)
        && GENERATION.get() == generation
    {
        PENDING.set(Some(check));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(hwnd: usize) -> Window {
        Window {
            hwnd,
            pid: 6056,
            tid: 6110,
        }
    }

    #[test]
    fn six_window_capture_keeps_foreground_and_repairs_only_one_secondary_frame() {
        let expected = [0x902a8, 0x302fc, 0x902f6, 0x1027c, 0x202e0, 0x301ac].map(app);
        let mut current = expected;
        current.swap(2, 3);
        let adjustment = Move {
            target: expected[2],
            after: expected[1],
        };
        assert_eq!(order(&expected, &current), Order::Misplaced(adjustment));
        assert_eq!(order(&expected, &expected), Order::Matched);
        assert!(!can_request(
            140,
            Some(3),
            Some(3),
            adjustment,
            None,
            None,
            FINISH_AFTER_MS
        ));
        assert!(can_request(
            210,
            Some(3),
            Some(3),
            adjustment,
            Some(adjustment),
            None,
            FINISH_AFTER_MS
        ));
        assert!(!can_request(
            210,
            Some(3),
            Some(4),
            adjustment,
            Some(adjustment),
            None,
            FINISH_AFTER_MS
        ));
        assert!(!can_request(
            210,
            None,
            None,
            adjustment,
            Some(adjustment),
            None,
            FINISH_AFTER_MS
        ));
        assert!(!can_request(
            210,
            Some(3),
            Some(3),
            adjustment,
            Some(adjustment),
            Some(adjustment),
            FINISH_AFTER_MS
        ));
        assert!(!can_request(
            350,
            Some(3),
            Some(3),
            adjustment,
            Some(adjustment),
            None,
            FINISH_AFTER_MS
        ));
    }

    #[test]
    fn new_tasks_reused_handles_duplicate_or_changed_foreground_are_never_reordered() {
        let [a, b, c, d] = [1, 2, 3, 4].map(app);
        let expected = [a, b, c];
        let foreign = Window {
            tid: c.tid + 1,
            ..c
        };
        let replaced = Window {
            pid: b.pid + 1,
            ..b
        };
        for current in [
            [a, b, d],
            [b, a, c],
            [a, c, c],
            [a, foreign, b],
            [a, c, replaced],
        ] {
            assert_eq!(order(&expected, &current), Order::Changed);
        }
        assert_eq!(order(&expected, &[a, c]), Order::Changed);
        assert_eq!(order(&expected, &[a, b, c, d]), Order::Changed);
        assert_eq!(order(&[a, c, c], &[a, c, c]), Order::Changed);
        assert_eq!(order(&[a, c, foreign], &[a, foreign, c]), Order::Changed);
    }

    #[test]
    fn elevated_middle_window_stays_fixed_and_only_the_restored_lower_task_moves() {
        let [note, elevated, arke] = [0x2021e, 0x902c4, 0x1029a].map(app);
        let wanted = [note, elevated, arke];
        let seen = [note, arke, elevated];
        let request = Move {
            target: arke,
            after: elevated,
        };
        assert_eq!(
            anchored_order(&wanted, &seen, &[elevated]),
            Order::Misplaced(request)
        );
        assert_eq!(request.projected(&seen, &[elevated]).unwrap(), wanted);
        assert_eq!(
            anchored_order(&wanted, &wanted, &[elevated]),
            Order::Matched
        );
        assert_eq!(
            anchored_order(&wanted, &seen, &[elevated, arke]),
            Order::Changed
        );
        assert_eq!(anchored_order(&wanted, &seen, &[app(55)]), Order::Changed);
    }

    #[test]
    fn guest_26100_last_anchor_uses_only_regular_target_and_bottom_sentinel() {
        let [note, high, arke] = [0x5013a, 0x502c8, 0x1028c].map(app);
        let current = [note, arke, high];
        let wanted = [note, high, arke];
        let Order::Misplaced(mv) = anchored_order(&wanted, &current, &[high]) else {
            panic!("missing mixed correction");
        };
        assert_eq!(mv.target, arke);
        assert_eq!(mv.insert_after(&[high]), ffi::HWND_BOTTOM);
        assert_eq!(mv.projected(&current, &[high]).unwrap(), wanted);
        assert_eq!(mv.insert_after(&[]), high.hwnd as ffi::HWND);
    }

    #[test]
    fn ordinary_tasks_follow_the_last_boundary_in_their_saved_order() {
        let [a, h, b, c] = [21, 22, 23, 24].map(app);
        let wanted = [a, h, b, c];
        let mut current = vec![a, b, h, c];
        for task in [b, c] {
            let Order::Misplaced(mv) = anchored_order(&wanted, &current, &[h]) else {
                panic!("missing task");
            };
            assert_eq!(mv.target, task);
            assert_ne!(mv.insert_after(&[h]), h.hwnd as ffi::HWND);
            current = mv.projected(&current, &[h]).unwrap();
        }
        assert_eq!(current, wanted);
    }

    #[test]
    fn a_release_must_drop_only_the_keys_held_at_the_same_point() {
        let down = |buttons| {
            Some(Trigger {
                buttons,
                point: (1278, 779),
            })
        };
        let edge = |a, b| release_edge(down(a), down(b), Some(42), Some(301), 153);
        assert!(edge(0b0101, 0b0001)); // D released before left Win
        assert!(edge(0b0110, 0)); // right Win and D released together
        assert!(edge(0b1000, 0)); // corner button
        assert!(!edge(0b0101, 0b0101)); // repeat or new input
        assert!(!edge(0b0001, 0b0101)); // D pressed again
        assert!(!edge(0b0101, 0b0110)); // different Win key
        assert!(!edge(0, 0));
        let moved = Some(Trigger {
            buttons: 0,
            point: (1277, 779),
        });
        assert!(!release_edge(down(8), moved, Some(42), Some(43), 83));
    }

    #[test]
    fn releases_are_bounded_by_live_time_and_require_valid_stamps() {
        let down = |buttons| {
            Some(Trigger {
                buttons,
                point: (810, 704),
            })
        };
        let edge = |a, b, elapsed| release_edge(down(5), down(0), a, b, elapsed);
        assert!(edge(Some(12), Some(8500), 157));
        assert!(edge(Some(u32::MAX - 3), Some(12), 156));
        assert!(!edge(Some(15), Some(12), 154));
        assert!(!edge(Some(12), Some(12), 150));
        assert!(!edge(None, Some(12), 158));
        assert!(!edge(Some(12), None, 160));
        assert!(!edge(Some(1), Some(99), RELEASE_MS + 1));
    }

    #[test]
    fn mixed_check_observes_early_but_still_needs_two_matches() {
        let [high, task] = [51, 52].map(app);
        let mv = Move {
            target: task,
            after: high,
        };
        assert!(!can_request(
            75,
            Some(17),
            Some(17),
            mv,
            None,
            None,
            MIXED_FINISH_MS
        ));
        assert!(can_request(
            150,
            Some(17),
            Some(17),
            mv,
            Some(mv),
            None,
            MIXED_FINISH_MS
        ));
        assert!(!can_request(
            150,
            Some(17),
            Some(19),
            mv,
            Some(mv),
            None,
            MIXED_FINISH_MS
        ));
        assert!(!can_request(
            150,
            Some(19),
            Some(19),
            mv,
            None,
            None,
            MIXED_FINISH_MS
        ));
    }

    #[test]
    fn all_four_window_mixed_orders_respect_anchors_and_never_repeat_a_target() {
        let expected = [1, 2, 3, 4].map(app);
        for mask in 1usize..16 {
            let anchors = expected
                .into_iter()
                .filter(|win| mask & (1 << (win.hwnd - 1)) != 0)
                .collect::<Vec<_>>();
            for b in 2..=4 {
                for c in 2..=4 {
                    if c == b {
                        continue;
                    }
                    let mut tasks = vec![app(1), app(b), app(c), app(9 - b - c)];
                    if !tasks
                        .iter()
                        .filter(|win| anchors.contains(win))
                        .eq(&anchors)
                    {
                        assert_eq!(anchored_order(&expected, &tasks, &anchors), Order::Changed);
                        continue;
                    }
                    let mut moved = HashSet::new();
                    while let Order::Misplaced(mv) = anchored_order(&expected, &tasks, &anchors) {
                        assert_ne!(mv.target, expected[0]);
                        assert!(!anchors.contains(&mv.target));
                        assert!(moved.insert(mv.target));
                        tasks = mv.projected(&tasks, &anchors).unwrap();
                    }
                    assert_eq!(tasks, expected);
                }
            }
        }
    }

    #[test]
    fn all_four_window_permutations_never_move_front_and_lengthen_matching_prefix() {
        let expected = [1, 2, 3, 4].map(app);
        for b in 2..=4 {
            for c in 2..=4 {
                if c == b {
                    continue;
                }
                let mut tasks = vec![app(1), app(b), app(c), app(9 - b - c)];
                if tasks == expected {
                    continue;
                }
                let old = tasks
                    .iter()
                    .zip(&expected)
                    .take_while(|(x, y)| x == y)
                    .count();
                let Order::Misplaced(mv) = order(&expected, &tasks) else {
                    panic!("missing move");
                };
                assert_ne!(mv.target, expected[0]);
                tasks.retain(|v| *v != mv.target);
                let anchor = tasks
                    .iter()
                    .position(|v| *v == mv.after)
                    .expect("original anchor");
                tasks.insert(anchor + 1, mv.target);
                assert!(
                    tasks
                        .iter()
                        .zip(&expected)
                        .take_while(|(x, y)| x == y)
                        .count()
                        > old
                );
            }
        }
    }
}
