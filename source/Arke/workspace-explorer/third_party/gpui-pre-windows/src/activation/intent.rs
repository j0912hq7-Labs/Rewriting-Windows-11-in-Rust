//! S2C change: cancel an outstanding activation on a new input or a changed
//! foreground window. Only the current process can own the destination.
use std::time::Duration;

pub(crate) const MAX_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowId {
    pub(crate) hwnd: isize,
    pub(crate) pid: u32,
    pub(crate) tid: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) target: WindowId,
    pub(crate) foreground: Option<WindowId>,
    pub(crate) input: u32,
}

impl Snapshot {
    pub(crate) fn current(self, now: Self, pid: u32, waited: Duration) -> bool {
        // GetLastInputInfo is session-local and its timestamp need not be monotonic.
        // Treat any change (including backwards movement) as a cancellation.
        waited < MAX_DELAY
            && pid != 0
            && self.target.pid == pid
            && self.target.hwnd != 0
            && self.target.tid != 0
            && now.target == self.target
            && now.input == self.input
            && (now.foreground == self.foreground || now.foreground == Some(self.target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: WindowId = WindowId {
        hwnd: 91,
        pid: 5,
        tid: 12,
    };
    const OTHER: WindowId = WindowId {
        hwnd: 82,
        pid: 7,
        tid: 13,
    };
    const ASK: Snapshot = Snapshot {
        target: OURS,
        foreground: Some(OTHER),
        input: 300,
    };

    #[test]
    fn unchanged_or_already_activated_is_permitted() {
        for front in [Some(OTHER), Some(OURS)] {
            let now = Snapshot {
                foreground: front,
                ..ASK
            };
            assert!(ASK.current(now, OURS.pid, Duration::from_millis(1)));
        }
        let idle = Snapshot {
            foreground: None,
            ..ASK
        };
        assert!(idle.current(idle, OURS.pid, Duration::ZERO));
    }

    #[test]
    fn other_window_even_in_same_host_cancels_request() {
        for foreground in [
            None,
            Some(WindowId { hwnd: 123, ..OTHER }),
            Some(WindowId { pid: 21, ..OTHER }),
            Some(WindowId { tid: 52, ..OTHER }),
            Some(WindowId { hwnd: 77, ..OURS }),
        ] {
            assert!(!ASK.current(Snapshot { foreground, ..ASK }, OURS.pid, Duration::ZERO));
        }
    }

    #[test]
    fn reused_or_unowned_handle_never_activated() {
        for target in [
            WindowId { hwnd: 77, ..OURS },
            WindowId { pid: 21, ..OURS },
            WindowId { tid: 52, ..OURS },
            OTHER,
        ] {
            assert!(!ASK.current(Snapshot { target, ..ASK }, OURS.pid, Duration::ZERO));
        }
        for target in [
            WindowId { hwnd: 0, ..OURS },
            WindowId { tid: 0, ..OURS },
            OTHER,
        ] {
            let bad = Snapshot { target, ..ASK };
            assert!(!bad.current(bad, OURS.pid, Duration::ZERO));
        }
        assert!(!ASK.current(ASK, OTHER.pid, Duration::ZERO));
    }

    #[test]
    fn a_changed_input_tick_or_expiry_cancels_the_request() {
        for input in [0, 299, 301, u32::MAX] {
            assert!(!ASK.current(Snapshot { input, ..ASK }, OURS.pid, Duration::ZERO));
        }
        assert!(!ASK.current(ASK, OURS.pid, MAX_DELAY));
        assert!(!ASK.current(ASK, OURS.pid, Duration::from_secs(2)));
    }
}
