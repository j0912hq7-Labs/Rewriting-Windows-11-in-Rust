//! The live test runs on a desktop nobody sees. A real menu opens there without touching the
//! screen, the keyboard or the foreground window of the user.
use super::*;
use crate::s2c_shell::ffi::{LRESULT, WM_APP, WM_COPYDATA, WM_HOTKEY, WM_PAINT, WM_TIMER, wide};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, Sender, channel};

const SHOW: u32 = WM_APP + 1;
const GENERIC_ALL: u32 = 0x1000_0000;

#[link(name = "user32")]
// SAFETY: the signatures match the Windows API.
unsafe extern "system" {
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const c_void,
        flags: u32,
        access: u32,
        security: *const c_void,
    ) -> *mut c_void;
    fn SetThreadDesktop(desktop: *mut c_void) -> i32;
    fn CloseDesktop(desktop: *mut c_void) -> i32;
}

#[derive(Default, Debug)]
struct Seen {
    timers: u32,
    paints: u32,
    copied: u32,
    second: Option<(i32, bool)>,
    ending: bool,
    postponed: u32,
    chosen: Option<i32>,
    hotkey: Option<(WPARAM, LPARAM)>,
    turns: u32,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::default();
    static ASK: RefCell<Option<Sender<usize>>> = const { RefCell::new(None) };
}

fn seen<T>(work: impl FnOnce(&mut Seen) -> T) -> T {
    SEEN.with_borrow_mut(work)
}

fn show(owner: HWND) -> i32 {
    // SAFETY: a menu made, shown and destroyed on the thread of its owner.
    unsafe {
        let menu = ffi::CreatePopupMenu();
        for id in 1..4 {
            ffi::AppendMenuW(menu, ffi::MF_STRING, id, wide("row").as_ptr());
        }
        let flags = ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON;
        let chosen = track_menu(menu, flags, POINT { x: 40, y: 40 }, owner);
        ffi::DestroyMenu(menu);
        chosen
    }
}

// SAFETY: USER32 calls it for the windows of the class registered below.
unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let open = u32::from(MENU_OPEN.get());
    // SAFETY: plain calls on this window, its timer and a menu made here.
    unsafe {
        match msg {
            WM_TIMER => {
                tick();
                let (timers, end) = seen(|s| {
                    s.turns += 1;
                    s.timers += open;
                    let end = s.timers >= 12 && s.copied > 0 && !s.ending;
                    s.ending |= end;
                    (s.timers, end)
                });
                ffi::InvalidateRect(hwnd, null(), 1);
                if timers == 3 {
                    ASK.with_borrow_mut(|ask| ask.take().map(|a| a.send(hwnd as usize)));
                }
                if timers == 5 {
                    let second = show(hwnd);
                    seen(|s| s.second = Some((second, MENU_OPEN.get())));
                }
                if end {
                    ffi::PostMessageW(hwnd, WM_HOTKEY, 7, 9);
                }
            }
            WM_PAINT => {
                let mut paint = std::mem::zeroed();
                ffi::BeginPaint(hwnd, &raw mut paint);
                ffi::EndPaint(hwnd, &raw const paint);
                seen(|s| s.paints += open);
            }
            WM_COPYDATA => {
                seen(|s| s.copied += open);
                return 1;
            }
            WM_HOTKEY if leave_menu(hwnd, msg, w, l) => seen(|s| s.postponed += open),
            WM_HOTKEY => seen(|s| s.hotkey = Some((w, l))),
            SHOW => {
                let chosen = show(hwnd);
                seen(|s| s.chosen = Some(chosen));
            }
            _ => return ffi::DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

/// Another program updates its tray icon.
fn tray_client(desktop: usize, asked: &Receiver<usize>) -> Option<usize> {
    let hwnd = asked.recv_timeout(Duration::from_secs(10)).ok()?;
    let data = ffi::COPYDATASTRUCT {
        dw_data: 1,
        cb_data: 0,
        lp_data: null(),
    };
    let mut answer = 0;
    // SAFETY: a new thread without windows joins the desktop, then sends a local structure.
    unsafe {
        assert_ne!(SetThreadDesktop(desktop as *mut c_void), 0);
        let sent = ffi::SendMessageTimeoutW(
            hwnd as HWND,
            WM_COPYDATA,
            0,
            (&raw const data) as LPARAM,
            ffi::SMTO_ABORTIFHUNG,
            1_000,
            &raw mut answer,
        );
        (sent != 0).then_some(answer)
    }
}

/// Opens a menu, waits for the hotkey that ends it and returns the work and the menu time.
fn open_menu(desktop: usize) -> (u64, u64) {
    let class = wide("S2CShellLoopTest");
    // SAFETY: a new thread without windows joins the desktop, then uses its own window.
    unsafe {
        assert_ne!(SetThreadDesktop(desktop as *mut c_void), 0);
        let instance = ffi::GetModuleHandleW(null());
        let mut info: ffi::WNDCLASSEXW = std::mem::zeroed();
        info.cb_size = size_of::<ffi::WNDCLASSEXW>() as u32;
        info.lpfn_wnd_proc = Some(window);
        info.h_instance = instance;
        info.lpsz_class_name = class.as_ptr();
        ffi::RegisterClassExW(&raw const info);
        let hwnd = ffi::CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            ffi::WS_POPUP | ffi::WS_VISIBLE,
            0,
            0,
            200,
            40,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        assert!(!hwnd.is_null(), "{}", std::io::Error::last_os_error());
        assert_ne!(ffi::SetTimer(hwnd, 1, 15, null()), 0);
        assert_ne!(ffi::PostMessageW(hwnd, SHOW, 0, 0), 0);
        let mut msg: MSG = std::mem::zeroed();
        let mut times = (0, 0);
        while seen(|s| s.hotkey.is_none() && s.turns < 400)
            && ffi::GetMessageW(&raw mut msg, null_mut(), 0, 0) > 0
        {
            let own = run(&msg);
            if msg.message == SHOW {
                times = (own, NESTED_MS.get());
            }
        }
        ffi::DestroyWindow(hwnd);
        times
    }
}

#[test]
fn an_open_menu_keeps_the_taskbar_alive_and_is_no_slow_message() {
    let name = wide(&format!("s2c-loop-test-{}", std::process::id()));
    // SAFETY: a new desktop that is never switched to. Closed below, after its threads ended.
    let desktop = unsafe { CreateDesktopW(name.as_ptr(), null(), null(), 0, GENERIC_ALL, null()) };
    assert!(!desktop.is_null(), "{}", std::io::Error::last_os_error());
    let shared = desktop as usize;
    let (ask, asked) = channel();
    let client = std::thread::spawn(move || tray_client(shared, &asked));
    let shell = std::thread::spawn(move || {
        ASK.set(Some(ask));
        let times = open_menu(shared);
        (times, SEEN.take())
    });
    let ((own, nested), seen) = shell.join().expect("shell thread");
    let answer = client.join().expect("client thread");
    // SAFETY: both threads that used the desktop have ended.
    assert_ne!(unsafe { CloseDesktop(desktop) }, 0);

    // Clock, window list and repaint.
    assert!(seen.timers >= 12, "{seen:?}");
    assert!(seen.paints >= 6, "{seen:?}");
    // Tray icons.
    assert_eq!((answer, seen.copied), (Some(1), 1));
    // One menu at a time. The attempt must not end the bookkeeping of the first.
    assert_eq!(seen.second, Some((0, true)));
    // The key ends the menu and runs right after it, once.
    assert_eq!((seen.postponed, seen.chosen), (1, Some(0)));
    assert_eq!(seen.hotkey, Some((7, 9)));
    // All that time belongs to the menu.
    assert!(nested >= 100, "nested={nested}");
    assert!(own < nested / 2, "own={own} nested={nested}");
}

fn msg(message: u32) -> MSG {
    MSG {
        hwnd: null_mut(),
        message,
        w_param: 0,
        l_param: 0,
        time: 0,
        pt: POINT::default(),
        l_private: 0,
    }
}

#[test]
fn a_dialog_does_not_hide_the_work_around_it() {
    // A message without a window has no handler, so nothing but the bookkeeping runs.
    assert!(run(&msg(WM_APP)) < SLOW_MS);
    assert_eq!(BUSY_SINCE.load(Ordering::Acquire), 0);
    NESTED_MS.set(0);
    let start = awake_ms();
    std::thread::sleep(Duration::from_millis(40));
    modal(|| modal(|| std::thread::sleep(Duration::from_millis(60))));
    let own = awake_ms() - start - NESTED_MS.get();
    // The inner loop counts once.
    assert!((60..200).contains(&NESTED_MS.get()), "{}", NESTED_MS.get());
    assert!(own >= 39, "own={own}");
    assert!(
        !leave_menu(null_mut(), WM_HOTKEY, 0, 0),
        "a dialog is no menu"
    );
}

thread_local! {
    static TICKS: Cell<u32> = const { Cell::new(0) };
}

// SAFETY: USER32 calls it for the timer set below.
unsafe extern "system" fn tick_once(_: HWND, _: u32, _: usize, _: u32) {
    TICKS.set(TICKS.get() + 1);
}

/// What was dropped is read by another thread while the taskbar still draws its clock.
#[test]
fn windows_go_on_while_a_thread_is_waited_for() {
    let slowly = || {
        std::thread::sleep(Duration::from_millis(300));
        7
    };
    // SAFETY: a timer of this thread, gone with it.
    let timer = unsafe { ffi::SetTimer(null_mut(), 0, 10, tick_once as *const c_void) };
    assert_ne!(timer, 0);
    assert_eq!(wait_for("s2c-test", slowly), Some(7));
    assert!(TICKS.get() >= 3, "{} ticks", TICKS.get());
    // An answer that is there at once, and one that never comes.
    assert_eq!(wait_for("s2c-test", || 8), Some(8));
    let none = wait_for("s2c-test", || -> u32 { panic!("a test's own panic") });
    assert_eq!(none, None);

    // The shell ends: nobody waits any longer, and the loop outside hears of it too.
    // SAFETY: plain calls for this thread's own queue.
    unsafe { ffi::PostQuitMessage(3) };
    assert_eq!(wait_for("s2c-test", slowly), None);
    let mut msg = msg(WM_APP);
    // SAFETY: a valid out pointer.
    let got = unsafe { ffi::GetMessageW(&raw mut msg, null_mut(), 0, 0) };
    assert_eq!((got, msg.message, msg.w_param), (0, ffi::WM_QUIT, 3));
}

#[test]
fn a_blockade_is_reported_once_and_only_when_it_is_long() {
    let mut reported = 0;
    // Waiting for the next message, for hours.
    assert_eq!(blocked(0, 9_000_000, &mut reported), None);
    assert_eq!(blocked(1_000, 3_999, &mut reported), None);
    assert_eq!(blocked(1_000, 4_000, &mut reported), Some(3_000));
    assert_eq!(blocked(1_000, 60_000, &mut reported), None);
    // The next one counts again.
    assert_eq!(blocked(61_000, 62_000, &mut reported), None);
    assert_eq!(blocked(61_000, 64_500, &mut reported), Some(3_500));
}
