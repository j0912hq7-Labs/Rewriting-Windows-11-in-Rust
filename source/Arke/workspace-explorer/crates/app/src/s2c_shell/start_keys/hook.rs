//! The keyboard hook behind the Windows key, Ctrl+Esc and the chords `RegisterHotKey` refused.
//!
//! win32k itself owns a lone Windows key, Ctrl+Esc and Win+Space. `RegisterHotKey` answers 1409
//! for them at any time, and only the immersive shell can listen to them. On this image that
//! listener has no Start menu and brings the cloaked inbox search to the front instead. So the
//! shell reads the gesture from the key stream, and win32k must not see a lone press:
//! * The release of a lone Windows key is held back and sent again behind a masking key. That is
//!   how win32k learns that it was not a lone press. Win+key chords are never touched.
//! * win32k lets the process that sent the last input take the foreground. No window has to be
//!   in front for that, which is the state right after a cold start.
//! * Keys are sent from a second thread. `SendInput` inside the callback waits for the hooks of
//!   other programs, and those can be waiting for this callback.
//! * Keys that arrive in the meantime queue up behind the request. A letter cannot overtake the
//!   release and turn into a Win+key chord, and what the user types right after the Windows key
//!   goes to the search box and not to the window that was in front.
//!
//! The mask, the second thread and the renewal of the hook follow WinRust 954697b6
//! (plugins/topbar/src/run.rs `init_synth` and `kb_hook`, activate.rs `masked_release`, main.rs),
//! Copyright (c) 2026 Lemxy. MIT license in LICENSE-WinRust-MIT.txt.
use super::super::ffi::{self, HWND, KBDLLHOOKSTRUCT, LPARAM, LRESULT, WPARAM};
use super::super::keyboard::{BeforeSwitch, before_switch};
use super::gesture::{self, Chord, Gesture, Held, Key, Verdict};
use parking_lot::{Condvar, Mutex};
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM as WinLparam, WPARAM as WinWparam};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_PACKET, VK_RWIN, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, LLKHF_EXTENDED, LLKHF_UP, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW,
    SetTimer, WM_QUIT, WM_TIMER,
};

/// Marks the keys sent from here, so that the hook lets them through.
const TAG: usize = 0x5332_4b59;
/// An unassigned key no program reacts to. `RegisterHotKey` and `SendInput` accept it.
const MASK: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);
/// Windows removes a hook without notice when a callback was late too often, for example after a
/// virtual machine was paused. WinRust renews at the same pace.
const RENEW_MS: u32 = 30_000;
/// How long the sender waits for the desktop thread to move the keyboard.
const SETTLE_MS: u64 = 150;
/// How long later keys may wait for the sender without any progress. Past this it is stuck, and
/// typing matters more.
const HOLD_BACK_MS: u32 = 250;
/// The desktop thread looks at an open list every 32 ms. After a longer pause it is stuck, and
/// Escape belongs to the program in front again.
const LIST_MS: i32 = 250;

enum Job {
    Start {
        release: Option<VIRTUAL_KEY>,
        time: u32,
    },
    Chord(i32),
    Replay(KEYBDINPUT),
    Foreground,
}

pub(super) static TRAY: AtomicUsize = AtomicUsize::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
static JOBS: OnceLock<Option<SyncSender<Job>>> = OnceLock::new();
/// Jobs the sender has not finished, and when it began to work on the oldest of them.
static UNSENT: AtomicU32 = AtomicU32::new(0);
static PROGRESS: AtomicU32 = AtomicU32::new(0);
/// The last Start request the desktop thread has carried out, named by the time of its key.
static SERVED: Mutex<Option<u32>> = Mutex::new(None);
static SERVED_CHANGED: Condvar = Condvar::new();
/// The user has a Windows key down right now.
static PRESSED: AtomicBool = AtomicBool::new(false);
/// Windows did not take the last key from here. Some protected games let no program send keys
/// while they are in front (WinRust #664). A release that was held back would never arrive, and
/// the Windows key would stay down. So the user's own release goes on until sending works again.
static REFUSED: AtomicBool = AtomicBool::new(false);
/// Start is visible but Windows gave the keyboard to nobody or refused it. Escape closes it.
static LOOSE_MENU: AtomicBool = AtomicBool::new(false);
/// When the desktop thread last looked at the open list of input methods, or zero without one. It
/// has no keyboard focus, but Escape closes it and goes to nobody else.
static LIST: AtomicU32 = AtomicU32::new(0);
static LIST_ESCAPE: AtomicBool = AtomicBool::new(false);
/// Focus and layout from before Win+Space reached Windows.
static LAYOUT: Mutex<Option<BeforeSwitch>> = Mutex::new(None);

thread_local! {
    static STATE: RefCell<Gesture> = const { RefCell::new(Gesture::new(false, Vec::new())) };
}

fn now() -> u32 {
    // SAFETY: reads the monotonic tick count. The truncated value matches message times.
    unsafe { ffi::GetTickCount64() as u32 }
}

pub(in crate::s2c_shell) fn tray() -> HWND {
    TRAY.load(Ordering::Acquire) as HWND
}

/// Take the layout that was active before the last Win+Space.
pub(in crate::s2c_shell) fn take_layout() -> Option<BeforeSwitch> {
    LAYOUT.lock().take()
}

pub(in crate::s2c_shell) fn set_loose_menu(open: bool) {
    LOOSE_MENU.store(open, Ordering::Release);
}

pub(in crate::s2c_shell) fn set_list(open: bool) {
    LIST.store(if open { now().max(1) } else { 0 }, Ordering::Release);
}

/// Escape was kept for the list since the last call.
pub(in crate::s2c_shell) fn take_list_escape() -> bool {
    LIST_ESCAPE.swap(false, Ordering::AcqRel)
}

fn list_is_open(seen: u32, now: u32) -> bool {
    // The desktop thread may have looked after this key was read.
    seen != 0 && now.wrapping_sub(seen).cast_signed() < LIST_MS
}

/// The keyboard belongs to the right window again. Keys that wait behind this request go on.
pub(super) fn served(time: u32) {
    *SERVED.lock() = Some(time);
    SERVED_CHANGED.notify_all();
}

fn wait_for_desktop(time: u32) {
    let mut served = SERVED.lock();
    let _ = SERVED_CHANGED.wait_while_for(
        &mut served,
        |last| *last != Some(time),
        Duration::from_millis(SETTLE_MS),
    );
}

/// Windows refused the foreground to Start. Send the masking key, which makes this process the
/// source of the last input, and let the caller ask again.
pub(in crate::s2c_shell) fn request_foreground() {
    enqueue(Job::Foreground);
}

/// Start listening. `own_start` is false beside a Windows with its own Start menu.
pub(in crate::s2c_shell) fn start(tray: HWND, own_start: bool, chords: Vec<Chord>) {
    stop();
    TRAY.store(tray as usize, Ordering::Release);
    let sender = JOBS.get_or_init(|| {
        let (tx, rx) = sync_channel(64);
        let spawned = std::thread::Builder::new()
            .name("s2c-keys-send".into())
            .spawn(move || send_loop(&rx));
        spawned
            .inspect_err(|e| log::warn!("s2c-start: no key sender: {e}"))
            .ok()
            .map(|_| tx)
    });
    let replaced = chords.len();
    let (tx, rx) = sync_channel(1);
    let spawned = std::thread::Builder::new()
        .name("s2c-keys-hook".into())
        .spawn(move || listen(own_start, chords, &tx));
    match spawned.map(|_| rx.recv_timeout(Duration::from_secs(2))) {
        Ok(Ok(Ok(()))) => log::info!(
            "s2c-start: keyboard hook ready own_start={own_start} replaced_chords={replaced} sender={}",
            sender.is_some()
        ),
        Ok(Ok(Err(e))) => {
            log::warn!("s2c-start: keyboard hook refused, next try in {RENEW_MS} ms: {e}");
        }
        Ok(Err(e)) => log::warn!("s2c-start: keyboard hook not ready yet: {e}"),
        Err(e) => log::warn!("s2c-start: no keyboard hook thread: {e}"),
    }
}

pub(in crate::s2c_shell) fn stop() {
    TRAY.store(0, Ordering::Release);
    let thread = THREAD.swap(0, Ordering::AcqRel);
    if thread != 0 {
        // SAFETY: a thread message without pointers. A thread that has ended refuses it.
        if let Err(e) = unsafe { PostThreadMessageW(thread, WM_QUIT, WinWparam(0), WinLparam(0)) } {
            log::warn!("s2c-start: keyboard hook thread not reached: {e}");
        }
    }
}

/// Ahead of the programs that compete for the processor right after sign-in. Both threads run
/// for microseconds per key.
fn raise_priority() {
    // SAFETY: the pseudo handle of the calling thread.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) }
    {
        log::warn!("s2c-start: key thread priority unchanged: {e}");
    }
}

fn install() -> std::io::Result<ffi::HHOOK> {
    // SAFETY: the callback has the documented signature and lives as long as this module.
    let hook = unsafe {
        ffi::SetWindowsHookExW(
            ffi::WH_KEYBOARD_LL,
            callback,
            ffi::GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if hook.is_null() {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(hook)
    }
}

fn remove(hook: ffi::HHOOK) {
    // SAFETY: only hooks installed by this thread come here. A hook Windows has already taken
    // away is refused, which changes nothing.
    unsafe {
        let _ = ffi::UnhookWindowsHookEx(hook);
    }
}

fn listen(own_start: bool, chords: Vec<Chord>, report: &SyncSender<std::io::Result<()>>) {
    raise_priority();
    STATE.set(Gesture::new(own_start, chords));
    let mut msg = MSG::default();
    // SAFETY: the first call creates the queue that `stop` posts to.
    unsafe {
        let _ = PeekMessageW(&raw mut msg, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), Ordering::Release);
    }
    let mut hook = None;
    if let Err(late) = report.send(install().map(|first| hook = Some(first))) {
        log::warn!("s2c-start: keyboard hook answered late: {:?}", late.0);
    }
    // SAFETY: a thread timer without a callback. It ends with this thread.
    if unsafe { SetTimer(None, 0, RENEW_MS, None) } == 0 {
        log::warn!("s2c-start: the keyboard hook cannot be renewed");
    }
    // SAFETY: the message structure is ours. Callbacks run inside this call.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        if msg.message != WM_TIMER {
            continue;
        }
        // The new one first: a key between the two calls finds at least one of them.
        match install() {
            Ok(next) => {
                if let Some(old) = hook.replace(next) {
                    remove(old);
                } else {
                    log::info!("s2c-start: keyboard hook ready");
                }
            }
            Err(e) => log::warn!("s2c-start: keyboard hook not renewed: {e}"),
        }
    }
    if let Some(hook) = hook {
        remove(hook);
    }
}

fn held() -> Held {
    // SAFETY: reads the state of known modifiers, never of a key with text.
    let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    Held {
        ctrl: down(VK_CONTROL),
        alt: down(VK_MENU),
        shift: down(VK_SHIFT),
        left_win: down(VK_LWIN),
        right_win: down(VK_RWIN),
    }
}

fn with_state<T>(work: impl FnOnce(&mut Gesture) -> T) -> Option<T> {
    // Another program can send input while this callback waits for the next hook. That nested
    // call finds the state free, because no borrow spans a call to USER32.
    STATE.with(|cell| {
        let mut state = cell.try_borrow_mut().ok()?;
        let result = work(&mut state);
        PRESSED.store(state.win_held(), Ordering::Release);
        Some(result)
    })
}

/// Must stay short: no log, no file, no wait, no message to a window of another program.
// SAFETY: USER32 calls it with the parameters of a low-level keyboard hook.
unsafe extern "system" fn callback(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: forwards exactly what USER32 passed in.
    let next = || unsafe { ffi::CallNextHookEx(null_mut(), code, w, l) };
    if code < 0 || l == 0 {
        return next();
    }
    // SAFETY: for a non-negative code USER32 passes a structure that lives through the call.
    let event = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
    if event.dw_extra_info == TAG {
        return next();
    }
    let key = Key {
        vk: event.vk_code,
        down: event.flags & LLKHF_UP.0 == 0,
        time: now(),
    };
    let held = held();
    let mut asked = None;
    if gesture::contested(key, held) {
        let answer = next();
        if answer != 0 {
            with_state(|state| state.refused(key));
            return answer;
        }
        asked = Some(answer);
    }
    let pass = || asked.unwrap_or_else(next);
    if list_is_open(LIST.load(Ordering::Acquire), key.time)
        && with_state(|state| state.keep_escape(key, held)) == Some(true)
    {
        LIST_ESCAPE.store(true, Ordering::Release);
        pass();
        return 1;
    }
    if LOOSE_MENU.load(Ordering::Acquire) && gesture::bare_escape(key, held) {
        // The key still goes to the program in front.
        post(ffi::WM_APP_S2C_TOGGLE_START, super::DISMISS, 0);
    }
    match with_state(|state| state.feed(key, held)).unwrap_or(Verdict::Pass) {
        Verdict::Pass => {
            let unsent = UNSENT.load(Ordering::Acquire);
            let stalled = key.time.wrapping_sub(PROGRESS.load(Ordering::Acquire));
            if must_queue(unsent, stalled) && enqueue(Job::Replay(copy(event))) {
                1
            } else {
                pass()
            }
        }
        Verdict::Swallow => {
            pass();
            1
        }
        Verdict::Report(chord) => {
            if chord.vk == u32::from(VK_SPACE.0)
                && let Some(mut slot) = LAYOUT.try_lock()
            {
                *slot = before_switch();
            }
            post(ffi::WM_HOTKEY, chord.id as WPARAM, 0);
            pass()
        }
        Verdict::Chord(chord) => {
            if enqueue(Job::Chord(chord.id)) {
                pass();
                1
            } else {
                post(ffi::WM_HOTKEY, chord.id as WPARAM, 0);
                pass()
            }
        }
        Verdict::Start(release) => {
            let release = release.map(|vk| VIRTUAL_KEY(vk as u16));
            let time = key.time;
            let hold = may_hold(release, REFUSED.load(Ordering::Acquire));
            if hold && enqueue(Job::Start { release, time }) {
                return 1;
            }
            post(ffi::WM_APP_S2C_TOGGLE_START, super::BY_KEY, time as LPARAM);
            if !hold {
                // Its result decides about the next press.
                enqueue(Job::Foreground);
            }
            pass()
        }
    }
}

/// Never hold back a release that cannot be given back. Ctrl+Esc leaves no key down.
fn may_hold(release: Option<VIRTUAL_KEY>, refused: bool) -> bool {
    release.is_none() || !refused
}

fn must_queue(unsent: u32, stalled: u32) -> bool {
    unsent != 0 && stalled <= HOLD_BACK_MS
}

/// The same event for `SendInput`.
fn copy(event: &KBDLLHOOKSTRUCT) -> KEYBDINPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if event.flags & LLKHF_UP.0 != 0 {
        flags |= KEYEVENTF_KEYUP;
    }
    if event.flags & LLKHF_EXTENDED.0 != 0 {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // Automation and touch keyboards type characters without a key. The hook gets those as
    // VK_PACKET with the character in the scan code.
    let vk = if event.vk_code == u32::from(VK_PACKET.0) {
        flags |= KEYEVENTF_UNICODE;
        0
    } else {
        event.vk_code as u16
    };
    KEYBDINPUT {
        wVk: VIRTUAL_KEY(vk),
        wScan: event.scan_code as u16,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: TAG,
    }
}

fn enqueue(job: Job) -> bool {
    let Some(Some(jobs)) = JOBS.get() else {
        return false;
    };
    if UNSENT.fetch_add(1, Ordering::AcqRel) == 0 {
        PROGRESS.store(now(), Ordering::Release);
    }
    if jobs.try_send(job).is_ok() {
        return true;
    }
    UNSENT.fetch_sub(1, Ordering::AcqRel);
    false
}

fn post(message: u32, w: WPARAM, l: LPARAM) -> bool {
    let tray = tray();
    // SAFETY: a message without pointers to the taskbar window of this process.
    !tray.is_null() && unsafe { ffi::PostMessageW(tray, message, w, l) } != 0
}

const fn plain(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> KEYBDINPUT {
    KEYBDINPUT {
        wVk: key,
        wScan: 0,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: TAG,
    }
}

const TAP: [KEYBDINPUT; 2] = [
    plain(MASK, KEYBD_EVENT_FLAGS(0)),
    plain(MASK, KEYEVENTF_KEYUP),
];

/// One call, so that no key of the user lands in between.
fn send(keys: &[KEYBDINPUT]) -> std::io::Result<()> {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&ki| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki },
        })
        .collect();
    // SAFETY: a complete array of keyboard inputs with its element size.
    let taken = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) } as usize == inputs.len();
    REFUSED.store(!taken, Ordering::Release);
    if taken {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Give USER32 the release that was held back. This fails while another desktop has the input,
/// for example the lock screen or Ctrl+Alt+Del.
fn release(key: VIRTUAL_KEY) -> std::io::Result<()> {
    let up = plain(key, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY);
    send(&[TAP[0], TAP[1], up])?;
    // SAFETY: reads the state of the Windows key only.
    if unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0 {
        REFUSED.store(true, Ordering::Release);
        return Err(std::io::Error::other("the Windows key is still down"));
    }
    Ok(())
}

fn release_soon(key: VIRTUAL_KEY) -> std::io::Result<()> {
    let mut result = release(key);
    for pause in [5, 15, 40, 100] {
        // A new press brings its own release.
        if result.is_ok() || PRESSED.load(Ordering::Acquire) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(pause));
        result = release(key);
    }
    result
}

fn send_loop(jobs: &Receiver<Job>) {
    raise_priority();
    let mut owed: Option<VIRTUAL_KEY> = None;
    loop {
        // An unsent release would leave the Windows key down for every program. Keep trying.
        let wait = if owed.is_some() { 400 } else { 3_600_000 };
        let job = match jobs.recv_timeout(Duration::from_millis(wait)) {
            Ok(job) => Some(job),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(key) = owed {
            if PRESSED.load(Ordering::Acquire) {
                // Down once more. This time the user's own release goes on, see `REFUSED`.
                owed = None;
            } else if release(key).is_ok() {
                owed = None;
                log::info!("s2c-start: the Windows key is released again");
            }
        }
        let Some(job) = job else { continue };
        let sent = match job {
            Job::Start { release, time } => {
                let mut sent = match release {
                    Some(key) => release_soon(key),
                    None => send(&TAP),
                };
                if post(ffi::WM_APP_S2C_TOGGLE_START, super::BY_KEY, time as LPARAM) {
                    wait_for_desktop(time);
                }
                if sent.is_err()
                    && let Some(key) = release
                    && !PRESSED.load(Ordering::Acquire)
                {
                    // The window that refused it may not be in front any more. The keys behind
                    // this one must not find the Windows key down.
                    sent = self::release(key).inspect_err(|_| owed = Some(key));
                }
                sent
            }
            Job::Chord(id) => {
                let sent = send(&TAP);
                post(ffi::WM_HOTKEY, id as WPARAM, 0);
                sent
            }
            Job::Replay(key) => send(&[key]),
            Job::Foreground => send(&TAP),
        };
        PROGRESS.store(now(), Ordering::Release);
        UNSENT.fetch_sub(1, Ordering::AcqRel);
        if let Err(e) = sent {
            log::warn!(
                "s2c-start: Windows did not take a key, release_owed={}: {e}",
                owed.is_some()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_keys_wait_only_while_a_request_is_on_its_way() {
        assert!(!must_queue(0, 0));
        assert!(must_queue(1, 0));
        assert!(must_queue(3, HOLD_BACK_MS));
        // A stuck sender must not take the keyboard with it.
        assert!(!must_queue(3, HOLD_BACK_MS + 1));
        // The longest regular job ends before the keys behind it are let go.
        assert!(SETTLE_MS < u64::from(HOLD_BACK_MS));
    }

    #[test]
    fn a_list_has_escape_only_while_the_desktop_thread_looks_at_it() {
        assert!(!list_is_open(0, 5_000));
        assert!(list_is_open(5_000, 5_000));
        assert!(list_is_open(5_000, 5_249));
        assert!(!list_is_open(5_000, 5_250));
        // The look came after the key was read. The tick count starts over every 49 days.
        assert!(list_is_open(5_016, 5_000));
        assert!(list_is_open(u32::MAX, 12));
    }

    #[test]
    fn the_sender_waits_for_exactly_its_own_request() {
        served(41);
        let start = std::time::Instant::now();
        wait_for_desktop(41);
        assert!(start.elapsed() < Duration::from_millis(SETTLE_MS));
        // An answer to another request does not count, and a busy desktop thread cannot keep
        // the keyboard.
        let start = std::time::Instant::now();
        wait_for_desktop(42);
        assert!(start.elapsed() >= Duration::from_millis(SETTLE_MS));
        let answer = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            served(43);
        });
        let start = std::time::Instant::now();
        wait_for_desktop(43);
        assert!(start.elapsed() < Duration::from_millis(SETTLE_MS));
        answer.join().unwrap();
    }

    #[test]
    fn a_replayed_key_keeps_its_identity_and_carries_the_mark() {
        for (flags, expected) in [
            (0, KEYBD_EVENT_FLAGS(0)),
            (LLKHF_EXTENDED.0, KEYEVENTF_EXTENDEDKEY),
            (LLKHF_UP.0, KEYEVENTF_KEYUP),
            (
                LLKHF_UP.0 | LLKHF_EXTENDED.0 | 0x20,
                KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY,
            ),
        ] {
            let key = copy(&KBDLLHOOKSTRUCT {
                vk_code: 0x2e,
                scan_code: 0x53,
                flags,
                time: 77,
                dw_extra_info: 5,
            });
            assert_eq!((key.wVk.0, key.wScan), (0x2e, 0x53));
            assert_eq!(key.dwFlags, expected);
            assert_eq!((key.time, key.dwExtraInfo), (0, TAG));
        }
        // A character without a key, as automation types it.
        let key = copy(&KBDLLHOOKSTRUCT {
            vk_code: VK_PACKET.0.into(),
            scan_code: u32::from(b'n'),
            flags: LLKHF_UP.0,
            time: 0,
            dw_extra_info: 0,
        });
        assert_eq!((key.wVk.0, key.wScan), (0, u16::from(b'n')));
        assert_eq!(key.dwFlags, KEYEVENTF_KEYUP | KEYEVENTF_UNICODE);
    }

    #[test]
    fn without_a_sender_the_key_goes_on_to_windows() {
        // No thread runs in a unit test, so nothing here can send a key.
        assert!(JOBS.get().is_none());
        assert!(!enqueue(Job::Chord(1)));
        assert_eq!(UNSENT.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_release_that_windows_would_not_take_back_is_not_held() {
        assert!(may_hold(Some(VK_LWIN), false));
        assert!(!may_hold(Some(VK_LWIN), true));
        assert!(may_hold(None, true));
    }

    #[test]
    fn the_mask_is_a_complete_tap_of_an_unassigned_key() {
        assert_eq!(TAP.map(|k| k.wVk.0), [0xe8, 0xe8]);
        assert_eq!(TAP[0].dwFlags, KEYBD_EVENT_FLAGS(0));
        assert_eq!(TAP[1].dwFlags, KEYEVENTF_KEYUP);
        assert!(TAP.iter().all(|k| k.dwExtraInfo == TAG));
    }
}
