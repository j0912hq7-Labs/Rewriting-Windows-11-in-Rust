//! Let Windows own the full scrollbar, including capture, DPI, touch and cancellation.
use super::{ffi::HWND, fm_recovery::Scroll};

pub(super) const WS_VSCROLL: u32 = 0x0020_0000;
pub(super) const WM_VSCROLL: u32 = 0x0115;
const SB_VERT: i32 = 1;
const SIF_RANGE: u32 = 1;
const SIF_PAGE: u32 = 2;
const SIF_POS: u32 = 4;
const SIF_DISABLENOSCROLL: u32 = 8;
const SIF_TRACKPOS: u32 = 0x10;

#[repr(C)]
#[derive(Default)]
struct ScrollInfo {
    size: u32,
    mask: u32,
    min: i32,
    max: i32,
    page: u32,
    pos: i32,
    track: i32,
}
const _: () = assert!(std::mem::size_of::<ScrollInfo>() == 28);

#[link(name = "user32")]
unsafe extern "system" {
    fn SetScrollInfo(hwnd: HWND, bar: i32, info: *const ScrollInfo, redraw: i32) -> i32;
    fn GetScrollInfo(hwnd: HWND, bar: i32, info: *mut ScrollInfo) -> i32;
}

pub(super) fn sync(hwnd: HWND, scroll: Scroll) {
    let info = ScrollInfo {
        size: std::mem::size_of::<ScrollInfo>() as u32,
        mask: SIF_RANGE | SIF_PAGE | SIF_POS | SIF_DISABLENOSCROLL,
        min: 0,
        max: scroll.last(),
        page: scroll.page as u32,
        pos: scroll.pos,
        track: 0,
    };
    // SAFETY: the caller has released the browser borrow and owns the window.
    unsafe { let _ = SetScrollInfo(hwnd, SB_VERT, &raw const info, 1); }
}

pub(super) fn track(hwnd: HWND, command: u16) -> Option<i32> {
    if !matches!(command, 4 | 5) { return None; }
    let mut info = ScrollInfo {
        size: std::mem::size_of::<ScrollInfo>() as u32,
        mask: SIF_TRACKPOS,
        ..ScrollInfo::default()
    };
    // SAFETY: synchronous query for this window's own non-client scrollbar.
    let ok = unsafe { GetScrollInfo(hwnd, SB_VERT, &raw mut info) };
    (ok != 0).then_some(info.track)
}
