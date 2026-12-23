//! Wait Chain Traversal (WCT), Build 26100+ AgenticAppContainer detection, and S2C v3
//! PowerThrottlingOff / CrashDumpEnabled runtime policy telemetry.

#![cfg(windows)]
#![allow(
    non_snake_case,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    reason = "Win32 types and functions keep the names of the Windows SDK headers"
)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type HANDLE = *mut c_void;
type HKEY = *mut c_void;

const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002usize as HKEY;
const KEY_READ: u32 = 0x20019;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WctNodeSummary {
    pub object_type: u32,
    pub object_status: u32,
    pub process_id: u32,
    pub thread_id: u32,
}

#[repr(C)]
struct WAITCHAIN_NODE_INFO_RAW {
    object_type: u32,
    object_status: u32,
    union_bytes: [u8; 272],
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenThreadWaitChainSession(flags: u32, callback: *const c_void) -> HANDLE;
    fn CloseThreadWaitChainSession(session: HANDLE);
    fn GetThreadWaitChain(
        session: HANDLE,
        ctx: usize,
        flags: u32,
        thread_id: u32,
        node_count: *mut u32,
        nodes: *mut WAITCHAIN_NODE_INFO_RAW,
        is_cycle: *mut i32,
    ) -> i32;
    fn RegOpenKeyExW(hkey: HKEY, sub: *const u16, opts: u32, sam: u32, out: *mut HKEY) -> i32;
    fn RegQueryValueExW(
        hkey: HKEY,
        name: *const u16,
        reserved: *const u32,
        typ: *mut u32,
        data: *mut u8,
        len: *mut u32,
    ) -> i32;
    fn RegCloseKey(hkey: HKEY) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, hfile: HANDLE, flags: u32) -> HANDLE;
    fn GetProcAddress(hmod: HANDLE, name: *const i8) -> *const c_void;
    fn FreeLibrary(hmod: HANDLE) -> i32;
    fn LocalFree(p: *mut c_void) -> *mut c_void;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Queries the Wait Chain Traversal (WCT) tree for a target thread ID.
/// Returns `(is_deadlock_cycle, nodes)`.
pub fn query_thread_wait_chain(thread_id: u32) -> Option<(bool, Vec<WctNodeSummary>)> {
    let sess = unsafe { OpenThreadWaitChainSession(0, null()) };
    if sess.is_null() {
        return None;
    }
    let mut count = 16u32;
    let mut raw: [WAITCHAIN_NODE_INFO_RAW; 16] = unsafe { std::mem::zeroed() };
    let mut is_cycle = 0i32;
    let ok = unsafe {
        GetThreadWaitChain(
            sess,
            0,
            0x7, // WCT_OUT_OF_PROC_COM | WCT_OUT_OF_PROC_CS | WCT_OUT_OF_PROC_ALL
            thread_id,
            &mut count,
            raw.as_mut_ptr(),
            &mut is_cycle,
        )
    };
    unsafe { CloseThreadWaitChainSession(sess) };
    if ok == 0 {
        return None;
    }
    let n = (count as usize).min(16);
    let mut out = Vec::with_capacity(n);
    for item in &raw[..n] {
        // WctThreadType == 8: ProcessId @ offset 0, ThreadId @ offset 4 inside union
        let (pid, tid) = if item.object_type == 8 {
            (
                u32::from_le_bytes([
                    item.union_bytes[0],
                    item.union_bytes[1],
                    item.union_bytes[2],
                    item.union_bytes[3],
                ]),
                u32::from_le_bytes([
                    item.union_bytes[4],
                    item.union_bytes[5],
                    item.union_bytes[6],
                    item.union_bytes[7],
                ]),
            )
        } else {
            (0, 0)
        };
        out.push(WctNodeSummary {
            object_type: item.object_type,
            object_status: item.object_status,
            process_id: pid,
            thread_id: tid,
        });
    }
    Some((is_cycle != 0, out))
}

/// Checks if Windows 11 `AgenticAppContainer` capability SID API is supported on this OS.
pub fn supports_agentic_app_container() -> bool {
    type DeriveFn = unsafe extern "system" fn(
        cap_name: *const u16,
        cap_group_sids: *mut *mut *mut c_void,
        cap_group_count: *mut u32,
        cap_sids: *mut *mut *mut c_void,
        cap_count: *mut u32,
    ) -> i32;
    let dll = wide("kernelbase.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return false;
    }
    let proc = unsafe { GetProcAddress(hmod, c"DeriveCapabilitySidsFromName".as_ptr()) };
    if proc.is_null() {
        unsafe { FreeLibrary(hmod) };
        return false;
    }
    let derive: DeriveFn = unsafe { std::mem::transmute(proc) };
    let cap = wide("AgenticAppContainer");
    let mut grp: *mut *mut c_void = null_mut();
    let mut grp_cnt = 0u32;
    let mut sids: *mut *mut c_void = null_mut();
    let mut sid_cnt = 0u32;
    let ok = unsafe {
        derive(
            cap.as_ptr(),
            &mut grp,
            &mut grp_cnt,
            &mut sids,
            &mut sid_cnt,
        )
    };
    if ok != 0 {
        unsafe {
            for i in 0..grp_cnt as usize {
                LocalFree(*grp.add(i));
            }
            if !grp.is_null() {
                LocalFree(grp.cast());
            }
            for i in 0..sid_cnt as usize {
                LocalFree(*sids.add(i));
            }
            if !sids.is_null() {
                LocalFree(sids.cast());
            }
        }
    }
    unsafe { FreeLibrary(hmod) };
    ok != 0
}

fn read_hklm_dword(subkey: &str, value_name: &str) -> Option<u32> {
    let sub = wide(subkey);
    let val = wide(value_name);
    let mut hk: HKEY = null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, KEY_READ, &mut hk) } != 0 {
        return None;
    }
    let mut data = 0u32;
    let mut len = 4u32;
    let mut typ = 0u32;
    let ok = unsafe {
        RegQueryValueExW(
            hk,
            val.as_ptr(),
            null(),
            &mut typ,
            (&mut data as *mut u32).cast(),
            &mut len,
        )
    } == 0;
    unsafe { RegCloseKey(hk) };
    ok.then_some(data)
}

/// True when S2C v3 global `PowerThrottlingOff = 1` disables EcoQoS efficiency mode.
pub fn is_power_throttling_globally_disabled() -> bool {
    read_hklm_dword(
        r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling",
        "PowerThrottlingOff",
    ) == Some(1)
}

/// Reads `CrashDumpEnabled` (`0` = disabled in S2C v3 extreme optimization).
pub fn crash_dump_enabled_mode() -> u32 {
    read_hklm_dword(
        r"SYSTEM\CurrentControlSet\Control\CrashControl",
        "CrashDumpEnabled",
    )
    .unwrap_or(0)
}
