//! The keyboard on the taskbar: Win+T goes to the buttons, Win+B to the signs beside the clock.
//! From there the arrow keys and Tab go on, Enter is a click, the menu key or Shift+F10 a click
//! with the right button, and Escape goes back to the window that was in front. A menu or a panel
//! that opened from here gives the keyboard back to the same place.
use std::ptr::null;

use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;

use super::super::ffi::{self, HDC, HWND, LPARAM, POINT, RECT, WPARAM};
use super::super::window_cycle::Window;
use super::super::{foreground, start_menu};
use super::{BarHit, TASKBAR, TaskbarState, switcher, tray};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Buttons,
    Corner,
}

/// Start has a key of its own, so it is a place to get to with the arrows only.
const fn part(hit: BarHit) -> Option<Part> {
    match hit {
        BarHit::StartButton => None,
        BarHit::QuickExplorer | BarHit::TaskBtn(_) | BarHit::PinBtn(_) | BarHit::MoreBtn => {
            Some(Part::Buttons)
        }
        _ => Some(Part::Corner),
    }
}

/// Where the keyboard is.
pub(super) struct Walk {
    /// Nowhere yet, when a menu of the mouse left the keyboard here.
    at: Option<BarHit>,
    before: Option<Window>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Left,
    Right,
    First,
    Last,
}

const fn step(vk: WPARAM, shift: bool) -> Option<Step> {
    Some(match vk {
        ffi::VK_TAB if shift => Step::Left,
        ffi::VK_LEFT | ffi::VK_UP => Step::Left,
        ffi::VK_RIGHT | ffi::VK_DOWN | ffi::VK_TAB => Step::Right,
        ffi::VK_HOME => Step::First,
        ffi::VK_END => Step::Last,
        _ => return None,
    })
}

/// Everything on the taskbar from left to right.
fn places(hits: &[(RECT, BarHit)]) -> Vec<BarHit> {
    let mut row: Vec<(i32, BarHit)> = hits.iter().map(|(rect, hit)| (rect.left, *hit)).collect();
    row.sort_by_key(|(left, _)| *left);
    row.into_iter().map(|(_, hit)| hit).collect()
}

/// The first place of a part, or the next one when the keyboard is there already.
fn enter(row: &[BarHit], to: Part, at: Option<BarHit>) -> Option<BarHit> {
    let of_part: Vec<BarHit> = row
        .iter()
        .copied()
        .filter(|hit| part(*hit) == Some(to))
        .collect();
    let next = at
        .and_then(|at| of_part.iter().position(|hit| *hit == at))
        .map_or(0, |index| (index + 1) % of_part.len());
    of_part.get(next).copied()
}

/// From the last place to the first one and back. What went away starts at the beginning.
fn go(row: &[BarHit], at: Option<BarHit>, step: Step) -> Option<BarHit> {
    let last = row.len().checked_sub(1)?;
    let here = row.iter().position(|hit| Some(*hit) == at);
    let next = match (step, here) {
        (Step::First, _) | (Step::Right, None) => 0,
        (Step::Last, _) | (Step::Left, None | Some(0)) => last,
        (Step::Left, Some(here)) => here - 1,
        (Step::Right, Some(here)) => {
            if here == last {
                0
            } else {
                here + 1
            }
        }
    };
    row.get(next).copied()
}

fn with_state<T>(work: impl FnOnce(&mut TaskbarState) -> Option<T>) -> Option<T> {
    TASKBAR.with(|cell| work(cell.try_borrow_mut().ok()?.as_mut()?))
}

fn redraw(tray: HWND) {
    // SAFETY: our own window.
    unsafe {
        ffi::InvalidateRect(tray, null(), 0);
    }
}

/// Win+T or Win+B.
pub(super) fn start(tray: HWND, to: Part) {
    let front = foreground::window(foreground::current()).filter(|w| w.hwnd != tray as usize);
    let at = with_state(|st| {
        let row = places(&st.hits);
        let (last, opened) = (st.walk.take(), st.opened_from.take());
        let at = enter(&row, to, last.as_ref().and_then(|walk| walk.at))?;
        let before = front.or(last.or(opened).and_then(|walk| walk.before));
        st.walk = Some(Walk {
            at: Some(at),
            before,
        });
        Some(at)
    });
    // SAFETY: our own window, during a key that this program got.
    let front = unsafe {
        let front = ffi::SetForegroundWindow(tray) != 0;
        ffi::SetFocus(tray);
        front
    };
    log::info!("s2c-keys: keyboard on the taskbar at={at:?} front={front}");
    // No window is in front now. A click on the button of the last one would send it away.
    super::sync_task_windows();
    redraw(tray);
}

/// The keyboard is somewhere else.
pub(super) fn end(tray: HWND) {
    if with_state(|st| st.walk.take()).is_some() {
        redraw(tray);
    }
}

/// What was opened from here is closed, and the taskbar has the keyboard again.
pub(super) fn again(tray: HWND) {
    let back = with_state(|st| {
        if st.walk.is_some() {
            return None;
        }
        st.walk = Some(st.opened_from.take()?);
        Some(())
    });
    if back.is_some() {
        redraw(tray);
    }
}

/// The taskbar has the keyboard, so it is somewhere: where it was before, or nowhere yet.
fn here(st: &mut TaskbarState) -> &mut Walk {
    let (opened, before) = (&mut st.opened_from, st.last_foreground);
    st.walk
        .get_or_insert_with(|| opened.take().unwrap_or(Walk { at: None, before }))
}

/// A frame around the place where the keyboard is.
pub(super) fn draw(st: &TaskbarState, dc: HDC) {
    let Some(walk) = &st.walk else { return };
    let Some((rect, _)) = st.hits.iter().find(|(_, hit)| Some(*hit) == walk.at) else {
        return;
    };
    let color = s2c_ipc_contract::ThemeTokens::to_colorref(st.tokens.ink);
    for side in frame(*rect, (2 * st.dpi + 48) / 96) {
        ffi::fill_solid(dc, side, color);
    }
}

fn frame(rect: RECT, wide: i32) -> [RECT; 4] {
    let RECT {
        left,
        top,
        right,
        bottom,
    } = rect;
    [
        RECT {
            bottom: top + wide,
            ..rect
        },
        RECT {
            top: bottom - wide,
            ..rect
        },
        RECT {
            right: left + wide,
            ..rect
        },
        RECT {
            left: right - wide,
            ..rect
        },
    ]
}

/// A click in the middle of a place, as the mouse would do it.
fn click(tray: HWND, middle: POINT, menu: bool) {
    let at = ((middle.y << 16) | (middle.x & 0xffff)) as LPARAM;
    let messages: &[u32] = if menu {
        &[ffi::WM_RBUTTONUP]
    } else {
        &[ffi::WM_LBUTTONDOWN, ffi::WM_LBUTTONUP]
    };
    for message in messages {
        // SAFETY: messages without pointers to our own window. They run when this key is done.
        unsafe {
            ffi::PostMessageW(tray, *message, 0, at);
        }
    }
}

fn act(tray: HWND, menu: bool) {
    let place = with_state(|st| {
        let at = here(st).at?;
        let (rect, _) = st.hits.iter().find(|(_, hit)| *hit == at)?;
        let middle = POINT {
            x: rect.left + rect.width() / 2,
            y: rect.top + rect.height() / 2,
        };
        // Whatever opens has the keyboard next.
        st.opened_from = st.walk.take();
        Some((at, middle))
    });
    redraw(tray);
    match place {
        Some((BarHit::ThirdPartyTray(icon), middle)) => tray::by_key(tray, icon, middle, menu),
        Some((_, middle)) => click(tray, middle, menu),
        None => {}
    }
}

/// F10 comes as `WM_SYSKEYDOWN`, like a key with Alt.
pub(super) const F10: WPARAM = 0x79;

/// A key that arrived at the taskbar. True when it was for this.
pub(super) fn key(tray: HWND, vk: WPARAM) -> bool {
    const MENU_KEY: WPARAM = 0x5D;
    let shift = switcher::down(VK_SHIFT.0.into());
    if let Some(step) = step(vk, shift) {
        let moved = with_state(|st| {
            let row = places(&st.hits);
            let walk = here(st);
            walk.at = Some(go(&row, walk.at, step)?);
            Some(())
        });
        if moved.is_some() {
            redraw(tray);
        }
        return moved.is_some();
    }
    match vk {
        ffi::VK_RETURN | ffi::VK_SPACE => act(tray, false),
        MENU_KEY => act(tray, true),
        F10 if shift => act(tray, true),
        ffi::VK_ESCAPE => {
            let before = with_state(|st| {
                let before = here(st).before;
                st.walk = None;
                before
            });
            redraw(tray);
            back(before);
        }
        _ => return false,
    }
    true
}

fn back(before: Option<Window>) {
    if let Some(window) = before
        && foreground::window(window.hwnd as HWND) == Some(window)
        // SAFETY: a plain query.
        && unsafe { ffi::IsWindowVisible(window.hwnd as HWND) } != 0
        && !start_menu::is_open()
    {
        // SAFETY: the window that had the keyboard before.
        unsafe {
            ffi::SetForegroundWindow(foreground::keyboard_of(window.hwnd as HWND));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: [BarHit; 6] = [
        BarHit::StartButton,
        BarHit::QuickExplorer,
        BarHit::TaskBtn(0),
        BarHit::ThirdPartyTray(1),
        BarHit::ImeBtn,
        BarHit::ClockBtn,
    ];

    #[test]
    fn everything_stands_from_left_to_right() {
        // The corner is drawn first, from the right.
        let at = |left| RECT {
            left,
            ..RECT::default()
        };
        let hits = [
            (at(900), BarHit::ClockBtn),
            (at(800), BarHit::ImeBtn),
            (at(700), BarHit::ThirdPartyTray(1)),
            (at(0), BarHit::StartButton),
            (at(40), BarHit::QuickExplorer),
            (at(80), BarHit::TaskBtn(0)),
        ];
        assert_eq!(places(&hits), ROW);
    }

    #[test]
    fn each_key_goes_to_its_part_and_again_through_it() {
        let buttons = |at| enter(&ROW, Part::Buttons, at);
        assert_eq!(buttons(None), Some(BarHit::QuickExplorer));
        assert_eq!(
            buttons(Some(BarHit::QuickExplorer)),
            Some(BarHit::TaskBtn(0))
        );
        assert_eq!(
            buttons(Some(BarHit::TaskBtn(0))),
            Some(BarHit::QuickExplorer)
        );
        assert_eq!(buttons(Some(BarHit::ClockBtn)), Some(BarHit::QuickExplorer));
        let corner = |at| enter(&ROW, Part::Corner, at);
        assert_eq!(corner(None), Some(BarHit::ThirdPartyTray(1)));
        assert_eq!(
            corner(Some(BarHit::ClockBtn)),
            Some(BarHit::ThirdPartyTray(1))
        );
        assert_eq!(enter(&[], Part::Corner, None), None);
    }

    #[test]
    fn arrows_go_round() {
        let (first, last) = (BarHit::StartButton, BarHit::ClockBtn);
        let go = |at, step| super::go(&ROW, at, step);
        assert_eq!(go(Some(first), Step::Right), Some(BarHit::QuickExplorer));
        assert_eq!(go(Some(first), Step::Left), Some(last));
        assert_eq!(go(Some(last), Step::Right), Some(first));
        assert_eq!(go(Some(BarHit::TaskBtn(0)), Step::Last), Some(last));
        assert_eq!(go(Some(BarHit::TaskBtn(0)), Step::First), Some(first));
        // Its window was closed.
        assert_eq!(go(Some(BarHit::TaskBtn(7)), Step::Right), Some(first));
        // A menu of the mouse left the keyboard here.
        assert_eq!(go(None, Step::Right), Some(first));
        assert_eq!(go(None, Step::Left), Some(last));
        assert_eq!(super::go(&[], Some(first), Step::Right), None);
    }

    #[test]
    fn shift_turns_tab_around() {
        assert_eq!(step(ffi::VK_TAB, false), Some(Step::Right));
        assert_eq!(step(ffi::VK_TAB, true), Some(Step::Left));
        assert_eq!(step(ffi::VK_LEFT, true), Some(Step::Left));
        assert_eq!(step(ffi::VK_DOWN, true), Some(Step::Right));
        assert_eq!(step(F10, true), None);
    }

    #[test]
    fn the_frame_lies_inside_the_place() {
        let rect = RECT {
            left: 10,
            top: 4,
            right: 50,
            bottom: 40,
        };
        for side in frame(rect, 2) {
            assert!(side.left >= 10 && side.right <= 50 && side.top >= 4 && side.bottom <= 40);
            assert_eq!(side.width().min(side.height()), 2);
        }
    }
}
