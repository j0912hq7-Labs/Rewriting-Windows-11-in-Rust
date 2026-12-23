//! Winlogon / Userinit desktop shell synchronization. Sign-in items are in `logon_items`.
//!
//! Strictly implements the native Windows shell startup contract:
//! - Session-scoped `Local\ExplorerIsShellMutex` (NEVER `Global\`!).
//! - Signals `ShellDesktopSwitchEvent`, `ShellReadyEvent`, and `Local\ShellStartupEvent`.
//! - Broadcasts `RegisterWindowMessageW("TaskbarCreated")` via `SendNotifyMessageW`.

#![allow(non_snake_case)]

use std::ptr::null;

use super::ffi::{
    self, CloseHandle, CreateMutexW, ERROR_ALREADY_EXISTS, EVENT_MODIFY_STATE, GetLastError, HANDLE,
    HWND_BROADCAST, OpenEventW, OpenMutexW, RegisterWindowMessageW, SendNotifyMessageW, SetEvent,
    wide,
};

const SYNCHRONIZE: u32 = 0x0010_0000;

/// Guard holding `Local\ExplorerIsShellMutex` and `Local\S2CShellOwnerPid_<PID>` for the
/// lifetime of the Tier-1 desktop shell process so `TaskmgrSvc` `s2c-shell-guardian` can
/// 100% unambiguously distinguish Tier-1 from `--s2c-fm-worker` and `--s2c-gpu-probe` children.
pub struct ShellMutexGuard {
    shell_mutex: HANDLE,
    owner_pid_mutex: HANDLE,
}

unsafe impl Send for ShellMutexGuard {}
unsafe impl Sync for ShellMutexGuard {}

impl Drop for ShellMutexGuard {
    fn drop(&mut self) {
        if !self.owner_pid_mutex.is_null() {
            unsafe {
                let _ = CloseHandle(self.owner_pid_mutex);
            }
        }
        if !self.shell_mutex.is_null() {
            unsafe {
                let _ = CloseHandle(self.shell_mutex);
            }
        }
    }
}

/// Formats the session-local Tier-1 owner PID mutex name read by `TaskmgrSvc` `s2c-shell-guardian`.
pub fn owner_pid_mutex_name(pid: u32) -> String {
    format!(r"Local\S2CShellOwnerPid_{pid}")
}

/// Tries to become the single desktop shell for the current logon session.
/// Returns `Some(guard)` iff no other desktop shell currently owns `Local\ExplorerIsShellMutex`.
pub fn try_acquire_shell_mutex() -> Option<ShellMutexGuard> {
    let name = wide(r"Local\ExplorerIsShellMutex");
    let h = unsafe { CreateMutexW(null(), 1, name.as_ptr()) };
    if h.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(h);
        }
        return None;
    }
    let pid = unsafe { ffi::GetCurrentProcessId() };
    let pid_mutex_name = wide(&owner_pid_mutex_name(pid));
    let h_pid = unsafe { CreateMutexW(null(), 1, pid_mutex_name.as_ptr()) };
    Some(ShellMutexGuard {
        shell_mutex: h,
        owner_pid_mutex: h_pid,
    })
}

/// Returns `true` if a desktop shell is already running in the current session.
pub fn is_desktop_shell_running() -> bool {
    let name = wide(r"Local\ExplorerIsShellMutex");
    let h = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
    if h.is_null() {
        return false;
    }
    unsafe {
        let _ = CloseHandle(h);
    }
    true
}

/// Signals Winlogon / Userinit kernel events so the welcome screen transitions instantly to desktop.
pub fn signal_winlogon_ready() {
    for name in [
        "ShellDesktopSwitchEvent",
        "ShellReadyEvent",
        r"Local\ShellStartupEvent",
    ] {
        let w = wide(name);
        let h = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, w.as_ptr()) };
        if !h.is_null() {
            unsafe {
                let _ = SetEvent(h);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Broadcasts `TaskbarCreated` so third-party tray apps register their icons with our `Shell_TrayWnd`.
pub fn broadcast_taskbar_created() {
    let w = wide("TaskbarCreated");
    let msg = unsafe { RegisterWindowMessageW(w.as_ptr()) };
    if msg != 0 {
        unsafe {
            let _ = SendNotifyMessageW(HWND_BROADCAST, msg, 0, 0);
        }
    }
}
