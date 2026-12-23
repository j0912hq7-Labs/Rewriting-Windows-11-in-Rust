//! Out-of-Process STA COM Shell Extension Sandbox (`rex-ext-host.exe`).
//!
//! Security & Reliability Invariants:
//! 1. `HIGH_ENTROPY_VA = NO` (set in `build.rs`) for legacy Shell Extension DLL compatibility.
//! 2. `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` — zero CWD DLL hijacking.
//! 3. Dual Blocked-CLSID Defense: rejects all 16 `S2C_BLOCKED_SHELL_EXT_CLSIDS` AND live
//!    `HKLM`/`HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked`.
//! 4. Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`): an extension that doesn't answer in
//!    time is ended with everything it started. Its time counts from `READY`, when the items are
//!    open: a server that wakes up or the start of this process is not the extension's doing.
//! 5. Per-CLSID **2-fault circuit breaker** (`ExtensionBreaker`) quarantines faulty DLLs.
//!
//! What the caller says (`menu/sandbox.rs` in `arke-platform`): `--worker` or `--invoke=<row>`,
//! `--clsid={…}`, `--key=<registry key>`, `--extended`, and on stdin the paths of all items as
//! UTF-16, each ended by a zero, until the pipe is closed. What it hears, line by line: `READY`,
//! the rows, `END`; or for a command `DONE`, or `FAILED`, the step and its error. After a command
//! the process stays while the command goes on (`stay.rs`).

#![allow(clippy::upper_case_acronyms)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use s2c_ipc_contract::{S2C_BLOCKED_SHELL_EXT_CLSIDS, is_builtin_blocked_clsid as is_blocked_shell_ext};

mod items;
#[cfg(test)]
mod stand_in;
mod stay;

use items::Items;

/// How long the items may take to open in the diagnostics below, and an extension after that.
const OPEN_LIMIT: Duration = Duration::from_secs(5);
const EXT_LIMIT: Duration = Duration::from_secs(3);
/// With all extensions of an item in one process (`--probe`), none is started later than this.
const ALL_BUDGET: Duration = Duration::from_millis(360);
const CIRCUIT_FAULT_THRESHOLD: u32 = 2;
const CIRCUIT_QUARANTINE_SECS: u64 = 300;
/// As many as the caller reads of a whole menu. Version control tools add more than thirty.
const MAX_MENU_ITEMS_PER_HANDLER: usize = 400;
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

const CLSCTX_INPROC_SERVER: u32 = 0x1;
const CMF_EXPLORE: u32 = 0x4;
const CMF_EXTENDEDVERBS: u32 = 0x100;
const GCS_VERBW: u32 = 0x4;
/// Any process may come to the front.
const ASFW_ANY: u32 = u32::MAX;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
const E_FAIL: i32 = 0x8000_4005_u32 as i32;
const E_ACCESSDENIED: i32 = 0x8007_0005_u32 as i32;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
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

fn same_guid(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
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
    get_command_string:
        unsafe extern "system" fn(*mut c_void, usize, u32, *mut u32, *mut u8, u32) -> i32,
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
    fn OleInitialize(reserved: *mut c_void) -> i32;
    fn OleFlushClipboard() -> i32;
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
    fn SHGetDesktopFolder(folder: *mut *mut c_void) -> i32;
    fn ILFindLastID(pidl: *const c_void) -> *const c_void;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> HMENU;
    fn DestroyMenu(hmenu: HMENU) -> i32;
    fn GetMenuItemCount(hmenu: HMENU) -> i32;
    fn GetMenuItemInfoW(hmenu: HMENU, item: u32, by_pos: i32, lpmii: *mut MENUITEMINFOW) -> i32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtMenuEntry {
    /// Its text with the `&` marks, from which the caller reads the access key.
    pub label: String,
    pub clsid: String,
    pub cmd_offset: u32,
    /// Its canonical verb ("openas", "copyaspath"), empty for most. The caller knows by it which
    /// rows it has its own of, and what the row does.
    pub verb: String,
}

#[derive(Clone, Debug)]
pub struct SandboxQueryResult {
    pub items: Vec<ExtMenuEntry>,
    pub elapsed_ms: u64,
    pub faulted: Option<String>,
}

/// `raw` as one field of a line: up to a tab, after which a menu text names the shortcut, and
/// without anything else that would end the field.
fn field(raw: &str) -> String {
    let text = raw.split('\t').next().unwrap_or_default();
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.trim().to_owned()
}

/// The canonical verb of row `offset`; empty when the extension has none for it.
fn verb_of(menu: *mut c_void, offset: u32) -> String {
    let mut text = [0u16; 128];
    // SAFETY: a COM object starts with the pointer to its table.
    let table = unsafe { *menu.cast::<*const IContextMenuVtbl>() };
    // SAFETY: the buffer lives during the call. The extension is told of one unit less than there
    // is, so the text ends with a zero even if it leaves out its own.
    let code = unsafe {
        ((*table).get_command_string)(
            menu,
            offset as usize,
            GCS_VERBW,
            null_mut(),
            text.as_mut_ptr().cast(),
            text.len() as u32 - 1,
        )
    };
    if code < 0 {
        return String::new();
    }
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    field(&String::from_utf16_lossy(&text[..end]))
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
                let label = field(label);
                if !label.is_empty() && !children.is_empty() {
                    let _ = writeln!(out, "SUB_START\t{label}");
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
        let label = field(&String::from_utf16_lossy(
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
        let cmd_offset = mii.w_id - ID_CMD_FIRST;
        nodes.push(WireNode::Item(ExtMenuEntry {
            label,
            clsid: clsid.to_string(),
            cmd_offset,
            verb: verb_of(icm, cmd_offset),
        }));
    }
    while matches!(nodes.last(), Some(WireNode::Separator)) {
        nodes.pop();
    }
    nodes
}

fn encode_entry(e: &ExtMenuEntry) -> String {
    let (verb, label) = (field(&e.verb), field(&e.label));
    format!("ITEM\t{}\t{}\t{verb}\t{label}", e.clsid, e.cmd_offset)
}

fn decode_entry(line: &str) -> Option<ExtMenuEntry> {
    let mut parts = line.splitn(5, '\t');
    if parts.next()? != "ITEM" {
        return None;
    }
    let clsid = parts.next()?.to_string();
    let cmd_offset = parts.next()?.parse::<u32>().ok()?;
    let verb = parts.next()?.to_string();
    let label = parts.next()?.to_string();
    Some(ExtMenuEntry {
        label,
        clsid,
        cmd_offset,
        verb,
    })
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

pub fn discover_unblocked_clsids(p: &Path) -> Vec<String> {
    let mut out = Vec::new();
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

/// What the caller asks about.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Asked {
    /// The extension's class; none stands for all that are registered for the items.
    clsid: Option<String>,
    /// The key below `HKEY_CLASSES_ROOT` it is registered under. It may read its settings there.
    key: Option<String>,
    /// Shift was held: rows for experts, too.
    extended: bool,
}

impl Asked {
    fn from_args(args: &[String]) -> Self {
        let value = |name: &str| {
            args.iter()
                .find_map(|arg| arg.strip_prefix(name))
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        Self {
            clsid: value("--clsid="),
            key: value("--key="),
            extended: args.iter().any(|arg| arg == "--extended"),
        }
    }

    /// File Explorer always passes `CMF_EXPLORE`. Without any flag some extensions add nothing
    /// (FastCopy), and a command must be looked for in the menu its row was read from.
    fn flags(&self) -> u32 {
        if self.extended {
            CMF_EXPLORE | CMF_EXTENDEDVERBS
        } else {
            CMF_EXPLORE
        }
    }
}

/// The step that failed, and with what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Failed {
    step: &'static str,
    code: i32,
}

fn check(step: &'static str, code: i32) -> Result<(), Failed> {
    if code < 0 {
        Err(Failed { step, code })
    } else {
        Ok(())
    }
}

/// A registry key below `HKEY_CLASSES_ROOT`, open.
struct ClassKey(HKEY);

impl ClassKey {
    fn open(name: &str) -> Option<Self> {
        let name = wide(name);
        let mut key: HKEY = null_mut();
        // SAFETY: the name ends with a zero; `key` takes the answer.
        let opened =
            unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, name.as_ptr(), 0, KEY_READ, &raw mut key) };
        (opened == ERROR_SUCCESS).then_some(Self(key))
    }
}

impl Drop for ClassKey {
    fn drop(&mut self) {
        // SAFETY: opened above, closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

/// An extension that was given the items, and its rows in a menu of their own.
struct Extension {
    menu: *mut c_void,
    rows: HMENU,
}

impl Extension {
    /// Loads it the way File Explorer does: all items, no folder, and the key it is registered
    /// under.
    fn load(clsid: &str, asked: &Asked, items: &Items) -> Result<Self, Failed> {
        if !is_valid_clsid_braced(clsid) || is_clsid_blocked_dual(clsid) {
            return Err(Failed {
                step: "allow",
                code: E_ACCESSDENIED,
            });
        }
        let name = wide(clsid);
        let mut class = GUID::default();
        // SAFETY: the name ends with a zero; `class` takes the answer.
        check("class", unsafe {
            CLSIDFromString(name.as_ptr(), &raw mut class)
        })?;
        let mut object: *mut c_void = null_mut();
        // SAFETY: valid IDs; `object` takes the answer.
        check("create", unsafe {
            CoCreateInstance(
                &raw const class,
                null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ISHELLEXTINIT,
                &raw mut object,
            )
        })?;
        let key = asked.key.as_deref().and_then(ClassKey::open);
        // SAFETY: a COM object starts with the pointer to its table.
        let table = unsafe { *object.cast::<*const IShellExtInitVtbl>() };
        // SAFETY: the items and the key live during the call; an extension that wants more of
        // them keeps its own.
        let given = unsafe {
            ((*table).initialize)(
                object,
                null(),
                items.data(),
                key.as_ref().map_or(null_mut(), |key| key.0),
            )
        };
        drop(key);
        // SAFETY: a live COM object.
        let menu = unsafe { com_qi(object, &IID_ICONTEXTMENU) };
        // SAFETY: the reference from above, let go of once.
        unsafe { com_release(object) };
        let loaded = Self {
            menu: menu.unwrap_or(null_mut()),
            // SAFETY: a plain call. The menu is destroyed with `loaded`.
            rows: unsafe { CreatePopupMenu() },
        };
        check("initialize", given)?;
        if loaded.menu.is_null() {
            return Err(Failed {
                step: "menu",
                code: E_NOINTERFACE,
            });
        }
        if loaded.rows.is_null() {
            return Err(Failed {
                step: "rows",
                code: E_FAIL,
            });
        }
        // SAFETY: as above.
        let table = unsafe { *loaded.menu.cast::<*const IContextMenuVtbl>() };
        // SAFETY: a live extension and an empty menu.
        check("rows", unsafe {
            ((*table).query_context_menu)(
                loaded.menu,
                loaded.rows,
                0,
                ID_CMD_FIRST,
                ID_CMD_LAST,
                asked.flags(),
            )
        })?;
        Ok(loaded)
    }

    fn read(&self, clsid: &str) -> Vec<WireNode> {
        let mut budget = MAX_MENU_ITEMS_PER_HANDLER;
        // SAFETY: a live extension and its own menu.
        unsafe { read_hmenu_tree(self.menu, self.rows, clsid, 0, &mut budget) }
    }

    /// Runs row `offset` for items in `folder`.
    fn run(&self, offset: u32, folder: Option<&Path>) -> Result<(), Failed> {
        let folder = folder.and_then(|folder| wide_dir_to_acp_nul(&items::wide(folder)));
        let command = build_numeric_invoke_info(offset, folder.as_deref()).ok_or(Failed {
            step: "row",
            code: E_INVALIDARG,
        })?;
        // The user has just clicked, so what the command opens may come to the front. Refused when
        // the caller had not that right either.
        // SAFETY: a plain call.
        unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        // SAFETY: a COM object starts with the pointer to its table.
        let table = unsafe { *self.menu.cast::<*const IContextMenuVtbl>() };
        // SAFETY: a live extension; the command and the folder's name live during the call.
        check(RUN, unsafe {
            ((*table).invoke_command)(self.menu, &raw const command)
        })
    }
}

impl Drop for Extension {
    fn drop(&mut self) {
        // SAFETY: made in `load`, destroyed once.
        unsafe { DestroyMenu(self.rows) };
        // SAFETY: the reference from `load`, or null, which is left alone.
        unsafe { com_release(self.menu) };
    }
}

/// The step in which the extension itself is at work.
const RUN: &str = "run";

/// Runs row `offset` of the extension.
fn run_command(asked: &Asked, offset: u32, paths: &[PathBuf]) -> Result<(), Failed> {
    let clsid = asked.clsid.as_deref().ok_or(Failed {
        step: "class",
        code: E_INVALIDARG,
    })?;
    let items = Items::open(paths).map_err(|code| Failed {
        step: "items",
        code,
    })?;
    Extension::load(clsid, asked, &items)?.run(offset, paths.first().and_then(|p| p.parent()))
}

/// The items' paths, from the caller.
fn given_paths() -> std::io::Result<Vec<PathBuf>> {
    let mut bytes = Vec::new();
    std::io::stdin().lock().read_to_end(&mut bytes)?;
    Ok(items::decode(&bytes))
}

fn encoded(paths: &[PathBuf]) -> Vec<u8> {
    paths
        .iter()
        .flat_map(|path| items::wide(path))
        .flat_map(u16::to_le_bytes)
        .collect()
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
        let _ = stdin.write_all(&encoded(&[PathBuf::from(target_path)]));
    }

    let (tx, rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        let _ = std::thread::Builder::new()
            .name("rex-ext-reader".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        return;
                    }
                }
            });
    }

    let mut items = Vec::new();
    let mut limit = Instant::now() + OPEN_LIMIT;
    let faulted = loop {
        match rx.recv_timeout(limit.saturating_duration_since(Instant::now())) {
            Ok(line) if line == "READY" => limit = Instant::now() + EXT_LIMIT,
            Ok(line) if line == "END" => break None,
            Ok(line) => items.extend(decode_entry(&line)),
            Err(mpsc::RecvTimeoutError::Disconnected) => break Some("ended-early".to_owned()),
            Err(mpsc::RecvTimeoutError::Timeout) => break Some("too-slow-killed".to_owned()),
        }
    };
    let elapsed_ms = start.elapsed().as_millis() as u64;
    if faulted.is_some() {
        items.clear();
        breaker.record_fault(clsid_tag);
        if !job.is_null() {
            unsafe {
                let _ = TerminateJobObject(job, 1);
            }
        }
        let _ = child.kill();
    } else {
        breaker.record_success(clsid_tag);
    }
    let _ = child.wait();
    if !job.is_null() {
        unsafe { let _ = CloseHandle(job); }
    }
    SandboxQueryResult {
        items,
        elapsed_ms,
        faulted,
    }
}

/// Reads the rows of one extension, or of all for the first item (`--probe`).
fn run_worker(fault_mode: Option<&str>, asked: &Asked) -> i32 {
    let mut out = std::io::stdout().lock();
    let Ok(paths) = given_paths() else {
        return 1;
    };
    if fault_mode == Some("slow-items") {
        std::thread::sleep(Duration::from_secs(1));
    }
    // SAFETY: the first COM call of this thread. COM ends with the process, which ends with this
    // work: what an extension does while it is unloaded is waited for by nobody.
    unsafe { OleInitialize(null_mut()) };
    let items = match Items::open(&paths) {
        Ok(items) => items,
        Err(code) => {
            let _ = writeln!(out, "FAILED\titems\t{code:#010x}\nEND");
            return 1;
        }
    };
    let _ = writeln!(out, "READY");
    let _ = out.flush();
    match fault_mode {
        Some("hang") => std::thread::sleep(Duration::from_secs(10)),
        Some("crash") => return -1073741819, // STATUS_ACCESS_VIOLATION
        _ => {}
    }
    let ready = Instant::now();
    let all = asked.clsid.is_none();
    let clsids = asked.clsid.clone().map_or_else(
        || {
            paths
                .first()
                .map_or_else(Vec::new, |first| discover_unblocked_clsids(first))
        },
        |clsid| vec![clsid],
    );
    for clsid in &clsids {
        if all && ready.elapsed() >= ALL_BUDGET {
            break;
        }
        match Extension::load(clsid, asked, &items) {
            Ok(extension) => emit_wire_nodes(&extension.read(clsid), &mut out),
            // Most say that they have nothing for these items this way.
            Err(Failed { step, code }) => {
                let _ = writeln!(out, "NOTE\t{clsid}\t{step}\t{code:#010x}");
            }
        }
    }
    let _ = writeln!(out, "END");
    let _ = out.flush();
    0
}

/// Runs a row, says how that went and stays while the command goes on.
fn run_invoke(asked: &Asked, offset: Option<u32>) -> i32 {
    // SAFETY: the first COM call of this thread; COM ends with the process.
    unsafe { OleInitialize(null_mut()) };
    stay::hold();
    let ran = match (given_paths(), offset) {
        (Ok(paths), Some(offset)) => run_command(asked, offset, &paths),
        _ => Err(Failed {
            step: "row",
            code: E_INVALIDARG,
        }),
    };
    // Whether the extension got to work. What it does then may go on whatever it says.
    let (began, answer) = match ran {
        Ok(()) => (true, "DONE".to_owned()),
        Err(Failed { step, code }) => (step == RUN, format!("FAILED\t{step}\t{code:#010x}")),
    };
    {
        let mut out = std::io::stdout().lock();
        // The caller may be gone by now, the command goes on all the same.
        let _ = writeln!(out, "{answer}");
        let _ = out.flush();
    }
    if began {
        stay::while_it_goes_on(stay::QUIET, stay::UNSEEN);
        // What the command copied lives in this process until it is handed to the system.
        // SAFETY: OLE is running on this thread.
        unsafe { OleFlushClipboard() };
    }
    i32::from(ran.is_err())
}

fn run_selftest(out_path: Option<&str>) -> i32 {
    let mut breaker = ExtensionBreaker::default();
    // 1. An extension that hangs is ended when its time is up
    let hang = query_sandboxed(r"C:\Windows\notepad.exe", "{HANG-TEST}", Some("hang"), None, &mut breaker);
    let hang_ok = hang.faulted.as_deref() == Some("too-slow-killed")
        && u128::from(hang.elapsed_ms) < (EXT_LIMIT + OPEN_LIMIT).as_millis();
    // Items that take a while to open are not held against it
    let slow = query_sandboxed(
        r"C:\Windows\notepad.exe",
        "{SLOW-ITEMS}",
        Some("slow-items"),
        None,
        &mut breaker,
    );
    let slow_ok = slow.faulted.is_none() && slow.elapsed_ms >= 1000;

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

    let all_ok = hang_ok
        && slow_ok
        && breaker_ok
        && blocked_ok == S2C_BLOCKED_SHELL_EXT_CLSIDS.len()
        && real_ok;
    let report = format!(
        "REX_EXT_HOST_SELFTEST all_ok={all_ok} hang_ok={hang_ok} hang_ms={} slow_items_ok={slow_ok} breaker_ok={breaker_ok} breaker_3rd_ms={} blocked={}/{} real_ok={real_ok} real_items={} real_ms={}\n",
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
        std::process::exit(run_worker(fault, &Asked::from_args(&args)));
    }
    if let Some(row) = args.iter().find_map(|a| a.strip_prefix("--invoke=")) {
        std::process::exit(run_invoke(&Asked::from_args(&args), row.parse().ok()));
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
    println!(
        "rex-ext-host: S2C out-of-process STA COM shell extension sandbox (--selftest | --probe <path> | --worker | --invoke=<row>)"
    );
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
            verb: "SevenZip\nExtract".into(),
        };
        let dec = decode_entry(&encode_entry(&e)).unwrap();
        assert_eq!(
            dec,
            ExtMenuEntry {
                // The marks stay: the access key is read from them.
                label: "7-Zip &Extract && Delete".into(),
                verb: "SevenZip Extract".into(),
                ..e
            }
        );
        let plain = "ITEM\t{A}\t0\t\tRow";
        let row = decode_entry(plain).unwrap();
        assert!(row.verb.is_empty() && row.label == "Row");
        assert_eq!(encode_entry(&row), plain);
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
