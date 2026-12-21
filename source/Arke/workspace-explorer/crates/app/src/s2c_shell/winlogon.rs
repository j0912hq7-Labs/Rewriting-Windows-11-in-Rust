//! Winlogon / Userinit desktop shell synchronization, Active Setup, and session autorun.
//!
//! Strictly implements the native Windows shell startup contract:
//! - Session-scoped `Local\ExplorerIsShellMutex` (NEVER `Global\`!).
//! - Signals `ShellDesktopSwitchEvent`, `ShellReadyEvent`, and `Local\ShellStartupEvent`.
//! - Broadcasts `RegisterWindowMessageW("TaskbarCreated")` via `SendNotifyMessageW`.
//! - Executes `Active Setup` (`HKLM\SOFTWARE\Microsoft\Active Setup\Installed Components`)
//!   comparing `Version` against `HKCU` and marking completed entries cleanly.
//! - Executes `RunOnce`, `Run` (`HKLM` & `HKCU`), and `Startup` folders once per logon session!

#![allow(non_snake_case)]

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};

use super::ffi::{
    self, CloseHandle, CreateMutexW, ERROR_ALREADY_EXISTS, EVENT_MODIFY_STATE, GetLastError,
    HANDLE, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HWND_BROADCAST, KEY_READ, KEY_WRITE,
    OpenEventW, OpenMutexW, REG_DWORD, REG_EXPAND_SZ, REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW, RegSetValueExW,
    RegisterWindowMessageW, SendNotifyMessageW, SetEvent, expand_env_strings, from_wide_nul,
    reg_read_dword, reg_read_string, wide,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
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

/// Runs once per logon session (guarded by BOTH `Local\S2CShellStartupDoneMutex` AND
/// `HKCU\Volatile Environment\S2CShellStartupRan`, which Windows destroys on logoff/reboot
/// so `0x5B4` Explorer restarts within the same session never re-run `Run` / `Startup`!).
pub fn run_session_startup_once() {
    // ShellReady has already been signalled. A Setup desktop must not claim
    // the session marker or trigger any per-user startup side effects.
    if !super::startup_gate::ready("logon") {
        return;
    }
    // HKCU, startup folders and per-user setup state are not a trusted
    // source of commands for an administrator desktop. Leave RunOnce and
    // the volatile session marker intact for the normal logon path.
    if ffi::current_process_elevation() != Some(false) {
        log::info!("s2c-startup: no ordinary token for interactive autoruns");
        return;
    }
    if reg_read_dword(HKEY_CURRENT_USER, "Volatile Environment", "S2CShellStartupRan") == Some(1) {
        return;
    }
    let marker = wide(r"Local\S2CShellStartupDoneMutex");
    let h = unsafe { CreateMutexW(null(), 0, marker.as_ptr()) };
    if h.is_null() {
        return;
    }
    let already_ran = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_ran {
        unsafe {
            let _ = CloseHandle(h);
        }
        return;
    }
    std::mem::forget(ShellMutexGuard {
        shell_mutex: h,
        owner_pid_mutex: null_mut(),
    });

    // Mark session startup completed inside HKCU\Volatile Environment (survives 0x5B4 restart!)
    let wve = wide("Volatile Environment");
    let mut hve: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wve.as_ptr(), 0, KEY_WRITE, &mut hve) } == 0
        && !hve.is_null()
    {
        let wn = wide("S2CShellStartupRan");
        let one = 1u32;
        unsafe {
            let _ = RegSetValueExW(hve, wn.as_ptr(), 0, REG_DWORD, (&raw const one).cast(), 4);
            RegCloseKey(hve);
        }
    }

    let _ = std::thread::Builder::new()
        .name("s2c-session-startup".into())
        .spawn(|| {
            if !super::startup_gate::ready("startup worker") {
                return;
            }
            let safe_mode = unsafe { ffi::GetSystemMetrics(67) } != 0; // SM_CLEANBOOT
            if !safe_mode {
                run_active_setup();
            }
            super::machine_once::schedule(safe_mode);
            run_registry_autoruns(
                HKEY_CURRENT_USER,
                r"Software\Microsoft\Windows\CurrentVersion\RunOnce",
                true,
                safe_mode,
            );
            if !safe_mode {
                run_registry_autoruns(
                    HKEY_LOCAL_MACHINE,
                    r"Software\Microsoft\Windows\CurrentVersion\Run",
                    false,
                    false,
                );
                run_registry_autoruns(
                    HKEY_CURRENT_USER,
                    r"Software\Microsoft\Windows\CurrentVersion\Run",
                    false,
                    false,
                );
                run_startup_folders();
            }
        });
}

fn run_active_setup() {
    const BASE: &str = r"Software\Microsoft\Active Setup\Installed Components";
    let wbase = wide(BASE);
    let mut hlm: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wbase.as_ptr(), 0, KEY_READ, &mut hlm) } != 0 {
        return;
    }
    let mut subkeys = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut name = [0u16; 260];
        let mut len = name.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                hlm,
                idx,
                name.as_mut_ptr(),
                &mut len,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        idx += 1;
        subkeys.push(String::from_utf16_lossy(&name[..(len as usize)]));
    }
    unsafe { RegCloseKey(hlm) };

    for comp in subkeys {
        let sub = format!(r"{BASE}\{comp}");
        // Respect IsInstalled == 0
        if ffi::reg_read_dword(HKEY_LOCAL_MACHINE, &sub, "IsInstalled") == Some(0) {
            continue;
        }
        let Some(stub) = reg_read_string(HKEY_LOCAL_MACHINE, &sub, "StubPath") else {
            continue;
        };
        let stub = stub.trim();
        if stub.is_empty() {
            continue;
        }
        let hklm_ver = reg_read_string(HKEY_LOCAL_MACHINE, &sub, "Version").unwrap_or_default();
        let hkcu_ver = reg_read_string(HKEY_CURRENT_USER, &sub, "Version");
        if hkcu_ver.as_deref() == Some(hklm_ver.as_str()) && !hklm_ver.is_empty() {
            continue;
        }
        // Only run valid executable StubPaths; skip stale WinPE X:\ or removed Edge stubs.
        let low = stub.to_ascii_lowercase();
        let skip_stub = stub.len() < 4
            || low.starts_with('/')
            || low.starts_with("x:\\")
            || low.starts_with("\"x:\\")
            || low.contains("\\microsoft\\edge\\");
        if !skip_stub {
            log::info!("s2c-shell active-setup: executing {comp}: {stub}");
            exec_command_line(stub, true);
        }

        // Stamp HKCU Version so it runs once per user profile!
        let wsub = wide(&sub);
        let mut hcu: HKEY = null_mut();
        if unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wsub.as_ptr(),
                0,
                null(),
                0,
                KEY_WRITE,
                null(),
                &mut hcu,
                null_mut(),
            )
        } == 0
            && !hcu.is_null()
        {
            let wv = wide("Version");
            let data = wide(if hklm_ver.is_empty() { "1" } else { &hklm_ver });
            unsafe {
                let _ = RegSetValueExW(
                    hcu,
                    wv.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                );
                RegCloseKey(hcu);
            }
        }
    }
}

fn run_registry_autoruns(root: HKEY, subkey: &str, delete_after: bool, safe_mode_star_only: bool) {
    let wsub = wide(subkey);
    let sam = if delete_after { KEY_READ | KEY_WRITE } else { KEY_READ };
    let mut hkey: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(root, wsub.as_ptr(), 0, sam, &mut hkey) } != 0 {
        return;
    }
    let mut items: Vec<(String, String)> = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut vname = [0u16; 260];
        let mut vn_len = vname.len() as u32;
        let mut ty = 0u32;
        let mut data = vec![0u8; 4096];
        let mut d_len = data.len() as u32;
        let rc = unsafe {
            RegEnumValueW(
                hkey,
                idx,
                vname.as_mut_ptr(),
                &mut vn_len,
                null_mut(),
                &mut ty,
                data.as_mut_ptr(),
                &mut d_len,
            )
        };
        if rc != 0 {
            break;
        }
        idx += 1;
        if ty != REG_SZ && ty != REG_EXPAND_SZ {
            continue;
        }
        let name = String::from_utf16_lossy(&vname[..(vn_len as usize)]);
        let u16s: Vec<u16> = data[..(d_len as usize)]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let mut cmd = from_wide_nul(&u16s);
        if ty == REG_EXPAND_SZ {
            cmd = expand_env_strings(&cmd);
        }
        if !cmd.trim().is_empty() && (!safe_mode_star_only || name.starts_with('*')) {
            items.push((name, cmd));
        }
    }
    if delete_after {
        items.sort_by(|a, b| {
            let pa = if a.0.starts_with("Unattend") || a.0.starts_with("TzSync") { 0u8 } else { 1u8 };
            let pb = if b.0.starts_with("Unattend") || b.0.starts_with("TzSync") { 0u8 } else { 1u8 };
            pa.cmp(&pb).then_with(|| a.0.cmp(&b.0))
        });
        for (name, _) in &items {
            let wn = wide(name);
            unsafe {
                let _ = RegDeleteValueW(hkey, wn.as_ptr());
            }
        }
    }
    unsafe { RegCloseKey(hkey) };

    for (name, cmd) in items {
        let low = cmd.to_ascii_lowercase();
        // Never double-spawn explorer or blocked third-party wrappers
        if low.contains("securityhealthsystray") || low.contains("onedrive") {
            continue;
        }
        log::info!("s2c-shell autorun ({name}): {cmd}");
        let sync_wait = delete_after && (name.starts_with("Unattend") || name.starts_with("TzSync"));
        exec_command_line(&cmd, sync_wait);
    }
}

fn run_startup_folders() {
    let mut dirs = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        dirs.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs\StartUp"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        dirs.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
    }
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file()
                && !p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("desktop.ini"))
            {
                ffi::shell_launch(&p.to_string_lossy(), "");
            }
        }
    }
}

fn exec_command_line(cmdline: &str, wait: bool) {
    use std::ffi::c_void;
    #[repr(C)]
    struct StartupInfoW {
        cb: u32,
        lp_reserved: *mut u16,
        lp_desktop: *mut u16,
        lp_title: *mut u16,
        dw_x: u32,
        dw_y: u32,
        dw_x_size: u32,
        dw_y_size: u32,
        dw_x_count_chars: u32,
        dw_y_count_chars: u32,
        dw_fill_attribute: u32,
        dw_flags: u32,
        w_show_window: u16,
        cb_reserved2: u16,
        lp_reserved2: *mut u8,
        h_std_input: HANDLE,
        h_std_output: HANDLE,
        h_std_error: HANDLE,
    }
    #[repr(C)]
    struct ProcessInformation {
        h_process: HANDLE,
        h_thread: HANDLE,
        dw_process_id: u32,
        dw_thread_id: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateProcessW(
            app: *const u16,
            cmd: *mut u16,
            pa: *const c_void,
            ta: *const c_void,
            inherit: i32,
            flags: u32,
            env: *const c_void,
            cwd: *const u16,
            si: *const StartupInfoW,
            pi: *mut ProcessInformation,
        ) -> i32;
        fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    }

    let expanded = expand_env_strings(cmdline);
    let mut wcmd = wide(&expanded);
    let mut si: StartupInfoW = unsafe { std::mem::zeroed() };
    si.cb = size_of::<StartupInfoW>() as u32;
    let mut pi: ProcessInformation = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        CreateProcessW(
            null(),
            wcmd.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW,
            null(),
            null(),
            &si,
            &mut pi,
        )
    };
    if ok != 0 {
        if wait && !pi.h_process.is_null() {
            unsafe {
                let _ = WaitForSingleObject(pi.h_process, 30_000);
            }
        }
        if !pi.h_thread.is_null() {
            unsafe {
                let _ = CloseHandle(pi.h_thread);
            }
        }
        if !pi.h_process.is_null() {
            unsafe {
                let _ = CloseHandle(pi.h_process);
            }
        }
    } else {
        // Fallback through cmd.exe if CreateProcessW could not resolve a shell builtin/batch
        let _ = Command::new("cmd.exe")
            .raw_arg(format!("/d /c {expanded}"))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}
