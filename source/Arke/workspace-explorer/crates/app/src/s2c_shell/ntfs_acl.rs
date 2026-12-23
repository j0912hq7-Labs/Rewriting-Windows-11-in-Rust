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
const ACCESS_ALLOWED_COMPOUND_ACE_TYPE: u8 = 4;
const ACCESS_ALLOWED_OBJECT_ACE_TYPE: u8 = 5;
const ACCESS_DENIED_OBJECT_ACE_TYPE: u8 = 6;
const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
const ACCESS_DENIED_CALLBACK_ACE_TYPE: u8 = 10;
const ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE: u8 = 11;
const ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE: u8 = 12;

pub const OBJECT_INHERIT_ACE: u8 = 0x01;
pub const CONTAINER_INHERIT_ACE: u8 = 0x02;
pub const NO_PROPAGATE_INHERIT_ACE: u8 = 0x04;
pub const INHERIT_ONLY_ACE: u8 = 0x08;
pub const INHERITED_ACE: u8 = 0x10;
pub const DEFAULT_DIR_INHERIT_FLAGS: u32 = (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE) as u32;

const ACL_REVISION: u8 = 2;
const ACL_REVISION_COMPOUND: u8 = 3;
const ACL_REVISION_OBJECT: u8 = 4;
/// Size of the header of a list (`ACL`), and of an entry's header and rights in front of its SID.
const ACL_HEADER_LEN: usize = 8;
const ACE_SID_OFFSET: usize = 8;

pub const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;
pub const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
pub const FILE_ATTRIBUTE_HIDDEN_BIT: u32 = 0x0000_0002;
pub const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0000_0010;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;

const TOKEN_ADJUST_PRIVILEGES: u32 = 0x0020;
const TOKEN_QUERY: u32 = 0x0008;
const SE_PRIVILEGE_ENABLED: u32 = 0x0000_0002;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PATH_NOT_FOUND: u32 = 3;
pub const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_NO_MORE_FILES: u32 = 18;
const ERROR_INVALID_PARAMETER: u32 = 87;
pub const ERROR_PRIVILEGE_NOT_HELD: u32 = 1314;
const ERROR_INVALID_ACL: u32 = 1336;
const ERROR_ALLOTTED_SPACE_EXCEEDED: u32 = 1344;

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
    /// The entry of the list on the disk that this one comes from. It keeps its place there, and is written back
    /// byte for byte when type, rights and scope above still say what it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored: Option<StoredAce>,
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
    /// The permission list of `path` itself stays untouched: only its owner is set, or only what lies below it changes.
    #[serde(default)]
    pub keep_list: bool,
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

/// One entry of a permission list as the file system keeps it. An entry nobody changes is written back from these
/// bytes, so generic rights, conditions and types this editor can't show survive.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct StoredAce(Vec<u8>);

impl std::fmt::Debug for StoredAce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StoredAce({})", self.hex())
    }
}

impl From<StoredAce> for String {
    fn from(ace: StoredAce) -> Self {
        ace.hex()
    }
}

impl TryFrom<String> for StoredAce {
    type Error = String;

    fn try_from(hex: String) -> Result<Self, String> {
        let digits = hex.trim().as_bytes();
        let bytes: Option<Vec<u8>> = digits
            .chunks(2)
            .map(|pair| {
                let text = std::str::from_utf8(pair).ok().filter(|t| t.len() == 2)?;
                u8::from_str_radix(text, 16).ok()
            })
            .collect();
        bytes
            .and_then(Self::from_bytes)
            .ok_or_else(|| "invalid stored permission entry".to_owned())
    }
}

impl StoredAce {
    /// `bytes` as one complete entry: a header whose length is right, and rights behind it.
    fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let len = usize::from(u16::from_le_bytes([*bytes.get(2)?, *bytes.get(3)?]));
        (len == bytes.len() && len >= ACE_SID_OFFSET && len.is_multiple_of(4))
            .then_some(Self(bytes))
    }

    fn hex(&self) -> String {
        use std::fmt::Write as _;
        self.0.iter().fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
    }

    fn ace_type(&self) -> u8 {
        self.0[0]
    }

    fn flags(&self) -> u8 {
        self.0[1]
    }

    fn mask(&self) -> u32 {
        self.u32_at(4).unwrap_or(0)
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        let four = self.0.get(at..at + 4)?;
        Some(u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
    }

    fn access_kind(&self) -> AccessKind {
        match self.ace_type() {
            ACCESS_DENIED_ACE_TYPE
            | ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => AccessKind::Deny,
            _ => AccessKind::Allow,
        }
    }

    /// A plain "allow" or "deny". The others carry a condition or an object type.
    fn is_plain(&self) -> bool {
        matches!(
            self.ace_type(),
            ACCESS_ALLOWED_ACE_TYPE | ACCESS_DENIED_ACE_TYPE
        )
    }

    fn is_inherited(&self) -> bool {
        self.flags() & INHERITED_ACE != 0
    }

    /// The account the entry is about, when its type says where that stands.
    fn sid(&self) -> Option<&[u8]> {
        let at = match self.ace_type() {
            ACCESS_ALLOWED_ACE_TYPE
            | ACCESS_DENIED_ACE_TYPE
            | ACCESS_ALLOWED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE => ACE_SID_OFFSET,
            ACCESS_ALLOWED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_ALLOWED_CALLBACK_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => {
                // Which of the two GUIDs stand in front of the SID.
                let present = self.u32_at(ACE_SID_OFFSET)?;
                ACE_SID_OFFSET + 4 + 16 * (present & 0b11).count_ones() as usize
            }
            _ => return None,
        };
        let rest = self.0.get(at..)?;
        let (&revision, &parts) = (rest.first()?, rest.get(1)?);
        if revision != 1 || parts > 15 {
            return None;
        }
        rest.get(..8 + 4 * usize::from(parts))
    }

    /// The entry as one of the item's own.
    fn as_explicit(&self) -> Vec<u8> {
        let mut bytes = self.0.clone();
        bytes[1] &= !INHERITED_ACE;
        bytes
    }

    /// Whether it says exactly this. Rights are compared as they work, so `GENERIC_ALL` is full control.
    fn says(&self, kind: AccessKind, mask: u32, inherit_flags: u32) -> bool {
        self.access_kind() == kind
            && normalize_access_mask(self.mask()) == normalize_access_mask(mask)
            && u32::from(self.flags() & !INHERITED_ACE) == inherit_flags & !u32::from(INHERITED_ACE)
    }
}

/// The entries of a list, in its order. `Err` when it is damaged: part of a list must never be written back as all of it.
fn split_acl(list: &[u8]) -> Result<Vec<StoredAce>, u32> {
    let count = match list.get(4..6) {
        Some(two) if list.len() >= ACL_HEADER_LEN => u16::from_le_bytes([two[0], two[1]]),
        _ => return Err(ERROR_INVALID_ACL),
    };
    let mut rest = &list[ACL_HEADER_LEN..];
    let mut entries = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let len = match rest.get(2..4) {
            Some(two) => usize::from(u16::from_le_bytes([two[0], two[1]])),
            None => return Err(ERROR_INVALID_ACL),
        };
        let entry = rest.get(..len).map(<[u8]>::to_vec);
        entries.push(
            entry
                .and_then(StoredAce::from_bytes)
                .ok_or(ERROR_INVALID_ACL)?,
        );
        rest = &rest[len..];
    }
    Ok(entries)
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

/// Which items below a folder an entry is for, in the words of Windows' own editor.
fn scope_caption(inherit_flags: u32) -> &'static str {
    let has = |bit: u8| inherit_flags & u32::from(bit) != 0;
    match (
        has(INHERIT_ONLY_ACE),
        has(CONTAINER_INHERIT_ACE),
        has(OBJECT_INHERIT_ACE),
    ) {
        (false, true, true) => "This folder, subfolders and files",
        (false, true, false) => "This folder and subfolders",
        (false, false, true) => "This folder and files",
        (true, true, true) => "Subfolders and files only",
        (true, true, false) => "Subfolders only",
        (true, false, true) => "Files only",
        (_, false, false) => "This folder only",
    }
}

/// [`scope_caption`] in `lang`, for the NTFS window.
pub fn summarize_scope(inherit_flags: u32, lang: super::l10n::ShellLang) -> &'static str {
    security_text(lang, scope_caption(inherit_flags))
}

/// [`scope_caption`] in the language of Arke's own windows, for the card on the properties page.
pub fn summarize_scope_ui(inherit_flags: u32) -> &'static str {
    security_text(super::l10n::ui_lang(), scope_caption(inherit_flags))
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
            stored: None,
        },
    )
}

/// One entry of the list, displayed and edited in both the GPUI Security Card and the Win32 NTFS window. Windows
/// often splits the rights of one account over two entries with different scopes: each is a row of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NtfsPrincipalRow {
    pub sid: String,
    pub display_name: String,
    pub access_kind: AccessKind,
    pub mask: u32,
    pub inherit_flags: u32,
    pub is_inherited: bool,
    /// The entry on the disk; a row somebody just added has none.
    pub stored: Option<StoredAce>,
}

impl NtfsPrincipalRow {
    /// Whether its rights can be changed here. An entry with a condition or an object type can only stay or go.
    pub fn is_editable(&self) -> bool {
        self.stored.as_ref().is_none_or(StoredAce::is_plain)
    }

    /// Whether it still says what stands on the disk.
    fn is_untouched(&self) -> bool {
        self.stored
            .as_ref()
            .is_some_and(|s| s.says(self.access_kind, self.mask, self.inherit_flags))
    }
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
    /// Whether `row` is still in the list once this is applied.
    pub fn keeps(&self, row: &NtfsPrincipalRow) -> bool {
        !(row.is_inherited && self.inheritance_mode == InheritanceMode::DisableRemove)
    }

    /// Makes the entry at `ix` one of the item's own, so that it can be changed. An item can't change one inherited
    /// entry and go on inheriting the others: it stops inheriting and keeps them all as its own.
    pub fn own_entry(&mut self, ix: usize) {
        let Some(row) = self.principals.get_mut(ix).filter(|r| r.is_inherited) else {
            return;
        };
        if self.inheritance_mode == InheritanceMode::DisableRemove {
            // The other inherited ones are on their way out.
            row.is_inherited = false;
            return;
        }
        self.inheritance_mode = InheritanceMode::DisableKeep;
        self.dacl_protected = true;
        for row in &mut self.principals {
            row.is_inherited = false;
        }
    }

    /// Whether the permission list would be another one than in `before`, the state it was read in.
    pub fn list_differs_from(&self, before: &Self) -> bool {
        self.inheritance_mode != before.inheritance_mode || self.principals != before.principals
    }

    /// The request that turns `before`, the state on the disk, into this one. What nobody changed is not written.
    pub fn to_apply_request(
        &self,
        before: &Self,
        owner_override: Option<String>,
        recursive: bool,
    ) -> AclApplyRequest {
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
                row.is_untouched() || normalize_access_mask(row.mask) != 0
            })
            .map(|row| AclEntrySpec {
                principal: row.sid.clone(),
                access_type: row.access_kind.as_str().to_owned(),
                mask: normalize_access_mask(row.mask),
                inherit_flags: Some(row.inherit_flags & !u32::from(INHERITED_ACE)),
                stored: row.stored.clone(),
            })
            .collect();

        AclApplyRequest {
            path: self.path.to_string_lossy().into_owned(),
            owner: owner_override,
            inheritance: Some(self.inheritance_mode.as_str().to_owned()),
            recursive: recursive && self.is_dir,
            entries,
            replace_all: Some(true),
            keep_list: !self.list_differs_from(before),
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

/// `attrs` as `SetFileAttributesW` wants them: "none" has a bit of its own, which stands only for itself.
pub const fn attributes_to_set(attrs: u32) -> u32 {
    match attrs & !FILE_ATTRIBUTE_NORMAL {
        0 => FILE_ATTRIBUTE_NORMAL,
        attrs => attrs,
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

/// The entries of the list at `dacl`, in its order.
fn read_acl(dacl: *mut c_void) -> Result<Vec<StoredAce>, u32> {
    if dacl.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: Windows handed out `dacl` inside a descriptor that is still alive; its header says how long the list is.
    let list = unsafe {
        let head = std::slice::from_raw_parts(dacl.cast::<u8>(), ACL_HEADER_LEN);
        let len = usize::from(u16::from_le_bytes([head[2], head[3]])).max(ACL_HEADER_LEN);
        std::slice::from_raw_parts(dacl.cast::<u8>(), len)
    };
    split_acl(list)
}

/// An entry on its way into a new list.
#[derive(Clone, Debug)]
struct NewAce {
    bytes: Vec<u8>,
    kind: AccessKind,
    /// It has a place in the list already and keeps it.
    settled: bool,
}

impl NewAce {
    /// An entry of the old list, taken over as it is. One that was inherited becomes the item's own.
    fn kept(stored: &StoredAce) -> Self {
        Self {
            bytes: stored.as_explicit(),
            kind: stored.access_kind(),
            settled: true,
        }
    }

    /// A plain entry with these rights.
    fn plain(kind: AccessKind, mask: u32, flags: u8, sid: &[u8], settled: bool) -> Self {
        let len = u16::try_from(ACE_SID_OFFSET + sid.len()).unwrap_or(u16::MAX);
        let mut bytes = Vec::with_capacity(usize::from(len));
        bytes.push(match kind {
            AccessKind::Allow => ACCESS_ALLOWED_ACE_TYPE,
            AccessKind::Deny => ACCESS_DENIED_ACE_TYPE,
        });
        bytes.push(flags & !INHERITED_ACE);
        bytes.extend(len.to_le_bytes());
        bytes.extend(mask.to_le_bytes());
        bytes.extend(sid);
        Self {
            bytes,
            kind,
            settled,
        }
    }
}

/// A complete `ACL` for `SetNamedSecurityInfoW`. Entries that were in the list stay in their order; a new "deny" goes in
/// front of them and a new "allow" behind them. So a list in Windows' order keeps it, and nothing else moves in another one.
fn build_acl(entries: &[NewAce]) -> Result<Vec<u8>, u32> {
    let place = |e: &NewAce| match (e.settled, e.kind) {
        (false, AccessKind::Deny) => 0u8,
        (true, _) => 1,
        (false, AccessKind::Allow) => 2,
    };
    let mut ordered: Vec<&NewAce> = entries.iter().collect();
    ordered.sort_by_key(|e| place(e));

    let mut revision = ACL_REVISION;
    let mut body: Vec<u8> = Vec::new();
    for entry in &ordered {
        revision = revision.max(match entry.bytes[0] {
            ACCESS_ALLOWED_ACE_TYPE..=ACCESS_DENIED_ACE_TYPE
            | ACCESS_ALLOWED_CALLBACK_ACE_TYPE..=ACCESS_DENIED_CALLBACK_ACE_TYPE => ACL_REVISION,
            ACCESS_ALLOWED_COMPOUND_ACE_TYPE => ACL_REVISION_COMPOUND,
            _ => ACL_REVISION_OBJECT,
        });
        body.extend(&entry.bytes);
    }
    let too_long = |_| ERROR_ALLOTTED_SPACE_EXCEEDED;
    let size = u16::try_from(ACL_HEADER_LEN + body.len()).map_err(too_long)?;
    let count = u16::try_from(ordered.len()).map_err(too_long)?;
    let mut list = Vec::with_capacity(usize::from(size));
    list.extend([revision, 0]);
    list.extend(size.to_le_bytes());
    list.extend(count.to_le_bytes());
    list.extend([0, 0]);
    list.extend(body);
    Ok(list)
}

// ───────────────────────────── Reading NTFS Security Snapshot ─────────────────────────────

/// The entry that stands for "no list at all", which lets everybody do everything.
fn everyone_row(is_dir: bool) -> NtfsPrincipalRow {
    let (_, row) = build_preset_principal_row(1, is_dir);
    NtfsPrincipalRow {
        mask: MASK_FULL_CONTROL,
        ..row
    }
}

/// Reads the live Owner, DACL protection state, and the permission entries of `path`, one row for each.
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

    let entries = read_acl(p_dacl).map_err(|code| {
        format!(
            "the permission list of '{}' is damaged (win32 err={code})",
            path.display()
        )
    })?;
    // The same account is often in several entries, and asking for a name can take a server's answer.
    let mut names: Vec<(String, String)> = Vec::new();
    let mut principals: Vec<NtfsPrincipalRow> = entries
        .into_iter()
        .map(|stored| {
            let mut sid = stored.sid().map(<[u8]>::to_vec).unwrap_or_default();
            let sid_text = sid_bytes_to_string(&sid).unwrap_or_default();
            let known = names.iter().find(|(s, _)| *s == sid_text);
            let display_name = if let Some((_, name)) = known {
                name.clone()
            } else {
                let name = if sid_text.is_empty() {
                    "?".to_owned()
                } else {
                    psid_to_friendly_name(sid.as_mut_ptr().cast())
                };
                names.push((sid_text.clone(), name.clone()));
                name
            };
            NtfsPrincipalRow {
                sid: sid_text,
                display_name,
                access_kind: stored.access_kind(),
                mask: normalize_access_mask(stored.mask()),
                inherit_flags: u32::from(stored.flags() & !INHERITED_ACE),
                is_inherited: stored.is_inherited(),
                stored: Some(stored),
            }
        })
        .collect();
    if p_dacl.is_null() {
        principals.push(everyone_row(is_dir));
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
fn list_non_reparse_children(dir: &Path) -> Result<Vec<(PathBuf, u32)>, u32> {
    let base_long = to_win32_long_path(dir);
    let pattern = format!(r"{}\*", base_long.trim_end_matches('\\'));
    let wp = wide(&pattern);
    let mut fd: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let h = unsafe { FindFirstFileW(wp.as_ptr(), &mut fd) };
    if h.is_null() || (h as isize) == -1 {
        // The empty root folder of a drive has not even a `.` entry.
        return match unsafe { GetLastError() } {
            ERROR_FILE_NOT_FOUND => Ok(Vec::new()),
            code => Err(code),
        };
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
            return match unsafe { GetLastError() } {
                ERROR_NO_MORE_FILES => Ok(children),
                code => Err(code),
            };
        }
    }
}

/// What a walk over the items below a folder did. One item that refuses doesn't stop it.
#[derive(Debug, Default)]
struct Walk {
    done: usize,
    failed: usize,
    first: Option<(PathBuf, u32)>,
}

impl Walk {
    fn note(&mut self, item: &Path, result: Result<(), u32>) {
        match result {
            Ok(()) => self.done += 1,
            // Deleted or renamed since its folder was listed: nothing is left to do there.
            Err(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => {}
            Err(code) => {
                self.failed += 1;
                self.first.get_or_insert_with(|| (item.to_path_buf(), code));
            }
        }
    }

    /// Runs `change` on everything below `root`, folders before what is in them. Links and junctions are left out (`SG-05`).
    fn below(root: &Path, mut change: impl FnMut(&Path, u32) -> Result<(), u32>) -> Self {
        let mut walk = Self::default();
        let mut folders = vec![root.to_path_buf()];
        while let Some(folder) = folders.pop() {
            let children = match list_non_reparse_children(&folder) {
                Ok(children) => children,
                Err(code) => {
                    walk.note(&folder, Err(code));
                    continue;
                }
            };
            for (child, attr) in children {
                walk.note(&child, change(&child, attr));
                if attr & FILE_ATTRIBUTE_DIRECTORY != 0 {
                    folders.push(child);
                }
            }
        }
        walk
    }

    /// The number of items changed, `root` included; or, when some refused, the first reason and what to tell the user.
    fn outcome(self) -> Result<usize, (u32, String)> {
        let done = self.done + 1;
        match self.first {
            None => Ok(done),
            Some((item, code)) => Err((
                code,
                security_locale::partly_failed(
                    super::l10n::current_lang(),
                    done,
                    self.failed,
                    &item,
                    &std::io::Error::from_raw_os_error(code.cast_signed()).to_string(),
                ),
            )),
        }
    }
}

/// An entry of a request, ready to be written.
struct ResolvedEntry {
    ace: NewAce,
    /// The account whose old entries it replaces when the request doesn't bring the whole list.
    sid_str: String,
}

/// Turns one entry of a request into bytes. An entry of the old list that still says the same keeps its own.
fn resolve_entry(item: &AclEntrySpec, is_dir: bool) -> Result<ResolvedEntry, (u32, String)> {
    let kind = AccessKind::parse(&item.access_type).map_err(|e| (ERROR_INVALID_PARAMETER, e))?;
    let wanted = item.inherit_flags.unwrap_or(DEFAULT_DIR_INHERIT_FLAGS);
    if let Some(stored) = &item.stored {
        let sid_str = stored
            .sid()
            .and_then(sid_bytes_to_string)
            .unwrap_or_default();
        if !sid_str.eq_ignore_ascii_case(item.principal.trim()) {
            return Err((
                ERROR_INVALID_PARAMETER,
                format!("the stored entry is not for '{}'", item.principal),
            ));
        }
        if stored.says(kind, item.mask, wanted) {
            let ace = NewAce::kept(stored);
            return Ok(ResolvedEntry { ace, sid_str });
        }
        if !stored.is_plain() {
            return Err((
                ERROR_INVALID_PARAMETER,
                "an entry with a condition or an object type can only be kept or removed"
                    .to_owned(),
            ));
        }
    }
    let sid_bytes = resolve_principal_sid(&item.principal).map_err(|e| (1332, e))?;
    let sid_str =
        sid_bytes_to_string(&sid_bytes).unwrap_or_else(|| item.principal.trim().to_owned());
    // Only folders hand anything down.
    let flags = if is_dir { (wanted & 0x0F) as u8 } else { 0 };
    let settled = item
        .stored
        .as_ref()
        .is_some_and(|s| s.access_kind() == kind);
    let ace = NewAce::plain(
        kind,
        normalize_access_mask(item.mask),
        flags,
        &sid_bytes,
        settled,
    );
    Ok(ResolvedEntry { ace, sid_str })
}

/// The list of `node` as it is on the disk, and whether it is shut off from its folder's.
fn current_entries(node: &Path) -> Result<(Vec<StoredAce>, bool), u32> {
    let wp = wide(&to_win32_long_path(node));
    let mut dacl: *mut c_void = null_mut();
    let mut sd: *mut c_void = null_mut();
    let rc = unsafe {
        GetNamedSecurityInfoW(
            wp.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut sd,
        )
    };
    if rc != 0 {
        return Err(rc);
    }
    let _guard = LocalFreeGuard(sd);
    let (mut control, mut revision) = (0u16, 0u32);
    let _ = unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut revision) };
    Ok((read_acl(dacl)?, control & SE_DACL_PROTECTED != 0))
}

fn set_owner(node: &Path, owner: Option<&[u8]>) -> Result<(), u32> {
    let Some(owner) = owner else {
        return Ok(());
    };
    set_named_or_handle_security(
        node,
        OWNER_SECURITY_INFORMATION,
        owner.as_ptr().cast_mut().cast(),
        null_mut(),
    )
}

fn set_list(node: &Path, entries: &[NewAce], protected: bool) -> Result<(), u32> {
    let mut list = build_acl(entries)?;
    let info = DACL_SECURITY_INFORMATION
        | if protected {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
    set_named_or_handle_security(node, info, null_mut(), list.as_mut_ptr().cast())
}

/// Writes the list of the item the request is about.
fn apply_list(
    node: &Path,
    inh_mode: InheritanceMode,
    resolved: &[ResolvedEntry],
    replace_all: bool,
) -> Result<(), u32> {
    let mut entries: Vec<NewAce> = Vec::new();
    if !replace_all {
        // The entries of the other accounts stay. Inherited ones come back by themselves while the item inherits,
        // and are turned into its own when it stops to and they are to be kept.
        for old in current_entries(node)?.0 {
            let sid = old.sid().and_then(sid_bytes_to_string).unwrap_or_default();
            let replaced = resolved
                .iter()
                .any(|e| e.sid_str.eq_ignore_ascii_case(&sid));
            if !replaced && (!old.is_inherited() || inh_mode == InheritanceMode::DisableKeep) {
                entries.push(NewAce::kept(&old));
            }
        }
    }
    entries.extend(resolved.iter().map(|e| e.ace.clone()));
    set_list(node, &entries, inh_mode != InheritanceMode::Enable)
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

    let resolved = req
        .entries
        .iter()
        .map(|item| resolve_entry(item, root_is_dir))
        .collect::<Result<Vec<_>, _>>()?;

    // The owner first: it may always change the list.
    set_owner(&root, owner_sid.as_deref())
        .and_then(|()| {
            if req.keep_list {
                return Ok(());
            }
            let replace_all = req.replace_all.unwrap_or(false);
            apply_list(&root, inh_mode, &resolved, replace_all)
        })
        .map_err(|code| {
            (
                code,
                format!(
                    "SetNamedSecurityInfoW failed on '{}' (win32 err={code})",
                    root.display()
                ),
            )
        })?;

    if !req.recursive || !root_is_dir {
        return Ok(1);
    }
    // What lies below gives up its own entries and gets what the folder hands down, as Windows does it. An entry
    // for "this folder only" stays with the folder, and one for "files only" takes effect on files alone.
    Walk::below(&root, |child, _| {
        set_owner(child, owner_sid.as_deref())?;
        set_list(child, &[], false)
    })
    .outcome()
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
    let writable = attributes_to_set(attr & !FILE_ATTRIBUTE_READONLY);
    if (attr & FILE_ATTRIBUTE_READONLY) != 0 {
        unsafe {
            let _ = SetFileAttributesW(wp.as_ptr(), writable);
        }
    }

    // 2. Take Ownership -> BUILTIN\Administrators (S-1-5-32-544)
    set_owner(path, Some(admins_sid))?;

    // 3. Read existing DACL, purge ALL ACCESS_DENIED_ACE targeting Administrators/SYSTEM (and old
    // duplicate explicit Admins/SYSTEM ACEs), and grant explicit Administrators (OI)(CI)(F) + SYSTEM (OI)(CI)(F)!
    let (existing, protected) = current_entries(path)?;
    let flags = if is_dir {
        OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
    } else {
        0
    };
    let mut entries = vec![
        NewAce::plain(
            AccessKind::Allow,
            MASK_FULL_CONTROL,
            flags,
            admins_sid,
            false,
        ),
        NewAce::plain(
            AccessKind::Allow,
            MASK_FULL_CONTROL,
            flags,
            system_sid,
            false,
        ),
    ];
    for old in existing {
        let ours = old.sid() == Some(admins_sid) || old.sid() == Some(system_sid);
        // An inherited entry comes back from the folder by itself, unless the item is shut off from it.
        if !ours && (!old.is_inherited() || protected) {
            entries.push(NewAce::kept(&old));
        }
    }
    set_list(path, &entries, protected)?;

    // 4. Ensure ReadOnly attribute is cleared now that DACL grants full write attributes access
    if (attr & FILE_ATTRIBUTE_READONLY) != 0
        && unsafe { SetFileAttributesW(wp.as_ptr(), writable) } == 0
    {
        return Err(unsafe { GetLastError() });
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

    if (root_attr & FILE_ATTRIBUTE_DIRECTORY) == 0 {
        return Ok(1);
    }
    Walk::below(&root, |child, attr| {
        unlock_single_node_for_admins(child, attr, &admins_sid, &system_sid)
    })
    .outcome()
}

/// A warning in front of everything. `owner` is null in a process that has no window of its own. `None` when it
/// can't be shown.
pub(super) fn warning_box(
    owner: *mut c_void,
    title: &str,
    body: &str,
    buttons: u32,
) -> Option<i32> {
    type MessageBoxWFn =
        unsafe extern "system" fn(*mut c_void, *const u16, *const u16, u32) -> i32;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;

    let u32_w = wide("user32.dll");
    let hmod = unsafe { LoadLibraryExW(u32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return None;
    }
    let proc = unsafe { GetProcAddress(hmod, c"MessageBoxW".as_ptr()) };
    let answer = (!proc.is_null()).then(|| {
        let msg_box: MessageBoxWFn = unsafe { std::mem::transmute(proc) };
        let (title, body) = (wide(title), wide(body));
        unsafe {
            msg_box(
                owner,
                body.as_ptr(),
                title.as_ptr(),
                buttons | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND,
            )
        }
    });
    unsafe {
        let _ = FreeLibrary(hmod);
    }
    answer
}

/// Shows the Win32 `#32770` system-root anti-footgun warning (`MB_YESNOCANCEL | MB_DEFBUTTON2`).
/// Default focus is button 2 ("No"), and pressing `Esc` or `WM_CLOSE` returns `IDCANCEL` ->
/// `false` (safe abort, zero changes!).
pub fn confirm_protected_system_takeown(path: &Path) -> bool {
    const MB_YESNOCANCEL: u32 = 0x0000_0003;
    const MB_DEFBUTTON2: u32 = 0x0000_0100;
    const IDYES: i32 = 6;
    let lang = super::l10n::current_lang();
    let answer = warning_box(
        null_mut(),
        security_text(lang, "Protected System Directory Warning"),
        &security_locale::protected_warning(lang, path),
        MB_YESNOCANCEL | MB_DEFBUTTON2,
    );
    answer == Some(IDYES)
}

/// Says why taking ownership didn't work, or not everywhere, when the menu started it in a process of its own.
pub fn tell_takeown_failure(text: &str) {
    if warning_box(null_mut(), super::l10n::tr("sec.take_ownership"), text, 0).is_none() {
        log::error!("s2c-take-ownership: the message could not be shown");
    }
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
                    stored: None,
                },
                AclEntrySpec {
                    principal: "S-1-5-18".to_owned(),
                    access_type: "allow".to_owned(),
                    mask: MASK_FULL_CONTROL,
                    inherit_flags: None,
                    stored: None,
                },
                AclEntrySpec {
                    principal: "S-1-5-32-545".to_owned(),
                    access_type: "allow".to_owned(),
                    mask: MASK_MODIFY,
                    inherit_flags: None,
                    stored: None,
                },
            ],
            replace_all: None,
            keep_list: false,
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

    const DACL_AND_FLAGS: u32 = DACL_SECURITY_INFORMATION;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            size: *mut u32,
        ) -> i32;
        fn ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor: *mut c_void,
            revision: u32,
            information: u32,
            text: *mut *mut u16,
            len: *mut u32,
        ) -> i32;
    }

    /// Gives `path` exactly the list `sddl` says, cut off from its folder's.
    fn set_sddl(path: &Path, sddl: &str) {
        let text = wide(sddl);
        let mut sd: *mut c_void = null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                1,
                &mut sd,
                null_mut(),
            )
        };
        assert_ne!(ok, 0, "{sddl}: {}", std::io::Error::last_os_error());
        let _guard = LocalFreeGuard(sd);
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut c_void = null_mut();
        assert_ne!(
            unsafe { GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted) },
            0
        );
        let info = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
        set_named_or_handle_security(path, info, null_mut(), dacl).expect("the test's own list");
    }

    /// The list of `path` as Windows writes it down.
    fn sddl(path: &Path) -> String {
        let name = wide(&to_win32_long_path(path));
        let mut sd: *mut c_void = null_mut();
        let rc = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_AND_FLAGS,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut sd,
            )
        };
        assert_eq!(rc, 0);
        let _guard = LocalFreeGuard(sd);
        let mut text: *mut u16 = null_mut();
        let mut len = 0u32;
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                1,
                DACL_AND_FLAGS,
                &mut text,
                &mut len,
            )
        };
        assert_ne!(ok, 0);
        let _text = LocalFreeGuard(text.cast());
        let chars = unsafe { std::slice::from_raw_parts(text, len as usize) };
        from_wide_nul(chars)
    }

    /// What Windows gives its own folders: one account split over two entries, one for the folder and one for what is
    /// in it, generic rights, an entry for "this folder only", and one with a condition.
    const SPLIT: &str = "D:PAI(D;;WP;;;BG)(A;;0x1301bf;;;BA)(A;OICIIO;GA;;;BA)(A;;0x1301bf;;;SY)(A;OICIIO;GA;;;SY)\
        (A;;0x1200a9;;;BU)(XA;OICI;0x1200a9;;;WD;(Exists USER://S2C.Test))(A;OICIIO;GA;;;CO)";

    #[test]
    fn applying_an_unchanged_folder_writes_the_same_list_again() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("split");
        std::fs::create_dir(&dir).expect("mkdir");
        set_sddl(&dir, SPLIT);
        let before = sddl(&dir);

        let snap = read_ntfs_security(&dir).expect("read");
        assert_eq!(snap.principals.len(), 8, "every entry is a row of its own");
        let users = snap.principals.iter().find(|r| r.sid == "S-1-5-32-545");
        assert_eq!(users.map(|r| r.inherit_flags), Some(0), "this folder only");
        assert!(!snap.list_differs_from(&snap.clone()));
        let request = snap.to_apply_request(&snap, None, false);
        assert!(request.keep_list, "nothing changed, so nothing is written");

        // Even when the list is written, it is the same one.
        let forced = AclApplyRequest {
            keep_list: false,
            ..request
        };
        // The elevated helper gets the request as text.
        let text = serde_json::to_string(&forced).expect("json");
        let forced = AclApplyRequest::load_from_arg(&text).expect("read back");
        apply_acl_request(&forced).expect("apply");
        assert_eq!(sddl(&dir), before);
    }

    #[test]
    fn changing_one_entry_leaves_the_others_alone() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("split");
        std::fs::create_dir(&dir).expect("mkdir");
        set_sddl(&dir, SPLIT);
        let saved = read_ntfs_security(&dir).expect("read");

        let mut snap = saved.clone();
        let users = snap.principals.iter().position(|r| r.sid == "S-1-5-32-545");
        let users = users.expect("Users");
        snap.principals[users].mask = MASK_MODIFY;
        assert!(snap.list_differs_from(&saved));
        apply_acl_request(&snap.to_apply_request(&saved, None, false)).expect("apply");
        assert_eq!(
            sddl(&dir),
            sddl_of(SPLIT).replace("(A;;0x1200a9;;;BU)", "(A;;0x1301bf;;;BU)"),
            "only the rights of Users, for this folder only, in the same place"
        );

        // A new entry of each kind: "deny" in front, "allow" behind.
        let saved = read_ntfs_security(&dir).expect("read");
        let mut snap = saved.clone();
        let (_, deny) = build_preset_principal_row(1, true);
        let deny = NtfsPrincipalRow {
            access_kind: AccessKind::Deny,
            mask: MASK_READ,
            ..deny
        };
        let (_, allow) = build_preset_principal_row(2, true);
        snap.principals.extend([allow, deny]);
        apply_acl_request(&snap.to_apply_request(&saved, None, false)).expect("apply");
        let list = sddl(&dir);
        assert!(
            list.starts_with("D:PAI(D;OICI;FR;;;WD)(D;;WP;;;BG)"),
            "{list}"
        );
        assert!(
            list.ends_with("(A;OICIIO;GA;;;CO)(A;OICI;0x1301bf;;;AU)"),
            "{list}"
        );
    }

    /// `text` in Windows' own spelling.
    fn sddl_of(text: &str) -> String {
        let tmp = tempfile::tempdir().expect("tempdir");
        set_sddl(tmp.path(), text);
        sddl(tmp.path())
    }

    #[test]
    fn an_entry_with_a_condition_can_stay_or_go_but_not_change() {
        let tmp = tempfile::tempdir().expect("tempdir");
        set_sddl(tmp.path(), SPLIT);
        let saved = read_ntfs_security(tmp.path()).expect("read");
        let at = saved.principals.iter().position(|r| !r.is_editable());
        let at = at.expect("the entry with the condition");
        assert_eq!(saved.principals[at].sid, "S-1-1-0");

        let mut changed = saved.clone();
        changed.principals[at].mask = MASK_FULL_CONTROL;
        let refused = apply_acl_request(&changed.to_apply_request(&saved, None, false));
        assert_eq!(
            refused.map_err(|(code, _)| code),
            Err(ERROR_INVALID_PARAMETER)
        );

        let mut without = saved.clone();
        without.principals.remove(at);
        apply_acl_request(&without.to_apply_request(&saved, None, false)).expect("apply");
        let list = sddl(tmp.path());
        assert!(!list.contains("XA"), "{list}");
    }

    #[test]
    fn below_the_folder_only_what_it_hands_down_arrives() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("top");
        let sub = dir.join("sub");
        let secret = sub.join("secret.txt");
        std::fs::create_dir_all(&sub).expect("mkdir");
        std::fs::write(&secret, b"x").expect("write");
        // Users may only look at the folder itself; what is in it belongs to the administrators.
        set_sddl(
            &dir,
            "D:P(A;OICI;FA;;;BA)(A;;0x1200a9;;;BU)(A;OICIIO;GA;;;CO)",
        );
        set_sddl(&secret, "D:P(A;;FA;;;BA)(A;;FA;;;WD)");
        let before = sddl(&dir);

        let snap = read_ntfs_security(&dir).expect("read");
        let changed = apply_acl_request(&snap.to_apply_request(&snap, None, true)).expect("apply");
        assert_eq!(changed, 3);
        assert_eq!(
            sddl(&dir),
            before,
            "the folder's own list was not asked to change"
        );
        let file = read_ntfs_security(&secret).expect("read");
        let everybody = |r: &&NtfsPrincipalRow| r.sid == "S-1-5-32-545" || r.sid == "S-1-1-0";
        assert_eq!(file.principals.iter().find(everybody), None);
        assert!(file.principals.iter().all(|r| r.is_inherited), "{file:?}");
    }

    #[test]
    fn one_item_that_refuses_does_not_stop_the_walk() {
        let tmp = tempfile::tempdir().expect("tempdir");
        for name in ["a", "b", "c"] {
            std::fs::create_dir(tmp.path().join(name)).expect("mkdir");
            std::fs::write(tmp.path().join(name).join("x.txt"), b"x").expect("write");
        }
        let mut seen = 0usize;
        let walk = Walk::below(tmp.path(), |item, _| {
            seen += 1;
            match item.file_name().and_then(|n| n.to_str()) {
                Some("b") => Err(ERROR_ACCESS_DENIED),
                Some("c") => Err(ERROR_FILE_NOT_FOUND),
                _ => Ok(()),
            }
        });
        assert_eq!(seen, 6, "what is in the refused folder is tried as well");
        assert_eq!(
            (walk.done, walk.failed),
            (4, 1),
            "gone meanwhile is no failure"
        );
        let (code, text) = walk.outcome().expect_err("one refused");
        assert_eq!(code, ERROR_ACCESS_DENIED);
        assert!(
            text.contains(&tmp.path().join("b").display().to_string()),
            "{text}"
        );
        assert!(text.contains('5'), "the folder itself counts: {text}");
    }

    #[test]
    fn taking_ownership_keeps_the_other_attributes_of_a_file() {
        assert_eq!(attributes_to_set(0), FILE_ATTRIBUTE_NORMAL);
        assert_eq!(attributes_to_set(FILE_ATTRIBUTE_NORMAL | 1), 1);
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = tmp.path().join("hidden.txt");
        std::fs::write(&file, b"x").expect("write");
        let name = wide(&file.to_string_lossy());
        let all = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN_BIT | 0x20;
        assert_ne!(unsafe { SetFileAttributesW(name.as_ptr(), all) }, 0);
        let attr = query_raw_attributes(&file).expect("attributes");
        let admins = resolve_principal_sid("S-1-5-32-544").expect("sid");
        let system = resolve_principal_sid("S-1-5-18").expect("sid");
        enable_security_privileges();
        match unlock_single_node_for_admins(&file, attr, &admins, &system) {
            Ok(()) => assert_eq!(
                query_raw_attributes(&file),
                Some(FILE_ATTRIBUTE_HIDDEN_BIT | 0x20)
            ),
            // Without administrator rights the owner can't be set; the attributes are written before that.
            Err(code) => {
                assert!(!is_current_process_elevated(), "win32 {code}");
                assert_eq!(
                    query_raw_attributes(&file),
                    Some(FILE_ATTRIBUTE_HIDDEN_BIT | 0x20)
                );
            }
        }
    }

    #[test]
    fn a_damaged_list_is_refused_instead_of_shortened() {
        let sid = resolve_principal_sid("S-1-1-0").expect("sid");
        let ace = NewAce::plain(AccessKind::Allow, MASK_READ, 0, &sid, false);
        let list = build_acl(&[ace.clone(), ace]).expect("list");
        assert_eq!(split_acl(&list).map(|l| l.len()), Ok(2));
        assert_eq!(split_acl(&list[..list.len() - 4]), Err(ERROR_INVALID_ACL));
        assert_eq!(split_acl(&[2, 0]), Err(ERROR_INVALID_ACL));
        let mut wrong = list;
        wrong[ACL_HEADER_LEN + 2] = 6;
        assert_eq!(split_acl(&wrong), Err(ERROR_INVALID_ACL));
        assert!(StoredAce::try_from("00140".to_owned()).is_err());
        assert!(StoredAce::try_from("zz".to_owned()).is_err());
    }

    #[test]
    fn choosing_how_to_inherit_and_going_back_changes_nothing() {
        let row = |sid: &str, is_inherited| {
            let (_, row) = build_preset_principal_row(0, true);
            NtfsPrincipalRow {
                sid: sid.to_owned(),
                is_inherited,
                ..row
            }
        };
        let saved = NtfsSecuritySnapshot {
            path: PathBuf::from(r"C:\x"),
            is_dir: true,
            owner_sid: "S-1-5-18".to_owned(),
            owner_display: String::new(),
            dacl_protected: false,
            inheritance_mode: InheritanceMode::Enable,
            principals: vec![
                row("S-1-1-0", false),
                row("S-1-5-11", true),
                row("S-1-5-18", true),
            ],
        };
        let mut snap = saved.clone();
        snap.inheritance_mode = InheritanceMode::DisableRemove;
        assert!(snap.list_differs_from(&saved));
        assert_eq!(snap.principals.iter().filter(|r| snap.keeps(r)).count(), 1);
        snap.inheritance_mode = InheritanceMode::Enable;
        assert!(!snap.list_differs_from(&saved));

        // Changing one inherited entry makes all of them the folder's own.
        snap.own_entry(0);
        assert!(
            !snap.list_differs_from(&saved),
            "that one is its own already"
        );
        snap.own_entry(1);
        assert_eq!(snap.inheritance_mode, InheritanceMode::DisableKeep);
        assert_eq!(snap.to_apply_request(&saved, None, false).entries.len(), 3);
        // ... unless the others are to go anyway.
        let mut snap = saved.clone();
        snap.inheritance_mode = InheritanceMode::DisableRemove;
        snap.own_entry(1);
        assert_eq!(snap.to_apply_request(&saved, None, false).entries.len(), 2);
    }
}
