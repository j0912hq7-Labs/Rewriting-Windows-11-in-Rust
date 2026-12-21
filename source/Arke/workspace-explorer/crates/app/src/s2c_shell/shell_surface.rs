//! Observe the desktop that the user sees separately from USER32's shell broker.
//! On 29716 the broker can own a second, hidden Progman. Neither its presence
//! nor the first window in Z-order establishes menu integration or input focus.
use super::{ffi, foreground, keyboard, window_cycle::Window};

const ABSENT: Window = Window {
    hwnd: 0,
    pid: 0,
    tid: 0,
};

#[derive(Default)]
struct Slot {
    count: usize,
    observed: Option<Window>,
}

impl Slot {
    fn record(&mut self, win: Window) {
        self.count += 1;
        self.observed = Some(win);
    }

    fn unique(&self) -> Window {
        if self.count == 1 {
            self.observed.unwrap_or(ABSENT)
        } else {
            ABSENT
        }
    }
}

#[derive(Default)]
struct Layout {
    desktop: Slot,
    tray: Slot,
    menu: Slot,
    visible_menu: Slot,
}

impl Layout {
    fn see(&mut self, class: &str, win: Window, visible: bool) {
        match class {
            "Progman" if visible => self.desktop.record(win),
            "Shell_TrayWnd" if visible => self.tray.record(win),
            "S2CClassicStartMenu" => {
                self.menu.record(win);
                if visible {
                    self.visible_menu.record(win);
                }
            }
            _ => {}
        }
    }

    fn finish(self, foreground: usize, focus: usize) -> Snapshot {
        let desktop = self.desktop.unique();
        let tray = self.tray.unique();
        let menu = self.menu.unique();
        let menu_visible = menu.hwnd != 0 && self.visible_menu.unique() == menu;
        let menu_focused = menu_visible && foreground == menu.hwnd && focus == menu.hwnd;
        Snapshot {
            desktop,
            tray,
            menu,
            menu_visible,
            menu_focused,
            foreground,
            focus,
            desktops: self.desktop.count,
            trays: self.tray.count,
            menus: self.menu.count,
        }
    }
}

pub(super) struct Snapshot {
    pub(super) desktop: Window,
    pub(super) tray: Window,
    pub(super) menu: Window,
    pub(super) menu_visible: bool,
    pub(super) menu_focused: bool,
    pub(super) foreground: usize,
    pub(super) focus: usize,
    pub(super) desktops: usize,
    pub(super) trays: usize,
    pub(super) menus: usize,
}

pub(super) fn snapshot() -> Snapshot {
    let mut layout = Layout::default();
    for win in foreground::top_level() {
        let h = win.hwnd as ffi::HWND;
        let Some(class) = ["Progman", "Shell_TrayWnd", "S2CClassicStartMenu"]
            .into_iter()
            .find(|class| foreground::class(h, class))
        else {
            continue;
        };
        // SAFETY: transient observation of this desktop. A stale handle is rejected below.
        let visible = unsafe { ffi::IsWindowVisible(h) } != 0 && !ffi::is_window_cloaked(h);
        if foreground::window(h) == Some(win) {
            layout.see(class, win, visible);
        }
    }
    let front = foreground::current() as usize;
    let focus = keyboard::focused(0) as usize;
    let stable = front == foreground::current() as usize;
    layout.finish(front, if stable { focus } else { 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(hwnd: usize, pid: u32) -> Window {
        Window {
            hwnd,
            pid,
            tid: pid + 4,
        }
    }

    fn start(visible: bool) -> Layout {
        let mut layout = Layout::default();
        layout.see("Progman", sample(131130, 5328), false);
        layout.see("Shell_TrayWnd", sample(65854, 5252), true);
        layout.see("Progman", sample(65832, 5252), true);
        layout.see("S2CClassicStartMenu", sample(66130, 5252), visible);
        layout
    }

    #[test]
    fn hidden_runtime_does_not_own_the_visible_desktop() {
        let s = start(true).finish(66130, 66130);
        assert_eq!((s.desktop.pid, s.tray.pid, s.menu.pid), (5252, 5252, 5252));
        assert_eq!((s.desktops, s.trays, s.menus), (1, 1, 1));
        assert!(s.menu_visible && s.menu_focused);
    }

    #[test]
    fn an_ambiguous_owner_is_unobserved_even_if_both_windows_share_a_pid() {
        for class in ["Progman", "Shell_TrayWnd", "S2CClassicStartMenu"] {
            let mut layout = start(true);
            layout.see(class, sample(42, 5252), true);
            let s = layout.finish(66130, 66130);
            assert_eq!(
                super::super::start_window_ownership(s.desktop.pid, s.tray.pid, s.menu.pid),
                "unobserved"
            );
        }
    }

    #[test]
    fn visibility_alone_cannot_establish_focus() {
        assert!(!start(false).finish(66130, 66130).menu_focused);
        for (front, focus) in [(0, 0), (131818, 66130), (66130, 0), (66130, 131818)] {
            let s = start(true).finish(front, focus);
            assert!(s.menu_visible);
            assert!(!s.menu_focused);
        }
    }
}
