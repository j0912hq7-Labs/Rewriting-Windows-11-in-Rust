//! S2C change: rely on normal USER32 foreground eligibility. Do not create
//! keyboard events, join another thread's input queue, or keep retrying.
mod intent;

use intent::{Snapshot, WindowId};
use std::time::Instant;
use windows::Win32::{
    Foundation::HWND,
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
            SetForegroundWindow, ShowWindowAsync,
        },
    },
};

fn identity(hwnd: HWND) -> Option<WindowId> {
    let mut pid = 0;
    // SAFETY: the out pointer is valid and a closed handle yields a zero thread.
    let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    (tid != 0 && pid != 0).then_some(WindowId {
        hwnd: hwnd.0 as isize,
        pid,
        tid,
    })
}

fn observe(hwnd: HWND) -> Option<Snapshot> {
    let mut last = LASTINPUTINFO {
        cbSize: u32::try_from(size_of::<LASTINPUTINFO>()).ok()?,
        dwTime: 0,
    };
    // SAFETY: the local buffer has the size requested. No input content is read.
    if !unsafe { GetLastInputInfo(&raw mut last) }.as_bool() {
        return None;
    }
    // SAFETY: no arguments. A null foreground is a valid transient state.
    let front = unsafe { GetForegroundWindow() };
    let foreground = if front.0.is_null() {
        None
    } else {
        Some(identity(front)?)
    };
    Some(Snapshot {
        target: identity(hwnd)?,
        foreground,
        input: last.dwTime,
    })
}

/// One request, captured on the owning window thread before an asynchronous
/// dispatch. The request is consumed even when Windows refuses it.
pub struct OwnedActivation {
    desired: Snapshot,
    started: Instant,
}

impl OwnedActivation {
    /// Only the owner may apply an initial non-activating placement after
    /// the corresponding request has expired or been superseded.
    pub(crate) fn owns_local_window(hwnd: HWND) -> bool {
        // SAFETY: returns the calling thread's ID.
        let tid = unsafe { GetCurrentThreadId() };
        identity(hwnd).is_some_and(|id| id.pid == std::process::id() && id.tid == tid)
    }

    /// Never use a thread identifier supplied by a shell or IPC caller.
    pub fn capture(hwnd: HWND) -> Option<Self> {
        let started = Instant::now();
        let desired = observe(hwnd)?;
        // SAFETY: returns the calling thread's ID.
        let tid = unsafe { GetCurrentThreadId() };
        (desired.target.pid == std::process::id() && desired.target.tid == tid)
            .then_some(Self { desired, started })
    }

    fn hwnd(&self) -> HWND {
        HWND(self.desired.target.hwnd as *mut _)
    }

    fn valid(&self) -> Option<Snapshot> {
        let now = observe(self.hwnd())?;
        self.desired
            .current(now, std::process::id(), self.started.elapsed())
            .then_some(now)
    }

    pub(crate) fn still_current(&self) -> bool {
        Self::owns_local_window(self.hwnd()) && self.valid().is_some()
    }

    /// One restore *or* one foreground request. A successful asynchronous
    /// restore is not proof of focus, so report only an observed foreground.
    pub fn request(self) -> bool {
        let hwnd = self.hwnd();
        let Some(now) = self.valid() else {
            return false;
        };
        // SAFETY: checked the HWND/PID/TID and input timestamp immediately above.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            // SAFETY: ask this application's own window to restore. No retries.
            let _ = unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
        } else if now.foreground != Some(now.target)
            // SAFETY: the validated local HWND is queried without transferring ownership.
            && unsafe { IsWindowVisible(hwnd) }.as_bool()
        {
            // SAFETY: USER32 checks whether we may activate this verified local window.
            let _ = unsafe { SetForegroundWindow(hwnd) };
        }
        self.valid()
            .is_some_and(|seen| seen.foreground == Some(seen.target))
    }
}
