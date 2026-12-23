//! Everything the shell starts for the user: programs, documents, shortcuts, addresses, applets.
//!
//! * A start never runs on the thread that draws the desktop and the taskbar. For a server that is
//!   switched off Windows waits 20 seconds and more, for a shortcut to one about a minute, and
//!   desktop, taskbar, Start and the keyboard hook would all stand still meanwhile.
//! * A start that fails says so. Windows explains itself (the broken shortcut, the program that is
//!   not there), so it is not told to keep quiet. A document without a program for its type gets
//!   the "Open with" window, and any other failure of a document a box with the reason.

use std::io;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows::Win32::Foundation::{
    ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND, WIN32_ERROR,
};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::PCWSTR;

use super::ffi::{SHELLEXECUTEINFOW, SW_SHOWNORMAL, ShellExecuteExW, wide};
use super::{open_rules, open_with_dialog};
use crate::platform::windows::long_path;

/// What is to be started, in Windows' own terms.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Order {
    /// `None`: what a double-click does.
    pub verb: Option<String>,
    pub file: String,
    pub params: String,
    pub dir: Option<String>,
}

impl Order {
    pub(super) fn new(file: impl Into<String>, params: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            params: params.into(),
            ..Self::default()
        }
    }

    /// A file by a double-click: its program starts in the folder the file is in.
    fn opening(path: &Path) -> Self {
        // Past `MAX_PATH` Windows would cut the path and open another file, or none.
        let path = long_path::shell_form(path);
        Self {
            dir: path.parent().map(|dir| dir.to_string_lossy().into_owned()),
            ..Self::new(path.to_string_lossy(), "")
        }
    }
}

/// Starts `order` on a thread of its own and returns at once.
pub(super) fn start(order: Order) {
    hand_over(move || {
        run(&order);
    });
}

/// Opens `path` as a double-click does, on a thread of its own, and returns at once.
pub(super) fn open(path: PathBuf) {
    hand_over(move || open_here(&path));
}

/// Does what the user asked for with `path` on a thread of its own. When it fails, a box says why.
pub(super) fn act(
    path: PathBuf,
    action: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
) {
    hand_over(move || {
        if let Err(why) = action(&path) {
            complain_here(&path, &why);
        }
    });
}

/// Says on a thread of its own why nothing came of what the user asked for with `path`.
pub(super) fn complain(path: &Path, why: impl ToString) {
    let why = why.to_string();
    act(path.to_path_buf(), move |_| Err(why));
}

fn complain_here(path: &Path, why: &str) {
    log::warn!("s2c-shell: {}: {why}", path.display());
    if !super::security_cli::was_cancelled(why) {
        show(path, why);
    }
}

pub(super) fn hand_over(work: impl FnOnce() + Send + 'static) {
    super::taskbar_pins::spawn_com_task("s2c-launch", work);
}

/// Starts `order` on this thread, which has COM and no windows to look after. False when it
/// didn't start; Windows has told the user why.
pub(super) fn run(order: &Order) -> bool {
    execute(order, false)
        .inspect_err(|err| log::warn!("s2c-shell: {} not started: {err}", order.file))
        .is_ok()
}

/// Starts `order` on this thread and leaves it to the caller to tell what went wrong.
pub(super) fn quietly(order: &Order) -> io::Result<()> {
    execute(order, true)
}

/// Opens `path` with the program of the user's own rule, or else with the one Windows has for it.
fn open_here(path: &Path) {
    match open_rules::try_launch_default(path) {
        Ok(true) => return,
        Ok(false) => {}
        Err(err) => log::warn!(
            "s2c-shell: the rule for {} failed, Windows opens it: {err}",
            path.display()
        ),
    }
    let order = Order::opening(path);
    if !is_document(path) {
        run(&order);
        return;
    }
    // Quiet: Windows' own box would only say that there is no program, and offer none.
    let Err(err) = quietly(&order) else {
        return;
    };
    log::warn!("s2c-shell: {} not opened: {err}", path.display());
    match after(err.raw_os_error(), path.exists()) {
        After::Nothing => {}
        After::ChooseProgram => {
            if let Err(err) = open_with_dialog::spawn_open_with(path, false) {
                tell(path, &err);
            }
        }
        After::Tell => tell(path, &reason(&err)),
    }
}

/// A file that needs a program to be opened, unlike a program, a script or a shortcut. For those
/// Windows says best itself what is wrong.
fn is_document(path: &Path) -> bool {
    !open_rules::ext_of(path).is_some_and(|ext| open_rules::runs_by_itself(&ext))
}

/// What follows when Windows didn't open a document.
#[derive(Debug, PartialEq, Eq)]
enum After {
    /// The user said no to the warning of Windows.
    Nothing,
    /// There is no program for it, or the one there was is gone.
    ChooseProgram,
    Tell,
}

fn after(error: Option<i32>, document_exists: bool) -> After {
    match error.map(|code| WIN32_ERROR(code.cast_unsigned())) {
        Some(ERROR_CANCELLED) => After::Nothing,
        Some(ERROR_NO_ASSOCIATION) => After::ChooseProgram,
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) if document_exists => {
            After::ChooseProgram
        }
        _ => After::Tell,
    }
}

/// The system's own words for `err`, without the number Rust adds.
pub(super) fn reason(err: &io::Error) -> String {
    err.raw_os_error()
        .map(|code| windows::core::Error::from(WIN32_ERROR(code.cast_unsigned())).message())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| err.to_string())
}

/// The system's own words for a path that leads nowhere.
pub(super) fn not_found() -> String {
    reason(&io::Error::from_raw_os_error(
        ERROR_PATH_NOT_FOUND.0.cast_signed(),
    ))
}

/// Says in a box why `path` wasn't opened. Blocks until it is read: for a worker.
pub(super) fn tell(path: &Path, why: &str) {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    show(
        path,
        &rust_i18n::t!("error.open_failed", name = name, error = why),
    );
}

fn show(path: &Path, text: &str) {
    let text = wide(text);
    let title = wide(&path.to_string_lossy());
    // SAFETY: both strings end with a NUL and outlive the box, which no window owns.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// Hands `order` to Windows and waits until it is carried out. Without `quiet` Windows tells the
/// user itself what went wrong; `ShellExecuteW` never does on 29716.
fn execute(order: &Order, quiet: bool) -> io::Result<()> {
    super::environment::before_launch();
    let verb = order.verb.as_deref().map(wide);
    let file = wide(&order.file);
    let params = (!order.params.is_empty()).then(|| wide(&order.params));
    let dir = order.dir.as_deref().map(wide);
    let text = |text: &Option<Vec<u16>>| text.as_ref().map_or(null(), Vec::as_ptr);
    let mut info = SHELLEXECUTEINFOW {
        cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The start is settled when the call returns: this thread ends soon.
        f_mask: SEE_MASK_NOASYNC | if quiet { SEE_MASK_FLAG_NO_UI } else { 0 },
        hwnd: null_mut(),
        lp_verb: text(&verb),
        lp_file: file.as_ptr(),
        lp_parameters: text(&params),
        lp_directory: text(&dir),
        n_show: SW_SHOWNORMAL,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    // SAFETY: the structure says its own size; its strings end with a NUL and outlive the call.
    if unsafe { ShellExecuteExW(&raw mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A dead server keeps the start busy for a minute; the desktop must go on.
    #[test]
    fn whoever_asks_for_a_start_goes_on_at_once() {
        let (go, wait) = mpsc::channel::<()>();
        let (told, was_told) = mpsc::channel();
        hand_over(move || {
            // Waits for the asking thread: were it the same one, nobody would ever answer.
            let answered = wait.recv_timeout(Duration::from_secs(20)).is_ok();
            told.send((answered, std::thread::current().id())).unwrap();
        });
        go.send(()).unwrap();
        let (answered, thread) = was_told.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!(answered);
        assert_ne!(thread, std::thread::current().id());
    }

    #[test]
    fn a_document_nothing_opens_asks_for_a_program_and_the_rest_is_told() {
        assert_eq!(after(Some(1155), true), After::ChooseProgram);
        // The program of the type was uninstalled: the document itself is there.
        assert_eq!(after(Some(2), true), After::ChooseProgram);
        assert_eq!(after(Some(3), true), After::ChooseProgram);
        // The document itself is gone, or nobody may read it.
        assert_eq!(after(Some(2), false), After::Tell);
        assert_eq!(after(Some(3), false), After::Tell);
        assert_eq!(after(Some(5), true), After::Tell);
        assert_eq!(after(Some(53), false), After::Tell);
        assert_eq!(after(None, true), After::Tell);
        // No to the warning for a file from the Internet: nobody needs to hear about it.
        assert_eq!(after(Some(1223), true), After::Nothing);
    }

    #[test]
    fn programs_scripts_and_shortcuts_are_left_to_windows_own_messages() {
        for name in ["a.exe", "b.LNK", "c.cmd", "d.url", "e.msi", "f.ps1"] {
            assert!(!is_document(&Path::new(r"C:\x").join(name)), "{name}");
        }
        for name in ["a.txt", "b.jpg", "c.unheard-of", "no extension"] {
            assert!(is_document(&Path::new(r"C:\x").join(name)), "{name}");
        }
    }

    #[test]
    fn a_file_starts_in_its_own_folder() {
        let order = Order::opening(Path::new(r"C:\Users\me\Desktop\Tool one.exe"));
        assert_eq!(order.file, r"C:\Users\me\Desktop\Tool one.exe");
        assert_eq!(order.dir.as_deref(), Some(r"C:\Users\me\Desktop"));
        assert_eq!((order.verb, order.params), (None, String::new()));
    }

    /// Windows is asked for real, and quietly: nothing opens, the error says why.
    #[test]
    fn a_start_that_fails_comes_back_with_its_reason() {
        let folder = tempfile::tempdir().unwrap();
        let gone = folder.path().join("not there.txt");
        let err = std::thread::spawn(move || {
            let _com = super::super::taskbar_pins::ComGuard::init();
            execute(&Order::opening(&gone), true).unwrap_err()
        })
        .join()
        .unwrap();
        assert_eq!(err.raw_os_error(), Some(2), "{err}");
        let told = reason(&err);
        assert!(!told.is_empty() && !told.contains("os error"), "{told}");
    }
}
