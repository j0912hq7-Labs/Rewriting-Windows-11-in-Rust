//! Out-of-Process STA COM Shell Extension Sandbox (`rex-ext-host.exe`).
//!
//! Security & Reliability Invariants:
//! 1. `HIGH_ENTROPY_VA = NO` (set in `build.rs`) for legacy Shell Extension DLL compatibility.
//! 2. `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` — zero CWD DLL hijacking.
//! 3. Dual Blocked-CLSID Defense: rejects all 16 `S2C_BLOCKED_SHELL_EXT_CLSIDS` AND live
//!    `HKLM`/`HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked`.
//! 4. Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) with **500 ms hard timeout**
//!    (`TerminateJobObject`) kills hanging extension trees cleanly.
//! 5. Per-CLSID **2-crash 0 ms circuit breaker** (`ExtensionBreaker`) quarantines faulty DLLs.

#![allow(clippy::upper_case_acronyms)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use s2c_ipc_contract::{S2C_BLOCKED_SHELL_EXT_CLSIDS, is_builtin_blocked_clsid as is_blocked_shell_ext};

pub const EXT_HOST_TIMEOUT_MS: u64 = 500;
const WORKER_SOFT_BUDGET_MS: u64 = 360;
const CIRCUIT_FAULT_THRESHOLD: u32 = 2;
const CIRCUIT_QUARANTINE_SECS: u64 = 300;
const MAX_MENU_ITEMS_PER_HANDLER: usize = 32;
const ID_CMD_FIRST: u32 = 1;
const ID_CMD_LAST: u32 = 0x7FFF;

type HANDLE = *mut c_void;
type HKEY = *mut c_void;
type HMENU = *mut c_void;
type HWND = *mut c_void;

const HKEY_CLASSES_ROOT: HKEY = 0x8000_0000usize as HKEY;
const HKEY_CURRENT_USER: HKEY = 0x8000_0001usize as HKEY;
const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002usize as HKEY;
const KEY_READ: u32 = 0x20019;
const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const ERROR_SUCCESS: i32 = 0;
const ERROR_NO_MORE_ITEMS: i32 = 259;

const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;
const CMF_NORMAL: u32 = 0x0;
#[cfg(test)]
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
const CP_ACP: u32 = 0;
const MAX_NUMERIC_VERB_U32: u32 = 0xFFFF;
const SW_SHOWNORMAL: i32 = 1;

const MIIM_STATE: u32 = 0x0000_0001;
const MIIM_ID: u32 = 0x0000_0002;
const MIIM_SUBMENU: u32 = 0x0000_0004;
const MIIM_STRING: u32 = 0x0000_0040;
const MIIM_FTYPE: u32 = 0x0000_0100;
const MFT_SEPARATOR: u32 = 0x0000_0800;
const MFS_DISABLED: u32 = 0x0000_0003;

const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const IID_ISHELLFOLDER: GUID = GUID {
    data1: 0x0002_14E6,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_IDATAOBJECT: GUID = GUID {
    data1: 0x0000_010E,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ISHELLEXTINIT: GUID = GUID {
    data1: 0x0002_14E8,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ICONTEXTMENU: GUID = GUID {
    data1: 0x0002_14E4,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ICONTEXTMENU2: GUID = GUID {
    data1: 0x0002_14F4,
    data2: 0x0000,
    data3: 0x0000,
    data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};
const IID_ICONTEXTMENU3: GUID = GUID {
    data1: 0xBCFCE0A0,
    data2: 0xEC17,
    data3: 0x11D0,
    data4: [0x8D, 0x10, 0x00, 0xA0, 0xC9, 0x0F, 0x27, 0x19],
};
const WM_INITMENUPOPUP: u32 = 0x0117;
const MAX_SUBMENU_DEPTH: usize = 4;

#[repr(C)]
#[derive(Default)]
struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct IO_COUNTERS {
    read_op: u64,
    write_op: u64,
    other_op: u64,
    read_xfer: u64,
    write_xfer: u64,
    other_xfer: u64,
}

#[repr(C)]
#[derive(Default)]
struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    basic: JOBOBJECT_BASIC_LIMIT_INFORMATION,
    io_info: IO_COUNTERS,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[repr(C)]
struct MENUITEMINFOW {
    cb_size: u32,
    f_mask: u32,
    f_type: u32,
    f_state: u32,
    w_id: u32,
    h_sub_menu: HMENU,
    hbmp_checked: HANDLE,
    hbmp_unchecked: HANDLE,
    dw_item_data: usize,
    dw_type_data: *mut u16,
    cch: u32,
    hbmp_item: HANDLE,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct CMINVOKECOMMANDINFOEX {
    cb_size: u32,
    f_mask: u32,
    hwnd: HWND,
    lp_verb: *const i8,
    lp_parameters: *const i8,
    lp_directory: *const i8,
    n_show: i32,
    dw_hot_key: u32,
    h_icon: HANDLE,
    lp_title: *const i8,
    lp_verb_w: *const u16,
    lp_parameters_w: *const u16,
    lp_directory_w: *const u16,
    lp_title_w: *const u16,
    pt_invoke: POINT,
}

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct IShellFolderVtbl {
    base: IUnknownVtbl,
    parse_display_name: usize,
    enum_objects: usize,
    bind_to_object: usize,
    bind_to_storage: usize,
    compare_ids: usize,
    create_view_object: usize,
    get_attributes_of: usize,
    get_ui_object_of: unsafe extern "system" fn(
        *mut c_void,
        HWND,
        u32,
        *const *const c_void,
        *const GUID,
        *mut u32,
        *mut *mut c_void,
    ) -> i32,
}

#[repr(C)]
struct IShellExtInitVtbl {
    base: IUnknownVtbl,
    initialize: unsafe extern "system" fn(*mut c_void, *const c_void, *mut c_void, HKEY) -> i32,
}

#[repr(C)]
struct IContextMenuVtbl {
    base: IUnknownVtbl,
    query_context_menu: unsafe extern "system" fn(*mut c_void, HMENU, u32, u32, u32, u32) -> i32,
    invoke_command: unsafe extern "system" fn(*mut c_void, *const CMINVOKECOMMANDINFOEX) -> i32,
    get_command_string: usize,
}

#[repr(C)]
struct IContextMenu2Vtbl {
    base: IContextMenuVtbl,
    handle_menu_msg: unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> i32,
}

#[repr(C)]
struct IContextMenu3Vtbl {
    base: IContextMenu2Vtbl,
    handle_menu_msg2:
        unsafe extern "system" fn(*mut c_void, u32, usize, isize, *mut isize) -> i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
    fn SetErrorMode(mode: u32) -> u32;
    fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
    fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> HANDLE;
    fn SetInformationJobObject(job: HANDLE, class: u32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: HANDLE, proc: HANDLE) -> i32;
    fn TerminateJobObject(job: HANDLE, exit_code: u32) -> i32;
    fn CloseHandle(h: HANDLE) -> i32;
    fn WideCharToMultiByte(
        code_page: u32,
        dw_flags: u32,
        lp_wide_char_str: *const u16,
        cch_wide_char: i32,
        lp_multi_byte_str: *mut u8,
        cb_multi_byte: i32,
        lp_default_char: *const i8,
        lp_used_default_char: *mut i32,
    ) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegOpenKeyExW(root: HKEY, sub: *const u16, opt: u32, sam: u32, out: *mut HKEY) -> i32;
    fn RegCloseKey(key: HKEY) -> i32;
    fn RegEnumKeyExW(
        key: HKEY,
        idx: u32,
        name: *mut u16,
        name_len: *mut u32,
        res: *mut u32,
        cls: *mut u16,
        cls_len: *mut u32,
        ft: *mut c_void,
    ) -> i32;
    fn RegQueryValueExW(
        key: HKEY,
        val: *const u16,
        res: *mut u32,
        ty: *mut u32,
        data: *mut u8,
        cb: *mut u32,
    ) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(
        rclsid: *const GUID,
        outer: *mut c_void,
        ctx: u32,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> i32;
    fn CLSIDFromString(lpsz: *const u16, pclsid: *mut GUID) -> i32;
    fn CoTaskMemFree(pv: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHParseDisplayName(
        name: *const u16,
        pbc: *mut c_void,
        ppidl: *mut *mut c_void,
        sfgao_in: u32,
        psfgao_out: *mut u32,
    ) -> i32;
    fn SHBindToParent(
        pidl: *const c_void,
        riid: *const GUID,
        ppv: *mut *mut c_void,
        ppidl_last: *mut *const c_void,
    ) -> i32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> HMENU;
    fn DestroyMenu(hmenu: HMENU) -> i32;
    fn GetMenuItemCount(hmenu: HMENU) -> i32;
    fn GetMenuItemInfoW(hmenu: HMENU, item: u32, by_pos: i32, lpmii: *mut MENUITEMINFOW) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn is_valid_clsid_braced(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 38 && b[0] == b'{' && b[37] == b'}' && b[9] == b'-' && b[14] == b'-' && b[19] == b'-' && b[24] == b'-'
}

pub fn is_clsid_blocked_dual(clsid: &str) -> bool {
    if is_blocked_shell_ext(clsid) {
        return true;
    }
    const BLOCKED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let mut hkey: HKEY = null_mut();
        let wsub = wide(BLOCKED_KEY);
        // SAFETY: NUL-terminated static key name; closed below on success.
        let rc = unsafe { RegOpenKeyExW(root, wsub.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc == ERROR_SUCCESS {
            let wval = wide(clsid);
            let mut cb = 0u32;
            // SAFETY: open registry handle + NUL-terminated value name.
            let found = unsafe {
                RegQueryValueExW(hkey, wval.as_ptr(), null_mut(), null_mut(), null_mut(), &mut cb)
            } == ERROR_SUCCESS;
            unsafe { RegCloseKey(hkey) };
            if found {
                return true;
            }
        }
    }
    false
}

#[derive(Clone, Debug, Default)]
pub struct ExtensionBreaker {
    faults: HashMap<String, (u32, Option<Instant>)>,
}

impl ExtensionBreaker {
    pub fn allow(&mut self, clsid: &str) -> bool {
        let key = clsid.to_ascii_lowercase();
        if let Some((count, opened_at)) = self.faults.get_mut(&key)
            && let Some(at) = *opened_at
        {
            if at.elapsed() < Duration::from_secs(CIRCUIT_QUARANTINE_SECS) {
                return false;
            }
            *count = 0;
            *opened_at = None;
        }
        true
    }

    pub fn record_success(&mut self, clsid: &str) {
        self.faults.remove(&clsid.to_ascii_lowercase());
    }

    pub fn record_fault(&mut self, clsid: &str) {
        let key = clsid.to_ascii_lowercase();
        let entry = self.faults.entry(key).or_insert((0, None));
        entry.0 = entry.0.saturating_add(1);
        if entry.0 >= CIRCUIT_FAULT_THRESHOLD {
            entry.1 = Some(Instant::now());
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExtMenuEntry {
    pub label: String,
    pub clsid: String,
    pub cmd_offset: u32,
}

#[derive(Clone, Debug)]
pub struct SandboxQueryResult {
    pub items: Vec<ExtMenuEntry>,
    pub elapsed_ms: u64,
    pub faulted: Option<String>,
}

/// Preserves literal `&&` -> `&`, strips single `&` mnemonic markers, and removes `\t<shortcut>`.
fn sanitize_label(raw: &str) -> String {
    let head = raw.split('\t').next().unwrap_or("");
    let mut out = String::with_capacity(head.len());
    let mut chars = head.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
            // single '&' mnemonic stripped
        } else if matches!(c, '\r' | '\n' | '\t') {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Tree-structured wire output for cascading submenus (e.g., `7-Zip ▸`, `TortoiseGit ▸`).
#[derive(Clone, Debug)]
enum WireNode {
    Item(ExtMenuEntry),
    Separator,
    Submenu { label: String, children: Vec<WireNode> },
}

fn emit_wire_nodes(nodes: &[WireNode], out: &mut impl Write) {
    for node in nodes {
        match node {
            WireNode::Item(e) => {
                let _ = writeln!(out, "{}", encode_entry(e));
            }
            WireNode::Separator => {
                let _ = writeln!(out, "SEP");
            }
            WireNode::Submenu { label, children } => {
                let clean = sanitize_label(label);
                if !clean.is_empty() && !children.is_empty() {
                    let _ = writeln!(out, "SUB_START\t{clean}");
                    emit_wire_nodes(children, out);
                    let _ = writeln!(out, "SUB_END");
                }
            }
        }
    }
}

unsafe fn forward_init_popup(icm: *mut c_void, submenu: HMENU, pos: u32) {
    if let Some(cm3) = unsafe { com_qi(icm, &IID_ICONTEXTMENU3) } {
        let vtbl = unsafe { *(cm3 as *const *const IContextMenu3Vtbl) };
        if !vtbl.is_null() {
            let mut res = 0isize;
            let _ = unsafe {
                ((*vtbl).handle_menu_msg2)(
                    cm3,
                    WM_INITMENUPOPUP,
                    submenu as usize,
                    pos as isize,
                    &mut res,
                )
            };
        }
        unsafe { com_release(cm3) };
        return;
    }
    if let Some(cm2) = unsafe { com_qi(icm, &IID_ICONTEXTMENU2) } {
        let vtbl = unsafe { *(cm2 as *const *const IContextMenu2Vtbl) };
        if !vtbl.is_null() {
            let _ = unsafe {
                ((*vtbl).handle_menu_msg)(cm2, WM_INITMENUPOPUP, submenu as usize, pos as isize)
            };
        }
        unsafe { com_release(cm2) };
    }
}

unsafe fn read_hmenu_tree(
    icm: *mut c_void,
    hmenu: HMENU,
    clsid: &str,
    depth: usize,
    budget: &mut usize,
) -> Vec<WireNode> {
    let mut nodes = Vec::new();
    let count = unsafe { GetMenuItemCount(hmenu) }.max(0) as u32;
    for pos in 0..count {
        if *budget == 0 {
            break;
        }
        let mut text_buf = [0u16; 256];
        let mut mii = MENUITEMINFOW {
            cb_size: std::mem::size_of::<MENUITEMINFOW>() as u32,
            f_mask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU,
            f_type: 0,
            f_state: 0,
            w_id: 0,
            h_sub_menu: null_mut(),
            hbmp_checked: null_mut(),
            hbmp_unchecked: null_mut(),
            dw_item_data: 0,
            dw_type_data: text_buf.as_mut_ptr(),
            cch: text_buf.len() as u32,
            hbmp_item: null_mut(),
        };
        if unsafe { GetMenuItemInfoW(hmenu, pos, 1, &mut mii) } == 0 {
            continue;
        }
        if (mii.f_type & MFT_SEPARATOR) != 0 {
            if !nodes.is_empty() && !matches!(nodes.last(), Some(WireNode::Separator)) {
                nodes.push(WireNode::Separator);
            }
            continue;
        }
        if (mii.f_state & MFS_DISABLED) != 0 {
            continue;
        }
        let label = sanitize_label(&String::from_utf16_lossy(
            &text_buf[..(mii.cch as usize).min(text_buf.len())],
        ));
        if label.is_empty() {
            continue;
        }
        // Cascading submenu (e.g. 7-Zip ▸, TortoiseGit ▸): notify extension & recurse!
        if !mii.h_sub_menu.is_null() {
            if depth + 1 < MAX_SUBMENU_DEPTH {
                unsafe { forward_init_popup(icm, mii.h_sub_menu, pos) };
                let children = unsafe {
                    read_hmenu_tree(icm, mii.h_sub_menu, clsid, depth + 1, budget)
                };
                if !children.is_empty() {
                    nodes.push(WireNode::Submenu { label, children });
                }
            }
            continue;
        }
        if mii.w_id < ID_CMD_FIRST || mii.w_id > ID_CMD_LAST {
            continue;
        }
        *budget = budget.saturating_sub(1);
        nodes.push(WireNode::Item(ExtMenuEntry {
            label,
            clsid: clsid.to_string(),
            cmd_offset: mii.w_id - ID_CMD_FIRST,
        }));
    }
    while matches!(nodes.last(), Some(WireNode::Separator)) {
        nodes.pop();
    }
    nodes
}

fn encode_entry(e: &ExtMenuEntry) -> String {
    format!("ITEM\t{}\t{}\t{}", e.clsid, e.cmd_offset, sanitize_label(&e.label))
}

fn decode_entry(line: &str) -> Option<ExtMenuEntry> {
    let mut parts = line.splitn(4, '\t');
    if parts.next()? != "ITEM" {
        return None;
    }
    let clsid = parts.next()?.to_string();
    let cmd_offset = parts.next()?.parse::<u32>().ok()?;
    let label = parts.next()?.to_string();
    Some(ExtMenuEntry { label, clsid, cmd_offset })
}

fn read_reg_sz(root: HKEY, subkey: &str, value_name: Option<&str>) -> Option<String> {
    let mut hkey: HKEY = null_mut();
    let wsub = wide(subkey);
    if unsafe { RegOpenKeyExW(root, wsub.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return None;
    }
    let wval = value_name.map(wide);
    let val_ptr = wval.as_ref().map_or(null(), |v| v.as_ptr());
    let mut ty = 0u32;
    let mut cb = 0u32;
    let rc = unsafe { RegQueryValueExW(hkey, val_ptr, null_mut(), &mut ty, null_mut(), &mut cb) };
    if rc != ERROR_SUCCESS || (ty != REG_SZ && ty != REG_EXPAND_SZ) || cb < 2 {
        unsafe { RegCloseKey(hkey) };
        return None;
    }
    let mut buf = vec![0u16; (cb as usize / 2) + 1];
    let mut cb2 = (buf.len() * 2) as u32;
    let rc2 = unsafe {
        RegQueryValueExW(hkey, val_ptr, null_mut(), &mut ty, buf.as_mut_ptr().cast(), &mut cb2)
    };
    unsafe { RegCloseKey(hkey) };
    if rc2 != ERROR_SUCCESS {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn collect_hkcr_handlers(subkey: &str, out: &mut Vec<String>) {
    let mut hkey: HKEY = null_mut();
    let wsub = wide(subkey);
    if unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, wsub.as_ptr(), 0, KEY_READ, &mut hkey) } != ERROR_SUCCESS {
        return;
    }
    let mut idx = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                hkey,
                idx,
                name_buf.as_mut_ptr(),
                &mut name_len,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if rc == ERROR_NO_MORE_ITEMS || rc != ERROR_SUCCESS {
            break;
        }
        idx += 1;
        let entry_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        let clsid = if is_valid_clsid_braced(&entry_name) {
            Some(entry_name)
        } else {
            read_reg_sz(HKEY_CLASSES_ROOT, &format!(r"{subkey}\{entry_name}"), None)
                .map(|s| s.trim().to_string())
                .filter(|s| is_valid_clsid_braced(s))
        };
        if let Some(c) = clsid
            && !is_clsid_blocked_dual(&c)
            && !out.iter().any(|x| x.eq_ignore_ascii_case(&c))
        {
            out.push(c);
        }
    }
    unsafe { RegCloseKey(hkey) };
}

pub fn discover_unblocked_clsids(target: &str) -> Vec<String> {
    let mut out = Vec::new();
    let p = Path::new(target);
    if p.is_dir() {
        collect_hkcr_handlers(r"Directory\shellex\ContextMenuHandlers", &mut out);
        collect_hkcr_handlers(r"Folder\shellex\ContextMenuHandlers", &mut out);
        collect_hkcr_handlers(r"AllFilesystemObjects\shellex\ContextMenuHandlers", &mut out);
    } else {
        collect_hkcr_handlers(r"*\shellex\ContextMenuHandlers", &mut out);
        collect_hkcr_handlers(r"AllFilesystemObjects\shellex\ContextMenuHandlers", &mut out);
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let dot = format!(".{ext}");
            collect_hkcr_handlers(&format!(r"{dot}\shellex\ContextMenuHandlers"), &mut out);
            if let Some(prog_id) = read_reg_sz(HKEY_CLASSES_ROOT, &dot, None)
                && !prog_id.is_empty()
            {
                collect_hkcr_handlers(&format!(r"{prog_id}\shellex\ContextMenuHandlers"), &mut out);
            }
        }
    }
    out
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let vtbl = unsafe { *(obj as *const *const IUnknownVtbl) };
        if !vtbl.is_null() {
            unsafe { ((*vtbl).release)(obj) };
        }
    }
}

unsafe fn com_qi(obj: *mut c_void, iid: &GUID) -> Option<*mut c_void> {
    if obj.is_null() {
        return None;
    }
    let vtbl = unsafe { *(obj as *const *const IUnknownVtbl) };
    if vtbl.is_null() {
        return None;
    }
    let mut out = null_mut();
    let hr = unsafe { ((*vtbl).query_interface)(obj, iid, &mut out) };
    if hr >= 0 && !out.is_null() {
        Some(out)
    } else {
        None
    }
}

fn wide_dir_to_acp_nul(wide_dir: &[u16]) -> Option<Vec<u8>> {
    let end = wide_dir
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(wide_dir.len());
    let slice = &wide_dir[..end];
    let Ok(cch) = i32::try_from(slice.len()) else {
        return None;
    };
    if cch <= 0 {
        return None;
    }
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            slice.as_ptr(),
            cch,
            null_mut(),
            0,
            null(),
            null_mut(),
        )
    };
    if needed <= 0 {
        return None;
    }
    let mut out = vec![0u8; needed as usize];
    let written = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            0,
            slice.as_ptr(),
            cch,
            out.as_mut_ptr(),
            needed,
            null(),
            null_mut(),
        )
    };
    if written <= 0 || written > needed {
        return None;
    }
    out.truncate(written as usize);
    if let Some(nul_pos) = out.iter().position(|&b| b == 0) {
        out.truncate(nul_pos);
    }
    if out.is_empty() {
        return None;
    }
    out.push(0);
    Some(out)
}

fn build_numeric_invoke_info(
    cmd_offset: u32,
    ansi_dir: Option<&[u8]>,
) -> Option<CMINVOKECOMMANDINFOEX> {
    if cmd_offset > MAX_NUMERIC_VERB_U32 {
        return None;
    }
    let dir_ptr = ansi_dir
        .filter(|b| b.last() == Some(&0))
        .map_or(null(), |b| b.as_ptr().cast::<i8>());
    Some(CMINVOKECOMMANDINFOEX {
        cb_size: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        f_mask: 0,
        hwnd: null_mut(),
        lp_verb: std::ptr::without_provenance::<i8>((cmd_offset & MAX_NUMERIC_VERB_U32) as usize),
        lp_parameters: null(),
        lp_directory: dir_ptr,
        n_show: SW_SHOWNORMAL,
        dw_hot_key: 0,
        h_icon: null_mut(),
        lp_title: null(),
        // Win32 CMINVOKECOMMANDINFOEX numeric-verb ABI: lpVerbW: null(), lpDirectoryW: null(), ANSI lpDirectory
        lp_verb_w: null(),
        lp_parameters_w: null(),
        lp_directory_w: null(),
        lp_title_w: null(),
        pt_invoke: POINT { x: 0, y: 0 },
    })
}

fn query_com_handlers_sta(
    target: &str,
    clsids: &[String],
    started: Instant,
    out: &mut Vec<WireNode>,
) {
    // SAFETY: STA COM initialization paired with CoUninitialize below.
    let hr_init = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
    let need_uninit = hr_init >= 0;

    let wtarget = wide(target);
    let mut pidl: *mut c_void = null_mut();
    let mut sfgao = 0u32;
    let hr_parse = unsafe { SHParseDisplayName(wtarget.as_ptr(), null_mut(), &mut pidl, 0, &mut sfgao) };
    if hr_parse >= 0 && !pidl.is_null() {
        let mut psf: *mut c_void = null_mut();
        let mut pidl_child: *const c_void = null();
        if unsafe { SHBindToParent(pidl, &IID_ISHELLFOLDER, &mut psf, &mut pidl_child) } >= 0
            && !psf.is_null()
            && !pidl_child.is_null()
        {
            let mut data_obj: *mut c_void = null_mut();
            let psf_vtbl = unsafe { *(psf as *const *const IShellFolderVtbl) };
            let child_arr = [pidl_child];
            let hr_do = unsafe {
                ((*psf_vtbl).get_ui_object_of)(
                    psf,
                    null_mut(),
                    1,
                    child_arr.as_ptr(),
                    &IID_IDATAOBJECT,
                    null_mut(),
                    &mut data_obj,
                )
            };
            if hr_do >= 0 && !data_obj.is_null() {
                for clsid in clsids {
                    if started.elapsed().as_millis() as u64 >= WORKER_SOFT_BUDGET_MS {
                        break;
                    }
                    if is_clsid_blocked_dual(clsid) {
                        continue;
                    }
                    let mut guid = GUID::default();
                    let wclsid = wide(clsid);
                    if unsafe { CLSIDFromString(wclsid.as_ptr(), &mut guid) } < 0 {
                        continue;
                    }
                    let mut ext_init: *mut c_void = null_mut();
                    let hr_ci = unsafe {
                        CoCreateInstance(
                            &guid,
                            null_mut(),
                            CLSCTX_INPROC_SERVER,
                            &IID_ISHELLEXTINIT,
                            &mut ext_init,
                        )
                    };
                    if hr_ci < 0 || ext_init.is_null() {
                        continue;
                    }
                    let ei_vtbl = unsafe { *(ext_init as *const *const IShellExtInitVtbl) };
                    let hr_ei = unsafe { ((*ei_vtbl).initialize)(ext_init, null(), data_obj, null_mut()) };
                    if hr_ei >= 0
                        && let Some(icm) = unsafe { com_qi(ext_init, &IID_ICONTEXTMENU) }
                    {
                        let hmenu = unsafe { CreatePopupMenu() };
                        if !hmenu.is_null() {
                            let icm_vtbl = unsafe { *(icm as *const *const IContextMenuVtbl) };
                            let hr_q = unsafe {
                                ((*icm_vtbl).query_context_menu)(
                                    icm,
                                    hmenu,
                                    0,
                                    ID_CMD_FIRST,
                                    ID_CMD_LAST,
                                    CMF_NORMAL,
                                )
                            };
                            if hr_q >= 0 {
                                let mut budget = MAX_MENU_ITEMS_PER_HANDLER;
                                let mut nodes = unsafe {
                                    read_hmenu_tree(icm, hmenu, clsid, 0, &mut budget)
                                };
                                out.append(&mut nodes);
                            }
                            unsafe { DestroyMenu(hmenu) };
                        }
                        unsafe { com_release(icm) };
                    }
                    unsafe { com_release(ext_init) };
                }
                unsafe { com_release(data_obj) };
            }
            unsafe { com_release(psf) };
        }
        unsafe { CoTaskMemFree(pidl) };
    }
    if need_uninit {
        unsafe { CoUninitialize() };
    }
}

fn invoke_com_handler_sta(clsid: &str, cmd_offset: u32, target: &str) -> i32 {
    if !is_valid_clsid_braced(clsid) || is_clsid_blocked_dual(clsid) {
        return 5;
    }
    if cmd_offset > MAX_NUMERIC_VERB_U32 {
        return 6;
    }
    let hr_init = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
    let need_uninit = hr_init >= 0;
    let mut exit_rc = 1;
    let wtarget = wide(target);
    let mut pidl: *mut c_void = null_mut();
    let mut sfgao = 0u32;
    if unsafe { SHParseDisplayName(wtarget.as_ptr(), null_mut(), &mut pidl, 0, &mut sfgao) } >= 0
        && !pidl.is_null()
    {
        let mut psf: *mut c_void = null_mut();
        let mut pidl_child: *const c_void = null();
        if unsafe { SHBindToParent(pidl, &IID_ISHELLFOLDER, &mut psf, &mut pidl_child) } >= 0
            && !psf.is_null()
            && !pidl_child.is_null()
        {
            let mut data_obj: *mut c_void = null_mut();
            let psf_vtbl = unsafe { *(psf as *const *const IShellFolderVtbl) };
            let child_arr = [pidl_child];
            if !psf_vtbl.is_null()
                && unsafe {
                    ((*psf_vtbl).get_ui_object_of)(
                        psf,
                        null_mut(),
                        1,
                        child_arr.as_ptr(),
                        &IID_IDATAOBJECT,
                        null_mut(),
                        &mut data_obj,
                    )
                } >= 0
                && !data_obj.is_null()
            {
                let mut guid = GUID::default();
                let wclsid = wide(clsid);
                let mut ext_init: *mut c_void = null_mut();
                if unsafe { CLSIDFromString(wclsid.as_ptr(), &mut guid) } >= 0
                    && unsafe {
                        CoCreateInstance(
                            &guid,
                            null_mut(),
                            CLSCTX_INPROC_SERVER,
                            &IID_ISHELLEXTINIT,
                            &mut ext_init,
                        )
                    } >= 0
                    && !ext_init.is_null()
                {
                    let ei_vtbl = unsafe { *(ext_init as *const *const IShellExtInitVtbl) };
                    if !ei_vtbl.is_null()
                        && unsafe { ((*ei_vtbl).initialize)(ext_init, null(), data_obj, null_mut()) } >= 0
                        && let Some(icm) = unsafe { com_qi(ext_init, &IID_ICONTEXTMENU) }
                    {
                        let hmenu = unsafe { CreatePopupMenu() };
                        if !hmenu.is_null() {
                            let icm_vtbl = unsafe { *(icm as *const *const IContextMenuVtbl) };
                            if !icm_vtbl.is_null()
                                && unsafe {
                                    ((*icm_vtbl).query_context_menu)(
                                        icm,
                                        hmenu,
                                        0,
                                        ID_CMD_FIRST,
                                        ID_CMD_LAST,
                                        CMF_NORMAL,
                                    )
                                } >= 0
                            {
                                let ansi_dir = Path::new(target)
                                    .parent()
                                    .map(|p| wide(&p.to_string_lossy()))
                                    .and_then(|w| wide_dir_to_acp_nul(&w));
                                if let Some(info) =
                                    build_numeric_invoke_info(cmd_offset, ansi_dir.as_deref())
                                    && unsafe { ((*icm_vtbl).invoke_command)(icm, &info) } >= 0
                                {
                                    exit_rc = 0;
                                }
                                drop(ansi_dir);
                            }
                            unsafe { DestroyMenu(hmenu) };
                        }
                        unsafe { com_release(icm) };
                    }
                    unsafe { com_release(ext_init) };
                }
                unsafe { com_release(data_obj) };
            }
            unsafe { com_release(psf) };
        }
        unsafe { CoTaskMemFree(pidl) };
    }
    if need_uninit {
        unsafe { CoUninitialize() };
    }
    exit_rc
}

pub fn query_sandboxed(
    target_path: &str,
    clsid_tag: &str,
    fault_mode: Option<&str>,
    filter_clsid: Option<&str>,
    breaker: &mut ExtensionBreaker,
) -> SandboxQueryResult {
    let start = Instant::now();
    if let Some(c) = filter_clsid
        && is_clsid_blocked_dual(c)
    {
        return SandboxQueryResult {
            items: Vec::new(),
            elapsed_ms: 0,
            faulted: Some(format!("blocked-clsid:{c}")),
        };
    }
    if !breaker.allow(clsid_tag) {
        return SandboxQueryResult {
            items: Vec::new(),
            elapsed_ms: 0,
            faulted: Some(format!("circuit-open:{clsid_tag}")),
        };
    }
    let exe = std::env::current_exe().unwrap_or_else(|_| "rex-ext-host.exe".into());
    let mut cmd = Command::new(exe);
    cmd.arg("--worker");
    if let Some(fm) = fault_mode {
        cmd.arg(format!("--fault={fm}"));
    }
    if let Some(c) = filter_clsid {
        cmd.arg(format!("--clsid={c}"));
    }
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());

    let Ok(mut child) = cmd.spawn() else {
        breaker.record_fault(clsid_tag);
        return SandboxQueryResult {
            items: Vec::new(),
            elapsed_ms: start.elapsed().as_millis() as u64,
            faulted: Some("spawn-failed".into()),
        };
    };

    let job = unsafe { CreateJobObjectW(null_mut(), null()) };
    if !job.is_null() {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            let _ = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            let _ = AssignProcessToJobObject(job, child.as_raw_handle());
        }
    }

    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{target_path}");
        let _ = stdin.flush();
    }

    let (tx, rx) = mpsc::sync_channel::<Result<Vec<ExtMenuEntry>, String>>(1);
    if let Some(stdout) = child.stdout.take() {
        let _ = std::thread::Builder::new().name("rex-ext-reader".into()).spawn(move || {
            let reader = BufReader::new(stdout);
            let mut items = Vec::new();
            let mut saw_end = false;
            for line in reader.lines().map_while(Result::ok) {
                if line == "END" {
                    saw_end = true;
                    break;
                }
                if let Some(e) = decode_entry(&line) {
                    items.push(e);
                }
            }
            let _ = tx.send(if saw_end { Ok(items) } else { Err("ext-host-crashed-eof".into()) });
        });
    }

    let outcome = rx.recv_timeout(Duration::from_millis(EXT_HOST_TIMEOUT_MS));
    let elapsed_ms = start.elapsed().as_millis() as u64;
    let res = match outcome {
        Ok(Ok(items)) => {
            breaker.record_success(clsid_tag);
            SandboxQueryResult { items, elapsed_ms, faulted: None }
        }
        Ok(Err(reason)) => {
            breaker.record_fault(clsid_tag);
            SandboxQueryResult { items: Vec::new(), elapsed_ms, faulted: Some(reason) }
        }
        Err(_) => {
            if !job.is_null() {
                unsafe { let _ = TerminateJobObject(job, 1); }
            }
            let _ = child.kill();
            breaker.record_fault(clsid_tag);
            SandboxQueryResult {
                items: Vec::new(),
                elapsed_ms,
                faulted: Some("timeout-500ms-killed".into()),
            }
        }
    };
    let _ = child.wait();
    if !job.is_null() {
        unsafe { let _ = CloseHandle(job); }
    }
    res
}

fn run_worker(fault_mode: Option<&str>, filter_clsid: Option<&str>) -> i32 {
    if let Some(mode) = fault_mode {
        if mode == "hang" {
            std::thread::sleep(Duration::from_secs(10));
            return 0;
        }
        if mode == "crash" {
            return -1073741819; // STATUS_ACCESS_VIOLATION
        }
    }
    let started = Instant::now();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return 1;
    }
    let target = line.trim();
    let clsids = match filter_clsid {
        Some(c) if is_valid_clsid_braced(c) && !is_clsid_blocked_dual(c) => vec![c.to_string()],
        Some(_) => Vec::new(),
        None => discover_unblocked_clsids(target),
    };
    let mut entries = Vec::new();
    if !clsids.is_empty() && Path::new(target).exists() {
        query_com_handlers_sta(target, &clsids, started, &mut entries);
    }
    let mut out = std::io::stdout().lock();
    emit_wire_nodes(&entries, &mut out);
    let _ = writeln!(out, "END");
    let _ = out.flush();
    0
}

fn run_selftest(out_path: Option<&str>) -> i32 {
    let mut breaker = ExtensionBreaker::default();
    // 1. 10s hang killed by 500ms JobObject
    let hang = query_sandboxed(r"C:\Windows\notepad.exe", "{HANG-TEST}", Some("hang"), None, &mut breaker);
    let hang_ok = hang.faulted.as_deref() == Some("timeout-500ms-killed") && hang.elapsed_ms < 1500;

    // 2. 2 crashes -> 3rd call 0ms circuit-open
    let c1 = query_sandboxed(r"C:\Windows\notepad.exe", "{CRASH-TEST}", Some("crash"), None, &mut breaker);
    let c2 = query_sandboxed(r"C:\Windows\notepad.exe", "{CRASH-TEST}", Some("crash"), None, &mut breaker);
    let c3 = query_sandboxed(r"C:\Windows\notepad.exe", "{CRASH-TEST}", Some("crash"), None, &mut breaker);
    let breaker_ok = c1.faulted.is_some()
        && c2.faulted.is_some()
        && c3.faulted.as_deref() == Some("circuit-open:{CRASH-TEST}")
        && c3.elapsed_ms <= 2;

    // 3. All 16 S2C blocked CLSIDs rejected
    let mut blocked_ok = 0usize;
    for clsid in S2C_BLOCKED_SHELL_EXT_CLSIDS {
        let r = query_sandboxed(r"C:\Windows\notepad.exe", clsid, None, Some(clsid), &mut breaker);
        if r.faulted.as_deref().is_some_and(|s| s.starts_with("blocked-clsid:")) {
            blocked_ok += 1;
        }
    }

    // 4. Real out-of-proc probe on notepad.exe
    let real = query_sandboxed(r"C:\Windows\notepad.exe", "{REAL-PROBE}", None, None, &mut breaker);
    let real_ok = real.faulted.is_none();

    let all_ok = hang_ok && breaker_ok && blocked_ok == S2C_BLOCKED_SHELL_EXT_CLSIDS.len() && real_ok;
    let report = format!(
        "REX_EXT_HOST_SELFTEST all_ok={all_ok} hang_ok={hang_ok} hang_ms={} breaker_ok={breaker_ok} breaker_3rd_ms={} blocked={}/{} real_ok={real_ok} real_items={} real_ms={}\n",
        hang.elapsed_ms,
        c3.elapsed_ms,
        blocked_ok,
        S2C_BLOCKED_SHELL_EXT_CLSIDS.len(),
        real.items.len(),
        real.elapsed_ms
    );
    print!("{report}");
    if let Some(p) = out_path {
        let _ = std::fs::write(p, &report);
    }
    if all_ok { 0 } else { 1 }
}

fn main() {
    // Suppress all system modal hardware/open-file/GPF error boxes (empty DVD/SD, RAW, BitLocker):
    // SEM_FAILCRITICALERRORS (0x0001) | SEM_NOGPFAULTERRORBOX (0x0002) | SEM_NOOPENFILEERRORBOX (0x8000) = 0x8003.
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    s2c_pe_runtime::anchor();
    // Lock DLL search order strictly to System32 (defense-in-depth against CWD DLL hijacking).
    unsafe { let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32); }

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--worker") {
        let fault = args.iter().find_map(|a| a.strip_prefix("--fault="));
        let clsid = args.iter().find_map(|a| a.strip_prefix("--clsid="));
        std::process::exit(run_worker(fault, clsid));
    }
    if let Some(pos) = args.iter().position(|a| a == "--invoke")
        && args.len() > pos + 3
    {
        let clsid = &args[pos + 1];
        let offset = args[pos + 2].parse::<u32>().unwrap_or(0);
        let target = &args[pos + 3];
        std::process::exit(invoke_com_handler_sta(clsid, offset, target));
    }
    if let Some(pos) = args.iter().position(|a| a == "--probe")
        && let Some(target) = args.get(pos + 1)
    {
        let mut breaker = ExtensionBreaker::default();
        let res = query_sandboxed(target, "{PROBE}", None, None, &mut breaker);
        for item in &res.items {
            println!("{}", encode_entry(item));
        }
        println!("END elapsed_ms={} faulted={:?}", res.elapsed_ms, res.faulted);
        std::process::exit(if res.faulted.is_none() { 0 } else { 1 });
    }
    if args.iter().any(|a| a == "--selftest") {
        let out_path = args
            .iter()
            .position(|a| a == "--out")
            .and_then(|i| args.get(i + 1))
            .map(String::as_str);
        std::process::exit(run_selftest(out_path));
    }
    println!("rex-ext-host: S2C out-of-process STA COM shell extension sandbox (--selftest | --probe <path> | --worker | --invoke)");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_breaker_opens_after_two_faults() {
        let mut b = ExtensionBreaker::default();
        assert!(b.allow("{A}"));
        b.record_fault("{A}");
        assert!(b.allow("{A}"));
        b.record_fault("{A}");
        assert!(!b.allow("{A}"));
        assert!(b.allow("{B}"));
    }

    #[test]
    fn wire_codec_roundtrips_cleanly() {
        let e = ExtMenuEntry {
            label: "7-Zip &Extract && Delete\tCtrl+E".into(),
            clsid: "{23170F69-40C1-278A-1000-000100020000}".into(),
            cmd_offset: 3,
        };
        let dec = decode_entry(&encode_entry(&e)).unwrap();
        assert_eq!(dec.clsid, e.clsid);
        assert_eq!(dec.cmd_offset, 3);
        assert_eq!(dec.label, "7-Zip Extract & Delete");
    }

    #[test]
    fn numeric_invoke_info_never_sets_unicode_or_nonnull_wide_verb() {
        let dir_w = wide(r"C:\Windows\System32");
        let ansi = wide_dir_to_acp_nul(&dir_w).expect("ASCII path converts to CP_ACP");
        assert_eq!(ansi.last(), Some(&0));
        assert_eq!(&ansi[..ansi.len() - 1], br"C:\Windows\System32");

        let info = build_numeric_invoke_info(2, Some(&ansi)).unwrap();
        assert_eq!(info.f_mask, 0);
        assert_eq!(info.f_mask & CMIC_MASK_UNICODE, 0);
        assert!(info.lp_verb_w.is_null());
        assert!(info.lp_directory_w.is_null());
        assert_eq!(info.lp_verb as usize, 2);
        assert_eq!(info.lp_directory, ansi.as_ptr().cast::<i8>());

        let info_max = build_numeric_invoke_info(0xFFFF, None).unwrap();
        assert_eq!(info_max.lp_verb as usize, 0xFFFF);
        assert!(info_max.lp_verb_w.is_null());
        assert!(info_max.lp_directory.is_null());
        assert!(info_max.lp_directory_w.is_null());

        assert!(build_numeric_invoke_info(0x1_0000, Some(&ansi)).is_none());
        assert!(wide_dir_to_acp_nul(&[]).is_none());
        assert!(wide_dir_to_acp_nul(&[0]).is_none());
    }
}
