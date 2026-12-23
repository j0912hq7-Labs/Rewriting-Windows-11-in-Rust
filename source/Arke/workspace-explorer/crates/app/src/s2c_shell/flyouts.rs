//! Built-in 1:1 `Arke` + `Argus` Bottom-Right Shell Flyouts:
//! - Calendar & Live Seconds Clock (`ShowClockInNotificationCenter = 1`)
//! - Core Audio volume, mute and output device (`flyouts/audio.rs`)
//! - Bluetooth Radio & Paired Devices Quick Panel (`flyouts/bluetooth.rs`)
//! - Win7-style Network / Wi-Fi list (`net_flyout.rs`; dynamic `wlanapi.dll`, all calls off-thread)

#![allow(non_snake_case, non_camel_case_types)]

mod audio;
mod bluetooth;

use std::cell::RefCell;
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;

use super::ffi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    CreateWindowExW, DT_CENTER, DT_LEFT, DT_RIGHT, DefWindowProcW, DeleteDC, DeleteObject,
    DestroyWindow, EndPaint, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, FillRect, GetClientRect,
    GetLocalTime, GetModuleHandleW, HWND, HWND_TOPMOST, InvalidateRect, IsWindow, IsWindowVisible,
    KillTimer, LPARAM, LRESULT, LineTo, LoadCursorW, MoveToEx, PAINTSTRUCT, PS_SOLID, RECT,
    RegisterClassExW, ReleaseCapture, SPI_GETWORKAREA, SRCCOPY, SW_HIDE, SW_SHOWNORMAL,
    SWP_SHOWWINDOW, SYSTEMTIME, SelectObject, SetBkMode, SetCapture, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TRANSPARENT, UpdateWindow, VK_ESCAPE,
    WM_ACTIVATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSELEAVE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WNDCLASSEXW, WPARAM, WS_CLIPCHILDREN,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, draw_text_line, fill_round_rect,
    is_light_system_theme, make_font, make_icon_font, set_window_dark_and_round, shell_launch,
    track_mouse_leave, wide,
};
use super::l10n;
use super::net_flyout::{self, NetHit};
use super::taskbar_pins::launch_async;
use audio::{Change, Sound};
use bluetooth::Bluetooth;

const TIMER_CLOCK: usize = 201;
const WM_CTLCOLOREDIT: u32 = 0x0133;
const WM_CAPTURECHANGED: u32 = 0x0215;
const ERROR_RED: u32 = 0x0030_30D0; // COLORREF RGB(208, 48, 48)
/// A row of the volume flyout's list of output devices.
const OUTPUT_DIP: i32 = 30;
const MAX_OUTPUTS: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlyoutKind {
    Calendar,
    Volume,
    Bluetooth,
    Battery,
    Network,
}

/// Logical size (DIP) of each flyout.
pub const fn flyout_size_dip(kind: FlyoutKind) -> (i32, i32) {
    match kind {
        FlyoutKind::Calendar => (316, 332),
        // Taller with a choice of output devices.
        FlyoutKind::Volume => (316, 128),
        FlyoutKind::Bluetooth => (316, 260),
        FlyoutKind::Battery => (316, 178),
        FlyoutKind::Network => (332, 400),
    }
}

/// Screen rectangle of a flyout: bottom-right of the work area (8 DIP margin), clamped inside it.
/// `outputs`: the devices the volume flyout lists.
pub fn flyout_geometry(kind: FlyoutKind, outputs: usize, dpi: i32, work: Option<RECT>) -> RECT {
    let (w_dip, h_dip) = flyout_size_dip(kind);
    let h_dip = if kind == FlyoutKind::Volume {
        h_dip + outputs as i32 * OUTPUT_DIP
    } else {
        h_dip
    };
    let Some(wa) = work else {
        return RECT {
            left: 600,
            top: 300,
            right: 600 + s(dpi, w_dip),
            bottom: 300 + s(dpi, h_dip),
        };
    };
    if kind == FlyoutKind::Network {
        return net_flyout::flyout_rect(wa, dpi);
    }
    let w = s(dpi, w_dip);
    let h = s(dpi, h_dip);
    let right = wa.right - s(dpi, 8);
    let bottom = wa.bottom - s(dpi, 8);
    RECT { left: (right - w).max(wa.left), top: (bottom - h).max(wa.top), right, bottom }
}

fn current_work_area() -> Option<RECT> {
    let mut wa = RECT::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut wa).cast(), 0) };
    (ok != 0).then_some(wa)
}

/// Whether the flyout of `kind` is currently visible.
pub fn is_open(kind: FlyoutKind) -> bool {
    FLYOUT.with(|c| {
        c.try_borrow().is_ok_and(|b| {
            b.as_ref().is_some_and(|st| {
                st.kind == kind && !st.hwnd.is_null() && unsafe { IsWindowVisible(st.hwnd) != 0 }
            })
        })
    })
}

/// The window of these panels.
pub(super) fn is_panel(hwnd: HWND) -> bool {
    !hwnd.is_null()
        && FLYOUT.with(|c| {
            c.try_borrow()
                .is_ok_and(|b| b.as_ref().is_some_and(|st| st.hwnd == hwnd))
        })
}

#[derive(Clone, Copy)]
enum FlyoutHit {
    PrevMonth,
    NextMonth,
    VolumeBar(RECT),
    ToggleMute,
    Output(usize),
    OpenSoundSettings,
    OpenSoundCpl,
    OpenBluetoothSettings,
    OpenBluetoothCpl,
    RefreshBt,
    CyclePowerPlan,
    OpenPowerSettings,
    Net(NetHit),
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SYSTEM_POWER_STATUS {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemPowerStatus(status: *mut SYSTEM_POWER_STATUS) -> i32;
}

/// Returns `Some((percent 0..=100, charging_or_ac))` when a real battery is present
/// (`BatteryFlag != 128 && BatteryFlag != 255`), or `None` on pure AC desktops.
pub fn query_battery_status() -> Option<(u8, bool)> {
    let mut sps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut sps) } == 0 {
        return None;
    }
    super::power_flyout::battery(sps.ac_line_status, sps.battery_flag, sps.battery_life_percent)
}

struct FlyoutState {
    hwnd: HWND,
    kind: FlyoutKind,
    is_dark: bool,
    tokens: ThemeTokens,
    dpi: i32,
    view_year: i32,
    view_month: i32,
    sound: Sound,
    sound_failed: Option<&'static str>,
    /// The last change asked for. Older answers would move the slider back.
    sound_asked: u64,
    /// The slider's bar while the mouse holds it.
    drag: Option<RECT>,
    /// Wheel movement that isn't a step yet.
    wheel: i32,
    /// `None` until the first answer.
    bluetooth: Option<Bluetooth>,
    hits: Vec<(RECT, FlyoutHit)>,
    hover: Option<usize>,
}

impl FlyoutState {
    /// The output devices to choose from: none with only one.
    fn outputs(&self) -> &[audio::Output] {
        match self.sound.outputs() {
            [_] => &[],
            outputs => &outputs[..outputs.len().min(MAX_OUTPUTS)],
        }
    }

    fn geometry(&self) -> RECT {
        flyout_geometry(
            self.kind,
            self.outputs().len(),
            self.dpi,
            current_work_area(),
        )
    }

    /// Sets the volume and shows it before Windows answers.
    fn set_level(&mut self, wanted: u32) {
        if let Sound::Ready { level, muted, .. } = &mut self.sound
            && (*level != wanted || *muted)
        {
            (*level, *muted) = (wanted, false);
            self.sound_asked = audio::ask(Change::Level(wanted));
        }
    }

    /// The volume for a mouse position on the slider.
    fn drag_to(&mut self, x: i32) {
        if let Some(bar) = self.drag {
            let width = bar.width().max(1);
            self.set_level(((x - bar.left).clamp(0, width) * 100 / width) as u32);
        }
    }

    /// A wheel notch (120) is two percent, as in Windows' own flyout.
    fn turn_wheel(&mut self, delta: i32) {
        self.wheel += delta;
        let steps = self.wheel / 60;
        self.wheel -= steps * 60;
        if let Sound::Ready { level, .. } = &self.sound
            && steps != 0
        {
            self.set_level((*level as i32 + steps).clamp(0, 100) as u32);
        }
    }

    fn choose_output(&mut self, i: usize) {
        let Some(id) = self
            .outputs()
            .get(i)
            .filter(|output| !output.chosen)
            .map(|output| output.id.clone())
        else {
            return;
        };
        if let Sound::Ready { outputs, .. } = &mut self.sound {
            for output in outputs {
                output.chosen = output.id == id;
            }
        }
        self.sound_asked = audio::ask(Change::Output(id));
    }

    fn hear(&mut self, news: audio::News) {
        if news.answers >= self.sound_asked {
            self.sound = news.sound;
            self.sound_failed = news.failed;
        }
    }
}

thread_local! {
    static FLYOUT: RefCell<Option<FlyoutState>> = const { RefCell::new(None) };
    static FLYOUT_REG: RefCell<bool> = const { RefCell::new(false) };
}

pub fn hide() {
    let open = FLYOUT.with(|c| {
        c.try_borrow()
            .ok()
            .and_then(|b| b.as_ref().map(|st| (st.hwnd, st.drag.is_some())))
    });
    net_flyout::on_hide();
    audio::close();
    if let Some((hwnd, dragged)) = open
        && !hwnd.is_null()
    {
        unsafe {
            if dragged {
                let _ = ReleaseCapture();
            }
            let _ = KillTimer(hwnd, TIMER_CLOCK);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn destroy() {
    let h = FLYOUT.with(|c| c.borrow_mut().take().map(|st| st.hwnd));
    if let Some(hwnd) = h
        && !hwnd.is_null()
        && unsafe { IsWindow(hwnd) != 0 }
    {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn toggle(kind: FlyoutKind) {
    let same_open = is_open(kind);
    if same_open {
        hide();
        return;
    }
    net_flyout::on_hide();
    audio::close();
    let dpi = super::security_cli::live_window_dpi(window());
    let is_dark = !is_light_system_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };

    let opened = FLYOUT.with(|c| {
        let mut b = c.borrow_mut();
        let st = b.as_mut()?;
        st.kind = kind;
        st.is_dark = is_dark;
        st.tokens = tokens;
        st.dpi = dpi;
        st.view_year = now.w_year as i32;
        st.view_month = now.w_month as i32;
        st.sound_failed = None;
        st.drag = None;
        st.wheel = 0;
        st.hover = None;
        if kind == FlyoutKind::Volume {
            st.sound_asked = audio::open(st.hwnd);
        }
        Some((st.hwnd, st.geometry()))
    });

    if let Some((hwnd, geo)) = opened {
        let (x, y, w, h) = (geo.left, geo.top, geo.width(), geo.height());
        match kind {
            FlyoutKind::Network => net_flyout::on_open(hwnd),
            FlyoutKind::Battery => super::power_flyout::refresh(hwnd, false),
            FlyoutKind::Bluetooth => bluetooth::refresh(hwnd),
            FlyoutKind::Volume | FlyoutKind::Calendar => {}
        }
        set_window_dark_and_round(hwnd, is_dark, true);
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = UpdateWindow(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = InvalidateRect(hwnd, null(), 0);
            if kind == FlyoutKind::Calendar {
                let _ = SetTimer(hwnd, TIMER_CLOCK, 1000, null());
            } else {
                let _ = KillTimer(hwnd, TIMER_CLOCK);
            }
        }
    }
}

/// The flyouts' window, open or not: workers tell it when they are done.
pub(super) fn window() -> HWND {
    ensure_created();
    FLYOUT.with(|c| c.borrow().as_ref().map_or(null_mut(), |st| st.hwnd))
}

fn ensure_created() {
    let exists = FLYOUT.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|st| !st.hwnd.is_null() && unsafe { IsWindow(st.hwnd) != 0 })
    });
    if exists {
        return;
    }
    let hinst = unsafe { GetModuleHandleW(null()) };
    let cls = wide("S2CClassicFlyout");
    FLYOUT_REG.with(|r| {
        if !*r.borrow() {
            let wc = WNDCLASSEXW {
                cb_size: size_of::<WNDCLASSEXW>() as u32,
                style: 0x0003,
                lpfn_wnd_proc: Some(flyout_wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: null_mut(),
                h_cursor: unsafe { LoadCursorW(null_mut(), 32512usize as *const u16) },
                hbr_background: null_mut(),
                lpsz_menu_name: null(),
                lpsz_class_name: cls.as_ptr(),
                h_icon_sm: null_mut(),
            };
            unsafe {
                let _ = RegisterClassExW(&wc);
            }
            *r.borrow_mut() = true;
        }
    });
    let title = wide(l10n::tr("flyout.title"));
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CLIPCHILDREN,
            0,
            0,
            300,
            300,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    let is_dark = !is_light_system_theme();
    FLYOUT.with(|c| {
        *c.borrow_mut() = Some(FlyoutState {
            hwnd,
            kind: FlyoutKind::Calendar,
            is_dark,
            tokens: ThemeTokens::for_mode(is_dark, false),
            dpi: 96,
            view_year: 2026,
            view_month: 12,
            sound: Sound::Unknown,
            sound_failed: None,
            sound_asked: 0,
            drag: None,
            wheel: 0,
            bluetooth: None,
            hits: Vec::new(),
            hover: None,
        });
    });
}

/// Moves an open flyout to where its contents need it, and repaints it.
fn place(hwnd: HWND, geo: RECT) {
    unsafe {
        if IsWindowVisible(hwnd) != 0 {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                geo.left,
                geo.top,
                geo.width(),
                geo.height(),
                super::ffi::SWP_NOACTIVATE,
            );
        }
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Opens a file of the Control Panel, such as `mmsys.cpl`.
pub(super) fn open_cpl(name: &str) {
    match super::session::system_directory() {
        Ok(system) => launch_async(format!(r"{system}\control.exe"), name.to_owned()),
        Err(error) => log::error!("s2c-shell: {name}: system directory: {error}"),
    }
}

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Sakamoto's algorithm: 0 = Sunday .. 6 = Saturday.
fn day_of_week(mut y: i32, m: i32, d: i32) -> i32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    if m < 3 {
        y -= 1;
    }
    (y + y / 4 - y / 100 + y / 400 + T[(m - 1).clamp(0, 11) as usize] + d) % 7
}

fn paint_flyout(hwnd: HWND) {
    FLYOUT.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(st) = borrow.as_mut() else {
            return;
        };
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.is_null() {
            return;
        }
        let mut crc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut crc) };
        let (w, h) = (crc.right, crc.bottom);
        let mem_dc = unsafe { CreateCompatibleDC(hdc) };
        let bmp = unsafe { CreateCompatibleBitmap(hdc, w, h) };
        let old_bmp = unsafe { SelectObject(mem_dc, bmp) };
        unsafe { SetBkMode(mem_dc, TRANSPARENT) };

        let t = st.tokens;
        let bg = ThemeTokens::to_colorref(t.overlay);
        let card = ThemeTokens::to_colorref(t.card);
        let hover = ThemeTokens::to_colorref(t.wash);
        let line = ThemeTokens::to_colorref(t.line);
        let border = ThemeTokens::to_colorref(t.line_strong);
        let ink = ThemeTokens::to_colorref(t.ink);
        let ink2 = ThemeTokens::to_colorref(t.ink2);
        let accent = ThemeTokens::to_colorref(t.accent);
        let dpi = st.dpi;

        let f_big = make_font(s(dpi, 26), FW_SEMIBOLD);
        let f_title = make_font(s(dpi, 13), FW_SEMIBOLD);
        let f_item = make_font(s(dpi, 12), FW_NORMAL);
        let f_sub = make_font(s(dpi, 11), FW_NORMAL);
        let f_bold = make_font(s(dpi, 12), FW_BOLD);
        let f_ico = make_icon_font(s(dpi, 12));

        unsafe {
            let br = CreateSolidBrush(bg);
            FillRect(mem_dc, &crc, br);
            DeleteObject(br);
            let pen = CreatePen(PS_SOLID, 1, border);
            let old_p = SelectObject(mem_dc, pen);
            MoveToEx(mem_dc, 0, 0, null_mut());
            LineTo(mem_dc, w - 1, 0);
            LineTo(mem_dc, w - 1, h - 1);
            LineTo(mem_dc, 0, h - 1);
            LineTo(mem_dc, 0, 0);
            SelectObject(mem_dc, old_p);
            DeleteObject(pen);
        }
        let hover_net = st.hover.and_then(|i| st.hits.get(i)).and_then(|(_, h)| match h {
            FlyoutHit::Net(n) => Some(*n),
            _ => None,
        });
        st.hits.clear();
        // Equally wide buttons along the bottom.
        let button_row = |hits: &mut Vec<(RECT, FlyoutHit)>,
                          hovered: Option<usize>,
                          items: &[(FlyoutHit, &str)]| {
            let gap = s(dpi, 6);
            let count = items.len() as i32;
            let each = (w - s(dpi, 28) - gap * (count - 1)) / count.max(1);
            for (i, (hit, label)) in (0..).zip(items) {
                let left = s(dpi, 14) + i * (each + gap);
                let r = RECT {
                    left,
                    top: h - s(dpi, 42),
                    right: left + each,
                    bottom: h - s(dpi, 14),
                };
                let fill = if hovered == Some(hits.len()) {
                    hover
                } else {
                    card
                };
                hits.push((r, *hit));
                fill_round_rect(mem_dc, r, s(dpi, 6), fill, Some(line));
                draw_text_line(mem_dc, label, r, ink, f_item, DT_CENTER);
            }
        };

        match st.kind {
            FlyoutKind::Network => {
                let mut net_hits = Vec::new();
                net_flyout::paint(
                    &net_flyout::PaintCtx { hdc: mem_dc, w, h, dpi, tokens: t, hover: hover_net },
                    &mut net_hits,
                );
                st.hits.extend(net_hits.into_iter().map(|(r, n)| (r, FlyoutHit::Net(n))));
            }
            FlyoutKind::Calendar => {
                let mut now = SYSTEMTIME::default();
                unsafe { GetLocalTime(&mut now) };
                let lang = l10n::current_lang();
                let wk_idx = (now.w_day_of_week as usize).min(6);
                let (date_line, month_line, day_hdrs): (String, String, [&str; 7]) = match lang {
                    l10n::ShellLang::ZhHans | l10n::ShellLang::ZhHant => {
                        let wk = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"][wk_idx];
                        (
                            format!("{}年{}月{}日  {wk}", now.w_year, now.w_month, now.w_day),
                            format!("{} 年 {} 月", st.view_year, st.view_month),
                            ["日", "一", "二", "三", "四", "五", "六"],
                        )
                    }
                    l10n::ShellLang::Ja => {
                        let wk = ["日曜日", "月曜日", "火曜日", "水曜日", "木曜日", "金曜日", "土曜日"][wk_idx];
                        (
                            format!("{}年{}月{}日  {wk}", now.w_year, now.w_month, now.w_day),
                            format!("{}年{}月", st.view_year, st.view_month),
                            ["日", "月", "火", "水", "木", "金", "土"],
                        )
                    }
                    l10n::ShellLang::Ko => {
                        let wk = ["일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"][wk_idx];
                        (
                            format!("{}년 {}월 {}일 {wk}", now.w_year, now.w_month, now.w_day),
                            format!("{}년 {}월", st.view_year, st.view_month),
                            ["일", "월", "화", "수", "목", "금", "토"],
                        )
                    }
                    l10n::ShellLang::En => {
                        let wk = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][wk_idx];
                        (
                            format!("{wk}, {:04}-{:02}-{:02}", now.w_year, now.w_month, now.w_day),
                            format!("{:04}-{:02}", st.view_year, st.view_month),
                            ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"],
                        )
                    }
                };
                draw_text_line(
                    mem_dc,
                    &format!("{:02}:{:02}:{:02}", now.w_hour, now.w_minute, now.w_second),
                    RECT { left: s(dpi, 16), top: s(dpi, 12), right: w - s(dpi, 16), bottom: s(dpi, 44) },
                    ink,
                    f_big,
                    DT_LEFT,
                );
                draw_text_line(
                    mem_dc,
                    &date_line,
                    RECT { left: s(dpi, 16), top: s(dpi, 44), right: w - s(dpi, 16), bottom: s(dpi, 64) },
                    accent,
                    f_item,
                    DT_LEFT,
                );
                unsafe {
                    let pen = CreatePen(PS_SOLID, 1, line);
                    let old_p = SelectObject(mem_dc, pen);
                    MoveToEx(mem_dc, s(dpi, 12), s(dpi, 72), null_mut());
                    LineTo(mem_dc, w - s(dpi, 12), s(dpi, 72));
                    SelectObject(mem_dc, old_p);
                    DeleteObject(pen);
                }

                // Month bar
                draw_text_line(
                    mem_dc,
                    &month_line,
                    RECT { left: s(dpi, 16), top: s(dpi, 80), right: w - s(dpi, 80), bottom: s(dpi, 104) },
                    ink,
                    f_title,
                    DT_LEFT,
                );
                let prev_r = RECT { left: w - s(dpi, 68), top: s(dpi, 80), right: w - s(dpi, 42), bottom: s(dpi, 104) };
                let next_r = RECT { left: w - s(dpi, 38), top: s(dpi, 80), right: w - s(dpi, 12), bottom: s(dpi, 104) };
                let p_id = st.hits.len();
                st.hits.push((prev_r, FlyoutHit::PrevMonth));
                let n_id = st.hits.len();
                st.hits.push((next_r, FlyoutHit::NextMonth));
                fill_round_rect(mem_dc, prev_r, s(dpi, 4), if st.hover == Some(p_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, "‹", prev_r, ink, f_title, DT_CENTER);
                fill_round_rect(mem_dc, next_r, s(dpi, 4), if st.hover == Some(n_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, "›", next_r, ink, f_title, DT_CENTER);

                // Weekday headers
                let col_w = (w - s(dpi, 24)) / 7;
                let gx0 = s(dpi, 12);
                for (i, d) in day_hdrs.iter().enumerate() {
                    let r = RECT {
                        left: gx0 + (i as i32) * col_w,
                        top: s(dpi, 112),
                        right: gx0 + ((i as i32) + 1) * col_w,
                        bottom: s(dpi, 132),
                    };
                    draw_text_line(mem_dc, d, r, ink2, f_sub, DT_CENTER);
                }
                let first_wd = day_of_week(st.view_year, st.view_month, 1);
                let total_d = days_in_month(st.view_year, st.view_month);
                let cell_h = s(dpi, 31);
                for day in 1..=total_d {
                    let idx = first_wd + (day - 1);
                    let row = idx / 7;
                    let col = idx % 7;
                    let r = RECT {
                        left: gx0 + col * col_w + s(dpi, 2),
                        top: s(dpi, 136) + row * cell_h,
                        right: gx0 + (col + 1) * col_w - s(dpi, 2),
                        bottom: s(dpi, 136) + (row + 1) * cell_h - s(dpi, 2),
                    };
                    let is_today = st.view_year == now.w_year as i32
                        && st.view_month == now.w_month as i32
                        && day == now.w_day as i32;
                    if is_today {
                        fill_round_rect(mem_dc, r, s(dpi, 6), accent, None);
                        draw_text_line(
                            mem_dc,
                            &day.to_string(),
                            r,
                            if st.is_dark {
                                ThemeTokens::to_colorref(0x00213B) // Argus dark `on-accent`
                            } else {
                                0x00FF_FFFF
                            },
                            f_bold,
                            DT_CENTER,
                        );
                    } else {
                        draw_text_line(mem_dc, &day.to_string(), r, ink, f_item, DT_CENTER);
                    }
                }
            }
            FlyoutKind::Volume => {
                let ready = match st.sound {
                    Sound::Ready { level, muted, .. } => Some((level.min(100), muted)),
                    _ => None,
                };
                let title = match (&st.sound, st.sound_failed) {
                    (_, Some(failed)) => l10n::tr(failed),
                    (Sound::Unknown, _) => l10n::tr("flyout.asking"),
                    (Sound::Silent { service: true }, _) => l10n::tr("flyout.vol_no_device"),
                    (Sound::Silent { service: false }, _) => l10n::tr("flyout.vol_service"),
                    (Sound::Ready { muted: true, .. }, _) => l10n::tr("flyout.vol_muted"),
                    (sound, _) => match sound.outputs().iter().find(|output| output.chosen) {
                        Some(output) => &output.name,
                        None => l10n::tr("flyout.vol_master"),
                    },
                };
                draw_text_line(
                    mem_dc,
                    title,
                    RECT {
                        left: s(dpi, 16),
                        top: s(dpi, 12),
                        right: w - s(dpi, if ready.is_some() { 70 } else { 16 }),
                        bottom: s(dpi, 34),
                    },
                    if st.sound_failed.is_some() {
                        ERROR_RED
                    } else {
                        ink
                    },
                    f_title,
                    DT_LEFT,
                );
                if let Some((level, muted)) = ready {
                    draw_text_line(
                        mem_dc,
                        &format!("{level}%"),
                        RECT {
                            left: w - s(dpi, 68),
                            top: s(dpi, 12),
                            right: w - s(dpi, 16),
                            bottom: s(dpi, 34),
                        },
                        accent,
                        f_title,
                        DT_RIGHT,
                    );
                    let bar_hit = RECT {
                        left: s(dpi, 16),
                        top: s(dpi, 44),
                        right: w - s(dpi, 16),
                        bottom: s(dpi, 68),
                    };
                    let bar_draw = RECT {
                        left: bar_hit.left,
                        top: s(dpi, 52),
                        right: bar_hit.right,
                        bottom: s(dpi, 60),
                    };
                    st.hits.push((bar_hit, FlyoutHit::VolumeBar(bar_hit)));
                    fill_round_rect(mem_dc, bar_draw, s(dpi, 4), card, Some(line));
                    let fw = bar_draw.width().max(1) * level as i32 / 100;
                    if fw > 0 {
                        fill_round_rect(
                            mem_dc,
                            RECT {
                                right: bar_draw.left + fw.max(s(dpi, 6)),
                                ..bar_draw
                            },
                            s(dpi, 4),
                            if muted { ink2 } else { accent },
                            None,
                        );
                    }
                }
                let rows: Vec<_> = st
                    .outputs()
                    .iter()
                    .map(|output| (output.name.clone(), output.chosen))
                    .collect();
                for (i, (name, chosen)) in rows.iter().enumerate() {
                    let top = s(dpi, 74 + i as i32 * OUTPUT_DIP);
                    let row = RECT {
                        left: s(dpi, 12),
                        top,
                        right: w - s(dpi, 12),
                        bottom: top + s(dpi, OUTPUT_DIP - 3),
                    };
                    let hovered = st.hover == Some(st.hits.len());
                    st.hits.push((row, FlyoutHit::Output(i)));
                    if hovered || *chosen {
                        fill_round_rect(
                            mem_dc,
                            row,
                            s(dpi, 5),
                            if hovered { hover } else { card },
                            chosen.then_some(line),
                        );
                    }
                    if *chosen {
                        let check = RECT {
                            left: row.left + s(dpi, 6),
                            right: row.left + s(dpi, 26),
                            ..row
                        };
                        draw_text_line(mem_dc, "\u{E73E}", check, accent, f_ico, DT_CENTER);
                    }
                    let name_r = RECT {
                        left: row.left + s(dpi, 32),
                        right: row.right - s(dpi, 8),
                        ..row
                    };
                    draw_text_line(mem_dc, name, name_r, ink, f_item, DT_LEFT);
                }
                let mut buttons = Vec::with_capacity(3);
                if let Some((_, muted)) = ready {
                    buttons.push((
                        FlyoutHit::ToggleMute,
                        l10n::tr(if muted {
                            "flyout.unmute"
                        } else {
                            "flyout.mute"
                        }),
                    ));
                }
                if !super::uses_rust_management() {
                    buttons.push((
                        FlyoutHit::OpenSoundSettings,
                        l10n::tr("flyout.sound_settings"),
                    ));
                }
                buttons.push((FlyoutHit::OpenSoundCpl, l10n::tr("flyout.sound_panel")));
                button_row(&mut st.hits, st.hover, &buttons);
            }
            FlyoutKind::Bluetooth => {
                let asking = st.bluetooth.is_none();
                let found = st.bluetooth.clone().unwrap_or_default();
                let title = if found.radios == 0 {
                    l10n::tr("flyout.bt_header").to_owned()
                } else {
                    format!(
                        "{} ({} {})",
                        l10n::tr("flyout.bt_header"),
                        found.radios,
                        l10n::tr("flyout.bt_adapters")
                    )
                };
                draw_text_line(
                    mem_dc,
                    &title,
                    RECT { left: s(dpi, 16), top: s(dpi, 12), right: w - s(dpi, 76), bottom: s(dpi, 34) },
                    ink,
                    f_title,
                    DT_LEFT,
                );
                let ref_r = RECT { left: w - s(dpi, 68), top: s(dpi, 10), right: w - s(dpi, 14), bottom: s(dpi, 34) };
                let r_id = st.hits.len();
                st.hits.push((ref_r, FlyoutHit::RefreshBt));
                fill_round_rect(mem_dc, ref_r, s(dpi, 5), if st.hover == Some(r_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, l10n::tr("flyout.refresh"), ref_r, accent, f_sub, DT_CENTER);

                let notes = bluetooth_notes(&found, asking);
                let mut y = s(dpi, 46);
                for device in found
                    .devices
                    .iter()
                    .take(if notes.is_empty() { 5 } else { 4 })
                {
                    let row = RECT {
                        left: s(dpi, 12),
                        top: y,
                        right: w - s(dpi, 12),
                        bottom: y + s(dpi, 28),
                    };
                    fill_round_rect(mem_dc, row, s(dpi, 5), card, Some(line));
                    draw_text_line(
                        mem_dc,
                        &device.name,
                        RECT {
                            left: row.left + s(dpi, 10),
                            right: row.right - s(dpi, 56),
                            ..row
                        },
                        ink,
                        f_item,
                        DT_LEFT,
                    );
                    draw_text_line(
                        mem_dc,
                        if device.connected {
                            l10n::tr("flyout.bt_connected")
                        } else {
                            l10n::tr("flyout.bt_paired")
                        },
                        RECT {
                            left: row.right - s(dpi, 54),
                            right: row.right - s(dpi, 8),
                            ..row
                        },
                        if device.connected { accent } else { ink2 },
                        f_sub,
                        DT_RIGHT,
                    );
                    y += s(dpi, 32);
                }
                for note in notes {
                    let note_r = RECT {
                        left: s(dpi, 16),
                        top: y,
                        right: w - s(dpi, 16),
                        bottom: y + s(dpi, 28),
                    };
                    draw_text_line(mem_dc, l10n::tr(note), note_r, ink2, f_item, DT_LEFT);
                    y += s(dpi, 28);
                }

                let mut buttons = vec![(
                    FlyoutHit::OpenBluetoothSettings,
                    l10n::tr("flyout.bt_settings"),
                )];
                // The dialog shows nothing at all without an adapter.
                if found.radios > 0 {
                    buttons.push((FlyoutHit::OpenBluetoothCpl, l10n::tr("flyout.bt_options")));
                }
                button_row(&mut st.hits, st.hover, &buttons);
            }
            FlyoutKind::Battery => {
                let labels = super::power_flyout::labels(l10n::current_lang());
                let state = query_battery_status();
                let status_str = state.map_or_else(
                    || labels.battery_unknown.to_owned(),
                    |(pct,on_ac)| format!("{}% · {}", pct, if on_ac { labels.ac } else { labels.dc }),
                );
                draw_text_line(
                    mem_dc,
                    &status_str,
                    RECT { left: s(dpi, 16), top: s(dpi, 12), right: w - s(dpi, 16), bottom: s(dpi, 34) },
                    ink,
                    f_title,
                    DT_LEFT,
                );
                let bar_draw = RECT { left: s(dpi, 16), top: s(dpi, 42), right: w - s(dpi, 16), bottom: s(dpi, 50) };
                fill_round_rect(mem_dc, bar_draw, s(dpi, 4), card, Some(line));
                let fw = state.map_or(0, |(pct,_)| bar_draw.width().max(1) * i32::from(pct) / 100);
                if fw > 0 {
                    fill_round_rect(
                        mem_dc,
                        RECT { right: bar_draw.left + fw.max(s(dpi, 6)), ..bar_draw },
                        s(dpi, 4),
                        accent,
                        None,
                    );
                }
                let (name,hint,can_cycle) = super::power_flyout::row(labels);
                let plan_r = RECT { left: s(dpi, 14), top: s(dpi, 60), right: w - s(dpi, 14), bottom: s(dpi, 96) };
                let p_id = st.hits.len();
                if can_cycle {
                    st.hits.push((plan_r, FlyoutHit::CyclePowerPlan));
                }
                fill_round_rect(mem_dc, plan_r, s(dpi, 6), if can_cycle && st.hover == Some(p_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, &name, plan_r, ink, f_item, DT_CENTER);
                if !hint.is_empty() {
                    let hint_rect = RECT { top: s(dpi,98), bottom: s(dpi,124), ..plan_r };
                    draw_text_line(mem_dc, hint, hint_rect, ink, f_sub, DT_CENTER);
                }
                let set_r = RECT { left: s(dpi, 14), top: h - s(dpi, 42), right: w - s(dpi, 14), bottom: h - s(dpi, 14) };
                let s_id = st.hits.len();
                st.hits.push((set_r, FlyoutHit::OpenPowerSettings));
                fill_round_rect(mem_dc, set_r, s(dpi, 6), if st.hover == Some(s_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, labels.settings, set_r, ink, f_item, DT_CENTER);
            }
        }

        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            DeleteObject(bmp);
            DeleteDC(mem_dc);
            DeleteObject(f_big);
            DeleteObject(f_title);
            DeleteObject(f_item);
            DeleteObject(f_sub);
            DeleteObject(f_bold);
            DeleteObject(f_ico);
            EndPaint(hwnd, &ps);
        }
    });
}

/// What the Bluetooth flyout says besides the devices.
fn bluetooth_notes(found: &Bluetooth, asking: bool) -> Vec<&'static str> {
    if asking {
        return vec!["flyout.asking"];
    }
    let mut notes = Vec::new();
    if found.radios == 0 {
        notes.push("flyout.bt_no_radio");
    } else if found.devices.is_empty() {
        notes.push("flyout.bt_no_devices");
    }
    if !found.service {
        notes.push("flyout.bt_service");
    }
    notes
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if super::session::dismiss_popup(msg, w) {
        hide();
        return 0;
    }
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_flyout(hwnd);
            0
        }
        super::security_cli::WM_DPICHANGED | super::ffi::WM_SETTINGCHANGE => {
            let next_dpi = if msg == super::security_cli::WM_DPICHANGED {
                let d = ((w as u32) & 0xFFFF) as i32;
                if (96..=480).contains(&d) {
                    d
                } else {
                    super::security_cli::live_window_dpi(hwnd)
                }
            } else {
                super::security_cli::live_window_dpi(hwnd)
            };
            let geo = FLYOUT.with(|c| {
                let mut b = c.borrow_mut();
                let st = b.as_mut()?;
                let is_dark = !is_light_system_theme();
                st.is_dark = is_dark;
                st.tokens = ThemeTokens::for_mode(is_dark, false);
                st.dpi = next_dpi;
                Some(st.geometry())
            });
            if let Some(geo) = geo {
                place(hwnd, geo);
            }
            0
        }
        audio::WM_S2C_AUDIO => {
            let geo = FLYOUT.with(|c| {
                let mut b = c.borrow_mut();
                let st = b.as_mut()?;
                st.hear(audio::news()?);
                (st.kind == FlyoutKind::Volume).then(|| st.geometry())
            });
            if let Some(geo) = geo {
                place(hwnd, geo);
            }
            0
        }
        bluetooth::WM_S2C_BLUETOOTH => {
            if let Some(found) = bluetooth::found() {
                FLYOUT.with(|c| {
                    if let Some(st) = c.borrow_mut().as_mut() {
                        st.bluetooth = Some(found);
                    }
                });
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_TIMER => {
            if w == TIMER_CLOCK {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_ACTIVATE => {
            if (w & 0xFFFF) == 0 {
                hide();
            }
            0
        }
        WM_KEYDOWN => {
            if w == VK_ESCAPE {
                hide();
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_MOUSEWHEEL => {
            let delta = ((w >> 16) as u16) as i16;
            if is_open(FlyoutKind::Network) {
                net_flyout::on_wheel(hwnd, delta);
            } else if is_open(FlyoutKind::Volume) {
                FLYOUT.with(|c| {
                    if let Some(st) = c.borrow_mut().as_mut() {
                        st.turn_wheel(i32::from(delta));
                    }
                });
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let tokens = FLYOUT.with(|c| {
                c.try_borrow()
                    .ok()
                    .and_then(|b| b.as_ref().map(|st| st.tokens))
                    .unwrap_or_else(|| ThemeTokens::for_mode(!is_light_system_theme(), false))
            });
            net_flyout::ctl_color_edit(w as super::ffi::HDC, &tokens)
        }
        m if net_flyout::on_message(hwnd, m) => 0,
        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let changed = FLYOUT.with(|c| {
                let mut b = c.borrow_mut();
                let Some(st) = b.as_mut() else { return false };
                if st.drag.is_some() {
                    st.drag_to(x);
                    return true;
                }
                let found = st.hits.iter().position(|(r, _)| r.contains(x, y));
                if found != st.hover {
                    st.hover = found;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            let changed = FLYOUT.with(|c| {
                let mut b = c.borrow_mut();
                let Some(st) = b.as_mut() else { return false };
                if st.hover.is_some() {
                    st.hover = None;
                    true
                } else {
                    false
                }
            });
            if changed {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if FLYOUT.with(|c| c.borrow().as_ref().is_some_and(|st| st.drag.is_some())) {
                // Tells this window with WM_CAPTURECHANGED.
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            0
        }
        WM_CAPTURECHANGED => {
            FLYOUT.with(|c| {
                if let Some(st) = c.borrow_mut().as_mut() {
                    st.drag = None;
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let x = (l as i16) as i32;
            let y = ((l >> 16) as i16) as i32;
            let hit = FLYOUT.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|st| st.hits.iter().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h))
            });
            if let Some(h) = hit {
                match h {
                    FlyoutHit::PrevMonth => {
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.view_month -= 1;
                                if st.view_month < 1 {
                                    st.view_month = 12;
                                    st.view_year -= 1;
                                }
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::NextMonth => {
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.view_month += 1;
                                if st.view_month > 12 {
                                    st.view_month = 1;
                                    st.view_year += 1;
                                }
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::VolumeBar(bar) => {
                        unsafe {
                            let _ = SetCapture(hwnd);
                        }
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.drag = Some(bar);
                                st.drag_to(x);
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::ToggleMute => {
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut()
                                && let Sound::Ready { muted, .. } = &mut st.sound
                            {
                                *muted = !*muted;
                                st.sound_asked = audio::ask(Change::Mute(*muted));
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::Output(i) => {
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.choose_output(i);
                            }
                        });
                        unsafe {
                            let _ = InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    FlyoutHit::OpenSoundSettings => {
                        hide();
                        launch_async("ms-settings:sound".into(), String::new());
                    }
                    FlyoutHit::OpenSoundCpl => {
                        hide();
                        open_cpl("mmsys.cpl");
                    }
                    FlyoutHit::OpenBluetoothSettings => {
                        hide();
                        if super::start_menu::StartMenuCapabilities::detect_live().s2c_settings {
                            shell_launch(r"C:\Windows\System32\s2c-settings.exe", "--page bluetooth");
                        } else {
                            super::control_route::Setting::Bluetooth.open();
                        }
                    }
                    FlyoutHit::OpenBluetoothCpl => {
                        hide();
                        open_cpl("bthprops.cpl");
                    }
                    FlyoutHit::RefreshBt => bluetooth::refresh(hwnd),
                    FlyoutHit::CyclePowerPlan => super::power_flyout::refresh(hwnd, true),
                    FlyoutHit::OpenPowerSettings => {
                        hide();
                        super::control_route::open_power();
                    }
                    FlyoutHit::Net(n) => net_flyout::on_click(hwnd, n),
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// What a volume key does. Needs COM on this thread, and may have to wait for the audio service.
pub(super) use audio::{Step as VolumeStep, step as step_volume};

/// Level and mute of the output in use, for the taskbar's icon. Needs COM on this thread.
pub(super) fn query_master_volume() -> Option<(u32, bool)> {
    audio::master_volume()
}

/// Whether a Windows service runs.
fn service_runs(name: &str) -> bool {
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
        SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
    };
    let name = windows::core::HSTRING::from(name);
    // SAFETY: queries only; each handle that opened is closed once.
    unsafe {
        let Ok(manager) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return false;
        };
        let runs = OpenServiceW(manager, &name, SERVICE_QUERY_STATUS).is_ok_and(|service| {
            let mut status = SERVICE_STATUS::default();
            let asked = QueryServiceStatus(service, &raw mut status);
            let _ = CloseServiceHandle(service);
            asked.is_ok() && status.dwCurrentState == SERVICE_RUNNING
        });
        let _ = CloseServiceHandle(manager);
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flyout_is_anchored_bottom_right_inside_the_work_area() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1036 };
        for kind in [
            FlyoutKind::Calendar,
            FlyoutKind::Volume,
            FlyoutKind::Bluetooth,
            FlyoutKind::Battery,
            FlyoutKind::Network,
        ] {
            for dpi in [96, 120, 144, 192] {
                let r = flyout_geometry(kind, 0, dpi, Some(work));
                assert!(r.left >= work.left && r.top >= work.top, "{kind:?}@{dpi}");
                assert!(r.right <= work.right && r.bottom <= work.bottom, "{kind:?}@{dpi}");
                assert_eq!(work.right - r.right, s(dpi, 8), "{kind:?}@{dpi}");
                assert_eq!(work.bottom - r.bottom, s(dpi, 8), "{kind:?}@{dpi}");
            }
        }
        let net = flyout_geometry(FlyoutKind::Network, 0, 96, Some(work));
        assert!(net.width() >= 300 && net.height() >= 340);
        assert_eq!(flyout_size_dip(FlyoutKind::Network), (332, 400));
    }

    fn volume_flyout(level: u32, devices: &[&str]) -> FlyoutState {
        let output = |(i, name): (usize, &&str)| audio::Output {
            id: format!("id {name}"),
            name: (*name).to_owned(),
            chosen: i == 0,
        };
        FlyoutState {
            hwnd: null_mut(),
            kind: FlyoutKind::Volume,
            is_dark: false,
            tokens: ThemeTokens::for_mode(false, false),
            dpi: 96,
            view_year: 2026,
            view_month: 12,
            sound: Sound::Ready {
                level,
                muted: false,
                outputs: devices.iter().enumerate().map(output).collect(),
            },
            sound_failed: None,
            sound_asked: 0,
            drag: None,
            wheel: 0,
            bluetooth: None,
            hits: Vec::new(),
            hover: None,
        }
    }

    fn level(st: &FlyoutState) -> Option<(u32, bool)> {
        match st.sound {
            Sound::Ready { level, muted, .. } => Some((level, muted)),
            _ => None,
        }
    }

    #[test]
    fn the_volume_flyout_grows_with_the_devices_to_choose_from() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1036,
        };
        let height = |st: &FlyoutState| {
            let r = flyout_geometry(st.kind, st.outputs().len(), 96, Some(work));
            assert_eq!((work.right - r.right, work.bottom - r.bottom), (8, 8));
            r.height()
        };
        assert_eq!(
            height(&volume_flyout(50, &["Speakers"])),
            128,
            "nothing to choose"
        );
        assert_eq!(
            height(&volume_flyout(50, &["Speakers", "Headset"])),
            128 + 60
        );
        let many = volume_flyout(50, &["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]);
        assert_eq!(height(&many), 128 + 8 * 30);
        let mut silent = volume_flyout(50, &["Speakers", "Headset"]);
        silent.sound = Sound::Silent { service: true };
        assert_eq!(height(&silent), 128);
    }

    #[test]
    fn an_older_answer_does_not_move_the_slider_back() {
        let ready = |level| volume_flyout(level, &["Speakers"]).sound;
        let mut st = volume_flyout(50, &["Speakers"]);
        st.drag = Some(RECT {
            left: 16,
            top: 44,
            right: 216,
            bottom: 68,
        });
        st.drag_to(136);
        assert_eq!(level(&st), Some((60, false)));
        let asked = st.sound_asked;
        st.hear(audio::News {
            sound: ready(50),
            failed: None,
            answers: asked - 1,
        });
        assert_eq!(level(&st), Some((60, false)));
        // Windows' answer to the change itself counts, also when it did something else.
        st.hear(audio::News {
            sound: ready(58),
            failed: Some("flyout.vol_failed"),
            answers: asked,
        });
        assert_eq!(level(&st), Some((58, false)));
        assert_eq!(st.sound_failed, Some("flyout.vol_failed"));
        // Beyond the ends of the bar, and back to a level it already has.
        st.drag_to(-40);
        assert_eq!(level(&st), Some((0, false)));
        st.drag_to(4000);
        assert_eq!(level(&st), Some((100, false)));
        let asked = st.sound_asked;
        st.drag_to(4100);
        assert_eq!(st.sound_asked, asked, "nothing to ask for");
    }

    #[test]
    fn the_wheel_changes_the_volume_by_two_percent_a_notch() {
        let mut st = volume_flyout(50, &["Speakers"]);
        st.turn_wheel(120);
        assert_eq!(level(&st), Some((52, false)));
        st.turn_wheel(-240);
        assert_eq!(level(&st), Some((48, false)));
        // A touchpad sends parts of a notch.
        for _ in 0..4 {
            st.turn_wheel(15);
        }
        assert_eq!(level(&st), Some((49, false)));
        let mut st = volume_flyout(1, &["Speakers"]);
        st.turn_wheel(-1200);
        assert_eq!(level(&st), Some((0, false)));
        st.sound = Sound::Silent { service: true };
        let asked = st.sound_asked;
        st.turn_wheel(120);
        assert_eq!((level(&st), st.sound_asked), (None, asked));
    }

    #[test]
    fn choosing_an_output_device_marks_it_and_asks_once() {
        let mut st = volume_flyout(50, &["Speakers", "Headset"]);
        let chosen =
            |st: &FlyoutState| -> Vec<bool> { st.outputs().iter().map(|o| o.chosen).collect() };
        st.choose_output(1);
        assert_eq!(chosen(&st), [false, true]);
        let asked = st.sound_asked;
        assert!(asked > 0);
        st.choose_output(1);
        st.choose_output(7);
        assert_eq!((chosen(&st), st.sound_asked), (vec![false, true], asked));
    }

    #[test]
    fn the_bluetooth_flyout_says_what_is_missing() {
        let without_devices = |radios, service| {
            let found = Bluetooth {
                radios,
                service,
                ..Bluetooth::default()
            };
            bluetooth_notes(&found, false)
        };
        assert_eq!(without_devices(0, true), ["flyout.bt_no_radio"]);
        assert_eq!(
            without_devices(0, false),
            ["flyout.bt_no_radio", "flyout.bt_service"]
        );
        assert_eq!(without_devices(1, true), ["flyout.bt_no_devices"]);
        assert_eq!(
            without_devices(1, false),
            ["flyout.bt_no_devices", "flyout.bt_service"]
        );
        assert_eq!(
            bluetooth_notes(&Bluetooth::default(), true),
            ["flyout.asking"]
        );
    }

    #[test]
    fn a_service_that_does_not_exist_does_not_run() {
        assert!(service_runs("RpcSs"));
        assert!(!service_runs("S2C no such service"));
    }

    #[test]
    fn calendar_math_is_correct() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(day_of_week(2026, 12, 17), 4); // Thursday
    }
}
