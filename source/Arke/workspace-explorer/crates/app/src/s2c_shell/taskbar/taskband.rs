//! The window that `ITaskbarList` talks to.
//!
//! `explorerframe.dll` finds it in the property `TaskbandHWND` of `Shell_TrayWnd`. Without it every
//! call fails (`HrInit` answers E_NOTIMPL): no program could show a progress or take its window off
//! the taskbar, and a WinUI program that sets `AppWindow.IsShownInSwitchers` ended its set-up with
//! an exception. Windows' own AutoPlay window came up empty for that reason.
//!
//! `AddTab`, `DeleteTab` and `ActivateTab` wait for the answer without a limit, and such a message
//! can come in while the state of the taskbar is in use. So nothing here touches that state: this
//! module keeps its own table and posts the rest. The message numbers are those of build 29716.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr::{null, null_mut};

use s2c_ipc_contract::ThemeTokens;
use windows::Win32::Foundation::{HANDLE, HWND as WinHandle};
use windows::Win32::UI::Shell::{
    TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NORMAL, TBPF_PAUSED, TBPFLAG,
};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOTOWNER, GetPropW, RemovePropW, SetPropW};
use windows::core::{PCWSTR, w};

use super::super::ffi::{self, HICON, HWND, LPARAM, LRESULT, RECT, WM_USER, WPARAM, wide};
use super::picture::Picture;

const PROPERTY: PCWSTR = w!("TaskbandHWND");
/// `DeleteTab` leaves this on the window of the program and `AddTab` takes it away. It outlives a
/// restart of the shell.
const DELETED: PCWSTR = w!("ITaskList_Deleted");

/// Posted to the taskbar: the list of its buttons may have changed.
pub(super) const WM_LIST_CHANGED: u32 = ffi::WM_APP + 0x277;

const SET_ACTIVE_ALT: u32 = WM_USER + 0x32;
const MARK_FULL_SCREEN: u32 = WM_USER + 0x3c;
const SET_PROGRESS_VALUE: u32 = WM_USER + 0x40;
const SET_PROGRESS_STATE: u32 = WM_USER + 0x41;
const SET_OVERLAY_ICON: u32 = WM_USER + 0x4f;
/// The interface scales a progress to 1..=0xFFFD while it runs, and sends this at its end.
const COMPLETE: u32 = 0xfffe;
/// The table keeps half percents. A button cannot show more.
const FULL: u8 = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Progress {
    #[default]
    None,
    /// At work, and nobody knows for how long.
    Waiting,
    Normal,
    Paused,
    Failed,
}

impl Progress {
    fn from_flags(flags: u32) -> Self {
        let has = |flag: TBPFLAG| flags & flag.0 as u32 != 0;
        if has(TBPF_ERROR) {
            Self::Failed
        } else if has(TBPF_PAUSED) {
            Self::Paused
        } else if has(TBPF_NORMAL) {
            Self::Normal
        } else if has(TBPF_INDETERMINATE) {
            Self::Waiting
        } else {
            Self::None
        }
    }
}

/// What a program, or Windows for it, wants to see on the button of a window.
#[derive(Default)]
struct Mark {
    progress: Progress,
    done: u8,
    asks: bool,
    /// `AddTab`, which also gives a button to a window that has none by its style.
    wanted: bool,
    overlay: Option<Picture>,
}

impl Mark {
    fn set_value(&mut self, value: u32) -> bool {
        let before = (self.progress, self.done);
        self.done = ((value.min(COMPLETE) * u32::from(FULL) + COMPLETE / 2) / COMPLETE) as u8;
        if matches!(self.progress, Progress::None | Progress::Waiting) {
            self.progress = Progress::Normal;
        }
        before != (self.progress, self.done)
    }

    fn set_state(&mut self, flags: u32) -> bool {
        let before = (self.progress, self.done);
        self.progress = Progress::from_flags(flags);
        if self.progress == Progress::None {
            self.done = 0;
        }
        before != (self.progress, self.done)
    }

    fn says_nothing(&self) -> bool {
        self.progress == Progress::None && !self.asks && !self.wanted && self.overlay.is_none()
    }
}

/// The same for painting. The picture stays with the table.
#[derive(Clone, Copy, Debug)]
pub(super) struct Look {
    progress: Progress,
    done: u8,
    /// The window asked for attention and has not been in front since.
    pub(super) asks: bool,
    pub(super) overlay: HICON,
}

thread_local! {
    static BAND: Cell<HWND> = const { Cell::new(null_mut()) };
    static TRAY: Cell<HWND> = const { Cell::new(null_mut()) };
    static SHELL_HOOK: Cell<u32> = const { Cell::new(0) };
    /// `WM_LIST_CHANGED` is on its way.
    static POSTED: Cell<bool> = const { Cell::new(false) };
    static MARKS: RefCell<HashMap<usize, Mark>> = RefCell::new(HashMap::new());
}

/// Gives the taskbar its window for `ITaskbarList`. Both belong to this thread.
pub(super) fn attach(tray: HWND) {
    let class = wide("MSTaskSwWClass");
    let hook = wide("SHELLHOOK");
    // SAFETY: the strings live through these calls and the procedure for good. A second
    // registration of the class fails and leaves the first one, which is the same.
    let band = unsafe {
        SHELL_HOOK.set(ffi::RegisterWindowMessageW(hook.as_ptr()));
        let module = ffi::GetModuleHandleW(null());
        let wc = ffi::WNDCLASSEXW {
            cb_size: size_of::<ffi::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(procedure),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: module,
            h_icon: null_mut(),
            h_cursor: null_mut(),
            hbr_background: null_mut(),
            lpsz_menu_name: null(),
            lpsz_class_name: class.as_ptr(),
            h_icon_sm: null_mut(),
        };
        ffi::RegisterClassExW(&raw const wc);
        ffi::CreateWindowExW(
            0,
            class.as_ptr(),
            null(),
            ffi::WS_CHILD,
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
    if band.is_null() {
        let error = std::io::Error::last_os_error();
        log::error!("s2c-taskband: no window for ITaskbarList: {error}");
        return;
    }
    TRAY.set(tray);
    BAND.set(band);
    POSTED.set(false);
    // SAFETY: both windows are alive and belong to this thread.
    if let Err(error) = unsafe { SetPropW(WinHandle(tray), PROPERTY, Some(HANDLE(band))) } {
        log::error!("s2c-taskband: programs do not find the taskbar: {error}");
    }
}

pub(super) fn detach() {
    let (tray, band) = (TRAY.replace(null_mut()), BAND.replace(null_mut()));
    if !band.is_null() {
        // SAFETY: the windows of `attach`, on the same thread. Either can be gone already.
        unsafe {
            let _ = RemovePropW(WinHandle(tray), PROPERTY);
            ffi::DestroyWindow(band);
        }
    }
    MARKS.with_borrow_mut(HashMap::clear);
}

/// The list of buttons is about to be read again.
pub(super) fn reading() {
    POSTED.set(false);
}

fn list_changed() {
    if !POSTED.replace(true) {
        // SAFETY: a message without pointers to a window of this thread.
        unsafe {
            ffi::PostMessageW(TRAY.get(), WM_LIST_CHANGED, 0, 0);
        }
    }
}

fn is_window(hwnd: HWND) -> bool {
    // SAFETY: only asks whether the handle names a window.
    !hwnd.is_null() && unsafe { ffi::IsWindow(hwnd) } != 0
}

/// `change` says whether the button looks different afterwards.
fn edit(hwnd: HWND, change: impl FnOnce(&mut Mark) -> bool) {
    if is_window(hwnd)
        && MARKS.with_borrow_mut(|marks| change(marks.entry(hwnd as usize).or_default()))
    {
        // SAFETY: asks for a repaint of a window of this thread.
        unsafe {
            ffi::InvalidateRect(TRAY.get(), null(), 0);
        }
    }
}

/// What the program itself said about a button for this window.
pub(super) fn wish(hwnd: HWND) -> Option<bool> {
    // SAFETY: a lookup by name. The handle may be stale.
    if !unsafe { GetPropW(WinHandle(hwnd), DELETED) }.is_invalid() {
        return Some(false);
    }
    let wanted =
        MARKS.with_borrow(|marks| marks.get(&(hwnd as usize)).is_some_and(|mark| mark.wanted));
    wanted.then_some(true)
}

pub(super) fn look(hwnd: HWND) -> Look {
    MARKS.with_borrow(|marks| {
        let mark = marks.get(&(hwnd as usize));
        Look {
            progress: mark.map_or(Progress::None, |mark| mark.progress),
            done: mark.map_or(0, |mark| mark.done),
            asks: mark.is_some_and(|mark| mark.asks),
            overlay: mark
                .and_then(|mark| mark.overlay.as_ref())
                .map_or(null_mut(), Picture::icon),
        }
    })
}

/// A dialog asks, and is answered, for the window that has the button.
fn with_button(hwnd: HWND) -> HWND {
    // SAFETY: follows owners, with null for a stale handle.
    unsafe { ffi::GetAncestor(hwnd, GA_ROOTOWNER.0) }
}

/// `FlashWindowEx`: the window asks for attention until it has been in front.
pub(super) fn flash(hwnd: HWND, front: HWND) {
    let window = with_button(hwnd);
    if window != with_button(front) {
        edit(window, |mark| !std::mem::replace(&mut mark.asks, true));
    }
}

pub(super) fn in_front(hwnd: HWND) {
    let window = with_button(hwnd);
    if look(window).asks {
        edit(window, |mark| std::mem::replace(&mut mark.asks, false));
    }
}

/// Programs wait for this message before they use the interface: the window has a new button.
pub(super) fn made_buttons(windows: &[HWND]) {
    if windows.is_empty() {
        return;
    }
    let name = wide("TaskbarButtonCreated");
    // SAFETY: registers a name and posts a message without pointers.
    unsafe {
        let message = ffi::RegisterWindowMessageW(name.as_ptr());
        for &hwnd in windows {
            ffi::PostMessageW(hwnd, message, 0, 0);
        }
    }
}

/// Windows that asked for a button. The caller looks whether they can be seen.
pub(super) fn wanted() -> Vec<HWND> {
    MARKS.with_borrow(|marks| {
        marks
            .iter()
            .filter(|(_, mark)| mark.wanted)
            .map(|(&hwnd, _)| hwnd as HWND)
            .collect()
    })
}

/// Drops what belongs to windows that are gone, and what says nothing.
pub(super) fn tidy() {
    MARKS.with_borrow_mut(|marks| {
        marks.retain(|&hwnd, mark| !mark.says_nothing() && is_window(hwnd as HWND));
    });
}

/// `share` percent of one colour over the other.
fn mix(over: u32, under: u32, share: u32) -> u32 {
    let channel = |shift: u32| {
        let (a, b) = ((over >> shift) & 0xff, (under >> shift) & 0xff);
        ((a * share + b * (100 - share)) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// Background and lower edge of the button of a window that asks for attention.
pub(super) fn asking(tokens: &ThemeTokens) -> (u32, u32) {
    (mix(tokens.io, tokens.card, 28), tokens.io)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Bar {
    pub(super) track: RECT,
    pub(super) done: RECT,
    pub(super) track_color: u32,
    pub(super) color: u32,
}

/// The progress along the lower edge of a button. The colours are 0xRRGGBB.
pub(super) fn bar(look: &Look, edge: RECT, tokens: &ThemeTokens) -> Option<Bar> {
    let color = match look.progress {
        Progress::None => return None,
        Progress::Waiting => mix(tokens.net, tokens.card, 55),
        Progress::Normal => tokens.net,
        Progress::Paused => tokens.io,
        Progress::Failed => tokens.danger,
    };
    let done = if look.progress == Progress::Waiting {
        FULL
    } else {
        look.done.min(FULL)
    };
    let width = (edge.right - edge.left).max(0);
    Some(Bar {
        track: edge,
        done: RECT {
            right: edge.left + width * i32::from(done) / i32::from(FULL),
            ..edge
        },
        track_color: tokens.line_strong,
        color,
    })
}

// SAFETY: the procedure of the window of `attach`. It runs on the thread of the taskbar.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != 0 && msg == SHELL_HOOK.get() {
        // The words of the system's shell hook, but the window neither appeared nor went away.
        match w {
            ffi::HSHELL_WINDOWCREATED => edit(l as HWND, |mark| {
                mark.wanted = true;
                false
            }),
            ffi::HSHELL_WINDOWDESTROYED => edit(l as HWND, |mark| {
                mark.wanted = false;
                false
            }),
            _ => {}
        }
        list_changed();
        return 0;
    }
    match msg {
        SET_PROGRESS_VALUE => edit(w as HWND, |mark| mark.set_value(l as u32)),
        SET_PROGRESS_STATE => edit(w as HWND, |mark| mark.set_state(l as u32)),
        SET_OVERLAY_ICON => {
            let picture = Picture::copy(l as HICON);
            edit(w as HWND, |mark| {
                let had = std::mem::replace(&mut mark.overlay, picture).is_some();
                had || mark.overlay.is_some()
            });
        }
        SET_ACTIVE_ALT | MARK_FULL_SCREEN => list_changed(),
        // The rest is about thumbnails and tabs, which this taskbar does not have.
        // SAFETY: the parameters go on as they came from USER32.
        _ => return unsafe { ffi::DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::super::stage::{self, window};
    use super::*;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{ITaskbarList4, TBPF_NOPROGRESS, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, HICON as IconHandle, IDI_WARNING, LoadIconW, MSG, PM_REMOVE, PeekMessageW,
    };

    #[test]
    fn a_value_ends_the_waiting_and_keeps_a_pause_or_a_failure() {
        let mut mark = Mark::default();
        assert!(mark.set_value(1));
        assert_eq!((mark.progress, mark.done), (Progress::Normal, 0));
        assert!(!mark.set_value(2), "far less than half a percent more");
        assert!(mark.set_value(COMPLETE / 2));
        assert_eq!(mark.done, FULL / 2);
        assert!(mark.set_value(u32::MAX));
        assert_eq!(mark.done, FULL);
        for (flags, state) in [
            (8, Progress::Paused),
            (4, Progress::Failed),
            (12, Progress::Failed),
        ] {
            mark.set_state(flags);
            mark.set_value(COMPLETE / 4);
            assert_eq!((mark.progress, mark.done), (state, FULL / 4));
        }
        mark.set_state(1);
        assert_eq!(mark.progress, Progress::Waiting);
        mark.set_value(COMPLETE);
        assert_eq!((mark.progress, mark.done), (Progress::Normal, FULL));
        assert!(mark.set_state(0));
        assert_eq!((mark.progress, mark.done), (Progress::None, 0));
        assert!(!mark.set_state(0));
        assert!(mark.says_nothing());
    }

    #[test]
    fn the_bar_grows_with_the_progress_and_fills_the_edge_while_waiting() {
        let edge = RECT {
            left: 10,
            top: 37,
            right: 110,
            bottom: 40,
        };
        let tokens = ThemeTokens::DARK_ARGUS;
        let part = |progress, done| {
            let look = Look {
                progress,
                done,
                asks: false,
                overlay: null_mut(),
            };
            bar(&look, edge, &tokens)
        };
        assert_eq!(part(Progress::None, 100), None);
        let half = part(Progress::Normal, 100).unwrap();
        assert_eq!(
            (half.track, half.done.left, half.done.right),
            (edge, 10, 60)
        );
        assert_eq!(part(Progress::Failed, 0).unwrap().done.right, 10);
        assert_eq!(part(Progress::Paused, FULL).unwrap().done, edge);
        assert_eq!(part(Progress::Waiting, 0).unwrap().done, edge);
        let colors = [
            Progress::Waiting,
            Progress::Normal,
            Progress::Paused,
            Progress::Failed,
        ]
        .map(|progress| part(progress, 1).unwrap().color);
        for (i, color) in colors.iter().enumerate() {
            assert!(!colors[..i].contains(color));
        }
    }

    #[test]
    fn colours_mix_channel_by_channel() {
        assert_eq!(mix(0xff_00_80, 0x00_ff_80, 50), 0x7f_7f_80);
        assert_eq!(mix(0x12_34_56, 0xff_ff_ff, 100), 0x12_34_56);
        assert_eq!(mix(0x12_34_56, 0xff_ff_ff, 0), 0xff_ff_ff);
    }

    /// Runs what was posted to this thread and counts the notes to the taskbar.
    fn pump(tray: HWND) -> usize {
        let mut notes = 0;
        let mut msg = MSG::default();
        // SAFETY: the messages of this thread.
        while unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.hwnd.0 == tray && msg.message == WM_LIST_CHANGED {
                notes += 1;
                reading();
            }
            // SAFETY: as above.
            unsafe {
                DispatchMessageW(&raw const msg);
            }
        }
        notes
    }

    /// The interface of Windows itself, from the first call to the window of this module.
    #[test]
    fn the_interface_of_windows_reaches_the_taskbar() {
        let Some(stage) = stage::Tray::new(stage::plain) else {
            return;
        };
        let tray = stage.hwnd;
        let program = window("s2c-taskband-program");
        // SAFETY: COM on a thread of the test. Every interface goes before it.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let list: ITaskbarList4 =
                CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).unwrap();
            let target = WinHandle(program);
            assert_eq!(list.HrInit().unwrap_err().code().0 as u32, 0x8000_4001);

            attach(tray);
            list.HrInit().expect("the taskbar is there");
            assert_eq!(wish(program), None);
            list.DeleteTab(target).unwrap();
            assert_eq!(wish(program), Some(false));
            list.AddTab(target).unwrap();
            assert_eq!(wish(program), Some(true));
            list.ActivateTab(target).unwrap();
            assert_eq!(pump(tray), 1, "three calls, one note");
            list.DeleteTab(target).unwrap();
            assert_eq!(pump(tray), 1);
            assert_eq!(wish(program), Some(false));

            list.SetProgressValue(target, 1, 4).unwrap();
            pump(tray);
            let now = look(program);
            assert_eq!((now.progress, now.done), (Progress::Normal, FULL / 4));
            list.SetProgressState(target, TBPF_PAUSED).unwrap();
            pump(tray);
            let now = look(program);
            assert_eq!((now.progress, now.done), (Progress::Paused, FULL / 4));
            list.SetProgressValue(target, 9, 9).unwrap();
            pump(tray);
            assert_eq!(look(program).done, FULL);
            list.SetProgressState(target, TBPF_NOPROGRESS).unwrap();
            pump(tray);
            assert_eq!(look(program).progress, Progress::None);

            let icon = LoadIconW(None, IDI_WARNING).unwrap();
            list.SetOverlayIcon(target, icon, w!("careful")).unwrap();
            let shown = look(program).overlay;
            assert!(!shown.is_null() && shown != icon.0, "a copy of its own");
            list.SetOverlayIcon(target, IconHandle::default(), PCWSTR::null())
                .unwrap();
            assert!(look(program).overlay.is_null());
            list.MarkFullscreenWindow(target, true).unwrap();
            assert_eq!(pump(tray), 1);

            tidy();
            assert!(MARKS.with_borrow(HashMap::is_empty));
            detach();
            assert_eq!(list.HrInit().unwrap_err().code().0 as u32, 0x8000_4001);
            drop(list);
            ffi::DestroyWindow(program);
            CoUninitialize();
        }
    }

    #[test]
    fn a_request_for_attention_lasts_until_the_window_was_in_front() {
        let (asking, other) = (
            window("s2c-taskband-program"),
            window("s2c-taskband-program"),
        );
        flash(asking, asking);
        assert!(!look(asking).asks, "it is in front already");
        flash(asking, other);
        assert!(look(asking).asks);
        in_front(other);
        tidy();
        assert!(look(asking).asks);
        in_front(asking);
        assert!(!look(asking).asks);
        flash(asking, other);
        // SAFETY: the windows of this test.
        unsafe {
            ffi::DestroyWindow(asking);
            ffi::DestroyWindow(other);
        }
        tidy();
        assert!(
            MARKS.with_borrow(HashMap::is_empty),
            "nothing stays of a window that is gone"
        );
    }
}
