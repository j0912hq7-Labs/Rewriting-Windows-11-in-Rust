//! Windows' own window that asks which program opens a file.
//!
//! Only Windows can write a choice that every program follows: it signs it, and it watches the
//! ones it has. So its window comes first, asked for as Explorer's Properties do
//! (`arke_platform::windows::open_with_launcher`). Arke's own dialog asks where `OpenWith.exe` is
//! missing, is sent to another program (a `Debugger` under `Image File Execution Options`), fails
//! or shows nothing.
//!
//! `OpenWith.exe` reports success whatever happened: a program chosen, the window closed, or
//! nothing shown because it couldn't get to the front. So its window is looked for meanwhile, and
//! what the user chose is read back from Windows afterwards. A choice made there ends Arke's rule
//! for the type (`open_rules`).

use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use arke_platform::windows::long_path;
use arke_platform::windows::open_with_launcher::{Ask, Launcher};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{SC_RESTORE, SW_SHOWNORMAL, WM_SYSCOMMAND};
use windows::core::PCWSTR;

use crate::s2c_shell::open_rules::registry;
use crate::s2c_shell::open_rules::{self, Association};
use crate::s2c_shell::taskbar_pins::ComGuard;
use crate::s2c_shell::{desktop, ffi, foreground, l10n};

const PROGRAM: &str = "openwith.exe";
/// What `OpenWith.exe` shows while it isn't allowed to the front: a minimized window whose
/// taskbar button flashes until the user clicks it.
const WAITING: &str = "Open With Dummy Window Class For Interim Dialog";
/// Where Windows looks for a program to start in place of `OpenWith.exe`.
const REDIRECTION: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\OpenWith.exe";

/// Asks which program opens `path`; with `set_default`, only which one opens its type from now
/// on. Blocks until the user answered, and closing the window without an answer is no error.
/// `owner`, a window of this process, waits disabled meanwhile and says which monitor to use:
/// never call this on its thread.
pub(crate) fn choose(path: &Path, owner: Option<HWND>, set_default: bool) -> Result<(), String> {
    if set_default && crate::shell::keeps_its_program(path) {
        return Err(l10n::tr("r3m.ow.runs_itself").to_owned());
    }
    let _com = ComGuard::init();
    let ext = open_rules::ext_of(path);
    let now = || ext.as_deref().map(Association::read).unwrap_or_default();
    let before = now();
    let answered = ask(path, ext.is_some(), owner, set_default);
    let after = now();
    if after.chosen_since(&before) {
        let ext = ext.as_deref().unwrap_or_default();
        log::info!(
            "open with: .{ext} files open with {} now, as chosen in Windows",
            after.chosen().unwrap_or_default()
        );
        // One that can't be removed is no harm: the later choice beats it.
        if let Err(err) = open_rules::remove_rule(ext) {
            log::warn!("open with: Arke's rule for .{ext} stays: {err}");
        }
        return Ok(());
    }
    answered.or_else(|why| {
        log::warn!("open with: Windows' window isn't there, Arke's own asks: {why}");
        super::own_dialog(path, set_default)
    })
}

/// Shows Windows' window until it closes. An error says why there was none.
fn ask(path: &Path, has_type: bool, owner: Option<HWND>, set_default: bool) -> Result<(), String> {
    refused(is_there(), debugger().as_deref()).map_or(Ok(()), Err)?;
    if arke_core::path::over_max_path(&long_path::shell_form(path)) {
        // Cut at `MAX_PATH`, it would be another file's name.
        return if set_default {
            Err("no form of the path is short enough".to_owned())
        } else {
            ask_by_item(path, owner)
        };
    }
    let launcher = Launcher::start().map_err(|err| format!("{PROGRAM} didn't start: {err}"))?;
    let question = question(path, has_type, set_default);
    come_to_front(owner);
    let waits = owner.filter(|&owner| is_enabled(owner));
    let closed = AtomicBool::new(false);
    let (answer, shown) = std::thread::scope(|scope| {
        let watch = std::thread::Builder::new()
            .name("open-with-watch".to_owned())
            .spawn_scoped(scope, || was_shown(&closed));
        let answer = launcher.show(path, owner, question);
        closed.store(true, Ordering::Relaxed);
        // Without the watcher nobody knows: asking twice would be worse.
        let shown = watch.map_or(true, |watch| watch.join().unwrap_or(true));
        (answer, shown)
    });
    // An `OpenWith.exe` that ended early never gave the window back.
    if let Some(owner) = waits
        && !is_enabled(owner)
    {
        // SAFETY: one of Arke's own windows.
        let _ = unsafe { EnableWindow(owner, true) };
    }
    if let Some(owner) = waits {
        back_to(owner);
    }
    answer.map_err(|err| format!("{PROGRAM} failed: {err}"))?;
    if shown {
        Ok(())
    } else {
        Err(format!("{PROGRAM} showed nothing"))
    }
}

/// Why Windows can't be asked, by whether `OpenWith.exe` is there and what its `Debugger` is.
/// Pure.
fn refused(there: bool, debugger: Option<&str>) -> Option<String> {
    if !there {
        return Some(format!("{PROGRAM} is missing"));
    }
    debugger.map(|debugger| format!("{PROGRAM} is sent to {debugger}"))
}

fn is_there() -> bool {
    std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("System32")
        .join(PROGRAM)
        .is_file()
}

fn debugger() -> Option<String> {
    registry::string(HKEY_LOCAL_MACHINE, REDIRECTION, Some("Debugger"))
}

/// Which window: the one with "Always" is for files whose type may go to another program. Pure.
fn question(path: &Path, has_type: bool, set_default: bool) -> Ask {
    if crate::shell::keeps_its_program(path) {
        Ask::Once
    } else if set_default && has_type {
        Ask::Default
    } else {
        Ask::Open
    }
}

/// The file's own "Open with" command, for a path the window can't be handed: it takes the item
/// instead. It returns at once, so nothing is known of the answer; a choice made in it counts all
/// the same when the type is opened next.
fn ask_by_item(path: &Path, owner: Option<HWND>) -> Result<(), String> {
    let item = long_path::shell_item(path).ok_or("the path is too long")?;
    let verb = ffi::wide("openas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
        hwnd: owner.unwrap_or_default(),
        lpVerb: PCWSTR(verb.as_ptr()),
        lpIDList: item.as_ptr().cast_mut().cast(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the item and the verb outlive the call.
    unsafe { ShellExecuteExW(&raw mut info) }.map_err(|err| err.to_string())
}

/// `OpenWith.exe` gets to the front only from a program that is there: one of Arke's windows, if
/// none is, or the desktop.
fn come_to_front(owner: Option<HWND>) {
    if is_ours(foreground::current()) {
        return;
    }
    let window = owner.map_or_else(desktop::desktop_hwnd, |owner| owner.0);
    if is_ours(window) {
        // SAFETY: one of this process's own windows. Windows may refuse, which leaves the
        // flashing button.
        unsafe { ffi::SetForegroundWindow(window) };
    }
}

/// A click beside the window closes it too. `owner` was disabled at that moment, so the click
/// activated nobody, and keys would go nowhere. Any other end leaves somebody in front.
fn back_to(owner: HWND) {
    for _ in 0..5 {
        let front = foreground::current();
        if front.is_null() {
            // SAFETY: one of this process's own windows. A refusal changes nothing.
            unsafe { ffi::SetForegroundWindow(owner.0) };
            return;
        }
        if !is_picker(front) {
            return;
        }
        // It is still going away.
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn is_ours(hwnd: ffi::HWND) -> bool {
    foreground::window(hwnd).is_some_and(|window| window.pid == std::process::id())
}

fn is_enabled(hwnd: HWND) -> bool {
    // SAFETY: a plain query; a window that is gone isn't enabled.
    unsafe { IsWindowEnabled(hwnd) }.as_bool()
}

/// Looks for `OpenWith.exe`'s window until `closed`: whether the user could answer it.
fn was_shown(closed: &AtomicBool) -> bool {
    let mut watch = Watch::default();
    while !closed.load(Ordering::Relaxed) {
        let front = foreground::current();
        let waiting = waiting_window();
        match watch.look(&Look {
            in_front: is_picker(front),
            waiting: waiting.is_some(),
            arke_in_front: is_ours(front),
        }) {
            Step::Shown => return true,
            Step::LetUp => {
                if let Some(waiting) = waiting {
                    let_up(waiting);
                }
            }
            Step::Wait => {}
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    watch.was_offered()
}

/// What there is to see at one moment.
struct Look {
    /// A window of `OpenWith.exe` is in front.
    in_front: bool,
    /// It waits as a flashing button on the taskbar.
    waiting: bool,
    /// One of Arke's windows is in front: the user hasn't gone elsewhere.
    arke_in_front: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Shown,
    /// Let the waiting window come up.
    LetUp,
    Wait,
}

/// What was seen so far.
#[derive(Default)]
struct Watch {
    offered: bool,
    let_up: bool,
}

impl Watch {
    fn look(&mut self, now: &Look) -> Step {
        if now.in_front {
            Step::Shown
        } else if now.waiting && now.arke_in_front && !self.let_up {
            self.let_up = true;
            Step::LetUp
        } else {
            self.offered |= now.waiting && !self.let_up;
            Step::Wait
        }
    }

    /// Whether the user had a button to click and closed that one instead. One that Arke let up
    /// and that still didn't show anything offered nothing.
    const fn was_offered(&self) -> bool {
        self.offered && !self.let_up
    }
}

fn is_picker(hwnd: ffi::HWND) -> bool {
    foreground::window(hwnd)
        .and_then(|window| ffi::query_process_image_basename_lower(window.pid))
        .is_some_and(|name| name == PROGRAM)
}

fn waiting_window() -> Option<ffi::HWND> {
    let class = ffi::wide(WAITING);
    // SAFETY: the class name outlives the call.
    let hwnd = unsafe { ffi::FindWindowW(class.as_ptr(), null()) };
    (!hwnd.is_null()).then_some(hwnd)
}

/// Does what a click on the flashing button would, with the right to come to the front that this
/// process has and `OpenWith.exe` hasn't.
fn let_up(waiting: ffi::HWND) {
    let Some(window) = foreground::window(waiting) else {
        return;
    };
    // SAFETY: gives up this process's own right to the front to the one asked.
    let allowed = unsafe { ffi::AllowSetForegroundWindow(window.pid) } != 0;
    // SAFETY: the command a taskbar button sends, posted to a window that takes it.
    let posted = unsafe { ffi::PostMessageW(waiting, WM_SYSCOMMAND, SC_RESTORE as usize, 0) } != 0;
    log::info!("open with: {PROGRAM} waited behind, let up: {allowed}, {posted}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_not_asked_when_it_cannot_answer() {
        assert_eq!(refused(true, None), None);
        assert!(refused(false, None).is_some());
        assert!(refused(true, Some(r"C:\Windows\explorer.exe --s2c-open-with")).is_some());
        assert!(refused(true, Some("other.exe")).is_some());
    }

    /// "Always" for a document, "Set default" for its type, and neither for what Windows runs:
    /// Notepad for all .exe files stops every program from starting.
    #[test]
    fn programs_never_get_a_default() {
        let ask = |name: &str, set_default| {
            let path = Path::new(name);
            question(path, path.extension().is_some(), set_default)
        };
        assert_eq!(ask(r"C:\图片\一 二.jpg", false), Ask::Open);
        assert_eq!(ask(r"\\nas\share\a.png", true), Ask::Default);
        assert_eq!(ask(r"C:\README", false), Ask::Open);
        assert_eq!(ask(r"C:\README", true), Ask::Open, "there is no type");
        assert_eq!(ask(r"C:\setup.EXE", false), Ask::Once);
        assert_eq!(ask(r"C:\app.lnk", false), Ask::Once);
        assert_eq!(ask(r"C:\app.lnk", true), Ask::Once);
        assert!(choose(Path::new(r"C:\setup.exe"), None, true).is_err());
    }

    const NOTHING: Look = Look {
        in_front: false,
        waiting: false,
        arke_in_front: true,
    };

    #[test]
    fn a_window_in_front_was_shown() {
        let mut watch = Watch::default();
        assert_eq!(watch.look(&NOTHING), Step::Wait);
        let shown = Look {
            in_front: true,
            arke_in_front: false,
            ..NOTHING
        };
        assert_eq!(watch.look(&shown), Step::Shown);
    }

    #[test]
    fn nothing_seen_is_nothing_shown() {
        let mut watch = Watch::default();
        assert_eq!(watch.look(&NOTHING), Step::Wait);
        assert!(!watch.was_offered());
    }

    /// The user still waits in Arke's window: the picker comes up without a click, once.
    #[test]
    fn a_window_waiting_behind_arke_is_let_up() {
        let mut watch = Watch::default();
        let waiting = Look {
            waiting: true,
            ..NOTHING
        };
        assert_eq!(watch.look(&waiting), Step::LetUp);
        assert_eq!(watch.look(&waiting), Step::Wait);
        assert!(!watch.was_offered(), "it was let up and showed nothing");
    }

    /// The user went to another program: the button flashes there, and closing it is an answer.
    #[test]
    fn a_button_the_user_closed_was_an_answer() {
        let mut watch = Watch::default();
        let waiting = Look {
            waiting: true,
            arke_in_front: false,
            ..NOTHING
        };
        assert_eq!(watch.look(&waiting), Step::Wait);
        assert!(watch.was_offered());
        // Back in Arke, it comes up.
        let back = Look {
            arke_in_front: true,
            ..waiting
        };
        assert_eq!(watch.look(&back), Step::LetUp);
    }
}
