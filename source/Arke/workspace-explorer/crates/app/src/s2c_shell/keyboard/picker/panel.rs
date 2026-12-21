//! Owned by the primary taskbar. A no-activate tool window avoids both
//! modal menu loops and activation of the tray or the chosen application.
use super::{View, choose, close, ffi, model::page};
use ffi::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;

const WM_MOUSEACTIVATE: u32 = 0x0021;
const MA_NOACTIVATE: LRESULT = 3;
const WM_NCHITTEST: u32 = 0x0084;
const HTTRANSPARENT: LRESULT = -1;
const WM_NCDESTROY: u32 = 0x0082;

#[derive(Clone)]
struct Frame {
    tray: HWND,
    labels: Rc<[String]>,
    view: View,
    selected: usize,
    first: usize,
    slots: usize,
    width: i32,
    row: i32,
    dpi: i32,
    light: bool,
}
impl Frame {
    fn result(&self) -> bool {
        matches!(self.view, View::Confirmed | View::Unchanged)
    }
    fn rows(&self) -> usize {
        if self.result() {
            1
        } else {
            self.slots.min(self.labels.len() - self.first)
        }
    }
    fn pages(&self) -> bool {
        self.view == View::Menu && self.slots < self.labels.len()
    }
    fn height(&self) -> i32 {
        self.row * (1 + self.rows() as i32 + i32::from(self.pages()))
    }
    fn item(&self, x: i32, y: i32) -> Option<usize> {
        if self.view != View::Menu || !(0..self.width).contains(&x) || y < self.row {
            return None;
        }
        let n = (y / self.row - 1) as usize;
        (n < self.rows()).then_some(self.first + n)
    }
    fn px(&self, scale: i32) -> i32 {
        (scale * self.dpi + 48) / 96
    }
}

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(null_mut()) };
    static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
    static PRESSED: Cell<Option<usize>> = const { Cell::new(None) };
    static HOT: Cell<Option<usize>> = const { Cell::new(None) };
    static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

fn current() -> Option<Frame> {
    FRAME.with(|f| f.try_borrow().ok()?.clone())
}

fn ensure(tray: HWND) -> HWND {
    if !WINDOW.get().is_null() {
        return WINDOW.get();
    }
    let class = ffi::wide("S2CKeyboardLayouts29716");
    // SAFETY: the callback is a function with a static lifetime; the buffers
    // for class and caption stay alive through class registration and creation.
    unsafe {
        let module = ffi::GetModuleHandleW(null());
        if module.is_null() {
            return null_mut();
        }
        if !REGISTERED.get() {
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
            if ffi::RegisterClassExW(&wc) == 0 {
                return null_mut();
            }
            REGISTERED.set(true);
        }
        let hwnd = ffi::CreateWindowExW(
            ffi::WS_EX_TOPMOST | ffi::WS_EX_TOOLWINDOW | ffi::WS_EX_NOACTIVATE,
            class.as_ptr(),
            ffi::wide("键盘布局").as_ptr(),
            ffi::WS_POPUP,
            0,
            0,
            0,
            0,
            tray,
            null_mut(),
            module,
            null_mut(),
        );
        WINDOW.set(hwnd);
        hwnd
    }
}

fn place(frame: Frame) -> bool {
    let hwnd = ensure(frame.tray);
    let mut bar = RECT::default();
    if hwnd.is_null() || unsafe { ffi::GetWindowRect(frame.tray, &raw mut bar) } == 0 {
        return false;
    }
    let pad = frame.px(10);
    let x = (bar.right - pad - frame.width).max(bar.left);
    let y = (bar.top - pad - frame.height()).max(0);
    let (w, h) = (frame.width, frame.height());
    if w <= 0 || h <= 0 || h > bar.top || w > bar.width() {
        return false;
    }
    ffi::set_window_dark_and_round(hwnd, !frame.light, true);
    FRAME.set(Some(frame));
    PRESSED.set(None);
    HOT.set(None);
    // SAFETY: this thread owns both windows and requests no activation.
    unsafe {
        if ffi::SetWindowPos(
            hwnd,
            ffi::HWND_TOPMOST,
            x,
            y,
            w,
            h,
            ffi::SWP_SHOWWINDOW | ffi::SWP_NOACTIVATE,
        ) == 0
        {
            return false;
        }
        ffi::InvalidateRect(hwnd, null(), 0);
    }
    true
}

pub(super) fn show(tray: HWND, labels: &Rc<[String]>, selected: usize, view: View) -> bool {
    if selected >= labels.len() {
        return false;
    }
    if current().is_some_and(|f| {
        f.tray == tray && f.view == view && selected == f.selected && Rc::ptr_eq(labels, &f.labels)
    }) {
        return true;
    }
    let dpi = super::super::super::security_cli::live_window_dpi(tray).clamp(72, 768);
    let mut bar = RECT::default();
    if unsafe { ffi::GetWindowRect(tray, &raw mut bar) } == 0 {
        return false;
    }
    let width = ((356 * dpi + 48) / 96).min(bar.width() - (20 * dpi / 96));
    let row = ((42 * dpi + 48) / 96).max(24);
    let slots = ((bar.top - 20 * dpi / 96) / row - 2).clamp(1, 8) as usize;
    let first = if matches!(view, View::Confirmed | View::Unchanged) {
        selected
    } else {
        page(labels.len(), slots, selected)
    };
    place(Frame {
        tray,
        labels: Rc::clone(labels),
        view,
        selected,
        first,
        slots,
        width,
        row,
        dpi,
        light: ffi::is_light_system_theme(),
    })
}

pub(super) fn inside() -> bool {
    let mut box_ = RECT::default();
    let mut cursor = ffi::POINT::default();
    let h = WINDOW.get();
    !h.is_null()
        && unsafe {
            ffi::GetWindowRect(h, &raw mut box_) != 0 && ffi::GetCursorPos(&raw mut cursor) != 0
        }
        && box_.contains(cursor.x, cursor.y)
}

pub(super) fn hide() {
    if FRAME.take().is_some() && !WINDOW.get().is_null() {
        unsafe {
            ffi::ShowWindow(WINDOW.get(), ffi::SW_HIDE);
        }
    }
    PRESSED.set(None);
    HOT.set(None);
}
pub(super) fn destroy() {
    hide();
    let h = WINDOW.replace(null_mut());
    if !h.is_null() {
        unsafe {
            ffi::DestroyWindow(h);
        }
    }
}

fn turn(mut f: Frame, next: bool) {
    if !f.pages() {
        return;
    }
    if next && f.first + f.slots < f.labels.len() {
        f.first += f.slots;
    } else if !next && f.first > 0 {
        f.first = f.first.saturating_sub(f.slots);
    } else {
        return;
    }
    let tray = f.tray;
    if !place(f) {
        close(tray);
    }
}

fn paint(hwnd: HWND) {
    // SAFETY: BeginPaint and EndPaint are paired. Drawing does not borrow
    // global state and all created fonts are released after restoring the DC.
    let mut ps: ffi::PAINTSTRUCT = unsafe { std::mem::zeroed() };
    let dc = unsafe { ffi::BeginPaint(hwnd, &raw mut ps) };
    if !dc.is_null()
        && let Some(f) = current()
    {
        let (bg, ink, muted, active, hover, accent) = if f.light {
            (
                0xfb_fa_fa, 0x21_1d_19, 0x61_5c_55, 0xf5_e9_da, 0xed_ea_e6, 0x96_50_04,
            )
        } else {
            (
                0x29_26_22, 0xf9_f8_f7, 0xc7_c2_bc, 0x50_3c_2f, 0x39_35_30, 0xff_ce_85,
            )
        };
        let body = ffi::make_font(f.px(14), ffi::FW_NORMAL);
        let head = ffi::make_font(f.px(13), ffi::FW_SEMIBOLD);
        unsafe {
            ffi::SetBkMode(dc, ffi::TRANSPARENT);
        }
        let pad = f.px(16);
        let bounds = RECT {
            left: 0,
            top: 0,
            right: f.width,
            bottom: f.height(),
        };
        ffi::fill_solid(dc, bounds, bg);
        let text = |s: &str, row: i32, left: i32, right: i32, color, font, flags| {
            ffi::draw_text_line(
                dc,
                s,
                RECT {
                    left,
                    top: row * f.row,
                    right,
                    bottom: (row + 1) * f.row,
                },
                color,
                font,
                flags,
            );
        };
        let title = match f.view {
            View::Menu => "键盘布局",
            View::Preview => "松开 Windows 键选择",
            View::Confirmed => "当前键盘",
            View::Unchanged => "未切换，仍在使用",
        };
        text(title, 0, pad, f.width - pad, muted, head, ffi::DT_LEFT);
        let counter = format!("{} / {}", f.selected + 1, f.labels.len());
        text(&counter, 0, pad, f.width - pad, muted, head, ffi::DT_RIGHT);
        for n in 0..f.rows() {
            let idx = f.first + n;
            let row = n as i32 + 1;
            let hot = HOT.get() == Some(idx);
            let selected = idx == f.selected;
            if selected || hot {
                let rc = RECT {
                    left: f.px(6),
                    top: row * f.row + f.px(2),
                    right: f.width - f.px(6),
                    bottom: (row + 1) * f.row - f.px(2),
                };
                ffi::fill_round_rect(dc, rc, f.px(7), if selected { active } else { hover }, None);
            }
            if selected {
                let y = row * f.row + f.row / 2;
                ffi::fill_round_rect(
                    dc,
                    RECT {
                        left: f.px(6),
                        top: y - f.px(9),
                        right: f.px(9),
                        bottom: y + f.px(9),
                    },
                    f.px(3),
                    accent,
                    None,
                );
            }
            text(
                &f.labels[idx],
                row,
                pad,
                f.width - pad,
                if selected { accent } else { ink },
                body,
                ffi::DT_LEFT,
            );
        }
        if f.pages() {
            let r = f.rows() as i32 + 1;
            if f.first > 0 {
                text("上一页", r, pad, f.width / 2, muted, head, ffi::DT_LEFT);
            }
            if f.first + f.rows() < f.labels.len() {
                text(
                    "下一页",
                    r,
                    f.width / 2,
                    f.width - pad,
                    muted,
                    head,
                    ffi::DT_RIGHT,
                );
            }
        }
        unsafe {
            if !head.is_null() {
                ffi::DeleteObject(head);
            }
            if !body.is_null() {
                ffi::DeleteObject(body);
            }
        }
    }
    unsafe {
        ffi::EndPaint(hwnd, &raw const ps);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let x = i32::from(l as i16);
    let y = i32::from((l >> 16) as i16);
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_NCHITTEST if !current().is_some_and(|f| f.view == View::Menu) => HTTRANSPARENT,
        ffi::WM_ERASEBKGND => 1,
        ffi::WM_PAINT => {
            paint(hwnd);
            0
        }
        ffi::WM_MOUSEMOVE => {
            let hot = current().and_then(|f| f.item(x, y));
            if HOT.replace(hot) != hot {
                unsafe {
                    ffi::InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        ffi::WM_LBUTTONDOWN => {
            if let Some(f) = current()
                && f.view == View::Menu
            {
                if f.pages() && y >= (f.rows() as i32 + 1) * f.row {
                    let next = x >= f.width / 2;
                    turn(f, next);
                } else {
                    PRESSED.set(f.item(x, y));
                }
            }
            0
        }
        ffi::WM_LBUTTONUP => {
            if let Some(i) = PRESSED.take()
                && let Some(f) = current()
                && f.item(x, y) == Some(i)
            {
                choose(f.tray, i);
            }
            0
        }
        ffi::WM_MOUSEWHEEL => {
            if let Some(f) = current() {
                turn(f, w & 0x8000_0000 != 0);
            }
            0
        }
        ffi::WM_CLOSE | ffi::WM_RBUTTONDOWN => {
            if let Some(f) = current() {
                close(f.tray);
            }
            0
        }
        WM_NCDESTROY => {
            if WINDOW.get() == hwnd {
                WINDOW.set(null_mut());
                FRAME.set(None);
            }
            unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) }
        }
        _ => unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) },
    }
}
