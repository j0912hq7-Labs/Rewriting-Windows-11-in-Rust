//! "Open with": who asks the user which program opens a file.
//!
//! Windows' own window asks first ([`native`]): only what is chosen there counts for every
//! program. Where it can't be shown Arke's own dialog asks. That is plain Win32 (user32 controls,
//! no comctl32, no XAML), per-monitor DPI aware, centered on the work area of the monitor under
//! the cursor, never smaller than 440x480 px, and runs in a process of its own:
//! `explorer.exe --s2c-open-with "<path>" [--set-default]`. What "always" can keep there is in
//! [`register`].
//!
//! The process is also accepted as the IFEO debugger of `OpenWith.exe`:
//! `explorer.exe [--s2c-open-with] C:\Windows\System32\OpenWith.exe [-override] "<path>"`.

pub(crate) mod native;
mod register;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

/// The command-line flag that opens the dialog.
pub const OPEN_WITH_FLAG: &str = "--s2c-open-with";
/// Ticks "Always use the selected program" (Properties › Change..., "set default").
pub const SET_DEFAULT_FLAG: &str = "--set-default";
/// Leaves "Always use the selected program" unticked for a one-off launch.
pub const ONCE_FLAG: &str = "--once";

/// Design size of the window, in DIPs.
const WANT_DIP: (i32, i32) = (480, 540);
/// Smallest window, in DIPs (never below 440x480 physical pixels either).
const MIN_DIP: (i32, i32) = (440, 480);

/// Exit codes of the dialog's process: a program was picked, the window was closed without one,
/// or there was no window.
const PICKED: u8 = 0;
const CLOSED: u8 = 1;
const NO_FILE: u8 = 2;
const NO_WINDOW: u8 = 3;

/// Asks which program opens `path`, or with `set_default` only which one opens its type from now
/// on, on a thread of its own: the shell's threads have windows to look after. Returns at once;
/// what fails later is told in a message box.
pub fn spawn_open_with(path: &Path, set_default: bool) -> Result<(), String> {
    spawn_from(None, path, set_default)
}

/// [`spawn_open_with`] from `owner`, a window of this process.
pub(super) fn spawn_from(
    owner: Option<super::ffi::HWND>,
    path: &Path,
    set_default: bool,
) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("spawn_open_with: empty path".into());
    }
    let path = if path.is_relative() {
        std::env::current_dir()
            .map(|d| d.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    let owner = owner.map(|hwnd| hwnd as usize);
    std::thread::Builder::new()
        .name("open-with".to_owned())
        .spawn(move || {
            let owner = owner.map(|hwnd| windows::Win32::Foundation::HWND(hwnd as *mut c_void));
            if let Err(err) = native::choose(&path, owner, set_default) {
                log::error!("open with: {}: {err}", path.display());
                win::message(owner, &err);
            }
        })
        .map(drop)
        .map_err(|err| format!("spawn_open_with: {err}"))
}

/// Arke's own dialog for `path`, in a process of its own. Blocks until it closes.
fn own_dialog(path: &Path, set_default: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Debug builds are console programs: no console window for the dialog process.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let failed = |err: String| format!("{}{err}", super::l10n::tr("r3m.ow.no_window"));
    let exe = std::env::current_exe().map_err(|err| failed(err.to_string()))?;
    super::environment::before_launch();
    let mut command = std::process::Command::new(exe);
    command
        .arg(OPEN_WITH_FLAG)
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW);
    if set_default {
        command.arg(SET_DEFAULT_FLAG);
    }
    let mut child = command.spawn().map_err(|err| failed(err.to_string()))?;
    // SAFETY: plain Win32 call; lets the dialog take the foreground from the clicking process.
    unsafe { super::ffi::AllowSetForegroundWindow(child.id()) };
    let ended = child.wait().map_err(|err| failed(err.to_string()))?;
    match ended.code().and_then(|code| u8::try_from(code).ok()) {
        Some(PICKED | CLOSED) => Ok(()),
        _ => Err(failed(ended.to_string())),
    }
}

/// What the dialog was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWithRequest {
    /// The file to open (empty when the command line named none, e.g. `OpenWith.exe -Embedding`).
    pub path: PathBuf,
    /// "Always use the selected program" ticked explicitly from the command line (`--set-default`).
    pub set_default: bool,
    /// Explicitly requested one-shot open (`--once`), leaving the checkbox unchecked initially.
    pub once: bool,
}

/// Whether `token` names `OpenWith.exe` (any directory, any case, quoted or not).
fn is_open_with_exe(token: &str) -> bool {
    let t = token.trim().trim_matches('"');
    let lower = t.to_ascii_lowercase();
    lower == "openwith" || lower == "openwith.exe" || lower.ends_with("\\openwith.exe")
        || lower.ends_with("/openwith.exe")
}

/// Parses this process's command line (`args[0]` is the program). `None` when it is not an
/// Open-With request: neither [`OPEN_WITH_FLAG`] nor an IFEO `OpenWith.exe` launch.
pub fn parse_open_with_args(args: &[String]) -> Option<OpenWithRequest> {
    let tokens = args.get(1..).unwrap_or_default();
    let flagged = tokens.iter().any(|a| a == OPEN_WITH_FLAG);
    let ifeo = tokens.first().is_some_and(|t| is_open_with_exe(t));
    if !flagged && !ifeo {
        return None;
    }
    let mut set_default = false;
    let mut once = false;
    let mut dropped_exe = false;
    let mut rest: Vec<&str> = Vec::new();
    for token in tokens {
        let t = token.as_str();
        let lower = t.to_ascii_lowercase();
        if t == OPEN_WITH_FLAG {
            continue;
        }
        if t == SET_DEFAULT_FLAG {
            set_default = true;
            continue;
        }
        if t == ONCE_FLAG {
            once = true;
            continue;
        }
        if !dropped_exe && rest.is_empty() && is_open_with_exe(t) {
            dropped_exe = true;
            continue;
        }
        if matches!(
            lower.as_str(),
            "-override" | "/override" | "-embedding" | "/embedding"
        ) {
            continue;
        }
        if rest.is_empty() && lower.starts_with("--s2c-") {
            continue;
        }
        rest.push(t);
    }
    let joined = rest.join(" ");
    let path = joined.trim().trim_matches('"').trim();
    Some(OpenWithRequest {
        path: PathBuf::from(path),
        set_default,
        once,
    })
}

/// Whether the "Always use the selected program" checkbox starts checked.
/// Matches classic Win7 expectations: choosing another app for a normal document/image
/// defaults to persisting the choice unless `--once` was passed or the file runs by itself
/// (`.exe`, `.bat`, `.lnk`, etc.).
#[must_use]
pub fn initial_always_checked(request: &OpenWithRequest, ext: &str) -> bool {
    if request.set_default {
        return true;
    }
    if request.once || ext.trim().is_empty() {
        return false;
    }
    !super::open_rules::runs_by_itself(ext)
}

/// Whether a Start Menu shortcut target is a user-facing app (excludes uninstallers/installers).
/// Inherited from `The-Rustceeans/WinRust` (`plugins/rust-explorer/src/appchooser.rs::is_app_target`,
/// MIT License, Copyright (c) 2026 Lemxy).
#[must_use]
pub fn is_start_app_target(name: &str, target: &str) -> bool {
    let target_low = target.to_ascii_lowercase();
    let Some(stem) = target_low
        .rsplit(['\\', '/'])
        .next()
        .and_then(|f| f.strip_suffix(".exe"))
    else {
        return false;
    };
    let name_low = name.to_ascii_lowercase();
    !(stem.starts_with("unins")
        || stem.contains("uninstall")
        || matches!(stem, "setup" | "install" | "installer" | "msiexec")
        || name_low.contains("uninstall")
        || name.contains("卸载"))
}

/// The window's place: `want` (outer size, px) grown to at least `min`, centered on `work`
/// (`left, top, right, bottom`). Kept inside `work` when it fits; a window larger than the work
/// area starts at its top left corner so the title bar stays reachable. Returns `x, y, w, h`.
pub fn centered_rect(
    work: (i32, i32, i32, i32),
    want: (i32, i32),
    min: (i32, i32),
) -> (i32, i32, i32, i32) {
    let (left, top, right, bottom) = work;
    let work_w = (right - left).max(0);
    let work_h = (bottom - top).max(0);
    let w = want.0.max(min.0).min(work_w.max(min.0));
    let h = want.1.max(min.1).min(work_h.max(min.1));
    let x = (left + (work_w - w) / 2).max(left);
    let y = (top + (work_h - h) / 2).max(top);
    (x, y, w, h)
}

/// Splits a registry command line into the program and the rest (`"C:\a b\x.exe" %1`,
/// `C:\Windows\x.exe /p "%1"`, `C:\Program Files\x\y.exe %1` unquoted).
/// Delegates to [`super::open_rules::split_command`] to keep command parsing single-sourced.
fn split_command(command: &str) -> (String, String) {
    super::open_rules::split_command(command)
}

/// The per-user ProgID written for "always use": `S2C.OpenWith.<app>` from the program's file
/// name, letters and digits only.
fn progid_for(program: &str) -> String {
    let base = Path::new(program.trim_matches('"'))
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let clean: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let clean = clean.trim_matches('_');
    if clean.is_empty() {
        "S2C.OpenWith.App".to_owned()
    } else {
        format!("S2C.OpenWith.{clean}")
    }
}

/// `OpenWithList`'s `MRUList` with `letter` moved to the front.
fn mru_with_front(mru: &str, letter: char) -> String {
    std::iter::once(letter)
        .chain(mru.chars().filter(|c| *c != letter && c.is_ascii_lowercase()))
        .collect()
}

/// What kind of file this is, for the built-in programs offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileKind {
    Image,
    Media,
    Text,
    Other,
}

fn file_kind(ext: &str) -> FileKind {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "bmp" | "dib" | "gif" | "tif" | "tiff" | "ico"
        | "webp" | "heic" | "heif" | "wdp" | "jxr" => FileKind::Image,
        "mp3" | "wav" | "wma" | "mid" | "midi" | "aac" | "m4a" | "flac" | "ogg" | "mp4" | "m4v"
        | "wmv" | "avi" | "mkv" | "mov" | "mpg" | "mpeg" | "asf" | "3gp" | "ts" => FileKind::Media,
        "txt" | "log" | "ini" | "inf" | "cfg" | "conf" | "config" | "csv" | "xml" | "json"
        | "md" | "reg" | "bat" | "cmd" | "ps1" | "yaml" | "yml" | "htm" | "html" | "css" | "js"
        | "rtf" | "nfo" | "toml" | "rs" | "c" | "h" | "cpp" | "py" => FileKind::Text,
        _ => FileKind::Other,
    }
}

/// Handles the Open-With command line, before anything else of the shell starts.
pub fn try_handle_cli(args: &[String]) -> Option<std::process::ExitCode> {
    if let Some(code) = try_handle_shell_action_cli(args) {
        return Some(code);
    }
    let request = parse_open_with_args(args)?;
    Some(win::run(&request))
}

/// Headless shell actions for QA and other file managers (no window; exit 0 / 1).
pub const SEND_TO_DESKTOP_FLAG: &str = "--s2c-send-to-desktop";
/// `--s2c-pin-taskbar "<path>"`.
pub const PIN_TASKBAR_FLAG: &str = "--s2c-pin-taskbar";
/// `--s2c-unpin-taskbar "<path>"`.
pub const UNPIN_TASKBAR_FLAG: &str = "--s2c-unpin-taskbar";

/// Which headless action, and its path: the tokens after the flag (a path split at its spaces
/// comes back whole).
fn shell_action(args: &[String]) -> Option<(&'static str, PathBuf)> {
    let tokens = args.get(1..).unwrap_or_default();
    let first = tokens.first()?;
    let flag = [SEND_TO_DESKTOP_FLAG, PIN_TASKBAR_FLAG, UNPIN_TASKBAR_FLAG]
        .into_iter()
        .find(|f| first == f)?;
    let joined = tokens[1..].join(" ");
    let path = joined.trim().trim_matches('"').trim();
    Some((flag, PathBuf::from(path)))
}

/// `--s2c-send-to-desktop` / `--s2c-pin-taskbar` / `--s2c-unpin-taskbar` `"<path>"`.
fn try_handle_shell_action_cli(args: &[String]) -> Option<std::process::ExitCode> {
    let (flag, path) = shell_action(args)?;
    if path.as_os_str().is_empty() {
        log::warn!("{flag}: no path");
        return Some(std::process::ExitCode::FAILURE);
    }
    let result = match flag {
        SEND_TO_DESKTOP_FLAG => {
            // SAFETY: this thread's COM apartment, for the shell link objects.
            let _ = unsafe {
                windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                )
            };
            super::desktop_shortcut::send_to_desktop_shortcut(&[path]).map(drop)
        }
        PIN_TASKBAR_FLAG => super::taskbar_pins::pin_to_taskbar(&path),
        _ => super::taskbar_pins::unpin_from_taskbar(&path),
    };
    Some(match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            log::warn!("{flag}: {e}");
            std::process::ExitCode::FAILURE
        }
    })
}

mod win {
    use super::register::{Kept, Program, keep};
    use super::{
        CLOSED, FileKind, MIN_DIP, NO_FILE, NO_WINDOW, OpenWithRequest, PICKED, RefCell, WANT_DIP,
        c_void, centered_rect, file_kind, initial_always_checked, is_start_app_target,
        split_command,
    };
    use crate::s2c_shell::open_rules::programs::{Places, Registered};
    use crate::s2c_shell::open_rules::{self, registry};
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        BACKGROUND_MODE, BeginPaint, COLOR_BTNFACE, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
        COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateFontIndirectW, DRAW_TEXT_FORMAT,
        DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW, GetSysColor,
        GetSysColorBrush, HDC, HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromPoint, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor,
    };
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, IDataObject, IPersistFile, STGM_READ,
    };
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows::Win32::UI::Shell::{
        ASSOC_FILTER, ASSOC_FILTER_NONE, ASSOC_FILTER_RECOMMENDED, BHID_DataObject, IAssocHandler,
        IShellItem, IShellLinkW, SHAssocEnumHandlers, SHCreateItemFromParsingName,
        SHDefExtractIconW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, ShellLink,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DI_NORMAL, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW,
        DrawIconEx, GetClientRect, GetCursorPos, GetMessageW, HICON, HMENU, IDC_ARROW,
        IDI_APPLICATION, IsDialogMessageW, LoadCursorW, LoadIconW, MB_ICONWARNING, MB_OK,
        MB_SETFOREGROUND, MINMAXINFO, MSG, MessageBoxW, MoveWindow, NONCLIENTMETRICSW,
        PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER,
        SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, TranslateMessage,
        WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW,
    };
    use windows::core::{Interface, PCWSTR, PWSTR};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        fn SystemParametersInfoForDpi(
            action: u32,
            param: u32,
            pv: *mut c_void,
            winini: u32,
            dpi: u32,
        ) -> i32;
    }

    // Window styles and control messages, as plain numbers (user32 controls only).
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const WS_GROUP: u32 = 0x0002_0000;
    const WS_VSCROLL: u32 = 0x0020_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_THICKFRAME: u32 = 0x0004_0000;
    const WS_CLIPCHILDREN: u32 = 0x0200_0000;
    const WS_EX_DLGMODALFRAME: u32 = 0x0000_0001;
    const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
    const WS_EX_CONTROLPARENT: u32 = 0x0001_0000;
    const LBS_NOTIFY: u32 = 0x0001;
    const LBS_OWNERDRAWFIXED: u32 = 0x0010;
    const LBS_HASSTRINGS: u32 = 0x0040;
    const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
    const BS_PUSHBUTTON: u32 = 0;
    const BS_DEFPUSHBUTTON: u32 = 1;
    const BS_AUTOCHECKBOX: u32 = 3;
    const LB_ADDSTRING: u32 = 0x0180;
    const LB_SETCURSEL: u32 = 0x0186;
    const LB_GETCURSEL: u32 = 0x0188;
    const LB_RESETCONTENT: u32 = 0x0184;
    const LB_SETITEMDATA: u32 = 0x019A;
    const LB_SETITEMHEIGHT: u32 = 0x01A0;
    const LBN_SELCHANGE: u32 = 1;
    const LBN_DBLCLK: u32 = 2;
    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const WM_DESTROY: u32 = 0x0002;
    const WM_SIZE: u32 = 0x0005;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_GETMINMAXINFO: u32 = 0x0024;
    const WM_DRAWITEM: u32 = 0x002B;
    const WM_MEASUREITEM: u32 = 0x002C;
    const WM_SETFONT: u32 = 0x0030;
    const WM_COMMAND: u32 = 0x0111;
    const WM_DPICHANGED: u32 = 0x02E0;
    const DM_GETDEFID: u32 = 0x0400;
    const DC_HASDEFID: isize = 0x534B;
    const ODS_SELECTED: u32 = 0x0001;
    const SPI_GETNONCLIENTMETRICS: u32 = 0x0029;
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
    const IDOK: i32 = 1;
    const IDCANCEL: i32 = 2;
    const ID_LIST: i32 = 100;
    const ID_ALWAYS: i32 = 101;
    const ID_BROWSE: i32 = 102;
    const ID_ONCE: i32 = 103;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_NOPREFIX: u32 = 0x0800;
    const DT_END_ELLIPSIS: u32 = 0x8000;
    const DT_PATH_ELLIPSIS: u32 = 0x4000;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

    /// `DRAWITEMSTRUCT`.
    #[repr(C)]
    struct DrawItem {
        ctl_type: u32,
        ctl_id: u32,
        item_id: u32,
        item_action: u32,
        item_state: u32,
        hwnd_item: HWND,
        hdc: HDC,
        rc_item: RECT,
        item_data: usize,
    }

    /// `MEASUREITEMSTRUCT`.
    #[repr(C)]
    struct MeasureItem {
        ctl_type: u32,
        ctl_id: u32,
        item_id: u32,
        item_width: u32,
        item_height: u32,
        item_data: usize,
    }

    /// `OPENFILENAMEW`, for `GetOpenFileNameW` from comdlg32 (loaded on demand).
    #[repr(C)]
    struct OpenFileNameW {
        struct_size: u32,
        owner: HWND,
        instance: *mut c_void,
        filter: *const u16,
        custom_filter: *mut u16,
        max_cust_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        def_ext: *const u16,
        cust_data: isize,
        hook: *const c_void,
        template_name: *const u16,
        reserved_ptr: *mut c_void,
        reserved: u32,
        flags_ex: u32,
    }

    fn tr(key: &str) -> &'static str {
        super::super::l10n::tr(key)
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_pwstr(p: PWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string returned by the shell.
        let s = unsafe { p.to_string() }.ok();
        // SAFETY: allocated by the shell with the COM task allocator; freed once, here.
        unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const c_void)) };
        s.filter(|s| !s.is_empty())
    }

    fn expand(s: &str) -> String {
        super::super::ffi::expand_env_strings(s)
    }

    // ───────────────────────── Programs ─────────────────────────

    /// How a listed program opens the file.
    enum Launch {
        /// A handler the shell enumerated for the type: `IAssocHandler::Invoke`.
        Handler(IAssocHandler),
        /// A registry-style command line (`%1` for the file).
        Command(String),
    }

    struct App {
        name: String,
        /// The program's file (exe, or a dll for rundll32 commands); lowercased as the key that
        /// keeps the list free of duplicates.
        program: String,
        /// Command line used for "always use": `None` when it can't be written (packaged apps).
        command: Option<String>,
        /// Genuine registered Windows ProgId when discovered (e.g. `360Pic.jpg`), else `None`.
        progid: Option<String>,
        icon_source: Option<(String, i32)>,
        recommended: bool,
        launch: Launch,
        icon: Option<(HICON, bool)>,
    }

    impl App {
        fn as_program(&self) -> Program<'_> {
            Program {
                name: &self.name,
                file: &self.program,
                command: self.command.as_deref(),
                progid: self.progid.as_deref(),
                icon: self
                    .icon_source
                    .as_ref()
                    .map(|(file, index)| (file.as_str(), *index)),
            }
        }
    }

    enum Row {
        Header(&'static str),
        App(usize),
        Empty,
    }

    /// The registry command of `Applications\<exe file name>` (how OpenWith registers apps).
    fn application_command(program: &str) -> Option<String> {
        let name = Path::new(program).file_name()?.to_string_lossy();
        Places::windows().application_command(&name)
    }

    /// Command line for an exe picked as a plain program.
    fn exe_command(program: &str) -> String {
        format!("\"{program}\" \"%1\"")
    }

    fn photo_viewer_dll() -> Option<String> {
        let dll = expand(r"%ProgramFiles%\Windows Photo Viewer\PhotoViewer.dll");
        Path::new(&dll).is_file().then_some(dll)
    }

    fn photo_viewer_command(dll: &str) -> String {
        format!(
            "\"{}\" \"{dll}\", ImageView_Fullscreen %1",
            expand(r"%SystemRoot%\System32\rundll32.exe")
        )
    }

    /// The command for a handler's program, for "always use".
    fn handler_command(program: &str) -> Option<String> {
        let lower = program.to_ascii_lowercase();
        if lower.ends_with("photoviewer.dll") {
            return Some(photo_viewer_command(program));
        }
        if !Path::new(program).is_file() {
            return None;
        }
        if let Some(cmd) = application_command(program) {
            return Some(cmd);
        }
        (lower.ends_with(".exe") || lower.ends_with(".com")).then(|| exe_command(program))
    }

    fn enum_handlers(ext: &str, filter: ASSOC_FILTER, recommended: bool, out: &mut Vec<App>) {
        let ext_w = wide(ext);
        // SAFETY: plain COM call on this STA thread; ext_w outlives it.
        let Ok(list) = (unsafe { SHAssocEnumHandlers(PCWSTR(ext_w.as_ptr()), filter) }) else {
            return;
        };
        loop {
            let mut slot = [None];
            let mut got = 0u32;
            // SAFETY: one slot and a count, both ours.
            if unsafe { list.Next(&mut slot, Some(&raw mut got)) }.is_err() || got == 0 {
                break;
            }
            let Some(handler) = slot[0].take() else {
                break;
            };
            // SAFETY: plain COM calls on the handler; the strings are freed by from_pwstr.
            let program = from_pwstr(unsafe { handler.GetName() }.unwrap_or(PWSTR::null()));
            // SAFETY: as above.
            let name = from_pwstr(unsafe { handler.GetUIName() }.unwrap_or(PWSTR::null()));
            let Some(program) = program else {
                continue;
            };
            let key = program.to_ascii_lowercase();
            if out.iter().any(|a| a.program == key) {
                continue;
            }
            let mut icon_path = PWSTR::null();
            let mut icon_index = 0i32;
            // SAFETY: valid out pointers; the path is freed by from_pwstr.
            let icon_source = unsafe { handler.GetIconLocation(&raw mut icon_path, &raw mut icon_index) }
                .ok()
                .and_then(|()| from_pwstr(icon_path))
                .map(|p| (expand(&p), icon_index));
            let display = name.unwrap_or_else(|| {
                Path::new(&program)
                    .file_stem()
                    .map_or_else(|| program.clone(), |s| s.to_string_lossy().into_owned())
            });
            out.push(App {
                name: display,
                command: handler_command(&program),
                progid: None,
                program: key,
                icon_source,
                recommended,
                launch: Launch::Handler(handler),
                icon: None,
            });
        }
    }

    /// `OpenWithList` (the per-user MRU of programs), `OpenWithProgids`, and the `Capabilities`
    /// of registered programs, 32-bit ones included (keeps the ProgIds of programs like 360看图,
    /// IrfanView and VS Code).
    fn registry_programs(ext: &str, out: &mut Vec<App>) {
        let places = Places::windows();
        let file_exts =
            format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}");
        for (name, exe) in
            registry::values(HKEY_CURRENT_USER, &format!(r"{file_exts}\OpenWithList"))
        {
            if name.eq_ignore_ascii_case("MRUList") || exe.is_empty() {
                continue;
            }
            if let Some(command) = places.command_of(&exe) {
                push_command_app(out, &command, None, None, true);
            }
        }
        let mut add = |program: Registered, recommended: bool| {
            push_command_app(
                out,
                &program.command,
                program.name,
                Some(program.progid),
                recommended,
            );
        };
        for (root, sub) in [
            (HKEY_CURRENT_USER, format!(r"{file_exts}\OpenWithProgids")),
            (
                HKEY_CURRENT_USER,
                format!(r"Software\Classes\{ext}\OpenWithProgids"),
            ),
            (HKEY_CLASSES_ROOT, format!(r"{ext}\OpenWithProgids")),
        ] {
            for (progid, _) in registry::values(root, &sub) {
                if let Some(program) = places.progid(&progid) {
                    add(program, false);
                }
            }
        }
        for program in places.capable_of(ext) {
            add(program, true);
        }
    }

    /// Walks Start Menu `.lnk` shortcuts via `IShellLinkW` so desktop apps without shell handler
    /// registration are still pickable without manually browsing.
    /// Adapted from `The-Rustceeans/WinRust` (`plugins/rust-explorer/src/appchooser.rs::start_apps`,
    /// MIT / Apache-2.0 License, Copyright (c) 2026 Lemxy).
    fn start_menu_programs(out: &mut Vec<App>) {
        fn walk_lnk(dir: &Path, acc: &mut Vec<PathBuf>, depth: u32) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if depth < 4 {
                        walk_lnk(&p, acc, depth + 1);
                    }
                } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                    acc.push(p);
                }
            }
        }
        let mut links = Vec::new();
        for env_key in ["ProgramData", "APPDATA"] {
            if let Some(base) = std::env::var_os(env_key) {
                walk_lnk(
                    &PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"),
                    &mut links,
                    0,
                );
            }
        }
        // SAFETY: STA COM is initialized in `run()`; standard ShellLink activation.
        let Ok(link) = (unsafe { CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) }) else {
            return;
        };
        let Ok(file) = link.cast::<IPersistFile>() else {
            return;
        };
        for lnk in links.into_iter().take(256) {
            let lnk_w = wide(&lnk.to_string_lossy());
            // SAFETY: lnk_w outlives Load.
            if unsafe { file.Load(PCWSTR(lnk_w.as_ptr()), STGM_READ) }.is_err() {
                continue;
            }
            let mut target_buf = [0u16; 520];
            let mut fd = WIN32_FIND_DATAW::default();
            // SAFETY: target_buf and fd are valid out buffers.
            if unsafe { link.GetPath(&mut target_buf, &raw mut fd, 0) }.is_err() {
                continue;
            }
            let end = target_buf.iter().position(|&c| c == 0).unwrap_or(target_buf.len());
            let target = String::from_utf16_lossy(&target_buf[..end]);
            let name = lnk
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.is_empty() || !is_start_app_target(&name, &target) || !Path::new(&target).is_file() {
                continue;
            }
            let cmd = application_command(&target).unwrap_or_else(|| exe_command(&target));
            push_command_app(out, &cmd, Some(name), None, false);
        }
    }

    /// Adds the program of `command` unless it is listed already or missing on disk.
    /// If already listed without a `progid`, enriches the existing entry with `progid`.
    fn push_command_app(
        out: &mut Vec<App>,
        command: &str,
        name: Option<String>,
        progid: Option<String>,
        recommended: bool,
    ) {
        let command = expand(command);
        let (program, _) = split_command(&command);
        if program.is_empty() || !Path::new(&program).is_file() {
            return;
        }
        let key = program.to_ascii_lowercase();
        if key.ends_with("rundll32.exe") {
            return;
        }
        if let Some(existing) = out.iter_mut().find(|a| a.program == key) {
            if existing.progid.is_none() && progid.is_some() {
                existing.progid = progid;
            }
            if existing.command.is_none() {
                existing.command = Some(command);
            }
            existing.recommended |= recommended;
            return;
        }
        let name = name.unwrap_or_else(|| {
            Path::new(&program)
                .file_stem()
                .map_or_else(|| program.clone(), |s| s.to_string_lossy().into_owned())
        });
        out.push(App {
            name,
            icon_source: Some((program, 0)),
            program: key,
            command: Some(command.clone()),
            progid,
            recommended,
            launch: Launch::Command(command),
            icon: None,
        });
    }

    /// Windows' own programs that are on this machine and make sense for the type.
    fn builtin_programs(kind: FileKind, out: &mut Vec<App>) {
        let mut add = |name: &str, program: String, command: String, recommended: bool| {
            let key = program.to_ascii_lowercase();
            if !Path::new(&program).is_file() || out.iter().any(|a| a.program == key) {
                return;
            }
            out.push(App {
                name: name.to_owned(),
                icon_source: Some((program, 0)),
                program: key,
                command: Some(command.clone()),
                progid: None,
                recommended,
                launch: Launch::Command(command),
                icon: None,
            });
        };
        let image = kind == FileKind::Image;
        if image && let Some(dll) = photo_viewer_dll() {
            let cmd = photo_viewer_command(&dll);
            add(tr("r3m.ow.app.photo_viewer"), dll, cmd, true);
        }
        let paint = expand(r"%SystemRoot%\System32\mspaint.exe");
        add(tr("r3m.ow.app.paint"), paint.clone(), exe_command(&paint), image);
        let notepad = [
            expand(r"%SystemRoot%\System32\notepad.exe"),
            expand(r"%SystemRoot%\notepad.exe"),
        ]
        .into_iter()
        .find(|p| Path::new(p).is_file());
        if let Some(notepad) = notepad {
            let cmd = exe_command(&notepad);
            add(tr("r3m.ow.app.notepad"), notepad, cmd, kind == FileKind::Text);
        }
        if kind == FileKind::Media {
            for wmp in [
                expand(r"%ProgramFiles%\Windows Media Player\wmplayer.exe"),
                expand(r"%ProgramFiles(x86)%\Windows Media Player\wmplayer.exe"),
            ] {
                let cmd = format!("\"{wmp}\" /prefetch:1 \"%1\"");
                add(tr("r3m.ow.app.wmp"), wmp, cmd, true);
            }
        }
        let wordpad = expand(r"%ProgramFiles%\Windows NT\Accessories\wordpad.exe");
        add(tr("r3m.ow.app.wordpad"), wordpad.clone(), exe_command(&wordpad), false);
    }

    fn collect_apps(path: &Path) -> Vec<App> {
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let mut apps = Vec::new();
        if !ext.is_empty() {
            enum_handlers(&ext, ASSOC_FILTER_RECOMMENDED, true, &mut apps);
            enum_handlers(&ext, ASSOC_FILTER_NONE, false, &mut apps);
            registry_programs(&ext, &mut apps);
        }
        builtin_programs(file_kind(ext.trim_start_matches('.')), &mut apps);
        start_menu_programs(&mut apps);
        apps
    }

    fn build_rows(apps: &[App]) -> Vec<Row> {
        let mut rec: Vec<usize> = (0..apps.len()).filter(|&i| apps[i].recommended).collect();
        let mut other: Vec<usize> = (0..apps.len()).filter(|&i| !apps[i].recommended).collect();
        rec.sort_by_key(|&i| apps[i].name.to_lowercase());
        other.sort_by_key(|&i| apps[i].name.to_lowercase());
        let mut rows = Vec::new();
        if apps.is_empty() {
            rows.push(Row::Empty);
            return rows;
        }
        if !rec.is_empty() {
            rows.push(Row::Header(tr("r3m.ow.recommended")));
            rows.extend(rec.into_iter().map(Row::App));
        }
        if !other.is_empty() {
            rows.push(Row::Header(tr("r3m.ow.other")));
            rows.extend(other.into_iter().map(Row::App));
        }
        rows
    }

    // ───────────────────────── Launching ─────────────────────────

    fn invoke_handler(handler: &IAssocHandler, path: &Path) -> Result<(), String> {
        // Past `MAX_PATH`, by a form short enough: the shell can't take the path itself.
        let shown = arke_platform::windows::long_path::shell_form(path);
        let path_w = wide(&shown.to_string_lossy());
        // SAFETY: plain COM calls on this STA thread; path_w outlives them.
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(path_w.as_ptr()), None) }
            .map_err(|e| e.message())?;
        // SAFETY: as above.
        let data: IDataObject =
            unsafe { item.BindToHandler(None, &BHID_DataObject) }.map_err(|e| e.message())?;
        // SAFETY: as above.
        unsafe { handler.Invoke(&data) }.map_err(|e| e.message())
    }

    // ───────────────────────── Window ─────────────────────────

    struct State {
        hwnd: HWND,
        path: PathBuf,
        ext: String,
        /// Only the type's program is asked for: the file isn't opened.
        set_default: bool,
        apps: Vec<App>,
        rows: Vec<Row>,
        last_sel: Option<usize>,
        dpi: u32,
        font: HFONT,
        bold: HFONT,
        small: HFONT,
        file_icon: Option<HICON>,
        list: HWND,
        always: HWND,
        browse: HWND,
        once_btn: HWND,
        ok: HWND,
        cancel: HWND,
        picked: bool,
    }

    impl State {
        fn s(&self, dip: i32) -> i32 {
            scale(dip, self.dpi)
        }
    }

    impl Drop for State {
        fn drop(&mut self) {
            destroy_fonts(self.font, self.bold, self.small);
            if let Some(icon) = self.file_icon.take() {
                // SAFETY: our own icon, destroyed once.
                let _ = unsafe { DestroyIcon(icon) };
            }
            for app in &mut self.apps {
                drop_icon(app);
            }
        }
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
        /// The DPI the list's rows are measured with (WM_MEASUREITEM comes during creation).
        static ROW_DPI: std::cell::Cell<u32> = const { std::cell::Cell::new(96) };
    }

    fn scale(dip: i32, dpi: u32) -> i32 {
        (i64::from(dip) * i64::from(dpi) / 96) as i32
    }

    fn row_height(dpi: u32) -> i32 {
        scale(40, dpi)
    }

    fn drop_icon(app: &mut App) {
        if let Some((icon, owned)) = app.icon.take()
            && owned
        {
            // SAFETY: an icon this code extracted, destroyed once.
            let _ = unsafe { DestroyIcon(icon) };
        }
    }

    fn destroy_fonts(a: HFONT, b: HFONT, c: HFONT) {
        for f in [a, b, c] {
            if !f.is_invalid() {
                // SAFETY: fonts this code created, deleted once.
                let _ = unsafe { DeleteObject(HGDIOBJ(f.0)) };
            }
        }
    }

    fn make_fonts(dpi: u32) -> (HFONT, HFONT, HFONT) {
        let mut ncm = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: ncm is sized for the call.
        let ok = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS,
                ncm.cbSize,
                (&raw mut ncm).cast(),
                0,
                dpi,
            )
        } != 0;
        let mut lf = ncm.lfMessageFont;
        if !ok || lf.lfHeight == 0 {
            lf.lfHeight = -scale(12, dpi);
            let face = wide("Microsoft YaHei UI");
            for (d, s) in lf.lfFaceName.iter_mut().zip(face.iter()) {
                *d = *s;
            }
        }
        // SAFETY: lf is a valid LOGFONTW.
        let font = unsafe { CreateFontIndirectW(&raw const lf) };
        let mut bold_lf = lf;
        bold_lf.lfWeight = 700;
        // SAFETY: as above.
        let bold = unsafe { CreateFontIndirectW(&raw const bold_lf) };
        let mut small_lf = lf;
        small_lf.lfHeight = lf.lfHeight * 9 / 10;
        // SAFETY: as above.
        let small = unsafe { CreateFontIndirectW(&raw const small_lf) };
        (font, bold, small)
    }

    fn file_icon(path: &Path) -> Option<HICON> {
        let path_w = wide(&path.to_string_lossy());
        let mut info = SHFILEINFOW::default();
        // SAFETY: info is sized for the call; the icon is ours to destroy.
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(path_w.as_ptr()),
                windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&raw mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        } != 0;
        (ok && !info.hIcon.is_invalid()).then_some(info.hIcon)
    }

    /// The app's icon at `px`: its icon resource, else the file's own, else the generic one.
    fn load_icon(app: &App, px: i32) -> (HICON, bool) {
        if let Some((file, index)) = &app.icon_source
            && !file.starts_with('@')
        {
            let file_w = wide(file);
            let mut large = HICON::default();
            let size = (px as u32 & 0xFFFF) | (16 << 16);
            // SAFETY: file_w outlives the call; large is a valid out pointer.
            let hr = unsafe {
                SHDefExtractIconW(PCWSTR(file_w.as_ptr()), *index, 0, Some(&raw mut large), None, size)
            };
            if hr.is_ok() && !large.is_invalid() {
                return (large, true);
            }
        }
        if Path::new(&app.program).is_file()
            && let Some(icon) = file_icon(Path::new(&app.program))
        {
            return (icon, true);
        }
        // SAFETY: a shared system icon (never destroyed).
        let generic = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
        (generic, false)
    }

    fn create_child(
        parent: HWND,
        class: &str,
        text: &str,
        style: u32,
        ex: u32,
        id: i32,
        instance: HINSTANCE,
    ) -> HWND {
        let class_w = wide(class);
        let text_w = wide(text);
        // SAFETY: the strings outlive the call; parent is our window.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(ex),
                PCWSTR(class_w.as_ptr()),
                PCWSTR(text_w.as_ptr()),
                WINDOW_STYLE(WS_CHILD | WS_VISIBLE | style),
                0,
                0,
                10,
                10,
                Some(parent),
                Some(HMENU(id as isize as *mut c_void)),
                Some(instance),
                None,
            )
        }
        .unwrap_or_default()
    }

    fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        // SAFETY: a message to one of our own windows.
        unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0
    }

    fn apply_fonts(st: &State) {
        for h in [st.list, st.always, st.browse, st.once_btn, st.ok, st.cancel] {
            send(h, WM_SETFONT, st.font.0 as usize, 1);
        }
    }

    fn fill_list(st: &State) {
        send(st.list, LB_RESETCONTENT, 0, 0);
        for (i, row) in st.rows.iter().enumerate() {
            let text = match row {
                Row::Header(t) => (*t).to_owned(),
                Row::App(a) => st.apps[*a].name.clone(),
                Row::Empty => tr("r3m.ow.empty").to_owned(),
            };
            let text_w = wide(&text);
            let at = send(st.list, LB_ADDSTRING, 0, text_w.as_ptr() as isize);
            if at >= 0 {
                send(st.list, LB_SETITEMDATA, at as usize, i as isize);
            }
        }
    }

    fn first_app_row(rows: &[Row]) -> Option<usize> {
        rows.iter().position(|r| matches!(r, Row::App(_)))
    }

    fn layout(st: &State) {
        let mut rc = RECT::default();
        // SAFETY: our window; rc is a valid out pointer.
        let _ = unsafe { GetClientRect(st.hwnd, &raw mut rc) };
        let (w, h) = (rc.right, rc.bottom);
        let m = st.s(12);
        let btn_w = st.s(88);
        let btn_h = st.s(26);
        let check_h = st.s(22);
        let header = st.s(64);
        let ok_y = h - m - btn_h;
        let check_y = ok_y - st.s(12) - check_h;
        let list_h = (check_y - st.s(8) - header).max(st.s(60));
        let mv = |hwnd: HWND, x: i32, y: i32, cw: i32, ch: i32| {
            // SAFETY: our child window.
            let _ = unsafe { MoveWindow(hwnd, x, y, cw, ch, true) };
        };
        mv(st.list, m, header, w - 2 * m, list_h);
        mv(st.always, m, check_y, w - 3 * m - btn_w, check_h);
        mv(st.browse, w - m - btn_w, check_y - st.s(2), btn_w, btn_h);
        let once_w = st.s(96);
        mv(st.cancel, w - m - btn_w, ok_y, btn_w, btn_h);
        mv(st.ok, w - 2 * m - 2 * btn_w + st.s(4), ok_y, btn_w, btn_h);
        mv(st.once_btn, m, ok_y, once_w, btn_h);
        // SAFETY: our window; repaint the header.
        let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(Some(st.hwnd), None, true) };
    }

    fn color(index: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> COLORREF {
        // SAFETY: plain query.
        COLORREF(unsafe { GetSysColor(index) })
    }

    fn draw_text(hdc: HDC, text: &str, rc: &mut RECT, font: HFONT, rgb: COLORREF, flags: u32) {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        if units.is_empty() {
            return;
        }
        // SAFETY: hdc is a DC we were given for painting; font is ours.
        let old = unsafe { SelectObject(hdc, HGDIOBJ(font.0)) };
        // SAFETY: as above.
        unsafe { SetTextColor(hdc, rgb) };
        // SAFETY: as above.
        unsafe { SetBkMode(hdc, BACKGROUND_MODE(1)) };
        // SAFETY: as above; units and rc are ours.
        unsafe { DrawTextW(hdc, &mut units, rc, DRAW_TEXT_FORMAT(flags | DT_NOPREFIX)) };
        // SAFETY: restores the DC's font.
        unsafe { SelectObject(hdc, old) };
    }

    fn paint(st: &State) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: WM_PAINT of our window.
        let hdc = unsafe { BeginPaint(st.hwnd, &raw mut ps) };
        let m = st.s(12);
        let icon_px = st.s(32);
        if let Some(icon) = st.file_icon {
            // SAFETY: our icon, drawn on the paint DC.
            let _ = unsafe { DrawIconEx(hdc, m, m, icon, icon_px, icon_px, 0, None, DI_NORMAL) };
        }
        let mut rc_client = RECT::default();
        // SAFETY: our window.
        let _ = unsafe { GetClientRect(st.hwnd, &raw mut rc_client) };
        let x = m + icon_px + st.s(10);
        let name = st
            .path
            .file_name()
            .map_or_else(|| st.path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        let mut rc = RECT {
            left: x,
            top: m - st.s(2),
            right: rc_client.right - m,
            bottom: m + st.s(18),
        };
        draw_text(
            hdc,
            tr("r3m.ow.prompt"),
            &mut rc,
            st.font,
            color(COLOR_WINDOWTEXT),
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        let mut rc = RECT {
            left: x,
            top: m + st.s(18),
            right: rc_client.right - m,
            bottom: m + st.s(38),
        };
        draw_text(
            hdc,
            &name,
            &mut rc,
            st.bold,
            color(COLOR_WINDOWTEXT),
            DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS,
        );
        // SAFETY: pairs with BeginPaint.
        let _ = unsafe { EndPaint(st.hwnd, &raw const ps) };
    }

    fn draw_row(st: &mut State, di: &DrawItem) {
        let hdc = di.hdc;
        let rc = di.rc_item;
        let Some(row) = st.rows.get(di.item_data) else {
            return;
        };
        let selected = di.item_state & ODS_SELECTED != 0 && matches!(row, Row::App(_));
        let (bg, fg, sub) = if selected {
            (COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HIGHLIGHTTEXT)
        } else {
            (COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_GRAYTEXT)
        };
        // SAFETY: the row's DC and rectangle from WM_DRAWITEM; a system brush.
        unsafe { FillRect(hdc, &raw const rc, GetSysColorBrush(bg)) };
        let pad = st.s(8);
        match row {
            Row::Header(text) => {
                let mut r = RECT {
                    left: rc.left + pad,
                    top: rc.top,
                    right: rc.right - pad,
                    bottom: rc.bottom,
                };
                draw_text(hdc, text, &mut r, st.bold, color(COLOR_GRAYTEXT), DT_SINGLELINE | DT_VCENTER);
            }
            Row::Empty => {
                let mut r = RECT {
                    left: rc.left + pad,
                    ..rc
                };
                draw_text(
                    hdc,
                    tr("r3m.ow.empty"),
                    &mut r,
                    st.font,
                    color(COLOR_GRAYTEXT),
                    DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
            }
            Row::App(a) => {
                let a = *a;
                let px = st.s(32);
                if st.apps[a].icon.is_none() {
                    let loaded = load_icon(&st.apps[a], px);
                    st.apps[a].icon = Some(loaded);
                }
                let left = rc.left + pad + st.s(12);
                if let Some((icon, _)) = st.apps[a].icon {
                    let y = rc.top + (rc.bottom - rc.top - px) / 2;
                    // SAFETY: an icon we hold, drawn on the row's DC.
                    let _ = unsafe { DrawIconEx(hdc, left, y, icon, px, px, 0, None, DI_NORMAL) };
                }
                let tx = left + px + st.s(10);
                let mid = rc.top + (rc.bottom - rc.top) / 2;
                let mut r1 = RECT {
                    left: tx,
                    top: rc.top + st.s(2),
                    right: rc.right - pad,
                    bottom: mid + st.s(2),
                };
                let app = &st.apps[a];
                draw_text(hdc, &app.name, &mut r1, st.font, color(fg), DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                let detail = Path::new(&app.program)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut r2 = RECT {
                    left: tx,
                    top: mid,
                    right: rc.right - pad,
                    bottom: rc.bottom - st.s(2),
                };
                draw_text(hdc, &detail, &mut r2, st.small, color(sub), DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
            }
        }
    }

    fn selected_row(st: &State) -> Option<usize> {
        let sel = send(st.list, LB_GETCURSEL, 0, 0);
        usize::try_from(sel).ok()
    }

    /// Keeps the selection off group headers: moves on in the direction it came from.
    fn fix_selection(st: &mut State) {
        let Some(sel) = selected_row(st) else {
            return;
        };
        if matches!(st.rows.get(sel), Some(Row::App(_))) {
            st.last_sel = Some(sel);
            return;
        }
        let down = st.last_sel.is_none_or(|l| sel >= l);
        let target = if down {
            (sel..st.rows.len()).find(|&i| matches!(st.rows[i], Row::App(_)))
        } else {
            (0..=sel).rev().find(|&i| matches!(st.rows[i], Row::App(_)))
        }
        .or_else(|| first_app_row(&st.rows));
        if let Some(t) = target {
            select_row(st, t);
        }
    }

    /// Selects list row `row`. The list asks for the rows to be drawn while the state is still
    /// borrowed here, which draws nothing, so the list is repainted afterwards.
    fn select_row(st: &mut State, row: usize) {
        send(st.list, LB_SETCURSEL, row, 0);
        st.last_sel = Some(row);
        // SAFETY: our list window; a later, unborrowed repaint.
        let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(Some(st.list), None, true) };
    }

    /// Browse...: any program, added on top of the list and selected.
    fn browse(hwnd: HWND) {
        let Some(program) = pick_program(hwnd) else {
            return;
        };
        let lower = program.to_ascii_lowercase();
        STATE.with(|cell| {
            let Ok(mut guard) = cell.try_borrow_mut() else {
                return;
            };
            let Some(st) = guard.as_mut() else {
                return;
            };
            let index = if let Some(i) = st.apps.iter().position(|a| a.program == lower) {
                i
            } else {
                let command = application_command(&program).unwrap_or_else(|| exe_command(&program));
                let name = Path::new(&program)
                    .file_stem()
                    .map_or_else(|| program.clone(), |s| s.to_string_lossy().into_owned());
                st.apps.push(App {
                    name,
                    icon_source: Some((program.clone(), 0)),
                    program: lower,
                    command: Some(command.clone()),
                    progid: None,
                    recommended: true,
                    launch: Launch::Command(command),
                    icon: None,
                });
                st.apps.len() - 1
            };
            st.apps[index].recommended = true;
            st.rows = build_rows(&st.apps);
            fill_list(st);
            if let Some(row) = st.rows.iter().position(|r| matches!(r, Row::App(a) if *a == index)) {
                select_row(st, row);
            }
        });
    }

    /// `GetOpenFileNameW`, with comdlg32 loaded from System32 only for this call.
    fn pick_program(owner: HWND) -> Option<String> {
        type GetOpenFileNameWFn = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;
        let dll = wide("comdlg32.dll");
        // SAFETY: loads a System32 DLL by name only (no search path).
        let module = unsafe {
            super::super::ffi::LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
        };
        if module.is_null() {
            return None;
        }
        // SAFETY: module is loaded; the name is NUL-terminated.
        let proc = unsafe { super::super::ffi::GetProcAddress(module, c"GetOpenFileNameW".as_ptr()) };
        let result = if proc.is_null() {
            None
        } else {
            // SAFETY: GetOpenFileNameW has exactly this signature.
            let get: GetOpenFileNameWFn = unsafe { std::mem::transmute(proc) };
            let filter: Vec<u16> = format!(
                "{} (*.exe;*.com;*.bat;*.cmd)\0*.exe;*.com;*.bat;*.cmd\0{} (*.*)\0*.*\0\0",
                tr("r3m.ow.filter_programs"),
                tr("r3m.ow.filter_all")
            )
            .encode_utf16()
            .collect();
            let title = wide(tr("r3m.ow.browse_title"));
            let initial = wide(&expand("%ProgramFiles%"));
            let mut file = vec![0u16; 1024];
            let mut ofn = OpenFileNameW {
                struct_size: size_of::<OpenFileNameW>() as u32,
                owner,
                instance: std::ptr::null_mut(),
                filter: filter.as_ptr(),
                custom_filter: std::ptr::null_mut(),
                max_cust_filter: 0,
                filter_index: 1,
                file: file.as_mut_ptr(),
                max_file: file.len() as u32,
                file_title: std::ptr::null_mut(),
                max_file_title: 0,
                initial_dir: initial.as_ptr(),
                title: title.as_ptr(),
                // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY |
                // OFN_NOCHANGEDIR | OFN_DONTADDTORECENT
                flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800 | 0x0000_0004 | 0x0000_0008 | 0x0200_0000,
                file_offset: 0,
                file_extension: 0,
                def_ext: std::ptr::null(),
                cust_data: 0,
                hook: std::ptr::null(),
                template_name: std::ptr::null(),
                reserved_ptr: std::ptr::null_mut(),
                reserved: 0,
                flags_ex: 0,
            };
            // SAFETY: ofn and every buffer it points to outlive the modal call.
            let ok = unsafe { get(&raw mut ofn) } != 0;
            ok.then(|| {
                let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
                String::from_utf16_lossy(&file[..len])
            })
            .filter(|p| !p.is_empty())
        };
        // SAFETY: the module loaded above, released once.
        unsafe { super::super::ffi::FreeLibrary(module) };
        result
    }

    /// OK / Just once: open the file with the selected program and, when OK or a double-click runs
    /// with "always" ticked, make it the type's default. For Properties › "Change..." only that.
    /// Modal message boxes run with no borrow of the state held.
    fn accept(hwnd: HWND, force_once: bool) {
        enum Plan {
            Handler(IAssocHandler),
            Command(String),
        }
        struct Picked {
            plan: Plan,
            index: usize,
            always: bool,
            set_default: bool,
            path: PathBuf,
            ext: String,
        }
        let picked = STATE.with(|cell| {
            let guard = cell.try_borrow().ok()?;
            let st = guard.as_ref()?;
            let row = selected_row(st)?;
            let Row::App(a) = st.rows.get(row)? else {
                return None;
            };
            Some(Picked {
                plan: match &st.apps[*a].launch {
                    Launch::Handler(h) => Plan::Handler(h.clone()),
                    Launch::Command(c) => Plan::Command(c.clone()),
                },
                index: *a,
                always: !force_once && send(st.always, BM_GETCHECK, 0, 0) == 1,
                set_default: st.set_default,
                path: st.path.clone(),
                ext: st.ext.clone(),
            })
        });
        let Some(picked) = picked else {
            return;
        };
        if !picked.set_default {
            let launched = match &picked.plan {
                Plan::Handler(h) => invoke_handler(h, &picked.path).or_else(|e| {
                    // A handler that can't take the item: its command line, when it has one.
                    let command = STATE.with(|cell| {
                        let guard = cell.try_borrow().ok()?;
                        guard.as_ref()?.apps[picked.index].command.clone()
                    });
                    command.map_or(Err(e), |c| open_rules::launch_command(&c, &picked.path))
                }),
                Plan::Command(c) => open_rules::launch_command(c, &picked.path),
            };
            if let Err(e) = launched {
                message(Some(hwnd), &format!("{}{e}", tr("r3m.ow.launch_failed")));
                return;
            }
        }
        if picked.always {
            let kept = STATE.with(|cell| {
                let guard = cell.try_borrow().ok()?;
                let app = &guard.as_ref()?.apps[picked.index];
                Some((app.name.clone(), keep(&picked.ext, &app.as_program())))
            });
            let told = kept.and_then(|(name, kept)| match kept {
                Ok(Kept::Everywhere) => None,
                Ok(Kept::InArke) => Some(tr("r3m.ow.assoc_partly").replace("{app}", &name)),
                Ok(Kept::Nowhere) => Some(tr("r3m.ow.assoc_unsupported").replace("{app}", &name)),
                Err(e) if picked.set_default => Some(format!("{}{e}", tr("r3m.ow.default_failed"))),
                Err(e) => Some(format!("{}{e}", tr("r3m.ow.assoc_failed"))),
            });
            if let Some(told) = told {
                log::warn!("open with: {told}");
                message(Some(hwnd), &told);
            }
        }
        STATE.with(|cell| {
            if let Ok(mut g) = cell.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                st.picked = true;
            }
        });
        // SAFETY: our window.
        let _ = unsafe { DestroyWindow(hwnd) };
    }

    /// Tells the user in a box over `owner`, or in front of everything where there is none.
    pub(super) fn message(owner: Option<HWND>, text: &str) {
        let text_w = wide(text);
        let title_w = wide(tr("r3m.ow.title"));
        // SAFETY: modal box owned by our window; the strings outlive it.
        unsafe {
            MessageBoxW(
                owner,
                PCWSTR(text_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
            )
        };
    }

    fn on_dpi_changed(st: &mut State, dpi: u32, suggested: &RECT) {
        st.dpi = dpi;
        ROW_DPI.with(|d| d.set(dpi));
        let (font, bold, small) = make_fonts(dpi);
        destroy_fonts(st.font, st.bold, st.small);
        st.font = font;
        st.bold = bold;
        st.small = small;
        for app in &mut st.apps {
            drop_icon(app);
        }
        apply_fonts(st);
        send(st.list, LB_SETITEMHEIGHT, 0, row_height(dpi) as isize);
        // SAFETY: our window, moved to the rectangle Windows suggests.
        let _ = unsafe {
            SetWindowPos(
                st.hwnd,
                None,
                suggested.left,
                suggested.top,
                (suggested.right - suggested.left).max(st.s(MIN_DIP.0)),
                (suggested.bottom - suggested.top).max(st.s(MIN_DIP.1)),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        layout(st);
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_MEASUREITEM => {
                let mi = lp.0 as *mut MeasureItem;
                // SAFETY: WM_MEASUREITEM's lParam is a MEASUREITEMSTRUCT for this call.
                if let Some(mi) = unsafe { mi.as_mut() } {
                    mi.item_height = row_height(ROW_DPI.with(std::cell::Cell::get)) as u32;
                }
                return LRESULT(1);
            }
            WM_DRAWITEM => {
                let di = lp.0 as *const DrawItem;
                // SAFETY: WM_DRAWITEM's lParam is a DRAWITEMSTRUCT for this call.
                if let Some(di) = unsafe { di.as_ref() }
                    && di.item_id != u32::MAX
                {
                    STATE.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut()
                            && let Some(st) = g.as_mut()
                        {
                            draw_row(st, di);
                        }
                    });
                }
                return LRESULT(1);
            }
            WM_PAINT => {
                let painted = STATE.with(|cell| {
                    cell.try_borrow().ok().and_then(|g| g.as_ref().map(paint)).is_some()
                });
                if painted {
                    return LRESULT(0);
                }
            }
            WM_SIZE => {
                STATE.with(|cell| {
                    if let Ok(g) = cell.try_borrow()
                        && let Some(st) = g.as_ref()
                    {
                        layout(st);
                    }
                });
                return LRESULT(0);
            }
            WM_GETMINMAXINFO => {
                let mmi = lp.0 as *mut MINMAXINFO;
                // SAFETY: GetDpiForWindow on our own window (0 before it exists).
                let dpi = unsafe { GetDpiForWindow(hwnd.0) }.max(96);
                // SAFETY: WM_GETMINMAXINFO's lParam is a MINMAXINFO for this call.
                if let Some(mmi) = unsafe { mmi.as_mut() } {
                    mmi.ptMinTrackSize = POINT {
                        x: scale(MIN_DIP.0, dpi).max(440),
                        y: scale(MIN_DIP.1, dpi).max(480),
                    };
                }
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let dpi = (wp.0 & 0xFFFF) as u32;
                // SAFETY: WM_DPICHANGED's lParam is the suggested RECT.
                let suggested = unsafe { *(lp.0 as *const RECT) };
                STATE.with(|cell| {
                    if let Ok(mut g) = cell.try_borrow_mut()
                        && let Some(st) = g.as_mut()
                    {
                        on_dpi_changed(st, dpi, &suggested);
                    }
                });
                return LRESULT(0);
            }
            DM_GETDEFID => return LRESULT((DC_HASDEFID << 16) | IDOK as isize),
            WM_COMMAND => {
                let id = (wp.0 & 0xFFFF) as i32;
                let code = ((wp.0 >> 16) & 0xFFFF) as u32;
                match (id, code) {
                    (IDOK, _) => accept(hwnd, false),
                    (ID_ONCE, _) => accept(hwnd, true),
                    (IDCANCEL, _) => {
                        // SAFETY: our window.
                        let _ = unsafe { DestroyWindow(hwnd) };
                    }
                    (ID_BROWSE, _) => browse(hwnd),
                    (ID_LIST, LBN_SELCHANGE) => STATE.with(|cell| {
                        if let Ok(mut g) = cell.try_borrow_mut()
                            && let Some(st) = g.as_mut()
                        {
                            fix_selection(st);
                        }
                    }),
                    (ID_LIST, LBN_DBLCLK) => accept(hwnd, false),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                // SAFETY: our window.
                let _ = unsafe { DestroyWindow(hwnd) };
                return LRESULT(0);
            }
            WM_DESTROY => {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: default handling for our window.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    /// The work area of the monitor under the cursor.
    fn cursor_work_area() -> RECT {
        let mut pt = POINT::default();
        // SAFETY: pt is a valid out pointer.
        let _ = unsafe { GetCursorPos(&raw mut pt) };
        // SAFETY: plain query.
        let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: info is sized for the call.
        if unsafe { GetMonitorInfoW(monitor, &raw mut info) }.as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1024,
                bottom: 768,
            }
        }
    }

    pub(super) fn run(request: &OpenWithRequest) -> ExitCode {
        if request.path.as_os_str().is_empty() {
            log::warn!("open with: no file on the command line");
            return ExitCode::from(NO_FILE);
        }
        // SAFETY: once, before any window (fails harmlessly when the manifest set it already).
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: this thread's COM apartment, for the shell's handler objects.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let path = request.path.clone();
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        // A rule for what runs by itself would keep it from running, and without an extension
        // there is no type to keep one for.
        let file_type = open_rules::ext_of(&path);
        let keeps = file_type
            .as_deref()
            .is_some_and(|ext| !open_rules::runs_by_itself(ext));
        let set_default = request.set_default && file_type.is_some();
        if set_default && !keeps {
            message(None, tr("r3m.ow.runs_itself"));
            return ExitCode::from(CLOSED);
        }
        let apps = collect_apps(&path);
        let rows = build_rows(&apps);

        // SAFETY: this module's handle.
        let instance: HINSTANCE = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(PCWSTR::null())
        }
        .map(|m| HINSTANCE(m.0))
        .unwrap_or_default();
        let class = wide("S2C_OpenWithDialog");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            // SAFETY: a shared system cursor.
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            // SAFETY: a system brush.
            hbrBackground: unsafe { GetSysColorBrush(COLOR_BTNFACE) },
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // SAFETY: wc and the class name outlive the call.
        unsafe { RegisterClassExW(&raw const wc) };

        let work = cursor_work_area();
        let title = wide(tr("r3m.ow.title"));
        // Hidden first, on the target monitor, so its DPI is the one measured.
        // SAFETY: the strings outlive the call.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT),
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WINDOW_STYLE(WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN),
                work.left + 16,
                work.top + 16,
                200,
                200,
                None,
                None,
                Some(instance),
                None,
            )
        };
        let Ok(hwnd) = hwnd else {
            log::error!("open with: window not created");
            return ExitCode::from(NO_WINDOW);
        };
        // SAFETY: our window.
        let dpi = unsafe { GetDpiForWindow(hwnd.0) }.max(96);
        ROW_DPI.with(|d| d.set(dpi));
        let (font, bold, small) = make_fonts(dpi);
        let list = create_child(
            hwnd,
            "LISTBOX",
            "",
            WS_TABSTOP | WS_GROUP | WS_VSCROLL | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS
                | LBS_NOINTEGRALHEIGHT,
            WS_EX_CLIENTEDGE,
            ID_LIST,
            instance,
        );
        let always = create_child(
            hwnd,
            "BUTTON",
            tr("r3m.ow.always"),
            WS_TABSTOP | WS_GROUP | BS_AUTOCHECKBOX,
            0,
            ID_ALWAYS,
            instance,
        );
        let browse = create_child(
            hwnd,
            "BUTTON",
            tr("r3m.ow.browse"),
            WS_TABSTOP | BS_PUSHBUTTON,
            0,
            ID_BROWSE,
            instance,
        );
        let once_btn = create_child(
            hwnd,
            "BUTTON",
            tr("r3m.ow.once"),
            WS_TABSTOP | BS_PUSHBUTTON,
            0,
            ID_ONCE,
            instance,
        );
        let ok = create_child(
            hwnd,
            "BUTTON",
            tr("r3m.ow.ok"),
            WS_TABSTOP | WS_GROUP | BS_DEFPUSHBUTTON,
            0,
            IDOK,
            instance,
        );
        let cancel = create_child(
            hwnd,
            "BUTTON",
            tr("r3m.ow.cancel"),
            WS_TABSTOP | BS_PUSHBUTTON,
            0,
            IDCANCEL,
            instance,
        );
        let check_default = keeps && initial_always_checked(request, &ext);
        // SAFETY: our own children. "Always" isn't offered where it can't be kept, and is the
        // whole question where only the type's program is asked for.
        unsafe {
            if !keeps {
                let _ = ShowWindow(always, SW_HIDE);
            }
            if set_default {
                let _ = EnableWindow(always, false);
                let _ = ShowWindow(once_btn, SW_HIDE);
            }
        }
        let state = State {
            hwnd,
            file_icon: file_icon(&path),
            path,
            ext,
            set_default,
            apps,
            rows,
            last_sel: None,
            dpi,
            font,
            bold,
            small,
            list,
            always,
            browse,
            once_btn,
            ok,
            cancel,
            picked: false,
        };
        apply_fonts(&state);
        send(list, LB_SETITEMHEIGHT, 0, row_height(dpi) as isize);
        fill_list(&state);
        if check_default {
            send(always, BM_SETCHECK, 1, 0);
        }
        if let Some(first) = first_app_row(&state.rows) {
            send(list, LB_SETCURSEL, first, 0);
        }
        let (x, y, w, h) = centered_rect(
            (work.left, work.top, work.right, work.bottom),
            (scale(WANT_DIP.0, dpi), scale(WANT_DIP.1, dpi)),
            (scale(MIN_DIP.0, dpi).max(440), scale(MIN_DIP.1, dpi).max(480)),
        );
        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        // SAFETY: our window, placed centered on the work area.
        let _ = unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER) };
        STATE.with(|cell| {
            if let Ok(mut g) = cell.try_borrow_mut()
                && let Some(st) = g.as_mut()
            {
                let first = first_app_row(&st.rows);
                st.last_sel = first;
                layout(st);
            }
        });
        // SAFETY: our window.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNORMAL) };
        // SAFETY: our window (allowed by the spawner's AllowSetForegroundWindow).
        let _ = unsafe { SetForegroundWindow(hwnd) };
        // SAFETY: focus to the list, our child.
        unsafe { super::super::ffi::SetFocus(list.0) };

        let mut msg = MSG::default();
        // SAFETY: the standard message loop of this thread.
        while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.as_bool() {
            // SAFETY: our dialog-like window handles Tab, Enter and Esc.
            if unsafe { IsDialogMessageW(hwnd, &raw const msg) }.as_bool() {
                continue;
            }
            // SAFETY: as above.
            let _ = unsafe { TranslateMessage(&raw const msg) };
            // SAFETY: as above.
            unsafe { DispatchMessageW(&raw const msg) };
        }
        let picked = STATE.with(|cell| cell.borrow_mut().take().is_some_and(|st| st.picked));
        ExitCode::from(if picked { PICKED } else { CLOSED })
    }
}

#[cfg(test)]
mod tests {
    use super::super::open_rules::fill_arguments;
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn flag_form_parses() {
        let r = parse_open_with_args(&args(&[
            r"C:\Windows\explorer.exe",
            "--s2c-open-with",
            r"C:\Pics\a b.jpg",
        ]))
        .unwrap();
        assert_eq!(r.path, PathBuf::from(r"C:\Pics\a b.jpg"));
        assert!(!r.set_default);
        let r = parse_open_with_args(&args(&[
            "explorer.exe",
            "--s2c-open-with",
            r"C:\x.png",
            "--set-default",
        ]))
        .unwrap();
        assert!(r.set_default);
        assert_eq!(r.path, PathBuf::from(r"C:\x.png"));
    }

    #[test]
    fn ifeo_debugger_forms_parse() {
        // Debugger = "explorer.exe --s2c-open-with": Windows appends the original command line.
        let r = parse_open_with_args(&args(&[
            r"C:\Windows\explorer.exe",
            "--s2c-open-with",
            r"C:\Windows\system32\OpenWith.exe",
            "-override",
            r"C:\Users\u\Pictures\cat.jpg",
        ]))
        .unwrap();
        assert_eq!(r.path, PathBuf::from(r"C:\Users\u\Pictures\cat.jpg"));
        // Debugger = "explorer.exe" alone: the first token is OpenWith.exe.
        let r = parse_open_with_args(&args(&[
            r"C:\Windows\explorer.exe",
            r"C:\WINDOWS\System32\OPENWITH.EXE",
            "/override",
            r"D:\doc.txt",
        ]))
        .unwrap();
        assert_eq!(r.path, PathBuf::from(r"D:\doc.txt"));
        // Quotes that survived (a debugger string quoting the whole path).
        let r = parse_open_with_args(&args(&[
            "explorer.exe",
            "\"C:\\Windows\\System32\\OpenWith.exe\"",
            "\"C:\\a b\\c.jpg\"",
        ]))
        .unwrap();
        assert_eq!(r.path, PathBuf::from(r"C:\a b\c.jpg"));
        // An unquoted path with spaces split into several tokens comes back whole.
        let r = parse_open_with_args(&args(&[
            "explorer.exe",
            "--s2c-open-with",
            r"C:\My",
            r"Pictures\x.jpg",
        ]))
        .unwrap();
        assert_eq!(r.path, PathBuf::from(r"C:\My Pictures\x.jpg"));
        // COM activation without a file: a request with no path.
        let r = parse_open_with_args(&args(&["explorer.exe", "OpenWith.exe", "-Embedding"])).unwrap();
        assert!(r.path.as_os_str().is_empty());
    }

    #[test]
    fn other_command_lines_are_not_open_with() {
        assert!(parse_open_with_args(&args(&["explorer.exe"])).is_none());
        assert!(parse_open_with_args(&args(&["explorer.exe", r"C:\Users"])).is_none());
        assert!(parse_open_with_args(&args(&["explorer.exe", "/select,", r"C:\a.txt"])).is_none());
        assert!(
            parse_open_with_args(&args(&["explorer.exe", r"C:\OpenWith.exe.d\x"])).is_none()
        );
    }

    #[test]
    fn dialog_is_centered_on_the_work_area() {
        // 1920x1040 work area (taskbar at the bottom), 100%.
        let (x, y, w, h) = centered_rect((0, 0, 1920, 1040), (480, 540), (440, 480));
        assert_eq!((w, h), (480, 540));
        assert_eq!((x, y), (720, 250));
        // Second monitor to the left, with negative coordinates.
        let (x, y, w, h) = centered_rect((-1280, 0, 0, 984), (480, 540), (440, 480));
        assert_eq!((x + w / 2, y + h / 2), (-640, 492));
        assert!(x >= -1280 && x + w <= 0);
    }

    #[test]
    fn dialog_never_shrinks_below_its_minimum() {
        // A tiny "want" (the 0x0 stub of Bug 8) still gets the minimum.
        let (_, _, w, h) = centered_rect((0, 0, 1920, 1040), (0, 0), (440, 480));
        assert_eq!((w, h), (440, 480));
        // A work area smaller than the minimum: the minimum wins, pinned to the top left.
        let (x, y, w, h) = centered_rect((100, 50, 500, 450), (480, 540), (440, 480));
        assert_eq!((x, y, w, h), (100, 50, 440, 480));
        // A huge want is clamped to the work area.
        let (x, y, w, h) = centered_rect((0, 0, 800, 600), (5000, 5000), (440, 480));
        assert_eq!((x, y, w, h), (0, 0, 800, 600));
        // 150%: 720x810 px on a 2560x1400 work area.
        let (x, y, w, h) = centered_rect((0, 0, 2560, 1400), (720, 810), (660, 720));
        assert_eq!((x, y, w, h), (920, 295, 720, 810));
    }

    #[test]
    fn commands_split_and_fill() {
        assert_eq!(
            split_command(r#""C:\Program Files\App\app.exe" "%1""#),
            (r"C:\Program Files\App\app.exe".to_owned(), r#""%1""#.to_owned())
        );
        assert_eq!(
            split_command(r"C:\Program Files\App\app.exe %1"),
            (r"C:\Program Files\App\app.exe".to_owned(), "%1".to_owned())
        );
        assert_eq!(
            split_command(r"C:\Windows\System32\mspaint.exe"),
            (r"C:\Windows\System32\mspaint.exe".to_owned(), String::new())
        );
        assert_eq!(fill_arguments(r#""%1""#, r"C:\a b.jpg"), r#""C:\a b.jpg""#);
        assert_eq!(fill_arguments("%1", r"C:\a b.jpg"), r#""C:\a b.jpg""#);
        assert_eq!(fill_arguments("/p %L %*", r"C:\x.txt"), r#"/p "C:\x.txt""#);
        assert_eq!(fill_arguments("", r"C:\x.txt"), r#""C:\x.txt""#);
        assert_eq!(
            fill_arguments(r#""C:\PV\PhotoViewer.dll", ImageView_Fullscreen %1"#, r"C:\p.png"),
            r#""C:\PV\PhotoViewer.dll", ImageView_Fullscreen C:\p.png"#
        );
    }

    #[test]
    fn progids_and_mru_lists() {
        assert_eq!(progid_for(r"C:\Windows\System32\mspaint.exe"), "S2C.OpenWith.mspaint");
        assert_eq!(progid_for(r#""C:\a\Notepad++.exe""#), "S2C.OpenWith.Notepad");
        assert_eq!(progid_for(""), "S2C.OpenWith.App");
        assert_eq!(mru_with_front("cba", 'a'), "acb");
        assert_eq!(mru_with_front("", 'd'), "d");
        assert_eq!(mru_with_front("ab", 'c'), "cab");
    }

    #[test]
    fn headless_shell_actions_parse() {
        assert_eq!(
            shell_action(&args(&["explorer.exe", "--s2c-send-to-desktop", r"C:\a b\x.exe"])),
            Some((SEND_TO_DESKTOP_FLAG, PathBuf::from(r"C:\a b\x.exe")))
        );
        assert_eq!(
            shell_action(&args(&["explorer.exe", "--s2c-pin-taskbar", r"C:\My", r"Apps\y.lnk"])),
            Some((PIN_TASKBAR_FLAG, PathBuf::from(r"C:\My Apps\y.lnk")))
        );
        assert_eq!(
            shell_action(&args(&["explorer.exe", "--s2c-unpin-taskbar", "\"C:\\z.exe\""])),
            Some((UNPIN_TASKBAR_FLAG, PathBuf::from(r"C:\z.exe")))
        );
        assert_eq!(
            shell_action(&args(&["explorer.exe", "--s2c-pin-taskbar"])),
            Some((PIN_TASKBAR_FLAG, PathBuf::new()))
        );
        assert!(shell_action(&args(&["explorer.exe", r"C:\x", "--s2c-pin-taskbar"])).is_none());
        assert!(shell_action(&args(&["explorer.exe"])).is_none());
    }

    #[test]
    fn file_kinds() {
        assert_eq!(file_kind("JPG"), FileKind::Image);
        assert_eq!(file_kind("mp4"), FileKind::Media);
        assert_eq!(file_kind("txt"), FileKind::Text);
        assert_eq!(file_kind("xyz"), FileKind::Other);
    }

    #[test]
    fn always_checkbox_defaults_checked_for_documents_unless_once_or_executable() {
        let normal = parse_open_with_args(&args(&[
            "explorer.exe",
            "--s2c-open-with",
            r"C:\Pics\photo.jpg",
        ]))
        .unwrap();
        assert!(!normal.once);
        assert!(initial_always_checked(&normal, ".jpg"));
        assert!(!initial_always_checked(&normal, ".exe"));
        assert!(!initial_always_checked(&normal, ""));

        let once_req = parse_open_with_args(&args(&[
            "explorer.exe",
            "--s2c-open-with",
            r"C:\Pics\photo.jpg",
            "--once",
        ]))
        .unwrap();
        assert!(once_req.once);
        assert!(!initial_always_checked(&once_req, ".jpg"));
    }

    #[test]
    fn uninstallers_and_help_are_not_offered() {
        assert!(is_start_app_target("360看图", r"C:\Program Files\360\360Pic.exe"));
        assert!(!is_start_app_target("Uninstall 360", r"C:\Program Files\360\uninst.exe"));
        assert!(!is_start_app_target("卸载 360看图", r"C:\Program Files\360\360Pic.exe"));
        assert!(!is_start_app_target("Help", r"C:\Program Files\360\help.chm"));
    }
}
