//! A command may go on after it has returned: Windows' "Extract all" opens its window on a thread
//! of its own, others copy or compute there. In File Explorer that is all the same, it never ends.
//! This process stays for them until nothing goes on any more.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::{E_NOINTERFACE, E_POINTER, GUID, HWND, IUnknownVtbl, same_guid};

/// Nothing may be going on for this long before the process ends. As long as the menu host stays
/// (`LINGER` in `shell_host.rs`).
pub(super) const QUIET: Duration = Duration::from_secs(20);
/// Whoever holds the process or shows a window keeps it as long as he likes. Work that can only be
/// seen by its use of the processor and the disks may go on this long: an extension that never
/// rests must not leave a process behind with each command.
pub(super) const UNSEEN: Duration = Duration::from_secs(60 * 60);
const STEP: Duration = Duration::from_millis(500);

const PM_REMOVE: u32 = 1;
const QS_ALLINPUT: u32 = 0x04FF;
const MWMO_INPUTAVAILABLE: u32 = 4;
const IID_IUNKNOWN: GUID = GUID {
    data1: 0,
    data2: 0,
    data3: 0,
    data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46],
};

#[repr(C)]
#[derive(Default)]
struct Message {
    hwnd: usize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PeekMessageW(msg: *mut Message, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: *const *mut c_void,
        milliseconds: u32,
        wake: u32,
        flags: u32,
    ) -> u32;
    fn EnumWindows(each: unsafe extern "system" fn(HWND, isize) -> i32, param: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: HWND) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn GetProcessTimes(
        process: *mut c_void,
        created: *mut u64,
        ended: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
    fn GetProcessIoCounters(process: *mut c_void, counters: *mut super::IO_COUNTERS) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHSetInstanceExplorer(held: *const c_void);
}

// The toolchain has no import library for this one.
#[link(name = "shlwapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn SHSetThreadRef(held: *const c_void) -> i32;
}

/// What an extension takes hold of so that the process stays (`SHGetInstanceExplorer`,
/// `SHGetThreadRef`, `SHCreateThread` with `CTF_PROCESS_REF` or `CTF_THREAD_REF`): an object that
/// only counts.
#[repr(C)]
struct Reference {
    table: &'static IUnknownVtbl,
}

static REFERENCE: Reference = Reference { table: &TABLE };
static TABLE: IUnknownVtbl = IUnknownVtbl {
    query_interface,
    add_ref,
    release,
};
static HOLDERS: AtomicU32 = AtomicU32::new(0);
/// What Windows itself holds after [`hold`].
static OWN: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn query_interface(
    this: *mut c_void,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> i32 {
    if object.is_null() || iid.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM passes a valid interface ID.
    let known = same_guid(unsafe { &*iid }, &IID_IUNKNOWN);
    // SAFETY: COM passes a place for the answer.
    unsafe { *object = if known { this } else { null_mut() } };
    if known {
        HOLDERS.fetch_add(1, Ordering::AcqRel);
        0
    } else {
        E_NOINTERFACE
    }
}

unsafe extern "system" fn add_ref(_: *mut c_void) -> u32 {
    HOLDERS.fetch_add(1, Ordering::AcqRel) + 1
}

unsafe extern "system" fn release(_: *mut c_void) -> u32 {
    // A release too many must not count as four billion holders.
    let before = HOLDERS
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
        .unwrap_or(0);
    before.saturating_sub(1)
}

/// From now on extensions can take hold of the process and of this thread.
pub(super) fn hold() {
    let reference = (&raw const REFERENCE).cast();
    // SAFETY: the object lives as long as the process.
    unsafe { SHSetInstanceExplorer(reference) };
    // SAFETY: as above. Without it `CTF_THREAD_REF` holds nothing, as before.
    let _ = unsafe { SHSetThreadRef(reference) };
    OWN.store(HOLDERS.load(Ordering::Acquire), Ordering::Release);
}

/// Handles this thread's messages until nothing has gone on for `quiet`: nobody holds the process,
/// it shows no window, and it hardly uses the processor and the disks (that alone counts for
/// `unseen` at most).
pub(super) fn while_it_goes_on(quiet: Duration, unseen: Duration) {
    let mut since = Instant::now();
    let mut seen = Instant::now();
    let mut before = Use::so_far();
    loop {
        handle_messages(STEP.min(quiet));
        let now = Use::so_far();
        if HOLDERS.load(Ordering::Acquire) > OWN.load(Ordering::Acquire) || shows_a_window() {
            seen = Instant::now();
            since = seen;
        } else if now.is_work_since(&before) && seen.elapsed() < unseen {
            since = Instant::now();
        }
        before = now;
        if since.elapsed() >= quiet {
            return;
        }
    }
}

fn handle_messages(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let left = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).max(1);
        // SAFETY: waits for this thread's messages only.
        unsafe {
            MsgWaitForMultipleObjectsEx(0, null_mut(), left, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        let mut message = Message::default();
        // A WM_QUIT is from a dialog of the extension that thought the thread was its own.
        // SAFETY: a writable message.
        while Instant::now() < end
            && unsafe { PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_REMOVE) } != 0
        {
            // SAFETY: the message just taken from the queue.
            unsafe { TranslateMessage(&raw const message) };
            // SAFETY: as above.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }
}

fn shows_a_window() -> bool {
    unsafe extern "system" fn check(hwnd: HWND, found: isize) -> i32 {
        let mut pid = 0;
        // SAFETY: a window of the enumeration, and a place for the answer.
        unsafe { GetWindowThreadProcessId(hwnd, &raw mut pid) };
        // SAFETY: a window of the enumeration.
        if pid == std::process::id() && unsafe { IsWindowVisible(hwnd) } != 0 {
            // SAFETY: the `bool` below, which outlives the enumeration.
            unsafe { *(found as *mut bool) = true };
            return 0;
        }
        1
    }
    let mut found = false;
    // SAFETY: `check` gets the address of `found` and runs only during the call.
    unsafe { EnumWindows(check, (&raw mut found) as isize) };
    found
}

/// What the process has used so far.
struct Use {
    at: Instant,
    /// In 100 ns.
    processor: u64,
    bytes: u64,
}

impl Use {
    fn so_far() -> Self {
        let (mut created, mut ended, mut kernel, mut user) = (0, 0, 0, 0);
        let mut counters = super::IO_COUNTERS::default();
        // SAFETY: this process, and places for the answers.
        unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &raw mut created,
                &raw mut ended,
                &raw mut kernel,
                &raw mut user,
            );
        }
        // SAFETY: as above.
        unsafe { GetProcessIoCounters(GetCurrentProcess(), &raw mut counters) };
        Self {
            at: Instant::now(),
            processor: kernel + user,
            bytes: counters.read_xfer + counters.write_xfer,
        }
    }

    /// Whether more was used since `before` than by a thread that looks at something now and then:
    /// a twentieth of a processor, or 64 KB a second.
    fn is_work_since(&self, before: &Self) -> bool {
        let time = (self.at - before.at).as_nanos() as u64 / 100;
        (self.processor - before.processor) * 20 > time
            || (self.bytes - before.bytes) * 10_000_000 > time * 64 * 1024
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The reference is the process's: one test at a time.
    pub(crate) static ALONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetInstanceExplorer(held: *mut *mut c_void) -> i32;
    }

    #[test]
    fn the_process_stays_while_somebody_holds_it() {
        let _alone = ALONE.lock();
        hold();
        let mut held: *mut c_void = null_mut();
        // SAFETY: a place for the answer.
        assert_eq!(unsafe { SHGetInstanceExplorer(&raw mut held) }, 0);
        let held = held as usize;
        let began = Instant::now();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            // SAFETY: the reference from above, let go of once.
            unsafe { super::super::com_release(held as *mut c_void) };
        });
        while_it_goes_on(Duration::from_millis(200), Duration::ZERO);
        assert!(
            began.elapsed() >= Duration::from_millis(1500),
            "{:?}",
            began.elapsed()
        );
        holder.join().unwrap();
        // Nobody holds it any more: over at once.
        let began = Instant::now();
        while_it_goes_on(Duration::from_millis(200), Duration::ZERO);
        assert!(began.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn work_nobody_sees_keeps_the_process_for_a_while_only() {
        let _alone = ALONE.lock();
        hold();
        let busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let work = {
            let busy = busy.clone();
            std::thread::spawn(move || {
                while busy.load(Ordering::Relaxed) {
                    std::hint::spin_loop();
                }
            })
        };
        let began = Instant::now();
        while_it_goes_on(Duration::from_millis(300), Duration::from_secs(2));
        let took = began.elapsed();
        busy.store(false, Ordering::Relaxed);
        work.join().unwrap();
        assert!(took >= Duration::from_secs(2), "{took:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
    }

    #[test]
    fn a_reference_can_be_let_go_of_too_often() {
        let _alone = ALONE.lock();
        let before = HOLDERS.swap(0, Ordering::AcqRel);
        // SAFETY: the object only counts.
        assert_eq!(unsafe { release(null_mut()) }, 0);
        assert_eq!(HOLDERS.load(Ordering::Acquire), 0);
        HOLDERS.store(before, Ordering::Release);
    }
}
