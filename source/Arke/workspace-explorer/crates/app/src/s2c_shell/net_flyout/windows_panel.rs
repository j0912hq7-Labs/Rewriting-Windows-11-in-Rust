//! Windows' own network panel, the Wi-Fi page of its quick settings: what the taskbar's network
//! button opens where Windows' shell is in the image (29716). Arke's list is the second choice.
//!
//! Read from the 29716 binaries: `ms-availablenetworks:` is answered inside twinui.dll, which
//! starts `ms-controlcenter:wifi` and returns without waiting for it. A launch that Windows
//! accepted therefore does not show yet that there is a panel. ControlCenter.dll, in
//! ShellHost.exe, owns the one window of the class `ControlCenterWindow`. It is visible exactly
//! while the panel is open, and hides on `WM_CLOSE` (what Win+A does the second time) and when
//! another program is activated. The taskbar refuses the activation on a click, so the panel is
//! still open when its button is pressed again.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

use super::super::ffi::{
    self, AllowSetForegroundWindow, FindWindowExW, HWND, IsWindowVisible, PostMessageW,
    SetForegroundWindow, WM_CLOSE, wide,
};
use super::super::{foreground, taskbar_pins};
use super::{WM_S2C_NET_FALLBACK, spawn_named};

const URI: &str = "ms-availablenetworks:";
const WINDOW_CLASS: &str = "ControlCenterWindow";
/// The time the panel may take, a cold start of ShellHost.exe included.
const PATIENCE: Duration = Duration::from_secs(5);
/// The click may still be closing Start or a flyout: which window it left in front is known then.
const SETTLED: Duration = Duration::from_millis(250);

/// Since when a launch is under way.
static OPENING: Mutex<Option<Instant>> = Mutex::new(None);
/// How many launches in a row Windows accepted without showing anything.
static MISSED: AtomicU8 = AtomicU8::new(0);

/// Whether Arke's list answers a click at once: two launches brought nothing. One may be a slow
/// first start.
pub(super) fn given_up() -> bool {
    MISSED.load(Ordering::Acquire) >= 2
}

fn visible() -> Option<HWND> {
    let class = wide(WINDOW_CLASS);
    let mut window: HWND = null_mut();
    for _ in 0..16 {
        // SAFETY: walks the top-level windows of one class; a stale handle only ends the walk.
        window = unsafe { FindWindowExW(null_mut(), window, class.as_ptr(), null()) };
        if window.is_null() {
            return None;
        }
        // SAFETY: a query on any handle.
        if unsafe { IsWindowVisible(window) } != 0 {
            return Some(window);
        }
    }
    None
}

/// Opens the panel, or closes it when it is open. When there is none, the flyout window gets
/// [`WM_S2C_NET_FALLBACK`]. On the shell thread; returns at once.
pub(super) fn toggle(flyout: HWND) {
    if let Some(panel) = visible() {
        // SAFETY: a message without pointers, posted to another program's window.
        if unsafe { PostMessageW(panel, WM_CLOSE, 0, 0) } == 0 {
            let error = std::io::Error::last_os_error();
            log::warn!("net_flyout: Windows' network panel does not close: {error}");
        }
        return;
    }
    {
        let mut opening = OPENING.lock();
        if let Some(since) = *opening {
            // The second half of a double click asks for nothing more. A launch that hangs must
            // not leave the button dead.
            if since.elapsed() >= PATIENCE {
                fall_back(flyout);
            }
            return;
        }
        *opening = Some(Instant::now());
    }
    let target = flyout as usize;
    let started = spawn_named("s2c-net-panel", move || {
        let settled = open();
        *OPENING.lock() = None;
        if !settled {
            fall_back(target as HWND);
        }
    });
    if !started {
        *OPENING.lock() = None;
        fall_back(flyout);
    }
}

fn fall_back(flyout: HWND) {
    // SAFETY: a message without pointers to this program's own window.
    if flyout.is_null() || unsafe { PostMessageW(flyout, WM_S2C_NET_FALLBACK, 0, 0) } == 0 {
        log::error!("net_flyout: no flyout window for Arke's network list");
    }
}

/// What the wait for the panel comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Wait,
    /// Open, but another window has the keyboard: it would not close by itself.
    Raise,
    Shown,
    /// Something else came to the front: the user went on, or Windows showed another window.
    Overtaken,
    Missing,
}

const fn next(visible: bool, in_front: bool, same_front: bool, waited: Duration) -> Next {
    match (visible, in_front, same_front) {
        (true, true, _) => Next::Shown,
        (true, false, _) => Next::Raise,
        (false, _, false) => Next::Overtaken,
        _ if waited.as_millis() >= PATIENCE.as_millis() => Next::Missing,
        _ => Next::Wait,
    }
}

/// The launch came from this thread's apartment, which has to hear its messages meanwhile.
fn pump_messages() {
    let mut message = MSG::default();
    // SAFETY: this thread's own queue; the message is dispatched before the next one is read.
    unsafe {
        while PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&raw const message);
            DispatchMessageW(&raw const message);
        }
    }
}

/// Launches the panel and watches for it. `false`: Arke's list has to do.
fn open() -> bool {
    let _com = taskbar_pins::ComGuard::init();
    let clicked = Instant::now();
    // The panel's process comes to the front by itself, which Windows allows only with this
    // program's leave: it had the click. ASFW_ANY, as the process may not run yet.
    // SAFETY: no pointers.
    let _ = unsafe { AllowSetForegroundWindow(u32::MAX) };
    if let Err(error) = ffi::shell_launch_quiet(URI, "") {
        log::warn!("net_flyout: {URI} does not open: {error}");
        // A refusal that took this long answers a click the user has forgotten.
        return clicked.elapsed() >= PATIENCE;
    }
    let launched = Instant::now();
    let mut before = None;
    let mut raised = 0;
    loop {
        pump_messages();
        let waited = launched.elapsed();
        let panel = visible();
        let front = foreground::window(foreground::current());
        if before.is_none() && waited >= SETTLED {
            before = front;
        }
        let in_front = front.is_some_and(|front| {
            panel
                .and_then(foreground::window)
                .is_some_and(|panel| panel.pid == front.pid)
        });
        let same_front = before.is_none() || front.is_none() || front == before;
        match next(panel.is_some(), in_front, same_front, waited) {
            Next::Wait => {}
            Next::Raise if raised < 4 => {
                raised += 1;
                if let Some(panel) = panel {
                    // SAFETY: Windows decides whether the window may come to the front.
                    let _ = unsafe { SetForegroundWindow(panel) };
                }
            }
            state @ (Next::Shown | Next::Raise) => {
                MISSED.store(0, Ordering::Release);
                log::info!(
                    "net_flyout: Windows' network panel opened in_front={} elapsed_ms={}",
                    state == Next::Shown,
                    clicked.elapsed().as_millis()
                );
                return true;
            }
            Next::Overtaken => {
                log::info!("net_flyout: another window came before Windows' network panel");
                return true;
            }
            Next::Missing => {
                MISSED.fetch_add(1, Ordering::AcqRel);
                log::warn!("net_flyout: Windows took {URI} but shows no panel");
                return false;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_panel_that_never_came_brings_arkes_list() {
        let early = Duration::from_millis(300);
        // Open and in front: done, whatever was in front before.
        assert_eq!(next(true, true, false, early), Next::Shown);
        assert_eq!(next(true, true, true, PATIENCE), Next::Shown);
        // Open behind another window: it needs the front, or it would never close by itself.
        assert_eq!(next(true, false, true, early), Next::Raise);
        assert_eq!(next(true, false, false, PATIENCE), Next::Raise);
        // Not there yet, a slow start included.
        assert_eq!(next(false, false, true, early), Next::Wait);
        assert_eq!(
            next(
                false,
                false,
                true,
                PATIENCE.checked_sub(Duration::from_millis(1)).unwrap()
            ),
            Next::Wait
        );
        // The user went on with another window: nothing may pop up in front of it.
        assert_eq!(next(false, false, false, early), Next::Overtaken);
        assert_eq!(next(false, false, false, PATIENCE), Next::Overtaken);
        assert_eq!(next(false, false, true, PATIENCE), Next::Missing);
    }
}
