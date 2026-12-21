//! Native RunFileDlg owns a modal message loop. Focus and position it on
//! that very STA. An Edit control with thread-local focus is insufficient
//! when a DWM-cloaked CoreWindow owns the system foreground queue.
use super::ffi::{self, HWND, RECT};
use std::cell::Cell;
use std::ptr::{null, null_mut};
pub(super) mod gate;
use windows::Win32::Foundation::{HWND as WinHandle, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, KillTimer, SetTimer};
use windows::core::BOOL;

const WM_NEXTDLGCTL: u32 = 0x0028;

fn work_area() -> RECT {
    let mut work = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes only the supplied work-area rectangle.
    if unsafe { ffi::SystemParametersInfoW(ffi::SPI_GETWORKAREA, 0, (&raw mut work).cast(), 0) }
        == 0
        || work.width() <= 0
        || work.height() <= 0
    {
        // SAFETY: querying primary screen dimensions requires no borrowed memory.
        work = unsafe {
            RECT {
                left: 0,
                top: 0,
                right: ffi::GetSystemMetrics(ffi::SM_CXSCREEN),
                bottom: ffi::GetSystemMetrics(ffi::SM_CYSCREEN),
            }
        };
    }
    work
}

fn origin(work: RECT, width: i32, height: i32, dpi: i32) -> (i32, i32) {
    let gap = (8 * dpi.clamp(72, 960) + 48) / 96;
    let dx = (work.width() - width).max(0);
    let dy = (work.height() - height).max(0);
    (work.left + gap.min(dx), work.top + (dy - gap).max(0))
}

pub(super) fn position(width: i32, height: i32) -> (i32, i32) {
    origin(
        work_area(),
        width,
        height,
        super::security_cli::live_window_dpi(null_mut()),
    )
}

fn place(window: HWND) {
    let mut rect = RECT::default();
    // SAFETY: window is the native modal window on this thread. Changes
    // to its placement must neither activate nor resize it.
    if unsafe { ffi::GetWindowRect(window, &raw mut rect) } != 0 {
        let (x, y) = origin(
            work_area(),
            rect.width(),
            rect.height(),
            super::security_cli::live_window_dpi(window),
        );
        // SAFETY: the dialog belongs to this thread. No Rust borrow spans USER32.
        unsafe {
            let _ = ffi::SetWindowPos(
                window,
                null_mut(),
                x,
                y,
                0,
                0,
                ffi::SWP_NOACTIVATE | ffi::SWP_NOSIZE | ffi::SWP_NOZORDER,
            );
        }
    }
}

fn child(window: HWND, class: &str) -> HWND {
    if window.is_null() {
        return null_mut();
    }
    let name = ffi::wide(class);
    // SAFETY: name is NUL-terminated. The parent belongs to RunFileDlg.
    unsafe { ffi::FindWindowExW(window, null_mut(), name.as_ptr(), null()) }
}

pub(super) fn edit(window: HWND) -> HWND {
    let combo = child(window, "ComboBox");
    let combo = if combo.is_null() {
        child(child(window, "ComboBoxEx32"), "ComboBox")
    } else {
        combo
    };
    if combo.is_null() {
        child(window, "Edit")
    } else {
        child(combo, "Edit")
    }
}

unsafe extern "system" fn find(hwnd: WinHandle, context: LPARAM) -> BOOL {
    if context.0 == 0 || hwnd.0.is_null() {
        return BOOL(1);
    }
    let mut class = [0u16; 32];
    // SAFETY: EnumThreadWindows yielded a handle owned by this thread.
    if unsafe { ffi::IsWindowVisible(hwnd.0) } == 0 {
        return BOOL(1);
    }
    // SAFETY: class is a live array of the stated length.
    let n = unsafe { ffi::GetClassNameW(hwnd.0, class.as_mut_ptr(), class.len() as i32) };
    if n == 6 && class[..6].iter().copied().eq("#32770".encode_utf16()) && !edit(hwnd.0).is_null() {
        // SAFETY: synchronous enumeration receives a stack HWND out pointer.
        unsafe { *(context.0 as *mut HWND) = hwnd.0 };
        return BOOL(0);
    }
    BOOL(1)
}

fn foreground() -> HWND {
    // SAFETY: transient null handles are explicitly allowed.
    unsafe { ffi::GetForegroundWindow() }
}

fn verified(dialog: HWND, field: HWND, front: HWND, focused: HWND) -> bool {
    !dialog.is_null() && !field.is_null() && dialog == front && field == focused
}

fn activate(dialog: HWND, tid: u32, field: HWND) -> bool {
    if field.is_null() {
        return false;
    }
    let front = foreground();
    let focused = super::keyboard::focused(tid);
    if verified(dialog, field, front, focused) {
        return true;
    }
    // SAFETY: both target HWNDs belong to the running STA. No queue is
    // attached to another process and no synthetic input is generated.
    unsafe {
        let _ = ffi::SetForegroundWindow(dialog);
        let _ = ffi::SetActiveWindow(dialog);
        if focused != field {
            let _ = ffi::SetFocus(field);
        }
    }
    let now = super::keyboard::focused(tid);
    if now != field {
        // SAFETY: only a same-dialog HWND, not a pointer, crosses this queue.
        unsafe {
            let _ = ffi::PostMessageW(dialog, WM_NEXTDLGCTL, field as usize, 1);
        }
    }
    verified(dialog, field, foreground(), now)
}

pub(super) fn builtin(window: HWND, field: HWND) {
    // SAFETY: called by the thread that constructed the fallback dialog.
    let tid = unsafe { ffi::GetCurrentThreadId() };
    gate::publish(window, tid);
    let granted = activate(window, tid, field);
    log::info!(
        "s2c-run: builtin dialog={:#x} input_verified={granted}",
        window as usize
    );
}

#[derive(Clone, Copy)]
struct Probe {
    timer: usize,
    tid: u32,
    initial: usize,
    dialog: usize,
    start: u64,
    shown: u64,
    raised: bool,
}

thread_local! {
    static PROBE:Cell<Option<Probe>>=const{Cell::new(None)};
}

pub(super) struct Watch;
impl Watch {
    pub(super) fn arm() -> Self {
        // SAFETY: the callback runs only on this STA through its modal loop.
        let state = unsafe {
            Probe {
                timer: SetTimer(None, 0, 35, Some(tick)),
                tid: ffi::GetCurrentThreadId(),
                initial: foreground() as usize,
                dialog: 0,
                start: ffi::GetTickCount64(),
                shown: 0,
                raised: false,
            }
        };
        if state.timer == 0 {
            log::warn!("s2c-run: timer unavailable");
        } else {
            PROBE.set(Some(state));
        }
        Self
    }
    pub(super) fn finish(self) -> bool {
        let observed = gate::seen();
        drop(self);
        super::run_launch::finish();
        observed
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(state) = PROBE.take() {
            // SAFETY: this timer belongs to the current thread.
            unsafe {
                let _ = KillTimer(None, state.timer);
            }
        }
    }
}

impl Probe {
    fn step(&mut self) -> bool {
        // SAFETY: this query returns monotonic uptime.
        let now = unsafe { ffi::GetTickCount64() };
        if self.dialog == 0 {
            let mut dialog: HWND = null_mut();
            // SAFETY: enumerates this thread synchronously, leaving the output
            // local valid until the callback returns.
            unsafe {
                let _ = EnumThreadWindows(self.tid, Some(find), LPARAM((&raw mut dialog) as isize));
            }
            if dialog.is_null() {
                if now.saturating_sub(self.start) < 4000 {
                    return true;
                }
                log::warn!("s2c-run: no visible native dialog on tid={}", self.tid);
                return false;
            }
            self.shown = now;
            self.dialog = dialog as usize;
            gate::publish(dialog, self.tid);
            super::run_launch::observe(dialog);
            place(dialog);
        }
        let dialog = self.dialog as HWND;
        let front = foreground();
        let field = edit(dialog);
        if field.is_null() {
            return false;
        }
        if !front.is_null()
            && front != dialog
            && (self.raised || front as usize != self.initial)
            && !ffi::is_window_cloaked(front)
        {
            return false;
        }
        let elapsed = now.saturating_sub(self.shown);
        if !self.raised || front != dialog {
            let granted = activate(dialog, self.tid, field);
            if granted || elapsed >= 1200 {
                log::info!(
                    "s2c-run: dialog={:#x} edit={:#x} foreground={:#x} input_verified={granted} elapsed_ms={elapsed}",
                    self.dialog,
                    field as usize,
                    foreground() as usize
                );
            }
            self.raised |= granted;
        }
        // Briefly observe Win-key release. Never refocus a control once
        // another visible app, the Browse window, or the user takes over.
        elapsed < if self.raised { 450 } else { 1200 }
    }
}

unsafe extern "system" fn tick(_: WinHandle, _: u32, id: usize, _: u32) {
    let Some(mut state) = PROBE.take() else {
        return;
    };
    if id != state.timer || state.step() {
        PROBE.set(Some(state));
    } else {
        // SAFETY: no outstanding reference to TLS remains after this call.
        unsafe {
            let _ = KillTimer(None, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn input_requires_global_foreground_and_local_edit() {
        let dialog = std::ptr::without_provenance_mut(1);
        let edit = std::ptr::without_provenance_mut(2);
        let broker = std::ptr::without_provenance_mut(3);
        assert!(verified(dialog, edit, dialog, edit));
        assert!(!verified(dialog, edit, broker, edit));
        assert!(!verified(dialog, edit, dialog, dialog));
        assert!(!verified(null_mut(), null_mut(), null_mut(), null_mut()));
    }
    #[test]
    fn anchored_to_lower_work_area_with_scaling_and_small_screens() {
        let work = RECT {
            left: -1200,
            top: -60,
            right: 0,
            bottom: 705,
        };
        assert_eq!(origin(work, 405, 180, 96), (-1192, 517));
        assert_eq!(origin(work, 405, 180, 144), (-1188, 513));
        assert_eq!(origin(work, 1400, 800, 192), (-1200, -60));
    }
}
