//! User session operations for Start, Win+X and the taskbar.
//!
//! A launch only acknowledges dispatch. A successful shutdown.exe exit only
//! acknowledges that Windows accepted the request. Boot and sign-in are
//! separate, externally observable events. No command text comes from a menu,
//! environment variable, protocol or higher-integrity helper.
use std::io;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HANDLE, LUID, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Security::{
    AdjustTokenPrivileges, ImpersonateSelf, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW,
    RevertToSelf, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, SecurityImpersonation,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetExitCodeProcess, GetProcessId, OpenThreadToken, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::{Owned, PCWSTR};

use super::ffi::{self, wide};
use super::l10n;

// A shell window is longer-lived than an ordinary app. The default window
// procedure maps Alt+F4 to SC_CLOSE and then WM_CLOSE / DestroyWindow.
// Only WM_EXPLORER_EXIT and the session-end path tear down the desktop.
const SYSTEM_CLOSE: usize = 0xf060;
const SHOW_POWER_MENU: u32 = ffi::WM_APP + 0x206;

pub(super) fn dismiss_popup(msg: u32, w: usize) -> bool {
    msg == ffi::WM_CLOSE || (msg == ffi::WM_SYSCOMMAND && w & 0xfff0 == SYSTEM_CLOSE)
}

/// Runs before any RefCell access or fallback to DefWindowProcW. Post the UI
/// request to unwind synchronous USER32 callbacks before opening a popup.
pub(super) fn surface_command(hwnd: ffi::HWND, msg: u32, w: usize) -> bool {
    if msg == SHOW_POWER_MENU {
        // SAFETY: the window procedure owns hwnd. An intervening focus change
        // cancels the request, including deactivation during session shutdown.
        if unsafe { ffi::GetForegroundWindow() == hwnd } {
            super::start_menu::power_choices();
        }
        return true;
    }
    if !dismiss_popup(msg, w) {
        return false;
    }
    // Programmatic WM_CLOSE never selects a power action or destroys a surface.
    if msg == ffi::WM_SYSCOMMAND {
        // SAFETY: post a pointer-free message to this window only.
        let queued = unsafe { ffi::PostMessageW(hwnd, SHOW_POWER_MENU, 0, 0) } != 0;
        log::info!(
            "s2c-shell: surface={:#x} close power_menu_queued={queued}",
            hwnd as usize
        );
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    SignOut,
    SwitchUser,
    Sleep,
    Restart,
    Shutdown,
}

impl PowerAction {
    fn label(self) -> &'static str {
        l10n::tr(match self {
            Self::Lock => "power.lock_clean",
            Self::SignOut => "power.sign_out",
            Self::SwitchUser => "power.switch_user",
            Self::Sleep => "power.sleep",
            Self::Restart => "power.restart",
            Self::Shutdown => "power.shutdown",
        })
    }

    const fn shutdown_args(self) -> Option<&'static str> {
        match self {
            Self::Restart => Some("/r /t 0"),
            Self::Shutdown => Some("/s /t 0"),
            _ => None,
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
}

pub(super) fn system_directory() -> io::Result<String> {
    let mut path = vec![0; 32_768];
    // SAFETY: pass the length in WCHARs, with space for a terminating NUL.
    let n = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    match n {
        0 => Err(io::Error::last_os_error()),
        n if n >= path.len() => Err(io::Error::from_raw_os_error(206)),
        _ => String::from_utf16(&path[..n]).map_err(io::Error::other),
    }
}

fn wait(process: HANDLE, action: PowerAction, elevated: bool) -> io::Result<u32> {
    // SAFETY: the caller owns this process handle throughout this synchronous wait.
    let pid = unsafe { GetProcessId(process) };
    log::info!("s2c-session: action={action:?} pid={pid} elevated={elevated}");
    // SAFETY: the wait is bounded and runs on a dedicated worker.
    match unsafe { WaitForSingleObject(process, 30_000) } {
        WAIT_OBJECT_0 => {
            let mut status = 0;
            // SAFETY: status is writable for one DWORD. The process has terminated.
            unsafe { GetExitCodeProcess(process, &mut status) }.map_err(io::Error::other)?;
            log::info!("s2c-session: action={action:?} pid={pid} exit={status}");
            Ok(status)
        }
        WAIT_TIMEOUT => Err(io::Error::from_raw_os_error(1460)),
        _ => Err(io::Error::last_os_error()),
    }
}

fn run_ordinary(action: PowerAction) -> io::Result<u32> {
    let system = system_directory()?;
    let mut cmd = if action == PowerAction::SwitchUser {
        Command::new(format!(r"{system}\tsdiscon.exe"))
    } else {
        let args = action
            .shutdown_args()
            .ok_or_else(|| io::Error::from_raw_os_error(87))?;
        let mut shutdown = Command::new(format!(r"{system}\shutdown.exe"));
        shutdown.args(args.split_ascii_whitespace());
        shutdown
    };
    let child = cmd
        .current_dir(system)
        .creation_flags(0x0800_0000)
        .spawn()?;
    wait(HANDLE(child.as_raw_handle()), action, false)
}

/// The *only* permitted elevated session command is local shutdown or restart.
/// Run the OS executable directly, never cmd.exe, PowerShell or Explorer.
fn shutdown_with_consent(action: PowerAction) -> io::Result<u32> {
    let args = wide(
        action
            .shutdown_args()
            .ok_or_else(|| io::Error::from_raw_os_error(87))?,
    );
    let system = system_directory()?;
    let file = wide(&format!(r"{system}\shutdown.exe"));
    let dir = wide(&system);
    let verb = wide("runas");
    let mut info = ffi::SHELLEXECUTEINFOW {
        cb_size: size_of::<ffi::SHELLEXECUTEINFOW>() as u32,
        f_mask: 0x40 | 0x100 | 0x400, // NOCLOSEPROCESS | NOASYNC | FLAG_NO_UI (keeps consent)
        hwnd: null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: args.as_ptr(),
        lp_directory: dir.as_ptr(),
        n_show: ffi::SW_HIDE,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    // SAFETY: the dedicated worker has no COM apartment yet.
    let hr = unsafe { ffi::CoInitializeEx(null_mut(), 0x2 | 0x4) };
    if hr < 0 {
        return Err(io::Error::other(windows::core::Error::from_hresult(
            windows::core::HRESULT(hr),
        )));
    }
    // SAFETY: the counted structure points only to live NUL-terminated UTF-16 buffers.
    let launched = unsafe { ffi::ShellExecuteExW(&mut info) } != 0;
    let err = io::Error::last_os_error();
    // SAFETY: balance the successful CoInitializeEx on the same thread.
    unsafe {
        ffi::CoUninitialize();
    }
    if !launched {
        return Err(err);
    }
    if info.h_process.is_null() {
        return Err(io::Error::from_raw_os_error(6));
    }
    // SAFETY: SEE_MASK_NOCLOSEPROCESS transfers ownership of one handle.
    let owned = unsafe { Owned::new(HANDLE(info.h_process)) };
    wait(*owned, action, true)
}

fn launch(
    action: PowerAction,
    ordinary: impl FnOnce(PowerAction) -> io::Result<u32>,
    elevated: impl FnOnce(PowerAction) -> io::Result<u32>,
) -> io::Result<()> {
    let mut status = ordinary(action)?;
    if action.shutdown_args().is_some() && matches!(status, 5 | 1300 | 1314) {
        log::warn!("s2c-session: action={action:?} denied ({status}); requesting consent");
        status = elevated(action)?;
    }
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

fn enable_sleep_right() -> io::Result<()> {
    let mut raw = HANDLE::default();
    let mut luid = LUID::default();
    // SAFETY: this worker just duplicated its own identity using ImpersonateSelf.
    unsafe {
        OpenThreadToken(
            GetCurrentThread(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            true,
            &mut raw,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: the worker solely owns the newly opened token handle.
    let token = unsafe { Owned::new(raw) };
    // SAFETY: lookup on the local machine of a fixed Windows privilege name.
    unsafe { LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut luid) }
        .map_err(io::Error::other)?;
    let state = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    // SAFETY: one well-formed privilege in a private thread token. Never modify the desktop token.
    unsafe { AdjustTokenPrivileges(*token, false, Some(&state), 0, None, None) }
        .map_err(io::Error::other)?;
    // SAFETY: AdjustTokenPrivileges may return TRUE together with ERROR_NOT_ALL_ASSIGNED.
    let code = unsafe { ffi::GetLastError() };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    Ok(())
}

fn suspend() -> io::Result<()> {
    let lib = wide("powrprof.dll");
    // SAFETY: restrict DLL resolution to the system directory, including in trimmed images.
    let dll =
        unsafe { ffi::LoadLibraryExW(lib.as_ptr(), null_mut(), ffi::LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if dll.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the module remains loaded during lookup and the entire function invocation.
    let p = unsafe { ffi::GetProcAddress(dll, c"SetSuspendState".as_ptr()) };
    let outcome = if p.is_null() {
        Err(io::Error::last_os_error())
    } else {
        type Sleep = unsafe extern "system" fn(u8, u8, u8) -> u8;
        // SAFETY: powrprof.h declares SetSuspendState with three BOOLEAN parameters.
        let sleep: Sleep = unsafe { std::mem::transmute(p) };
        // SAFETY: request standby, no forced suspension and no disabling wake events.
        check_win32(i32::from(unsafe { sleep(0, 0, 0) }))
    };
    // SAFETY: balance this call's LoadLibraryExW.
    unsafe {
        ffi::FreeLibrary(dll);
    }
    outcome
}

fn check_win32(success: i32) -> io::Result<()> {
    if success == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn execute(action: PowerAction) -> io::Result<()> {
    match action {
        PowerAction::Restart | PowerAction::Shutdown | PowerAction::SwitchUser => {
            launch(action, run_ordinary, shutdown_with_consent)
        }
        PowerAction::Lock => {
            // SAFETY: requests lock for this interactive user session only.
            check_win32(unsafe { ffi::LockWorkStation() })
        }
        PowerAction::SignOut => {
            // SAFETY: EWX_LOGOFF, without force flags, only for the calling session.
            check_win32(unsafe { ffi::ExitWindowsEx(0, 0) })
        }
        PowerAction::Sleep => {
            // SAFETY: a dedicated worker temporarily duplicates its own identity.
            unsafe { ImpersonateSelf(SecurityImpersonation) }.map_err(io::Error::other)?;
            let result = enable_sleep_right().and_then(|()| suspend());
            // SAFETY: always revert on this thread before returning.
            unsafe { RevertToSelf() }.map_err(io::Error::other)?;
            result
        }
    }
}

fn user_error(action: PowerAction, err: &io::Error) {
    log::error!("s2c-session: action={action:?} failed: {err}");
    let title = wide(action.label());
    let text = wide(&err.to_string());
    // SAFETY: live UTF-16 strings; no owner window or shell borrow is retained.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

static PENDING: AtomicBool = AtomicBool::new(false);

pub(super) fn dispatch(action: PowerAction) {
    if PENDING.swap(true, Ordering::AcqRel) {
        log::warn!("s2c-session: action={action:?} ignored while another request is pending");
        return;
    }
    if let Err(err) = std::thread::Builder::new()
        .name("s2c-session".into())
        .spawn(move || {
            log::info!(
                "s2c-session: action={action:?} shell_elevated={}",
                ffi::is_current_process_elevated()
            );
            match execute(action) {
                Ok(()) => log::info!("s2c-session: action={action:?} request accepted"),
                Err(err) => user_error(action, &err),
            }
            PENDING.store(false, Ordering::Release);
        })
    {
        PENDING.store(false, Ordering::Release);
        user_error(action, &err);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_f4_does_not_destroy_the_desktop_or_tray() {
        for low in 0..16 {
            assert!(dismiss_popup(ffi::WM_SYSCOMMAND, SYSTEM_CLOSE | low));
        }
        assert!(dismiss_popup(ffi::WM_CLOSE, 0));
        assert!(!dismiss_popup(ffi::WM_SYSCOMMAND, ffi::SC_TASKLIST));
        assert!(!dismiss_popup(ffi::WM_SYSCOMMAND, ffi::SC_RESTORE));
        assert!(!dismiss_popup(ffi::WM_DESTROY, 0));
        assert!(!dismiss_popup(ffi::WM_EXPLORER_EXIT, 0));
        assert!(!dismiss_popup(ffi::WM_EXPLORER_EXIT, 0x5332_4352));
        assert!(!dismiss_popup(0x11, 0)); // WM_QUERYENDSESSION
        assert!(!dismiss_popup(0x16, 0)); // WM_ENDSESSION
    }
    use std::cell::Cell;

    #[test]
    fn shutdown_has_no_force_or_user_command_text() {
        assert_eq!(PowerAction::Restart.shutdown_args(), Some("/r /t 0"));
        assert_eq!(PowerAction::Shutdown.shutdown_args(), Some("/s /t 0"));
        for action in [
            PowerAction::Lock,
            PowerAction::SignOut,
            PowerAction::SwitchUser,
            PowerAction::Sleep,
        ] {
            assert_eq!(action.shutdown_args(), None);
        }
    }

    #[test]
    fn elevation_occurs_once_only_for_denied_local_power_commands() {
        for action in [
            PowerAction::Shutdown,
            PowerAction::Restart,
            PowerAction::SwitchUser,
        ] {
            for status in [0, 2, 5, 1223, 1300, 1314, 1460] {
                let asked = Cell::new(false);
                let result = launch(
                    action,
                    |_| Ok(status),
                    |a| {
                        assert_eq!(action, a);
                        asked.set(true);
                        Ok(0)
                    },
                );
                let retry = action != PowerAction::SwitchUser && matches!(status, 5 | 1300 | 1314);
                assert_eq!(asked.get(), retry);
                assert_eq!(result.is_ok(), status == 0 || retry);
            }
        }
    }

    #[test]
    fn cancellation_timeout_and_failed_launch_are_reported_without_retry() {
        for code in [1223, 1460, 5] {
            let result = launch(
                PowerAction::Restart,
                |_| Ok(5),
                |_| Err(io::Error::from_raw_os_error(code)),
            );
            assert_eq!(result.err().and_then(|e| e.raw_os_error()), Some(code));
        }
        let result = launch(
            PowerAction::Shutdown,
            |_| Err(io::Error::from_raw_os_error(2)),
            |_| unreachable!(),
        );
        assert_eq!(result.err().and_then(|e| e.raw_os_error()), Some(2));
    }
}
