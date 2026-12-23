//! The message loop of the thread that owns the desktop, the taskbar and Start.
//!
//! A popup menu, a message box and a dialog run a loop of their own inside one dispatched message.
//! That loop serves every window of the thread: paints, timers (clock, window list), tray icons,
//! hotkeys and sent messages go on. The last test measures this with a real menu. So the menus
//! stay here, where they share keyboard and focus with their owner. What they need is this:
//! * The time in such a loop belongs to the user, not to the message that opened it. Counted as
//!   work it was a "slow dispatch" in the log for every menu that stayed open for a moment.
//! * A thread has one menu at a time. The shell keys end an open one and run right after it.
//! * A call that never returns cannot report itself. A second thread does, with the modules on
//!   the stack.
use super::ffi::{self, HMENU, HWND, LPARAM, MSG, POINT, WPARAM};
use std::cell::Cell;
use std::ptr::null;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::ERROR_POPUP_ALREADY_ACTIVE;
use windows::Win32::UI::WindowsAndMessaging::EndMenu;

/// Longest regular work for one message.
const SLOW_MS: u64 = 750;
/// From here on the thread counts as blocked.
const BLOCKED_MS: u64 = 3_000;
/// Period of the taskbar timer. It also arrives in the loop of a menu, which proves it alive.
pub(super) const TICK_MS: u32 = 250;

/// When this thread last took a message, by `awake_ms`. Zero while it waits for one.
static BUSY_SINCE: AtomicU64 = AtomicU64::new(0);
static MESSAGE: AtomicU32 = AtomicU32::new(0);
static IN_NESTED_LOOP: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// This thread is inside `dispatch`. File windows use the menus from other threads.
    static DISPATCHING: Cell<bool> = const { Cell::new(false) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Time of the nested loops of the message in work.
    static NESTED_MS: Cell<u64> = const { Cell::new(0) };
    static MENU_OPEN: Cell<bool> = const { Cell::new(false) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
}

#[link(name = "kernel32")]
// SAFETY: the signature matches the Windows API.
unsafe extern "system" {
    fn QueryUnbiasedInterruptTime(units: *mut u64) -> i32;
}

/// Milliseconds the computer has been awake. After a night asleep no thread is late.
fn awake_ms() -> u64 {
    let mut units = 0;
    // SAFETY: writes one local integer. The call has no way to fail with a valid pointer.
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&raw mut units);
    }
    (units / 10_000).max(1)
}

/// The thread takes messages again. Returns the time since it last did.
fn beat(now: u64) -> u64 {
    if DISPATCHING.get() {
        now.saturating_sub(BUSY_SINCE.swap(now, Ordering::AcqRel))
    } else {
        0
    }
}

/// Run one message and return how long its own work took.
fn run(msg: &MSG) -> u64 {
    let start = awake_ms();
    NESTED_MS.set(0);
    MESSAGE.store(msg.message, Ordering::Relaxed);
    BUSY_SINCE.store(start, Ordering::Release);
    DISPATCHING.set(true);
    // SAFETY: a message that `GetMessageW` returned to this thread.
    unsafe {
        let _ = ffi::TranslateMessage(msg);
        let _ = ffi::DispatchMessageW(msg);
    }
    DISPATCHING.set(false);
    BUSY_SINCE.store(0, Ordering::Release);
    awake_ms().saturating_sub(start + NESTED_MS.get())
}

pub(super) fn dispatch(msg: &MSG) {
    let own = run(msg);
    if own >= SLOW_MS {
        log::warn!(
            "s2c-shell: slow dispatch hwnd={:#x} message={:#x} elapsed_ms={own}",
            msg.hwnd as usize,
            msg.message
        );
    }
}

/// The taskbar timer arrived. Within a nested loop only this shows that a handler was slow.
pub(super) fn tick() {
    if DEPTH.get() == 0 {
        return;
    }
    TICKS.set(TICKS.get() + 1);
    let gap = beat(awake_ms());
    if gap >= SLOW_MS + u64::from(TICK_MS) {
        log::warn!("s2c-shell: slow dispatch inside a menu or dialog, gap_ms={gap}");
    }
}

struct Nested(u64);

impl Nested {
    fn enter() -> Self {
        let now = awake_ms();
        beat(now);
        DEPTH.set(DEPTH.get() + 1);
        IN_NESTED_LOOP.store(true, Ordering::Release);
        Self(now)
    }
}

impl Drop for Nested {
    fn drop(&mut self) {
        let now = awake_ms();
        beat(now);
        DEPTH.set(DEPTH.get() - 1);
        // A loop inside another one is already part of the outer time.
        if DEPTH.get() == 0 {
            NESTED_MS.set(NESTED_MS.get() + now.saturating_sub(self.0));
            IN_NESTED_LOOP.store(false, Ordering::Release);
        }
    }
}

/// Show a message box or dialog that belongs to a window of this thread.
pub(super) fn modal<T>(show: impl FnOnce() -> T) -> T {
    let _nested = Nested::enter();
    show()
}

/// Runs `work` on a thread of its own and waits for its answer, while the windows of this thread
/// go on: for a call into another program that can take long and has to be over before this
/// thread's own caller goes on (an archive manager extracts what was dropped before the drop
/// returns). `None` without an answer: no thread was to be had, `work` gave up, or the shell ends.
/// The caller holds no borrowed state.
pub(super) fn wait_for<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    use std::os::windows::io::AsRawHandle as _;
    use windows::Win32::Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::INFINITE;
    use windows::Win32::UI::WindowsAndMessaging as wm;

    let worker = match std::thread::Builder::new().name(name.into()).spawn(work) {
        Ok(worker) => worker,
        Err(e) => {
            log::warn!("s2c-shell: no thread for {name}: {e}");
            return None;
        }
    };
    let ended = HANDLE(worker.as_raw_handle());
    let _nested = Nested::enter();
    while !worker.is_finished() {
        // SAFETY: the handle lives as long as `worker`.
        let woke = unsafe {
            wm::MsgWaitForMultipleObjectsEx(
                Some(&[ended]),
                INFINITE,
                wm::QS_ALLINPUT,
                wm::MWMO_INPUTAVAILABLE,
            )
        };
        if woke == WAIT_OBJECT_0 || woke == WAIT_FAILED {
            break;
        }
        let mut msg = wm::MSG::default();
        // SAFETY: a valid out pointer; every message of this thread is wanted.
        while unsafe { wm::PeekMessageW(&raw mut msg, None, 0, 0, wm::PM_REMOVE) }.as_bool() {
            if msg.message == wm::WM_QUIT {
                // SAFETY: a plain call. The loop this one runs in is to end as well.
                unsafe { wm::PostQuitMessage(msg.wParam.0 as i32) };
                return None;
            }
            // SAFETY: a message PeekMessageW gave to this thread.
            unsafe {
                let _ = wm::TranslateMessage(&raw const msg);
                wm::DispatchMessageW(&raw const msg);
            }
            if worker.is_finished() {
                break;
            }
        }
    }
    worker.join().ok()
}

/// `TrackPopupMenu`. The caller holds no borrowed state, because the windows of this thread go on
/// working while the menu is open.
pub(super) fn track_menu(menu: HMENU, flags: u32, at: POINT, owner: HWND) -> i32 {
    super::menu_letters::mark(menu);
    let nested = Nested::enter();
    let outer = MENU_OPEN.replace(true);
    TICKS.set(0);
    // SAFETY: USER32 checks both handles. No rectangle has to stay clear.
    let (chosen, error) = unsafe {
        let chosen = ffi::TrackPopupMenu(menu, flags, at.x, at.y, 0, owner, null());
        (chosen, ffi::GetLastError())
    };
    MENU_OPEN.set(outer);
    let open_ms = awake_ms().saturating_sub(nested.0);
    if chosen == 0 && outer && error == ERROR_POPUP_ALREADY_ACTIVE.0 {
        log::warn!("s2c-shell: menu refused, another one is open");
    } else if open_ms >= SLOW_MS {
        log::info!(
            "s2c-shell: menu closed open_ms={open_ms} taskbar_ticks={}",
            TICKS.get()
        );
    }
    if chosen == 0 {
        super::taskbar::menu_left(owner);
    }
    chosen
}

/// For a request that cannot run behind an open menu. If one is open, it closes, the message is
/// posted again and the answer is true.
pub(super) fn leave_menu(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
    MENU_OPEN.get()
        // SAFETY: ends the menu of this thread and posts a message without pointers.
        && unsafe { EndMenu().is_ok() && ffi::PostMessageW(hwnd, msg, w, l) != 0 }
}

/// Every blockade once, when it has lasted long enough.
fn blocked(since: u64, now: u64, reported: &mut u64) -> Option<u64> {
    let ms = now.saturating_sub(since);
    if since == 0 || since == *reported || ms < BLOCKED_MS {
        return None;
    }
    *reported = since;
    Some(ms)
}

/// Report a blocked desktop thread while it is blocked. Call on that thread.
pub(super) fn watch() {
    // SAFETY: returns the ID of the calling thread.
    let thread = unsafe { ffi::GetCurrentThreadId() };
    let spawned = std::thread::Builder::new()
        .name("s2c-shell-watch".into())
        .spawn(move || {
            let mut reported = 0;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let since = BUSY_SINCE.load(Ordering::Acquire);
                if let Some(ms) = blocked(since, awake_ms(), &mut reported) {
                    log::warn!(
                        "s2c-shell: desktop thread blocked for {ms} ms message={:#x} nested_loop={} stack={:?}",
                        MESSAGE.load(Ordering::Relaxed),
                        IN_NESTED_LOOP.load(Ordering::Acquire),
                        crate::platform::windows::menu::stuck_modules(thread)
                    );
                }
            }
        });
    if let Err(e) = spawned {
        log::warn!("s2c-shell: nobody watches the desktop thread: {e}");
    }
}

#[cfg(test)]
mod tests;
