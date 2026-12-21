//! Built-in 1:1 `Arke` + `Argus` Bottom-Right Shell Flyouts:
//! - Calendar & Live Seconds Clock (`ShowClockInNotificationCenter = 1`)
//! - Core Audio Master Volume Slider & Mute (`IMMDeviceEnumerator` / `IAudioEndpointVolume`)
//! - Bluetooth Radio & Paired Devices Quick Panel (`BluetoothApis.dll` dynamic probe + `bthprops.cpl`)
//! - Win7-style Network / Wi-Fi list (`net_flyout.rs`; dynamic `wlanapi.dll`, all calls off-thread)

#![allow(non_snake_case, non_camel_case_types)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;
use windows::core::{GUID, HRESULT};

use super::ffi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    CreateWindowExW, DT_CENTER, DT_LEFT, DT_RIGHT, DefWindowProcW, DeleteDC, DeleteObject,
    DestroyWindow, EndPaint, FillRect, FreeLibrary, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, GetClientRect,
    GetLocalTime, GetModuleHandleW, GetProcAddress, HWND, HWND_TOPMOST,
    InvalidateRect, IsWindow, IsWindowVisible, KillTimer, LPARAM, LRESULT, LineTo, LoadCursorW,
    LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32, MoveToEx, PAINTSTRUCT, PS_SOLID, RECT,
    RegisterClassExW, SPI_GETWORKAREA, SRCCOPY, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNORMAL,
    SYSTEMTIME, SelectObject, SetBkMode, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TRANSPARENT, UpdateWindow, VK_ESCAPE, WM_ACTIVATE, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER,
    WNDCLASSEXW,
    WPARAM, WS_CLIPCHILDREN, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, draw_text_line,
    fill_round_rect, is_light_system_theme, make_font, set_window_dark_and_round, shell_launch,
    track_mouse_leave, wide,
};
use super::l10n;
use super::net_flyout::{self, NetHit};

const TIMER_CLOCK: usize = 201;
const WM_CTLCOLOREDIT: u32 = 0x0133;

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
        FlyoutKind::Volume => (300, 128),
        FlyoutKind::Bluetooth => (316, 260),
        FlyoutKind::Battery => (316, 178),
        FlyoutKind::Network => (332, 400),
    }
}

/// Screen rectangle of a flyout: bottom-right of the work area (8 DIP margin), clamped inside it.
pub fn flyout_geometry(kind: FlyoutKind, dpi: i32, work: Option<RECT>) -> RECT {
    let Some(wa) = work else {
        let (w, h) = flyout_size_dip(kind);
        return RECT { left: 600, top: 300, right: 600 + s(dpi, w), bottom: 300 + s(dpi, h) };
    };
    if kind == FlyoutKind::Network {
        return net_flyout::flyout_rect(wa, dpi);
    }
    let (w_dip, h_dip) = flyout_size_dip(kind);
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

#[derive(Clone, Copy)]
enum FlyoutHit {
    PrevMonth,
    NextMonth,
    VolumeBar(RECT),
    ToggleMute,
    OpenSoundCpl,
    OpenBluetoothCpl,
    OpenDevicesCpl,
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
    vol_pct: u32,
    muted: bool,
    bt_radios: u32,
    bt_devices: Vec<(String, bool)>,
    hits: Vec<(RECT, FlyoutHit)>,
    hover: Option<usize>,
}

thread_local! {
    static FLYOUT: RefCell<Option<FlyoutState>> = const { RefCell::new(None) };
    static FLYOUT_REG: RefCell<bool> = const { RefCell::new(false) };
}

pub fn hide() {
    let hwnd = FLYOUT.with(|c| c.try_borrow().ok().and_then(|b| b.as_ref().map(|st| st.hwnd)));
    net_flyout::on_hide();
    if let Some(hwnd) = hwnd
        && !hwnd.is_null()
    {
        unsafe {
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
    ensure_created();
    let existing_hwnd = FLYOUT.with(|c| c.borrow().as_ref().map_or(null_mut(), |st| st.hwnd));
    let dpi = super::security_cli::live_window_dpi(existing_hwnd);
    let is_dark = !is_light_system_theme();
    let tokens = ThemeTokens::for_mode(is_dark, false);
    let geo = flyout_geometry(kind, dpi, current_work_area());
    let (x, y, w, h) = (geo.left, geo.top, geo.width(), geo.height());
    let mut now = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut now) };

    let (vol, muted) = if kind == FlyoutKind::Volume {
        query_master_volume().unwrap_or((50, false))
    } else {
        (50, false)
    };
    let (bt_radios, bt_devices) = if kind == FlyoutKind::Bluetooth {
        query_bluetooth_devices()
    } else {
        (0, Vec::new())
    };

    let hwnd = FLYOUT.with(|c| {
        let mut b = c.borrow_mut();
        let st = b.as_mut()?;
        st.kind = kind;
        st.is_dark = is_dark;
        st.tokens = tokens;
        st.dpi = dpi;
        st.view_year = now.w_year as i32;
        st.view_month = now.w_month as i32;
        st.vol_pct = vol;
        st.muted = muted;
        st.bt_radios = bt_radios;
        st.bt_devices = bt_devices;
        st.hover = None;
        Some(st.hwnd)
    });

    if let Some(hwnd) = hwnd {
        if kind == FlyoutKind::Network {
            net_flyout::on_open(hwnd);
        } else if kind == FlyoutKind::Battery {
            super::power_flyout::refresh(hwnd, false);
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
            vol_pct: 50,
            muted: false,
            bt_radios: 0,
            bt_devices: Vec::new(),
            hits: Vec::new(),
            hover: None,
        });
    });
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
                draw_text_line(
                    mem_dc,
                    if st.muted { l10n::tr("flyout.vol_muted") } else { l10n::tr("flyout.vol_master") },
                    RECT { left: s(dpi, 16), top: s(dpi, 12), right: w - s(dpi, 70), bottom: s(dpi, 34) },
                    ink,
                    f_title,
                    DT_LEFT,
                );
                draw_text_line(
                    mem_dc,
                    &format!("{}%", st.vol_pct),
                    RECT { left: w - s(dpi, 68), top: s(dpi, 12), right: w - s(dpi, 16), bottom: s(dpi, 34) },
                    accent,
                    f_title,
                    DT_RIGHT,
                );
                let bar_hit = RECT { left: s(dpi, 16), top: s(dpi, 44), right: w - s(dpi, 16), bottom: s(dpi, 68) };
                let bar_draw = RECT { left: bar_hit.left, top: s(dpi, 52), right: bar_hit.right, bottom: s(dpi, 60) };
                st.hits.push((bar_hit, FlyoutHit::VolumeBar(bar_hit)));
                fill_round_rect(mem_dc, bar_draw, s(dpi, 4), card, Some(line));
                let fw = (((bar_draw.width().max(1) as u32) * st.vol_pct.min(100)) / 100) as i32;
                if fw > 0 {
                    fill_round_rect(
                        mem_dc,
                        RECT { right: bar_draw.left + fw.max(s(dpi, 6)), ..bar_draw },
                        s(dpi, 4),
                        if st.muted { ink2 } else { accent },
                        None,
                    );
                }
                let mute_r = RECT { left: s(dpi, 16), top: h - s(dpi, 44), right: s(dpi, 126), bottom: h - s(dpi, 14) };
                let snd_r = RECT { left: s(dpi, 134), top: h - s(dpi, 44), right: w - s(dpi, 16), bottom: h - s(dpi, 14) };
                let m_id = st.hits.len();
                st.hits.push((mute_r, FlyoutHit::ToggleMute));
                let s_id = st.hits.len();
                st.hits.push((snd_r, FlyoutHit::OpenSoundCpl));
                fill_round_rect(mem_dc, mute_r, s(dpi, 6), if st.hover == Some(m_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, if st.muted { l10n::tr("flyout.unmute") } else { l10n::tr("flyout.mute") }, mute_r, ink, f_item, DT_CENTER);
                fill_round_rect(mem_dc, snd_r, s(dpi, 6), if st.hover == Some(s_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, l10n::tr("flyout.sound_settings"), snd_r, ink, f_item, DT_CENTER);
            }
            FlyoutKind::Bluetooth => {
                draw_text_line(
                    mem_dc,
                    &format!("{} ({} {})", l10n::tr("flyout.bt_header"), st.bt_radios, l10n::tr("flyout.bt_adapters")),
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

                if st.bt_devices.is_empty() {
                    draw_text_line(
                        mem_dc,
                        if st.bt_radios == 0 {
                            l10n::tr("flyout.bt_no_radio")
                        } else {
                            l10n::tr("flyout.bt_no_devices")
                        },
                        RECT { left: s(dpi, 16), top: s(dpi, 52), right: w - s(dpi, 16), bottom: s(dpi, 82) },
                        ink2,
                        f_item,
                        DT_LEFT,
                    );
                } else {
                    for (i, (name, conn)) in st.bt_devices.iter().take(5).enumerate() {
                        let y = s(dpi, 46) + (i as i32) * s(dpi, 32);
                        let row = RECT { left: s(dpi, 12), top: y, right: w - s(dpi, 12), bottom: y + s(dpi, 28) };
                        fill_round_rect(mem_dc, row, s(dpi, 5), card, Some(line));
                        draw_text_line(
                            mem_dc,
                            name,
                            RECT { left: row.left + s(dpi, 10), right: row.right - s(dpi, 56), ..row },
                            ink,
                            f_item,
                            DT_LEFT,
                        );
                        draw_text_line(
                            mem_dc,
                            if *conn { l10n::tr("flyout.bt_connected") } else { l10n::tr("flyout.bt_paired") },
                            RECT { left: row.right - s(dpi, 54), right: row.right - s(dpi, 8), ..row },
                            if *conn { accent } else { ink2 },
                            f_sub,
                            DT_RIGHT,
                        );
                    }
                }

                let bt_r = RECT { left: s(dpi, 14), top: h - s(dpi, 42), right: w / 2 - s(dpi, 4), bottom: h - s(dpi, 14) };
                let dev_r = RECT { left: w / 2 + s(dpi, 4), top: h - s(dpi, 42), right: w - s(dpi, 14), bottom: h - s(dpi, 14) };
                let b_id = st.hits.len();
                st.hits.push((bt_r, FlyoutHit::OpenBluetoothCpl));
                let d_id = st.hits.len();
                st.hits.push((dev_r, FlyoutHit::OpenDevicesCpl));
                fill_round_rect(mem_dc, bt_r, s(dpi, 6), if st.hover == Some(b_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, l10n::tr("flyout.bt_settings"), bt_r, ink, f_item, DT_CENTER);
                fill_round_rect(mem_dc, dev_r, s(dpi, 6), if st.hover == Some(d_id) { hover } else { card }, Some(line));
                draw_text_line(mem_dc, l10n::tr("flyout.devices_printers"), dev_r, ink, f_item, DT_CENTER);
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
            EndPaint(hwnd, &ps);
        }
    });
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
            let resize_kind = FLYOUT.with(|c| {
                let mut b = c.borrow_mut();
                let st = b.as_mut()?;
                let is_dark = !is_light_system_theme();
                st.is_dark = is_dark;
                st.tokens = ThemeTokens::for_mode(is_dark, false);
                st.dpi = next_dpi;
                (unsafe { IsWindowVisible(hwnd) != 0 }).then_some(st.kind)
            });
            if let Some(kind) = resize_kind {
                let geo = flyout_geometry(kind, next_dpi, current_work_area());
                unsafe {
                    let _ = SetWindowPos(hwnd, HWND_TOPMOST, geo.left, geo.top, geo.width(), geo.height(), SWP_SHOWWINDOW);
                }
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
            if is_open(FlyoutKind::Network) {
                net_flyout::on_wheel(hwnd, ((w >> 16) as u16) as i16);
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
                        let pct = (((x - bar.left).clamp(0, bar.width().max(1)) as u32) * 100)
                            / (bar.width().max(1) as u32);
                        let _ = set_master_volume(pct, false);
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.vol_pct = pct;
                                st.muted = false;
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::ToggleMute => {
                        let (vol, new_mute) = FLYOUT.with(|c| {
                            let mut b = c.borrow_mut();
                            if let Some(st) = b.as_mut() {
                                st.muted = !st.muted;
                                (st.vol_pct, st.muted)
                            } else {
                                (50, false)
                            }
                        });
                        let _ = set_master_volume(vol, new_mute);
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
                    FlyoutHit::OpenSoundCpl => {
                        hide();
                        shell_launch(r"C:\Windows\System32\control.exe", "mmsys.cpl");
                    }
                    FlyoutHit::OpenBluetoothCpl => {
                        hide();
                        if super::start_menu::StartMenuCapabilities::detect_live().s2c_settings {
                            shell_launch(r"C:\Windows\System32\s2c-settings.exe", "--page bluetooth");
                        } else {
                            super::control_route::Setting::Bluetooth.open();
                        }
                    }
                    FlyoutHit::OpenDevicesCpl => {
                        hide();
                        shell_launch("shell:::{A8A91A66-3A7D-4424-8D24-04E180695C7A}", "");
                    }
                    FlyoutHit::RefreshBt => {
                        let (radios, devs) = query_bluetooth_devices();
                        FLYOUT.with(|c| {
                            if let Some(st) = c.borrow_mut().as_mut() {
                                st.bt_radios = radios;
                                st.bt_devices = devs;
                            }
                        });
                        unsafe { let _ = InvalidateRect(hwnd, null(), 0); }
                    }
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

// === Core Audio Master Volume via COM (zero extra DLL imports!) ===
const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE_0395_E52F_467C_8E3D_C457_9291_692E);
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA956_64D2_9614_4F35_A746_DE8D_B636_17E6);
const IID_IAUDIO_ENDPOINT_VOLUME: GUID = GUID::from_u128(0x5CDF_2C82_841E_4546_9722_0CF7_4078_229A);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoCreateInstance(
        rclsid: *const GUID,
        outer: *mut c_void,
        ctx: u32,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
}

unsafe fn with_endpoint_volume<T>(f: impl FnOnce(*mut c_void) -> T) -> Option<T> {
    let mut enum_raw: *mut c_void = null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            null_mut(),
            23, // CLSCTX_ALL
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut enum_raw,
        )
    };
    if hr.is_err() || enum_raw.is_null() {
        return None;
    }
    let enum_vtbl = unsafe { *(enum_raw as *const *const *const c_void) };
    // IMMDeviceEnumerator::GetDefaultAudioEndpoint is slot 4 (0:QI,1:AR,2:Rel,3:Enum,4:GetDefault)
    type GetDefaultFn = unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    let get_def: GetDefaultFn = unsafe { std::mem::transmute(*enum_vtbl.add(4)) };
    let rel_enum: ReleaseFn = unsafe { std::mem::transmute(*enum_vtbl.add(2)) };
    let mut dev_raw: *mut c_void = null_mut();
    let hr_dev = unsafe { get_def(enum_raw, 0, 1, &mut dev_raw) }; // eRender=0, eMultimedia=1
    unsafe { let _ = rel_enum(enum_raw); }
    if hr_dev.is_err() || dev_raw.is_null() {
        return None;
    }
    let dev_vtbl = unsafe { *(dev_raw as *const *const *const c_void) };
    // IMMDevice::Activate is slot 3
    type ActivateFn = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut c_void) -> HRESULT;
    let activate: ActivateFn = unsafe { std::mem::transmute(*dev_vtbl.add(3)) };
    let rel_dev: ReleaseFn = unsafe { std::mem::transmute(*dev_vtbl.add(2)) };
    let mut vol_raw: *mut c_void = null_mut();
    let hr_vol = unsafe { activate(dev_raw, &IID_IAUDIO_ENDPOINT_VOLUME, 23, null_mut(), &mut vol_raw) };
    unsafe { let _ = rel_dev(dev_raw); }
    if hr_vol.is_err() || vol_raw.is_null() {
        return None;
    }
    let out = f(vol_raw);
    let vol_vtbl = unsafe { *(vol_raw as *const *const *const c_void) };
    let rel_vol: ReleaseFn = unsafe { std::mem::transmute(*vol_vtbl.add(2)) };
    unsafe { let _ = rel_vol(vol_raw); }
    Some(out)
}

pub fn query_master_volume() -> Option<(u32, bool)> {
    unsafe {
        with_endpoint_volume(|vol| {
            let vtbl = *(vol as *const *const *const c_void);
            // IAudioEndpointVolume: slot 9 = GetMasterVolumeLevelScalar, slot 15 = GetMute
            type GetScalarFn = unsafe extern "system" fn(*mut c_void, *mut f32) -> HRESULT;
            type GetMuteFn = unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT;
            let get_scalar: GetScalarFn = std::mem::transmute(*vtbl.add(9));
            let get_mute: GetMuteFn = std::mem::transmute(*vtbl.add(15));
            let mut level = 0.5f32;
            let mut muted = 0i32;
            let _ = get_scalar(vol, &mut level);
            let _ = get_mute(vol, &mut muted);
            ((level.clamp(0.0, 1.0) * 100.0).round() as u32, muted != 0)
        })
    }
}

pub fn set_master_volume(pct: u32, muted: bool) -> bool {
    unsafe {
        with_endpoint_volume(|vol| {
            let vtbl = *(vol as *const *const *const c_void);
            // slot 7 = SetMasterVolumeLevelScalar, slot 14 = SetMute
            type SetScalarFn = unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> HRESULT;
            type SetMuteFn = unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> HRESULT;
            let set_scalar: SetScalarFn = std::mem::transmute(*vtbl.add(7));
            let set_mute: SetMuteFn = std::mem::transmute(*vtbl.add(14));
            let _ = set_scalar(vol, (pct.min(100) as f32) / 100.0, null());
            let _ = set_mute(vol, i32::from(muted), null());
        })
        .is_some()
    }
}

// === Dynamic BluetoothApis.dll Radio & Paired Device Query ===
pub fn query_bluetooth_devices() -> (u32, Vec<(String, bool)>) {
    #[repr(C)]
    struct BtFindRadioParams {
        dw_size: u32,
    }
    #[repr(C)]
    struct BtDeviceSearchParams {
        dw_size: u32,
        f_return_authenticated: i32,
        f_return_remembered: i32,
        f_return_unknown: i32,
        f_return_connected: i32,
        f_issue_inquiry: i32,
        c_timeout_multiplier: u8,
        h_radio: *mut c_void,
    }
    #[repr(C)]
    struct BtDeviceInfo {
        dw_size: u32,
        address: u64,
        ul_class_of_device: u32,
        f_connected: i32,
        f_remembered: i32,
        f_authenticated: i32,
        st_last_seen: SYSTEMTIME,
        st_last_used: SYSTEMTIME,
        sz_name: [u16; 248],
    }

    let dll = wide("BluetoothApis.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return (0, Vec::new());
    }
    let mut radios = 0u32;
    let mut devices = Vec::new();
    unsafe {
        type FindFirstRadioFn = unsafe extern "system" fn(*const BtFindRadioParams, *mut *mut c_void) -> *mut c_void;
        type FindNextRadioFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type FindCloseFn = unsafe extern "system" fn(*mut c_void) -> i32;
        type FindFirstDevFn = unsafe extern "system" fn(*const BtDeviceSearchParams, *mut BtDeviceInfo) -> *mut c_void;
        type FindNextDevFn = unsafe extern "system" fn(*mut c_void, *mut BtDeviceInfo) -> i32;

        let p_fr = GetProcAddress(hmod, c"BluetoothFindFirstRadio".as_ptr());
        let p_nr = GetProcAddress(hmod, c"BluetoothFindNextRadio".as_ptr());
        let p_cr = GetProcAddress(hmod, c"BluetoothFindRadioClose".as_ptr());
        let p_fd = GetProcAddress(hmod, c"BluetoothFindFirstDevice".as_ptr());
        let p_nd = GetProcAddress(hmod, c"BluetoothFindNextDevice".as_ptr());
        let p_cd = GetProcAddress(hmod, c"BluetoothFindDeviceClose".as_ptr());

        if !p_fr.is_null() && !p_nr.is_null() && !p_cr.is_null() {
            let find_first_r: FindFirstRadioFn = std::mem::transmute(p_fr);
            let find_next_r: FindNextRadioFn = std::mem::transmute(p_nr);
            let close_r: FindCloseFn = std::mem::transmute(p_cr);
            let params = BtFindRadioParams { dw_size: size_of::<BtFindRadioParams>() as u32 };
            let mut hradio: *mut c_void = null_mut();
            let hfind = find_first_r(&params, &mut hradio);
            if !hfind.is_null() {
                loop {
                    radios += 1;
                    if !hradio.is_null() {
                        let _ = super::ffi::CloseHandle(hradio);
                    }
                    hradio = null_mut();
                    if find_next_r(hfind, &mut hradio) == 0 {
                        break;
                    }
                }
                let _ = close_r(hfind);
            }
        }
        if !p_fd.is_null() && !p_nd.is_null() && !p_cd.is_null() {
            let find_first_d: FindFirstDevFn = std::mem::transmute(p_fd);
            let find_next_d: FindNextDevFn = std::mem::transmute(p_nd);
            let close_d: FindCloseFn = std::mem::transmute(p_cd);
            let sp = BtDeviceSearchParams {
                dw_size: size_of::<BtDeviceSearchParams>() as u32,
                f_return_authenticated: 1,
                f_return_remembered: 1,
                f_return_unknown: 0,
                f_return_connected: 1,
                f_issue_inquiry: 0,
                c_timeout_multiplier: 1,
                h_radio: null_mut(),
            };
            let mut info: BtDeviceInfo = std::mem::zeroed();
            info.dw_size = size_of::<BtDeviceInfo>() as u32;
            let hfind = find_first_d(&sp, &mut info);
            if !hfind.is_null() {
                loop {
                    let name = super::ffi::from_wide_nul(&info.sz_name);
                    if !name.is_empty() {
                        devices.push((name, info.f_connected != 0));
                    }
                    if devices.len() >= 16 || find_next_d(hfind, &mut info) == 0 {
                        break;
                    }
                }
                let _ = close_d(hfind);
            }
        }
        let _ = FreeLibrary(hmod);
    }
    (radios, devices)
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
                let r = flyout_geometry(kind, dpi, Some(work));
                assert!(r.left >= work.left && r.top >= work.top, "{kind:?}@{dpi}");
                assert!(r.right <= work.right && r.bottom <= work.bottom, "{kind:?}@{dpi}");
                assert_eq!(work.right - r.right, s(dpi, 8), "{kind:?}@{dpi}");
                assert_eq!(work.bottom - r.bottom, s(dpi, 8), "{kind:?}@{dpi}");
            }
        }
        let net = flyout_geometry(FlyoutKind::Network, 96, Some(work));
        assert!(net.width() >= 300 && net.height() >= 340);
        assert_eq!(flyout_size_dip(FlyoutKind::Network), (332, 400));
    }

    #[test]
    fn calendar_math_is_correct() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(day_of_week(2026, 12, 17), 4); // Thursday
    }
}
