//! Start owns one custom input window. A successful activation request alone
//! does not prove that its keyboard queue is the active foreground queue.
//! Recheck only while opening the menu, without attaching to another thread.
use super::{ffi, foreground};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetActiveWindow, GetFocus};

pub(super) const OPEN_MS: u128 = 640;

/// A local focus handle can survive a foreground change to another queue.
/// A visible window, active window, foreground and actual focus must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Keyboard {
    ClickRequired,
    Ready,
}

impl Keyboard {
    fn sample(menu: usize, foreground: usize, active: usize, focus: usize) -> Self {
        if menu != 0 && menu == foreground && menu == active && menu == focus {
            Self::Ready
        } else {
            Self::ClickRequired
        }
    }

    pub(super) fn current(hwnd: ffi::HWND) -> Self {
        // SAFETY: called on the Start window's thread. All handles are
        // observations only. No other application's input queue is accessed.
        unsafe {
            if hwnd.is_null()
                || ffi::GetForegroundWindow() != hwnd
                || ffi::IsWindowVisible(hwnd) == 0
                || ffi::is_window_cloaked(hwnd)
            {
                return Self::ClickRequired;
            }
            let active = GetActiveWindow().0 as usize;
            let focus = GetFocus().0 as usize;
            Self::sample(
                hwnd as usize,
                ffi::GetForegroundWindow() as usize,
                active,
                focus,
            )
        }
    }
}

/// Windows owns the Start and Search windows on a coexisting installation.
/// A mouse click can activate our own tray through WM_MOUSEACTIVATE before the
/// classic menu opens. Never send messages to or move a system window.
fn is_system_menu(class: &str, image: &str) -> bool {
    class == "Windows.UI.Core.CoreWindow"
        && ["SearchHost.exe", "StartMenuExperienceHost.exe"]
            .iter()
            .any(|candidate| image.eq_ignore_ascii_case(candidate))
}

pub(super) fn system_or_inactive(front: ffi::HWND) -> bool {
    if front.is_null() || front == super::desktop::desktop_hwnd() {
        return true;
    }
    // SAFETY: a transient observation only. No cross-thread message or wait.
    if unsafe { ffi::IsWindowVisible(front) } == 0 || ffi::is_window_cloaked(front) {
        return true;
    }
    let mut cls = [0u16; 96];
    let mut pid = 0;
    // SAFETY: both output buffers are ours. A closed window yields zero.
    let len = unsafe {
        ffi::GetWindowThreadProcessId(front, &mut pid);
        ffi::GetClassNameW(front, cls.as_mut_ptr(), cls.len() as i32)
    };
    if pid == 0 || len < 1 {
        return false;
    }
    let class = String::from_utf16_lossy(&cls[..len as usize]);
    class == "Windows.UI.Core.CoreWindow"
        && ffi::query_process_image_basename_lower(pid)
            .is_some_and(|name| is_system_menu(&class, &name))
}

/// Escape can return only the input held by the menu or its own tray.
/// Launches, outside clicks and focus chosen by another application win.
pub(super) fn may_return(
    front: usize,
    menu: usize,
    tray: usize,
    observed_input: Option<u32>,
    dismiss_input: u32,
) -> bool {
    menu != 0
        && tray != 0
        && (front == menu || front == tray || front == 0)
        && observed_input == Some(dismiss_input)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Verify,
    Activate,
    Stop,
}

fn step(
    elapsed: u128,
    front: usize,
    menu: usize,
    origin: usize,
    acquired: bool,
    new_input: bool,
) -> Step {
    if front == menu {
        return Step::Verify;
    }
    if elapsed >= OPEN_MS {
        return Step::Stop;
    }
    // No visible target currently owns foreground input. An unrelated visible
    // foreground, including a manual return to the origin, always wins.
    if !new_input && (front == 0 || (!acquired && front == origin)) {
        Step::Activate
    } else {
        Step::Stop
    }
}

pub(super) struct Observation {
    pub(super) verified: bool,
    pub(super) done: bool,
}

/// The initial authorization does not cover a subsequent, unrelated cloaked
/// window. Recheck the logon and integrity level before another local request.
fn retry_surface(front: ffi::HWND, origin: ffi::HWND) -> bool {
    if front.is_null() {
        return true;
    }
    let Some(owner) = foreground::window(front) else {
        return false;
    };
    if ffi::is_window_cloaked(front) {
        super::start_keys::hidden_search(owner)
    } else {
        front == origin && super::start_keys::ordinary_origin(owner)
    }
}

pub(super) fn poll(
    hwnd: ffi::HWND,
    elapsed: u128,
    origin: ffi::HWND,
    acquired: bool,
    input: Option<u32>,
) -> Observation {
    // SAFETY: on the menu's UI thread. No thread input linkage or changes
    // to another window. Never hold a state borrow across USER32 callbacks.
    let front = unsafe { ffi::GetForegroundWindow() };
    let visible = if front.is_null() || ffi::is_window_cloaked(front) {
        0
    } else {
        front as usize
    };
    let action = step(
        elapsed,
        visible,
        hwnd as usize,
        origin as usize,
        acquired,
        input.is_none() || input != foreground::input_stamp(),
    );
    let action = if action == Step::Activate
        && super::installation::native_desktop()
        && !retry_surface(front, origin)
    {
        Step::Stop
    } else {
        action
    };
    // SAFETY: the same foreground and input stamp must still be selected.
    let (verified, current) = unsafe {
        if action == Step::Activate
            && input == foreground::input_stamp()
            && ffi::GetForegroundWindow() == front
        {
            let _ = ffi::SetForegroundWindow(hwnd);
        }
        if action != Step::Stop && ffi::GetForegroundWindow() == hwnd && GetFocus().0 != hwnd {
            let _ = ffi::SetFocus(hwnd);
        }
        let current = ffi::GetForegroundWindow();
        (
            current == hwnd && Keyboard::current(hwnd) == Keyboard::Ready,
            current,
        )
    };
    let done = action == Step::Stop || elapsed >= OPEN_MS || (verified && elapsed >= 240);
    if done {
        log::info!(
            "s2c-start: menu={:#x} foreground={:#x} input_verified={verified} elapsed_ms={elapsed}",
            hwnd as usize,
            current as usize
        );
    }
    Observation { verified, done }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_active_and_focus_all_must_match_the_start_window() {
        assert_eq!(Keyboard::sample(0, 0, 0, 0), Keyboard::ClickRequired);
        assert_eq!(
            Keyboard::current(std::ptr::null_mut()),
            Keyboard::ClickRequired
        );
        for front in [0, 3, 5] {
            for active in [0, 3, 5] {
                for focus in [0, 3, 5] {
                    let expected = if [front, active, focus] == [3; 3] {
                        Keyboard::Ready
                    } else {
                        Keyboard::ClickRequired
                    };
                    assert_eq!(Keyboard::sample(3, front, active, focus), expected);
                }
            }
        }
    }

    #[test]
    fn retry_requires_a_live_ordinary_origin_or_a_genuine_vacancy() {
        let expired = std::ptr::dangling_mut();
        assert!(retry_surface(std::ptr::null_mut(), expired));
        assert!(!retry_surface(expired, expired));
        assert!(!retry_surface(expired, std::ptr::null_mut()));
    }

    #[test]
    fn escape_preserves_another_window_or_a_later_input() {
        for front in [0, 12, 13] {
            assert!(may_return(front, 12, 13, Some(74), 74));
            assert!(!may_return(front, 12, 13, Some(75), 74));
            assert!(!may_return(front, 12, 13, None, 74));
        }
        assert!(!may_return(83, 12, 13, Some(74), 74));
        assert!(!may_return(0, 12, 0, Some(74), 74));
    }

    #[test]
    fn pointer_handoff_is_specific_to_native_menu_classes() {
        let cls = "Windows.UI.Core.CoreWindow";
        assert!(is_system_menu(cls, "SEARCHHOST.EXE"));
        assert!(is_system_menu(cls, "StartMenuExperienceHost.exe"));
        assert!(!is_system_menu(cls, "CalculatorApp.exe"));
        assert!(!is_system_menu("ApplicationFrameWindow", "SearchHost.exe"));
        assert!(!is_system_menu("Notepad3", "Notepad3.exe"));
    }

    #[test]
    fn null_or_cloaked_broker_can_interrupt_a_successful_request() {
        assert_eq!(step(0, 11, 22, 11, false, false), Step::Activate);
        assert_eq!(step(35, 22, 22, 11, false, false), Step::Verify);
        assert_eq!(step(90, 0, 22, 11, true, false), Step::Activate);
        assert_eq!(step(180, 22, 22, 11, true, false), Step::Verify);
        assert_eq!(step(640, 0, 22, 11, false, false), Step::Stop);
    }

    #[test]
    fn no_recapture_after_a_real_window_is_selected() {
        assert_eq!(step(10, 33, 22, 11, false, false), Step::Stop);
        assert_eq!(step(20, 11, 22, 11, false, true), Step::Stop);
        assert_eq!(step(20, 0, 22, 11, false, true), Step::Stop);
        assert_eq!(step(20, 0, 22, 11, true, true), Step::Stop);
        assert_eq!(step(60, 11, 22, 11, true, false), Step::Stop);
        assert_eq!(step(200, 22, 22, 11, true, true), Step::Verify);
    }
}
