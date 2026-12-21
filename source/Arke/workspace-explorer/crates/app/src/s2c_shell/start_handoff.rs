//! A physical Start request can outlive the foreground it started on.
//! Keep just the numeric window identity until the matching release. Never
//! inspect application input, send synthetic input, or link GUI input queues.
use super::{ffi, foreground, installation, start_keys, window_cycle::Window};
use std::cell::Cell;

const EXPIRY_MS: u32 = 320;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cause {
    Win,
    CtrlEscape,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Request {
    cause: Cause,
    origin: Window,
    released: u32,
}

thread_local! {
    static DOWN: Cell<Option<Window>> = const {Cell::new(None)};
    static RELEASE: Cell<Option<Request>> = const {Cell::new(None)};
}

pub(super) fn win_down(flags: u32) {
    RELEASE.set(None);
    let window = start_keys::physical(flags)
        .then(|| foreground::window(foreground::current()))
        .flatten();
    DOWN.set(window);
}

pub(super) fn win_up(gesture: start_keys::Gesture, flags: u32, time: u32) {
    let down = DOWN.take();
    RELEASE.set(
        if gesture == start_keys::Gesture::Tap && start_keys::physical(flags) {
            down.map(|origin| Request {
                cause: Cause::Win,
                origin,
                released: time,
            })
        } else {
            None
        },
    );
}

pub(super) fn take_win() -> Option<Request> {
    RELEASE.take().filter(|r| start_keys::pending(r.released))
}

pub(super) fn held_origin() -> Option<Window> {
    DOWN.get()
}

pub(super) fn paired_origin(time: u32) -> Option<Window> {
    RELEASE.get().filter(|r| r.released == time).map(|r| r.origin)
}

pub(super) fn clear() {
    DOWN.set(None);
    RELEASE.set(None);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Front {
    Original,
    Vacant,
    Taskbar,
    CloakedSearch,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rejection {
    Origin,
    Expired,
    NewInput,
    ChangedInput,
    Identity,
    Foreground,
    Unstable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    kind: Front,
    window: Option<Window>,
    broker: Option<Window>,
    stamp: u32,
}

impl Sample {
    fn capture(kind: Front, window: Option<Window>, stamp: u32, previous: Option<Self>) -> Self {
        let broker = previous.and_then(|old| old.broker).or_else(|| {
            if kind == Front::CloakedSearch {
                window
            } else {
                None
            }
        });
        Self {
            kind,
            window,
            broker,
            stamp,
        }
    }

    /// A transition can cross the empty USER32 foreground slot. Never
    /// reacquire the original window or a replacement broker on this path.
    fn follows(self, previous: Self) -> bool {
        if self.kind == Front::Other || previous.kind == Front::Other {
            return false;
        }
        if self.kind == Front::CloakedSearch
            && previous.broker.is_some()
            && self.window != previous.broker
        {
            return false;
        }
        if self.kind == previous.kind {
            return self.window == previous.window;
        }
        matches!(
            (previous.kind, self.kind),
            (
                Front::Original,
                Front::Vacant | Front::Taskbar | Front::CloakedSearch
            ) | (Front::Vacant, Front::Taskbar | Front::CloakedSearch)
                | (Front::CloakedSearch, Front::Taskbar | Front::Vacant)
                | (Front::Taskbar, Front::CloakedSearch | Front::Vacant)
        )
    }
}

impl Request {
    pub(super) fn ctrl_escape(origin: Window, released: u32) -> Self {
        Self {
            cause: Cause::CtrlEscape,
            origin,
            released,
        }
    }

    fn admits(self, front: Front, now: u32) -> bool {
        now.wrapping_sub(self.released) <= EXPIRY_MS && front != Front::Other
    }

    // The system may retain the preceding input timestamp for a reserved
    // Ctrl+Esc transition. Anything more recent than our own event cancels
    // a deferred request, including a mouse click in the original window.
    fn no_newer_input(self, stamp: u32) -> bool {
        i32::try_from(self.released.wrapping_sub(stamp)).is_ok()
    }

    fn verify_origin(self) -> bool {
        let origin = self.origin.hwnd as ffi::HWND;
        installation::native_desktop()
            && super::is_shell_owner()
            && !super::is_quitting()
            && start_keys::ordinary_origin(self.origin)
            // SAFETY: observe the same verified original HWND, no messages.
            && unsafe { ffi::IsWindowVisible(origin) } != 0
            && !ffi::is_window_cloaked(origin)
    }

    fn classify(self, current: Option<Window>) -> Front {
        let Some(window) = current else {
            return Front::Vacant;
        };
        if self.origin == window {
            Front::Original
        } else if owned_taskbar(window) {
            Front::Taskbar
        } else if start_keys::hidden_search(window) {
            Front::CloakedSearch
        } else {
            Front::Other
        }
    }

    /// On 29716 the input broker may transfer foreground to its cloaked
    /// SearchHost between a Start gesture and drawing the first frame. Make a
    /// normal request immediately, before catalog, theme or icon work. Never
    /// dispatch from the keyboard callback or send messages to SearchHost.
    pub(super) fn prepare_toggle(self, tray: ffi::HWND) -> Option<Intent> {
        let window = foreground::window(tray)?;
        if !owned_taskbar(window) {
            return None;
        }
        let closing = super::start_menu::is_open();
        let intent = self.begin(None)?;
        let prior = intent.observed();
        // A second gesture can close this menu but must not take focus for
        // the tray. Check it just as strictly as the initial request.
        if prior == tray || closing {
            return Some(intent);
        }
        // SAFETY: a live taskbar on this thread. USER32 decides whether the
        // activation belongs to the current desktop and may be accepted.
        let accepted = unsafe { ffi::SetForegroundWindow(tray) } != 0;
        log::info!(
            "s2c-start: physical {:?} tray prior={:#x} front={:?} accepted={accepted} current={:#x}",
            self.cause,
            prior as usize,
            intent.sample.kind,
            foreground::current() as usize
        );
        Some(intent)
    }

    fn accept(self, sample: Sample, previous: Option<Sample>, now: u32) -> Result<(), Rejection> {
        if sample.kind == Front::Other {
            return Err(Rejection::Foreground);
        }
        if !self.admits(sample.kind, now) {
            return Err(Rejection::Expired);
        }
        if !self.no_newer_input(sample.stamp) {
            return Err(Rejection::NewInput);
        }
        if let Some(old) = previous {
            if sample.stamp != old.stamp {
                return Err(Rejection::ChangedInput);
            }
            if !sample.follows(old) {
                return Err(Rejection::Foreground);
            }
        }
        Ok(())
    }

    fn begin(self, previous: Option<Sample>) -> Option<Intent> {
        match self.observe(previous) {
            Ok(sample) => Some(Intent {
                request: self,
                sample,
            }),
            Err(reason) => {
                // SAFETY: age is relative to this shortcut. Never log keys, text
                // or the name of an application the user has switched to.
                let age = (unsafe { ffi::GetTickCount64() } as u32).wrapping_sub(self.released);
                log::info!(
                    "s2c-start: physical {:?} rejected={reason:?} age_ms={age} previous={:?}",
                    self.cause,
                    previous.map(|p| p.kind)
                );
                None
            }
        }
    }

    /// Resolve the originating token and DWM state before the short
    /// foreground sample. A null return is a transition, not an identity
    /// failure. At most two transitions can be examined in this dispatch.
    /// There is no delay, expiry extension, posted retry or forced focus.
    fn observe(self, mut previous: Option<Sample>) -> Result<Sample, Rejection> {
        if !self.verify_origin() {
            return Err(Rejection::Origin);
        }
        let mut front = foreground::current();
        for _ in 0..3 {
            let stamp = foreground::input_stamp().ok_or(Rejection::Identity)?;
            let window = if front.is_null() {
                None
            } else {
                Some(foreground::window(front).ok_or(Rejection::Identity)?)
            };
            let sample = Sample::capture(self.classify(window), window, stamp, previous);
            // SAFETY: read the monotonic session clock for the original deadline.
            let tick = unsafe { ffi::GetTickCount64() } as u32;
            if let Err(reason) = self.accept(sample, previous, tick) {
                if reason == Rejection::Foreground {
                    // Diagnostic predicates only. Never identify an app, log
                    // user input, or treat an unverified window as a broker.
                    let cloaked = !front.is_null() && ffi::is_window_cloaked(front);
                    let core = !front.is_null()
                        && foreground::class(front, "Windows.UI.Core.CoreWindow");
                    log::info!(
                        "s2c-start: physical {:?} denied_front={:?} prior={:?} cloaked={cloaked} core={core}",
                        self.cause, sample.kind, previous.map(|p| p.kind)
                    );
                }
                return Err(reason);
            }
            if foreground::input_stamp() != Some(stamp) {
                return Err(Rejection::ChangedInput);
            }
            let next = foreground::current();
            if unchanged_front(window, next) {
                return Ok(sample);
            }
            if front == next {
                return Err(Rejection::Identity);
            }
            previous = Some(sample);
            front = next;
        }
        Err(Rejection::Unstable)
    }
}

fn owned_taskbar(window: Window) -> bool {
    let hwnd = window.hwnd as ffi::HWND;
    window.pid == std::process::id()
        // SAFETY: no arguments. Both tests concern our own taskbar window.
        && window.tid == unsafe { ffi::GetCurrentThreadId() }
        && super::taskbar::owns_primary_tray(hwnd)
        && foreground::class(hwnd, "Shell_TrayWnd")
        && foreground::window(hwnd) == Some(window)
        // SAFETY: a live HWND owned by the calling UI thread.
        && unsafe { ffi::IsWindowVisible(hwnd) } != 0
        && !ffi::is_window_cloaked(hwnd)
}

fn unchanged_front(observed: Option<Window>, front: ffi::HWND) -> bool {
    match observed {
        None => front.is_null(),
        Some(window) => foreground::window(front) == Some(window),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Intent {
    request: Request,
    sample: Sample,
}

impl Intent {
    pub(super) fn origin(self) -> ffi::HWND {
        self.request.origin.hwnd as ffi::HWND
    }

    pub(super) fn observed(self) -> ffi::HWND {
        self.sample
            .window
            .map_or(std::ptr::null_mut(), |w| w.hwnd as ffi::HWND)
    }

    pub(super) fn refresh(self) -> Option<Self> {
        self.request.begin(Some(self.sample))
    }

    fn local_menu(target: Window) -> bool {
        // SAFETY: only inspect this thread's numeric identifier.
        let thread = unsafe { ffi::GetCurrentThreadId() };
        let hwnd = target.hwnd as ffi::HWND;
        target.pid == std::process::id() && target.tid == thread
            && foreground::window(hwnd) == Some(target)
            && foreground::class(hwnd, "S2CClassicStartMenu")
    }

    fn our_menu(target: Window) -> bool {
        let hwnd = target.hwnd as ffi::HWND;
        Self::local_menu(target)
            // SAFETY: transient visibility query. A closed menu cannot qualify.
            && unsafe { ffi::IsWindowVisible(hwnd) } != 0
            && !ffi::is_window_cloaked(hwnd)
    }

    /// One attempt on the local UI thread while the originating request is
    /// fresh. An external foreground change or later input cancels the attempt.
    pub(super) fn activate(self, hwnd: ffi::HWND) -> bool {
        let Some(target) = foreground::window(hwnd) else {
            return false;
        };
        if !Self::local_menu(target) {
            return false;
        }
        let Some(ready) = self.refresh() else {
            return false;
        };
        // SAFETY: positioned, still hidden, current-thread Start window only.
        // The OS handles the normal show/activation and can refuse foreground.
        unsafe { ffi::ShowWindow(hwnd, ffi::SW_SHOWNORMAL); }
        if !Self::our_menu(target) {
            return false;
        }
        if foreground::current() == hwnd {
            log::info!("s2c-start: physical {:?} route=normal-show", self.request.cause);
            return true;
        }
        // Showing can synchronously dispatch messages. A different visible
        // foreground or intervening input cancels the original request.
        let Some(intent) = ready.refresh() else {
            return false;
        };
        // SAFETY: the target is the current thread's own menu, still visible.
        let requested = unsafe { ffi::SetForegroundWindow(hwnd) } != 0;
        log::info!(
            "s2c-start: physical {:?} route=foreground prior={:#x} observed={:#x} requested={requested} foreground={:#x} focus={:#x}",
            self.request.cause,
            self.request.origin.hwnd,
            intent.observed() as usize,
            foreground::current() as usize,
            super::keyboard::focused(0) as usize
        );
        foreground::current() == hwnd || (Self::our_menu(target) && intent.refresh().is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Window {
        Window {
            hwnd: 0x202ea,
            pid: 5836,
            tid: 8060,
        }
    }

    fn sample(kind: Front, stamp: u32) -> Sample {
        let hwnd = match kind {
            Front::Original => 0x20250,
            Front::Vacant => 0,
            Front::Taskbar => 0x1015a,
            Front::CloakedSearch => 0x4016c,
            Front::Other => 0x30072,
        };
        let window = (hwnd != 0).then_some(Window {
            hwnd,
            pid: 4312,
            tid: 6324,
        });
        Sample::capture(kind, window, stamp, None)
    }

    #[test]
    fn vacant_broker_transition_keeps_the_same_shortcut_and_deadline() {
        for cause in [Cause::Win, Cause::CtrlEscape] {
            let request = Request {
                cause,
                origin: origin(),
                released: 9,
            };
            let original = sample(Front::Original, 9);
            let gap = sample(Front::Vacant, 9);
            let hidden = sample(Front::CloakedSearch, 9);
            let tray = sample(Front::Taskbar, 9);
            assert_eq!(request.accept(gap, Some(original), 11), Ok(()));
            assert_eq!(request.accept(hidden, Some(gap), 12), Ok(()));
            assert_eq!(request.accept(tray, Some(hidden), 329), Ok(()));
            assert_eq!(
                request.accept(tray, Some(hidden), 330),
                Err(Rejection::Expired)
            );
        }
    }

    #[test]
    fn a_visible_foreign_foreground_or_reacquired_terminal_ends_the_handoff() {
        let request = Request::ctrl_escape(origin(), 50);
        let original = sample(Front::Original, 50);
        let other = sample(Front::Other, 50);
        for kind in [Front::Vacant, Front::Taskbar, Front::CloakedSearch] {
            let previous = sample(kind, 50);
            for next in [original, other] {
                assert_eq!(
                    request.accept(next, Some(previous), 65),
                    Err(Rejection::Foreground)
                );
            }
            assert_eq!(
                request.accept(previous, Some(other), 77),
                Err(Rejection::Foreground)
            );
        }
    }

    #[test]
    fn a_changed_input_stamp_cannot_be_replaced_by_a_newer_sample() {
        let request = Request::ctrl_escape(origin(), 300);
        let gap = sample(Front::Vacant, 300);
        for stamp in [299, 201, 0, u32::MAX] {
            let prior = sample(Front::CloakedSearch, stamp);
            assert_eq!(
                request.accept(prior, Some(gap), 315),
                Err(Rejection::ChangedInput)
            );
        }
        for stamp in [301, 302, 400] {
            let later = sample(Front::CloakedSearch, stamp);
            assert_eq!(
                request.accept(later, Some(gap), 401),
                Err(Rejection::NewInput)
            );
        }
    }

    #[test]
    fn reusing_a_class_or_handle_cannot_replace_a_foreground_identity() {
        for kind in [Front::Original, Front::CloakedSearch, Front::Taskbar] {
            let old = sample(kind, 8);
            let mut replaced = old;
            if let Some(ref mut target) = replaced.window {
                target.pid += 1;
            }
            assert!(old.follows(old));
            assert!(!replaced.follows(old));
        }
        let first = sample(Front::CloakedSearch, 9);
        let gap = Sample::capture(Front::Vacant, None, 9, Some(first));
        let other = Sample::capture(Front::CloakedSearch, Some(origin()), 9, Some(gap));
        assert!(gap.follows(first));
        assert!(first.follows(gap));
        assert!(!other.follows(gap));
    }

    #[test]
    fn unrelated_foreground_and_expired_shortcuts_never_qualify() {
        for cause in [Cause::Win, Cause::CtrlEscape] {
            let request = Request {
                cause,
                origin: origin(),
                released: u32::MAX - 10,
            };
            assert!(!request.admits(Front::Other, 100));
            assert!(!request.admits(Front::Original, 400));
            assert!(request.admits(Front::Original, 3));
            for transition in [Front::Vacant, Front::Taskbar, Front::CloakedSearch] {
                assert!(request.admits(transition, 20));
                assert!(!request.admits(transition, 400));
            }
        }
    }

    #[test]
    fn input_after_consumed_escape_or_while_win_tap_is_pending_cancels_the_request() {
        for released in [0, 1, 442, u32::MAX] {
            let request = Request::ctrl_escape(origin(), released);
            assert!(request.no_newer_input(released));
            assert!(request.no_newer_input(released.wrapping_sub(25)));
            assert!(!request.no_newer_input(released.wrapping_add(1)));
            assert!(!request.no_newer_input(released.wrapping_add(60)));
        }
    }

    #[test]
    fn a_closed_or_unresolved_non_null_window_is_never_a_vacancy() {
        assert!(unchanged_front(None, std::ptr::null_mut()));
        assert!(!unchanged_front(None, std::ptr::dangling_mut()));
        assert!(!unchanged_front(Some(origin()), std::ptr::null_mut()));
    }

    #[test]
    fn only_a_physical_bare_win_release_can_leave_a_request() {
        for (gesture, flags) in [
            (start_keys::Gesture::Chord, 0),
            (start_keys::Gesture::Tap, 0x10),
            (start_keys::Gesture::Tap, 2),
        ] {
            DOWN.set(Some(origin()));
            win_up(gesture, flags, 73);
            assert!(RELEASE.get().is_none());
            assert!(DOWN.get().is_none());
        }
        DOWN.set(Some(origin()));
        win_up(start_keys::Gesture::Tap, 0x80, 73);
        assert_eq!(RELEASE.get().unwrap().origin, origin());
        clear();
        assert!(RELEASE.get().is_none());
    }
}
