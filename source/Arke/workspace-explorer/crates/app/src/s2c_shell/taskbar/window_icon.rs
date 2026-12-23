//! The icon on the button of a window. The question goes to the program behind the window, and the
//! taskbar stands still until it has answered. So an answer is kept: the program is asked again
//! when its button has to be drawn again (Windows says so for a new icon and for a new title), and
//! otherwise now and then only.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::super::ffi::{self, HICON, HWND, WPARAM};
use super::super::window_cycle::Window;
use super::super::{foreground, menu_icons};
use super::picture::Picture;

/// How long one program may take to answer.
const ANSWER_MS: u32 = 30;
/// When one refresh of the taskbar has waited so long, the other programs are asked in the next.
const ROUND: Duration = Duration::from_millis(60);
/// When a program is asked again without a reason.
const GOOD_MS: u64 = 10_000;
/// The same for a window without an icon, which may get one without a word to anybody.
const NONE_MS: u64 = 1_000;
/// The same for a program that did not answer in time.
const LATE_MS: u64 = 2_000;

/// What is known about the icon of a window.
struct Known {
    title: String,
    /// The handle that the program named. The picture is a copy of it.
    named: usize,
    picture: Option<Rc<Picture>>,
    due: u64,
    late: bool,
}

enum Found {
    /// The handle that is known already.
    Same,
    New(usize, Picture),
}

struct Answer {
    found: Option<Found>,
    /// The program did not answer in time, or not at all.
    late: bool,
}

#[derive(Default)]
struct Memory(HashMap<Window, Known>);

impl Memory {
    fn asks(&self, window: Window, title: &str, now: u64) -> bool {
        self.0.get(&window).is_none_or(|known| {
            // A late program with a clock in its title would hold up every refresh.
            now >= known.due || (!known.late && known.title != title)
        })
    }

    fn named(&self, window: Window) -> usize {
        self.0.get(&window).map_or(0, |known| known.named)
    }

    fn learn(&mut self, window: Window, title: &str, answer: Answer, now: u64) {
        let before = self
            .0
            .remove(&window)
            .and_then(|known| Some((known.named, known.picture?)));
        let (named, picture) = match (answer.found, before) {
            // What a late program had is better than the icon of its class.
            (_, Some(before)) if answer.late => Some(before),
            (Some(Found::Same), before) => before,
            (Some(Found::New(named, picture)), _) => Some((named, Rc::new(picture))),
            (None, _) => None,
        }
        .map_or((0, None), |(named, picture)| (named, Some(picture)));
        let wait = match (answer.late, &picture) {
            (true, _) => LATE_MS,
            (false, None) => NONE_MS,
            (false, Some(_)) => GOOD_MS,
        };
        self.0.insert(
            window,
            Known {
                title: title.to_owned(),
                named,
                picture,
                due: now.saturating_add(wait),
                late: answer.late,
            },
        );
    }

    fn picture(&self, window: Window) -> Option<Rc<Picture>> {
        self.0.get(&window)?.picture.clone()
    }

    fn changed(&mut self, hwnd: usize) {
        for (window, known) in &mut self.0 {
            if window.hwnd == hwnd && !known.late {
                known.due = 0;
            }
        }
    }
}

thread_local! {
    /// Never borrowed while a program is asked: the taskbar's window gets messages meanwhile.
    static MEMORY: RefCell<Memory> = RefCell::default();
}

/// The button of `hwnd` has to be drawn again, says Windows.
pub(super) fn changed(hwnd: HWND) {
    MEMORY.with_borrow_mut(|memory| memory.changed(hwnd as usize));
}

/// One refresh of the taskbar.
#[derive(Default)]
pub(super) struct Round {
    waited: Duration,
    seen: HashSet<Window>,
}

impl Round {
    /// The icon of a window. `None` when it has none that can be seen.
    pub(super) fn icon(&mut self, hwnd: HWND, title: &str) -> Option<Rc<Picture>> {
        let window = foreground::window(hwnd)?;
        self.seen.insert(window);
        // SAFETY: reads a clock.
        let now = unsafe { ffi::GetTickCount64() };
        let (asks, named) =
            MEMORY.with_borrow(|memory| (memory.asks(window, title, now), memory.named(window)));
        if asks && self.waited < ROUND {
            let start = Instant::now();
            let answer = ask(hwnd, named);
            self.waited += start.elapsed();
            MEMORY.with_borrow_mut(|memory| memory.learn(window, title, answer, now));
        }
        MEMORY.with_borrow(|memory| memory.picture(window))
    }

    /// Forgets the windows that have no button any more.
    pub(super) fn end(self) {
        MEMORY.with_borrow_mut(|memory| memory.0.retain(|window, _| self.seen.contains(window)));
    }
}

/// The large icon of a window, for a place that shows it instead of the window. The program is
/// asked each time.
pub(super) fn large(hwnd: HWND) -> Option<Picture> {
    let kinds = [ffi::ICON_BIG];
    match first(hwnd, 0, &kinds, &[ffi::GCLP_HICON]).found? {
        Found::New(_, picture) => Some(picture),
        Found::Same => None,
    }
}

/// The first icon of `hwnd` that can be seen: its own, or the one of its class.
fn ask(hwnd: HWND, named: usize) -> Answer {
    let kinds = [ffi::ICON_SMALL2, ffi::ICON_SMALL, ffi::ICON_BIG];
    first(hwnd, named, &kinds, &[ffi::GCLP_HICONSM, ffi::GCLP_HICON])
}

fn first(hwnd: HWND, named: usize, kinds: &[WPARAM], classes: &[i32]) -> Answer {
    let look = |icon: usize| {
        if icon != 0 && icon == named {
            return Some(Found::Same);
        }
        menu_icons::shows(icon as HICON)
            .then(|| Picture::copy(icon as HICON))?
            .map(|copy| Found::New(icon, copy))
    };
    let mut late = false;
    for &kind in kinds {
        let mut icon = 0;
        // SAFETY: the message has no pointer. USER32 writes only the local result.
        let answered = unsafe {
            ffi::SendMessageTimeoutW(
                hwnd,
                ffi::WM_GETICON,
                kind,
                0,
                ffi::SMTO_ABORTIFHUNG,
                ANSWER_MS,
                &raw mut icon,
            )
        };
        if answered == 0 {
            late = true;
            break;
        }
        if let Some(found) = look(icon) {
            return Answer {
                found: Some(found),
                late,
            };
        }
    }
    let of_class = classes
        .iter()
        // SAFETY: a plain query. The window may be gone.
        .find_map(|&index| look(unsafe { ffi::GetClassLongPtrW(hwnd, index) }));
    Answer {
        found: of_class,
        late,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ptr::null_mut;
    use std::sync::mpsc;

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, IDI_APPLICATION, IDI_WARNING, LoadIconW,
    };

    use super::super::super::ffi::{LPARAM, LRESULT, WPARAM};
    use super::super::stage;
    use super::*;

    const WINDOW: Window = Window {
        hwnd: 7,
        pid: 1,
        tid: 2,
    };

    fn warning() -> HICON {
        // SAFETY: an icon of Windows, which nobody destroys.
        unsafe { LoadIconW(None, IDI_WARNING) }.unwrap().0
    }

    fn answer(named: usize, late: bool) -> Answer {
        let found = (named != 0).then(|| Found::New(named, Picture::copy(warning()).unwrap()));
        Answer { found, late }
    }

    /// An icon with nothing on it: every pixel lets the ground through.
    fn blank() -> HICON {
        let (mask, colors) = ([0xFFu8; 32], [0u8; 16 * 16 * 4]);
        // SAFETY: both buffers hold 16 times 16 pixels in the depths given.
        unsafe { CreateIcon(None, 16, 16, 1, 32, mask.as_ptr(), colors.as_ptr()) }
            .unwrap()
            .0
    }

    #[test]
    fn a_program_is_asked_once_and_again_when_something_changed() {
        let mut memory = Memory::default();
        assert!(memory.asks(WINDOW, "a", 1000));
        memory.learn(WINDOW, "a", answer(11, false), 1000);
        let first = memory.picture(WINDOW).unwrap();
        assert!(!memory.asks(WINDOW, "a", 1000 + GOOD_MS - 1));
        assert!(memory.asks(WINDOW, "a", 1000 + GOOD_MS));
        assert!(memory.asks(WINDOW, "b", 1001));
        memory.changed(8);
        assert!(!memory.asks(WINDOW, "a", 1001));
        memory.changed(7);
        assert!(memory.asks(WINDOW, "a", 1001));
        // The same handle: the same copy, so nothing has to be drawn.
        let same = Answer {
            found: Some(Found::Same),
            late: false,
        };
        memory.learn(WINDOW, "a", same, 2000);
        assert!(Rc::ptr_eq(&first, &memory.picture(WINDOW).unwrap()));
        assert_eq!(memory.named(WINDOW), 11);
        memory.learn(WINDOW, "a", answer(12, false), 3000);
        assert!(!Rc::ptr_eq(&first, &memory.picture(WINDOW).unwrap()));
        // It has none any more, and may get another one without a word.
        memory.learn(WINDOW, "a", answer(0, false), 4000);
        assert!(memory.picture(WINDOW).is_none());
        assert!(!memory.asks(WINDOW, "a", 4000 + NONE_MS - 1));
        assert!(memory.asks(WINDOW, "a", 4000 + NONE_MS));
        // Another window under the same number.
        let other = Window { tid: 3, ..WINDOW };
        assert!(memory.asks(other, "a", 4001));
    }

    #[test]
    fn a_late_program_keeps_its_icon_and_is_left_alone_for_a_while() {
        let mut memory = Memory::default();
        memory.learn(WINDOW, "a", answer(11, false), 1000);
        let first = memory.picture(WINDOW).unwrap();
        // The icon of its class, because the program itself did not answer.
        memory.learn(WINDOW, "a", answer(12, true), 2000);
        assert!(Rc::ptr_eq(&first, &memory.picture(WINDOW).unwrap()));
        assert_eq!(memory.named(WINDOW), 11);
        memory.changed(7);
        assert!(!memory.asks(WINDOW, "b", 2000 + LATE_MS - 1));
        assert!(memory.asks(WINDOW, "b", 2000 + LATE_MS));
        // One that was late from the start has the icon of its class until it answers.
        let other = Window { hwnd: 9, ..WINDOW };
        memory.learn(other, "a", answer(12, true), 2000);
        assert!(memory.picture(other).is_some());
        assert_eq!(memory.named(other), 12);
    }

    #[test]
    fn an_icon_without_anything_on_it_is_none() {
        assert!(menu_icons::shows(warning()));
        assert!(!menu_icons::shows(null_mut()));
        let blank = blank();
        assert!(!menu_icons::shows(blank));
        // SAFETY: the icon made above. After that its handle is dead.
        unsafe { ffi::DestroyIcon(blank) };
        assert!(!menu_icons::shows(blank));
    }

    thread_local! {
        /// What [`named`] answers to small2, small and big.
        static ICONS: Cell<[HICON; 3]> = const { Cell::new([null_mut(); 3]) };
        static ASKED: Cell<usize> = const { Cell::new(0) };
    }

    // SAFETY: a procedure for a window of this test's thread.
    unsafe extern "system" fn named(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg != ffi::WM_GETICON {
            // SAFETY: passed on from USER32.
            return unsafe { ffi::DefWindowProcW(h, msg, w, l) };
        }
        ASKED.set(ASKED.get() + 1);
        let [small2, small, big] = ICONS.get();
        let icon = match w {
            ffi::ICON_SMALL2 => small2,
            ffi::ICON_SMALL => small,
            _ => big,
        };
        icon as LRESULT
    }

    /// The window of the notice for a new phone had an empty place before its title.
    #[test]
    fn a_window_shows_the_first_icon_that_can_be_seen() {
        const GWLP_WNDPROC: i32 = -4;
        let procedure: stage::Procedure = named;
        let hwnd = stage::window("S2CTestWindowIcon");
        // SAFETY: the procedure of a window made above.
        unsafe { ffi::SetWindowLongPtrW(hwnd, GWLP_WNDPROC, procedure as usize as isize) };
        let icon = |title: &str| {
            let mut round = Round::default();
            let icon = round.icon(hwnd, title);
            round.end();
            icon
        };
        let blank = blank();
        ICONS.set([blank, null_mut(), warning()]);
        let big = icon("a").expect("the big one can be seen");
        assert_eq!(ASKED.take(), 3);
        assert!(Rc::ptr_eq(&big, &icon("a").unwrap()));
        assert_eq!(ASKED.take(), 0, "nothing changed");
        // SAFETY: an icon of Windows, which nobody destroys.
        let small = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap().0;
        ICONS.set([small, null_mut(), warning()]);
        changed(hwnd);
        assert!(!Rc::ptr_eq(&big, &icon("a").unwrap()));
        assert_eq!(ASKED.take(), 1);
        // Nothing to see: the program's own icon takes the place.
        ICONS.set([blank; 3]);
        assert!(icon("b").is_none());
        // A window without a button is forgotten.
        Round::default().end();
        assert!(MEMORY.with_borrow(|memory| memory.0.is_empty()));
        // SAFETY: made above.
        unsafe {
            ffi::DestroyWindow(hwnd);
            ffi::DestroyIcon(blank);
        }
        assert!(icon("b").is_none());
    }

    /// This is what lets a program be asked so seldom. The window is cloaked before it is shown,
    /// so nobody sees it.
    #[test]
    #[expect(clippy::print_stderr, reason = "a test that checked nothing says so")]
    fn windows_says_when_a_window_gets_another_icon_or_title() {
        use windows::Win32::Foundation::HWND as Handle;
        use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, WM_SETICON, WM_SETTEXT,
        };
        let name = ffi::wide("SHELLHOOK");
        let title = ffi::wide("title");
        let (shell, hwnd) = (
            stage::window("S2CTestShellHook"),
            stage::window("S2CTestIconOwner"),
        );
        let cloak = 1i32;
        // SAFETY: windows of this thread, and pointers to values that outlive the calls.
        unsafe {
            let hook = ffi::RegisterWindowMessageW(name.as_ptr());
            assert_ne!(ffi::RegisterShellHookWindow(shell), 0);
            DwmSetWindowAttribute(Handle(hwnd), DWMWA_CLOAK, (&raw const cloak).cast(), 4).unwrap();
            let word = |code: usize| {
                let end = Instant::now() + Duration::from_secs(1);
                while Instant::now() < end {
                    let mut msg = MSG::default();
                    while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let about = (msg.wParam.0 & 0x7FFF, msg.lParam.0);
                        if msg.message == hook && about == (code, hwnd as isize) {
                            return true;
                        }
                        DispatchMessageW(&raw const msg);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                false
            };
            ffi::ShowWindow(hwnd, 4);
            if word(ffi::HSHELL_WINDOWCREATED) {
                ffi::SendMessageW(hwnd, WM_SETICON, ffi::ICON_BIG, warning() as LPARAM);
                assert!(word(ffi::HSHELL_REDRAW), "the icon");
                ffi::SendMessageW(hwnd, WM_SETTEXT, 0, title.as_ptr() as LPARAM);
                assert!(word(ffi::HSHELL_REDRAW), "the title");
            } else {
                eprintln!("not checked: Windows tells the desktop with the keyboard only.");
            }
            ffi::DeregisterShellHookWindow(shell);
            ffi::DestroyWindow(shell);
            ffi::DestroyWindow(hwnd);
        }
    }

    #[test]
    fn programs_that_do_not_answer_hold_up_one_refresh_for_a_moment_only() {
        const COUNT: usize = 8;
        let (tell, told) = mpsc::channel();
        let (go, gone) = mpsc::channel::<()>();
        let program = std::thread::spawn(move || {
            let windows: Vec<HWND> = (0..COUNT)
                .map(|_| stage::window("S2CTestLateWindow"))
                .collect();
            tell.send(windows.iter().map(|&h| h as usize).collect::<Vec<_>>())
                .unwrap();
            // It never looks at its messages.
            let _ = gone.recv();
            for hwnd in windows {
                // SAFETY: made above, on this thread.
                unsafe { ffi::DestroyWindow(hwnd) };
            }
        });
        let windows = told.recv().unwrap();
        let refresh = || {
            let mut round = Round::default();
            for &hwnd in &windows {
                assert!(round.icon(hwnd as HWND, "a").is_none());
            }
            let waited = round.waited;
            round.end();
            (waited, MEMORY.with_borrow(|memory| memory.0.len()))
        };
        let (waited, asked) = refresh();
        assert!((1..COUNT).contains(&asked), "{asked} in {waited:?}");
        // The others have their turn later.
        let rounds = (0..COUNT).take_while(|_| refresh().1 < COUNT).count();
        assert!(rounds < COUNT, "not all were asked");
        drop(go);
        program.join().unwrap();
    }
}
