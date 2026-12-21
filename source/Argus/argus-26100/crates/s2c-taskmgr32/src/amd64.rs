//! Hardened SysWOW64\Taskmgr.exe -> System32\Taskmgr.exe verbatim argument forwarder.
//!
//! - Uses `GetSystemDirectoryW` (works on any Windows drive letter, not hardcoded `C:\`).
//! - Preserves verbatim command-line tail via `GetCommandLineW` (zero backslash/quote mangling).
//! - Waits and propagates exact child exit code for CLI/probe/LKMD invocations (zero race!).

#![allow(
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    reason = "The historical AMD64 relay follows the Windows SDK names"
)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type HANDLE = *mut c_void;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
const INFINITE: u32 = 0xFFFF_FFFF;

#[repr(C)]
struct STARTUPINFOW {
    cb: u32,
    lpReserved: *mut u16,
    lpDesktop: *mut u16,
    lpTitle: *mut u16,
    dwX: u32,
    dwY: u32,
    dwXSize: u32,
    dwYSize: u32,
    dwXCountChars: u32,
    dwYCountChars: u32,
    dwFillAttribute: u32,
    dwFlags: u32,
    wShowWindow: u16,
    cbReserved2: u16,
    lpReserved2: *mut u8,
    hStdInput: HANDLE,
    hStdOutput: HANDLE,
    hStdError: HANDLE,
}

#[repr(C)]
struct PROCESS_INFORMATION {
    hProcess: HANDLE,
    hThread: HANDLE,
    dwProcessId: u32,
    dwThreadId: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn GetCommandLineW() -> *const u16;
    fn CreateProcessW(
        app: *const u16,
        cmd: *mut u16,
        pa: *mut c_void,
        ta: *mut c_void,
        inherit: i32,
        flags: u32,
        env: *mut c_void,
        cwd: *const u16,
        si: *const STARTUPINFOW,
        pi: *mut PROCESS_INFORMATION,
    ) -> i32;
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn GetExitCodeProcess(h: HANDLE, code: *mut u32) -> i32;
    fn CloseHandle(h: HANDLE) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn raw_command_tail() -> String {
    let ptr = unsafe { GetCommandLineW() };
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 && len < 32768 {
            len += 1;
        }
    }
    let full = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, len) });
    let trimmed = full.trim_start();
    let rest = if let Some(after_q) = trimmed.strip_prefix('"') {
        after_q.find('"').map_or("", |end| &after_q[end + 1..])
    } else {
        trimmed
            .find(char::is_whitespace)
            .map_or("", |end| &trimmed[end..])
    };
    rest.trim_start().to_owned()
}

fn resolve_system32_taskmgr() -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n > 0 && n < buf.len() {
        let sysdir = String::from_utf16_lossy(&buf[..n]);
        format!("{}\\Taskmgr.exe", sysdir.trim_end_matches('\\'))
    } else {
        r"C:\Windows\System32\Taskmgr.exe".to_owned()
    }
}

pub(super) fn main() {
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    s2c_pe_runtime::anchor();
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let target = resolve_system32_taskmgr();
    let tail = raw_command_tail();
    let cmd = if tail.is_empty() {
        format!("\"{target}\"")
    } else {
        format!("\"{target}\" {tail}")
    };

    let low = tail.to_ascii_lowercase();
    let should_wait = low.contains("--s2c-") || low.contains("-lkmd") || low.contains("/lkmd");

    let app_w = wide(&target);
    let mut cmd_w = wide(&cmd);
    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let ok = unsafe {
        CreateProcessW(
            app_w.as_ptr(),
            cmd_w.as_mut_ptr(),
            null_mut(),
            null_mut(),
            0,
            0,
            null_mut(),
            null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        std::process::exit(1);
    }

    let mut exit_code = 0u32;
    if should_wait {
        unsafe {
            let _ = WaitForSingleObject(pi.hProcess, INFINITE);
            let _ = GetExitCodeProcess(pi.hProcess, &mut exit_code);
        }
    }
    unsafe {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
    std::process::exit(exit_code as i32);
}
