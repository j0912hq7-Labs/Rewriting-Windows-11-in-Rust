//! A thread that looks after what the shell began on it, as File Explorer's threads do.
//!
//! A call into the shell can return before its work is over: a program talks DDE, an extension
//! shows a window, a copy goes on in the background. The code behind it then holds a reference to
//! the thread it was called on (`SHGetThreadRef`) and counts on that thread to handle its messages
//! until it lets go. A thread that ends instead takes the unfinished work with it.

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicI32, Ordering};

use windows::Win32::UI::Shell::{SHCreateThreadRef, SHGetThreadRef, SHSetThreadRef};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};
use windows::core::IUnknown;

/// The last reference wakes the thread with a message of its own; should that get lost, it is
/// missed for no longer than this.
const LOOK_AGAIN_MS: u32 = 2_000;

/// Runs `work` on this thread, then handles the thread's messages for as long as anything that
/// began in it still holds a reference to the thread. For a worker thread with COM initialized:
/// it returns when all of that is over.
pub fn attend<R>(work: impl FnOnce() -> R) -> R {
    // Freed at the end only when nobody counts any more. After a panic it stays, a few bytes.
    let count = ManuallyDrop::new(Box::new(AtomicI32::new(0)));
    let mut reference: Option<IUnknown> = None;
    // SAFETY: the count outlives every reference (above); the out pointer is valid.
    if let Err(err) = unsafe { SHCreateThreadRef(count.as_ptr(), &raw mut reference) } {
        log::info!("shell thread: no reference to it: {err}");
    }
    // SAFETY: a plain query about this thread; fails when it has no reference.
    let before = unsafe { SHGetThreadRef() }.ok();
    // SAFETY: a valid reference, which this function holds until it is taken back below.
    let _ = unsafe { SHSetThreadRef(reference.as_ref()) };
    let result = work();
    // SAFETY: puts back what the thread had before, a valid reference or none.
    let _ = unsafe { SHSetThreadRef(before.as_ref()) };
    drop(reference);
    while count.load(Ordering::Acquire) > 0 {
        if !handle_messages() {
            return result;
        }
        // SAFETY: waits for this thread's own messages, with a limit.
        unsafe {
            MsgWaitForMultipleObjectsEx(None, LOOK_AGAIN_MS, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
    }
    drop(ManuallyDrop::into_inner(count));
    result
}

/// Handles the messages that are there. False when one of them told the thread to end.
fn handle_messages() -> bool {
    let mut message = MSG::default();
    // SAFETY: a valid message buffer, for the windows of this thread.
    while unsafe { PeekMessageW(&raw mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        if message.message == WM_QUIT {
            return false;
        }
        // SAFETY: the message just received.
        let _ = unsafe { TranslateMessage(&raw const message) };
        // SAFETY: as above. The windows here belong to the shell's code.
        unsafe { DispatchMessageW(&raw const message) };
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, SetTimer};

    /// A reference on its way to the thread that gives it back: the shell counts it from any
    /// thread, which is what it is for.
    struct Elsewhere(IUnknown);
    // SAFETY: the shell's thread references may be released on any thread.
    unsafe impl Send for Elsewhere {}

    fn on_a_thread<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> R {
        std::thread::spawn(work).join().unwrap()
    }

    #[test]
    fn work_nobody_goes_on_with_is_over_at_once() {
        let started = Instant::now();
        let answer = on_a_thread(|| attend(|| 7));
        assert_eq!(answer, 7);
        assert!(started.elapsed() < Duration::from_millis(LOOK_AGAIN_MS.into()));
    }

    /// The copy of a data object, an extension's own thread: the call is back, the work isn't.
    #[test]
    fn the_thread_handles_messages_until_the_last_reference_is_gone() {
        const HELD: Duration = Duration::from_millis(400);
        static FIRED: AtomicBool = AtomicBool::new(false);
        unsafe extern "system" fn fired(
            _: windows::Win32::Foundation::HWND,
            _: u32,
            _: usize,
            _: u32,
        ) {
            FIRED.store(true, Ordering::Release);
        }
        let took = on_a_thread(|| {
            let started = Instant::now();
            attend(|| {
                // SAFETY: this thread has a reference inside `attend`.
                let held = Elsewhere(unsafe { SHGetThreadRef() }.expect("a reference"));
                std::thread::spawn(move || {
                    let held = held;
                    std::thread::sleep(HELD);
                    drop(held.0);
                });
                // SAFETY: a timer of this thread with a function that lives as long as the program.
                assert_ne!(unsafe { SetTimer(None, 0, 50, Some(fired)) }, 0);
            });
            started.elapsed()
        });
        assert!(took >= HELD, "back after {took:?}");
        assert!(FIRED.load(Ordering::Acquire), "nobody handled the timer");
        // The wake-up is the reference's own: without it the wait would run its full length.
        assert!(
            took < HELD + Duration::from_millis(1_000),
            "back after {took:?}"
        );
    }

    #[test]
    fn a_thread_that_is_told_to_end_ends() {
        let kept: Arc<parking_lot::Mutex<Option<Elsewhere>>> = Arc::default();
        let keeps = Arc::clone(&kept);
        let took = on_a_thread(move || {
            let started = Instant::now();
            attend(|| {
                // SAFETY: this thread has a reference inside `attend`.
                *keeps.lock() = Some(Elsewhere(unsafe { SHGetThreadRef() }.expect("a reference")));
                // SAFETY: a plain query.
                let me = unsafe { GetCurrentThreadId() };
                // SAFETY: a message for this thread, without pointers.
                unsafe {
                    PostThreadMessageW(
                        me,
                        WM_QUIT,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    )
                }
                .unwrap();
            });
            started.elapsed()
        });
        assert!(
            took < Duration::from_millis(LOOK_AGAIN_MS.into()),
            "back after {took:?}"
        );
        // Counted down later without harm: the count was left where it is.
        kept.lock().take();
    }
}
