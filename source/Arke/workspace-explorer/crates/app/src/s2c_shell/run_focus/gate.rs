//! Coordinate the native Run dialog and its command hand-off. A shell extension
//! may spend seconds in DefSubclassProc after the dialog has already vanished.
//! Allow ONE replacement during that interval. Never wait for the extension on
//! the tray thread and never let a retiring worker reset its replacement.
use super::{HWND, ffi};
use parking_lot::{Mutex, MutexGuard};
use std::cell::Cell;
use std::time::{Duration, Instant};

pub(in super::super) const REFOCUS: u32 = ffi::WM_APP + 0x2b7;
const FRESH: Duration = Duration::from_millis(320);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Focus {
    origin: usize,
    since: Instant,
}
impl Focus {
    fn allows(self, now: Instant, front: usize, target: usize) -> bool {
        (front == target || front == self.origin)
            && now
                .checked_duration_since(self.since)
                .is_some_and(|age| age <= FRESH)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Opening,
    Published,
    Submitting,
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    ticket: usize,
    tid: u32,
    hwnd: usize,
    phase: Phase,
    pending: Option<Focus>,
}
impl Owner {
    fn new(ticket: usize) -> Self {
        Self {
            ticket,
            tid: 0,
            hwnd: 0,
            phase: Phase::Opening,
            pending: None,
        }
    }
    fn route(self, live: bool, visible: bool, enabled: bool) -> Route {
        match self.phase {
            Phase::Opening => Route::Coalesce,
            Phase::Closed => Route::Retiring,
            Phase::Submitting if !live || !visible => Route::Retiring,
            Phase::Submitting => Route::Coalesce,
            Phase::Published if !live => Route::Retiring,
            Phase::Published if !visible || !enabled => Route::Coalesce,
            Phase::Published => Route::Focus(self.ticket),
        }
    }
    fn inspect(self) -> Route {
        let hwnd = self.hwnd as HWND;
        if hwnd.is_null() || self.tid == 0 || self.phase == Phase::Closed {
            return self.route(false, false, false);
        }
        let mut pid = 0;
        // SAFETY: USER32 handle/visibility queries only. Neither ask a remote
        // thread for control text nor synchronously activate another queue.
        unsafe {
            let live = ffi::GetWindowThreadProcessId(hwnd, &raw mut pid) == self.tid
                && pid == std::process::id();
            let visible = live && ffi::IsWindowVisible(hwnd) != 0;
            let enabled = visible
                && (ffi::GetWindowLongPtrW(hwnd, ffi::GWL_STYLE) as u32 & ffi::WS_DISABLED) == 0;
            self.route(live, visible, enabled)
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Focus(usize),
    Coalesce,
    Retiring,
}

#[derive(Debug, Default)]
struct Slots {
    next: usize,
    users: [Option<Owner>; 2],
}
impl Slots {
    fn reserve(&mut self) -> Option<usize> {
        let place = self.users.iter().position(Option::is_none)?;
        loop {
            self.next = self.next.wrapping_add(1);
            if self.next != 0 && !self.users.iter().flatten().any(|u| u.ticket == self.next) {
                break;
            }
        }
        self.users[place] = Some(Owner::new(self.next));
        Some(self.next)
    }
    fn find(&mut self, ticket: usize) -> Option<&mut Owner> {
        self.users.iter_mut().flatten().find(|u| u.ticket == ticket)
    }
    fn remove(&mut self, ticket: usize) {
        for item in &mut self.users {
            if item.is_some_and(|u| u.ticket == ticket) {
                *item = None;
            }
        }
    }
}
static SLOTS: Mutex<Slots> = Mutex::new(Slots {
    next: 0,
    users: [None; 2],
});
thread_local! {static CURRENT: Cell<usize>=const {Cell::new(0)};}
fn lock() -> MutexGuard<'static, Slots> {
    SLOTS.lock()
}

pub(in super::super) struct Lease(usize);
impl Lease {
    pub(in super::super) fn enter(&self) {
        CURRENT.set(self.0);
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        lock().remove(self.0);
        if CURRENT.get() == self.0 {
            CURRENT.set(0);
        }
    }
}

/// Called for an explicit request only. Outside the lock inspect the worker
/// snapshot, then commit only if the same generation is still current.
pub(in super::super) fn request() -> Option<Lease> {
    for _ in 0..4 {
        let users = lock().users;
        let mut action = Route::Retiring;
        for owner in users.into_iter().flatten() {
            match owner.inspect() {
                Route::Focus(ticket) => {
                    action = Route::Focus(ticket);
                    break;
                }
                Route::Coalesce => action = Route::Coalesce,
                Route::Retiring => {}
            }
        }
        let origin = super::foreground() as usize;
        let mut slots = lock();
        if slots.users != users {
            continue;
        }
        match action {
            Route::Focus(ticket) => {
                let owner = slots.find(ticket)?;
                let dialog = owner.hwnd;
                owner.pending = Some(Focus {
                    origin,
                    since: Instant::now(),
                });
                drop(slots);
                // SAFETY: the numeric ticket only identifies a local worker.
                // The owning STA checks its outstanding request before acting.
                let ok = unsafe { ffi::PostMessageW(dialog as HWND, REFOCUS, ticket, 0) } != 0;
                log::info!("s2c-run: request=refocus dialog={dialog:#x} posted={ok}");
                if !ok {
                    continue;
                }
            }
            Route::Coalesce => {
                drop(slots);
                log::info!("s2c-run: request=coalesced opening or modal");
            }
            Route::Retiring => {
                let replacement = users.iter().any(Option::is_some);
                let lease = slots.reserve().map(Lease);
                drop(slots);
                if lease.is_some() {
                    log::info!("s2c-run: request=open prior_retiring={replacement}");
                } else {
                    log::warn!("s2c-run: two command hand-offs still outstanding");
                }
                return lease;
            }
        }
        return None;
    }
    log::warn!("s2c-run: repeated changes during dialog hand-off");
    None
}

pub(super) fn publish(dialog: HWND, tid: u32) {
    if let Some(owner) = lock().find(CURRENT.get()) {
        owner.hwnd = dialog as usize;
        owner.tid = tid;
        owner.phase = Phase::Published;
        owner.pending = None;
    }
}
pub(super) fn seen() -> bool {
    lock()
        .find(CURRENT.get())
        .is_some_and(|owner| owner.hwnd != 0)
}
pub(in super::super) fn close(dialog: HWND) {
    if let Some(owner) = lock().find(CURRENT.get())
        && owner.hwnd == dialog as usize
    {
        owner.phase = Phase::Closed;
        owner.pending = None;
    }
}

pub(in super::super) struct Submission {
    hwnd: usize,
    start: Instant,
}
pub(in super::super) fn submit(dialog: HWND) -> Submission {
    let hwnd = dialog as usize;
    if let Some(owner) = lock().find(CURRENT.get())
        && owner.hwnd == hwnd
    {
        owner.phase = Phase::Submitting;
        owner.pending = None;
    }
    Submission {
        hwnd,
        start: Instant::now(),
    }
}
impl Drop for Submission {
    fn drop(&mut self) {
        let elapsed = self.start.elapsed();
        if let Some(owner) = lock().find(CURRENT.get())
            && owner.hwnd == self.hwnd
            && owner.phase == Phase::Submitting
        {
            owner.phase = Phase::Published;
        }
        if elapsed >= Duration::from_millis(500) {
            log::info!(
                "s2c-run: native command hand-off elapsed_ms={}",
                elapsed.as_millis()
            );
        }
    }
}

pub(in super::super) fn refocus(dialog: HWND, ticket: usize) {
    if ticket == 0 || CURRENT.get() != ticket {
        return;
    }
    let (tid, pending) = {
        let mut slots = lock();
        let Some(owner) = slots.find(ticket) else {
            return;
        };
        if owner.hwnd != dialog as usize || owner.phase != Phase::Published {
            return;
        }
        let saved = (owner.tid, owner.pending.take());
        drop(slots);
        saved
    };
    if !pending.is_some_and(|p| {
        p.allows(
            Instant::now(),
            super::foreground() as usize,
            dialog as usize,
        )
    }) {
        return;
    }
    // SAFETY: this runs only in the target's own window procedure. Reject a
    // hidden or disabled dialog even if the request was posted while visible.
    if unsafe {
        ffi::GetCurrentThreadId() != tid
            || ffi::IsWindowVisible(dialog) == 0
            || ffi::GetWindowLongPtrW(dialog, ffi::GWL_STYLE) as u32 & ffi::WS_DISABLED != 0
    } {
        return;
    }
    let ok = super::activate(dialog, tid, super::edit(dialog));
    log::info!("s2c-run: refocus input_verified={ok}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn submitting_only_allows_replacement_after_disappearance() {
        let mut window = Owner::new(3);
        assert_eq!(window.route(false, false, false), Route::Coalesce);
        window.phase = Phase::Published;
        assert_eq!(window.route(true, true, true), Route::Focus(3));
        assert_eq!(window.route(true, true, false), Route::Coalesce);
        assert_eq!(window.route(true, false, false), Route::Coalesce);
        window.phase = Phase::Submitting;
        assert_eq!(window.route(true, true, true), Route::Coalesce);
        assert_eq!(window.route(true, false, false), Route::Retiring);
        window.phase = Phase::Closed;
        assert_eq!(window.route(true, true, true), Route::Retiring);
    }
    #[test]
    fn retiring_worker_cannot_clear_a_new_dialog_or_leak_a_third_worker() {
        let mut slots = Slots::default();
        let old = slots.reserve().unwrap();
        let active = slots.reserve().unwrap();
        assert_ne!(old, active);
        assert!(slots.reserve().is_none());
        slots.remove(old);
        let next = slots.reserve().unwrap();
        slots.remove(old);
        assert!(slots.reserve().is_none());
        assert!(slots.find(active).is_some());
        assert!(slots.find(next).is_some());
    }
    #[test]
    fn no_stale_request_can_restore_focus() {
        let since = Instant::now();
        let q = Focus { origin: 14, since };
        assert!(q.allows(since, 14, 15));
        assert!(q.allows(since, 15, 15));
        assert!(!q.allows(since, 16, 15));
        assert!(!q.allows(since + Duration::from_secs(2), 14, 15));
    }
    #[test]
    fn ticket_wrap_skips_zero_and_a_live_worker() {
        let mut slots = Slots::default();
        assert_eq!(slots.reserve(), Some(1));
        slots.next = usize::MAX;
        assert_eq!(slots.reserve(), Some(2));
    }
}
