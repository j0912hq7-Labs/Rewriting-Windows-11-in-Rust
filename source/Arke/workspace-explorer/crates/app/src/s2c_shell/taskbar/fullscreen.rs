//! A window that fills the screen lies in front of the taskbar while it is the one in use.
//!
//! The taskbar is above all ordinary windows. For a film, a game or a presentation it goes behind
//! that one window, and comes back as soon as another window is in front.
use std::cell::Cell;
use std::ptr::null_mut;

use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, WS_EX_TRANSPARENT};

use super::super::ffi::{
    self, GWL_EXSTYLE, HWND, HWND_TOPMOST, POINT, RECT, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE,
};
use super::super::foreground;

thread_local! {
    /// The window that the taskbar lies behind. Null: it is above all ordinary windows.
    static BEHIND: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// The window in front, as far as it matters here.
#[derive(Clone, Copy, Debug)]
struct Front {
    hwnd: usize,
    fills_screen: bool,
    /// On the screen that has the taskbar.
    here: bool,
    /// A dialog or a menu of the window that the taskbar lies behind.
    part_of_it: bool,
}

/// Which window the taskbar belongs behind. `behind` is the last answer, or none when that window
/// no longer fills the screen.
fn decide(behind: Option<usize>, front: Option<Front>) -> Option<usize> {
    match front {
        // Between two windows there is none for a moment.
        None => behind,
        Some(front) if front.fills_screen => Some(front.hwnd),
        Some(front) if front.part_of_it || !front.here => behind,
        Some(_) => None,
    }
}

/// The screen that has the taskbar. Its corner is the origin.
fn screen() -> RECT {
    // SAFETY: plain queries.
    let (right, bottom) = unsafe {
        (
            ffi::GetSystemMetrics(SM_CXSCREEN),
            ffi::GetSystemMetrics(SM_CYSCREEN),
        )
    };
    RECT {
        left: 0,
        top: 0,
        right,
        bottom,
    }
}

fn fills(window: RECT, screen: RECT) -> bool {
    window.left <= screen.left
        && window.top <= screen.top
        && window.right >= screen.right
        && window.bottom >= screen.bottom
}

fn extent(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: queries for a handle that may be stale, and a rectangle of our own.
    let shown = unsafe {
        ffi::IsWindowVisible(hwnd) != 0
            && ffi::IsIconic(hwnd) == 0
            && ffi::GetWindowRect(hwnd, &raw mut rect) != 0
    };
    shown.then_some(rect)
}

fn fills_screen(hwnd: HWND, screen: RECT) -> bool {
    // SAFETY: a query for a handle that may be stale.
    let style = unsafe { ffi::GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    extent(hwnd).is_some_and(|rect| fills(rect, screen))
        // Clicks go through it: a layer on top of the screen, not what the user looks at.
        && style & WS_EX_TRANSPARENT.0 == 0
        && !ffi::is_window_cloaked(hwnd)
        && !["Progman", "WorkerW"].iter().any(|class| foreground::class(hwnd, class))
}

fn part_of(front: HWND, full: HWND) -> bool {
    // Somebody looks for another window. It lies over everything for that moment.
    if super::switcher::is_list(front) {
        return true;
    }
    // SAFETY: follows owners, with null for a stale handle.
    if unsafe { ffi::GetAncestor(front, GA_ROOTOWNER.0) } == full {
        return true;
    }
    // Some programs give their menus no owner. A second window of theirs has a button.
    let (front_id, full_id) = (foreground::window(front), foreground::window(full));
    front_id
        .zip(full_id)
        .is_some_and(|(a, b)| a.pid == b.pid && a.pid != std::process::id())
        && !super::has_button(front)
}

fn observe(front: HWND, behind: Option<HWND>, screen: RECT) -> Option<Front> {
    if front.is_null() {
        return None;
    }
    let here = extent(front).is_some_and(|rect| {
        let middle = POINT {
            x: rect.left + rect.width() / 2,
            y: rect.top + rect.height() / 2,
        };
        screen.contains(middle.x, middle.y)
    });
    Some(Front {
        hwnd: front as usize,
        fills_screen: fills_screen(front, screen),
        here,
        part_of_it: behind.is_some_and(|full| part_of(front, full)),
    })
}

fn place(tray: HWND, behind: HWND) -> bool {
    let after = if behind.is_null() {
        HWND_TOPMOST
    } else {
        behind
    };
    // SAFETY: only the order of our own window changes, without activation.
    unsafe {
        ffi::SetWindowPos(
            tray,
            after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        ) != 0
    }
}

/// Puts the taskbar where it belongs for the window that is in front now.
pub(super) fn follow(tray: HWND) {
    let screen = screen();
    let last = BEHIND.get();
    let behind = (!last.is_null() && fills_screen(last, screen)).then_some(last);
    let front = observe(foreground::current(), behind, screen);
    let next = decide(behind.map(|hwnd| hwnd as usize), front).map_or(null_mut(), |h| h as HWND);
    if next != last && place(tray, next) {
        BEHIND.set(next);
        log::info!(
            "s2c-shell: taskbar behind={:#x} (0: above all)",
            next as usize
        );
    }
}

/// A window that fills the screen is in use.
pub(super) fn active() -> bool {
    !BEHIND.get().is_null()
}

/// The taskbar was put above all windows, or is a new one.
pub(super) fn raised() {
    BEHIND.set(null_mut());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;

    const FILM: usize = 0x100;
    const OTHER: usize = 0x200;

    fn front(hwnd: usize, fills_screen: bool, here: bool, part_of_it: bool) -> Front {
        Front {
            hwnd,
            fills_screen,
            here,
            part_of_it,
        }
    }

    fn after(behind: Option<usize>, front: Front) -> Option<usize> {
        decide(behind, Some(front))
    }

    #[test]
    fn the_taskbar_goes_behind_a_full_screen_window_and_comes_back() {
        assert_eq!(after(None, front(FILM, true, true, false)), Some(FILM));
        assert_eq!(after(Some(FILM), front(FILM, true, true, true)), Some(FILM));
        // Another one, also with the first still open behind it.
        assert_eq!(
            after(Some(FILM), front(OTHER, true, true, false)),
            Some(OTHER)
        );
        assert_eq!(after(Some(FILM), front(OTHER, false, true, false)), None);
        // It left the full screen, or was closed.
        assert_eq!(after(None, front(FILM, false, true, false)), None);
        assert_eq!(decide(None, None), None);
        assert_eq!(after(None, front(OTHER, false, true, false)), None);
    }

    #[test]
    fn it_stays_behind_for_a_dialog_of_the_film_and_for_the_other_screen() {
        assert_eq!(decide(Some(FILM), None), Some(FILM));
        assert_eq!(
            after(Some(FILM), front(OTHER, false, true, true)),
            Some(FILM)
        );
        assert_eq!(
            after(Some(FILM), front(OTHER, false, false, false)),
            Some(FILM)
        );
    }

    #[test]
    fn a_maximized_window_does_not_fill_the_screen() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert!(fills(screen, screen));
        assert!(fills(rect(-1920, -8, 1928, 1088), screen));
        assert!(!fills(rect(-8, -8, 1928, 1044), screen));
        assert!(!fills(rect(1, 0, 1920, 1080), screen));
        assert!(!fills(rect(1920, 0, 3840, 1080), screen));
    }

    fn popup(style: u32) -> HWND {
        let class = ffi::wide("Static");
        // SAFETY: a window of a system class that never becomes visible.
        unsafe {
            ffi::CreateWindowExW(
                style,
                class.as_ptr(),
                null(),
                ffi::WS_POPUP,
                0,
                0,
                10,
                10,
                null_mut(),
                null_mut(),
                ffi::GetModuleHandleW(null()),
                null_mut(),
            )
        }
    }

    /// The next window below, without the hidden one that an input method keeps over its owner.
    fn below(hwnd: HWND, not_of: HWND) -> HWND {
        const NEXT: u32 = 2;
        // SAFETY: the windows of the next test and queries for others.
        unsafe {
            let mut next = ffi::GetWindow(hwnd, NEXT);
            while !next.is_null() && ffi::GetWindow(next, ffi::GW_OWNER) == not_of {
                next = ffi::GetWindow(next, NEXT);
            }
            next
        }
    }

    /// USER32 takes a window off the topmost ones when it is put behind an ordinary window.
    #[test]
    fn user32_puts_the_taskbar_right_behind_the_window() {
        let (tray, film) = (popup(ffi::WS_EX_TOPMOST), popup(0));
        // SAFETY: the windows of this test.
        unsafe {
            let topmost =
                || ffi::GetWindowLongW(tray, GWL_EXSTYLE) as u32 & ffi::WS_EX_TOPMOST != 0;
            assert!(topmost());
            assert!(place(tray, film));
            assert!(!topmost());
            assert_eq!(below(film, tray), tray);
            assert!(place(tray, null_mut()));
            assert!(topmost());
            assert_ne!(below(film, tray), tray);
            ffi::DestroyWindow(tray);
            ffi::DestroyWindow(film);
        }
    }
}
