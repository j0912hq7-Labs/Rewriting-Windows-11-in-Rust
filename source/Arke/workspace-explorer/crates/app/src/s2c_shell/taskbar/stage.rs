//! Windows for the tests of the taskbar. None of them becomes visible.
use std::ptr::{null, null_mut};

use parking_lot::{Mutex, MutexGuard};

use super::super::ffi::{self, HWND, LPARAM, LRESULT, WPARAM, wide};

pub(super) type Procedure = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// The libraries of Windows look for one taskbar on the desktop.
static ONE_TASKBAR: Mutex<()> = Mutex::new(());

// SAFETY: a procedure for windows that do nothing.
pub(super) unsafe extern "system" fn plain(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passed on from USER32.
    unsafe { ffi::DefWindowProcW(h, msg, w, l) }
}

pub(super) fn window(class: &str) -> HWND {
    let class = wide(class);
    // SAFETY: the strings live through both calls. A second registration changes nothing.
    unsafe {
        let wc = ffi::WNDCLASSEXW {
            cb_size: size_of::<ffi::WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wnd_proc: Some(plain),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: ffi::GetModuleHandleW(null()),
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
            ffi::WS_POPUP,
            10,
            20,
            300,
            40,
            null_mut(),
            null_mut(),
            wc.h_instance,
            null_mut(),
        )
    }
}

/// A `Shell_TrayWnd` that `shell32.dll` and `explorerframe.dll` find.
pub(super) struct Tray {
    pub(super) hwnd: HWND,
    _one: MutexGuard<'static, ()>,
}

impl Tray {
    /// None on a desktop that has a taskbar already: the test needs one of its own.
    #[expect(clippy::print_stderr, reason = "a test that checked nothing says so")]
    pub(super) fn new(procedure: Procedure) -> Option<Self> {
        const GWLP_WNDPROC: i32 = -4;
        let one = ONE_TASKBAR.lock();
        let tray = Self {
            hwnd: window("Shell_TrayWnd"),
            _one: one,
        };
        let class = wide("Shell_TrayWnd");
        // SAFETY: a lookup, and the procedure of a window made above.
        let found = unsafe {
            ffi::SetWindowLongPtrW(tray.hwnd, GWLP_WNDPROC, procedure as usize as isize);
            ffi::FindWindowW(class.as_ptr(), null())
        };
        if found != tray.hwnd {
            eprintln!("not checked: this desktop has a taskbar. Run it on one of its own.");
            return None;
        }
        Some(tray)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the window of `new`, on the same thread.
        unsafe {
            ffi::DestroyWindow(self.hwnd);
        }
    }
}
