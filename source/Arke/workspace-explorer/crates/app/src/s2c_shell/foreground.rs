//! Keep the user-selected window tied to its actual HWND. On Windows 11,
//! ApplicationFrameHost can own multiple unrelated application frames. When
//! minimized, an app's CoreWindow can be temporarily detached from its frame.
use super::ffi::{self, HWND};
use super::window_cycle::Window;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND as WinHandle;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindowAsync};

pub(super) fn current() -> HWND {
    // SAFETY: null is a valid transient result.
    unsafe { ffi::GetForegroundWindow() }
}

pub(super) fn window(hwnd: HWND) -> Option<Window> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0;
    // SAFETY: reads the thread and owning process of this live handle.
    let tid = unsafe { ffi::GetWindowThreadProcessId(hwnd, &raw mut pid) };
    (tid != 0 && pid != 0).then_some(Window {
        hwnd: hwnd as usize,
        pid,
        tid,
    })
}

pub(super) fn class(hwnd: HWND, expected: &str) -> bool {
    let mut name = [0u16; 80];
    // SAFETY: the actual length never exceeds the fixed-size buffer.
    let n = unsafe { ffi::GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    n > 0
        && name[..n as usize]
            .iter()
            .copied()
            .eq(expected.encode_utf16())
}

pub(super) fn frame_child(hwnd: HWND) -> Option<HWND> {
    if !class(hwnd, "ApplicationFrameWindow") {
        return None;
    }
    let child = ffi::wide("Windows.UI.Core.CoreWindow");
    // SAFETY: only a direct child of this exact frame may establish identity.
    Some(unsafe { ffi::FindWindowExW(hwnd, null_mut(), child.as_ptr(), null()) })
}

/// Called only on an initialized COM worker. For a temporarily detached
/// CoreWindow the frame property's exact AUMID is the remaining useful proof.
fn property_id(frame: HWND) -> Option<String> {
    // SAFETY: read a property of this exact frame. The interface remains local.
    let store = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(WinHandle(frame)) }.ok()?;
    let key = PKEY_AppUserModel_ID;
    // SAFETY: the property key lives through the COM read.
    let id = unsafe { store.GetValue(&raw const key) }.ok()?.to_string();
    s2c_app_catalog::launch_target(&id).map(|_| id)
}

fn matches_target(
    activated: u32,
    owner: u32,
    child: Option<u32>,
    property: Option<&str>,
    id: &str,
) -> bool {
    if activated == 0 || owner == 0 {
        return false;
    }
    if let Some(explicit) = property {
        return explicit.eq_ignore_ascii_case(id);
    }
    match child {
        Some(core) => core != 0 && core == activated,
        None => owner == activated,
    }
}

fn belongs(win: Window, activated: u32, id: &str) -> bool {
    let hwnd = win.hwnd as HWND;
    match frame_child(hwnd) {
        Some(child) => {
            let child_pid = window(child).map_or(0, |view| view.pid);
            if child_pid != 0 && child_pid != activated {
                return false;
            }
            matches_target(
                activated,
                win.pid,
                Some(child_pid),
                property_id(hwnd).as_deref(),
                id,
            )
        }
        None => matches_target(activated, win.pid, None, None, id),
    }
}

pub(super) fn top_level() -> Vec<Window> {
    unsafe extern "system" fn collect(hwnd: HWND, context: isize) -> i32 {
        if context != 0
            && let Some(win) = window(hwnd)
        {
            // SAFETY: stack-owned Vec lives through this synchronous enumeration.
            unsafe {
                (*(context as *mut Vec<Window>)).push(win);
            }
        }
        1
    }
    let mut result = Vec::<Window>::new();
    // SAFETY: no COM or activation is attempted from the callback.
    unsafe {
        let _ = ffi::EnumWindows(collect, (&raw mut result) as isize);
    }
    result
}

pub(super) fn input_stamp() -> Option<u32> {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: output contains only a session-local input timestamp.
    unsafe { GetLastInputInfo(&raw mut input) }
        .as_bool()
        .then_some(input.dwTime)
}

pub(super) struct Intent {
    initial: usize,
    last_input: Option<u32>,
    start: Instant,
}
impl Intent {
    pub(super) fn capture() -> Self {
        Self {
            initial: current() as usize,
            last_input: input_stamp(),
            start: Instant::now(),
        }
    }

    /// Bounded work on the existing package-launch worker, never on the
    /// desktop thread. Do not make a late activation override another app
    /// chosen by the user while the package was starting.
    pub(super) fn confirm(&self, activated: u32, id: &str) {
        if activated == 0 {
            return;
        }
        let mut requested = None;
        let mut tries = 0u32;
        loop {
            let foreground = current();
            if !foreground.is_null()
                && !ffi::is_window_cloaked(foreground)
                && let Some(front) = window(foreground)
                && belongs(front, activated, id)
            {
                log::info!(
                    "s2c-activation: pid={activated} foreground={:#x} host_pid={} verified=true elapsed_ms={}",
                    front.hwnd,
                    front.pid,
                    self.start.elapsed().as_millis()
                );
                return;
            }
            if self.start.elapsed() >= Duration::from_millis(4000)
                || (!foreground.is_null()
                    && foreground as usize != self.initial
                    && !ffi::is_window_cloaked(foreground)
                    && input_stamp() != self.last_input)
            {
                break;
            }
            let found = top_level().into_iter().find(|win| {
                let root = win.hwnd as HWND;
                (win.pid == activated || class(root, "ApplicationFrameWindow"))
                    && super::taskbar::is_taskbar_window(root)
                    && belongs(*win, activated, id)
                    && window(root) == Some(*win)
            });
            if let Some(win) = found {
                let root = win.hwnd as HWND;
                if requested != Some(win) {
                    requested = Some(win);
                    tries = 0;
                }
                if tries >= 4 {
                    break;
                }
                tries += 1;
                // SAFETY: the visible top-level window has an exact activation
                // PID, an attached CoreWindow with that PID, or the matching
                // AUMID. USER32 retains authority over foreground activation.
                unsafe {
                    if ffi::IsIconic(root) != 0 {
                        let _ = ShowWindowAsync(WinHandle(root), SW_RESTORE);
                    }
                    let _ = ffi::SetForegroundWindow(root);
                }
            }
            std::thread::sleep(Duration::from_millis(if found.is_some() { 85 } else { 70 }));
        }
        log::warn!(
            "s2c-activation: pid={activated} requested={requested:?} foreground={:#x} verified=false elapsed_ms={}",
            current() as usize,
            self.start.elapsed().as_millis()
        );
    }
}

// A short, one-shot correction for a shell broker gaining foreground on Win
// release. Identity includes the HWND even when host process and thread match.
#[derive(Clone, Copy)]
pub(super) struct ReturnFocus {
    target: Window,
    predecessor: usize,
    last_input: Option<u32>,
    start: Instant,
}
impl ReturnFocus {
    pub(super) fn new(target: Window) -> Self {
        Self {
            target,
            predecessor: current() as usize,
            last_input: input_stamp(),
            start: Instant::now(),
        }
    }
    pub(super) fn poll(self) -> bool {
        let win = self.target;
        let hwnd = win.hwnd as HWND;
        let front = current();
        let elapsed = self.start.elapsed().as_millis();
        if window(hwnd) != Some(win) {
            return false;
        }
        // A restored UWP frame can remain cloaked for a short time while its
        // CoreWindow is being reattached. Never activate an invisible handle.
        if ffi::is_window_cloaked(hwnd) {
            return elapsed < 560;
        }
        // SAFETY: verifies this is still a live, visible, restored window.
        if unsafe { ffi::IsWindowVisible(hwnd) == 0 || ffi::IsIconic(hwnd) != 0 } {
            return false;
        }
        if front != hwnd {
            // A user switching to another visible app supersedes this intent.
            // During SW_RESTORE a second frame in the same host can still
            // be transiently active. Permit a retry only without new input.
            let matching_host = !front.is_null()
                && front as usize == self.predecessor
                && self.last_input.is_some()
                && self.last_input == input_stamp()
                && class(hwnd, "ApplicationFrameWindow")
                && class(front, "ApplicationFrameWindow")
                && window(front).is_some_and(|other| other.pid == win.pid);
            if !front.is_null() && !ffi::is_window_cloaked(front) && !matching_host {
                log::info!(
                    "s2c-focus: requested={:#x} foreground={:#x} superseded=true elapsed_ms={elapsed}",
                    win.hwnd,
                    front as usize
                );
                return false;
            }
            // SAFETY: identity, visibility, and the stale foreground state
            // were checked just above. Never attach to foreign input queues.
            unsafe {
                let _ = ffi::SetForegroundWindow(hwnd);
            }
        }
        if elapsed >= 560 {
            let observed = current();
            log::info!(
                "s2c-focus: requested={:#x} foreground={:#x} verified={} elapsed_ms={elapsed}",
                win.hwnd,
                observed as usize,
                observed == hwnd
            );
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_pid_does_not_identify_a_frame() {
        let calc = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        let store = "Microsoft.WindowsStore_8wekyb3d8bbwe!App";
        assert!(matches_target(2484, 6808, Some(2484), None, calc));
        assert!(!matches_target(2484, 6808, Some(4276), None, calc));
        assert!(!matches_target(6808, 6808, Some(0), None, calc));
        assert!(!matches_target(2484, 6808, Some(2484), Some(store), calc));
        assert!(matches_target(2484, 6808, Some(0), Some(calc), calc));
        assert!(matches_target(2484, 2484, None, None, calc));
        assert!(!matches_target(0, 0, None, None, calc));
    }
}
