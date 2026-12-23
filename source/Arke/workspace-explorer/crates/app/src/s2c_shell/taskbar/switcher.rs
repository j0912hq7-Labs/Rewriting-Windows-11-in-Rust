//! The list of windows for Alt+Tab and Win+Tab: a card for each one, with its icon, its title and
//! its live picture, which DWM draws. win32k goes from window to window without any list when no
//! shell has one.
//!
//! The order of the windows, the rows of cards and the place of a picture in its card follow
//! WinRust 954697b6 (plugins/topbar/src/alt_order.rs `switcher_order`, thumbs.rs `grid` and
//! `fit_thumbnail`, switcher.rs), Copyright (c) 2026 Lemxy. MIT license in LICENSE-WinRust-MIT.txt.
//!
//! The list takes the keyboard, so the program in front sees neither the arrow keys nor the
//! release of Alt. Tab comes as a hotkey (`more_keys`), and Alt+Esc too while the list is open:
//! win32k would act on both before any window gets them.
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::rc::Rc;

use s2c_ipc_contract::ThemeTokens;
use windows::Win32::Foundation::{HWND as WinHandle, RECT as WinRect};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::UI::Input::Ime::{HIMC, ImmAssociateContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F4, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetWindowDisplayAffinity, SetWindowTextW,
};
use windows::core::PCWSTR;

use super::super::desktop::{self, spatial_neighbor};
use super::super::ffi::{self, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM, wide};
use super::super::window_cycle::Window;
use super::super::{foreground, start_keys};
use super::bubble::{Face, Font};
use super::picture::Picture;
use super::{TASKBAR, window_icon};

/// A card at full size, and what is around it, for 96 dots per inch.
const CARD: (i32, i32) = (264, 196);
const GAP: i32 = 10;
const EDGE: i32 = 18;
/// The line with the icon and the title.
const HEAD: i32 = 32;
const INSIDE: i32 = 8;
/// Cards are not made smaller than this part of their size, in percent.
const SMALLEST: i32 = 35;

const TIMER: usize = 1;
const TICK_MS: u32 = 30;
const ALT_ESC: usize = 2;

/// The window in front, then the others as they lie, and those that are always on top at the
/// end: they lie before all others however long ago they were used.
fn order<T: Copy + PartialEq>(windows: &[(T, bool)], front: Option<T>) -> Vec<T> {
    let is_front = |window: &T| Some(*window) == front;
    let mut list: Vec<T> = windows.iter().map(|(w, _)| *w).filter(is_front).collect();
    for on_top in [false, true] {
        let tier = windows.iter().filter(|(_, top)| *top == on_top);
        list.extend(tier.map(|(w, _)| *w).filter(|w| !is_front(w)));
    }
    list
}

/// Which card is chosen when the list opens. The window in front is the first one, and nobody
/// wants to go where they are.
fn first_choice(count: usize, front_is_first: bool, back: bool) -> usize {
    match (count, front_is_first, back) {
        (0 | 1, ..) => 0,
        (_, _, true) => count - 1,
        (_, front, false) => usize::from(front),
    }
}

/// Rows of cards that fit into `room`, each row in the middle. Returns their places and the size
/// of all.
fn grid(count: usize, room: (i32, i32), card: (i32, i32), gap: i32) -> (Vec<RECT>, (i32, i32)) {
    let mut percent = 100;
    loop {
        let (w, h) = (
            (card.0 * percent / 100).max(1),
            (card.1 * percent / 100).max(1),
        );
        let length = |cards: usize, one: i32| cards as i32 * (one + gap) - gap;
        let across = usize::try_from((room.0 + gap) / (w + gap)).map_or(1, |fit| fit.max(1));
        let rows = count.div_ceil(across).max(1);
        let columns = count.div_ceil(rows).max(1);
        let size = (length(columns, w), length(rows, h));
        if size.1 > room.1 && percent > SMALLEST {
            percent = percent * 9 / 10;
            continue;
        }
        let places = (0..count)
            .map(|at| {
                let (row, column) = (at / columns, at % columns);
                let in_row = columns.min(count - row * columns);
                let left = (size.0 - length(in_row, w)) / 2 + column as i32 * (w + gap);
                let top = row as i32 * (h + gap);
                RECT {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                }
            })
            .collect();
        return (places, size);
    }
}

/// Where a picture of `size` is in `room`: in the middle, in its own shape, and not larger than
/// it is.
fn fit(room: RECT, size: (i32, i32)) -> Option<RECT> {
    let (w, h) = (i64::from(room.width()), i64::from(room.height()));
    let (own_w, own_h) = (i64::from(size.0), i64::from(size.1));
    if [w, h, own_w, own_h].iter().any(|side| *side <= 0) {
        return None;
    }
    let (w, h) = if own_w <= w && own_h <= h {
        (own_w, own_h)
    } else if own_w * h >= w * own_h {
        (w, (own_h * w / own_w).max(1))
    } else {
        ((own_w * h / own_h).max(1), h)
    };
    let (w, h) = (w as i32, h as i32);
    let left = room.left + (room.width() - w) / 2;
    let top = room.top + (room.height() - h) / 2;
    Some(RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    })
}

/// The live picture of a window. DWM draws it over the list for as long as this is there.
struct Live(isize);

impl Live {
    fn new(list: HWND, window: HWND, room: RECT) -> Option<Self> {
        let mut hidden = 0;
        // SAFETY: queries for a handle that may be stale, and a local number.
        unsafe {
            // Without a surface there is nothing to show, and a protected window is all black.
            if ffi::IsIconic(window) != 0
                || (GetWindowDisplayAffinity(WinHandle(window), &raw mut hidden).is_ok()
                    && hidden != 0)
            {
                return None;
            }
        }
        // SAFETY: the list is a top-level window of this program.
        let live = Self(unsafe { DwmRegisterThumbnail(WinHandle(list), WinHandle(window)) }.ok()?);
        // SAFETY: registered above.
        let size = unsafe { DwmQueryThumbnailSourceSize(live.0) }.ok()?;
        let at = fit(room, (size.cx, size.cy))?;
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
            rcDestination: WinRect {
                left: at.left,
                top: at.top,
                right: at.right,
                bottom: at.bottom,
            },
            fVisible: true.into(),
            ..DWM_THUMBNAIL_PROPERTIES::default()
        };
        // SAFETY: a structure of our own that lives through the call.
        unsafe { DwmUpdateThumbnailProperties(live.0, &raw const properties) }.ok()?;
        Some(live)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // SAFETY: registered in `new`, ended once.
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

struct Card {
    window: Window,
    title: String,
    icon: Option<Rc<Picture>>,
    /// For a card without a picture.
    large: Option<Picture>,
    place: RECT,
    live: Option<Live>,
}

impl Card {
    fn room(&self, face: &Face) -> RECT {
        let inside = face.px(INSIDE);
        RECT {
            left: self.place.left + inside,
            top: self.place.top + face.px(HEAD),
            right: self.place.right - inside,
            bottom: self.place.bottom - inside,
        }
    }
}

struct List {
    hwnd: HWND,
    face: Face,
    cards: Vec<Card>,
    chosen: usize,
    size: (i32, i32),
    /// Open until something is chosen, and not only while Alt is held.
    stays: bool,
    /// The window that was in front.
    before: Option<Window>,
    /// Where the pointer was when the cards came under it. Only one that moves chooses.
    still: Option<(i32, i32)>,
}

thread_local! {
    /// Never borrowed while a window can call back.
    static OPEN: RefCell<Option<List>> = const { RefCell::new(None) };
}

impl Drop for List {
    fn drop(&mut self) {
        // The pictures end before the window they are in.
        self.cards.clear();
        // SAFETY: a window and a hotkey of this thread.
        unsafe {
            ffi::UnregisterHotKey(self.hwnd, ALT_ESC as i32);
            ffi::DestroyWindow(self.hwnd);
        }
    }
}

fn pointer() -> (i32, i32) {
    let mut at = POINT::default();
    // SAFETY: writes a point of our own.
    unsafe {
        ffi::GetCursorPos(&raw mut at);
    }
    (at.x, at.y)
}

pub(super) fn down(key: u32) -> bool {
    // SAFETY: a plain query.
    unsafe { ffi::GetAsyncKeyState(key as i32) < 0 }
}

fn alt_down() -> bool {
    down(VK_MENU.0.into())
}

impl List {
    fn new(
        face: Face,
        cards: Vec<Card>,
        chosen: usize,
        before: Option<Window>,
        stays: bool,
    ) -> Option<Self> {
        let hwnd = window(&cards.get(chosen)?.title)?;
        ffi::set_window_dark_and_round(hwnd, face.dark, true);
        let mut list = Self {
            hwnd,
            face,
            cards,
            chosen,
            size: (0, 0),
            stays,
            before,
            still: Some(pointer()),
        };
        list.lay_out();
        Some(list)
    }

    /// Gives every card its place and its picture. The window follows.
    fn lay_out(&mut self) {
        let mut area = RECT::default();
        // SAFETY: writes one rectangle of our own.
        unsafe {
            ffi::SystemParametersInfoW(ffi::SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        }
        let px = |dip| self.face.px(dip);
        let edge = px(EDGE);
        let room = (
            area.width() * 9 / 10 - 2 * edge,
            area.height() * 9 / 10 - 2 * edge,
        );
        let (places, (w, h)) = grid(self.cards.len(), room, (px(CARD.0), px(CARD.1)), px(GAP));
        self.size = (w + 2 * edge, h + 2 * edge);
        for (card, at) in self.cards.iter_mut().zip(places) {
            card.live = None;
            card.place = RECT {
                left: at.left + edge,
                top: at.top + edge,
                right: at.right + edge,
                bottom: at.bottom + edge,
            };
            let window = card.window.hwnd as HWND;
            card.live = Live::new(self.hwnd, window, card.room(&self.face));
            if card.live.is_none() && card.large.is_none() {
                card.large = window_icon::large(window);
            }
        }
        // SAFETY: only the place and the size of our own window.
        unsafe {
            ffi::SetWindowPos(
                self.hwnd,
                ffi::HWND_TOPMOST,
                area.left + (area.width() - self.size.0) / 2,
                area.top + (area.height() - self.size.1) / 2,
                self.size.0,
                self.size.1,
                ffi::SWP_NOACTIVATE,
            );
        }
    }

    fn card_at(&self, x: i32, y: i32) -> Option<usize> {
        self.cards.iter().position(|card| card.place.contains(x, y))
    }

    fn go(&mut self, to: Move) {
        let count = self.cards.len();
        let centres = || -> Vec<(i32, i32)> {
            let middle = |r: &RECT| (r.left + r.width() / 2, r.top + r.height() / 2);
            self.cards.iter().map(|card| middle(&card.place)).collect()
        };
        self.chosen = match to {
            Move::Next => (self.chosen + 1) % count,
            Move::Back => (self.chosen + count - 1) % count,
            Move::First => 0,
            Move::Last => count - 1,
            Move::Row(way) => {
                spatial_neighbor(&centres(), self.chosen, (0, way)).unwrap_or(self.chosen)
            }
            Move::To(card) => card.min(count - 1),
        };
    }

    fn draw(&self, dc: ffi::HDC) {
        let (face, tokens) = (&self.face, &self.face.tokens);
        let px = |dip| face.px(dip);
        let color = ThemeTokens::to_colorref;
        // SAFETY: the device context of this paint.
        unsafe {
            ffi::SetBkMode(dc, ffi::TRANSPARENT);
        }
        let whole = RECT {
            left: 0,
            top: 0,
            right: self.size.0,
            bottom: self.size.1,
        };
        ffi::fill_solid(dc, whole, color(tokens.overlay));
        let text = Font::text(face);
        for (at, card) in self.cards.iter().enumerate() {
            let place = card.place;
            if at == self.chosen {
                let around = px(3);
                let ring = RECT {
                    left: place.left - around,
                    top: place.top - around,
                    right: place.right + around,
                    bottom: place.bottom + around,
                };
                ffi::fill_round_rect(dc, ring, px(12), color(tokens.accent), None);
                ffi::fill_round_rect(dc, place, px(8), color(tokens.wash_strong), None);
            } else {
                let line = Some(color(tokens.line));
                ffi::fill_round_rect(dc, place, px(8), color(tokens.card), line);
            }
            let (small, head) = (px(16), px(HEAD));
            let mut left = place.left + px(10);
            if let Some(icon) = &card.icon {
                icon.draw(dc, left, place.top + (head - small) / 2, small);
                left += small + px(8);
            }
            let title = RECT {
                left,
                top: place.top,
                right: place.right - px(8),
                bottom: place.top + head,
            };
            let ink = color(tokens.ink);
            ffi::draw_text_line(dc, &card.title, title, ink, text.0, ffi::DT_LEFT);
            if card.live.is_none()
                && let Some(icon) = card.large.as_ref().or(card.icon.as_deref())
            {
                let room = card.room(face);
                let size = px(48).min(room.width()).min(room.height());
                icon.draw(
                    dc,
                    room.left + (room.width() - size) / 2,
                    room.top + (room.height() - size) / 2,
                    size,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Next,
    Back,
    First,
    Last,
    /// To the row above (-1) or below (1).
    Row(i32),
    To(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Go(Move),
    /// To the chosen window.
    Take,
    /// The chosen window is asked to close. The list stays.
    End,
    Leave,
}

/// `held`: the key is down for a while already.
fn act(key: WPARAM, shift: bool, held: bool) -> Option<Act> {
    Some(match key {
        ffi::VK_TAB if shift => Act::Go(Move::Back),
        ffi::VK_TAB | ffi::VK_RIGHT => Act::Go(Move::Next),
        ffi::VK_LEFT => Act::Go(Move::Back),
        ffi::VK_UP => Act::Go(Move::Row(-1)),
        ffi::VK_DOWN => Act::Go(Move::Row(1)),
        ffi::VK_HOME => Act::Go(Move::First),
        ffi::VK_END => Act::Go(Move::Last),
        ffi::VK_RETURN | ffi::VK_SPACE => Act::Take,
        // One window for each press, and not all of them in a row.
        ffi::VK_DELETE if !held => Act::End,
        ffi::VK_ESCAPE => Act::Leave,
        _ => return None,
    })
}

/// The key that opens the list, when it is open already. Win+Tab closes it, as in Windows. While
/// Alt is held it goes on.
const fn again(back: bool, stays: bool, alt: bool) -> Act {
    match (stays && !alt, back) {
        (true, _) => Act::Leave,
        (false, true) => Act::Go(Move::Back),
        (false, false) => Act::Go(Move::Next),
    }
}

/// The windows with a button, in the order of the list, and whether the first is in front.
fn cards(front: HWND) -> (Vec<Card>, bool) {
    let lying: Vec<(HWND, bool)> = super::windows_with_button()
        .into_iter()
        .map(|hwnd| {
            // SAFETY: a query for a handle that may be stale.
            let style = unsafe { ffi::GetWindowLongW(hwnd, ffi::GWL_EXSTYLE) } as u32;
            (hwnd, style & ffi::WS_EX_TOPMOST != 0)
        })
        .collect();
    // A dialog in front has no card. Its window has.
    let front = if lying.iter().any(|(hwnd, _)| *hwnd == front) {
        front
    } else {
        // SAFETY: follows owners, with null for a stale handle.
        unsafe { ffi::GetAncestor(front, GA_ROOTOWNER.0) }
    };
    let list = order(&lying, Some(front));
    let front_is_first = list.first() == Some(&front);
    let cards = TASKBAR.with(|cell| {
        let state = cell.try_borrow().ok()?;
        let st = state.as_ref()?;
        let card = |hwnd: &HWND| {
            let task = st.tasks.iter().find(|task| task.hwnd == *hwnd)?;
            let program = || Picture::copy(st.task_icons.of_program(task.icon_source()));
            Some(Card {
                window: foreground::window(*hwnd)?,
                title: task.title.clone(),
                icon: task.icon.clone().or_else(|| program().map(Rc::new)),
                large: None,
                place: RECT::default(),
                live: None,
            })
        };
        Some(list.iter().filter_map(card).collect())
    });
    (cards.unwrap_or_default(), front_is_first)
}

/// Alt is let go after another key that no program saw. That would open the menu bar of the
/// program in front.
fn not_alone() {
    if alt_down() {
        start_keys::hook::request_foreground();
    }
}

/// Alt+Tab or Win+Tab.
pub(super) fn press(back: bool, stays: bool) {
    if OPEN.with_borrow(Option::is_some) {
        return run(again(back, stays, alt_down()));
    }
    super::sync_task_windows();
    let front = foreground::current();
    let (cards, front_is_first) = cards(front);
    let chosen = first_choice(cards.len(), front_is_first, back);
    log::info!(
        "s2c-keys: list of windows count={} chosen={chosen} stays={stays}",
        cards.len()
    );
    let Some(card) = cards.get(chosen) else {
        return not_alone();
    };
    // A short press: Alt was let go before the list could open.
    if !stays && !alt_down() {
        return take(card.window);
    }
    let Some(face) = super::face() else { return };
    let Some(list) = List::new(face, cards, chosen, foreground::window(front), stays) else {
        return;
    };
    let hwnd = list.hwnd;
    drop(OPEN.replace(Some(list)));
    // SAFETY: our own window, on its thread. Without the hotkey Alt+Esc goes to the next window.
    unsafe {
        ffi::RegisterHotKey(hwnd, ALT_ESC as i32, ffi::MOD_ALT, ffi::VK_ESCAPE as u32);
        ffi::SetTimer(hwnd, TIMER, TICK_MS, null());
        ffi::ShowWindow(hwnd, ffi::SW_SHOW);
        if ffi::SetForegroundWindow(hwnd) == 0 {
            log::warn!("s2c-keys: the list of windows didn't get the keyboard");
        }
    }
}

fn go(to: Move) {
    let shown = OPEN.with_borrow_mut(|open| {
        let list = open.as_mut()?;
        list.go(to);
        let title = list.cards.get(list.chosen)?.title.as_str();
        Some((list.hwnd, wide(title)))
    });
    if let Some((hwnd, title)) = shown {
        // SAFETY: our own window. The text outlives the call. A screen reader says it.
        unsafe {
            let _ = SetWindowTextW(WinHandle(hwnd), PCWSTR(title.as_ptr()));
            ffi::InvalidateRect(hwnd, null(), 0);
        }
    }
}

/// Brings a window to the front.
fn take(window: Window) {
    let hwnd = window.hwnd as HWND;
    if foreground::window(hwnd) != Some(window) {
        return;
    }
    // SAFETY: a query, and a request that Windows grants to the program with the last input.
    unsafe {
        if ffi::IsIconic(hwnd) != 0 {
            foreground::show(hwnd, ffi::SW_RESTORE);
        }
        desktop::lower_desktop();
        ffi::SetForegroundWindow(foreground::keyboard_of(hwnd));
    }
    super::sync_task_windows();
}

/// Closes the list. Another window is in front before it goes, or Windows would look for one.
fn leave(taken: bool) {
    let Some(list) = OPEN.take() else { return };
    let chosen = list.cards.get(list.chosen).map(|card| card.window);
    if let Some(window) = chosen.filter(|_| taken).or(list.before) {
        take(window);
    }
    drop(list);
    not_alone();
}

const CLASS: &str = "S2CWindowList";

pub(super) fn is_list(hwnd: HWND) -> bool {
    foreground::class(hwnd, CLASS)
}

/// The taskbar goes, or something else has the keyboard already.
pub(super) fn close() {
    drop(OPEN.take());
}

fn run(act: Act) {
    match act {
        Act::Go(to) => go(to),
        Act::Take => leave(true),
        Act::Leave => leave(false),
        Act::End => {
            let chosen = OPEN.with_borrow(|open| {
                let list = open.as_ref()?;
                Some(list.cards.get(list.chosen)?.window)
            });
            if let Some(window) = chosen {
                foreground::close(window.hwnd as HWND);
            }
        }
    }
}

fn is_gone(window: Window) -> bool {
    let hwnd = window.hwnd as HWND;
    // SAFETY: a query for a handle that may be stale.
    foreground::window(hwnd) != Some(window) || unsafe { ffi::IsWindowVisible(hwnd) } == 0
}

/// Windows can go while the list is open.
fn tidy() {
    let any = OPEN.with_borrow(|open| {
        let list = open.as_ref()?;
        Some(list.cards.iter().any(|card| is_gone(card.window)))
    });
    if any != Some(true) {
        return;
    }
    // Out of its place, because other windows are asked for their pictures.
    let Some(mut list) = OPEN.take() else { return };
    let before = list.cards[..list.chosen]
        .iter()
        .filter(|card| is_gone(card.window))
        .count();
    list.cards.retain(|card| !is_gone(card.window));
    if list.cards.is_empty() {
        return;
    }
    list.chosen = (list.chosen - before).min(list.cards.len() - 1);
    let (hwnd, chosen) = (list.hwnd, list.chosen);
    list.lay_out();
    drop(OPEN.replace(Some(list)));
    log::info!("s2c-keys: a window of the list has gone, hwnd={hwnd:?}");
    go(Move::To(chosen));
}

fn tick() {
    let waits = OPEN.with_borrow(|open| open.as_ref().is_some_and(|list| !list.stays));
    if waits && !alt_down() {
        leave(true);
    } else {
        tidy();
    }
}

fn moved(x: i32, y: i32) {
    let at = pointer();
    let over = OPEN.with_borrow_mut(|open| {
        let list = open.as_mut()?;
        if list.still == Some(at) {
            return None;
        }
        list.still = None;
        list.card_at(x, y).filter(|card| *card != list.chosen)
    });
    if let Some(card) = over {
        go(Move::To(card));
    }
}

fn paint(hwnd: HWND) {
    // SAFETY: the structure is plain data. Begin and end belong together, and what is made here
    // is given back.
    unsafe {
        let mut ps: ffi::PAINTSTRUCT = std::mem::zeroed();
        let dc = ffi::BeginPaint(hwnd, &raw mut ps);
        if !dc.is_null() {
            OPEN.with_borrow(|open| {
                if let Some(list) = open.as_ref().filter(|list| list.hwnd == hwnd) {
                    let (w, h) = list.size;
                    let memory = ffi::CreateCompatibleDC(dc);
                    let bitmap = ffi::CreateCompatibleBitmap(dc, w, h);
                    let before = ffi::SelectObject(memory, bitmap);
                    list.draw(memory);
                    ffi::BitBlt(dc, 0, 0, w, h, memory, 0, 0, ffi::SRCCOPY);
                    ffi::SelectObject(memory, before);
                    ffi::DeleteObject(bitmap);
                    ffi::DeleteDC(memory);
                }
            });
        }
        ffi::EndPaint(hwnd, &raw const ps);
    }
}

// SAFETY: USER32 calls it for the windows of its class, on their thread.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const WM_SYSCHAR: u32 = 0x0106;
    const WM_MBUTTONUP: u32 = 0x0208;
    let (x, y) = (i32::from(l as i16), i32::from((l >> 16) as i16));
    let choose = || {
        let card = OPEN.with_borrow(|open| open.as_ref()?.card_at(x, y));
        card.inspect(|card| go(Move::To(*card))).is_some()
    };
    let alt = usize::from(VK_MENU.0);
    match msg {
        ffi::WM_PAINT => paint(hwnd),
        ffi::WM_ERASEBKGND => return 1,
        ffi::WM_KEYDOWN | ffi::WM_SYSKEYDOWN => {
            if msg == ffi::WM_SYSKEYDOWN && w == usize::from(VK_F4.0) {
                // SAFETY: passed on from USER32.
                return unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) };
            }
            let held = l & (1 << 30) != 0;
            if let Some(act) = act(w, down(VK_SHIFT.0.into()), held) {
                run(act);
            }
        }
        ffi::WM_KEYUP | ffi::WM_SYSKEYUP => {
            if w == alt {
                tick();
            }
        }
        // The keys above have been used.
        ffi::WM_CHAR | WM_SYSCHAR => {}
        ffi::WM_HOTKEY | ffi::WM_CLOSE => leave(false),
        ffi::WM_TIMER => tick(),
        ffi::WM_MOUSEMOVE => moved(x, y),
        ffi::WM_LBUTTONUP => {
            if choose() {
                leave(true);
            }
        }
        WM_MBUTTONUP => {
            if choose() {
                run(Act::End);
            }
        }
        ffi::WM_MOUSEWHEEL => {
            let up = ((w >> 16) as i16) > 0;
            go(if up { Move::Back } else { Move::Next });
        }
        ffi::WM_ACTIVATE if w & 0xffff == 0 => close(),
        // SAFETY: passed on from USER32.
        _ => return unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

fn window(title: &str) -> Option<HWND> {
    let class = wide(CLASS);
    let title = wide(title);
    // SAFETY: the strings live through these calls and the procedure for good. A second
    // registration of the class fails and leaves the first one, which is the same.
    let hwnd = unsafe {
        let module = ffi::GetModuleHandleW(null());
        let wc = ffi::WNDCLASSEXW {
            cb_size: size_of::<ffi::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(procedure),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: module,
            h_icon: null_mut(),
            h_cursor: ffi::LoadCursorW(null_mut(), 32512usize as *const u16),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: null_mut(),
        };
        ffi::RegisterClassExW(&raw const wc);
        ffi::CreateWindowExW(
            ffi::WS_EX_TOPMOST | ffi::WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return None;
    }
    // SAFETY: letters are no keys of the list, so no input method opens for them.
    unsafe {
        ImmAssociateContext(WinHandle(hwnd), HIMC::default());
    }
    Some(hwnd)
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, HDC, ReleaseDC};

    use super::super::stage;
    use super::*;

    #[test]
    fn the_window_in_front_is_first_and_those_always_on_top_are_last() {
        // As they lie: a clock that is always on top, then a program over two others.
        let lying = [(9, true), (1, false), (2, false), (3, false)];
        assert_eq!(order(&lying, Some(1)), [1, 2, 3, 9]);
        assert_eq!(order(&lying, Some(9)), [9, 1, 2, 3]);
        // The desktop is in front: it is not in the list.
        assert_eq!(order(&lying, Some(7)), [1, 2, 3, 9]);
        assert_eq!(order(&lying, None), [1, 2, 3, 9]);
        assert!(order(&[], Some(1)).is_empty());
    }

    #[test]
    fn the_list_opens_on_the_window_before() {
        assert_eq!(first_choice(4, true, false), 1);
        assert_eq!(first_choice(4, true, true), 3);
        // From the desktop to the program that was used last.
        assert_eq!(first_choice(4, false, false), 0);
        assert_eq!(first_choice(1, true, false), 0);
        assert_eq!(first_choice(1, true, true), 0);
        assert_eq!(first_choice(0, false, true), 0);
    }

    fn touch(a: &RECT, b: &RECT) -> bool {
        a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
    }

    #[test]
    fn cards_stand_in_rows_and_shrink_until_all_are_there() {
        let room = (1400, 700);
        for count in 1..=60 {
            let (places, size) = grid(count, room, CARD, GAP);
            assert_eq!(places.len(), count);
            assert!(size.0 <= room.0 && size.1 <= room.1, "{count}: {size:?}");
            for (at, place) in places.iter().enumerate() {
                assert!(place.left >= 0 && place.right <= size.0, "{count}");
                assert!(place.top >= 0 && place.bottom <= size.1, "{count}");
                assert!(places[..at].iter().all(|other| !touch(place, other)));
            }
        }
        let (places, size) = grid(3, room, CARD, GAP);
        assert_eq!(size, (3 * 264 + 2 * GAP, 196));
        assert_eq!(places[1].left, 264 + GAP);
        // Seven in rows of five and two, or of four and three: the last row in the middle.
        let (places, size) = grid(7, room, CARD, GAP);
        let last = &places[6];
        let first = places.iter().find(|p| p.top == last.top).unwrap();
        assert_eq!(first.left, size.0 - last.right);
        // More than there can be room for: all are there, and the smallest cards go beyond it.
        assert_eq!(grid(5000, room, CARD, GAP).0.len(), 5000);
        assert_eq!(grid(0, room, CARD, GAP).0.len(), 0);
        assert_eq!(grid(2, (0, 0), CARD, GAP).0.len(), 2);
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        let room = RECT {
            left: 10,
            top: 20,
            right: 210,
            bottom: 120,
        };
        let at = |size| fit(room, size).map(|r| (r.left, r.top, r.right, r.bottom));
        // Twice as wide as high, like the room.
        assert_eq!(at((1600, 800)), Some((10, 20, 210, 120)));
        assert_eq!(at((1000, 1000)), Some((60, 20, 160, 120)));
        assert_eq!(at((2000, 200)), Some((10, 60, 210, 80)));
        // A small window is not blown up.
        assert_eq!(at((100, 50)), Some((60, 45, 160, 95)));
        assert_eq!(at((0, 50)), None);
        assert_eq!(at((i32::MAX, 1)), Some((10, 69, 210, 70)));
    }

    #[test]
    fn keys_move_choose_and_leave() {
        let press = |key, shift| act(key, shift, false);
        assert_eq!(press(ffi::VK_TAB, false), Some(Act::Go(Move::Next)));
        assert_eq!(press(ffi::VK_TAB, true), Some(Act::Go(Move::Back)));
        assert_eq!(press(ffi::VK_DOWN, false), Some(Act::Go(Move::Row(1))));
        assert_eq!(press(ffi::VK_RETURN, false), Some(Act::Take));
        assert_eq!(press(ffi::VK_ESCAPE, false), Some(Act::Leave));
        assert_eq!(press(b'A'.into(), false), None);
        // A held key goes on, but it does not close one window after the other.
        assert_eq!(press(ffi::VK_DELETE, false), Some(Act::End));
        assert_eq!(act(ffi::VK_DELETE, false, true), None);
        assert_eq!(act(ffi::VK_RIGHT, false, true), Some(Act::Go(Move::Next)));
    }

    #[test]
    fn the_same_key_goes_on_while_alt_is_held_and_closes_the_list_without_it() {
        // Alt+Tab, with Shift, and Ctrl+Alt+Tab.
        assert_eq!(again(false, false, true), Act::Go(Move::Next));
        assert_eq!(again(true, false, true), Act::Go(Move::Back));
        assert_eq!(again(false, true, true), Act::Go(Move::Next));
        // Win+Tab.
        assert_eq!(again(false, true, false), Act::Leave);
        // Alt was let go in the same moment: the choice is made by the next look at the key.
        assert_eq!(again(false, false, false), Act::Go(Move::Next));
    }

    fn open(titles: &[&str]) -> (HWND, Vec<HWND>) {
        let windows: Vec<HWND> = titles
            .iter()
            .map(|_| stage::window("S2CListTest"))
            .collect();
        let card = |(hwnd, title): (&HWND, &&str)| Card {
            window: foreground::window(*hwnd).unwrap(),
            title: (*title).to_owned(),
            icon: None,
            large: None,
            place: RECT::default(),
            live: None,
        };
        let face = Face {
            dpi: 96,
            dark: true,
            tokens: ThemeTokens::for_mode(true, false),
        };
        // Stays: nobody holds Alt here. It is never shown.
        let cards = windows.iter().zip(titles).map(card).collect();
        let list = List::new(face, cards, 1, None, true).unwrap();
        let hwnd = list.hwnd;
        drop(OPEN.replace(Some(list)));
        (hwnd, windows)
    }

    fn chosen(hwnd: HWND) -> String {
        let mut text = [0u16; 64];
        // SAFETY: a buffer with its length.
        let length = unsafe { ffi::GetWindowTextW(hwnd, text.as_mut_ptr(), 64) };
        String::from_utf16_lossy(&text[..length as usize])
    }

    fn send(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) {
        // SAFETY: a message without pointers to our own window.
        unsafe { ffi::SendMessageW(hwnd, msg, w, l) };
    }

    #[test]
    fn the_list_follows_keys_and_clicks_and_says_what_is_chosen() {
        let (list, windows) = open(&["one", "two", "three"]);
        assert_eq!(chosen(list), "two");
        send(list, ffi::WM_KEYDOWN, ffi::VK_RIGHT, 0);
        assert_eq!(chosen(list), "three");
        send(list, ffi::WM_KEYDOWN, ffi::VK_RIGHT, 0);
        assert_eq!(chosen(list), "one");
        send(list, ffi::WM_KEYDOWN, ffi::VK_LEFT, 0);
        assert_eq!(chosen(list), "three");
        // The windows of this test are hidden, so the first look at them takes all away.
        assert!(windows.iter().all(|hwnd| {
            let window = foreground::window(*hwnd).unwrap();
            is_gone(window)
        }));
        send(list, ffi::WM_KEYDOWN, ffi::VK_ESCAPE, 0);
        assert!(OPEN.with_borrow(Option::is_none));
        // SAFETY: queries for handles, and windows of this thread.
        unsafe {
            assert_eq!(ffi::IsWindow(list), 0);
            for hwnd in windows {
                ffi::DestroyWindow(hwnd);
            }
        }
    }

    #[test]
    fn a_list_without_windows_closes() {
        let (list, windows) = open(&["one", "two"]);
        for hwnd in windows {
            // SAFETY: a window of this thread.
            unsafe { ffi::DestroyWindow(hwnd) };
        }
        send(list, ffi::WM_TIMER, TIMER, 0);
        assert!(OPEN.with_borrow(Option::is_none));
        // SAFETY: a query.
        assert_eq!(unsafe { ffi::IsWindow(list) }, 0);
    }

    #[test]
    fn a_card_is_drawn_with_its_title_and_the_chosen_one_has_a_ring() {
        let (list, windows) = open(&["one", "two"]);
        OPEN.with_borrow(|open| {
            let open = open.as_ref().unwrap();
            assert_eq!(open.hwnd, list);
            let (w, h) = open.size;
            // SAFETY: device contexts and a bitmap of this test, given back at the end.
            unsafe {
                let screen = GetDC(None);
                let dc = ffi::CreateCompatibleDC(screen.0);
                let bitmap = ffi::CreateCompatibleBitmap(screen.0, w, h);
                let before = ffi::SelectObject(dc, bitmap);
                open.draw(dc);
                let tokens = &open.face.tokens;
                let pixel = |x, y| GetPixel(HDC(dc), x, y).0;
                let ring = |card: &Card| pixel(card.place.left - 2, h / 2);
                let accent = ThemeTokens::to_colorref(tokens.accent);
                assert_ne!(ring(&open.cards[0]), accent);
                assert_eq!(ring(&open.cards[1]), accent);
                // The title: some pixels of the first line are not the ground of the card.
                let card = &open.cards[0];
                let ground = ThemeTokens::to_colorref(tokens.card);
                let ink = (card.place.left + 10..card.place.left + 60)
                    .flat_map(|x| (card.place.top + 6..card.place.top + 28).map(move |y| (x, y)))
                    .filter(|(x, y)| pixel(*x, *y) != ground)
                    .count();
                assert!(ink > 10, "{ink}");
                ffi::SelectObject(dc, before);
                ffi::DeleteObject(bitmap);
                ffi::DeleteDC(dc);
                ReleaseDC(None, screen);
            }
        });
        close();
        for hwnd in windows {
            // SAFETY: a window of this thread.
            unsafe { ffi::DestroyWindow(hwnd) };
        }
    }
}
