//! The progress bar on a window's taskbar button (`ITaskbarList3`), for file operations under way
//! (#895).
//!
//! The calls go to the shell's taskbar, which can be slow or stuck, so they are made by a thread
//! of their own that the UI thread only hands requests to; nothing here waits for the taskbar. A
//! window with no button (not shown yet, or the shell restarted) is skipped without a word.
//!
//! A taskbar that doesn't take these calls is asked once and named once in the log: requests come
//! several times a second while something is copied (S2C).

use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{
    ITaskbarList3, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetPropW};
use windows::core::w;

use crate::types::{TaskbarProgress, WindowRef};
use crate::windows::fileops::Com;

type Request = (WindowRef, TaskbarProgress);

/// Where requests go: the thread that talks to the taskbar, started by the first one (`None` when
/// it couldn't be started).
static WORKER: OnceLock<Option<flume::Sender<Request>>> = OnceLock::new();

/// Shows `progress` on `window`'s taskbar button. Returns at once.
pub fn set(window: WindowRef, progress: TaskbarProgress) {
    if let Some(requests) = WORKER.get_or_init(start) {
        // The thread only ends with the process.
        let _ = requests.send((window, progress));
    }
}

fn start() -> Option<flume::Sender<Request>> {
    let (tx, rx) = flume::unbounded();
    match std::thread::Builder::new()
        .name("taskbar progress".into())
        .spawn(move || run(&rx))
    {
        Ok(_) => Some(tx),
        Err(err) => {
            log::warn!("no thread for the taskbar progress: {err}");
            None
        }
    }
}

fn run(requests: &flume::Receiver<Request>) {
    let Ok(_com) = Com::init_waiting() else {
        log::warn!("taskbar progress: COM isn't available");
        return;
    };
    let mut list = Asked::default();
    while let Ok((window, progress)) = requests.recv() {
        if let Some(list) = list.get(Taskbar::now, taskbar_list) {
            apply(list, window, progress);
        }
    }
}

/// The taskbar there is: its window, and the window in it that these calls go to. The interface
/// finds that one in a property of the taskbar and refuses to start while there is none.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Taskbar {
    window: isize,
    tasks: isize,
}

impl Taskbar {
    fn now() -> Self {
        // SAFETY: a search by a constant class name; there may be no such window.
        let window = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap_or_default();
        // SAFETY: reads a property of that window; a window that is gone, or none, has no
        // properties.
        let tasks = unsafe { GetPropW(window, w!("TaskbandHWND")) };
        Self {
            window: window.0 as isize,
            tasks: tasks.0 as isize,
        }
    }
}

/// The taskbar's interface: kept once it was given. A taskbar that refused it is asked again only
/// when it was made anew, or has its list of tasks by now.
struct Asked<L> {
    list: Option<L>,
    refused: Option<Taskbar>,
}

impl<L> Default for Asked<L> {
    fn default() -> Self {
        Self {
            list: None,
            refused: None,
        }
    }
}

impl<L> Asked<L> {
    fn get(&mut self, now: impl Fn() -> Taskbar, ask: impl Fn() -> Option<L>) -> Option<&L> {
        if self.list.is_none() {
            let now = now();
            if self.refused != Some(now) {
                self.list = ask();
                self.refused = self.list.is_none().then_some(now);
            }
        }
        self.list.as_ref()
    }
}

fn taskbar_list() -> Option<ITaskbarList3> {
    // SAFETY: COM is initialized on this thread; the class id is a constant.
    let made: windows::core::Result<ITaskbarList3> =
        unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) };
    let list = made
        .inspect_err(|err| log::warn!("taskbar progress: no taskbar list: {err}"))
        .ok()?;
    // SAFETY: a valid interface just created on this thread.
    unsafe { list.HrInit() }
        .inspect_err(|err| log::warn!("taskbar progress: the taskbar list wouldn't start: {err}"))
        .ok()?;
    Some(list)
}

fn apply(list: &ITaskbarList3, window: WindowRef, progress: TaskbarProgress) {
    let hwnd = HWND(window.raw() as *mut core::ffi::c_void);
    let (flag, share) = match progress {
        TaskbarProgress::Off => (TBPF_NOPROGRESS, None),
        TaskbarProgress::Indeterminate => (TBPF_INDETERMINATE, None),
        TaskbarProgress::Percent(share) => (TBPF_NORMAL, Some(share)),
        TaskbarProgress::Paused(share) => (TBPF_PAUSED, Some(share)),
    };
    if let Some(share) = share {
        // SAFETY: a valid interface on its own thread; the window is a plain handle, which the
        // call checks.
        let _ = unsafe { list.SetProgressValue(hwnd, u64::from(share.min(100)), 100) };
    }
    // Errors are for a window with no taskbar button (not shown yet, a tool window, or the
    // shell restarted), which has nothing to show.
    // SAFETY: as above.
    let _ = unsafe { list.SetProgressState(hwnd, flag) };
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// 6.11.5: a taskbar without this interface was asked, and named in the log, five times a
    /// second for as long as something was copied.
    #[test]
    fn a_taskbar_that_refuses_is_asked_once() {
        let bar = Cell::new(Taskbar {
            window: 0x10,
            tasks: 0,
        });
        let takes = Cell::new(false);
        let questions = Cell::new(0);
        let ask = || {
            questions.set(questions.get() + 1);
            takes.get().then_some("the list")
        };
        let mut list = Asked::default();
        for _ in 0..5 {
            assert!(list.get(|| bar.get(), ask).is_none());
        }
        assert_eq!(questions.get(), 1, "the same taskbar gives the same answer");

        // The shell started again: another taskbar, which refuses as well.
        bar.set(Taskbar {
            window: 0x20,
            tasks: 0,
        });
        for _ in 0..5 {
            assert!(list.get(|| bar.get(), ask).is_none());
        }
        assert_eq!(questions.get(), 2);

        // The same one has its list of tasks now, and takes the calls.
        takes.set(true);
        assert!(list.get(|| bar.get(), ask).is_none(), "nothing changed yet");
        bar.set(Taskbar {
            window: 0x20,
            tasks: 0x21,
        });
        for _ in 0..5 {
            assert_eq!(list.get(|| bar.get(), ask).copied(), Some("the list"));
        }
        assert_eq!(questions.get(), 3, "what was given is kept");
    }
}
