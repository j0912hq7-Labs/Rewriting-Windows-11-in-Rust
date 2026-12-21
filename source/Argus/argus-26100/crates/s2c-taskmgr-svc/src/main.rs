//! Local S2C service. Only already authorized administrators can use the maintenance pipe.
//! A separate watcher observes the signed-in desktop. It has no public launch interface.
//! The interactive task manager and HKLM RunOnce are not elevated by this service.

#![cfg(windows)]
#![allow(
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    reason = "Win32 FFI structs, constants, and extern symbols match Windows SDK headers"
)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};

use s2c_ipc_contract::{
    LKMD_ABORT_IF_PRESSURE, LKMD_CAPTURE_HYPERVISOR, LKMD_CAPTURE_NONESSENTIAL_HV,
    LKMD_CAPTURE_USER_PAGES, LKMD_FULL_BIOS_MEM, LKMD_SECONDARY_DATA, LKMD_USE_DUMP_STACK,
    PIPE_TASKMGR_PRIVILEGED, PrivOp, PrivRequest, PrivResponse,
};

const SERVICE_NAME: &str = "TaskmgrSvc";
const PIPE_IO_TIMEOUT_MS: u32 = 5_000;
const MAX_CONCURRENT_WORKERS: u32 = 64;

type HANDLE = *mut c_void;
type PVOID = *mut c_void;
type PSID = *mut c_void;
type HLOCAL = *mut c_void;
type LPVOID = *mut c_void;

const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const VOLUME_NAME_NT: u32 = 0x0000_0002;
const PROCESS_NAME_NATIVE: u32 = 0x0000_0001;
const WTS_CONNECT_STATE: u32 = 8;
const WTS_ACTIVE: u32 = 0;

const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_PIPE_CONNECTED: u32 = 535;
const ERROR_IO_PENDING: u32 = 997;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_ABANDONED: u32 = 0x0000_0080;
const WAIT_TIMEOUT: u32 = 258;
const INFINITE: u32 = 0xFFFF_FFFF;
const STILL_ACTIVE: u32 = 259;

const SYNCHRONIZE: u32 = 0x0010_0000;
const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const SM_SHUTTINGDOWN: i32 = 0x2000;
const MAX_PATH: usize = 260;

const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
const PIPE_TYPE_MESSAGE: u32 = 0x0000_0004;
const PIPE_READMODE_MESSAGE: u32 = 0x0000_0002;
const PIPE_WAIT: u32 = 0x0000_0000;
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
const PIPE_UNLIMITED_INSTANCES: u32 = 255;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_TERMINATE: u32 = 0x0001;
const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_DUPLICATE: u32 = 0x0002;
const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
const TOKEN_ALL_ACCESS: u32 = 0x000F_01FF;

const TOKEN_IMPERSONATION_LEVEL_CLASS: u32 = 9;
const TOKEN_STATISTICS_CLASS: u32 = 10;
const TOKEN_SESSION_ID_CLASS: u32 = 12;
const TOKEN_ELEVATION_TYPE_CLASS: u32 = 18;
const TOKEN_INTEGRITY_LEVEL_CLASS: u32 = 25;
const TOKEN_IS_APPCONTAINER_CLASS: u32 = 29;

const TOKEN_ELEVATION_TYPE_DEFAULT: u32 = 1;
const TOKEN_ELEVATION_TYPE_FULL: u32 = 2;
const SECURITY_IMPERSONATION: u32 = 2;
const TOKEN_TYPE_PRIMARY: u32 = 1;
const TOKEN_TYPE_IMPERSONATION: u32 = 2;
const WIN_BUILTIN_ADMINISTRATORS_SID: u32 = 26;
const WIN_LOCAL_SYSTEM_SID: u32 = 22;

const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
#[cfg(test)]
const REG_SZ: u32 = 1;
#[cfg(test)]
const REG_DWORD: u32 = 4;

const FILE_SHARE_ALL: u32 = 7;
const CREATE_NEW: u32 = 1;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

const SERVICE_WIN32_OWN_PROCESS: u32 = 0x10;
const SERVICE_START_PENDING: u32 = 2;
const SERVICE_STOP_PENDING: u32 = 3;
const SERVICE_RUNNING: u32 = 4;
const SERVICE_STOPPED: u32 = 1;
const SERVICE_ACCEPT_STOP: u32 = 1;
const SERVICE_ACCEPT_SHUTDOWN: u32 = 4;
const SERVICE_CONTROL_STOP: u32 = 1;
const SERVICE_CONTROL_SHUTDOWN: u32 = 5;
const SERVICE_CONTROL_INTERROGATE: u32 = 4;

#[repr(C)]
struct SECURITY_ATTRIBUTES {
    nLength: u32,
    lpSecurityDescriptor: PVOID,
    bInheritHandle: i32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct LUID {
    LowPart: u32,
    HighPart: i32,
}

#[repr(C)]
struct LUID_AND_ATTRIBUTES {
    Luid: LUID,
    Attributes: u32,
}

#[repr(C)]
struct TOKEN_PRIVILEGES {
    PrivilegeCount: u32,
    Privileges: [LUID_AND_ATTRIBUTES; 1],
}

#[repr(C)]
struct SID_AND_ATTRIBUTES {
    Sid: PSID,
    Attributes: u32,
}

#[repr(C)]
struct TOKEN_MANDATORY_LABEL {
    Label: SID_AND_ATTRIBUTES,
}

#[repr(C)]
struct TOKEN_STATISTICS {
    TokenId: LUID,
    AuthenticationId: LUID,
    ExpirationTime: i64,
    TokenType: u32,
    ImpersonationLevel: u32,
    DynamicCharged: u32,
    DynamicAvailable: u32,
    GroupCount: u32,
    PrivilegeCount: u32,
    ModifiedId: LUID,
}

#[repr(C)]
struct FILETIME {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[repr(C)]
struct OVERLAPPED {
    Internal: usize,
    InternalHigh: usize,
    Offset: u32,
    OffsetHigh: u32,
    hEvent: HANDLE,
}

#[repr(C)]
struct BY_HANDLE_FILE_INFORMATION {
    dwFileAttributes: u32,
    ftCreationTime: FILETIME,
    ftLastAccessTime: FILETIME,
    ftLastWriteTime: FILETIME,
    dwVolumeSerialNumber: u32,
    nFileSizeHigh: u32,
    nFileSizeLow: u32,
    nNumberOfLinks: u32,
    nFileIndexHigh: u32,
    nFileIndexLow: u32,
}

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

#[repr(C)]
struct SERVICE_TABLE_ENTRYW {
    lpServiceName: *mut u16,
    lpServiceProc: Option<unsafe extern "system" fn(u32, *mut *mut u16)>,
}

#[repr(C)]
struct SERVICE_STATUS {
    dwServiceType: u32,
    dwCurrentState: u32,
    dwControlsAccepted: u32,
    dwWin32ExitCode: u32,
    dwServiceSpecificExitCode: u32,
    dwCheckPoint: u32,
    dwWaitHint: u32,
}

#[repr(C)]
struct MEMORYSTATUSEX {
    dwLength: u32,
    dwMemoryLoad: u32,
    ullTotalPhys: u64,
    ullAvailPhys: u64,
    ullTotalPageFile: u64,
    ullAvailPageFile: u64,
    ullTotalVirtual: u64,
    ullAvailVirtual: u64,
    ullAvailExtendedVirtual: u64,
}

#[repr(C)]
struct PROCESSENTRY32W {
    dwSize: u32,
    cntUsage: u32,
    th32ProcessID: u32,
    th32DefaultHeapID: usize,
    th32ModuleID: u32,
    cntThreads: u32,
    th32ParentProcessID: u32,
    pcPriClassBase: i32,
    dwFlags: u32,
    szExeFile: [u16; MAX_PATH],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn GetWindowsDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn GetLastError() -> u32;
    fn GetCurrentProcess() -> HANDLE;
    fn GetCurrentThread() -> HANDLE;
    fn CloseHandle(h: HANDLE) -> i32;
    fn FreeLibrary(hmod: HANDLE) -> i32;
    fn LocalFree(h: HLOCAL) -> HLOCAL;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> HANDLE;
    fn GetExitCodeProcess(proc: HANDLE, code: *mut u32) -> i32;
    fn TerminateProcess(proc: HANDLE, code: u32) -> i32;
    fn QueryFullProcessImageNameW(proc: HANDLE, flags: u32, buf: *mut u16, len: *mut u32) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sa: *const SECURITY_ATTRIBUTES,
        disp: u32,
        flags: u32,
        tmpl: HANDLE,
    ) -> HANDLE;
    fn GetFileInformationByHandle(h: HANDLE, info: *mut BY_HANDLE_FILE_INFORMATION) -> i32;
    fn GetFinalPathNameByHandleW(h: HANDLE, buf: *mut u16, len: u32, flags: u32) -> u32;
    fn CreateNamedPipeW(
        name: *const u16,
        open_mode: u32,
        pipe_mode: u32,
        max_inst: u32,
        out_buf: u32,
        in_buf: u32,
        timeout: u32,
        sa: *const SECURITY_ATTRIBUTES,
    ) -> HANDLE;
    fn ConnectNamedPipe(pipe: HANDLE, ov: *mut OVERLAPPED) -> i32;
    fn DisconnectNamedPipe(pipe: HANDLE) -> i32;
    fn GetNamedPipeClientProcessId(pipe: HANDLE, pid: *mut u32) -> i32;
    fn ReadFile(h: HANDLE, buf: *mut u8, len: u32, read: *mut u32, ov: *mut OVERLAPPED) -> i32;
    fn WriteFile(
        h: HANDLE,
        buf: *const u8,
        len: u32,
        written: *mut u32,
        ov: *mut OVERLAPPED,
    ) -> i32;
    fn CreateEventW(
        sa: *const SECURITY_ATTRIBUTES,
        manual_reset: i32,
        initial_state: i32,
        name: *const u16,
    ) -> HANDLE;
    fn SetEvent(h: HANDLE) -> i32;
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> HANDLE;
    fn ReleaseMutex(h: HANDLE) -> i32;
    fn CancelIoEx(h: HANDLE, ov: *const OVERLAPPED) -> i32;
    fn GetOverlappedResult(
        h: HANDLE,
        ov: *const OVERLAPPED,
        transferred: *mut u32,
        wait: i32,
    ) -> i32;
    fn WTSGetActiveConsoleSessionId() -> u32;
    fn ProcessIdToSessionId(pid: u32, sess_id: *mut u32) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
    fn Process32FirstW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(snap: HANDLE, pe: *mut PROCESSENTRY32W) -> i32;
    fn GetProcessTimes(
        proc: HANDLE,
        creation: *mut FILETIME,
        exit: *mut FILETIME,
        kernel: *mut FILETIME,
        user: *mut FILETIME,
    ) -> i32;
    fn GetTickCount64() -> u64;
    fn GlobalMemoryStatusEx(ms: *mut MEMORYSTATUSEX) -> i32;
    fn LoadLibraryExW(name: *const u16, hfile: HANDLE, flags: u32) -> HANDLE;
    fn GetProcAddress(hmod: HANDLE, name: *const i8) -> PVOID;
    fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> i32;
    fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    fn WaitForMultipleObjects(count: u32, handles: *const HANDLE, wait_all: i32, ms: u32) -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        sddl: *const u16,
        rev: u32,
        sd: *mut PVOID,
        size: *mut u32,
    ) -> i32;
    fn OpenProcessToken(proc: HANDLE, access: u32, tok: *mut HANDLE) -> i32;
    fn OpenThreadToken(thr: HANDLE, access: u32, as_self: i32, tok: *mut HANDLE) -> i32;
    fn GetTokenInformation(tok: HANDLE, class: u32, buf: PVOID, len: u32, ret_len: *mut u32)
    -> i32;
    fn SetTokenInformation(tok: HANDLE, class: u32, buf: PVOID, len: u32) -> i32;
    fn DuplicateTokenEx(
        existing: HANDLE,
        access: u32,
        sa: *const SECURITY_ATTRIBUTES,
        imp_level: u32,
        tok_type: u32,
        new_tok: *mut HANDLE,
    ) -> i32;
    fn CreateWellKnownSid(sid_type: u32, domain: PSID, sid: PSID, cb: *mut u32) -> i32;
    fn CheckTokenMembership(tok: HANDLE, sid: PSID, is_member: *mut i32) -> i32;
    fn IsTokenRestricted(tok: HANDLE) -> i32;
    fn IsValidSid(sid: PSID) -> i32;
    fn GetSidSubAuthorityCount(sid: PSID) -> *const u8;
    fn GetSidSubAuthority(sid: PSID, idx: u32) -> *const u32;
    fn ImpersonateNamedPipeClient(pipe: HANDLE) -> i32;
    fn ImpersonateLoggedOnUser(tok: HANDLE) -> i32;
    fn RevertToSelf() -> i32;
    fn LookupPrivilegeValueW(sys: *const u16, name: *const u16, luid: *mut LUID) -> i32;
    fn AdjustTokenPrivileges(
        tok: HANDLE,
        disable_all: i32,
        new_state: *const TOKEN_PRIVILEGES,
        buf_len: u32,
        prev: PVOID,
        ret: *mut u32,
    ) -> i32;
    fn CreateProcessAsUserW(
        tok: HANDLE,
        app: *const u16,
        cmd: *mut u16,
        proc_sa: PVOID,
        thr_sa: PVOID,
        inherit: i32,
        flags: u32,
        env: LPVOID,
        cwd: *const u16,
        si: *const STARTUPINFOW,
        pi: *mut PROCESS_INFORMATION,
    ) -> i32;
    fn StartServiceCtrlDispatcherW(table: *const SERVICE_TABLE_ENTRYW) -> i32;
    fn RegisterServiceCtrlHandlerExW(
        name: *const u16,
        handler: Option<unsafe extern "system" fn(u32, u32, PVOID, PVOID) -> u32>,
        ctx: PVOID,
    ) -> HANDLE;
    fn SetServiceStatus(handle: HANDLE, status: *const SERVICE_STATUS) -> i32;

}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetSystemMetrics(idx: i32) -> i32;
}

// Dynamic System32-only loaders for `userenv.dll` and `wtsapi32.dll` (zero DelayImportRVA,
// WinPE/Server Core resilient, immune to CWD DLL hijacking).
type CreateEnvBlockFn = unsafe extern "system" fn(*mut LPVOID, HANDLE, i32) -> i32;
type DestroyEnvBlockFn = unsafe extern "system" fn(LPVOID) -> i32;
type WtsDisconnectFn = unsafe extern "system" fn(HANDLE, u32, i32) -> i32;
type WtsQueryInfoFn = unsafe extern "system" fn(HANDLE, u32, u32, *mut PVOID, *mut u32) -> i32;
type WtsQueryUserTokenFn = unsafe extern "system" fn(u32, *mut HANDLE) -> i32;
type WtsFreeMemFn = unsafe extern "system" fn(PVOID);

struct UserenvApi {
    create_env: CreateEnvBlockFn,
    destroy_env: DestroyEnvBlockFn,
}

struct WtsApi {
    disconnect: WtsDisconnectFn,
    query_info: WtsQueryInfoFn,
    query_user_token: WtsQueryUserTokenFn,
    free_mem: WtsFreeMemFn,
}

static USERENV_API: OnceLock<Option<UserenvApi>> = OnceLock::new();
static WTS_API: OnceLock<Option<WtsApi>> = OnceLock::new();
static STOP_FLAG: AtomicBool = AtomicBool::new(false);
static SHUTDOWN_FLAG: AtomicBool = AtomicBool::new(false);
static STOP_EVENT: AtomicIsize = AtomicIsize::new(0);
static SVC_STATUS_HANDLE: AtomicIsize = AtomicIsize::new(0);
static ACTIVE_WORKERS: AtomicU32 = AtomicU32::new(0);
static DUMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn userenv_api() -> Option<&'static UserenvApi> {
    USERENV_API
        .get_or_init(|| {
            let w = wide("userenv.dll");
            // SAFETY: Loads `userenv.dll` strictly from System32 once for process lifetime.
            let hmod =
                unsafe { LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if hmod.is_null() {
                return None;
            }
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_create = unsafe { GetProcAddress(hmod, c"CreateEnvironmentBlock".as_ptr()) };
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_destroy = unsafe { GetProcAddress(hmod, c"DestroyEnvironmentBlock".as_ptr()) };
            if p_create.is_null() || p_destroy.is_null() {
                // SAFETY: Release unused module if exports are missing.
                unsafe {
                    let _ = FreeLibrary(hmod);
                }
                return None;
            }
            // SAFETY: Signatures match Windows SDK `userenv.h` `extern "system"` prototypes.
            unsafe {
                Some(UserenvApi {
                    create_env: std::mem::transmute::<PVOID, CreateEnvBlockFn>(p_create),
                    destroy_env: std::mem::transmute::<PVOID, DestroyEnvBlockFn>(p_destroy),
                })
            }
        })
        .as_ref()
}

fn wts_api() -> Option<&'static WtsApi> {
    WTS_API
        .get_or_init(|| {
            let w = wide("wtsapi32.dll");
            // SAFETY: Loads `wtsapi32.dll` strictly from System32 once for process lifetime.
            let hmod =
                unsafe { LoadLibraryExW(w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if hmod.is_null() {
                return None;
            }
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_disc = unsafe { GetProcAddress(hmod, c"WTSDisconnectSession".as_ptr()) };
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_query = unsafe { GetProcAddress(hmod, c"WTSQuerySessionInformationW".as_ptr()) };
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_utok = unsafe { GetProcAddress(hmod, c"WTSQueryUserToken".as_ptr()) };
            // SAFETY: `hmod` is a valid loaded module; symbol names are NUL-terminated ASCII.
            let p_free = unsafe { GetProcAddress(hmod, c"WTSFreeMemory".as_ptr()) };
            if p_disc.is_null() || p_query.is_null() || p_utok.is_null() || p_free.is_null() {
                // SAFETY: Release unused module if exports are missing.
                unsafe {
                    let _ = FreeLibrary(hmod);
                }
                return None;
            }
            // SAFETY: Signatures match Windows SDK `wtsapi32.h` `extern "system"` prototypes.
            unsafe {
                Some(WtsApi {
                    disconnect: std::mem::transmute::<PVOID, WtsDisconnectFn>(p_disc),
                    query_info: std::mem::transmute::<PVOID, WtsQueryInfoFn>(p_query),
                    query_user_token: std::mem::transmute::<PVOID, WtsQueryUserTokenFn>(p_utok),
                    free_mem: std::mem::transmute::<PVOID, WtsFreeMemFn>(p_free),
                })
            }
        })
        .as_ref()
}

fn create_env_block(env: &mut LPVOID, tok: HANDLE) -> bool {
    let Some(api) = userenv_api() else {
        return false;
    };
    // SAFETY: `api.create_env` is validated `CreateEnvironmentBlock`, `tok` is a valid token handle.
    unsafe { (api.create_env)(env, tok, 0) != 0 }
}

fn destroy_env_block(env: LPVOID) {
    if env.is_null() {
        return;
    }
    if let Some(api) = userenv_api() {
        // SAFETY: `env` was allocated by `CreateEnvironmentBlock`.
        unsafe {
            let _ = (api.destroy_env)(env);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a valid owned Win32 kernel handle.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct OwnedModule(HANDLE);
impl Drop for OwnedModule {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an HMODULE loaded by `LoadLibraryExW`.
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

struct OwnedSd(PVOID);
impl Drop for OwnedSd {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
            unsafe {
                let _ = LocalFree(self.0);
            }
        }
    }
}

struct ActiveWorkerGuard;
impl Drop for ActiveWorkerGuard {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_worker_slot() -> Option<ActiveWorkerGuard> {
    let mut cur = ACTIVE_WORKERS.load(Ordering::Acquire);
    while cur < MAX_CONCURRENT_WORKERS {
        match ACTIVE_WORKERS.compare_exchange_weak(
            cur,
            cur + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return Some(ActiveWorkerGuard),
            Err(next) => cur = next,
        }
    }
    None
}

fn enable_privilege(name: &str) {
    let mut tok: HANDLE = null_mut();
    // SAFETY: Queries current process token with privilege-adjust rights; closed by `OwnedHandle`.
    let opened = unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut tok,
        )
    };
    if opened == 0 {
        return;
    }
    let _guard = OwnedHandle(tok);
    let wn = wide(name);
    let mut luid = LUID {
        LowPart: 0,
        HighPart: 0,
    };
    // SAFETY: `wn` is NUL-terminated UTF-16 and `luid` is valid output storage.
    if unsafe { LookupPrivilegeValueW(null(), wn.as_ptr(), &mut luid) } != 0 {
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: 2, // SE_PRIVILEGE_ENABLED
            }],
        };
        // SAFETY: `tok` is open with `TOKEN_ADJUST_PRIVILEGES` and `tp` is a valid `TOKEN_PRIVILEGES`.
        unsafe {
            let _ = AdjustTokenPrivileges(tok, 0, &tp, 0, null_mut(), null_mut());
        }
    }
}

fn make_sd(sddl: &str) -> Option<OwnedSd> {
    let w = wide(sddl);
    let mut sd: PVOID = null_mut();
    // SAFETY: `w` is NUL-terminated UTF-16 SDDL; returned buffer is freed by `OwnedSd` via `LocalFree`.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w.as_ptr(), 1, &mut sd, null_mut())
    };
    if ok != 0 && !sd.is_null() {
        Some(OwnedSd(sd))
    } else {
        None
    }
}

/// Safely reads the Integrity Level RID from a token with explicit size, null, and `IsValidSid` checks.
fn token_integrity_rid(tok: HANDLE) -> Option<u32> {
    let mut buf = [0u64; 32];
    let mut ret = 0u32;
    // SAFETY: `buf` is 8-byte aligned and 256 bytes long, matching `size_of_val(&buf)`.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TOKEN_INTEGRITY_LEVEL_CLASS,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut ret,
        )
    };
    if ok == 0 || (ret as usize) < std::mem::size_of::<TOKEN_MANDATORY_LABEL>() {
        return None;
    }
    // SAFETY: `ret >= size_of::<TOKEN_MANDATORY_LABEL>()` and `buf` is properly aligned.
    let sid = unsafe { (*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>())).Label.Sid };
    if sid.is_null() {
        return None;
    }
    // SAFETY: `sid` is non-null; `IsValidSid` validates structural integrity before subauthority lookup.
    if unsafe { IsValidSid(sid) } == 0 {
        return None;
    }
    // SAFETY: `IsValidSid(sid)` succeeded; pointer is checked for null before dereferencing.
    let cnt_ptr = unsafe { GetSidSubAuthorityCount(sid) };
    if cnt_ptr.is_null() {
        return None;
    }
    // SAFETY: `cnt_ptr` is non-null and points to the valid subauthority count inside `sid`.
    let cnt = unsafe { *cnt_ptr };
    if cnt == 0 {
        return None;
    }
    // SAFETY: `cnt - 1` is a valid index for `sid`; returned pointer is checked for null.
    let rid_ptr = unsafe { GetSidSubAuthority(sid, u32::from(cnt) - 1) };
    if rid_ptr.is_null() {
        return None;
    }
    // SAFETY: `rid_ptr` is non-null and points to the final RID `u32` inside `sid`.
    Some(unsafe { *rid_ptr })
}

fn token_auth_id(tok: HANDLE) -> Option<LUID> {
    // SAFETY: `TOKEN_STATISTICS` is a plain-old-data C struct.
    let mut stats: TOKEN_STATISTICS = unsafe { std::mem::zeroed() };
    let mut ret = 0u32;
    // SAFETY: `stats` has exact size `size_of::<TOKEN_STATISTICS>()`.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TOKEN_STATISTICS_CLASS,
            (&mut stats as *mut TOKEN_STATISTICS).cast(),
            std::mem::size_of::<TOKEN_STATISTICS>() as u32,
            &mut ret,
        )
    };
    if ok != 0 && (ret as usize) >= std::mem::size_of::<TOKEN_STATISTICS>() {
        Some(stats.AuthenticationId)
    } else {
        None
    }
}

fn token_is_member_of_well_known(tok: HANDLE, sid_type: u32) -> bool {
    let mut sid_buf = [0u8; 68];
    let mut cb = sid_buf.len() as u32;
    // SAFETY: `sid_buf` is 68 bytes (SECURITY_MAX_SID_SIZE) and `cb` carries its capacity.
    if unsafe { CreateWellKnownSid(sid_type, null_mut(), sid_buf.as_mut_ptr().cast(), &mut cb) }
        == 0
    {
        return false;
    }
    let mut is_mem = 0i32;
    // SAFETY: `CheckTokenMembership` accepts impersonation tokens directly.
    if unsafe { CheckTokenMembership(tok, sid_buf.as_mut_ptr().cast(), &mut is_mem) } != 0 {
        return is_mem != 0;
    }
    let mut imp: HANDLE = null_mut();
    // SAFETY: Duplicates primary token to an impersonation token for `CheckTokenMembership`.
    if unsafe {
        DuplicateTokenEx(
            tok,
            TOKEN_QUERY,
            null(),
            SECURITY_IMPERSONATION,
            TOKEN_TYPE_IMPERSONATION,
            &mut imp,
        )
    } == 0
    {
        return false;
    }
    let _imp_guard = OwnedHandle(imp);
    let mut is_mem2 = 0i32;
    // SAFETY: `imp` is a valid impersonation token and `sid_buf` contains a valid well-known SID.
    let ok2 = unsafe { CheckTokenMembership(imp, sid_buf.as_mut_ptr().cast(), &mut is_mem2) };
    ok2 != 0 && is_mem2 != 0
}

fn token_is_sandboxed(tok: HANDLE) -> bool {
    // SAFETY: `tok` is an open valid token handle.
    if unsafe { IsTokenRestricted(tok) } != 0 {
        return true;
    }
    let mut ac = 0u32;
    let mut ret = 0u32;
    // SAFETY: Queries 4-byte `TokenIsAppContainer` DWORD into `ac`.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TOKEN_IS_APPCONTAINER_CLASS,
            (&mut ac as *mut u32).cast(),
            4,
            &mut ret,
        )
    };
    ok != 0 && ac != 0
}

fn token_dword(tok: HANDLE, class: u32) -> Option<u32> {
    let mut val = 0u32;
    let mut ret = 0u32;
    // SAFETY: Queries 4-byte DWORD token information class into `val`.
    let ok = unsafe { GetTokenInformation(tok, class, (&mut val as *mut u32).cast(), 4, &mut ret) };
    (ok != 0 && ret >= 4).then_some(val)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileIdentity {
    volume_serial: u32,
    index_high: u32,
    index_low: u32,
    nt_final_path: String,
}

/// Opens `path` with `FILE_FLAG_OPEN_REPARSE_POINT`, rejects symlinks/junctions, and returns
/// its NTFS `(VolumeSerialNumber, FileIndexHigh, FileIndexLow)` plus canonical NT device path.
fn open_verified_file_identity(path: &str) -> Option<FileIdentity> {
    let w = wide(path);
    // SAFETY: Opens metadata-only handle (`access = 0`) without following reparse points.
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        return None;
    }
    let _g = OwnedHandle(h);
    // SAFETY: `BY_HANDLE_FILE_INFORMATION` is POD.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `h` is a valid file handle and `info` is valid output storage.
    if unsafe { GetFileInformationByHandle(h, &mut info) } == 0 {
        return None;
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return None;
    }
    let mut nt_buf = [0u16; 1024];
    // SAFETY: `h` is a valid file handle and `nt_buf` has capacity `nt_buf.len()`.
    let n = unsafe {
        GetFinalPathNameByHandleW(h, nt_buf.as_mut_ptr(), nt_buf.len() as u32, VOLUME_NAME_NT)
    } as usize;
    if n == 0 || n >= nt_buf.len() {
        return None;
    }
    let nt_final_path = String::from_utf16_lossy(&nt_buf[..n]);
    Some(FileIdentity {
        volume_serial: info.dwVolumeSerialNumber,
        index_high: info.nFileIndexHigh,
        index_low: info.nFileIndexLow,
        nt_final_path,
    })
}

fn resolve_system32_dir() -> String {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` has capacity 512 UTF-16 code units.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n > 0 && n < buf.len() {
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\\')
            .to_owned()
    } else {
        r"C:\Windows\System32".to_owned()
    }
}

fn resolve_system32_taskmgr() -> String {
    format!(r"{}\Taskmgr.exe", resolve_system32_dir())
}

fn resolve_windows_explorer() -> String {
    format!(r"{}\explorer.exe", resolve_windows_dir())
}

fn resolve_windows_dir() -> String {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` has capacity 512 UTF-16 code units.
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n > 0 && n < buf.len() {
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\\')
            .to_owned()
    } else {
        r"C:\Windows".to_owned()
    }
}

#[cfg(test)]
fn decode_reg_dword_nonzero(ok: bool, typ: u32, len: u32, data: u32) -> bool {
    ok && typ == REG_DWORD && len == 4 && data != 0
}

/// Verifies a SINGLE pinned client process handle (`hproc`) against `target_exe` AND binds it
/// to the pipe impersonation token (`imp_tok`) via `TokenStatistics.AuthenticationId` + `SessionId`.
fn verify_pinned_process_and_image(hproc: HANDLE, imp_tok: HANDLE, target_exe: &str) -> bool {
    // 1. Confirm the pinned process has not exited (prevents stale PID verification).
    let mut exit_code = 0u32;
    // SAFETY: `hproc` is open with `PROCESS_QUERY_LIMITED_INFORMATION`.
    if unsafe { GetExitCodeProcess(hproc, &mut exit_code) } == 0 || exit_code != STILL_ACTIVE {
        return false;
    }

    // 2. Cross-bind `hproc`'s token AuthenticationId + SessionId to the pipe impersonation token
    //    to eliminate any PID-reuse TOCTOU window between pipe write and `OpenProcess`.
    let mut proc_tok: HANDLE = null_mut();
    // SAFETY: Opens `hproc`'s primary token read-only for identity cross-binding.
    if unsafe { OpenProcessToken(hproc, TOKEN_QUERY, &mut proc_tok) } == 0 || proc_tok.is_null() {
        return false;
    }
    let _pt_guard = OwnedHandle(proc_tok);
    let Some(imp_auth) = token_auth_id(imp_tok) else {
        return false;
    };
    let Some(proc_auth) = token_auth_id(proc_tok) else {
        return false;
    };
    if imp_auth != proc_auth {
        return false;
    }
    if token_dword(imp_tok, TOKEN_SESSION_ID_CLASS) != token_dword(proc_tok, TOKEN_SESSION_ID_CLASS)
    {
        return false;
    }

    // 3. Query BOTH Win32 path AND kernel native NT device path from live `EPROCESS` image object.
    let mut win32_buf = [0u16; 1024];
    let mut win32_len = win32_buf.len() as u32;
    // SAFETY: `hproc` is valid and `win32_buf` has capacity `win32_len`.
    if unsafe { QueryFullProcessImageNameW(hproc, 0, win32_buf.as_mut_ptr(), &mut win32_len) } == 0
    {
        return false;
    }
    let live_win32 = String::from_utf16_lossy(&win32_buf[..win32_len as usize]);
    if !live_win32.eq_ignore_ascii_case(target_exe) {
        return false;
    }

    let mut nt_buf = [0u16; 1024];
    let mut nt_len = nt_buf.len() as u32;
    // SAFETY: `PROCESS_NAME_NATIVE` queries kernel's immutable `\Device\HarddiskVolumeX\...` path.
    if unsafe {
        QueryFullProcessImageNameW(hproc, PROCESS_NAME_NATIVE, nt_buf.as_mut_ptr(), &mut nt_len)
    } == 0
    {
        return false;
    }
    let live_nt = String::from_utf16_lossy(&nt_buf[..nt_len as usize]);

    // 4. Open `target_exe` (reparse-point-free) and compare canonical NT path AND NTFS FileIndex
    //    against the live image's `\\?\GLOBALROOT<live_nt>` object.
    let Some(expected) = open_verified_file_identity(target_exe) else {
        return false;
    };
    if !live_nt.eq_ignore_ascii_case(&expected.nt_final_path) {
        return false;
    }
    let global_live_path = format!(r"\\?\GLOBALROOT{live_nt}");
    let Some(live_id) = open_verified_file_identity(&global_live_path) else {
        return false;
    };
    live_id.volume_serial == expected.volume_serial
        && live_id.index_high == expected.index_high
        && live_id.index_low == expected.index_low
}

/// Overlapped `ReadFile` with strict timeout and guaranteed cancel-completion drain.
fn read_exact_with_timeout(pipe: HANDLE, buf: &mut [u8], timeout_ms: u32) -> bool {
    // SAFETY: Creates unnamed manual-reset Win32 event closed by `OwnedHandle`.
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    if ev.is_null() {
        return false;
    }
    let _ev_guard = OwnedHandle(ev);
    let mut ov = OVERLAPPED {
        Internal: 0,
        InternalHigh: 0,
        Offset: 0,
        OffsetHigh: 0,
        hEvent: ev,
    };
    let mut nread = 0u32;
    // SAFETY: `pipe` was created with `FILE_FLAG_OVERLAPPED`; `buf` and `ov` stay pinned until completion.
    let ok = unsafe {
        ReadFile(
            pipe,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut nread,
            &mut ov,
        )
    };
    if ok != 0 {
        return nread as usize == buf.len();
    }
    // SAFETY: Immediately retrieves error from `ReadFile`.
    if unsafe { GetLastError() } != ERROR_IO_PENDING {
        return false;
    }
    // SAFETY: Waits on `ev` up to `timeout_ms`.
    let wait = unsafe { WaitForSingleObject(ev, timeout_ms) };
    if wait == WAIT_OBJECT_0 {
        // SAFETY: `ov` completed; retrieves transferred byte count.
        let res = unsafe { GetOverlappedResult(pipe, &ov, &mut nread, 0) };
        res != 0 && nread as usize == buf.len()
    } else {
        // SAFETY: Timeout/error — cancel pending I/O AND wait for kernel drain before `ov`/`buf` drop!
        unsafe {
            let _ = CancelIoEx(pipe, &ov);
            let mut drained = 0u32;
            let _ = GetOverlappedResult(pipe, &ov, &mut drained, 1);
        }
        false
    }
}

/// Overlapped `WriteFile` with strict timeout and guaranteed cancel-completion drain.
fn write_all_with_timeout(pipe: HANDLE, buf: &[u8], timeout_ms: u32) {
    // SAFETY: Creates unnamed manual-reset Win32 event closed by `OwnedHandle`.
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    if ev.is_null() {
        return;
    }
    let _ev_guard = OwnedHandle(ev);
    let mut ov = OVERLAPPED {
        Internal: 0,
        InternalHigh: 0,
        Offset: 0,
        OffsetHigh: 0,
        hEvent: ev,
    };
    let mut written = 0u32;
    // SAFETY: `pipe` was created with `FILE_FLAG_OVERLAPPED`; `buf` and `ov` stay alive until drain.
    let ok = unsafe { WriteFile(pipe, buf.as_ptr(), buf.len() as u32, &mut written, &mut ov) };
    if ok != 0 {
        // Wait up to 1s for client to consume reply & close pipe (overlapped, zero DoS risk).
        let mut eof_probe = [0u8; 1];
        let _ = read_exact_with_timeout(pipe, &mut eof_probe, 1000);
        return;
    }
    // SAFETY: Immediately retrieves error from `WriteFile`.
    if unsafe { GetLastError() } != ERROR_IO_PENDING {
        return;
    }
    // SAFETY: Waits on `ev` up to `timeout_ms`.
    let wait = unsafe { WaitForSingleObject(ev, timeout_ms) };
    if wait == WAIT_OBJECT_0 {
        // SAFETY: Retrieves completion status without blocking on `FlushFileBuffers`.
        let completed = unsafe { GetOverlappedResult(pipe, &ov, &mut written, 0) };
        if completed != 0 {
            let mut eof_probe = [0u8; 1];
            let _ = read_exact_with_timeout(pipe, &mut eof_probe, 1000);
        }
    } else {
        // SAFETY: Cancels pending write and waits for kernel completion before `ov`/`buf` drop!
        unsafe {
            let _ = CancelIoEx(pipe, &ov);
            let mut drained = 0u32;
            let _ = GetOverlappedResult(pipe, &ov, &mut drained, 1);
        }
    }
}

/// Overlapped `ConnectNamedPipe` polling `STOP_FLAG` every 250ms with guaranteed cancel drain.
fn connect_pipe_overlapped(pipe: HANDLE) -> bool {
    // SAFETY: Creates unnamed manual-reset event closed by `OwnedHandle`.
    let ev = unsafe { CreateEventW(null(), 1, 0, null()) };
    if ev.is_null() {
        return false;
    }
    let _ev_guard = OwnedHandle(ev);
    let mut ov = OVERLAPPED {
        Internal: 0,
        InternalHigh: 0,
        Offset: 0,
        OffsetHigh: 0,
        hEvent: ev,
    };
    // SAFETY: `pipe` was created with `FILE_FLAG_OVERLAPPED`; `ov` stays alive until drain.
    let ok = unsafe { ConnectNamedPipe(pipe, &mut ov) };
    if ok != 0 {
        return true;
    }
    // SAFETY: Immediately retrieves error from `ConnectNamedPipe`.
    let err = unsafe { GetLastError() };
    if err == ERROR_PIPE_CONNECTED {
        return true;
    }
    if err != ERROR_IO_PENDING {
        return false;
    }
    while !STOP_FLAG.load(Ordering::Acquire) {
        // SAFETY: Polls `ev` for 250ms so service stop exits promptly without hanging.
        let wait = unsafe { WaitForSingleObject(ev, 250) };
        if wait == WAIT_OBJECT_0 {
            let mut dummy = 0u32;
            // SAFETY: Overlapped connect completed.
            return unsafe { GetOverlappedResult(pipe, &ov, &mut dummy, 0) != 0 };
        }
    }
    // SAFETY: Service stopping — cancel pending connect and drain before `ov` drops!
    unsafe {
        let _ = CancelIoEx(pipe, &ov);
        let mut dummy = 0u32;
        let _ = GetOverlappedResult(pipe, &ov, &mut dummy, 1);
    }
    false
}

fn authenticate_privileged_client(pipe: HANDLE) -> Result<u32, u32> {
    // SAFETY: Pipe message has already been read; `ImpersonateNamedPipeClient` binds client context.
    if unsafe { ImpersonateNamedPipeClient(pipe) } == 0 {
        return Err(ERROR_ACCESS_DENIED);
    }
    let auth_res = (|| -> Result<(OwnedHandle, u32), u32> {
        let mut tok: HANDLE = null_mut();
        // SAFETY: Captures impersonation token bound to the connected pipe client.
        if unsafe {
            OpenThreadToken(
                GetCurrentThread(),
                TOKEN_QUERY | TOKEN_DUPLICATE,
                1,
                &mut tok,
            )
        } == 0
            || tok.is_null()
        {
            return Err(ERROR_ACCESS_DENIED);
        }
        let tok_guard = OwnedHandle(tok);

        let imp_lvl = token_dword(tok_guard.0, TOKEN_IMPERSONATION_LEVEL_CLASS).unwrap_or(0);
        if imp_lvl < SECURITY_IMPERSONATION {
            return Err(ERROR_ACCESS_DENIED);
        }
        if token_is_sandboxed(tok_guard.0) {
            return Err(ERROR_ACCESS_DENIED);
        }
        let il = token_integrity_rid(tok_guard.0).ok_or(ERROR_ACCESS_DENIED)?;
        if il < 0x3000 {
            return Err(ERROR_ACCESS_DENIED);
        }
        let is_admin = token_is_member_of_well_known(tok_guard.0, WIN_BUILTIN_ADMINISTRATORS_SID);
        let is_sys = token_is_member_of_well_known(tok_guard.0, WIN_LOCAL_SYSTEM_SID);
        let elev = token_dword(tok_guard.0, TOKEN_ELEVATION_TYPE_CLASS).unwrap_or(0);
        let admin_elev_ok =
            is_admin && (elev == TOKEN_ELEVATION_TYPE_FULL || elev == TOKEN_ELEVATION_TYPE_DEFAULT);
        if !is_sys && !admin_elev_ok {
            return Err(ERROR_ACCESS_DENIED);
        }
        let mut pid = 0u32;
        // SAFETY: Queries kernel-verified client PID for `pipe`.
        if unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) } == 0 {
            return Err(ERROR_ACCESS_DENIED);
        }
        Ok((tok_guard, pid))
    })();
    // SAFETY: MUST always revert impersonation; abort immediately on failure.
    if unsafe { RevertToSelf() } == 0 {
        std::process::abort();
    }
    let (imp_tok, pid) = auth_res?;

    // Pin ONE single process handle and cross-bind to `imp_tok` + live System32\Taskmgr.exe image.
    // SAFETY: Opens `pid` once with minimal query rights; closed by `OwnedHandle`.
    let hproc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if hproc.is_null() {
        return Err(ERROR_ACCESS_DENIED);
    }
    let _pguard = OwnedHandle(hproc);
    if !verify_pinned_process_and_image(hproc, imp_tok.0, &resolve_system32_taskmgr()) {
        return Err(ERROR_ACCESS_DENIED);
    }
    Ok(pid)
}

fn execute_live_kernel_dump(flags: u32) -> u32 {
    type NtSystemDebugControlFn = unsafe extern "system" fn(
        cmd: u32,
        in_buf: PVOID,
        in_len: u32,
        out_buf: PVOID,
        out_len: u32,
        ret_len: *mut u32,
    ) -> i32;

    #[repr(C)]
    struct SYSDBG_LIVEDUMP_CONTROL {
        version: u32,
        bugcheck_code: u32,
        bugcheck_p1: usize,
        bugcheck_p2: usize,
        bugcheck_p3: usize,
        bugcheck_p4: usize,
        dump_file_handle: HANDLE,
        cancel_event_handle: HANDLE,
        flags: u32,
        add_pages: u32,
    }

    let ntdll_w = wide("ntdll.dll");
    // SAFETY: Loads `ntdll.dll` from System32; `OwnedModule` releases refcount on exit.
    let hmod =
        unsafe { LoadLibraryExW(ntdll_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return 126;
    }
    let _mod_guard = OwnedModule(hmod);
    // SAFETY: `hmod` is valid `ntdll.dll` and symbol name is NUL-terminated ASCII.
    let proc = unsafe { GetProcAddress(hmod, c"NtSystemDebugControl".as_ptr()) };
    if proc.is_null() {
        return 127;
    }
    // SAFETY: Function signature matches native `ntdll!NtSystemDebugControl`.
    let nt_dbg: NtSystemDebugControlFn =
        unsafe { std::mem::transmute::<PVOID, NtSystemDebugControlFn>(proc) };

    let mut ctl_flags: u32 = 0x0000_0002; // CompressMemoryPagesData
    let mut add_pages: u32 = 0;
    if (flags & LKMD_USE_DUMP_STACK) != 0 {
        ctl_flags |= 0x0000_0001; // UseDumpStorageStack
    }
    if (flags & LKMD_CAPTURE_USER_PAGES) != 0 {
        ctl_flags |= 0x0000_0004; // IncludeUserSpaceMemoryPages
    }
    if (flags & LKMD_ABORT_IF_PRESSURE) != 0 {
        ctl_flags |= 0x0000_0008; // AbortIfMemoryPressure
    }
    if (flags & LKMD_CAPTURE_HYPERVISOR) != 0 {
        add_pages |= 0x0000_0001; // HypervisorPages
    }
    if (flags & LKMD_CAPTURE_NONESSENTIAL_HV) != 0 {
        add_pages |= 0x0000_0002; // NonEssentialHypervisorPages
    }
    if (flags & LKMD_SECONDARY_DATA) != 0 {
        add_pages |= 0x0000_0008; // DumpSecondaryData
    }
    if (flags & LKMD_FULL_BIOS_MEM) != 0 {
        add_pages |= 0x0000_0010; // Full / BIOS extended pages
    }

    let win_dir = resolve_windows_dir();
    let dump_dir = format!(r"{win_dir}\LiveKernelReports");
    let _ = std::fs::create_dir_all(&dump_dir);
    let ts_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = DUMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dump_path = format!(r"{dump_dir}\S2C_Taskmgr_LKMD_{ts_ns}_{seq}.dmp");
    let wp = wide(&dump_path);
    const GENERIC_WRITE: u32 = 0x4000_0000;
    // SAFETY: `CREATE_NEW | FILE_FLAG_OPEN_REPARSE_POINT` prevents symlink/existing-file overwrite.
    let hfile = unsafe {
        CreateFileW(
            wp.as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if hfile.is_null() || hfile == INVALID_HANDLE_VALUE {
        // SAFETY: Immediately retrieves last Win32 error.
        return unsafe { GetLastError() };
    }
    let _fg = OwnedHandle(hfile);
    let mut ctl = SYSDBG_LIVEDUMP_CONTROL {
        version: 1,
        bugcheck_code: 0x161, // LIVE_SYSTEM_DUMP
        bugcheck_p1: 0,
        bugcheck_p2: 0,
        bugcheck_p3: 0,
        bugcheck_p4: 0,
        dump_file_handle: hfile,
        cancel_event_handle: null_mut(),
        flags: ctl_flags,
        add_pages,
    };
    let mut ret_len = 0u32;
    // SAFETY: `ctl` matches `SYSDBG_LIVEDUMP_CONTROL` size and holds valid `hfile`.
    let status = unsafe {
        nt_dbg(
            37,
            (&mut ctl as *mut SYSDBG_LIVEDUMP_CONTROL).cast(),
            std::mem::size_of::<SYSDBG_LIVEDUMP_CONTROL>() as u32,
            null_mut(),
            0,
            &mut ret_len,
        )
    };
    if status >= 0 { 0 } else { status as u32 }
}

fn query_system_vitals() -> (u32, u32) {
    // SAFETY: `MEMORYSTATUSEX` is POD.
    let mut ms: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: `ms.dwLength` is initialized to exact struct size.
    let _ = unsafe { GlobalMemoryStatusEx(&mut ms) };
    let used_mb = (ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys) / (1024 * 1024)) as u32;
    // SAFETY: `FILETIME` structs are POD.
    let mut i1: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `FILETIME` structs are POD.
    let mut k1: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `FILETIME` structs are POD.
    let mut u1: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: All three output pointers are valid `FILETIME` storage.
    let _ = unsafe { GetSystemTimes(&mut i1, &mut k1, &mut u1) };
    (ms.dwMemoryLoad, used_mb)
}

fn handle_privileged_client(pipe: HANDLE) {
    // CRITICAL Win32 rule: server MUST ReadFile from the named pipe BEFORE calling
    // ImpersonateNamedPipeClient, otherwise ImpersonateNamedPipeClient fails with 1368!
    let mut raw = [0u8; PrivRequest::WIRE_LEN];
    if !read_exact_with_timeout(pipe, &mut raw, PIPE_IO_TIMEOUT_MS) {
        return;
    }
    let auth = authenticate_privileged_client(pipe);
    let resp = match auth {
        Err(code) => PrivResponse {
            status: code,
            val1: 0,
            val2: 0,
        },
        Ok(_client_pid) => match PrivRequest::decode(&raw) {
            Err(_) => PrivResponse {
                status: ERROR_INVALID_PARAMETER,
                val1: 0,
                val2: 0,
            },
            Ok(req) => match req.op {
                PrivOp::Ping => PrivResponse {
                    status: 0,
                    val1: 0x3000,
                    val2: 2, // ZBID_UIACCESS
                },
                PrivOp::LiveKernelDump => PrivResponse {
                    status: execute_live_kernel_dump(req.arg1),
                    val1: 0,
                    val2: 0,
                },
                PrivOp::TerminateProcess => {
                    // SAFETY: Opens target PID with `PROCESS_TERMINATE`; closed immediately below.
                    let hp = unsafe { OpenProcess(PROCESS_TERMINATE, 0, req.arg1) };
                    let st = if hp.is_null() {
                        // SAFETY: Immediately retrieves last Win32 error.
                        unsafe { GetLastError() }
                    } else {
                        let _hp_guard = OwnedHandle(hp);
                        // SAFETY: `hp` is open with `PROCESS_TERMINATE`.
                        let ok = unsafe { TerminateProcess(hp, 1) };
                        if ok != 0 {
                            0
                        } else {
                            // SAFETY: Immediately retrieves last Win32 error.
                            unsafe { GetLastError() }
                        }
                    };
                    PrivResponse {
                        status: st,
                        val1: 0,
                        val2: 0,
                    }
                }
                PrivOp::DisconnectSession => {
                    let st = match wts_api() {
                        Some(wts) => {
                            // SAFETY: `wts.disconnect` is `WTSDisconnectSession` loaded from System32.
                            let ok = unsafe { (wts.disconnect)(null_mut(), req.arg1, 0) };
                            if ok != 0 {
                                0
                            } else {
                                // SAFETY: Immediately retrieves last Win32 error.
                                unsafe { GetLastError() }
                            }
                        }
                        None => 126,
                    };
                    PrivResponse {
                        status: st,
                        val1: 0,
                        val2: 0,
                    }
                }
                PrivOp::QueryVitals => {
                    let (mem_pct, used_mb) = query_system_vitals();
                    PrivResponse {
                        status: 0,
                        val1: mem_pct,
                        val2: used_mb,
                    }
                }
            },
        },
    };
    let out = resp.encode();
    write_all_with_timeout(pipe, &out, PIPE_IO_TIMEOUT_MS);
}

fn serve_pipe_loop(name: &'static str, sddl: &'static str, handler: fn(HANDLE)) {
    let wname = wide(name);
    let mut first_instance = true;
    while !STOP_FLAG.load(Ordering::Acquire) {
        let Some(sd) = make_sd(sddl) else {
            std::thread::sleep(std::time::Duration::from_millis(500));
            continue;
        };
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // Enforce FILE_FLAG_FIRST_PIPE_INSTANCE on initial creation to prevent pipe squatting,
        // and FILE_FLAG_OVERLAPPED so read/write timeouts prevent unprivileged 255-pipe DoS!
        let open_mode = PIPE_ACCESS_DUPLEX
            | FILE_FLAG_OVERLAPPED
            | if first_instance {
                FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                0
            };
        // SAFETY: `wname` is NUL-terminated UTF-16 and `sa` points to a valid security descriptor.
        let pipe = unsafe {
            CreateNamedPipeW(
                wname.as_ptr(),
                open_mode,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                4096,
                4096,
                PIPE_IO_TIMEOUT_MS,
                &sa,
            )
        };
        if pipe.is_null() || pipe == INVALID_HANDLE_VALUE {
            std::thread::sleep(std::time::Duration::from_millis(200));
            continue;
        }
        first_instance = false;
        let connected = connect_pipe_overlapped(pipe);
        if connected && !STOP_FLAG.load(Ordering::Acquire) {
            if let Some(worker_slot) = try_acquire_worker_slot() {
                let pipe_raw = pipe as usize;
                let spawned = std::thread::Builder::new()
                    .name("taskmgrsvc-worker".into())
                    .spawn(move || {
                        let _slot = worker_slot;
                        let h = pipe_raw as HANDLE;
                        handler(h);
                        // SAFETY: Worker owns `h` exclusively; disconnect & close on exit.
                        unsafe {
                            let _ = DisconnectNamedPipe(h);
                            let _ = CloseHandle(h);
                        }
                    });
                if spawned.is_err() {
                    // SAFETY: Thread spawn failed; close pipe handle immediately to prevent leak!
                    unsafe {
                        let _ = DisconnectNamedPipe(pipe);
                        let _ = CloseHandle(pipe);
                    }
                }
            } else {
                // SAFETY: Concurrency cap reached; shed excess client immediately.
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                    let _ = CloseHandle(pipe);
                }
            }
        } else {
            // SAFETY: Connection not established or service stopping; close pipe handle.
            unsafe {
                let _ = CloseHandle(pipe);
            }
        }
    }
}

fn ensure_stop_event() -> HANDLE {
    let existing = STOP_EVENT.load(Ordering::Acquire) as HANDLE;
    if !existing.is_null() {
        return existing;
    }
    // SAFETY: Creates an unnamed manual-reset Win32 event for 0% CPU service shutdown wakeup.
    let created = unsafe { CreateEventW(null(), 1, 0, null()) };
    if created.is_null() {
        return null_mut();
    }
    let handle =
        match STOP_EVENT.compare_exchange(0, created as isize, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => created,
            Err(winner) => {
                // SAFETY: Another thread initialized `STOP_EVENT` first; close redundant handle.
                unsafe {
                    let _ = CloseHandle(created);
                }
                winner as HANDLE
            }
        };
    if STOP_FLAG.load(Ordering::Acquire) {
        // SAFETY: `handle` is the valid process-lifetime manual-reset stop event.
        unsafe {
            let _ = SetEvent(handle);
        }
    }
    handle
}

// ============================================================================
// `s2c-shell-guardian`: <80ms 0% CPU Tier-1 Desktop Shell Self-Healing Watchdog
// ============================================================================

const SHELL_MUTEX_LOCAL: &str = r"Local\ExplorerIsShellMutex";
const SHELL_OWNER_PID_PREFIX: &str = r"Local\S2CShellOwnerPid_";
const SHELL_OWNER_PID_BARE_PREFIX: &str = "S2CShellOwnerPid_";
const STORM_WINDOW_MS: u64 = 2_000;
const STORM_MAX_CRASHES: usize = 5;
const STORM_COOLDOWN_MS: u32 = 1_000;

const STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A;
const STATUS_DLL_INIT_FAILED_LOGOFF: u32 = 0xC000_026B;
const DBG_TERMINATE_PROCESS_CODE: u32 = 0x4001_0004;

fn format_shell_owner_mutex_name(pid: u32) -> String {
    format!("{SHELL_OWNER_PID_PREFIX}{pid}")
}

fn parse_shell_owner_mutex_pid(name: &str) -> Option<u32> {
    let digits = name
        .strip_prefix(SHELL_OWNER_PID_PREFIX)
        .or_else(|| name.strip_prefix(SHELL_OWNER_PID_BARE_PREFIX))?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pid: u32 = digits.parse().ok()?;
    (pid != 0).then_some(pid)
}

fn is_valid_active_console_session(sid: u32, wts_connect_state: Option<u32>) -> bool {
    sid != 0 && sid != u32::MAX && wts_connect_state == Some(WTS_ACTIVE)
}

fn is_logoff_or_shutdown_exit_code(exit_code: u32) -> bool {
    matches!(
        exit_code,
        STATUS_CONTROL_C_EXIT | STATUS_DLL_INIT_FAILED_LOGOFF | DBG_TERMINATE_PROCESS_CODE
    )
}

fn should_relaunch_shell(
    stop_requested: bool,
    system_shutting_down: bool,
    tracked_sid: u32,
    current_console_sid: u32,
    current_connect_state: Option<u32>,
    exit_code: u32,
    user_token_valid: bool,
) -> bool {
    if stop_requested || system_shutting_down {
        return false;
    }
    if !is_valid_active_console_session(current_console_sid, current_connect_state)
        || current_console_sid != tracked_sid
    {
        return false;
    }
    if !user_token_valid {
        return false;
    }
    !is_logoff_or_shutdown_exit_code(exit_code)
}

/// Zero-allocation sliding-window circuit breaker: allows up to 5 instant `<10ms` relaunches
/// within any 2,000 ms window, and imposes a 1,000 ms cooldown if `>5` crashes occur within 2s.
#[derive(Clone, Debug)]
struct CrashStormBreaker {
    timestamps_ms: [u64; STORM_MAX_CRASHES],
    len: usize,
}

impl CrashStormBreaker {
    const fn new() -> Self {
        Self {
            timestamps_ms: [0; STORM_MAX_CRASHES],
            len: 0,
        }
    }

    fn reset(&mut self) {
        self.len = 0;
    }

    fn record_crash_and_backoff_ms(&mut self, now_ms: u64) -> u32 {
        let mut kept = [0u64; STORM_MAX_CRASHES];
        let mut n = 0usize;
        for &ts in &self.timestamps_ms[..self.len] {
            if now_ms.saturating_sub(ts) <= STORM_WINDOW_MS {
                kept[n] = ts;
                n += 1;
            }
        }
        if n >= STORM_MAX_CRASHES {
            // >5 crashes within 2 seconds: slide window and trip 1s cooldown breaker.
            kept.copy_within(1..STORM_MAX_CRASHES, 0);
            kept[STORM_MAX_CRASHES - 1] = now_ms;
            self.timestamps_ms = kept;
            self.len = STORM_MAX_CRASHES;
            STORM_COOLDOWN_MS
        } else {
            kept[n] = now_ms;
            self.timestamps_ms = kept;
            self.len = n + 1;
            0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ShellCandidateInfo {
    pid: u32,
    parent_pid: u32,
    creation_ticks_100ns: u64,
    has_owner_pid_mutex: bool,
}

/// Selects the Tier-1 desktop shell PID from verified `C:\Windows\explorer.exe` candidates:
/// 1. Priority 1: Candidate holding `Local\S2CShellOwnerPid_<pid>` (never created by `--s2c-fm-worker` or `--s2c-gpu-probe`).
/// 2. Priority 2 (fallback for pre-upgrade / single-process shell): Only when `Local\ExplorerIsShellMutex`
///    is present, excludes any child `explorer.exe` whose parent is another live `explorer.exe` in the session,
///    and selects the oldest root `explorer.exe`.
fn select_tier1_shell_pid(
    candidates: &[ShellCandidateInfo],
    has_explorer_shell_mutex: bool,
) -> Option<u32> {
    if let Some(best) = candidates
        .iter()
        .filter(|c| c.has_owner_pid_mutex)
        .min_by_key(|c| (c.creation_ticks_100ns, c.pid))
    {
        return Some(best.pid);
    }
    if !has_explorer_shell_mutex {
        return None;
    }
    candidates
        .iter()
        .filter(|c| {
            !candidates
                .iter()
                .any(|other| other.pid != c.pid && other.pid == c.parent_pid)
        })
        .min_by_key(|c| (c.creation_ticks_100ns, c.pid))
        .map(|c| c.pid)
}

struct RevertToSelfGuard;
impl Drop for RevertToSelfGuard {
    fn drop(&mut self) {
        // SAFETY: Restores LocalSystem thread identity on every exit path; fail-closed abort if impossible.
        if unsafe { RevertToSelf() } == 0 {
            std::process::abort();
        }
    }
}

fn query_wts_connect_state(sid: u32) -> Option<u32> {
    let wts = wts_api()?;
    let mut buf: PVOID = null_mut();
    let mut bytes = 0u32;
    // SAFETY: `wts.query_info` is `WTSQuerySessionInformationW` loaded from System32.
    let ok = unsafe { (wts.query_info)(null_mut(), sid, WTS_CONNECT_STATE, &mut buf, &mut bytes) };
    if ok == 0 || buf.is_null() || bytes < 4 {
        if !buf.is_null() {
            // SAFETY: Frees WTS-allocated buffer if non-null.
            unsafe { (wts.free_mem)(buf) };
        }
        return None;
    }
    // SAFETY: `bytes >= 4` and `buf` holds a 4-byte `WTS_CONNECTSTATE_CLASS`.
    let state = unsafe { *(buf as *const u32) };
    // SAFETY: `buf` was allocated by `WTSQuerySessionInformationW`.
    unsafe { (wts.free_mem)(buf) };
    Some(state)
}

fn query_wts_user_token(sid: u32) -> Option<OwnedHandle> {
    let wts = wts_api()?;
    let mut tok: HANDLE = null_mut();
    // SAFETY: `wts.query_user_token` is `WTSQueryUserToken` loaded from System32 (`SeTcbPrivilege` enabled).
    let ok = unsafe { (wts.query_user_token)(sid, &mut tok) };
    if ok != 0 && !tok.is_null() && tok != INVALID_HANDLE_VALUE {
        Some(OwnedHandle(tok))
    } else {
        None
    }
}

fn make_system_session_impersonation_token(sid: u32) -> Option<OwnedHandle> {
    let mut proc_tok: HANDLE = null_mut();
    // SAFETY: Opens TaskmgrSvc's own LocalSystem process token for duplication.
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE | TOKEN_QUERY,
            &mut proc_tok,
        )
    } == 0
        || proc_tok.is_null()
    {
        return None;
    }
    let _pt = OwnedHandle(proc_tok);
    let mut dup_prim: HANDLE = null_mut();
    // SAFETY: Duplicates LocalSystem token as a primary token so `TokenSessionId` can be set.
    if unsafe {
        DuplicateTokenEx(
            proc_tok,
            TOKEN_ALL_ACCESS,
            null(),
            SECURITY_IMPERSONATION,
            TOKEN_TYPE_PRIMARY,
            &mut dup_prim,
        )
    } == 0
        || dup_prim.is_null()
    {
        return None;
    }
    let _dp = OwnedHandle(dup_prim);
    let mut sid_val = sid;
    // SAFETY: Pins duplicated LocalSystem token to target session `sid` (`\Sessions\<sid>\BaseNamedObjects`).
    if unsafe {
        SetTokenInformation(
            dup_prim,
            TOKEN_SESSION_ID_CLASS,
            (&mut sid_val as *mut u32).cast(),
            4,
        )
    } == 0
    {
        return None;
    }
    let mut imp: HANDLE = null_mut();
    // SAFETY: Converts session-pinned LocalSystem token into an impersonation token.
    if unsafe {
        DuplicateTokenEx(
            dup_prim,
            TOKEN_ALL_ACCESS,
            null(),
            SECURITY_IMPERSONATION,
            TOKEN_TYPE_IMPERSONATION,
            &mut imp,
        )
    } == 0
        || imp.is_null()
    {
        return None;
    }
    Some(OwnedHandle(imp))
}

/// Opens a `Local\...` mutex inside session `sid` with `SYNCHRONIZE` right:
/// impersonates `user_tok` first (`RevertToSelf` guaranteed), falling back to a session-pinned
/// `LocalSystem` token if the shell ran elevated at High IL while `user_tok` is Split-Token Medium IL.
fn open_session_local_mutex(
    user_tok: HANDLE,
    sid: u32,
    local_name: &str,
) -> Result<OwnedHandle, u32> {
    let wname = wide(local_name);
    let try_with_token = |tok: HANDLE| -> Result<OwnedHandle, u32> {
        // SAFETY: Temporarily impersonates `tok` on this worker thread; immediately reverted by `_rev`.
        if unsafe { ImpersonateLoggedOnUser(tok) } == 0 {
            // SAFETY: Retrieves last Win32 error immediately.
            return Err(unsafe { GetLastError() });
        }
        let _rev = RevertToSelfGuard;
        // SAFETY: `wname` is NUL-terminated UTF-16; `Local\` resolves to `\Sessions\<sid>\BaseNamedObjects\`.
        let hm = unsafe { OpenMutexW(SYNCHRONIZE, 0, wname.as_ptr()) };
        if !hm.is_null() {
            Ok(OwnedHandle(hm))
        } else {
            // SAFETY: Retrieves last Win32 error immediately before `_rev` calls `RevertToSelf`.
            Err(unsafe { GetLastError() })
        }
    };

    match try_with_token(user_tok) {
        Ok(h) => Ok(h),
        Err(ERROR_ACCESS_DENIED) => {
            if let Some(sys_tok) = make_system_session_impersonation_token(sid) {
                try_with_token(sys_tok.0)
            } else {
                Err(ERROR_ACCESS_DENIED)
            }
        }
        Err(e) => Err(e),
    }
}

fn session_local_mutex_exists(user_tok: HANDLE, sid: u32, local_name: &str) -> bool {
    match open_session_local_mutex(user_tok, sid, local_name) {
        // Drop immediately so TaskmgrSvc NEVER holds a reference keeping the mutex alive!
        Ok(_hm) => true,
        Err(err) => err == ERROR_ACCESS_DENIED,
    }
}

/// Verifies `Local\ExplorerIsShellMutex` is released after the tracked shell process exits.
/// If abandoned (`WAIT_ABANDONED`), immediately calls `ReleaseMutex` + `CloseHandle`.
/// Returns `false` ONLY if another live process in session `sid` already owns `ExplorerIsShellMutex`.
fn ensure_shell_mutex_released_in_session(user_tok: HANDLE, sid: u32) -> bool {
    let Ok(hm) = open_session_local_mutex(user_tok, sid, SHELL_MUTEX_LOCAL) else {
        return true;
    };
    // SAFETY: `hm.0` is open with `SYNCHRONIZE`; checks ownership with a bounded 25ms timeout.
    let rc = unsafe { WaitForSingleObject(hm.0, 25) };
    match rc {
        WAIT_OBJECT_0 | WAIT_ABANDONED => {
            // SAFETY: This thread just acquired ownership (or abandoned ownership); release immediately.
            unsafe {
                let _ = ReleaseMutex(hm.0);
            }
            true
        }
        WAIT_TIMEOUT => false,
        _ => true,
    }
}

fn verify_live_process_image_in_session(
    hproc: HANDLE,
    sid: u32,
    expected_exe: &str,
    expected_id: &FileIdentity,
) -> bool {
    let mut exit_code = 0u32;
    // SAFETY: `hproc` is open with `PROCESS_QUERY_LIMITED_INFORMATION`.
    if unsafe { GetExitCodeProcess(hproc, &mut exit_code) } == 0 || exit_code != STILL_ACTIVE {
        return false;
    }
    let mut proc_tok: HANDLE = null_mut();
    // SAFETY: Queries `hproc` primary token to verify kernel `TokenSessionId == sid`.
    if unsafe { OpenProcessToken(hproc, TOKEN_QUERY, &mut proc_tok) } == 0 || proc_tok.is_null() {
        return false;
    }
    let _pt = OwnedHandle(proc_tok);
    if token_dword(proc_tok, TOKEN_SESSION_ID_CLASS) != Some(sid) {
        return false;
    }

    let mut win32_buf = [0u16; 1024];
    let mut win32_len = win32_buf.len() as u32;
    // SAFETY: Queries live Win32 image path from `EPROCESS`.
    if unsafe { QueryFullProcessImageNameW(hproc, 0, win32_buf.as_mut_ptr(), &mut win32_len) } == 0
    {
        return false;
    }
    let live_win32 = String::from_utf16_lossy(&win32_buf[..win32_len as usize]);
    if !live_win32.eq_ignore_ascii_case(expected_exe) {
        return false;
    }

    let mut nt_buf = [0u16; 1024];
    let mut nt_len = nt_buf.len() as u32;
    // SAFETY: `PROCESS_NAME_NATIVE` queries kernel native `\Device\HarddiskVolumeX\...` image path.
    if unsafe {
        QueryFullProcessImageNameW(hproc, PROCESS_NAME_NATIVE, nt_buf.as_mut_ptr(), &mut nt_len)
    } == 0
    {
        return false;
    }
    let live_nt = String::from_utf16_lossy(&nt_buf[..nt_len as usize]);
    if !live_nt.eq_ignore_ascii_case(&expected_id.nt_final_path) {
        return false;
    }
    let global_live_path = format!(r"\\?\GLOBALROOT{live_nt}");
    let Some(live_id) = open_verified_file_identity(&global_live_path) else {
        return false;
    };
    live_id.volume_serial == expected_id.volume_serial
        && live_id.index_high == expected_id.index_high
        && live_id.index_low == expected_id.index_low
}

fn process_creation_ticks(hproc: HANDLE) -> u64 {
    // SAFETY: `FILETIME` structs are POD.
    let mut creation: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `FILETIME` structs are POD.
    let mut exit_ft: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `FILETIME` structs are POD.
    let mut kernel_ft: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `FILETIME` structs are POD.
    let mut user_ft: FILETIME = unsafe { std::mem::zeroed() };
    // SAFETY: `hproc` has `PROCESS_QUERY_LIMITED_INFORMATION`.
    if unsafe {
        GetProcessTimes(
            hproc,
            &mut creation,
            &mut exit_ft,
            &mut kernel_ft,
            &mut user_ft,
        )
    } != 0
    {
        (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime)
    } else {
        u64::MAX
    }
}

/// Discovers and opens `(shell_pid, OwnedHandle)` for the Tier-1 desktop shell in active session `sid`.
/// Returns `None` if `userinit.exe` has not yet launched the desktop shell (preventing OOBE/pre-login races).
fn discover_tier1_shell_in_session(
    sid: u32,
    user_tok: HANDLE,
    stop_event: HANDLE,
) -> Option<(u32, OwnedHandle)> {
    let has_shell_mutex = session_local_mutex_exists(user_tok, sid, SHELL_MUTEX_LOCAL);
    let explorer_exe = resolve_windows_explorer();
    let expected_id = open_verified_file_identity(&explorer_exe)?;

    // SAFETY: Captures point-in-time process table snapshot; closed by `OwnedHandle`.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap == INVALID_HANDLE_VALUE {
        return None;
    }
    let _snap_guard = OwnedHandle(snap);

    // SAFETY: `PROCESSENTRY32W` is POD; `dwSize` is initialized before `Process32FirstW`.
    let mut pe: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: `snap` is a valid snapshot handle and `pe.dwSize` matches struct size.
    if unsafe { Process32FirstW(snap, &mut pe) } == 0 {
        return None;
    }

    let mut handles: Vec<(u32, OwnedHandle)> = Vec::new();
    let mut infos: Vec<ShellCandidateInfo> = Vec::new();

    loop {
        let pid = pe.th32ProcessID;
        let parent_pid = pe.th32ParentProcessID;
        if pid > 4 {
            let mut psid = 0u32;
            // SAFETY: Fast kernel session-ID lookup before opening process handle.
            if unsafe { ProcessIdToSessionId(pid, &mut psid) } != 0 && psid == sid {
                let nul_pos = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let exe_name = String::from_utf16_lossy(&pe.szExeFile[..nul_pos]);
                if exe_name.eq_ignore_ascii_case("explorer.exe") {
                    // SAFETY: Opens candidate with exact `SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION` rights.
                    let hp = unsafe {
                        OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)
                    };
                    if !hp.is_null() {
                        let hp_guard = OwnedHandle(hp);
                        if verify_live_process_image_in_session(
                            hp_guard.0,
                            sid,
                            &explorer_exe,
                            &expected_id,
                        ) {
                            let owner_mtx = format_shell_owner_mutex_name(pid);
                            let has_owner = parse_shell_owner_mutex_pid(&owner_mtx) == Some(pid)
                                && session_local_mutex_exists(user_tok, sid, &owner_mtx);
                            let ctime = process_creation_ticks(hp_guard.0);
                            infos.push(ShellCandidateInfo {
                                pid,
                                parent_pid,
                                creation_ticks_100ns: ctime,
                                has_owner_pid_mutex: has_owner,
                            });
                            handles.push((pid, hp_guard));
                        }
                    }
                }
            }
        }
        // SAFETY: Advances to next process entry in `snap`.
        if unsafe { Process32NextW(snap, &mut pe) } == 0 {
            break;
        }
    }

    let chosen_pid = select_tier1_shell_pid(&infos, has_shell_mutex)?;
    let used_owner_mutex = infos
        .iter()
        .any(|c| c.pid == chosen_pid && c.has_owner_pid_mutex);
    let (_, chosen_handle) = handles.into_iter().find(|(pid, _)| *pid == chosen_pid)?;

    // Fallback anti-probe guard: if matched without `Local\S2CShellOwnerPid_<pid>`, confirm the process
    // is a persistent shell (not a transient ~20ms `--s2c-gpu-probe`) before locking onto it.
    if !used_owner_mutex {
        let wait_objs = [stop_event, chosen_handle.0];
        // SAFETY: Both handles are valid synchronization objects; 120ms wait consumes 0% CPU.
        let rc = unsafe { WaitForMultipleObjects(2, wait_objs.as_ptr(), 0, 120) };
        if rc != WAIT_TIMEOUT {
            return None;
        }
        if !session_local_mutex_exists(user_tok, sid, SHELL_MUTEX_LOCAL) {
            return None;
        }
    }

    Some((chosen_pid, chosen_handle))
}

/// Launches `C:\Windows\explorer.exe` in session `sid` (`WinSta0\Default`) in `<10ms` and returns
/// `(new_pid, OwnedHandle(pi.hProcess))` ready for immediate `WaitForMultipleObjects` re-binding.
fn relaunch_tier1_shell_as_user(user_tok: HANDLE) -> Option<(u32, OwnedHandle)> {
    let mut primary: HANDLE = null_mut();
    // SAFETY: Duplicates verified interactive session token into a primary token for `CreateProcessAsUserW`.
    if unsafe {
        DuplicateTokenEx(
            user_tok,
            TOKEN_ALL_ACCESS,
            null(),
            SECURITY_IMPERSONATION,
            TOKEN_TYPE_PRIMARY,
            &mut primary,
        )
    } == 0
        || primary.is_null()
    {
        return None;
    }
    let _prim_guard = OwnedHandle(primary);

    let mut env_blk: LPVOID = null_mut();
    let has_env = create_env_block(&mut env_blk, primary);

    let explorer_exe = resolve_windows_explorer();
    let sys32_dir = resolve_system32_dir();
    let app_w = wide(&explorer_exe);
    let cwd_w = wide(&sys32_dir);
    let mut desk_w = wide(r"WinSta0\Default");

    // SAFETY: `STARTUPINFOW` and `PROCESS_INFORMATION` are POD C structs.
    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.lpDesktop = desk_w.as_mut_ptr();
    // SAFETY: `PROCESS_INFORMATION` is POD.
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let create_flags = ABOVE_NORMAL_PRIORITY_CLASS
        | if has_env {
            CREATE_UNICODE_ENVIRONMENT
        } else {
            0
        };
    // SAFETY: `primary` is a valid primary user token; `app_w`, `cwd_w`, and `desk_w` are NUL-terminated.
    let ok = unsafe {
        CreateProcessAsUserW(
            primary,
            app_w.as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            0,
            create_flags,
            if has_env { env_blk } else { null_mut() },
            cwd_w.as_ptr(),
            &si,
            &mut pi,
        )
    };
    if has_env {
        destroy_env_block(env_blk);
    }
    if ok == 0 || pi.hProcess.is_null() {
        if !pi.hThread.is_null() {
            // SAFETY: Defensive close if `hThread` were non-null.
            unsafe {
                let _ = CloseHandle(pi.hThread);
            }
        }
        return None;
    }
    if !pi.hThread.is_null() {
        // SAFETY: Closes primary thread handle; `pi.hProcess` is retained by `OwnedHandle` for 0% CPU wait.
        unsafe {
            let _ = CloseHandle(pi.hThread);
        }
    }
    Some((pi.dwProcessId, OwnedHandle(pi.hProcess)))
}

fn wait_stop_or_backoff(stop_event: HANDLE, ms: u32) -> bool {
    if STOP_FLAG.load(Ordering::Acquire) || SHUTDOWN_FLAG.load(Ordering::Acquire) {
        return true;
    }
    if stop_event.is_null() {
        std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
        return STOP_FLAG.load(Ordering::Acquire) || SHUTDOWN_FLAG.load(Ordering::Acquire);
    }
    // SAFETY: `stop_event` is a valid process-lifetime manual-reset event handle.
    let rc = unsafe { WaitForSingleObject(stop_event, ms) };
    rc == WAIT_OBJECT_0
        || STOP_FLAG.load(Ordering::Acquire)
        || SHUTDOWN_FLAG.load(Ordering::Acquire)
}

fn run_shell_guardian_loop(stop_event: HANDLE) {
    if stop_event.is_null() {
        return;
    }
    let mut breaker = CrashStormBreaker::new();
    let mut last_sid: u32 = u32::MAX;

    while !STOP_FLAG.load(Ordering::Acquire) && !SHUTDOWN_FLAG.load(Ordering::Acquire) {
        // SAFETY: Win32 query returning active console session ID or `0xFFFF_FFFF`.
        let sid = unsafe { WTSGetActiveConsoleSessionId() };
        let cstate = if sid != 0 && sid != u32::MAX {
            query_wts_connect_state(sid)
        } else {
            None
        };
        if !is_valid_active_console_session(sid, cstate) {
            if wait_stop_or_backoff(stop_event, 500) {
                break;
            }
            continue;
        }
        let Some(init_user_tok) = query_wts_user_token(sid) else {
            if wait_stop_or_backoff(stop_event, 500) {
                break;
            }
            continue;
        };

        if sid != last_sid {
            breaker.reset();
            last_sid = sid;
        }

        // Wait gently until `userinit.exe` launches the initial desktop shell (`Local\ExplorerIsShellMutex`).
        let Some((_initial_pid, mut shell_proc)) =
            discover_tier1_shell_in_session(sid, init_user_tok.0, stop_event)
        else {
            drop(init_user_tok);
            if wait_stop_or_backoff(stop_event, 250) {
                break;
            }
            continue;
        };
        drop(init_user_tok);

        // 0.00% CPU infinite block on `[stop_event, shell_proc]` + `<10ms` instant self-healing loop!
        loop {
            let wait_handles = [stop_event, shell_proc.0];
            // SAFETY: Both `stop_event` and `shell_proc.0` hold `SYNCHRONIZE` access rights.
            let wait_rc = unsafe { WaitForMultipleObjects(2, wait_handles.as_ptr(), 0, INFINITE) };
            if wait_rc != WAIT_OBJECT_0 + 1 {
                // `stop_event` signaled (WAIT_OBJECT_0) or unexpected handle failure.
                break;
            }

            let mut exit_code = 1u32;
            // SAFETY: `shell_proc.0` has `PROCESS_QUERY_LIMITED_INFORMATION`.
            let _ = unsafe { GetExitCodeProcess(shell_proc.0, &mut exit_code) };
            // Drop dead process handle immediately before mutex check / relaunch.
            drop(shell_proc);

            let stop_req =
                STOP_FLAG.load(Ordering::Acquire) || SHUTDOWN_FLAG.load(Ordering::Acquire);
            // SAFETY: Read-only Win32 shutdown metric query.
            let sys_shutting_down = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
            // SAFETY: Re-verifies active console session ID after shell exit.
            let cur_sid = unsafe { WTSGetActiveConsoleSessionId() };
            let cur_state = if cur_sid == sid {
                query_wts_connect_state(cur_sid)
            } else {
                None
            };
            let live_user_tok = if cur_sid == sid && cur_state == Some(WTS_ACTIVE) {
                query_wts_user_token(sid)
            } else {
                None
            };

            if !should_relaunch_shell(
                stop_req,
                sys_shutting_down,
                sid,
                cur_sid,
                cur_state,
                exit_code,
                live_user_tok.is_some(),
            ) {
                break;
            }
            let Some(user_tok) = live_user_tok else {
                break;
            };

            // Sliding-window storm breaker: 0ms for <=5 crashes/2s; 1s backoff if >5 crashes/2s.
            // SAFETY: Monotonic 64-bit millisecond tick counter.
            let now_ms = unsafe { GetTickCount64() };
            let backoff_ms = breaker.record_crash_and_backoff_ms(now_ms);
            if backoff_ms > 0 && wait_stop_or_backoff(stop_event, backoff_ms) {
                return;
            }

            // Confirm `Local\ExplorerIsShellMutex` is released (releases if `WAIT_ABANDONED`);
            // if another live explorer already acquired it, re-discover instead of double-spawning.
            if !ensure_shell_mutex_released_in_session(user_tok.0, sid) {
                break;
            }

            // `<10ms` instant relaunch and seamless `pi.hProcess` re-bind into next `INFINITE` wait!
            if let Some((_new_pid, new_proc)) = relaunch_tier1_shell_as_user(user_tok.0) {
                shell_proc = new_proc;
            } else {
                let _ = wait_stop_or_backoff(stop_event, 250);
                break;
            }
        }
    }
}

fn run_servers() {
    let stop_event = ensure_stop_event();
    enable_privilege("SeDebugPrivilege");
    enable_privilege("SeTcbPrivilege");
    enable_privilege("SeAssignPrimaryTokenPrivilege");
    enable_privilege("SeIncreaseQuotaPrivilege");

    let stop_ev_raw = stop_event as usize;
    let t_guard = std::thread::Builder::new()
        .name("s2c-shell-guardian".into())
        .spawn(move || {
            run_shell_guardian_loop(stop_ev_raw as HANDLE);
        });

    // Maintenance requires a high integrity administrator or SYSTEM.
    let t_priv = std::thread::Builder::new()
        .name("pipe-privileged".into())
        .spawn(|| {
            serve_pipe_loop(
                PIPE_TASKMGR_PRIVILEGED,
                "D:P(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NW;;;HI)",
                handle_privileged_client,
            );
        });

    if let Ok(t) = t_priv {
        let _ = t.join();
    }
    if let Ok(t) = t_guard {
        let _ = t.join();
    }
}

fn report_status(handle: HANDLE, state: u32, exit_code: u32) {
    let st = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: exit_code,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: u32::from(state == SERVICE_START_PENDING || state == SERVICE_STOP_PENDING),
        dwWaitHint: if state == SERVICE_START_PENDING || state == SERVICE_STOP_PENDING {
            15_000
        } else {
            0
        },
    };
    // SAFETY: `handle` is the valid SCM service status handle from `RegisterServiceCtrlHandlerExW`.
    unsafe {
        let _ = SetServiceStatus(handle, &st);
    }
}

unsafe extern "system" fn svc_ctrl_handler(code: u32, _: u32, _: PVOID, _: PVOID) -> u32 {
    match code {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            if code == SERVICE_CONTROL_SHUTDOWN {
                SHUTDOWN_FLAG.store(true, Ordering::Release);
            }
            let h = SVC_STATUS_HANDLE.load(Ordering::Acquire) as HANDLE;
            report_status(h, SERVICE_STOP_PENDING, 0);
            STOP_FLAG.store(true, Ordering::Release);
            let ev = STOP_EVENT.load(Ordering::Acquire) as HANDLE;
            if !ev.is_null() {
                // SAFETY: `ev` is the process-lifetime manual-reset stop event initialized in `svc_main`.
                unsafe {
                    let _ = SetEvent(ev);
                }
            }
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => 120,
    }
}

unsafe extern "system" fn svc_main(_argc: u32, _argv: *mut *mut u16) {
    let _ = ensure_stop_event();
    let wname = wide(SERVICE_NAME);
    // SAFETY: `wname` is NUL-terminated UTF-16 and `svc_ctrl_handler` has `extern "system"` ABI.
    let handle = unsafe {
        RegisterServiceCtrlHandlerExW(wname.as_ptr(), Some(svc_ctrl_handler), null_mut())
    };
    if handle.is_null() {
        return;
    }
    SVC_STATUS_HANDLE.store(handle as isize, Ordering::Release);
    report_status(handle, SERVICE_START_PENDING, 0);
    report_status(handle, SERVICE_RUNNING, 0);
    run_servers();
    report_status(handle, SERVICE_STOPPED, 0);
}

fn main() {
    // SAFETY: Suppresses interactive OS error popups in Session 0 service context.
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    s2c_pe_runtime::anchor();
    // SAFETY: Locks dynamic DLL search order to System32 only.
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--console") {
        run_servers();
        return;
    }
    let mut name_w = wide(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name_w.as_mut_ptr(),
            lpServiceProc: Some(svc_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];
    // SAFETY: `table` is properly null-terminated and lives across `StartServiceCtrlDispatcherW`.
    unsafe {
        let _ = StartServiceCtrlDispatcherW(table.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disable_taskmgr_requires_reg_dword_and_nonzero() {
        assert!(!decode_reg_dword_nonzero(false, REG_DWORD, 4, 1));
        assert!(!decode_reg_dword_nonzero(true, REG_SZ, 4, 1));
        assert!(!decode_reg_dword_nonzero(true, REG_DWORD, 2, 1));
        assert!(!decode_reg_dword_nonzero(true, REG_DWORD, 4, 0));
        assert!(decode_reg_dword_nonzero(true, REG_DWORD, 4, 1));
        assert!(decode_reg_dword_nonzero(true, REG_DWORD, 4, 2));
        assert!(decode_reg_dword_nonzero(true, REG_DWORD, 4, 0xFFFF_FFFF));
    }

    #[test]
    fn current_process_token_integrity_and_auth_id_succeed_safely() {
        let mut tok: HANDLE = null_mut();
        // SAFETY: Read-only query on current process token.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) };
        assert_ne!(ok, 0);
        let _guard = OwnedHandle(tok);
        let rid = token_integrity_rid(tok);
        assert!(rid.is_some());
        assert!(token_auth_id(tok).is_some());
        assert!(token_integrity_rid(null_mut()).is_none());
    }

    #[test]
    fn worker_concurrency_cap_enforced_and_released() {
        let mut guards = Vec::new();
        for _ in 0..MAX_CONCURRENT_WORKERS {
            let g = try_acquire_worker_slot();
            assert!(g.is_some());
            if let Some(guard) = g {
                guards.push(guard);
            }
        }
        assert!(try_acquire_worker_slot().is_none());
        guards.pop();
        assert!(try_acquire_worker_slot().is_some());
        drop(guards);
        assert_eq!(ACTIVE_WORKERS.load(Ordering::Acquire), 0);
    }

    #[test]
    fn shell_owner_mutex_name_roundtrip_and_strict_parsing() {
        let formatted = format_shell_owner_mutex_name(4288);
        assert_eq!(formatted, r"Local\S2CShellOwnerPid_4288");
        assert_eq!(parse_shell_owner_mutex_pid(&formatted), Some(4288));
        assert_eq!(parse_shell_owner_mutex_pid("S2CShellOwnerPid_1"), Some(1));
        assert_eq!(
            parse_shell_owner_mutex_pid(r"Local\S2CShellOwnerPid_0"),
            None
        );
        assert_eq!(
            parse_shell_owner_mutex_pid(r"Local\S2CShellOwnerPid_"),
            None
        );
        assert_eq!(
            parse_shell_owner_mutex_pid(r"Local\S2CShellOwnerPid_+12"),
            None
        );
        assert_eq!(
            parse_shell_owner_mutex_pid(r"Local\S2CShellOwnerPid_12abc"),
            None
        );
        assert_eq!(
            parse_shell_owner_mutex_pid(r"Local\S2CShellOwnerPid_999999999999999"),
            None
        );
        assert_eq!(parse_shell_owner_mutex_pid(SHELL_MUTEX_LOCAL), None);
    }

    #[test]
    fn session_and_relaunch_decision_matrix() {
        assert!(!is_valid_active_console_session(0, Some(WTS_ACTIVE)));
        assert!(!is_valid_active_console_session(u32::MAX, Some(WTS_ACTIVE)));
        assert!(!is_valid_active_console_session(1, None));
        assert!(!is_valid_active_console_session(1, Some(4))); // WTSDisconnected
        assert!(is_valid_active_console_session(1, Some(WTS_ACTIVE)));

        // Normal crash / taskkill (exit_code = 1 or 0xC0000005) in active session -> MUST relaunch.
        assert!(should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            1,
            true
        ));
        assert!(should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            0xC000_0005,
            true
        ));
        // TerminateProcess(h, 0) while session is still active & user token valid -> MUST relaunch.
        assert!(should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            0,
            true
        ));

        // Service stopping, OS shutting down, session switched/disconnected, logoff exit codes, or invalid token -> NO relaunch.
        assert!(!should_relaunch_shell(
            true,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            1,
            true
        ));
        assert!(!should_relaunch_shell(
            false,
            true,
            1,
            1,
            Some(WTS_ACTIVE),
            1,
            true
        ));
        assert!(!should_relaunch_shell(
            false,
            false,
            1,
            2,
            Some(WTS_ACTIVE),
            1,
            true
        ));
        assert!(!should_relaunch_shell(false, false, 1, 1, Some(4), 1, true));
        assert!(!should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            1,
            false
        ));
        assert!(!should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            STATUS_DLL_INIT_FAILED_LOGOFF,
            true
        ));
        assert!(!should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            STATUS_CONTROL_C_EXIT,
            true
        ));
        assert!(!should_relaunch_shell(
            false,
            false,
            1,
            1,
            Some(WTS_ACTIVE),
            DBG_TERMINATE_PROCESS_CODE,
            true
        ));
    }

    #[test]
    fn crash_storm_breaker_allows_five_instant_heals_then_trips_one_second_backoff() {
        let mut breaker = CrashStormBreaker::new();
        // 5 crashes within 200ms -> 0ms backoff (<10ms instant recovery).
        for i in 0..5 {
            assert_eq!(breaker.record_crash_and_backoff_ms(1_000 + i * 20), 0);
        }
        // 6th crash within 2,000ms (>5 crashes in 2s) -> 1,000ms backoff!
        assert_eq!(
            breaker.record_crash_and_backoff_ms(1_150),
            STORM_COOLDOWN_MS
        );
        // Continuing crash storm 1s later is still >5 in 2,000ms -> stays throttled at 1,000ms.
        assert_eq!(
            breaker.record_crash_and_backoff_ms(2_160),
            STORM_COOLDOWN_MS
        );
        // Once quiet for >2,000ms, window ages out and next single crash heals in 0ms!
        assert_eq!(breaker.record_crash_and_backoff_ms(5_000), 0);
    }

    #[test]
    fn tier1_shell_candidate_selection_distinguishes_workers_and_gpu_probes() {
        // Priority 1: `Local\S2CShellOwnerPid_<pid>` always beats older/child `--s2c-fm-worker` and `--s2c-gpu-probe`.
        let candidates = [
            ShellCandidateInfo {
                pid: 2200,
                parent_pid: 800,
                creation_ticks_100ns: 100,
                has_owner_pid_mutex: false, // orphaned worker
            },
            ShellCandidateInfo {
                pid: 3100,
                parent_pid: 900,
                creation_ticks_100ns: 200,
                has_owner_pid_mutex: true, // Tier-1 desktop shell
            },
            ShellCandidateInfo {
                pid: 3150,
                parent_pid: 3100,
                creation_ticks_100ns: 210,
                has_owner_pid_mutex: false, // `--s2c-fm-worker` or `--s2c-gpu-probe`
            },
        ];
        assert_eq!(select_tier1_shell_pid(&candidates, true), Some(3100));
        assert_eq!(select_tier1_shell_pid(&candidates, false), Some(3100));

        // Priority 2 fallback: without `S2CShellOwnerPid_<pid>`, requires `ExplorerIsShellMutex`
        // and excludes child `explorer.exe` (`parent_pid == 1500`).
        let legacy = [
            ShellCandidateInfo {
                pid: 1580,
                parent_pid: 1500,
                creation_ticks_100ns: 550,
                has_owner_pid_mutex: false,
            },
            ShellCandidateInfo {
                pid: 1500,
                parent_pid: 920,
                creation_ticks_100ns: 500,
                has_owner_pid_mutex: false,
            },
        ];
        assert_eq!(select_tier1_shell_pid(&legacy, false), None);
        assert_eq!(select_tier1_shell_pid(&legacy, true), Some(1500));
    }

    #[test]
    fn toolhelp_process_snapshot_abi_and_live_iteration_succeed() {
        assert_eq!(std::mem::size_of::<PROCESSENTRY32W>(), 568);
        // SAFETY: Read-only Toolhelp process snapshot on current host.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        assert!(!snap.is_null() && snap != INVALID_HANDLE_VALUE);
        let _g = OwnedHandle(snap);
        // SAFETY: `PROCESSENTRY32W` is POD and `dwSize` is set before `Process32FirstW`.
        let mut pe: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        // SAFETY: Valid snapshot handle and sized `PROCESSENTRY32W`.
        let ok = unsafe { Process32FirstW(snap, &mut pe) };
        assert_ne!(ok, 0);
    }
}
