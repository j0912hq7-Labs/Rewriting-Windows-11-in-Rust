//! Only a confirmed Ctrl+Shift+Enter in our Run window may request the
//! system's runas verb. A refusal, invalid name, or launch failure consumes
//! that submission without executing it a second time at another level.
use super::{ffi, foreground};
use std::cell::Cell;
use std::path::Path;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
use windows::core::PCWSTR;

thread_local! {
    static REQUESTING: Cell<bool> = const { Cell::new(false) };
}

const fn explicit(enter: bool, ctrl: bool, shift: bool, other: bool) -> bool {
    enter && ctrl && shift && !other
}

fn requested() -> bool {
    // SAFETY: read this GUI thread's message-queue state only at IDOK.
    let down = |vk: u16| unsafe { GetKeyState(i32::from(vk)) < 0 };
    explicit(
        down(VK_RETURN.0),
        down(VK_CONTROL.0),
        down(VK_SHIFT.0),
        down(VK_MENU.0) || down(VK_LWIN.0) || down(VK_RWIN.0),
    )
}

// Restrict splitting to the executable boundary. ShellExecuteExW accepts
// arguments separately. Never translate the request to cmd /c or start.
fn split(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    if text.is_empty() || text.contains(['\0', '\r', '\n']) {
        return None;
    }
    let (program, args) = if let Some(rest) = text.strip_prefix('"') {
        let (file, tail) = rest.split_once('"')?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return None;
        }
        (file, tail.trim_start())
    } else {
        let (file, tail) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        // Do not reinterpret C:\Program Files\... as an executable named
        // C:\Program. Use quotes for a program whose name contains spaces.
        if !tail.is_empty() && file.contains(['\\', '/']) && Path::new(file).extension().is_none() {
            return None;
        }
        (file, tail.trim_start())
    };
    if program.is_empty()
        || program.trim() != program
        || program.contains(['"', '*', '?', '|', '<', '>'])
    {
        return None;
    }
    Some((program, args))
}

fn program_file(program: &str) -> Option<String> {
    let expanded = ffi::expand_env_strings(program);
    if expanded.is_empty() || expanded.contains(['"', '\0', '\r', '\n']) {
        return None;
    }
    if expanded.contains(['\\', '/', ':']) {
        let path = Path::new(&expanded);
        if !path.is_absolute() || path.extension().is_none() {
            return None;
        }
    } else if let Ok(system) = super::super::session::system_directory() {
        let path = Path::new(&system).join(&expanded);
        let candidate = if path.extension().is_some() {
            path
        } else {
            path.with_extension("exe")
        };
        if candidate.is_file() {
            return candidate.to_str().map(str::to_owned);
        }
    }
    Some(expanded)
}

fn execute(dialog: ffi::HWND, raw: &str) -> Result<(), u32> {
    const BAD_NAME: u32 = 123;
    const NO_ASYNC: u32 = 0x0100;
    const NO_UI: u32 = 0x0400;
    let (program, arguments) = split(raw).ok_or(BAD_NAME)?;
    let program = program_file(program).ok_or(BAD_NAME)?;
    let arguments = ffi::expand_env_strings(arguments);
    let verb = ffi::wide("runas");
    let file = ffi::wide(&program);
    let params = ffi::wide(&arguments);
    // SAFETY: unused pointer and integral fields are all nullable, no
    // handles are requested. Buffers and the owning STA live through the call.
    let mut info = ffi::SHELLEXECUTEINFOW {
        cb_size: size_of::<ffi::SHELLEXECUTEINFOW>() as u32,
        f_mask: NO_ASYNC | NO_UI,
        hwnd: dialog,
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: if arguments.is_empty() {
            std::ptr::null()
        } else {
            params.as_ptr()
        },
        n_show: ffi::SW_SHOWNORMAL,
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: the structure and all referenced strings are valid. Only
    // ShellExecuteExW owns the decision to prompt for administrator access.
    if unsafe { ffi::ShellExecuteExW(&mut info) } == 0 {
        // SAFETY: read on the same thread before another system call.
        return Err(unsafe { ffi::GetLastError() });
    }
    Ok(())
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        REQUESTING.set(false);
    }
}

// None delegates an ordinary launch. Some(true) closes the dialog on
// success. Some(false) leaves the user's text available after refusal.
pub(super) fn submit(dialog: ffi::HWND) -> Option<bool> {
    if REQUESTING.get() {
        return Some(false);
    }
    if !requested() {
        return None;
    }
    if foreground::current() != dialog {
        return Some(false);
    }
    REQUESTING.set(true);
    let _guard = Guard;
    super::super::environment::before_launch();
    let result = match super::confirmed_text(dialog) {
        Some((_, command)) => execute(dialog, &command),
        None => Err(123),
    };
    match result {
        Ok(()) => {
            log::info!("s2c-run: interactive runas accepted");
            Some(true)
        }
        Err(1223) => {
            log::info!("s2c-run: interactive runas canceled");
            Some(false)
        }
        Err(code) => {
            log::warn!("s2c-run: interactive runas failed code={code}");
            let title = ffi::wide(super::super::l10n::tr("run.title"));
            let error = ffi::wide(&std::io::Error::from_raw_os_error(code as i32).to_string());
            // SAFETY: show only the local system description in the same
            // dialog. No submitted text or environment value is logged.
            unsafe {
                let _ = MessageBoxW(
                    Some(HWND(dialog)),
                    PCWSTR(error.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    MB_OK | MB_ICONWARNING,
                );
            }
            Some(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_control_shift_enter_requests_admin() {
        for bits in 0..16 {
            assert_eq!(
                explicit(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0),
                bits == 7
            );
        }
    }

    #[test]
    fn runas_does_not_split_arguments_again() {
        assert_eq!(split("  cmd  /k ver  "), Some(("cmd", "/k ver")));
        assert_eq!(
            split(r#""C:\Program Files\Acme\tool.exe" --open "a b.txt""#),
            Some((r"C:\Program Files\Acme\tool.exe", r#"--open "a b.txt""#))
        );
        assert_eq!(split(r"%ComSpec% /k set"), Some(("%ComSpec%", "/k set")));
        assert_eq!(split("powershell"), Some(("powershell", "")));
        assert_eq!(
            split("cmd /k echo abc & verify"),
            Some(("cmd", "/k echo abc & verify"))
        );
    }

    #[test]
    fn runas_rejects_ambiguous_program_boundaries() {
        for invalid in [
            "",
            "  ",
            "\"\"",
            "\"incomplete",
            "\"program\"tail",
            "bad\"name",
            "cmd\nmore",
            "n\0ame.exe",
            r"C:\Program Files\Acme.exe",
        ] {
            assert_eq!(split(invalid), None, "{invalid:?}");
        }
        assert!(program_file("ms-settings:display").is_none());
        assert!(program_file(r"C:relative.exe").is_none());
    }
}
