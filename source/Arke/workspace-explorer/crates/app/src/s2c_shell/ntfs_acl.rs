//! Pure-Rust Win32 NTFS Security Descriptor, DACL/Owner Editor, and Super-Admin Take-Ownership Core.
//!
//! Directly calls inbox `advapi32.dll` and `kernel32.dll` Win32 security APIs:
//! - Zero `icacls.exe` / `takeown.exe` / `powershell.exe` / `cmd.exe` subprocesses (`ConsoleWindowClass == 0`).
//! - Zero `/DELAYLOAD` (`DelayImportRVA == 0`).
//! - Zero `std::sync::Mutex` (pure stack/heap data + atomics).
//! - `SG-05`: Automatic `\\?\` / `\\?\UNC\` long-path normalization (`>= 248` UTF-16 code units)
//!   and strict `GetFileAttributesW` `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`) skip on all recursive
//!   traversals so directory junctions (`mklink /J`) and symlinks are NEVER followed or mutated.

use std::ffi::c_void;
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};

use serde::{Deserialize, Serialize};

use super::security_locale::{self, text as security_text};
use super::ffi::{
    CloseHandle, CreateFileW, FreeLibrary, GetCurrentProcess, GetLastError, GetProcAddress, HANDLE,
    LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW, OpenProcessToken, from_wide_nul,
    is_current_process_elevated, wide,
};

// ───────────────────────────── Win32 Security Constants ─────────────────────────────

pub const SE_FILE_OBJECT: u32 = 1;

pub const OWNER_SECURITY_INFORMATION: u32 = 0x0000_0001;
pub const GROUP_SECURITY_INFORMATION: u32 = 0x0000_0002;
pub const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
pub const SACL_SECURITY_INFORMATION: u32 = 0x0000_0008;
pub const UNPROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x2000_0000;
pub const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;

pub const SE_DACL_PROTECTED: u16 = 0x1000;

pub const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
pub const ACCESS_DENIED_ACE_TYPE: u8 = 1;

pub const OBJECT_INHERIT_ACE: u8 = 0x01;
pub const CONTAINER_INHERIT_ACE: u8 = 0x02;
pub const NO_PROPAGATE_INHERIT_ACE: u8 = 0x04;
pub const INHERIT_ONLY_ACE: u8 = 0x08;
pub const INHERITED_ACE: u8 = 0x10;
pub const DEFAULT_DIR_INHERIT_FLAGS: u32 = (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE) as u32;

pub const ACL_REVISION: u32 = 2;
pub const ACL_SIZE_INFORMATION_CLASS: u32 = 2;

pub const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
pub const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
pub const FILE_ATTRIBUTE_HIDDEN_BIT: u32 = 0x0000_0002;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
const TOKEN_QUERY: u32 = 0x0008;
const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;

pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_PRIVILEGE_NOT_HELD: u32 = 1314;

// Standard Windows NTFS permission bitmasks (exact `rshx32.dll` / `aclui.dll` / `icacls` values)
pub const MASK_FULL_CONTROL: u32 = 0x001F_01FF; // 2032127
pub const MASK_MODIFY: u32 = 0x0013_01BF; // 1245631
pub const MASK_READ_EXECUTE: u32 = 0x0012_00A9; // 1179817
pub const MASK_LIST_FOLDER: u32 = 0x0012_00A9; // 1179817
pub const MASK_READ: u32 = 0x0012_0089; // 1179785
pub const MASK_WRITE: u32 = 0x0010_0116; // 1048854
const MASK_WRITE_BITS_CORE: u32 = 0x0000_0116; // FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES

pub const FILE_GENERIC_MAPPING: GENERIC_MAPPING = GENERIC_MAPPING {
    generic_read: 0x0012_0089,
    generic_write: 0x0012_0116,
    generic_execute: 0x0012_00A0,
    generic_all: 0x001F_01FF,
};

// ───────────────────────────── Raw Win32 FFI Structs & Imports ─────────────────────────────

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GENERIC_MAPPING {
    pub generic_read: u32,
    pub generic_write: u32,
    pub generic_execute: u32,
    pub generic_all: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct LUID {
    low_part: u32,
    high_part: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct LUID_AND_ATTRIBUTES {
    luid: LUID,
    attributes: u32,
}

#[repr(C)]
struct TOKEN_PRIVILEGES_1 {
    privilege_count: u32,
    privileges: [LUID_AND_ATTRIBUTES; 1],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ACL_HEADER {
    pub acl_revision: u8,
    pub sbz1: u8,
    pub acl_size: u16,
    pub ace_count: u16,
    pub sbz2: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ACL_SIZE_INFORMATION {
    ace_count: u32,
    acl_bytes_in_use: u32,
    acl_bytes_free: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ACE_HEADER {
    pub ace_type: u8,
    pub ace_flags: u8,
    pub ace_size: u16,
}

#[repr(C)]
pub struct ACCESS_ALLOWED_ACE {
    pub header: ACE_HEADER,
    pub mask: u32,
    pub sid_start: u32,
}

#[repr(C)]
struct WIN32_FIND_DATAW {
    dw_file_attributes: u32,
    ft_creation_time: [u32; 2],
    ft_last_access_time: [u32; 2],
    ft_last_write_time: [u32; 2],
    n_file_size_high: u32,
    n_file_size_low: u32,
    dw_reserved0: u32,
    dw_reserved1: u32,
    c_file_name: [u16; 260],
    c_alternate_file_name: [u16; 14],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    pub fn GetFileAttributesW(lp_file_name: *const u16) -> u32;
    pub fn SetFileAttributesW(lp_file_name: *const u16, dw_file_attributes: u32) -> i32;
    fn FindFirstFileW(lp_file_name: *const u16, lp_find_file_data: *mut WIN32_FIND_DATAW) -> HANDLE;
    fn FindNextFileW(h_find_file: HANDLE, lp_find_file_data: *mut WIN32_FIND_DATAW) -> i32;
    fn FindClose(h_find_file: HANDLE) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    pub fn GetNamedSecurityInfoW(
        p_object_name: *const u16,
        object_type: u32,
        security_info: u32,
        ppsid_owner: *mut *mut c_void,
        ppsid_group: *mut *mut c_void,
        pp_dacl: *mut *mut c_void,
        pp_sacl: *mut *mut c_void,
        pp_security_descriptor: *mut *mut c_void,
    ) -> u32;

    pub fn SetNamedSecurityInfoW(
        p_object_name: *mut u16,
        object_type: u32,
        security_info: u32,
        psid_owner: *mut c_void,
        psid_group: *mut c_void,
        p_dacl: *mut c_void,
        p_sacl: *mut c_void,
    ) -> u32;

    pub fn SetSecurityInfo(
        handle: HANDLE,
        object_type: u32,
        security_info: u32,
        psid_owner: *mut c_void,
        psid_group: *mut c_void,
        p_dacl: *mut c_void,
        p_sacl: *mut c_void,
    ) -> u32;

    pub fn GetSecurityDescriptorControl(
        p_security_descriptor: *mut c_void,
        p_control: *mut u16,
        lpdw_revision: *mut u32,
    ) -> i32;

    pub fn GetSecurityDescriptorOwner(
        p_security_descriptor: *mut c_void,
        p_owner: *mut *mut c_void,
        lpb_owner_defaulted: *mut i32,
    ) -> i32;

    pub fn GetSecurityDescriptorGroup(
        p_security_descriptor: *mut c_void,
        p_group: *mut *mut c_void,
        lpb_group_defaulted: *mut i32,
    ) -> i32;

    pub fn GetSecurityDescriptorDacl(
        p_security_descriptor: *mut c_void,
        lpb_dacl_present: *mut i32,
        p_dacl: *mut *mut c_void,
        lpb_dacl_defaulted: *mut i32,
    ) -> i32;

    pub fn GetSecurityDescriptorSacl(
        p_security_descriptor: *mut c_void,
        lpb_sacl_present: *mut i32,
        p_sacl: *mut *mut c_void,
        lpb_sacl_defaulted: *mut i32,
    ) -> i32;

    fn GetAclInformation(
        p_acl: *mut c_void,
        p_acl_information: *mut c_void,
        n_acl_information_length: u32,
        dw_acl_information_class: u32,
    ) -> i32;

    fn GetAce(p_acl: *mut c_void, dw_ace_index: u32, p_ace: *mut *mut c_void) -> i32;

    fn InitializeAcl(p_acl: *mut c_void, n_acl_length: u32, dw_acl_revision: u32) -> i32;

    fn AddAccessAllowedAceEx(
        p_acl: *mut c_void,
        dw_acl_revision: u32,
        ace_flags: u32,
        access_mask: u32,
        p_sid: *mut c_void,
    ) -> i32;

    fn AddAccessDeniedAceEx(
        p_acl: *mut c_void,
        dw_acl_revision: u32,
        ace_flags: u32,
        access_mask: u32,
        p_sid: *mut c_void,
    ) -> i32;

    pub fn IsValidSid(p_sid: *mut c_void) -> i32;
    pub fn GetLengthSid(p_sid: *mut c_void) -> u32;
    fn CopySid(n_destination_sid_length: u32, p_destination_sid: *mut c_void, p_source_sid: *mut c_void) -> i32;

    fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> i32;
    fn ConvertStringSidToSidW(string_sid: *const u16, sid: *mut *mut c_void) -> i32;

    fn CreateWellKnownSid(
        well_known_sid_type: u32,
        domain_sid: *mut c_void,
        p_sid: *mut c_void,
        cb_sid: *mut u32,
    ) -> i32;

    fn LookupAccountSidW(
        lp_system_name: *const u16,
        sid: *mut c_void,
        name: *mut u16,
        cch_name: *mut u32,
        referenced_domain_name: *mut u16,
        cch_referenced_domain_name: *mut u32,
        pe_use: *mut u32,
    ) -> i32;

    fn LookupAccountNameW(
        lp_system_name: *const u16,
        lp_account_name: *const u16,
        sid: *mut c_void,
        cb_sid: *mut u32,
        referenced_domain_name: *mut u16,
        cch_referenced_domain_name: *mut u32,
        pe_use: *mut u32,
    ) -> i32;

    pub fn MapGenericMask(access_mask: *mut u32, generic_mapping: *const GENERIC_MAPPING);

    fn LookupPrivilegeValueW(lp_system_name: *const u16, lp_name: *const u16, lp_luid: *mut LUID) -> i32;
    fn AdjustTokenPrivileges(
        token_handle: HANDLE,
        disable_all_privileges: i32,
        new_state: *const TOKEN_PRIVILEGES_1,
        buffer_length: u32,
        previous_state: *mut c_void,
        return_length: *mut u32,
    ) -> i32;
}

struct LocalFreeGuard(*mut c_void);
impl Drop for LocalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = LocalFree(self.0);
            }
        }
    }
}

struct FindCloseGuard(HANDLE);
impl Drop for FindCloseGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && (self.0 as isize) != -1 {
            unsafe {
                let _ = FindClose(self.0);
            }
        }
    }
}

// ───────────────────────────── Data Models & JSON Contract ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InheritanceMode {
    Enable,
    DisableKeep,
    DisableRemove,
}

impl InheritanceMode {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw?.trim().to_ascii_lowercase().as_str() {
            "enable" | "enabled" | "inherit" => Some(Self::Enable),
            "disable_keep" | "convert" | "protected_keep" => Some(Self::DisableKeep),
            "disable_remove" | "remove" | "protected_remove" => Some(Self::DisableRemove),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Enable => "enable",
            Self::DisableKeep => "disable_keep",
            Self::DisableRemove => "disable_remove",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessKind {
    Allow,
    Deny,
}

impl AccessKind {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" | "allowed" | "grant" => Ok(Self::Allow),
            "deny" | "denied" => Ok(Self::Deny),
            other => Err(format!("invalid access_type '{other}' (expected 'allow' or 'deny')")),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

/// JSON input entry for `--s2c-acl-apply <json_file_or_inline>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AclEntrySpec {
    pub principal: String,
    #[serde(default = "default_allow_str")]
    pub access_type: String,
    pub mask: u32,
    #[serde(default)]
    pub inherit_flags: Option<u32>,
}

fn default_allow_str() -> String {
    "allow".to_owned()
}

/// Complete JSON request contract for `--s2c-acl-apply`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AclApplyRequest {
    pub path: String,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub inheritance: Option<String>,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub entries: Vec<AclEntrySpec>,
    /// Set by interactive UIs when the user edited the complete list of principals (e.g. deleted one).
    #[serde(default)]
    pub replace_all: Option<bool>,
}

impl AclApplyRequest {
    /// Parses either a path to a UTF-8 JSON file (with or without UTF-8 BOM) or an inline JSON object.
    pub fn load_from_arg(arg: &str) -> Result<Self, String> {
        let trimmed = arg.trim();
        let raw_json = if trimmed.starts_with('{') {
            trimmed.to_owned()
        } else {
            let p = Path::new(trimmed.trim_matches('"'));
            let lp = to_win32_long_path(p);
            std::fs::read_to_string(&lp)
                .or_else(|_| std::fs::read_to_string(p))
                .map_err(|e| format!("failed to read ACL JSON '{}': {e}", p.display()))?
        };
        let clean = raw_json.trim_start_matches('\u{feff}').trim();
        serde_json::from_str::<Self>(clean)
            .map_err(|e| format!("invalid ACL JSON payload: {e}"))
    }
}

/// Standard 6-row Windows NTFS permissions matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StdPerm {
    FullControl,
    Modify,
    ReadAndExecute,
    ListFolderContents,
    Read,
    Write,
}

impl StdPerm {
    pub const ALL: [Self; 6] = [
        Self::FullControl,
        Self::Modify,
        Self::ReadAndExecute,
        Self::ListFolderContents,
        Self::Read,
        Self::Write,
    ];

    pub const fn mask(self) -> u32 {
        match self {
            Self::FullControl => MASK_FULL_CONTROL,
            Self::Modify => MASK_MODIFY,
            Self::ReadAndExecute => MASK_READ_EXECUTE,
            Self::ListFolderContents => MASK_LIST_FOLDER,
            Self::Read => MASK_READ,
            Self::Write => MASK_WRITE,
        }
    }

    pub const fn l10n_key(self) -> &'static str {
        match self {
            Self::FullControl => "sec.perm_full",
            Self::Modify => "sec.perm_modify",
            Self::ReadAndExecute => "sec.perm_rx",
            Self::ListFolderContents => "sec.perm_list",
            Self::Read => "sec.perm_read",
            Self::Write => "sec.perm_write",
        }
    }

    pub fn is_checked(self, raw_mask: u32, is_dir: bool) -> bool {
        let m = normalize_access_mask(raw_mask);
        match self {
            Self::FullControl => (m & MASK_FULL_CONTROL) == MASK_FULL_CONTROL,
            Self::Modify => (m & MASK_MODIFY) == MASK_MODIFY,
            Self::ReadAndExecute => (m & MASK_READ_EXECUTE) == MASK_READ_EXECUTE,
            Self::ListFolderContents => is_dir && (m & MASK_LIST_FOLDER) == MASK_LIST_FOLDER,
            Self::Read => (m & MASK_READ) == MASK_READ,
            Self::Write => (m & MASK_WRITE_BITS_CORE) == MASK_WRITE_BITS_CORE,
        }
    }
}

/// Maps Win32 generic rights (`GENERIC_ALL`, `GENERIC_READ`, `GENERIC_WRITE`, `GENERIC_EXECUTE`)
/// into specific file/directory access bits so system ACEs (`0x10000000`) decode accurately.
pub fn normalize_access_mask(raw_mask: u32) -> u32 {
    let mut m = raw_mask;
    if (m & 0xF000_0000) != 0 {
        unsafe {
            MapGenericMask(&mut m, &FILE_GENERIC_MAPPING);
        }
    }
    m
}

/// Returns `true` when `raw_mask` carries non-zero access bits not covered by the checked standard permissions.
pub fn has_special_permissions(raw_mask: u32, is_dir: bool) -> bool {
    let m = normalize_access_mask(raw_mask);
    if m == 0 {
        return false;
    }
    let mut covered = 0u32;
    for p in StdPerm::ALL {
        if p == StdPerm::ListFolderContents && !is_dir {
            continue;
        }
        if p.is_checked(m, is_dir) {
            covered |= p.mask();
        }
    }
    // Ignore bare SYNCHRONIZE (0x0010_0000) residual when checking leftover bits
    (m & !covered & !0x0010_0000) != 0
}

/// Applies Windows Security-tab cascade semantics when checking or unchecking a standard permission box.
pub fn toggle_std_perm_mask(current_raw: u32, perm: StdPerm, enable: bool) -> u32 {
    let mut m = normalize_access_mask(current_raw);
    if enable {
        match perm {
            StdPerm::FullControl => {
                m |= MASK_FULL_CONTROL;
            }
            StdPerm::Modify => {
                m |= MASK_MODIFY | MASK_READ_EXECUTE | MASK_READ | MASK_WRITE;
            }
            StdPerm::ReadAndExecute | StdPerm::ListFolderContents => {
                m |= MASK_READ_EXECUTE | MASK_READ;
            }
            StdPerm::Read => {
                m |= MASK_READ;
            }
            StdPerm::Write => {
                m |= MASK_WRITE;
            }
        }
    } else {
        // Clearing any lower permission must first clear FullControl/Modify supersets cleanly.
        match perm {
            StdPerm::FullControl => {
                // Keep Modify if it was implied, drop WRITE_DAC | WRITE_OWNER | FILE_DELETE_CHILD
                m &= !0x000C_0040;
            }
            StdPerm::Modify => {
                // Drop FullControl + DELETE + Write bits, keeping Read & Execute if present
                m &= !(0x000C_0040 | 0x0001_0000 | MASK_WRITE_BITS_CORE);
            }
            StdPerm::ReadAndExecute | StdPerm::ListFolderContents => {
                // Drop FullControl, Modify, and Execute bit (0x20), keeping Read/Write if separate
                m &= !(0x000D_0060);
            }
            StdPerm::Read => {
                // Drop FullControl, Modify, Read & Execute, and Read bits
                m &= !(0x000D_0040 | MASK_READ_EXECUTE);
                if (m & MASK_WRITE_BITS_CORE) != 0 {
                    m |= 0x0010_0000; // retain SYNCHRONIZE for Write
                }
            }
            StdPerm::Write => {
                m &= !(0x000D_0040 | MASK_WRITE_BITS_CORE);
            }
        }
        if (m & !0x0010_0000) == 0 {
            m = 0;
        }
    }
    m
}

/// Short human summary of an access mask (e.g. `"完全控制"` / `"Full Control"`).
pub fn summarize_mask(raw_mask: u32, is_dir: bool, lang: super::l10n::ShellLang) -> String {
    let m = normalize_access_mask(raw_mask);
    if StdPerm::FullControl.is_checked(m, is_dir) {
        return security_text(lang, "Full control").to_owned();
    }
    if StdPerm::Modify.is_checked(m, is_dir) {
        return security_text(lang, "Modify").to_owned();
    }
    let rx = StdPerm::ReadAndExecute.is_checked(m, is_dir);
    let rd = StdPerm::Read.is_checked(m, is_dir);
    let wr = StdPerm::Write.is_checked(m, is_dir);
    match (rx, rd, wr) {
        (true, _, true) => security_text(lang, "Read, execute & write").to_owned(),
        (true, _, false) => security_text(lang, "Read & execute").to_owned(),
        (false, true, true) => security_text(lang, "Read & write").to_owned(),
        (false, true, false) => security_text(lang, "Read").to_owned(),
        (false, false, true) => security_text(lang, "Write").to_owned(),
        _ => security_text(lang, "Special").to_owned(),
    }
}

/// Locale-aware short summary for the GPUI Properties NTFS card.
pub fn summarize_mask_ui(raw_mask: u32, is_dir: bool) -> &'static str {
    let m = normalize_access_mask(raw_mask);
    if StdPerm::FullControl.is_checked(m, is_dir) {
        super::l10n::tr_ui("sec.perm_full")
    } else if StdPerm::Modify.is_checked(m, is_dir) {
        super::l10n::tr_ui("sec.perm_modify")
    } else if StdPerm::ReadAndExecute.is_checked(m, is_dir) {
        super::l10n::tr_ui("sec.perm_rx")
    } else if StdPerm::Read.is_checked(m, is_dir) {
        super::l10n::tr_ui("sec.perm_read")
    } else if StdPerm::Write.is_checked(m, is_dir) {
        super::l10n::tr_ui("sec.perm_write")
    } else {
        super::l10n::tr_ui("sec.perm_special")
    }
}

/// Safe factory for well-known preset principals (`0` = Users, `1` = Everyone,
/// `2` = Authenticated Users, `3+` = Administrators).
pub fn build_preset_principal_row(preset: u8, is_dir: bool) -> (&'static str, NtfsPrincipalRow) {
    let (sid, fallback_label, default_mask) = match preset {
        0 => ("S-1-5-32-545", r"BUILTIN\Users", MASK_MODIFY),
        1 => ("S-1-1-0", "Everyone", MASK_READ_EXECUTE),
        2 => (
            "S-1-5-11",
            r"NT AUTHORITY\Authenticated Users",
            MASK_MODIFY,
        ),
        _ => ("S-1-5-32-544", r"BUILTIN\Administrators", MASK_FULL_CONTROL),
    };
    let friendly = resolve_principal_sid(sid)
        .ok()
        .map(|mut b| psid_to_friendly_name(b.as_mut_ptr().cast()))
        .unwrap_or_else(|| fallback_label.to_owned());
    (
        sid,
        NtfsPrincipalRow {
            sid: sid.to_owned(),
            display_name: friendly,
            access_kind: AccessKind::Allow,
            mask: default_mask,
            inherit_flags: if is_dir {
                DEFAULT_DIR_INHERIT_FLAGS
            } else {
                0
            },
            is_inherited: false,
        },
    )
}

/// One principal row displayed and edited in both the GPUI Security Card and the Win32 NTFS window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NtfsPrincipalRow {
    pub sid: String,
    pub display_name: String,
    pub access_kind: AccessKind,
    pub mask: u32,
    pub inherit_flags: u32,
    pub is_inherited: bool,
}

/// Full NTFS security snapshot for a file, folder, or drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NtfsSecuritySnapshot {
    pub path: PathBuf,
    pub is_dir: bool,
    pub owner_sid: String,
    pub owner_display: String,
    pub dacl_protected: bool,
    pub inheritance_mode: InheritanceMode,
    pub principals: Vec<NtfsPrincipalRow>,
}

impl NtfsSecuritySnapshot {
    /// Converts the current UI snapshot state into an [`AclApplyRequest`] ready to apply.
    pub fn to_apply_request(&self, owner_override: Option<String>, recursive: bool) -> AclApplyRequest {
        let entries = self
            .principals
            .iter()
            .filter(|row| {
                // When re-enabling inheritance or removing inherited ACEs, drop old inherited rows
                // so they are not duplicated as explicit ACEs.
                if row.is_inherited
                    && matches!(
                        self.inheritance_mode,
                        InheritanceMode::Enable | InheritanceMode::DisableRemove
                    )
                {
                    return false;
                }
                normalize_access_mask(row.mask) != 0
            })
            .map(|row| AclEntrySpec {
                principal: row.sid.clone(),
                access_type: row.access_kind.as_str().to_owned(),
                mask: normalize_access_mask(row.mask),
                inherit_flags: Some(if self.is_dir {
                    if row.inherit_flags == 0 {
                        DEFAULT_DIR_INHERIT_FLAGS
                    } else {
                        row.inherit_flags & 0x0F
                    }
                } else {
                    0
                }),
            })
            .collect();

        AclApplyRequest {
            path: self.path.to_string_lossy().into_owned(),
            owner: owner_override,
            inheritance: Some(self.inheritance_mode.as_str().to_owned()),
            recursive,
            entries,
            replace_all: Some(true),
        }
    }
}

// ───────────────────────────── SG-05 Path, Reparse & System Root Guards ─────────────────────────────

/// Strips `\\?\UNC\` -> `\\` and `\\?\` -> `""` for display and legacy Shell32 APIs.
pub fn strip_verbatim_prefix(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if let Some(rest) = trimmed
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| trimmed.strip_prefix(r"\\?\unc\"))
    {
        format!(r"\\{rest}")
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Lexically resolves `.` and `..` without touching the filesystem or following reparse points.
pub fn lexical_clean_path(raw: &Path) -> PathBuf {
    let stripped = strip_verbatim_prefix(&raw.to_string_lossy()).replace('/', r"\");
    let p = Path::new(&stripped);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Prefix(pref) => out.push(pref.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = out
                    .components()
                    .next_back()
                    .is_some_and(|c| matches!(c, Component::Normal(_)));
                if can_pop {
                    out.pop();
                }
            }
            Component::Normal(seg) => out.push(seg),
        }
    }
    out
}

/// Converts paths `>= 248` UTF-16 code units (or paths with trailing spaces/dots) into Win32
/// extended-length `\\?\C:\...` or `\\?\UNC\server\share\...` form (`SG-05`).
pub fn to_win32_long_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.starts_with(r"\\?\") || trimmed.starts_with(r"\\.\") {
        return trimmed.replace('/', r"\");
    }
    let cleaned = lexical_clean_path(Path::new(trimmed))
        .to_string_lossy()
        .into_owned();
    let utf16_len = cleaned.encode_utf16().count();
    if utf16_len < 248 {
        return cleaned;
    }
    if let Some(unc_tail) = cleaned.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc_tail}")
    } else if cleaned.as_bytes().get(1) == Some(&b':') {
        format!(r"\\?\{cleaned}")
    } else if let Ok(cwd) = std::env::current_dir() {
        let abs = lexical_clean_path(&cwd.join(&cleaned))
            .to_string_lossy()
            .into_owned();
        if abs.as_bytes().get(1) == Some(&b':') {
            format!(r"\\?\{abs}")
        } else {
            abs
        }
    } else {
        cleaned
    }
}

/// Pure predicate checking `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`).
pub const fn is_reparse_point_attr(attrs: u32) -> bool {
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

/// Queries raw Win32 attributes via `GetFileAttributesW` (NEVER follows symlinks or junctions).
pub fn query_raw_attributes(path: &Path) -> Option<u32> {
    let lp = to_win32_long_path(path);
    let w = wide(&lp);
    let attr = unsafe { GetFileAttributesW(w.as_ptr()) };
    (attr != INVALID_FILE_ATTRIBUTES).then_some(attr)
}

/// Anti-footgun check for `--s2c-take-ownership`: returns `true` if `path` resolves to any drive
/// root (`X:\`) or critical OS root (`C:\Windows`, `System32`, `SysWOW64`, `WinSxS`,
/// `Program Files`, `Program Files (x86)`, `Users`).
pub fn is_protected_system_path(path: &Path) -> bool {
    let cleaned = lexical_clean_path(path).to_string_lossy().into_owned();
    let norm = cleaned.trim().trim_end_matches('\\').to_ascii_lowercase();
    if norm.is_empty() {
        return false;
    }
    // Bare drive root `c:` (from `C:\` after trimming trailing `\`)
    let bytes = norm.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    // Check relative to any drive letter `X:\...` and `%SystemRoot%`
    if bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        let tail = &norm[3..];
        if matches!(
            tail,
            "windows"
                | r"windows\system32"
                | r"windows\syswow64"
                | r"windows\winsxs"
                | "program files"
                | "program files (x86)"
                | "users"
        ) {
            return true;
        }
    }
    if let Ok(sysroot) = std::env::var("SystemRoot") {
        let sr = sysroot.trim().trim_end_matches('\\').to_ascii_lowercase();
        if !sr.is_empty()
            && (norm == sr
                || norm == format!(r"{sr}\system32")
                || norm == format!(r"{sr}\syswow64")
                || norm == format!(r"{sr}\winsxs"))
        {
            return true;
        }
    }
    false
}

// ───────────────────────────── SID & Privilege Primitives ─────────────────────────────

/// Enables `SeTakeOwnershipPrivilege`, `SeRestorePrivilege`, `SeBackupPrivilege`, and
/// `SeSecurityPrivilege` on the current process token (best-effort; ignores unheld privileges).
pub fn enable_security_privileges() {
    let mut h_tok: HANDLE = null_mut();
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut h_tok,
        )
    } == 0
        || h_tok.is_null()
    {
        return;
    }
    for priv_name in [
        "SeTakeOwnershipPrivilege",
        "SeRestorePrivilege",
        "SeBackupPrivilege",
        "SeSecurityPrivilege",
    ] {
        let wn = wide(priv_name);
        let mut luid = LUID::default();
        if unsafe { LookupPrivilegeValueW(null(), wn.as_ptr(), &mut luid) } != 0 {
            let tp = TOKEN_PRIVILEGES_1 {
                privilege_count: 1,
                privileges: [LUID_AND_ATTRIBUTES {
                    luid,
                    attributes: SE_PRIVILEGE_ENABLED,
                }],
            };
            unsafe {
                let _ = AdjustTokenPrivileges(
                    h_tok,
                    0,
                    &tp,
                    size_of::<TOKEN_PRIVILEGES_1>() as u32,
                    null_mut(),
                    null_mut(),
                );
            }
        }
    }
    unsafe {
        let _ = CloseHandle(h_tok);
    }
}

fn copy_raw_psid(psid: *mut c_void) -> Option<Vec<u8>> {
    if psid.is_null() || unsafe { IsValidSid(psid) } == 0 {
        return None;
    }
    let len = unsafe { GetLengthSid(psid) };
    if !(8..=256).contains(&len) {
        return None;
    }
    let mut out = vec![0u8; len as usize];
    let ok = unsafe { CopySid(len, out.as_mut_ptr().cast(), psid) };
    (ok != 0).then_some(out)
}

pub fn psid_to_string_sid(psid: *mut c_void) -> Option<String> {
    if psid.is_null() || unsafe { IsValidSid(psid) } == 0 {
        return None;
    }
    let mut str_ptr: *mut u16 = null_mut();
    if unsafe { ConvertSidToStringSidW(psid, &mut str_ptr) } == 0 || str_ptr.is_null() {
        return None;
    }
    let _free = LocalFreeGuard(str_ptr.cast());
    let mut len = 0usize;
    while unsafe { *str_ptr.add(len) } != 0 && len < 256 {
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(str_ptr, len) };
    Some(String::from_utf16_lossy(slice))
}

pub fn sid_bytes_to_string(sid_bytes: &[u8]) -> Option<String> {
    psid_to_string_sid(sid_bytes.as_ptr().cast_mut().cast())
}

pub fn psid_to_friendly_name(psid: *mut c_void) -> String {
    let fallback = psid_to_string_sid(psid).unwrap_or_else(|| "S-1-0-0".to_owned());
    if psid.is_null() || unsafe { IsValidSid(psid) } == 0 {
        return fallback;
    }
    let mut name_len = 256u32;
    let mut dom_len = 256u32;
    let mut name_buf = vec![0u16; name_len as usize];
    let mut dom_buf = vec![0u16; dom_len as usize];
    let mut sid_use = 0u32;
    let ok = unsafe {
        LookupAccountSidW(
            null(),
            psid,
            name_buf.as_mut_ptr(),
            &mut name_len,
            dom_buf.as_mut_ptr(),
            &mut dom_len,
            &mut sid_use,
        )
    };
    if ok == 0 {
        return fallback;
    }
    let acct = from_wide_nul(&name_buf);
    let dom = from_wide_nul(&dom_buf);
    if acct.is_empty() {
        fallback
    } else if dom.is_empty() {
        acct
    } else {
        format!(r"{dom}\{acct}")
    }
}

/// Maps well-known English/localized principal aliases to canonical string SIDs or `WELL_KNOWN_SID_TYPE`.
fn well_known_alias_sid(principal: &str) -> Option<&'static str> {
    match principal.trim().trim_start_matches('*').to_ascii_lowercase().as_str() {
        "administrators" | r"builtin\administrators" => Some("S-1-5-32-544"),
        "users" | r"builtin\users" => Some("S-1-5-32-545"),
        "guests" | r"builtin\guests" => Some("S-1-5-32-546"),
        "system" | r"nt authority\system" | "localsystem" => Some("S-1-5-18"),
        "local service" | r"nt authority\local service" => Some("S-1-5-19"),
        "network service" | r"nt authority\network service" => Some("S-1-5-20"),
        "authenticated users" | r"nt authority\authenticated users" => Some("S-1-5-11"),
        "everyone" | "world" => Some("S-1-1-0"),
        "creator owner" => Some("S-1-3-0"),
        "trustedinstaller" | r"nt service\trustedinstaller" => {
            Some("S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464")
        }
        _ => None,
    }
}

/// Resolves any string SID (`S-1-...` or `*S-1-...`), well-known alias, or Windows account name
/// into owned raw Win32 `SID` bytes (`Vec<u8>`).
pub fn resolve_principal_sid(principal: &str) -> Result<Vec<u8>, String> {
    let clean = principal.trim().trim_start_matches('*').trim();
    if clean.is_empty() {
        return Err("principal cannot be empty".to_owned());
    }

    let candidate_sddl = well_known_alias_sid(clean).unwrap_or(clean);
    if candidate_sddl.len() > 4
        && (candidate_sddl.starts_with("S-1-") || candidate_sddl.starts_with("s-1-"))
    {
        let ws = wide(&candidate_sddl.to_ascii_uppercase());
        let mut raw_sid: *mut c_void = null_mut();
        if unsafe { ConvertStringSidToSidW(ws.as_ptr(), &mut raw_sid) } != 0 && !raw_sid.is_null() {
            let _free = LocalFreeGuard(raw_sid);
            if let Some(bytes) = copy_raw_psid(raw_sid) {
                return Ok(bytes);
            }
        }
    }

    // Fallback well-known SID via CreateWellKnownSid for Administrators (26), Users (27), System (22), Everyone (1)
    let wk_type = match clean.to_ascii_lowercase().as_str() {
        "everyone" => Some(1u32),
        "system" | r"nt authority\system" => Some(22u32),
        "administrators" | r"builtin\administrators" => Some(26u32),
        "users" | r"builtin\users" => Some(27u32),
        "authenticated users" => Some(17u32),
        _ => None,
    };
    if let Some(ty) = wk_type {
        let mut buf = [0u8; 68];
        let mut cb = buf.len() as u32;
        if unsafe { CreateWellKnownSid(ty, null_mut(), buf.as_mut_ptr().cast(), &mut cb) } != 0 {
            if let Some(bytes) = copy_raw_psid(buf.as_mut_ptr().cast()) {
                return Ok(bytes);
            }
        }
    }

    // Account name resolution via LookupAccountNameW
    let wn = wide(clean);
    let mut cb_sid = 0u32;
    let mut cch_dom = 0u32;
    let mut sid_use = 0u32;
    unsafe {
        let _ = LookupAccountNameW(
            null(),
            wn.as_ptr(),
            null_mut(),
            &mut cb_sid,
            null_mut(),
            &mut cch_dom,
            &mut sid_use,
        );
    }
    if cb_sid > 0 && cb_sid <= 256 {
        let mut sid_buf = vec![0u8; cb_sid as usize];
        let mut dom_buf = vec![0u16; (cch_dom as usize).max(1)];
        let ok = unsafe {
            LookupAccountNameW(
                null(),
                wn.as_ptr(),
                sid_buf.as_mut_ptr().cast(),
                &mut cb_sid,
                dom_buf.as_mut_ptr(),
                &mut cch_dom,
                &mut sid_use,
            )
        };
        if ok != 0
            && let Some(bytes) = copy_raw_psid(sid_buf.as_mut_ptr().cast())
        {
            return Ok(bytes);
        }
    }

    Err(format!(
        "unable to resolve principal '{principal}' (win32 err={})",
        unsafe { GetLastError() }
    ))
}

// ───────────────────────────── Raw ACL Parsing & Construction ─────────────────────────────

#[derive(Clone, Debug)]
struct ParsedAce {
    sid_bytes: Vec<u8>,
    sid_str: String,
    access_kind: AccessKind,
    mask: u32,
    flags: u8,
}

impl ParsedAce {
    const fn is_inherited(&self) -> bool {
        (self.flags & INHERITED_ACE) != 0
    }
}

fn parse_raw_dacl(dacl: *mut c_void) -> Vec<ParsedAce> {
    if dacl.is_null() {
        return Vec::new();
    }
    let mut size_info = ACL_SIZE_INFORMATION::default();
    let ok = unsafe {
        GetAclInformation(
            dacl,
            (&raw mut size_info).cast(),
            size_of::<ACL_SIZE_INFORMATION>() as u32,
            ACL_SIZE_INFORMATION_CLASS,
        )
    };
    if ok == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(size_info.ace_count as usize);
    for idx in 0..size_info.ace_count {
        let mut ace_ptr: *mut c_void = null_mut();
        if unsafe { GetAce(dacl, idx, &mut ace_ptr) } == 0 || ace_ptr.is_null() {
            continue;
        }
        let hdr = unsafe { *(ace_ptr.cast::<ACE_HEADER>()) };
        let access_kind = match hdr.ace_type {
            ACCESS_ALLOWED_ACE_TYPE => AccessKind::Allow,
            ACCESS_DENIED_ACE_TYPE => AccessKind::Deny,
            _ => continue,
        };
        let ace = ace_ptr.cast::<ACCESS_ALLOWED_ACE>();
        let mask = unsafe { (*ace).mask };
        let psid = unsafe { (&raw mut (*ace).sid_start).cast::<c_void>() };
        let Some(sid_bytes) = copy_raw_psid(psid) else {
            continue;
        };
        let Some(sid_str) = psid_to_string_sid(psid) else {
            continue;
        };
        out.push(ParsedAce {
            sid_bytes,
            sid_str,
            access_kind,
            mask,
            flags: hdr.ace_flags,
        });
    }
    out
}

/// Builds a canonical 4-byte-aligned Win32 `ACL` buffer (`DENY` explicit ACEs first, `ALLOW`
/// explicit ACEs second) suitable for passing directly to `SetNamedSecurityInfoW`.
fn build_canonical_acl(aces: &[ParsedAce], is_dir: bool) -> Result<Vec<u8>, String> {
    let mut ordered: Vec<&ParsedAce> = aces
        .iter()
        .filter(|a| a.mask != 0 && !a.sid_bytes.is_empty())
        .collect();
    // Canonical DACL order: explicit AccessDenied before explicit AccessAllowed.
    ordered.sort_by_key(|a| match a.access_kind {
        AccessKind::Deny => 0u8,
        AccessKind::Allow => 1u8,
    });

    let mut total_bytes = size_of::<ACL_HEADER>();
    for ace in &ordered {
        // ACCESS_ALLOWED_ACE / ACCESS_DENIED_ACE size = sizeof(ACE_HEADER)(4) + sizeof(ACCESS_MASK)(4) + GetLengthSid
        let ace_len = 8 + ace.sid_bytes.len();
        total_bytes += (ace_len + 3) & !3;
    }
    // Add generous padding and align to 4 bytes; even an empty DACL needs valid ACL header (8 bytes).
    total_bytes = ((total_bytes + 16) + 3) & !3;
    let mut acl_buf = vec![0u8; total_bytes];
    if unsafe { InitializeAcl(acl_buf.as_mut_ptr().cast(), total_bytes as u32, ACL_REVISION) } == 0
    {
        return Err(format!("InitializeAcl failed (err={})", unsafe {
            GetLastError()
        }));
    }

    for ace in ordered {
        // Never write INHERITED_ACE bit into an explicit ACL; container inherit bits apply only to directories.
        let clean_flags = if is_dir {
            u32::from(ace.flags & !INHERITED_ACE)
        } else {
            0u32
        };
        let mut sid_copy = ace.sid_bytes.clone();
        let ok = match ace.access_kind {
            AccessKind::Deny => unsafe {
                AddAccessDeniedAceEx(
                    acl_buf.as_mut_ptr().cast(),
                    ACL_REVISION,
                    clean_flags,
                    ace.mask,
                    sid_copy.as_mut_ptr().cast(),
                )
            },
            AccessKind::Allow => unsafe {
                AddAccessAllowedAceEx(
                    acl_buf.as_mut_ptr().cast(),
                    ACL_REVISION,
                    clean_flags,
                    ace.mask,
                    sid_copy.as_mut_ptr().cast(),
                )
            },
        };
        if ok == 0 {
            return Err(format!("AddAccess*AceEx failed (err={})", unsafe {
                GetLastError()
            }));
        }
    }
    Ok(acl_buf)
}

// ───────────────────────────── Reading NTFS Security Snapshot ─────────────────────────────

/// Reads the live Owner, DACL protection state, and merged principal permission rows of `path`.
pub fn read_ntfs_security(path: &Path) -> Result<NtfsSecuritySnapshot, String> {
    enable_security_privileges();
    let long_p = to_win32_long_path(path);
    let attrs = query_raw_attributes(path).ok_or_else(|| {
        format!(
            "target '{}' does not exist or is inaccessible",
            path.display()
        )
    })?;
    let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;

    let wp = wide(&long_p);
    let mut psid_owner: *mut c_void = null_mut();
    let mut p_dacl: *mut c_void = null_mut();
    let mut p_sd: *mut c_void = null_mut();
    let rc = unsafe {
        GetNamedSecurityInfoW(
            wp.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut psid_owner,
            null_mut(),
            &mut p_dacl,
            null_mut(),
            &mut p_sd,
        )
    };
    if rc != 0 {
        return Err(format!(
            "GetNamedSecurityInfoW failed for '{}' (win32 err={rc})",
            path.display()
        ));
    }
    let _sd_guard = LocalFreeGuard(p_sd);

    let owner_sid = psid_to_string_sid(psid_owner).unwrap_or_else(|| "S-1-5-32-544".to_owned());
    let owner_display = psid_to_friendly_name(psid_owner);

    let mut ctrl: u16 = 0;
    let mut rev: u32 = 0;
    let _ = unsafe { GetSecurityDescriptorControl(p_sd, &mut ctrl, &mut rev) };
    let dacl_protected = (ctrl & SE_DACL_PROTECTED) != 0;

    let raw_aces = parse_raw_dacl(p_dacl);
    let mut principals: Vec<NtfsPrincipalRow> = Vec::new();
    for ace in raw_aces {
        let norm_mask = normalize_access_mask(ace.mask);
        if norm_mask == 0 {
            continue;
        }
        let is_inh = ace.is_inherited();
        let inh_flags = u32::from(ace.flags & !INHERITED_ACE);
        // Merge split ACEs (e.g. Windows' `CREATOR OWNER` / `Users` IO-only + this-folder pair)
        // that share `(sid, access_kind, is_inherited)`.
        if let Some(existing) = principals.iter_mut().find(|r| {
            r.sid.eq_ignore_ascii_case(&ace.sid_str)
                && r.access_kind == ace.access_kind
                && r.is_inherited == is_inh
        }) {
            existing.mask |= norm_mask;
            existing.inherit_flags |= inh_flags;
        } else {
            let mut sid_mut = ace.sid_bytes;
            let friendly = psid_to_friendly_name(sid_mut.as_mut_ptr().cast());
            principals.push(NtfsPrincipalRow {
                sid: ace.sid_str,
                display_name: friendly,
                access_kind: ace.access_kind,
                mask: norm_mask,
                inherit_flags: inh_flags,
                is_inherited: is_inh,
            });
        }
    }

    Ok(NtfsSecuritySnapshot {
        path: lexical_clean_path(path),
        is_dir,
        owner_sid,
        owner_display,
        dacl_protected,
        inheritance_mode: if dacl_protected {
            InheritanceMode::DisableKeep
        } else {
            InheritanceMode::Enable
        },
        principals,
    })
}

// ───────────────────────────── Writing NTFS Security & Recursive Walk ─────────────────────────────

fn set_named_or_handle_security(
    path: &Path,
    sec_info: u32,
    owner_psid: *mut c_void,
    dacl_ptr: *mut c_void,
) -> Result<(), u32> {
    let lp = to_win32_long_path(path);
    let mut wp = wide(&lp);
    let rc = unsafe {
        SetNamedSecurityInfoW(
            wp.as_mut_ptr(),
            SE_FILE_OBJECT,
            sec_info,
            owner_psid,
            null_mut(),
            dacl_ptr,
            null_mut(),
        )
    };
    if rc == 0 {
        return Ok(());
    }

    // Fallback via CreateFileW(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
    // so SeRestorePrivilege / SeTakeOwnershipPrivilege works even on locked TrustedInstaller objects.
    const READ_CONTROL: u32 = 0x0002_0000;
    const WRITE_DAC: u32 = 0x0004_0000;
    const WRITE_OWNER: u32 = 0x0008_0000;
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    let mut desired = 0u32;
    if (sec_info & OWNER_SECURITY_INFORMATION) != 0 {
        desired |= WRITE_OWNER;
    }
    if (sec_info & DACL_SECURITY_INFORMATION) != 0 {
        desired |= WRITE_DAC | READ_CONTROL;
    }
    let h = unsafe {
        CreateFileW(
            wp.as_ptr(),
            desired,
            FILE_SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if h.is_null() || (h as isize) == -1 {
        return Err(rc);
    }
    let rc2 = unsafe {
        SetSecurityInfo(
            h,
            SE_FILE_OBJECT,
            sec_info,
            owner_psid,
            null_mut(),
            dacl_ptr,
            null_mut(),
        )
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    if rc2 == 0 { Ok(()) } else { Err(rc) }
}

/// Enumerates direct child items of `dir` using `FindFirstFileW` (`\\?\...`), strictly filtering out
/// `.` / `..` AND any entry with `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`) so directory junctions
/// (`mklink /J`) and symlinks are never entered or modified!
fn list_non_reparse_children(dir: &Path) -> Vec<(PathBuf, u32)> {
    let base_long = to_win32_long_path(dir);
    let pattern = format!(r"{}\*", base_long.trim_end_matches('\\'));
    let wp = wide(&pattern);
    let mut fd: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let h = unsafe { FindFirstFileW(wp.as_ptr(), &mut fd) };
    if h.is_null() || (h as isize) == -1 {
        return Vec::new();
    }
    let _guard = FindCloseGuard(h);
    let mut children = Vec::new();
    loop {
        let name = from_wide_nul(&fd.c_file_name);
        if name != "." && name != ".." && !name.is_empty() {
            let attr = fd.dw_file_attributes;
            if !is_reparse_point_attr(attr) {
                let child_path = dir.join(&name);
                // Belt-and-suspenders: re-verify via GetFileAttributesW before admitting child
                if let Some(live_attr) = query_raw_attributes(&child_path)
                    && !is_reparse_point_attr(live_attr)
                {
                    children.push((child_path, live_attr));
                }
            }
        }
        if unsafe { FindNextFileW(h, &mut fd) } == 0 {
            break;
        }
    }
    children
}

#[derive(Clone)]
struct ResolvedEntry {
    sid_bytes: Vec<u8>,
    sid_str: String,
    access_kind: AccessKind,
    mask: u32,
    inherit_flags: Option<u32>,
}

fn apply_acl_single_node(
    node: &Path,
    is_dir: bool,
    owner_sid: Option<&[u8]>,
    inh_mode: InheritanceMode,
    resolved_entries: &[ResolvedEntry],
    replace_all: bool,
) -> Result<(), u32> {
    if let Some(owner) = owner_sid {
        set_named_or_handle_security(
            node,
            OWNER_SECURITY_INFORMATION,
            owner.as_ptr().cast_mut().cast(),
            null_mut(),
        )?;
    }

    // Read current DACL so we can preserve non-overridden explicit ACEs (unless replace_all)
    // and convert inherited ACEs when `inh_mode == DisableKeep`!
    let lp = to_win32_long_path(node);
    let wp = wide(&lp);
    let mut cur_dacl: *mut c_void = null_mut();
    let mut cur_sd: *mut c_void = null_mut();
    let existing_aces = if unsafe {
        GetNamedSecurityInfoW(
            wp.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut cur_dacl,
            null_mut(),
            &mut cur_sd,
        )
    } == 0
    {
        let _g = LocalFreeGuard(cur_sd);
        parse_raw_dacl(cur_dacl)
    } else {
        Vec::new()
    };

    let specified_sids: Vec<&str> = resolved_entries
        .iter()
        .map(|e| e.sid_str.as_str())
        .collect();
    let mut final_aces: Vec<ParsedAce> = Vec::new();

    if !replace_all {
        for old in existing_aces {
            let overridden = specified_sids
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&old.sid_str));
            if overridden {
                continue;
            }
            if old.is_inherited() {
                if inh_mode == InheritanceMode::DisableKeep {
                    // Convert inherited ACE into explicit ACE!
                    final_aces.push(ParsedAce {
                        flags: old.flags & !INHERITED_ACE,
                        ..old
                    });
                }
            } else {
                final_aces.push(old);
            }
        }
    }

    for entry in resolved_entries {
        let flags = if is_dir {
            entry.inherit_flags.unwrap_or(DEFAULT_DIR_INHERIT_FLAGS) as u8 & !INHERITED_ACE
        } else {
            0u8
        };
        final_aces.push(ParsedAce {
            sid_bytes: entry.sid_bytes.clone(),
            sid_str: entry.sid_str.clone(),
            access_kind: entry.access_kind,
            mask: entry.mask,
            flags,
        });
    }

    let mut acl_buf = build_canonical_acl(&final_aces, is_dir).map_err(|_err| ERROR_ACCESS_DENIED)?;
    let sec_flags = DACL_SECURITY_INFORMATION
        | match inh_mode {
            InheritanceMode::Enable => UNPROTECTED_DACL_SECURITY_INFORMATION,
            InheritanceMode::DisableKeep | InheritanceMode::DisableRemove => {
                PROTECTED_DACL_SECURITY_INFORMATION
            }
        };
    set_named_or_handle_security(node, sec_flags, null_mut(), acl_buf.as_mut_ptr().cast())
}

/// Applies an [`AclApplyRequest`] directly in-process (returns `Err((win32_code, message))` on failure).
pub fn apply_acl_request(req: &AclApplyRequest) -> Result<usize, (u32, String)> {
    enable_security_privileges();
    let root = lexical_clean_path(Path::new(req.path.trim().trim_matches('"')));
    let root_attr = query_raw_attributes(&root).ok_or_else(|| {
        (
            2,
            format!("path '{}' does not exist", root.display()),
        )
    })?;
    if is_reparse_point_attr(root_attr) {
        return Err((
            50,
            format!(
                "refusing to modify reparse point / junction '{}'",
                root.display()
            ),
        ));
    }
    let root_is_dir = (root_attr & FILE_ATTRIBUTE_DIRECTORY) != 0;

    let owner_sid = match req
        .owner
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(o) => Some(resolve_principal_sid(o).map_err(|e| (1332, e))?),
        None => None,
    };

    let inh_mode = if let Some(m) = InheritanceMode::parse(req.inheritance.as_deref()) {
        m
    } else if req.inheritance.as_deref().is_some_and(|s| !s.trim().is_empty()) {
        return Err((
            87,
            format!("invalid inheritance mode: {:?}", req.inheritance),
        ));
    } else {
        // Preserve existing protection state if unspecified
        read_ntfs_security(&root)
            .map(|s| s.inheritance_mode)
            .unwrap_or(InheritanceMode::Enable)
    };

    let mut resolved = Vec::with_capacity(req.entries.len());
    for item in &req.entries {
        let kind = AccessKind::parse(&item.access_type).map_err(|e| (87, e))?;
        let sid_bytes = resolve_principal_sid(&item.principal).map_err(|e| (1332, e))?;
        let sid_str =
            sid_bytes_to_string(&sid_bytes).unwrap_or_else(|| item.principal.trim().to_owned());
        resolved.push(ResolvedEntry {
            sid_bytes,
            sid_str,
            access_kind: kind,
            mask: normalize_access_mask(item.mask),
            inherit_flags: item.inherit_flags,
        });
    }

    let replace_all = req.replace_all.unwrap_or(false);
    apply_acl_single_node(
        &root,
        root_is_dir,
        owner_sid.as_deref(),
        inh_mode,
        &resolved,
        replace_all,
    )
    .map_err(|code| {
        (
            code,
            format!(
                "SetNamedSecurityInfoW failed on '{}' (win32 err={code})",
                root.display()
            ),
        )
    })?;

    let mut touched = 1usize;
    if req.recursive && root_is_dir {
        // Depth-first traversal strictly skipping FILE_ATTRIBUTE_REPARSE_POINT (`SG-05`).
        // On every non-reparse child, ensure Owner (if requested) and explicit/unprotected DACL
        // inheritance from parent so previously-protected children also receive exact permissions!
        let mut stack = list_non_reparse_children(&root);
        while let Some((child, child_attr)) = stack.pop() {
            if is_reparse_point_attr(child_attr) {
                continue;
            }
            let child_is_dir = (child_attr & FILE_ATTRIBUTE_DIRECTORY) != 0;
            // Unprotect child and apply matching entries (or clean inherited propagation from parent).
            apply_acl_single_node(
                &child,
                child_is_dir,
                owner_sid.as_deref(),
                InheritanceMode::Enable,
                &resolved,
                true,
            )
            .map_err(|code| {
                (
                    code,
                    format!(
                        "recursive ACL apply failed on '{}' (win32 err={code})",
                        child.display()
                    ),
                )
            })?;
            touched += 1;
            if child_is_dir {
                stack.extend(list_non_reparse_children(&child));
            }
        }
    }

    Ok(touched)
}

/// Applies [`AclApplyRequest`], automatically elevating via `ShellExecuteExW("runas", explorer.exe, "--s2c-acl-apply <temp.json>")`
/// when unprivileged (`ERROR_ACCESS_DENIED` / `ERROR_PRIVILEGE_NOT_HELD`).
pub fn apply_acl_request_elevated_if_needed(req: &AclApplyRequest) -> Result<usize, String> {
    match apply_acl_request(req) {
        Ok(n) => Ok(n),
        Err((code, msg)) => {
            if !is_current_process_elevated()
                && matches!(code, ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD)
            {
                let json = serde_json::to_string_pretty(req)
                    .map_err(|e| format!("serialize temp ACL JSON: {e}"))?;
                let tmp = std::env::temp_dir().join(format!(
                    "s2c_acl_elev_{}_{}.json",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_nanos())
                ));
                std::fs::write(&tmp, json.as_bytes())
                    .map_err(|e| format!("write temp ACL JSON: {e}"))?;
                let rc = run_self_elevated_and_wait("--s2c-acl-apply", &tmp);
                let _ = std::fs::remove_file(&tmp);
                if rc == Ok(0) {
                    Ok(1)
                } else {
                    Err(format!("{msg} (elevated helper rc={rc:?})"))
                }
            } else {
                Err(msg)
            }
        }
    }
}

// ───────────────────────────── Super-Admin Take Ownership ─────────────────────────────

fn unlock_single_node_for_admins(
    path: &Path,
    attr: u32,
    admins_sid: &[u8],
    system_sid: &[u8],
) -> Result<(), u32> {
    let is_dir = (attr & FILE_ATTRIBUTE_DIRECTORY) != 0;
    let lp = to_win32_long_path(path);
    let wp = wide(&lp);

    // 1. Pre-clear ReadOnly if possible
    if (attr & FILE_ATTRIBUTE_READONLY) != 0 {
        let new_attr = (attr & !FILE_ATTRIBUTE_READONLY).max(FILE_ATTRIBUTE_NORMAL);
        unsafe {
            let _ = SetFileAttributesW(wp.as_ptr(), new_attr);
        }
    }

    // 2. Take Ownership -> BUILTIN\Administrators (S-1-5-32-544)
    set_named_or_handle_security(
        path,
        OWNER_SECURITY_INFORMATION,
        admins_sid.as_ptr().cast_mut().cast(),
        null_mut(),
    )?;

    // 3. Read existing DACL, purge ALL ACCESS_DENIED_ACE targeting Administrators/SYSTEM (and old
    // duplicate explicit Admins/SYSTEM ACEs), and grant explicit Administrators (OI)(CI)(F) + SYSTEM (OI)(CI)(F)!
    let mut cur_dacl: *mut c_void = null_mut();
    let mut cur_sd: *mut c_void = null_mut();
    let mut ctrl: u16 = 0;
    let existing = if unsafe {
        GetNamedSecurityInfoW(
            wp.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut cur_dacl,
            null_mut(),
            &mut cur_sd,
        )
    } == 0
    {
        let _g = LocalFreeGuard(cur_sd);
        let mut rev = 0u32;
        let _ = unsafe { GetSecurityDescriptorControl(cur_sd, &mut ctrl, &mut rev) };
        parse_raw_dacl(cur_dacl)
    } else {
        Vec::new()
    };

    let flags = if is_dir {
        OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
    } else {
        0
    };
    let mut new_aces = Vec::with_capacity(existing.len() + 2);
    new_aces.push(ParsedAce {
        sid_bytes: admins_sid.to_vec(),
        sid_str: "S-1-5-32-544".to_owned(),
        access_kind: AccessKind::Allow,
        mask: MASK_FULL_CONTROL,
        flags,
    });
    new_aces.push(ParsedAce {
        sid_bytes: system_sid.to_vec(),
        sid_str: "S-1-5-18".to_owned(),
        access_kind: AccessKind::Allow,
        mask: MASK_FULL_CONTROL,
        flags,
    });

    for ace in existing {
        let is_admins_or_sys = ace.sid_str.eq_ignore_ascii_case("S-1-5-32-544")
            || ace.sid_str.eq_ignore_ascii_case("S-1-5-18");
        if ace.access_kind == AccessKind::Deny && is_admins_or_sys {
            // Strip explicit/inherited DENY on Administrators or SYSTEM!
            continue;
        }
        if ace.is_inherited() {
            if (ctrl & SE_DACL_PROTECTED) != 0 {
                if !is_admins_or_sys {
                    new_aces.push(ParsedAce {
                        flags: ace.flags & !INHERITED_ACE,
                        ..ace
                    });
                }
            }
            continue;
        }
        if !is_admins_or_sys {
            new_aces.push(ace);
        }
    }

    let mut acl_buf = build_canonical_acl(&new_aces, is_dir).map_err(|_err| ERROR_ACCESS_DENIED)?;
    let dacl_info = DACL_SECURITY_INFORMATION
        | if (ctrl & SE_DACL_PROTECTED) != 0 {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
    set_named_or_handle_security(path, dacl_info, null_mut(), acl_buf.as_mut_ptr().cast())?;

    // 4. Ensure ReadOnly attribute is cleared now that DACL grants full write attributes access
    if (attr & FILE_ATTRIBUTE_READONLY) != 0 {
        let new_attr = (attr & !FILE_ATTRIBUTE_READONLY).max(FILE_ATTRIBUTE_NORMAL);
        unsafe {
            let _ = SetFileAttributesW(wp.as_ptr(), new_attr);
        }
    }
    Ok(())
}

/// Recursively takes ownership (`BUILTIN\Administrators` `S-1-5-32-544`), strips all `DENY` ACEs
/// against `Administrators`/`SYSTEM`, clears `FILE_ATTRIBUTE_READONLY`, and grants explicit
/// `Administrators:(OI)(CI)(F)` + `SYSTEM:(OI)(CI)(F)` while strictly skipping `FILE_ATTRIBUTE_REPARSE_POINT`.
pub fn take_super_admin_ownership_in_process(target: &Path) -> Result<usize, (u32, String)> {
    enable_security_privileges();
    let root = lexical_clean_path(target);
    let root_attr = query_raw_attributes(&root).ok_or_else(|| {
        (
            2,
            format!("path '{}' does not exist", root.display()),
        )
    })?;
    if is_reparse_point_attr(root_attr) {
        return Ok(0);
    }

    let admins_sid = resolve_principal_sid("S-1-5-32-544").map_err(|e| (1332, e))?;
    let system_sid = resolve_principal_sid("S-1-5-18").map_err(|e| (1332, e))?;

    // Unlock root FIRST so locked TrustedInstaller directories become enumerable!
    unlock_single_node_for_admins(&root, root_attr, &admins_sid, &system_sid).map_err(|code| {
        (
            code,
            format!(
                "take ownership failed on '{}' (win32 err={code})",
                root.display()
            ),
        )
    })?;

    let mut count = 1usize;
    if (root_attr & FILE_ATTRIBUTE_DIRECTORY) != 0 {
        let mut stack = list_non_reparse_children(&root);
        while let Some((child, child_attr)) = stack.pop() {
            if is_reparse_point_attr(child_attr) {
                continue;
            }
            unlock_single_node_for_admins(&child, child_attr, &admins_sid, &system_sid).map_err(
                |code| {
                    (
                        code,
                        format!(
                            "take ownership failed on '{}' (win32 err={code})",
                            child.display()
                        ),
                    )
                },
            )?;
            count += 1;
            if (child_attr & FILE_ATTRIBUTE_DIRECTORY) != 0 {
                stack.extend(list_non_reparse_children(&child));
            }
        }
    }
    Ok(count)
}

/// Shows the Win32 `#32770` system-root anti-footgun warning (`MB_YESNOCANCEL | MB_ICONWARNING |
/// MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND`). Default focus is button 2 ("No"), and pressing
/// `Esc` or `WM_CLOSE` returns `IDCANCEL` -> `false` (safe abort, zero changes!).
pub fn confirm_protected_system_takeown(path: &Path) -> bool {
    type MessageBoxWFn =
        unsafe extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32;
    const MB_YESNOCANCEL: u32 = 0x0000_0003;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_DEFBUTTON2: u32 = 0x0000_0100;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;
    const IDYES: i32 = 6;

    let u32_w = wide("user32.dll");
    let hmod = unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return false;
    }
    let proc = unsafe { GetProcAddress(hmod, c"MessageBoxW".as_ptr()) };
    let confirmed = if !proc.is_null() {
        let msg_box: MessageBoxWFn = unsafe { std::mem::transmute(proc) };
        let lang = super::l10n::current_lang();
        let title = security_text(lang, "Protected System Directory Warning");
        let body = security_locale::protected_warning(lang, path);
        let wt = wide(title);
        let wb = wide(&body);
        let ans = unsafe {
            msg_box(
                null_mut(),
                wb.as_ptr(),
                wt.as_ptr(),
                MB_YESNOCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND,
            )
        };
        ans == IDYES
    } else {
        false
    };
    unsafe {
        let _ = FreeLibrary(hmod);
    }
    confirmed
}

/// Self-elevates `explorer.exe <flag> "<path>"` via `ShellExecuteExW("runas")` with zero console window
/// and waits synchronously for completion.
pub fn run_self_elevated_and_wait(flag: &str, target: &Path) -> Result<u32, String> {
    use super::ffi::{SHELLEXECUTEINFOW, SW_HIDE, ShellExecuteExW};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitForSingleObject(h_handle: HANDLE, dw_milliseconds: u32) -> u32;
        fn GetExitCodeProcess(h_process: HANDLE, lp_exit_code: *mut u32) -> i32;
    }

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let params = wide(&format!(
        "{flag} \"{}\"",
        target.to_string_lossy().trim_end_matches('\\')
    ));
    let mut sei = SHELLEXECUTEINFOW {
        cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        hwnd: null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: null(),
        n_show: SW_HIDE,
        h_inst_app: null_mut(),
        lp_id_list: null_mut(),
        lp_class: null(),
        hkey_class: null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: null_mut(),
        h_process: null_mut(),
    };
    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok == 0 || sei.h_process.is_null() {
        return Err(format!("ShellExecuteExW(runas) failed (err={})", unsafe {
            GetLastError()
        }));
    }
    unsafe {
        let _ = WaitForSingleObject(sei.h_process, 120_000);
    }
    let mut code = 1u32;
    unsafe {
        let _ = GetExitCodeProcess(sei.h_process, &mut code);
        let _ = CloseHandle(sei.h_process);
    }
    Ok(code)
}

/// Full `--s2c-take-ownership "<path>"` entry point: enforces protected system root warning dialog
/// first, then runs in-process (or elevates via `runas` if unprivileged).
pub fn execute_take_ownership_cli(target: &Path, already_confirmed: bool) -> Result<usize, String> {
    if !already_confirmed && is_protected_system_path(target) && !confirm_protected_system_takeown(target) {
        // User pressed Esc / No / Cancel: exit safely with zero modifications!
        return Ok(0);
    }

    match take_super_admin_ownership_in_process(target) {
        Ok(n) => Ok(n),
        Err((code, msg)) => {
            if !is_current_process_elevated()
                && matches!(code, ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD)
            {
                let rc = run_self_elevated_and_wait("--s2c-take-ownership-confirmed", target)?;
                if rc == 0 {
                    Ok(1)
                } else {
                    Err(format!("{msg} (elevated exit={rc})"))
                }
            } else {
                Err(msg)
            }
        }
    }
}

// ───────────────────────────── Unit Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sid_resolution_handles_sddl_icacls_star_and_well_known_aliases() {
        for (input, expected_sid) in [
            ("S-1-5-32-544", "S-1-5-32-544"),
            ("*S-1-5-32-544", "S-1-5-32-544"),
            ("Administrators", "S-1-5-32-544"),
            (r"BUILTIN\Administrators", "S-1-5-32-544"),
            ("S-1-5-18", "S-1-5-18"),
            ("SYSTEM", "S-1-5-18"),
            (r"NT AUTHORITY\SYSTEM", "S-1-5-18"),
            ("S-1-5-32-545", "S-1-5-32-545"),
            ("Users", "S-1-5-32-545"),
            ("Everyone", "S-1-1-0"),
            (
                r"NT SERVICE\TrustedInstaller",
                "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464",
            ),
        ] {
            let bytes = resolve_principal_sid(input).expect(input);
            assert_eq!(
                sid_bytes_to_string(&bytes).as_deref(),
                Some(expected_sid),
                "failed for {input}"
            );
        }
        assert!(resolve_principal_sid("").is_err());
    }

    #[test]
    fn permission_masks_generic_mapping_and_cascades_align_with_windows_security_tab() {
        // Exact QA integer constants: 2032127 (0x1F01FF) and 1245631 (0x1301BF)
        assert_eq!(MASK_FULL_CONTROL, 2_032_127);
        assert_eq!(MASK_MODIFY, 1_245_631);

        // GENERIC_ALL (0x10000000) maps to FullControl (0x1F01FF)
        assert_eq!(normalize_access_mask(0x1000_0000), MASK_FULL_CONTROL);
        for p in StdPerm::ALL {
            assert!(p.is_checked(0x1000_0000, true));
        }
        assert!(!has_special_permissions(MASK_FULL_CONTROL, true));
        assert!(!has_special_permissions(MASK_MODIFY, true));
        assert!(!has_special_permissions(MASK_READ_EXECUTE, false));

        // Cascade check: enabling Modify checks Read & Execute + Read + Write, not FullControl
        let m_mod = toggle_std_perm_mask(0, StdPerm::Modify, true);
        assert!(StdPerm::Modify.is_checked(m_mod, true));
        assert!(StdPerm::ReadAndExecute.is_checked(m_mod, true));
        assert!(StdPerm::Read.is_checked(m_mod, true));
        assert!(StdPerm::Write.is_checked(m_mod, true));
        assert!(!StdPerm::FullControl.is_checked(m_mod, true));

        // Unchecking Write from FullControl drops FullControl & Modify, retains Read & Execute
        let after_no_write = toggle_std_perm_mask(MASK_FULL_CONTROL, StdPerm::Write, false);
        assert!(!StdPerm::FullControl.is_checked(after_no_write, true));
        assert!(!StdPerm::Modify.is_checked(after_no_write, true));
        assert!(!StdPerm::Write.is_checked(after_no_write, true));
        assert!(StdPerm::ReadAndExecute.is_checked(after_no_write, true));
        assert!(StdPerm::Read.is_checked(after_no_write, true));

        // Custom special bit (WRITE_DAC = 0x0004_0000 alone) triggers special permissions badge
        assert!(has_special_permissions(0x0004_0000, false));
    }

    #[test]
    fn protected_system_path_guard_catches_roots_and_allows_user_targets() {
        for protected in [
            r"C:\",
            r"D:\",
            r"c:",
            r"C:\Windows",
            r"c:\windows\",
            r"\\?\C:\Windows\System32",
            r"C:\Windows\SysWOW64",
            r"C:\Windows\WinSxS",
            r"C:\Windows\Temp\..",
            r"C:\Program Files",
            r"C:\Program Files (x86)\",
            r"C:\Users",
        ] {
            assert!(
                is_protected_system_path(Path::new(protected)),
                "must protect {protected}"
            );
        }

        for safe in [
            r"C:\Users\Public\ti_exclusive_vault",
            r"C:\Users\Public\ntfs_acl_lab",
            r"C:\Users\Administrator\Desktop\app",
            r"C:\Windows\Temp\hospital_test",
            r"D:\MedicalData\DICOM",
        ] {
            assert!(
                !is_protected_system_path(Path::new(safe)),
                "must NOT block normal target {safe}"
            );
        }
    }

    #[test]
    fn sg05_chinese_long_path_verbatim_normalization_and_reparse_predicate() {
        let cn = format!(
            r"N:\医院放射科_2026_CT三维重建_{}\住院部_ICU_患者病历归档_{}\超长中文路径压力测试_{}",
            "A".repeat(80),
            "B".repeat(90),
            "C".repeat(95)
        );
        assert!(cn.encode_utf16().count() > 280);
        let long_p = to_win32_long_path(Path::new(&cn));
        assert!(long_p.starts_with(r"\\?\N:\"), "got {long_p}");
        assert_eq!(strip_verbatim_prefix(&long_p), cn);

        let unc = format!(r"\\medsrv\pacs\{}", "病历归档_".repeat(60));
        let long_unc = to_win32_long_path(Path::new(&unc));
        assert!(long_unc.starts_with(r"\\?\UNC\medsrv\pacs\"));
        assert_eq!(strip_verbatim_prefix(&long_unc), unc);

        assert!(!is_reparse_point_attr(FILE_ATTRIBUTE_DIRECTORY));
        assert!(!is_reparse_point_attr(INVALID_FILE_ATTRIBUTES));
        assert!(is_reparse_point_attr(
            FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT
        ));
    }

    #[test]
    fn qa_json_contract_parses_file_with_bom_and_inline_payload() {
        let qa_json = "\u{feff}{\
            \"path\": \"C:\\\\Users\\\\Public\\\\ntfs_acl_lab\",\
            \"inheritance\": \"disable_keep\",\
            \"recursive\": true,\
            \"entries\": [\
                { \"principal\": \"S-1-5-32-544\", \"access_type\": \"allow\", \"mask\": 2032127 },\
                { \"principal\": \"S-1-5-18\", \"access_type\": \"allow\", \"mask\": 2032127 },\
                { \"principal\": \"S-1-5-32-545\", \"access_type\": \"allow\", \"mask\": 1245631 }\
            ]\
        }";
        let tmp = tempfile::tempdir().expect("tempdir");
        let jf = tmp.path().join("acl_apply_req.json");
        std::fs::write(&jf, qa_json.as_bytes()).expect("write json");

        let parsed = AclApplyRequest::load_from_arg(&jf.to_string_lossy()).expect("parse file");
        assert_eq!(parsed.path, r"C:\Users\Public\ntfs_acl_lab");
        assert_eq!(parsed.inheritance.as_deref(), Some("disable_keep"));
        assert!(parsed.recursive);
        assert_eq!(parsed.entries.len(), 3);
        assert_eq!(parsed.entries[2].principal, "S-1-5-32-545");
        assert_eq!(parsed.entries[2].mask, MASK_MODIFY);

        let inline = AclApplyRequest::load_from_arg(qa_json.trim_start_matches('\u{feff}'))
            .expect("parse inline");
        assert_eq!(inline, parsed);
    }

    #[test]
    fn live_ntfs_acl_roundtrip_and_junction_reparse_point_skip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let lab = tmp.path().join("ntfs_acl_lab");
        let sub = lab.join("child_ward_records");
        let child_file = sub.join("patient_01.txt");
        let safe_target = tmp.path().join("reparse_safe_target");
        let safe_file = safe_target.join("must_not_touch.txt");

        std::fs::create_dir_all(&sub).expect("mkdir sub");
        std::fs::create_dir_all(&safe_target).expect("mkdir safe_target");
        std::fs::write(&child_file, b"ACL_CHILD_DATA").expect("write child");
        std::fs::write(&safe_file, b"SAFE").expect("write safe");

        // Create a real NTFS directory junction `lab\junction_trap -> safe_target` via cmd mklink /J
        let junction = lab.join("junction_trap");
        let status = std::process::Command::new(r"C:\Windows\System32\cmd.exe")
            .args([
                "/c",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &safe_target.to_string_lossy(),
            ])
            .status();
        let junction_created = status.is_ok_and(|s| s.success()) && junction.exists();
        if junction_created {
            let j_attr = query_raw_attributes(&junction).expect("junction attr");
            assert!(is_reparse_point_attr(j_attr), "junction must have REPARSE_POINT");
        }

        // Snapshot safe_target's security BEFORE recursive ACL apply on lab
        let safe_before = read_ntfs_security(&safe_target).expect("read safe before");

        let req = AclApplyRequest {
            path: lab.to_string_lossy().into_owned(),
            owner: None,
            inheritance: Some("disable_keep".to_owned()),
            recursive: true,
            entries: vec![
                AclEntrySpec {
                    principal: "S-1-5-32-544".to_owned(),
                    access_type: "allow".to_owned(),
                    mask: MASK_FULL_CONTROL,
                    inherit_flags: None,
                },
                AclEntrySpec {
                    principal: "S-1-5-18".to_owned(),
                    access_type: "allow".to_owned(),
                    mask: MASK_FULL_CONTROL,
                    inherit_flags: None,
                },
                AclEntrySpec {
                    principal: "S-1-5-32-545".to_owned(),
                    access_type: "allow".to_owned(),
                    mask: MASK_MODIFY,
                    inherit_flags: None,
                },
            ],
            replace_all: None,
        };
        apply_acl_request(&req).expect("apply_acl_request succeeded");

        let after_lab = read_ntfs_security(&lab).expect("read lab after");
        assert!(after_lab.dacl_protected, "disable_keep must protect DACL");
        let users_row = after_lab
            .principals
            .iter()
            .find(|r| r.sid == "S-1-5-32-545" && r.access_kind == AccessKind::Allow)
            .expect("Users entry present on lab");
        assert!(StdPerm::Modify.is_checked(users_row.mask, true));

        let after_sub = read_ntfs_security(&sub).expect("read child sub after");
        let sub_users = after_sub
            .principals
            .iter()
            .find(|r| r.sid == "S-1-5-32-545" && r.access_kind == AccessKind::Allow)
            .expect("Users Modify propagated to child sub");
        assert!(StdPerm::Modify.is_checked(sub_users.mask, true));

        // Verify junction target was 100% skipped!
        if junction_created {
            let safe_after = read_ntfs_security(&safe_target).expect("read safe after");
            assert_eq!(
                safe_before.dacl_protected, safe_after.dacl_protected,
                "reparse target protection state must not be touched!"
            );
            assert_eq!(
                safe_before.principals, safe_after.principals,
                "reparse target principals must not be touched!"
            );
            let _ = std::fs::remove_dir(&junction);
        }
    }
}
