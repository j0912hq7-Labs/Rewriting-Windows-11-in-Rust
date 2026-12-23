//! Small windows over the taskbar: the name of what the pointer rests on, the messages that
//! programs send with their icon, and the volume while its keys are pressed. None takes the focus.
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;
use windows::Win32::Foundation::HWND as WinHandle;
use windows::Win32::UI::Shell::{
    NIIF_ERROR, NIIF_ICON_MASK, NIIF_INFO, NIIF_WARNING, NIN_BALLOONHIDE, NIN_BALLOONSHOW,
    NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NIN_POPUPCLOSE, NIN_POPUPOPEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MA_NOACTIVATE, SPI_GETMESSAGEDURATION, SetWindowTextW, WM_MOUSEACTIVATE,
};
use windows::core::PCWSTR;

use super::super::ffi::{
    self, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_WORDBREAK, GW_OWNER, HFONT, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM, wide,
};
use super::super::l10n;
use super::picture::Picture;
use super::tray::{Hint, Note, Target};

/// Timers of the taskbar.
pub(super) const REST_TIMER: usize = 404;
pub(super) const NOTE_TIMER: usize = 405;
pub(super) const LEVEL_TIMER: usize = 406;
/// How long the pointer rests before the name appears, as everywhere in Windows.
const REST_MS: u32 = 400;
/// How long the volume stays after the last key.
const LEVEL_MS: u32 = 2000;
const MOST_WAITING: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) dpi: i32,
    pub(super) dark: bool,
    pub(super) tokens: ThemeTokens,
}

impl Face {
    pub(super) const fn px(&self, dip: i32) -> i32 {
        (dip * self.dpi + 48) / 96
    }
}

enum Sign {
    None,
    Info,
    Warning,
    Error,
    Picture(Picture),
    Speaker { level: u32, muted: bool },
}

/// A name has a text alone.
struct Card {
    sign: Sign,
    title: String,
    text: String,
}

/// The sign of a level, in the font of the taskbar's own signs.
const fn speaker(level: u32, muted: bool) -> &'static str {
    match level {
        0 => "\u{E74F}",
        _ if muted => "\u{E74F}",
        1..=33 => "\u{E993}",
        34..=66 => "\u{E994}",
        _ => "\u{E995}",
    }
}

impl Card {
    const fn name(text: String) -> Self {
        Self {
            sign: Sign::None,
            title: String::new(),
            text,
        }
    }

    fn volume(level: u32, muted: bool) -> Self {
        Self {
            sign: Sign::Speaker { level, muted },
            title: String::new(),
            text: level.to_string(),
        }
    }

    /// What a screen reader says about it.
    fn spoken(&self) -> String {
        match self.sign {
            Sign::Speaker { muted, .. } => {
                let what = if muted {
                    "r3t.muted"
                } else {
                    "flyout.vol_master"
                };
                format!("{} {}%", l10n::tr(what), self.text)
            }
            _ => self.text.clone(),
        }
    }

    /// Without a sign of its own a message comes with the icon of its program.
    fn message(note: Note, icon: Option<Picture>) -> Self {
        let kind = note.kind & NIIF_ICON_MASK.0;
        let sign = if kind == NIIF_INFO.0 {
            Sign::Info
        } else if kind == NIIF_WARNING.0 {
            Sign::Warning
        } else if kind == NIIF_ERROR.0 {
            Sign::Error
        } else {
            Picture::copy(note.picture)
                .or(icon)
                .map_or(Sign::None, Sign::Picture)
        };
        Self {
            sign,
            title: note.title,
            text: note.text,
        }
    }
}

/// Where the parts are in the window.
#[derive(Debug, Default)]
struct Places {
    width: i32,
    height: i32,
    sign: RECT,
    title: RECT,
    text: RECT,
    close: RECT,
    bar: RECT,
}

/// Which place of the screen a window has.
#[derive(Clone, Copy)]
enum Spot {
    /// Above something of the taskbar, given on the screen.
    Above(RECT),
    /// Above the clock.
    Corner,
    /// Above the middle of the taskbar.
    Middle,
}

pub(super) struct Font(pub(super) HFONT);

impl Font {
    pub(super) fn text(face: &Face) -> Self {
        Self(ffi::make_font(face.px(12), ffi::FW_NORMAL))
    }

    fn title(face: &Face) -> Self {
        Self(ffi::make_font(face.px(13), ffi::FW_SEMIBOLD))
    }

    fn signs(face: &Face, dip: i32) -> Self {
        Self(ffi::make_icon_font(face.px(dip)))
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: made above and no longer in a device context.
        unsafe {
            ffi::DeleteObject(self.0);
        }
    }
}

/// Lines wrap between words, and within one that is wider than the window.
const WRAPPED: u32 = DT_WORDBREAK | DT_NOPREFIX | 0x2000;

/// Width and height of a text that wraps at `width`.
fn extent(text: &str, font: &Font, width: i32) -> (i32, i32) {
    const ONLY_MEASURE: u32 = 0x400;
    let text = wide(text);
    let mut rect = RECT {
        right: width,
        ..RECT::default()
    };
    // SAFETY: a device context of our own, given back at the end. The text has the given length.
    unsafe {
        let dc = ffi::CreateCompatibleDC(null_mut());
        let before = ffi::SelectObject(dc, font.0);
        let length = text.len() as i32 - 1;
        ffi::DrawTextW(
            dc,
            text.as_ptr(),
            length,
            &raw mut rect,
            WRAPPED | ONLY_MEASURE,
        );
        ffi::SelectObject(dc, before);
        ffi::DeleteDC(dc);
    }
    (rect.width(), rect.height())
}

/// The width of a text in one line.
pub(super) fn width(text: &str, face: &Face) -> i32 {
    extent(text, &Font::text(face), i32::from(i16::MAX)).0
}

fn name_places(card: &Card, face: &Face) -> Places {
    let (side, above) = (face.px(9), face.px(6));
    let (w, h) = extent(&card.text, &Font::text(face), face.px(320));
    let (w, h) = (w.min(face.px(320)), h.min(face.px(200)));
    Places {
        width: w + 2 * side,
        height: h + 2 * above,
        text: RECT {
            left: side,
            top: above,
            right: side + w,
            bottom: above + h,
        },
        ..Places::default()
    }
}

fn message_places(card: &Card, face: &Face) -> Places {
    let px = |dip| face.px(dip);
    let (width, pad) = (px(340), px(14));
    let close = RECT {
        left: width - px(32),
        top: px(8),
        right: width - px(8),
        bottom: px(32),
    };
    let sign = RECT {
        left: pad,
        top: pad,
        right: pad + px(24),
        bottom: pad + px(24),
    };
    let left = if matches!(card.sign, Sign::None) {
        pad
    } else {
        sign.right + px(12)
    };
    let title = RECT {
        left,
        top: pad - px(2),
        right: close.left - px(4),
        bottom: if card.title.is_empty() {
            pad - px(2)
        } else {
            pad + px(18)
        },
    };
    // Without a title the text lies beside the cross.
    let (top, right) = if card.title.is_empty() {
        (pad, close.left - px(4))
    } else {
        (title.bottom + px(4), width - pad)
    };
    let (_, height) = extent(&card.text, &Font::text(face), right - left);
    let text = RECT {
        left,
        top,
        right,
        bottom: top + height.min(px(180)),
    };
    let height = text.bottom.max(if left == pad { 0 } else { sign.bottom }) + pad;
    Places {
        width,
        height,
        sign,
        title,
        text,
        close,
        ..Places::default()
    }
}

fn volume_places(face: &Face) -> Places {
    let px = |dip| face.px(dip);
    let (width, height, side) = (px(216), px(44), px(14));
    let middle = |tall: i32, left: i32, right: i32| RECT {
        left,
        top: (height - px(tall)) / 2,
        right,
        bottom: (height - px(tall)) / 2 + px(tall),
    };
    let sign = middle(22, side, side + px(22));
    let text = middle(20, width - side - px(28), width - side);
    Places {
        width,
        height,
        bar: middle(4, sign.right + px(12), text.left - px(10)),
        sign,
        text,
        ..Places::default()
    }
}

struct Bubble {
    hwnd: HWND,
    face: Face,
    card: Card,
    places: Places,
}

impl Bubble {
    fn open(tray: HWND, card: Card, face: Face, spot: Spot) -> Option<Self> {
        let places = match spot {
            Spot::Above(_) => name_places(&card, &face),
            Spot::Corner => message_places(&card, &face),
            Spot::Middle => volume_places(&face),
        };
        let mut bar = RECT::default();
        // SAFETY: our own window and a rectangle of our own.
        if unsafe { ffi::GetWindowRect(tray, &raw mut bar) } == 0 {
            return None;
        }
        let gap = face.px(match spot {
            Spot::Above(_) => 6,
            Spot::Corner | Spot::Middle => 12,
        });
        let last = (bar.right - gap - places.width).max(bar.left);
        let x = match spot {
            Spot::Above(item) => (item.left + (item.width() - places.width) / 2)
                .clamp((bar.left + gap).min(last), last),
            Spot::Corner => last,
            Spot::Middle => bar.left + (bar.width() - places.width) / 2,
        };
        let hwnd = window(tray, &card.spoken())?;
        ffi::set_window_dark_and_round(hwnd, face.dark, true);
        // SAFETY: the window made above, on its thread. It is not activated.
        unsafe {
            ffi::SetWindowPos(
                hwnd,
                ffi::HWND_TOPMOST,
                x,
                (bar.top - gap - places.height).max(0),
                places.width,
                places.height,
                ffi::SWP_SHOWWINDOW | ffi::SWP_NOACTIVATE,
            );
        }
        Some(Self {
            hwnd,
            face,
            card,
            places,
        })
    }

    fn draw(&self, dc: ffi::HDC) {
        let (face, places, tokens) = (&self.face, &self.places, &self.face.tokens);
        let color = ThemeTokens::to_colorref;
        let whole = RECT {
            left: 0,
            top: 0,
            right: places.width,
            bottom: places.height,
        };
        // SAFETY: the device context of this paint.
        unsafe {
            ffi::SetBkMode(dc, ffi::TRANSPARENT);
        }
        ffi::fill_solid(dc, whole, color(tokens.overlay));
        let is_message = places.close.width() > 0;
        let glyph = |text, rgb| {
            let font = Font::signs(face, 22);
            ffi::draw_text_line(dc, text, places.sign, color(rgb), font.0, DT_CENTER);
        };
        match &self.card.sign {
            Sign::None => {}
            Sign::Info => glyph("\u{E946}", tokens.accent),
            Sign::Warning => glyph("\u{E7BA}", tokens.io),
            Sign::Error => glyph("\u{EA39}", tokens.danger),
            Sign::Speaker { level, muted } => {
                let font = Font::signs(face, 16);
                let sign = speaker(*level, *muted);
                ffi::draw_text_line(dc, sign, places.sign, color(tokens.ink), font.0, DT_CENTER);
                let bar = places.bar;
                let full = RECT {
                    right: bar.left + bar.width() * (*level).min(100).cast_signed() / 100,
                    ..bar
                };
                ffi::fill_solid(dc, bar, color(tokens.wash_strong));
                let fill = if *muted { tokens.ink3 } else { tokens.accent };
                ffi::fill_solid(dc, full, color(fill));
            }
            Sign::Picture(picture) => {
                let RECT { left, top, .. } = places.sign;
                let size = places.sign.width();
                // SAFETY: the icon belongs to this card.
                unsafe {
                    ffi::DrawIconEx(
                        dc,
                        left,
                        top,
                        picture.icon(),
                        size,
                        size,
                        0,
                        null_mut(),
                        ffi::DI_NORMAL,
                    );
                }
            }
        }
        if !self.card.title.is_empty() {
            let font = Font::title(face);
            let ink = color(tokens.ink);
            ffi::draw_text_line(dc, &self.card.title, places.title, ink, font.0, DT_LEFT);
        }
        if is_message {
            let font = Font::signs(face, 10);
            ffi::draw_text_line(
                dc,
                "\u{E711}",
                places.close,
                color(tokens.ink2),
                font.0,
                DT_CENTER,
            );
        }
        let ink = color(if self.card.title.is_empty() {
            tokens.ink
        } else {
            tokens.ink2
        });
        let font = Font::text(face);
        ffi::draw_text_wrapped(dc, &self.card.text, places.text, ink, font.0, WRAPPED);
    }
}

impl Drop for Bubble {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread. It can be gone with its owner.
        unsafe {
            ffi::DestroyWindow(self.hwnd);
        }
    }
}

fn window(tray: HWND, text: &str) -> Option<HWND> {
    let class = wide("S2CTaskbarBubble");
    let text = wide(text);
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
            ffi::WS_EX_TOPMOST | ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_NOACTIVATE,
            class.as_ptr(),
            text.as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            0,
            0,
            tray,
            null_mut(),
            module,
            null_mut(),
        )
    };
    (!hwnd.is_null()).then_some(hwnd)
}

thread_local! {
    static NAME: RefCell<Option<Bubble>> = const { RefCell::new(None) };
    /// The program shows something of its own while the pointer is on its icon.
    static OWN: Cell<Option<Target>> = const { Cell::new(None) };
    static MESSAGE: RefCell<Option<(Bubble, Target)>> = const { RefCell::new(None) };
    static WAITING: RefCell<Waiting<Card>> = const { RefCell::new(Waiting(VecDeque::new())) };
    static LEVEL: RefCell<Option<Bubble>> = const { RefCell::new(None) };
}

/// Messages come one after the other.
struct Waiting<T>(VecDeque<(T, Target)>);

impl<T> Waiting<T> {
    /// One message of an icon is enough: the newest.
    fn put(&mut self, card: T, from: Target) {
        self.withdraw(from);
        if self.0.len() == MOST_WAITING {
            self.0.pop_front();
        }
        self.0.push_back((card, from));
    }

    fn withdraw(&mut self, from: Target) {
        self.0.retain(|(_, other)| other.who != from.who);
    }
}

fn pointer() -> POINT {
    let mut at = POINT::default();
    // SAFETY: writes a point of our own.
    unsafe {
        ffi::GetCursorPos(&raw mut at);
    }
    at
}

fn close_name() {
    drop(NAME.take());
    if let Some(program) = OWN.take() {
        program.tell(NIN_POPUPCLOSE, pointer());
    }
}

/// The pointer came to something else, or a button was pressed.
pub(super) fn moved(tray: HWND, over_something: bool) {
    close_name();
    // SAFETY: a timer of our own window.
    unsafe {
        if over_something {
            ffi::SetTimer(tray, REST_TIMER, REST_MS, null());
        } else {
            ffi::KillTimer(tray, REST_TIMER);
        }
    }
}

/// The pointer rests.
pub(super) fn rested(tray: HWND) {
    // SAFETY: a timer of our own window.
    unsafe {
        ffi::KillTimer(tray, REST_TIMER);
    }
    let Some((hint, mut item, face)) = super::hint_under_pointer() else {
        return;
    };
    match hint {
        Hint::Own(program) => {
            OWN.set(Some(program));
            program.tell(NIN_POPUPOPEN, pointer());
        }
        Hint::Text(text) => {
            let mut corner = POINT::default();
            // SAFETY: our own window.
            unsafe {
                ffi::ClientToScreen(tray, &raw mut corner);
            }
            item.left += corner.x;
            item.right += corner.x;
            NAME.set(Bubble::open(
                tray,
                Card::name(text),
                face,
                Spot::Above(item),
            ));
        }
    }
}

/// A program changed the text of its icon, perhaps while it is shown.
pub(super) fn text_changed(tray: HWND) {
    let shown = NAME.with_borrow(|name| name.as_ref().map(|name| name.card.text.clone()));
    if let Some(shown) = shown
        && super::hint_under_pointer().is_some_and(|(hint, ..)| hint != Hint::Text(shown))
    {
        close_name();
        rested(tray);
    }
}

/// `NIF_INFO`. An empty text takes the message back.
pub(super) fn message(
    tray: HWND,
    from: Target,
    note: Note,
    icon: Option<Picture>,
    now_or_never: bool,
) {
    let (busy, own) = MESSAGE.with_borrow(|shown| {
        let who = shown.as_ref().map(|(_, other)| other.who);
        (who.is_some(), who == Some(from.who))
    });
    if note.text.trim().is_empty() {
        withdraw(tray, from);
        return;
    }
    if now_or_never && ((busy && !own) || super::fullscreen::active()) {
        return;
    }
    WAITING.with_borrow_mut(|waiting| waiting.put(Card::message(note, icon), from));
    if own {
        close_message(tray, NIN_BALLOONHIDE);
    }
    next(tray);
}

/// The icon is gone, or its program took the message back.
pub(super) fn withdraw(tray: HWND, from: Target) {
    WAITING.with_borrow_mut(|waiting| waiting.withdraw(from));
    let own = MESSAGE.with_borrow(|shown| shown.as_ref().is_some_and(|(_, o)| o.who == from.who));
    if own {
        close_message(tray, NIN_BALLOONHIDE);
        next(tray);
    }
}

/// How long the user wants to see a message.
fn duration_ms() -> u32 {
    let mut seconds = 5u32;
    // SAFETY: writes one local integer.
    unsafe {
        ffi::SystemParametersInfoW(SPI_GETMESSAGEDURATION.0, 0, (&raw mut seconds).cast(), 0);
    }
    seconds.clamp(5, 300) * 1000
}

/// Shows the next message when there is none and nobody watches a film.
pub(super) fn next(tray: HWND) {
    if MESSAGE.with_borrow(Option::is_some) || super::fullscreen::active() {
        return;
    }
    // Looked at first: without the colours the message goes on waiting.
    let Some(face) = super::face() else {
        return;
    };
    let Some((card, from)) = WAITING.with_borrow_mut(|waiting| waiting.0.pop_front()) else {
        return;
    };
    if let Some(bubble) = Bubble::open(tray, card, face, Spot::Corner) {
        MESSAGE.set(Some((bubble, from)));
        // SAFETY: a timer of our own window.
        unsafe {
            ffi::SetTimer(tray, NOTE_TIMER, duration_ms(), null());
        }
        from.tell(NIN_BALLOONSHOW, pointer());
    }
}

fn close_message(tray: HWND, event: u32) {
    if let Some((bubble, from)) = MESSAGE.take() {
        // SAFETY: a timer of our own window.
        unsafe {
            ffi::KillTimer(tray, NOTE_TIMER);
        }
        drop(bubble);
        from.tell(event, pointer());
    }
}

/// The time of a message is over, unless the pointer is on it.
pub(super) fn time_over(tray: HWND) {
    let mut place = RECT::default();
    let at = pointer();
    let reading = MESSAGE.with_borrow(|shown| {
        shown.as_ref().is_some_and(|(bubble, _)| {
            // SAFETY: our own window and a rectangle of our own.
            let known = unsafe { ffi::GetWindowRect(bubble.hwnd, &raw mut place) };
            known != 0 && place.contains(at.x, at.y)
        })
    });
    if !reading {
        close_message(tray, NIN_BALLOONTIMEOUT);
        next(tray);
    }
}

/// A key changed the volume. This is over a film too, as in Windows.
pub(super) fn volume(tray: HWND, level: u32, muted: bool) {
    let card = Card::volume(level, muted);
    // Drawn again in the same window while the key is held.
    let shown = LEVEL.with_borrow_mut(|shown| {
        let bubble = shown.as_mut()?;
        bubble.card = card;
        Some((bubble.hwnd, wide(&bubble.card.spoken())))
    });
    if let Some((hwnd, spoken)) = shown {
        // SAFETY: our own window. The text outlives the call.
        unsafe {
            let _ = SetWindowTextW(WinHandle(hwnd), PCWSTR(spoken.as_ptr()));
            ffi::InvalidateRect(hwnd, null(), 0);
        }
    } else if let Some(face) = super::face() {
        LEVEL.set(Bubble::open(
            tray,
            Card::volume(level, muted),
            face,
            Spot::Middle,
        ));
    }
    // SAFETY: a timer of our own window. Set again, it starts over.
    unsafe {
        ffi::SetTimer(tray, LEVEL_TIMER, LEVEL_MS, null());
    }
}

pub(super) fn close_volume(tray: HWND) {
    // SAFETY: a timer of our own window.
    unsafe {
        ffi::KillTimer(tray, LEVEL_TIMER);
    }
    drop(LEVEL.take());
}

/// The taskbar goes.
pub(super) fn close_all() {
    drop(LEVEL.take());
    drop(NAME.take());
    OWN.set(None);
    drop(MESSAGE.take());
    WAITING.with_borrow_mut(|waiting| waiting.0.clear());
}

fn paint(hwnd: HWND) {
    // SAFETY: the structure is plain data. Begin and end belong together.
    unsafe {
        let mut ps: ffi::PAINTSTRUCT = std::mem::zeroed();
        let dc = ffi::BeginPaint(hwnd, &raw mut ps);
        if !dc.is_null() {
            let draw = |bubble: &Bubble| {
                if bubble.hwnd == hwnd {
                    bubble.draw(dc);
                }
            };
            NAME.with_borrow(|name| name.iter().for_each(draw));
            MESSAGE.with_borrow(|shown| shown.iter().for_each(|(bubble, _)| draw(bubble)));
            LEVEL.with_borrow(|shown| shown.iter().for_each(draw));
        }
        ffi::EndPaint(hwnd, &raw const ps);
    }
}

/// A click on a message opens what it is about. The cross and the right button only close it.
fn clicked(hwnd: HWND, msg: u32, l: LPARAM) {
    let (x, y) = (i32::from(l as i16), i32::from((l >> 16) as i16));
    let choice = MESSAGE.with_borrow(|shown| {
        let (bubble, from) = shown.as_ref().filter(|(bubble, _)| bubble.hwnd == hwnd)?;
        let opens = msg == ffi::WM_LBUTTONUP && !bubble.places.close.contains(x, y);
        Some((*from, opens))
    });
    if let Some((from, opens)) = choice {
        // SAFETY: our own window.
        let tray = unsafe { ffi::GetWindow(hwnd, GW_OWNER) };
        if opens {
            from.may_come_forward();
        }
        close_message(
            tray,
            if opens {
                NIN_BALLOONUSERCLICK
            } else {
                NIN_BALLOONTIMEOUT
            },
        );
        next(tray);
    }
}

// SAFETY: the procedure of the windows above. They belong to the thread of the taskbar.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        ffi::WM_ERASEBKGND => 1,
        ffi::WM_PAINT => {
            paint(hwnd);
            0
        }
        ffi::WM_LBUTTONUP | ffi::WM_RBUTTONUP => {
            clicked(hwnd, msg, l);
            0
        }
        // SAFETY: the parameters go on as they came from USER32.
        _ => unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(dpi: i32) -> Face {
        Face {
            dpi,
            dark: true,
            tokens: ThemeTokens::DARK_ARGUS,
        }
    }

    fn inside(part: &RECT, places: &Places) -> bool {
        part.left >= 0
            && part.top >= 0
            && part.right <= places.width
            && part.bottom <= places.height
            && part.left < part.right
            && part.top < part.bottom
    }

    fn apart(a: &RECT, b: &RECT) -> bool {
        a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top
    }

    #[test]
    fn a_name_is_as_wide_as_its_text_and_wraps_when_it_is_long() {
        for dpi in [96, 144, 192] {
            let face = face(dpi);
            let places = |text: &str| name_places(&Card::name(text.to_owned()), &face);
            let short = places("微信");
            assert!(inside(&short.text, &short), "{short:?}");
            assert!(short.width < face.px(60));
            let two = places("下载 40%\r\n剩余 2 分钟");
            assert!(two.text.height() >= 2 * short.text.height());
            for long in ["很长的标题".repeat(40), "a".repeat(120)] {
                let long = places(&long);
                assert!(inside(&long.text, &long));
                assert!(long.width <= face.px(320) + 2 * face.px(9), "{long:?}");
                assert!(long.text.height() >= 2 * short.text.height());
            }
            assert!(places(&"行\n".repeat(60)).height <= face.px(212));
            assert!(width("微信", &face) < width("微信 微信", &face));
        }
    }

    #[test]
    fn the_parts_of_a_message_do_not_lie_on_each_other() {
        for dpi in [96, 120, 144, 192] {
            let face = face(dpi);
            for text in ["完成".to_owned(), "一条很长的消息，".repeat(30)] {
                for title in ["", "标题"] {
                    for sign in [Sign::None, Sign::Warning] {
                        let has_sign = !matches!(sign, Sign::None);
                        let card = Card {
                            sign,
                            title: title.to_owned(),
                            text: text.clone(),
                        };
                        let places = message_places(&card, &face);
                        assert!(inside(&places.text, &places), "{places:?}");
                        assert!(inside(&places.close, &places) || !has_sign, "{places:?}");
                        assert!(apart(&places.text, &places.close), "{places:?}");
                        assert!(apart(&places.title, &places.close));
                        if has_sign {
                            assert!(inside(&places.sign, &places));
                            assert!(apart(&places.text, &places.sign));
                            assert!(apart(&places.title, &places.sign));
                        }
                        if !title.is_empty() {
                            assert!(inside(&places.title, &places));
                            assert!(apart(&places.title, &places.text));
                        }
                        assert!(places.height <= face.px(260));
                    }
                }
            }
        }
    }

    #[test]
    fn the_volume_has_a_sign_a_bar_and_a_number() {
        for dpi in [96, 120, 144, 192] {
            let places = volume_places(&face(dpi));
            for part in [&places.sign, &places.bar, &places.text] {
                assert!(inside(part, &places), "{places:?}");
            }
            assert!(apart(&places.sign, &places.bar) && apart(&places.bar, &places.text));
            let font = Font::text(&face(dpi));
            assert!(extent("100", &font, 1000).0 <= places.text.width());
        }
        assert_eq!(speaker(0, false), speaker(60, true));
        assert_ne!(speaker(20, false), speaker(60, false));
        assert_ne!(speaker(60, false), speaker(90, false));
        assert!(Card::volume(34, false).spoken().ends_with(" 34%"));
        assert_ne!(
            Card::volume(34, true).spoken(),
            Card::volume(34, false).spoken()
        );
    }

    #[test]
    fn a_message_waits_once_for_each_icon_and_the_oldest_goes_when_there_are_too_many() {
        let from = |id| Target::sample(id);
        let mut waiting = Waiting(VecDeque::new());
        for id in 0..MOST_WAITING as u32 + 2 {
            waiting.put(id, from(id));
        }
        assert_eq!(waiting.0.len(), MOST_WAITING);
        assert_eq!(waiting.0[0].0, 2);
        waiting.put(99, from(4));
        assert_eq!(waiting.0.len(), MOST_WAITING);
        assert_eq!(waiting.0.back().unwrap().0, 99);
        assert!(!waiting.0.iter().any(|(card, _)| *card == 4));
        waiting.withdraw(from(4));
        waiting.withdraw(from(4));
        assert_eq!(waiting.0.len(), MOST_WAITING - 1);
    }

    #[test]
    fn the_sign_follows_the_kind_of_a_message() {
        let sign = |kind| {
            let note = Note {
                title: String::new(),
                text: "a".into(),
                kind,
                picture: null_mut(),
            };
            Card::message(note, None).sign
        };
        assert!(matches!(sign(1), Sign::Info));
        assert!(matches!(sign(2 | 0x10), Sign::Warning), "without a sound");
        assert!(matches!(sign(3 | 0x20), Sign::Error), "with a large icon");
        for kind in [0, 4, 0x80] {
            assert!(
                matches!(sign(kind), Sign::None),
                "there is no picture to show"
            );
        }
    }
}
