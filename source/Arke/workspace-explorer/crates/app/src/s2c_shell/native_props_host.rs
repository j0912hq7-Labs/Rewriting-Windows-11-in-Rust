//! Dedicated STA Native Properties Keep-Alive Host (`--s2c-native-props [--page Security] "<target>"`)
//! and Pure-Rust `ISecurityInformation` COM Host for `aclui.dll` (`--s2c-advanced-acl "<path>"`).
//!
//! The child runs its own STA without Explorer server mode. A shell instance keeps
//! the process alive while the property sheet is open. The parent folder provides
//! the data object for its immediate child. For unavailable providers, safe mode,
//! or long paths, the host also has its own General and Security property sheet. Several
//! items get one sheet of Windows' own with what they have in common.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Shell::{Common::ITEMIDLIST, IShellFolder, SHBindToParent};
use windows::core::Interface;

use super::ffi::{
    CSIDL_BITBUCKET, CSIDL_DRIVES, CoInitializeEx, CoTaskMemFree, CoUninitialize, CreateWindowExW,
    DestroyIcon, DispatchMessageW, EnumWindows, FreeLibrary, GetClassNameW, GetCurrentProcessId,
    GetModuleHandleW, GetProcAddress, GetWindowRect, GetWindowThreadProcessId,
    HFONT, HICON, HWND, IsWindowVisible, LPARAM, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW, MSG,
    RECT, SHELLEXECUTEINFOW, SHGetSpecialFolderLocation, SW_SHOW, SendMessageW, SetErrorMode,
    SetForegroundWindow, SetThreadErrorMode, ShellExecuteExW, TranslateMessage, WM_USER, WPARAM,
    from_wide_nul, get_csidl_icon, get_path_icon, make_font, wide,
};
use super::l10n;
use super::security_locale::{self, text as security_text};
use super::ntfs_acl::{
    self, CONTAINER_INHERIT_ACE, DACL_SECURITY_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_HIDDEN_BIT, FILE_ATTRIBUTE_READONLY, FILE_GENERIC_MAPPING, GROUP_SECURITY_INFORMATION,
    GetNamedSecurityInfoW, GetSecurityDescriptorControl, GetSecurityDescriptorDacl,
    GetSecurityDescriptorGroup, GetSecurityDescriptorOwner, GetSecurityDescriptorSacl,
    INHERIT_ONLY_ACE, MASK_FULL_CONTROL, MASK_LIST_FOLDER, MASK_MODIFY, MASK_READ,
    MASK_READ_EXECUTE, MASK_WRITE, MapGenericMask, OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, SACL_SECURITY_INFORMATION, SE_DACL_PROTECTED,
    SE_FILE_OBJECT, SetFileAttributesW, SetNamedSecurityInfoW,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};

const COINIT_APARTMENTTHREADED_RAW: u32 = 0x2;
const COINIT_DISABLE_OLE1DDE_RAW: u32 = 0x4;

const S_OK: i32 = 0;
const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
const E_POINTER: i32 = 0x8000_4003u32 as i32;

const SEE_MASK_INVOKEIDLIST: u32 = 0x0000_000C;
const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;

// ISecurityInformation constants
const SI_EDIT_PERMS: u32 = 0x0000_0000;
const SI_EDIT_OWNER: u32 = 0x0000_0001;
const SI_CONTAINER: u32 = 0x0000_0004;
const SI_ADVANCED: u32 = 0x0000_0010;
const SI_PAGE_TITLE: u32 = 0x0000_0800;

const SI_ACCESS_SPECIFIC: u32 = 0x0001_0000;
const SI_ACCESS_GENERAL: u32 = 0x0002_0000;
const SI_ACCESS_CONTAINER: u32 = 0x0004_0000;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RawGuid {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

static GUID_NULL: RawGuid = RawGuid {
    d1: 0,
    d2: 0,
    d3: 0,
    d4: [0; 8],
};

const IID_IUNKNOWN: RawGuid = RawGuid {
    d1: 0x0000_0000,
    d2: 0x0000,
    d3: 0x0000,
    d4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
};

const IID_ISECURITY_INFORMATION: RawGuid = RawGuid {
    d1: 0x965F_C360,
    d2: 0x16FF,
    d3: 0x11D0,
    d4: [0x91, 0xCB, 0x00, 0xAA, 0x00, 0xBB, 0xB7, 0x23],
};

#[link(name = "user32")]
unsafe extern "system" {
    fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn EnumChildWindows(
        parent: HWND,
        cb: unsafe extern "system" fn(HWND, LPARAM) -> i32,
        lparam: LPARAM,
    ) -> i32;
}

const fn hresult_from_win32(err: u32) -> i32 {
    if err == 0 {
        S_OK
    } else {
        ((err & 0x0000_FFFF) | 0x8007_0000) as i32
    }
}

// ───────────────────────────── 1. SHSetInstanceExplorer Keep-Alive COM ─────────────────────────────

#[repr(C)]
struct IUnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct InstanceExplorerObj {
    vtbl: *const IUnknownVtbl,
    refs: AtomicU32,
}

static INSTANCE_EXPLORER_VTBL: IUnknownVtbl = IUnknownVtbl {
    query_interface: inst_exp_qi,
    add_ref: inst_exp_add_ref,
    release: inst_exp_release,
};

unsafe extern "system" fn inst_exp_qi(
    this: *mut c_void,
    riid: *const RawGuid,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return E_POINTER;
    }
    if !riid.is_null() && unsafe { *riid } == IID_IUNKNOWN {
        unsafe {
            *ppv = this;
            let _ = inst_exp_add_ref(this);
        }
        S_OK
    } else {
        unsafe {
            *ppv = null_mut();
        }
        E_NOINTERFACE
    }
}

unsafe extern "system" fn inst_exp_add_ref(this: *mut c_void) -> u32 {
    let obj = unsafe { &*(this.cast::<InstanceExplorerObj>()) };
    obj.refs.fetch_add(1, Ordering::AcqRel) + 1
}

unsafe extern "system" fn inst_exp_release(this: *mut c_void) -> u32 {
    let obj = unsafe { &*(this.cast::<InstanceExplorerObj>()) };
    let prev = obj.refs.fetch_sub(1, Ordering::AcqRel);
    if prev == 1 {
        // SAFETY: the STA owner and all provider references are now gone.
        // Only the final release can own the original allocation.
        unsafe { drop(Box::from_raw(this.cast::<InstanceExplorerObj>())) };
    }
    prev.saturating_sub(1)
}

fn register_sh_instance_explorer(h_shell32: *mut c_void) -> (*mut InstanceExplorerObj, u32) {
    let obj = Box::into_raw(Box::new(InstanceExplorerObj {
        vtbl: &raw const INSTANCE_EXPLORER_VTBL,
        refs: AtomicU32::new(1),
    }));
    if !h_shell32.is_null() {
        let proc = unsafe { GetProcAddress(h_shell32, c"SHSetInstanceExplorer".as_ptr()) };
        if !proc.is_null() {
            type ShSetInstFn = unsafe extern "system" fn(*mut c_void);
            let f: ShSetInstFn = unsafe { std::mem::transmute(proc) };
            unsafe {
                f(obj.cast());
            }
        }
    }
    let baseline = unsafe { (*obj).refs.load(Ordering::Acquire) };
    (obj, baseline)
}

// ───────────────────────────── 2. Pure-Rust ISecurityInformation COM ─────────────────────────────

#[repr(C)]
struct SI_OBJECT_INFO {
    dw_flags: u32,
    h_instance: *mut c_void,
    psz_server_name: *const u16,
    psz_object_name: *const u16,
    psz_page_title: *const u16,
    guid_object_type: RawGuid,
}

#[repr(C)]
struct SI_ACCESS {
    pguid: *const RawGuid,
    mask: u32,
    psz_name: *const u16,
    dw_flags: u32,
}

#[repr(C)]
struct SI_INHERIT_TYPE {
    pguid: *const RawGuid,
    dw_flags: u32,
    psz_name: *const u16,
}

const _: () = assert!(size_of::<SI_OBJECT_INFO>() == 56);
const _: () = assert!(size_of::<SI_ACCESS>() == 32);
const _: () = assert!(size_of::<SI_INHERIT_TYPE>() == 24);

#[repr(C)]
struct ISecurityInformationVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_object_information: unsafe extern "system" fn(*mut c_void, *mut SI_OBJECT_INFO) -> i32,
    get_security:
        unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void, i32) -> i32,
    set_security: unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> i32,
    get_access_rights: unsafe extern "system" fn(
        *mut c_void,
        *const RawGuid,
        u32,
        *mut *const SI_ACCESS,
        *mut u32,
        *mut u32,
    ) -> i32,
    map_generic:
        unsafe extern "system" fn(*mut c_void, *const RawGuid, *mut u8, *mut u32) -> i32,
    get_inherit_types:
        unsafe extern "system" fn(*mut c_void, *mut *const SI_INHERIT_TYPE, *mut u32) -> i32,
    property_sheet_page_callback:
        unsafe extern "system" fn(*mut c_void, HWND, u32, u32) -> i32,
}

#[repr(C)]
struct S2CSecurityInformation {
    vtbl: *const ISecurityInformationVtbl,
    refs: AtomicU32,
    target_path: PathBuf,
    long_path_w: Vec<u16>,
    object_name_w: Vec<u16>,
    page_title_w: Vec<u16>,
    is_dir: bool,
    access_labels: Vec<Vec<u16>>,
    access_items: Vec<SI_ACCESS>,
    inherit_labels: Vec<Vec<u16>>,
    inherit_items: Vec<SI_INHERIT_TYPE>,
}

static SECURITY_INFO_VTBL: ISecurityInformationVtbl = ISecurityInformationVtbl {
    query_interface: sec_qi,
    add_ref: sec_add_ref,
    release: sec_release,
    get_object_information: sec_get_object_info,
    get_security: sec_get_security,
    set_security: sec_set_security,
    get_access_rights: sec_get_access_rights,
    map_generic: sec_map_generic,
    get_inherit_types: sec_get_inherit_types,
    property_sheet_page_callback: sec_page_callback,
};

impl S2CSecurityInformation {
    fn new_com_ptr(path: &Path) -> *mut c_void {
        let clean = ntfs_acl::lexical_clean_path(path);
        let is_dir = ntfs_acl::query_raw_attributes(&clean)
            .is_some_and(|a| (a & FILE_ATTRIBUTE_DIRECTORY) != 0);
        let long_path_w = wide(&ntfs_acl::to_win32_long_path(&clean));
        let obj_name = clean
            .file_name()
            .map_or_else(|| clean.display().to_string(), |n| n.to_string_lossy().into_owned());
        let lang = l10n::current_lang();
        let page_title = security_text(lang, "Security");

        let container_inherit = u32::from(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE);
        let raw_rights: &[(&str, u32, u32)] = &[
            (
                "Full control",
                MASK_FULL_CONTROL,
                SI_ACCESS_GENERAL | SI_ACCESS_SPECIFIC | container_inherit,
            ),
            (
                "Modify",
                MASK_MODIFY,
                SI_ACCESS_GENERAL | container_inherit,
            ),
            (
                "Read & execute",
                MASK_READ_EXECUTE,
                SI_ACCESS_GENERAL | container_inherit,
            ),
            (
                "List folder contents",
                MASK_LIST_FOLDER,
                SI_ACCESS_CONTAINER | u32::from(CONTAINER_INHERIT_ACE),
            ),
            (
                "Read",
                MASK_READ,
                SI_ACCESS_GENERAL | container_inherit,
            ),
            (
                "Write",
                MASK_WRITE,
                SI_ACCESS_GENERAL | container_inherit,
            ),
            (
                "Traverse folder / execute file",
                0x0000_0020,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "List folder / read data",
                0x0000_0001,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Read attributes",
                0x0000_0080,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Read extended attributes",
                0x0000_0008,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Create files / write data",
                0x0000_0002,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Create folders / append data",
                0x0000_0004,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Write attributes",
                0x0000_0100,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Write extended attributes",
                0x0000_0010,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Delete subfolders and files",
                0x0000_0040,
                SI_ACCESS_SPECIFIC | SI_ACCESS_CONTAINER,
            ),
            ("Delete", 0x0001_0000, SI_ACCESS_SPECIFIC),
            (
                "Read permissions",
                0x0002_0000,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Change permissions",
                0x0004_0000,
                SI_ACCESS_SPECIFIC,
            ),
            (
                "Take ownership",
                0x0008_0000,
                SI_ACCESS_SPECIFIC,
            ),
        ];

        let mut access_labels: Vec<Vec<u16>> = Vec::with_capacity(raw_rights.len());
        for &(en_s, _, _) in raw_rights {
            access_labels.push(wide(security_text(lang, en_s)));
        }
        let mut access_items: Vec<SI_ACCESS> = Vec::with_capacity(raw_rights.len());
        for (i, &(_, mask, flags)) in raw_rights.iter().enumerate() {
            access_items.push(SI_ACCESS {
                pguid: &raw const GUID_NULL,
                mask,
                psz_name: access_labels[i].as_ptr(),
                dw_flags: flags,
            });
        }

        let oi = u32::from(OBJECT_INHERIT_ACE);
        let ci = u32::from(CONTAINER_INHERIT_ACE);
        let io = u32::from(INHERIT_ONLY_ACE);
        let raw_inherits: &[(u32, &str)] = &[
            (0, "This folder only"),
            (
                oi | ci,
                "This folder, subfolders and files",
            ),
            (ci, "This folder and subfolders"),
            (oi, "This folder and files"),
            (io | oi | ci, "Subfolders and files only"),
            (io | ci, "Subfolders only"),
            (io | oi, "Files only"),
        ];
        let mut inherit_labels: Vec<Vec<u16>> = Vec::with_capacity(raw_inherits.len());
        for &(_, en_s) in raw_inherits {
            inherit_labels.push(wide(security_text(lang, en_s)));
        }
        let mut inherit_items: Vec<SI_INHERIT_TYPE> = Vec::with_capacity(raw_inherits.len());
        for (i, &(flags, _)) in raw_inherits.iter().enumerate() {
            inherit_items.push(SI_INHERIT_TYPE {
                pguid: &raw const GUID_NULL,
                dw_flags: flags,
                psz_name: inherit_labels[i].as_ptr(),
            });
        }

        let boxed = Box::new(Self {
            vtbl: &raw const SECURITY_INFO_VTBL,
            refs: AtomicU32::new(1),
            target_path: clean,
            long_path_w,
            object_name_w: wide(&obj_name),
            page_title_w: wide(page_title),
            is_dir,
            access_labels,
            access_items,
            inherit_labels,
            inherit_items,
        });
        Box::into_raw(boxed).cast()
    }
}

unsafe extern "system" fn sec_qi(
    this: *mut c_void,
    riid: *const RawGuid,
    ppv: *mut *mut c_void,
) -> i32 {
    if ppv.is_null() {
        return E_POINTER;
    }
    if !riid.is_null() {
        let g = unsafe { *riid };
        if g == IID_IUNKNOWN || g == IID_ISECURITY_INFORMATION {
            unsafe {
                *ppv = this;
                let _ = sec_add_ref(this);
            }
            return S_OK;
        }
    }
    unsafe {
        *ppv = null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn sec_add_ref(this: *mut c_void) -> u32 {
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };
    obj.refs.fetch_add(1, Ordering::AcqRel) + 1
}

unsafe extern "system" fn sec_release(this: *mut c_void) -> u32 {
    let ptr = this.cast::<S2CSecurityInformation>();
    let prev = unsafe { (*ptr).refs.fetch_sub(1, Ordering::AcqRel) };
    if prev <= 1 {
        unsafe {
            drop(Box::from_raw(ptr));
        }
        0
    } else {
        prev - 1
    }
}

unsafe extern "system" fn sec_get_object_info(
    this: *mut c_void,
    p_info: *mut SI_OBJECT_INFO,
) -> i32 {
    if p_info.is_null() {
        return E_POINTER;
    }
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };
    let mut flags = SI_EDIT_PERMS | SI_EDIT_OWNER | SI_ADVANCED | SI_PAGE_TITLE;
    if obj.is_dir {
        flags |= SI_CONTAINER;
    }
    unsafe {
        (*p_info).dw_flags = flags;
        (*p_info).h_instance = GetModuleHandleW(null());
        (*p_info).psz_server_name = null();
        (*p_info).psz_object_name = obj.object_name_w.as_ptr();
        (*p_info).psz_page_title = obj.page_title_w.as_ptr();
        (*p_info).guid_object_type = GUID_NULL;
    }
    S_OK
}

unsafe extern "system" fn sec_get_security(
    this: *mut c_void,
    requested_info: u32,
    pp_sd: *mut *mut c_void,
    _f_default: i32,
) -> i32 {
    if pp_sd.is_null() {
        return E_POINTER;
    }
    unsafe {
        *pp_sd = null_mut();
    }
    ntfs_acl::enable_security_privileges();
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };
    let mut rc = unsafe {
        GetNamedSecurityInfoW(
            obj.long_path_w.as_ptr(),
            SE_FILE_OBJECT,
            requested_info,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
            pp_sd,
        )
    };
    if rc != 0 && (requested_info & SACL_SECURITY_INFORMATION) != 0 {
        let trimmed = requested_info & !SACL_SECURITY_INFORMATION;
        if trimmed != 0 {
            rc = unsafe {
                GetNamedSecurityInfoW(
                    obj.long_path_w.as_ptr(),
                    SE_FILE_OBJECT,
                    trimmed,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    pp_sd,
                )
            };
        }
    }
    hresult_from_win32(rc)
}

unsafe extern "system" fn sec_set_security(
    this: *mut c_void,
    mut security_info: u32,
    p_sd: *mut c_void,
) -> i32 {
    if p_sd.is_null() {
        return E_POINTER;
    }
    ntfs_acl::enable_security_privileges();
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };

    let mut owner: *mut c_void = null_mut();
    let mut group: *mut c_void = null_mut();
    let mut dacl: *mut c_void = null_mut();
    let mut sacl: *mut c_void = null_mut();
    let mut present = 0i32;
    let mut defaulted = 0i32;

    if (security_info & OWNER_SECURITY_INFORMATION) != 0 {
        let _ = unsafe { GetSecurityDescriptorOwner(p_sd, &mut owner, &mut defaulted) };
    }
    if (security_info & GROUP_SECURITY_INFORMATION) != 0 {
        let _ = unsafe { GetSecurityDescriptorGroup(p_sd, &mut group, &mut defaulted) };
    }
    if (security_info & DACL_SECURITY_INFORMATION) != 0 {
        let _ = unsafe { GetSecurityDescriptorDacl(p_sd, &mut present, &mut dacl, &mut defaulted) };
        let mut ctrl: u16 = 0;
        let mut rev: u32 = 0;
        if unsafe { GetSecurityDescriptorControl(p_sd, &mut ctrl, &mut rev) } != 0 {
            if (ctrl & SE_DACL_PROTECTED) != 0 {
                security_info |= PROTECTED_DACL_SECURITY_INFORMATION;
            } else {
                security_info |= UNPROTECTED_DACL_SECURITY_INFORMATION;
            }
        }
    }
    if (security_info & SACL_SECURITY_INFORMATION) != 0 {
        let _ = unsafe { GetSecurityDescriptorSacl(p_sd, &mut present, &mut sacl, &mut defaulted) };
    }

    let mut path_buf = obj.long_path_w.clone();
    let rc = unsafe {
        SetNamedSecurityInfoW(
            path_buf.as_mut_ptr(),
            SE_FILE_OBJECT,
            security_info,
            owner,
            group,
            dacl,
            sacl,
        )
    };
    let _ = &obj.target_path;
    hresult_from_win32(rc)
}

unsafe extern "system" fn sec_get_access_rights(
    this: *mut c_void,
    _pguid: *const RawGuid,
    _dw_flags: u32,
    pp_access: *mut *const SI_ACCESS,
    pc_accesses: *mut u32,
    pi_default_access: *mut u32,
) -> i32 {
    if pp_access.is_null() || pc_accesses.is_null() || pi_default_access.is_null() {
        return E_POINTER;
    }
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };
    unsafe {
        *pp_access = obj.access_items.as_ptr();
        *pc_accesses = obj.access_items.len() as u32;
        *pi_default_access = 2; // Read & execute
    }
    S_OK
}

unsafe extern "system" fn sec_map_generic(
    _this: *mut c_void,
    _pguid: *const RawGuid,
    _p_ace_flags: *mut u8,
    p_mask: *mut u32,
) -> i32 {
    if p_mask.is_null() {
        return E_POINTER;
    }
    unsafe {
        MapGenericMask(p_mask, &FILE_GENERIC_MAPPING);
    }
    S_OK
}

unsafe extern "system" fn sec_get_inherit_types(
    this: *mut c_void,
    pp_inherit: *mut *const SI_INHERIT_TYPE,
    pc_inherit: *mut u32,
) -> i32 {
    if pp_inherit.is_null() || pc_inherit.is_null() {
        return E_POINTER;
    }
    let obj = unsafe { &*(this.cast::<S2CSecurityInformation>()) };
    unsafe {
        *pp_inherit = obj.inherit_items.as_ptr();
        *pc_inherit = obj.inherit_items.len() as u32;
    }
    S_OK
}

unsafe extern "system" fn sec_page_callback(
    _this: *mut c_void,
    _hwnd: HWND,
    _u_msg: u32,
    _u_page: u32,
) -> i32 {
    S_OK
}

// ───────────────────────────── 3. `--s2c-advanced-acl` Host ─────────────────────────────

fn init_common_controls() {
    #[repr(C)]
    struct INITCOMMONCONTROLSEX {
        dw_size: u32,
        dw_icc: u32,
    }
    let dll = wide("comctl32.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return;
    }
    let proc = unsafe { GetProcAddress(hmod, c"InitCommonControlsEx".as_ptr()) };
    if !proc.is_null() {
        type InitFn = unsafe extern "system" fn(*const INITCOMMONCONTROLSEX) -> i32;
        let f: InitFn = unsafe { std::mem::transmute(proc) };
        let icc = INITCOMMONCONTROLSEX {
            dw_size: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dw_icc: 0x0000_40FF,
        };
        unsafe {
            let _ = f(&icc);
        }
    }
}

/// Runs `aclui.dll!EditSecurity(HWND(0), psi)` synchronously in STA (`--s2c-advanced-acl "<path>"`).
pub fn run_advanced_acl_host(target: &Path) -> i32 {
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    let com_hr =
        unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED_RAW | COINIT_DISABLE_OLE1DDE_RAW) };
    init_common_controls();

    let aclui_w = wide("aclui.dll");
    let h_aclui =
        unsafe { LoadLibraryExW(aclui_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let mut exit_code = 0i32;
    if !h_aclui.is_null() {
        let p_edit = unsafe { GetProcAddress(h_aclui, c"EditSecurity".as_ptr()) };
        if !p_edit.is_null() {
            type EditSecurityFn = unsafe extern "system" fn(HWND, *mut c_void) -> i32;
            let edit_sec: EditSecurityFn = unsafe { std::mem::transmute(p_edit) };
            let psi = S2CSecurityInformation::new_com_ptr(target);
            let ok = unsafe { edit_sec(null_mut(), psi) };
            unsafe {
                let _ = sec_release(psi);
            }
            if ok == 0 {
                // If aclui returned FALSE without opening (e.g. missing MUI resource), fallback cleanly
                exit_code = run_comctl_fallback_property_sheet(&target.to_string_lossy(), Some("Security"));
            }
        } else {
            exit_code = super::ntfs_acl_win32_ui::run_ntfs_security_window(target);
        }
        unsafe {
            let _ = FreeLibrary(h_aclui);
        }
    } else {
        exit_code = super::ntfs_acl_win32_ui::run_ntfs_security_window(target);
    }

    if com_hr == 0 || com_hr == 1 {
        unsafe {
            CoUninitialize();
        }
    }
    exit_code
}

// ───────────────────────────── 4. Mathematical Zero-Failure PropertySheetW Fallback ─────────────────────────────

#[repr(C)]
struct PROPSHEETPAGEW_V1 {
    dw_size: u32,
    dw_flags: u32,
    h_instance: *mut c_void,
    p_resource: *const c_void,
    h_icon: *mut c_void,
    psz_title: *const u16,
    pfn_dlg_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> isize>,
    l_param: LPARAM,
    pfn_callback: *const c_void,
    pc_ref_parent: *mut u32,
}

#[repr(C)]
struct PROPSHEETHEADERW_V1 {
    dw_size: u32,
    dw_flags: u32,
    hwnd_parent: HWND,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    psz_caption: *const u16,
    n_pages: u32,
    _pad: u32,
    n_start_page: usize,
    phpage: *const *mut c_void,
    pfn_callback: *const c_void,
}

const _: () = assert!(size_of::<PROPSHEETPAGEW_V1>() == 72);
const _: () = assert!(size_of::<PROPSHEETHEADERW_V1>() == 72);

#[repr(C, align(4))]
struct AlignedDlgTemplateBuf {
    words: [u16; 64],
}

fn build_empty_prop_page_template() -> AlignedDlgTemplateBuf {
    // DLGTEMPLATE header (18 bytes = 9 u16 words):
    // style = WS_CHILD (0x4000_0000) | WS_VISIBLE (0x1000_0000) | DS_CONTROL (0x0400) | DS_SETFONT (0x0040)
    let style: u32 = 0x5000_0440;
    let ex_style: u32 = 0;
    let mut buf = AlignedDlgTemplateBuf { words: [0u16; 64] };
    buf.words[0] = (style & 0xFFFF) as u16;
    buf.words[1] = (style >> 16) as u16;
    buf.words[2] = (ex_style & 0xFFFF) as u16;
    buf.words[3] = (ex_style >> 16) as u16;
    buf.words[4] = 0; // cdit = 0 (controls created in WM_INITDIALOG)
    buf.words[5] = 0; // x
    buf.words[6] = 0; // y
    buf.words[7] = 252; // cx (DLU)
    buf.words[8] = 218; // cy (DLU)
    buf.words[9] = 0; // menu = none
    buf.words[10] = 0; // class = default dialog
    buf.words[11] = 0; // title = empty
    buf.words[12] = 9; // 9pt font
    for (i, u) in wide("Microsoft YaHei UI").into_iter().enumerate() {
        if 13 + i < buf.words.len() {
            buf.words[13 + i] = u;
        }
    }
    buf
}

struct GeneralPageCtx {
    raw_target: String,
    clean_path: PathBuf,
    is_virtual: bool,
    is_dir: bool,
    attrs: u32,
    icon: HICON,
    font: HFONT,
    chk_readonly: HWND,
    chk_hidden: HWND,
}

impl Drop for GeneralPageCtx {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
        if !self.font.is_null() {
            unsafe {
                let _ = super::ffi::DeleteObject(self.font);
            }
        }
    }
}

/// The attributes to write when the page's two boxes stand like this; `None` when that changes nothing.
fn attributes_after(current: u32, read_only: bool, hidden: bool) -> Option<u32> {
    let mut wanted = current & !(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN_BIT);
    if read_only {
        wanted |= FILE_ATTRIBUTE_READONLY;
    }
    if hidden {
        wanted |= FILE_ATTRIBUTE_HIDDEN_BIT;
    }
    (wanted != current).then(|| ntfs_acl::attributes_to_set(wanted))
}

/// Gives `path` the attributes the page's two boxes ask for. Its other ones stay as they are.
fn apply_attributes(path: &Path, read_only: bool, hidden: bool) -> std::io::Result<()> {
    let Some(current) = ntfs_acl::query_raw_attributes(path) else {
        return Err(std::io::Error::last_os_error());
    };
    let Some(wanted) = attributes_after(current, read_only, hidden) else {
        return Ok(());
    };
    let name = wide(&ntfs_acl::to_win32_long_path(path));
    // SAFETY: the name is a live string that ends in a null.
    if unsafe { SetFileAttributesW(name.as_ptr(), wanted) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

unsafe extern "system" fn general_page_dlg_proc(
    hdlg: HWND,
    msg: u32,
    _w: WPARAM,
    l: LPARAM,
) -> isize {
    const WM_INITDIALOG: u32 = 0x0110;
    const WM_NOTIFY: u32 = 0x004E;
    const WM_SETFONT: u32 = 0x0030;
    const STM_SETICON: u32 = 0x0170;
    const BM_SETCHECK: u32 = 0x00F1;
    const BM_GETCHECK: u32 = 0x00F0;
    const PSN_APPLY: i32 = -202;
    const PSNRET_INVALID_NOCHANGEPAGE: isize = 2;
    const DWLP_MSGRESULT: i32 = 0;

    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const SS_ICON: u32 = 0x0000_0003;
    const ES_READONLY: u32 = 0x0000_0800;
    const BS_AUTOCHECKBOX: u32 = 0x0000_0003;

    #[repr(C)]
    struct NMHDR {
        hwnd_from: HWND,
        id_from: usize,
        code: i32,
    }

    if msg == WM_INITDIALOG && l != 0 {
        let psp = unsafe { &*(l as *const PROPSHEETPAGEW_V1) };
        let ctx_ptr = psp.l_param as *mut GeneralPageCtx;
        if ctx_ptr.is_null() {
            return 1;
        }
        unsafe {
            let _ = super::ffi::SetWindowLongPtrW(hdlg, -21, ctx_ptr as isize); // GWLP_USERDATA
        }
        let ctx = unsafe { &mut *ctx_ptr };
        let dpi = super::live_window_dpi(hdlg);
        let sc = |dip: i32| (dip * dpi + 48) / 96;
        ctx.font = make_font(sc(13), 400);
        let hinst = unsafe { GetModuleHandleW(null()) };
        let lang = l10n::current_lang();

        let mk_ctrl = |cls: &str, txt: &str, style: u32, x: i32, y: i32, w: i32, h: i32| -> HWND {
            let wc = wide(cls);
            let wt = wide(txt);
            let hc = unsafe {
                CreateWindowExW(
                    0,
                    wc.as_ptr(),
                    wt.as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    sc(x),
                    sc(y),
                    sc(w),
                    sc(h),
                    hdlg,
                    null_mut(),
                    hinst,
                    null_mut(),
                )
            };
            if !hc.is_null() && !ctx.font.is_null() {
                unsafe {
                    let _ = SendMessageW(hc, WM_SETFONT, ctx.font as WPARAM, 1);
                }
            }
            hc
        };

        let h_ico = mk_ctrl("STATIC", "", SS_ICON, 16, 14, 36, 36);
        if !h_ico.is_null() && !ctx.icon.is_null() {
            unsafe {
                let _ = SendMessageW(h_ico, STM_SETICON, ctx.icon as WPARAM, 0);
            }
        }

        let display_name = if ctx.raw_target.contains("645FF040-5081-101B-9F08-00AA002F954E") {
            l10n::tr("place.recycle_bin").to_owned()
        } else {
            ctx.clean_path.file_name().map_or_else(
                || ctx.clean_path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            )
        };
        let _ = mk_ctrl("EDIT", &display_name, ES_READONLY, 64, 22, 260, 22);

        let type_str = if ctx.is_virtual {
            security_text(lang, "System Folder").to_owned()
        } else if ctx.is_dir {
            l10n::tr("fb.type_folder").to_owned()
        } else {
            l10n::tr("fb.type_file").to_owned()
        };
        let loc_str = if ctx.is_virtual {
            l10n::tr("fb.desktop").to_owned()
        } else {
            ctx.clean_path
                .parent()
                .map_or_else(|| ctx.clean_path.display().to_string(), |p| p.display().to_string())
        };
        let size_str = if ctx.is_virtual || ctx.is_dir {
            "—".to_owned()
        } else {
            std::fs::metadata(ntfs_acl::to_win32_long_path(&ctx.clean_path))
                .map(|m| format!("{} B", m.len()))
                .unwrap_or_else(|_| "0 B".to_owned())
        };

        let rows = [
            (security_text(lang, "Type:"), type_str.as_str()),
            (security_text(lang, "Location:"), loc_str.as_str()),
            (security_text(lang, "Size:"), size_str.as_str()),
        ];
        let mut ry = 68;
        for (lbl, val) in rows {
            let _ = mk_ctrl("STATIC", lbl, 0, 16, ry, 72, 20);
            let _ = mk_ctrl("EDIT", val, ES_READONLY, 92, ry, 236, 20);
            ry += 28;
        }

        if !ctx.is_virtual {
            let _ = mk_ctrl(
                "STATIC",
                security_text(lang, "Attributes:"),
                0,
                16,
                ry + 8,
                72,
                20,
            );
            ctx.chk_readonly = mk_ctrl(
                "BUTTON",
                security_text(lang, "Read-only"),
                BS_AUTOCHECKBOX,
                92,
                ry + 6,
                104,
                22,
            );
            ctx.chk_hidden = mk_ctrl(
                "BUTTON",
                security_text(lang, "Hidden"),
                BS_AUTOCHECKBOX,
                204,
                ry + 6,
                104,
                22,
            );
            if (ctx.attrs & FILE_ATTRIBUTE_READONLY) != 0 {
                unsafe {
                    let _ = SendMessageW(ctx.chk_readonly, BM_SETCHECK, 1, 0);
                }
            }
            if (ctx.attrs & FILE_ATTRIBUTE_HIDDEN_BIT) != 0 {
                unsafe {
                    let _ = SendMessageW(ctx.chk_hidden, BM_SETCHECK, 1, 0);
                }
            }
        }
        return 1;
    }

    if msg == WM_NOTIFY && l != 0 {
        let nm = unsafe { &*(l as *const NMHDR) };
        if nm.code == PSN_APPLY {
            let ptr = unsafe { super::ffi::GetWindowLongPtrW(hdlg, -21) } as *mut GeneralPageCtx;
            if !ptr.is_null() {
                let ctx = unsafe { &mut *ptr };
                if !ctx.is_virtual && !ctx.chk_readonly.is_null() && !ctx.chk_hidden.is_null() {
                    let ro = unsafe { SendMessageW(ctx.chk_readonly, BM_GETCHECK, 0, 0) } == 1;
                    let hi = unsafe { SendMessageW(ctx.chk_hidden, BM_GETCHECK, 0, 0) } == 1;
                    if let Err(e) = apply_attributes(&ctx.clean_path, ro, hi) {
                        log::warn!("s2c-native-props: attributes: {e}");
                        let title = security_text(l10n::current_lang(), "Attributes:");
                        let title = title.trim_end_matches([':', '：']);
                        let text = format!("{}\n\n{e}", ctx.clean_path.display());
                        let _ = ntfs_acl::warning_box(hdlg, title, &text, 0);
                        // The sheet stays open with what was asked for.
                        unsafe {
                            let _ = super::ffi::SetWindowLongPtrW(
                                hdlg,
                                DWLP_MSGRESULT,
                                PSNRET_INVALID_NOCHANGEPAGE,
                            );
                        }
                    }
                }
            }
            return 1;
        }
    }
    0
}

/// Guaranteed zero-failure Win32 `#32770` Property Sheet fallback (`comctl32.dll!PropertySheetW`
/// + `aclui.dll!CreateSecurityPage`).
fn run_comctl_fallback_property_sheet(raw_target: &str, opt_page: Option<&str>) -> i32 {
    let comctl_w = wide("comctl32.dll");
    let h_comctl =
        unsafe { LoadLibraryExW(comctl_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if h_comctl.is_null() {
        return super::ntfs_acl_win32_ui::run_ntfs_security_window(Path::new(raw_target));
    }
    let p_create_page = unsafe { GetProcAddress(h_comctl, c"CreatePropertySheetPageW".as_ptr()) };
    let p_prop_sheet = unsafe { GetProcAddress(h_comctl, c"PropertySheetW".as_ptr()) };
    if p_create_page.is_null() || p_prop_sheet.is_null() {
        unsafe {
            let _ = FreeLibrary(h_comctl);
        }
        return super::ntfs_acl_win32_ui::run_ntfs_security_window(Path::new(raw_target));
    }

    type CreatePageFn = unsafe extern "system" fn(*const PROPSHEETPAGEW_V1) -> *mut c_void;
    type PropSheetFn = unsafe extern "system" fn(*const PROPSHEETHEADERW_V1) -> isize;
    let create_page: CreatePageFn = unsafe { std::mem::transmute(p_create_page) };
    let prop_sheet: PropSheetFn = unsafe { std::mem::transmute(p_prop_sheet) };

    let stripped = ntfs_acl::strip_verbatim_prefix(raw_target);
    let is_virtual = stripped.starts_with("::{") || stripped.to_ascii_lowercase().starts_with("shell:");
    let clean_path = ntfs_acl::lexical_clean_path(Path::new(&stripped));
    let attrs = if is_virtual {
        0
    } else {
        ntfs_acl::query_raw_attributes(&clean_path).unwrap_or(0)
    };
    let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;
    let icon = if stripped.contains("645FF040-5081-101B-9F08-00AA002F954E") {
        get_csidl_icon(CSIDL_BITBUCKET, true)
    } else if !is_virtual {
        let h = get_path_icon(&clean_path.to_string_lossy(), is_dir, true);
        if h.is_null() {
            get_csidl_icon(CSIDL_DRIVES, true)
        } else {
            h
        }
    } else {
        get_csidl_icon(CSIDL_DRIVES, true)
    };

    let mut ctx = Box::new(GeneralPageCtx {
        raw_target: stripped.clone(),
        clean_path: clean_path.clone(),
        is_virtual,
        is_dir,
        attrs,
        icon,
        font: null_mut(),
        chk_readonly: null_mut(),
        chk_hidden: null_mut(),
    });

    let lang = l10n::current_lang();
    let gen_title = wide(security_text(lang, "General"));
    let tmpl = build_empty_prop_page_template();
    let psp = PROPSHEETPAGEW_V1 {
        dw_size: size_of::<PROPSHEETPAGEW_V1>() as u32,
        dw_flags: 0x0001 | 0x0008, // PSP_DLGINDIRECT | PSP_USETITLE
        h_instance: unsafe { GetModuleHandleW(null()) },
        p_resource: (&raw const tmpl).cast(),
        h_icon: null_mut(),
        psz_title: gen_title.as_ptr(),
        pfn_dlg_proc: Some(general_page_dlg_proc),
        l_param: (&raw mut *ctx) as LPARAM,
        pfn_callback: null(),
        pc_ref_parent: null_mut(),
    };

    let mut pages: Vec<*mut c_void> = Vec::with_capacity(2);
    let h_gen = unsafe { create_page(&psp) };
    if !h_gen.is_null() {
        pages.push(h_gen);
    }

    let mut h_aclui: *mut c_void = null_mut();
    let mut psi: *mut c_void = null_mut();
    if !is_virtual && ntfs_acl::query_raw_attributes(&clean_path).is_some() {
        let aclui_w = wide("aclui.dll");
        h_aclui =
            unsafe { LoadLibraryExW(aclui_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if !h_aclui.is_null() {
            let p_create_sec = unsafe { GetProcAddress(h_aclui, c"CreateSecurityPage".as_ptr()) };
            if !p_create_sec.is_null() {
                type CreateSecPageFn = unsafe extern "system" fn(*mut c_void) -> *mut c_void;
                let create_sec: CreateSecPageFn = unsafe { std::mem::transmute(p_create_sec) };
                psi = S2CSecurityInformation::new_com_ptr(&clean_path);
                let h_sec = unsafe { create_sec(psi) };
                if !h_sec.is_null() {
                    pages.push(h_sec);
                }
            }
        }
    }

    let wants_security = opt_page.is_some_and(security_locale::security_tab);
    let start_idx = if wants_security && pages.len() >= 2 {
        1usize
    } else {
        0usize
    };

    let caption_str = if stripped.contains("645FF040-5081-101B-9F08-00AA002F954E") {
        l10n::tr("place.recycle_bin").to_owned()
    } else {
        clean_path.file_name().map_or_else(
            || clean_path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let wcaption = wide(&caption_str);

    if !pages.is_empty() {
        let psh = PROPSHEETHEADERW_V1 {
            dw_size: size_of::<PROPSHEETHEADERW_V1>() as u32,
            dw_flags: 0x0001, // PSH_PROPTITLE
            hwnd_parent: null_mut(),
            h_instance: unsafe { GetModuleHandleW(null()) },
            h_icon: null_mut(),
            psz_caption: wcaption.as_ptr(),
            n_pages: pages.len() as u32,
            _pad: 0,
            n_start_page: start_idx,
            phpage: pages.as_ptr(),
            pfn_callback: null(),
        };
        unsafe {
            let _ = prop_sheet(&psh);
        }
    }

    if !psi.is_null() {
        unsafe {
            let _ = sec_release(psi);
        }
    }
    if !h_aclui.is_null() {
        unsafe {
            let _ = FreeLibrary(h_aclui);
        }
    }
    unsafe {
        let _ = FreeLibrary(h_comctl);
    }
    0
}

// ───────────────────────────── 5. `--s2c-native-props` Primary STA Keep-Alive Host ─────────────────────────────

fn find_own_visible_32770_dialogs(my_pid: u32) -> Vec<HWND> {
    struct Ctx {
        pid: u32,
        out: Vec<HWND>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut pid = 0u32;
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, &mut pid);
        }
        if pid == ctx.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
            let mut cls = [0u16; 32];
            let n = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) };
            if n > 0 && from_wide_nul(&cls[..n as usize]) == "#32770" {
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut rc) } != 0
                    && rc.width() > 40
                    && rc.height() > 40
                {
                    ctx.out.push(hwnd);
                }
            }
        }
        1
    }
    let mut ctx = Ctx {
        pid: my_pid,
        out: Vec::new(),
    };
    unsafe {
        let _ = EnumWindows(cb, (&raw mut ctx) as LPARAM);
    }
    ctx.out
}

fn select_matching_propsheet_tab(dlg_hwnd: HWND, wanted_page: &str) -> bool {
    const TCM_GETITEMCOUNT: u32 = 0x1304;
    const TCM_GETITEMW: u32 = 0x133C;
    const TCM_GETCURSEL: u32 = 0x130B;
    const TCM_SETCURFOCUS: u32 = 0x1330;
    const PSM_SETCURSEL: u32 = WM_USER + 101;
    const TCIF_TEXT: u32 = 0x0001;

    #[repr(C)]
    struct TCITEMW {
        mask: u32,
        dw_state: u32,
        dw_state_mask: u32,
        psz_text: *mut u16,
        cch_text_max: i32,
        i_image: i32,
        l_param: LPARAM,
    }

    unsafe extern "system" fn find_tab_cb(child: HWND, lparam: LPARAM) -> i32 {
        let slot = unsafe { &mut *(lparam as *mut HWND) };
        let mut cls = [0u16; 64];
        let n = unsafe { GetClassNameW(child, cls.as_mut_ptr(), cls.len() as i32) };
        if n > 0 && from_wide_nul(&cls[..n as usize]) == "SysTabControl32" {
            *slot = child;
            return 0;
        }
        1
    }

    let mut tab_hwnd: HWND = null_mut();
    unsafe {
        let _ = EnumChildWindows(dlg_hwnd, find_tab_cb, (&raw mut tab_hwnd) as LPARAM);
    }
    if tab_hwnd.is_null() {
        return false;
    }

    let count = unsafe { SendMessageW(tab_hwnd, TCM_GETITEMCOUNT, 0, 0) };
    if count <= 0 {
        return false;
    }

    let want_low = wanted_page.trim().to_ascii_lowercase();
    let want_sec = security_locale::security_tab(wanted_page);

    for idx in 0..count {
        let mut text_buf = [0u16; 128];
        let mut item = TCITEMW {
            mask: TCIF_TEXT,
            dw_state: 0,
            dw_state_mask: 0,
            psz_text: text_buf.as_mut_ptr(),
            cch_text_max: text_buf.len() as i32,
            i_image: 0,
            l_param: 0,
        };
        let ok = unsafe {
            SendMessageW(
                tab_hwnd,
                TCM_GETITEMW,
                idx as WPARAM,
                (&raw mut item) as LPARAM,
            )
        };
        if ok == 0 {
            continue;
        }
        let title = from_wide_nul(&text_buf).trim().to_owned();
        let title_low = title.to_ascii_lowercase();
        let matched = if want_sec {
            title_low.contains("security")
                || title.contains("安全")
                || title.contains("セキュリティ")
                || title.contains("보안")
        } else {
            title_low == want_low || title.eq_ignore_ascii_case(wanted_page.trim())
        };
        if matched {
            let cur = unsafe { SendMessageW(tab_hwnd, TCM_GETCURSEL, 0, 0) };
            if cur != idx {
                unsafe {
                    let _ = SendMessageW(dlg_hwnd, PSM_SETCURSEL, idx as WPARAM, 0);
                    let _ = SendMessageW(tab_hwnd, TCM_SETCURFOCUS, idx as WPARAM, 0);
                }
            }
            return true;
        }
    }
    false
}

/// # Safety
/// The caller is on an initialized STA and owns a valid absolute PIDL for
/// the duration of this call. SHBindToParent borrows its final SHITEMID.
/// Passing the whole path as a single child produces an invalid shell list.
// SAFETY: Only pass a live, fully qualified PIDL on the calling shell STA.
unsafe fn property_data_object(pidl: *const ITEMIDLIST) -> Option<IDataObject> {
    if pidl.is_null() {
        return None;
    }
    let mut child = null_mut();
    // SAFETY: The caller guarantees COM initialization and a live absolute PIDL.
    let parent = unsafe { SHBindToParent::<IShellFolder>(pidl, Some(&mut child)) }.ok()?;
    if child.is_null() {
        return None;
    }
    let owner = windows::Win32::Foundation::HWND::default();
    // SAFETY: The final item is relative to this parent and borrows the live PIDL.
    unsafe { parent.GetUIObjectOf(owner, &[child.cast_const()], None) }.ok()
}

/// Windows' sheet for the items in `data`. Shell32 is asked for the function by name, for
/// installations without it.
///
/// # Safety
/// `h_shell32` is null or a handle that stays loaded for the call.
unsafe fn multi_file_properties(h_shell32: *mut c_void, data: &IDataObject) -> SheetDispatch {
    type ShMultiFilePropertiesFn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
    if h_shell32.is_null() {
        return SheetDispatch::Compatibility;
    }
    // SAFETY: the caller's handle and a name that ends with a NUL.
    let export = unsafe { GetProcAddress(h_shell32, c"SHMultiFileProperties".as_ptr()) };
    if export.is_null() {
        return SheetDispatch::Compatibility;
    }
    // SAFETY: The export has the documented (IDataObject*, DWORD) ABI.
    let show: ShMultiFilePropertiesFn = unsafe { std::mem::transmute(export) };
    // SAFETY: the data object stays alive for the call.
    SheetDispatch::from_multi_result(unsafe { show(data.as_raw(), 0) })
}

/// One sheet for all of `paths`, which may be in different folders.
fn sheet_for_several(h_shell32: *mut c_void, paths: &[PathBuf]) -> Result<SheetDispatch, String> {
    let data = crate::platform::windows::fileops::items_data(paths).map_err(|e| e.to_string())?;
    // SAFETY: the handle comes from the host, which keeps it loaded.
    match unsafe { multi_file_properties(h_shell32, &data) } {
        SheetDispatch::Compatibility => {
            Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL).message())
        }
        native @ SheetDispatch::Native(_) => Ok(native),
    }
}

fn try_launch_shell_native_props(
    h_shell32: *mut c_void,
    raw_target: &str,
    opt_page: Option<&str>,
) -> SheetDispatch {
    let stripped = ntfs_acl::strip_verbatim_prefix(raw_target);
    // Legacy Shell32 PIDL APIs require < MAX_PATH; > 248 chars routes cleanly to our PropertySheetW + aclui host!
    if stripped.encode_utf16().count() >= 248 {
        return SheetDispatch::Compatibility;
    }

    let parse_str = if stripped.starts_with("::{") {
        format!("shell:{stripped}")
    } else {
        stripped.clone()
    };

    type ShParseDisplayNameFn =
        unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void, u32, *mut u32) -> i32;

    let mut pidl: *mut c_void = null_mut();
    if !h_shell32.is_null() {
        let p_parse = unsafe { GetProcAddress(h_shell32, c"SHParseDisplayName".as_ptr()) };
        if !p_parse.is_null() {
            let sh_parse: ShParseDisplayNameFn = unsafe { std::mem::transmute(p_parse) };
            let wp = wide(&parse_str);
            let mut sfgao = 0u32;
            let _ = unsafe { sh_parse(wp.as_ptr(), null_mut(), &mut pidl, 0, &mut sfgao) };
        }
    }
    if pidl.is_null() && stripped.contains("645FF040-5081-101B-9F08-00AA002F954E") {
        unsafe {
            let _ = SHGetSpecialFolderLocation(null_mut(), CSIDL_BITBUCKET, &mut pidl);
        }
    }

    let mut dispatch = SheetDispatch::Compatibility;

    // The typed COM pointer releases the data object before the PIDL is freed.
    if !pidl.is_null()
        // SAFETY: This STA owns the parsed absolute PIDL until CoTaskMemFree below.
        && let Some(data) = unsafe { property_data_object(pidl.cast()) }
    {
        // SAFETY: The caller retains this Shell32 handle throughout the call.
        dispatch = unsafe { multi_file_properties(h_shell32, &data) };
    }

    // Allow a provider that only implements its properties verb to handle the item.
    if dispatch == SheetDispatch::Compatibility && !pidl.is_null() {
        let verb = wide("properties");
        let loc_page = opt_page.map(|p| {
            if security_locale::security_tab(p) {
                wide(security_text(l10n::current_lang(), "Security"))
            } else {
                wide(p)
            }
        });
        let mut sei = SHELLEXECUTEINFOW {
            cb_size: size_of::<SHELLEXECUTEINFOW>() as u32,
            f_mask: SEE_MASK_INVOKEIDLIST | SEE_MASK_FLAG_NO_UI,
            hwnd: null_mut(),
            lp_verb: verb.as_ptr(),
            lp_file: null(),
            lp_parameters: loc_page.as_ref().map_or(null(), |v| v.as_ptr()),
            lp_directory: null(),
            n_show: SW_SHOW,
            h_inst_app: null_mut(),
            lp_id_list: pidl,
            lp_class: null(),
            hkey_class: null_mut(),
            dw_hot_key: 0,
            h_icon_or_monitor: null_mut(),
            h_process: null_mut(),
        };
        // SAFETY: the PIDL, verb and optional page remain alive during dispatch.
        if unsafe { ShellExecuteExW(&mut sei) } != 0 {
            dispatch = SheetDispatch::Native(NativeSheet::default());
        }
    }

    if !pidl.is_null() {
        unsafe {
            CoTaskMemFree(pidl);
        }
    }
    dispatch
}

fn pump_pending_sta_messages() {
    const PM_REMOVE: u32 = 0x0001;
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        if msg.message == super::ffi::WM_QUIT {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
}

/// Only a rejected dispatch can start the compatibility sheet. The inbox
/// provider may publish its UI on another thread well after returning S_OK.
#[derive(Debug, PartialEq, Eq)]
enum SheetDispatch {
    Compatibility,
    Native(NativeSheet),
}

#[derive(Debug, Default, PartialEq, Eq)]
struct NativeSheet {
    opened: Option<Duration>,
    quiet: Option<Duration>,
}

#[derive(Debug, PartialEq, Eq)]
enum SheetState {
    Waiting,
    FirstWindow,
    Visible,
    Closed,
    AcceptedWithoutLocalWindow,
}

impl SheetDispatch {
    fn from_multi_result(hr: i32) -> Self {
        if hr == S_OK {
            Self::Native(NativeSheet::default())
        } else {
            Self::Compatibility
        }
    }
}

impl NativeSheet {
    fn observe(&mut self, elapsed: Duration, dialogs: usize, external_refs: u32) -> SheetState {
        if dialogs != 0 {
            self.quiet = None;
            if self.opened.is_none() {
                self.opened = Some(elapsed);
                return SheetState::FirstWindow;
            }
            return SheetState::Visible;
        }
        if external_refs != 0 {
            self.quiet = None;
            return SheetState::Waiting;
        }
        let quiet = *self.quiet.get_or_insert(elapsed);
        if elapsed.saturating_sub(quiet) < Duration::from_millis(250) {
            return SheetState::Waiting;
        }
        if self.opened.is_some() {
            SheetState::Closed
        } else if elapsed >= Duration::from_secs(15) {
            // A provider may own its UI in another process or return after a
            // modal sheet has already closed. Never open a second sheet here.
            SheetState::AcceptedWithoutLocalWindow
        } else {
            SheetState::Waiting
        }
    }

    fn pump(&mut self, refs: &AtomicU32, baseline: u32, pid: u32, page: Option<&str>) {
        let start = Instant::now();
        let mut tab_selected = false;
        let mut delayed = false;
        loop {
            pump_pending_sta_messages();
            let dialogs = find_own_visible_32770_dialogs(pid);
            let extra_refs = refs.load(Ordering::Acquire).saturating_sub(baseline);
            let elapsed = start.elapsed();
            match self.observe(elapsed, dialogs.len(), extra_refs) {
                SheetState::FirstWindow => {
                    log::info!(
                        "s2c-props: native pid={pid} first_ms={} refs={extra_refs}",
                        elapsed.as_millis()
                    );
                    // SAFETY: EnumWindows supplied this visible dialog from our process.
                    unsafe {
                        let _ = SetForegroundWindow(dialogs[0]);
                    }
                }
                SheetState::Visible => {}
                SheetState::Closed => break,
                SheetState::AcceptedWithoutLocalWindow => {
                    log::info!(
                        "s2c-props: accepted without local UI pid={pid} elapsed_ms={}",
                        elapsed.as_millis()
                    );
                    break;
                }
                SheetState::Waiting => {
                    if !delayed && elapsed >= Duration::from_millis(800) && self.opened.is_none() {
                        delayed = true;
                        log::info!(
                            "s2c-props: waiting pid={pid} refs={extra_refs} elapsed_ms={}",
                            elapsed.as_millis()
                        );
                    }
                }
            }
            if let (Some(page), Some(&dialog), Some(opened)) = (page, dialogs.first(), self.opened)
                && !tab_selected
                && elapsed.saturating_sub(opened) < Duration::from_secs(2)
            {
                tab_selected = select_matching_propsheet_tab(dialog, page);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// Runs the dedicated clean (`g_esServerMode == 0`) STA Native Properties host (`--s2c-native-props`).
pub fn run_native_props_host(targets: &[PathBuf], opt_page: Option<&str>) -> i32 {
    let Some(first) = targets.first() else {
        return 1;
    };
    let raw_target = &*first.to_string_lossy();
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
    }
    let com_hr =
        unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED_RAW | COINIT_DISABLE_OLE1DDE_RAW) };
    init_common_controls();

    let s32_w = wide("shell32.dll");
    let h_shell32 =
        unsafe { LoadLibraryExW(s32_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let (inst_obj, baseline_refs) = register_sh_instance_explorer(h_shell32);
    let my_pid = unsafe { GetCurrentProcessId() };

    let safe_mode = super::is_safe_mode();
    let dispatch = if targets.len() > 1 {
        // Only Windows has a sheet for several, in safe mode too.
        sheet_for_several(h_shell32, targets)
    } else if safe_mode || com_hr < 0 {
        Ok(SheetDispatch::Compatibility)
    } else {
        Ok(try_launch_shell_native_props(
            h_shell32, raw_target, opt_page,
        ))
    };

    let exit_code = match dispatch {
        Err(why) => {
            super::super::launch::tell(first, &why);
            1
        }
        Ok(SheetDispatch::Compatibility) => {
            log::info!(
                "s2c-props: compatibility pid={my_pid} safe_mode={safe_mode} com={com_hr:#x}"
            );
            run_comctl_fallback_property_sheet(raw_target, opt_page)
        }
        Ok(SheetDispatch::Native(mut watch)) => {
            // SAFETY: the STA owns the original reference until after unregistering.
            let refs = unsafe { &(*inst_obj).refs };
            watch.pump(refs, baseline_refs, my_pid, opt_page);
            0
        }
    };

    if !h_shell32.is_null() {
        let proc = unsafe { GetProcAddress(h_shell32, c"SHSetInstanceExplorer".as_ptr()) };
        if !proc.is_null() {
            type ShSetInstFn = unsafe extern "system" fn(*mut c_void);
            let f: ShSetInstFn = unsafe { std::mem::transmute(proc) };
            unsafe {
                f(null_mut());
            }
        }
    }

    // A shell provider can take a final reference between the last sample
    // and unregister. Keep the STA alive until this host is the sole owner.
    // SAFETY: we still own the original reference from registration.
    while unsafe { (*inst_obj).refs.load(Ordering::Acquire) } > 1 {
        pump_pending_sta_messages();
        std::thread::sleep(Duration::from_millis(25));
    }
    // SAFETY: no new process references may be acquired after unregister.
    unsafe { inst_exp_release(inst_obj.cast()) };
    if !h_shell32.is_null() {
        // SAFETY: we own exactly one successful LoadLibraryExW reference.
        unsafe {
            let _ = FreeLibrary(h_shell32);
        }
    }
    if com_hr == 0 || com_hr == 1 {
        unsafe {
            CoUninitialize();
        }
    }
    exit_code
}


#[cfg(test)]
mod properties_binding {
    use super::*;
    use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
    use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP, SHParseDisplayName};
    use windows::core::PCWSTR;

    #[test]
    fn accepted_request_never_falls_back_while_native_page_starts() {
        let SheetDispatch::Native(mut watch) = SheetDispatch::from_multi_result(S_OK) else {
            panic!("accepted request started an additional sheet");
        };
        for ms in [0, 250, 800, 1055, 2217] {
            assert_eq!(
                watch.observe(Duration::from_millis(ms), 0, 0),
                SheetState::Waiting
            );
        }
        assert_eq!(
            watch.observe(Duration::from_millis(2230), 1, 1),
            SheetState::FirstWindow
        );
        assert_eq!(
            watch.observe(Duration::from_secs(3), 1, 1),
            SheetState::Visible
        );
        assert_eq!(
            watch.observe(Duration::from_secs(4), 0, 0),
            SheetState::Waiting
        );
        assert_eq!(
            watch.observe(Duration::from_millis(4260), 0, 0),
            SheetState::Closed
        );
    }

    #[test]
    fn outstanding_provider_reference_keeps_a_cold_request_alive() {
        let mut watch = NativeSheet::default();
        assert_eq!(watch.observe(Duration::ZERO, 0, 0), SheetState::Waiting);
        assert_eq!(
            watch.observe(Duration::from_secs(24), 0, 1),
            SheetState::Waiting
        );
        assert_eq!(
            watch.observe(Duration::from_secs(25), 1, 1),
            SheetState::FirstWindow
        );
        assert_eq!(
            watch.observe(Duration::from_secs(30), 0, 2),
            SheetState::Waiting
        );
        assert_eq!(
            watch.observe(Duration::from_secs(31), 0, 0),
            SheetState::Waiting
        );
        assert_eq!(
            watch.observe(Duration::from_secs(32), 0, 0),
            SheetState::Closed
        );
    }

    #[test]
    fn accepted_without_a_dialog_is_distinct_from_an_api_failure() {
        assert_eq!(
            SheetDispatch::from_multi_result(E_NOINTERFACE),
            SheetDispatch::Compatibility
        );
        let mut watch = NativeSheet::default();
        assert_eq!(watch.observe(Duration::ZERO, 0, 0), SheetState::Waiting);
        assert_eq!(
            watch.observe(Duration::from_secs(15), 0, 0),
            SheetState::AcceptedWithoutLocalWindow
        );
    }

    #[test]
    fn instance_lifetime_follows_the_last_owner() {
        let (obj, refs) = register_sh_instance_explorer(null_mut());
        assert_eq!(refs, 1);
        // SAFETY: this isolated object has one local owner, one temporary
        // reference and no OS registration. The last release frees it.
        unsafe {
            assert_eq!(inst_exp_add_ref(obj.cast()), 2);
            assert_eq!(inst_exp_release(obj.cast()), 1);
            assert_eq!(inst_exp_release(obj.cast()), 0);
        }
    }

    struct Sta;
    impl Drop for Sta {
        fn drop(&mut self) {
            // SAFETY: This guard follows a successful CoInitializeEx on the same thread.
            unsafe { CoUninitialize() };
        }
    }

    /// The files a data object is about.
    fn files_of(object: &IDataObject) -> Vec<PathBuf> {
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
            ..Default::default()
        };
        // SAFETY: The request advertises only HGLOBAL storage.
        let mut medium = unsafe { object.GetData(&format) }.expect("filesystem data");
        assert_eq!(medium.tymed, TYMED_HGLOBAL.0 as u32);
        // SAFETY: The returned union type was checked above.
        let list = HDROP(unsafe { medium.u.hGlobal }.0);
        // SAFETY: The medium owns this CF_HDROP payload.
        let count = unsafe { DragQueryFileW(list, u32::MAX, None) };
        let files = (0..count)
            .map(|i| {
                let mut text = [0u16; 1024];
                // SAFETY: As above; the slice is writable.
                let len = unsafe { DragQueryFileW(list, i, Some(&mut text)) } as usize;
                assert!(len > 0 && len < text.len());
                PathBuf::from(String::from_utf16(&text[..len]).unwrap())
            })
            .collect();
        // SAFETY: Every successful GetData transfers one owned medium to release.
        unsafe { ReleaseStgMedium(&mut medium) };
        files
    }

    /// Read only the local data object. No clipboard writes, file launches, or UI.
    fn resolved_path(expected: &Path) -> PathBuf {
        let display = wide(&ntfs_acl::strip_verbatim_prefix(&expected.to_string_lossy()));
        let mut pidl = null_mut();
        // SAFETY: The display path has a terminating NUL and pidl is writable.
        unsafe { SHParseDisplayName(PCWSTR(display.as_ptr()), None, &mut pidl, 0, None) }
            .expect("parse test path");
        // SAFETY: The test runs in an STA and keeps the parsed PIDL alive.
        let object = unsafe { property_data_object(pidl) };
        // SAFETY: Shell32 allocated the PIDL and the borrowed child has expired.
        unsafe { CoTaskMemFree(pidl.cast()) };
        let mut files = files_of(&object.expect("property data"));
        assert_eq!(files.len(), 1);
        files.remove(0)
    }

    /// Two files of the user's desktop and the public one, as the desktop shows them side by side.
    fn two_folders() -> (tempfile::TempDir, [PathBuf; 2]) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let files = [("user", "a.txt", 700), ("public", "b.txt", 1300)].map(|(dir, name, size)| {
            let dir = tmp.path().join(dir);
            std::fs::create_dir(&dir).expect("mkdir");
            let file = dir.join(name);
            std::fs::write(&file, vec![b'x'; size]).expect("write");
            file
        });
        (tmp, files)
    }

    /// The sheet is about every item of the selection, whichever folder each is in.
    #[test]
    fn all_selected_items_go_into_one_data_object() {
        // SAFETY: The reserved pointer is null and the test owns this thread.
        let hr = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED_RAW) };
        assert!(hr >= 0);
        let _sta = Sta;
        let (_tmp, files) = two_folders();
        let items = crate::platform::windows::fileops::items_data(&files).expect("data");
        assert_eq!(files_of(&items), files);
    }

    /// Windows' own sheet, which adds the two files up. Opens a window: for a desktop of its own.
    #[test]
    #[ignore = "opens Windows' property sheet"]
    fn one_sheet_adds_the_items_up() {
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumChildWindows, GetWindowTextW, PostMessageW, WM_COMMAND,
        };
        use windows::core::BOOL;
        unsafe extern "system" fn read(
            window: windows::Win32::Foundation::HWND,
            all: windows::Win32::Foundation::LPARAM,
        ) -> BOOL {
            let mut text = [0u16; 512];
            // SAFETY: A live window of the sheet and a writable buffer.
            let len = unsafe { GetWindowTextW(window, &mut text) };
            // SAFETY: The caller passes its own list and waits for the call.
            let all = unsafe { &mut *(all.0 as *mut Vec<String>) };
            all.push(String::from_utf16_lossy(&text[..len as usize]));
            true.into()
        }
        let (_tmp, files) = two_folders();
        let seen = std::thread::spawn(move || {
            // SAFETY: A plain query.
            let pid = unsafe { GetCurrentProcessId() };
            let end = Instant::now() + Duration::from_secs(30);
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(300));
                let Some(&sheet) = find_own_visible_32770_dialogs(pid).first() else {
                    continue;
                };
                let mut texts: Vec<String> = Vec::new();
                let sheet = windows::Win32::Foundation::HWND(sheet.cast());
                // SAFETY: The callback gets a list that outlives the call.
                unsafe {
                    let list = windows::Win32::Foundation::LPARAM((&raw mut texts) as isize);
                    let _ = EnumChildWindows(Some(sheet), Some(read), list);
                }
                if texts
                    .iter()
                    .any(|text| text.contains("2,000") || text.contains("1.95"))
                {
                    let cancel = windows::Win32::Foundation::WPARAM(2);
                    let from_menu = windows::Win32::Foundation::LPARAM(0);
                    // SAFETY: Presses the sheet's Cancel.
                    unsafe { PostMessageW(Some(sheet), WM_COMMAND, cancel, from_menu) }
                        .expect("close");
                    return texts;
                }
            }
            Vec::new()
        });
        assert_eq!(run_native_props_host(&files, None), 0);
        let texts = seen.join().unwrap();
        println!("{texts:#?}");
        assert!(!texts.is_empty(), "no sheet with the size of both");
    }

    #[test]
    fn parent_supplies_the_selected_file_and_directory() {
        // SAFETY: The reserved pointer is null and the test owns this thread.
        let hr = unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED_RAW) };
        assert!(hr >= 0);
        let _sta = Sta;
        let path = std::env::current_exe().unwrap();
        for expected in [path.as_path(), path.parent().unwrap()] {
            assert_eq!(
                resolved_path(expected).canonicalize().unwrap(),
                expected.canonicalize().unwrap()
            );
        }
    }

    #[test]
    fn the_general_page_changes_only_the_two_attributes_it_shows() {
        const SYSTEM_AND_ARCHIVE: u32 = 0x24;
        let all = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN_BIT | SYSTEM_AND_ARCHIVE;
        // Nothing changed on the page: nothing is written.
        assert_eq!(attributes_after(all, true, true), None);
        assert_eq!(
            attributes_after(ntfs_acl::FILE_ATTRIBUTE_NORMAL, false, false),
            None
        );
        // The old code wrote max(value, 0x80), which took all of these away.
        assert_eq!(
            attributes_after(all, false, true),
            Some(FILE_ATTRIBUTE_HIDDEN_BIT | SYSTEM_AND_ARCHIVE)
        );
        assert_eq!(
            attributes_after(FILE_ATTRIBUTE_READONLY, false, false),
            Some(ntfs_acl::FILE_ATTRIBUTE_NORMAL)
        );
        assert_eq!(
            attributes_after(ntfs_acl::FILE_ATTRIBUTE_NORMAL, true, false),
            Some(FILE_ATTRIBUTE_READONLY)
        );
    }

    #[test]
    fn attributes_of_a_long_path_are_written_and_a_missing_file_is_reported() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut dir = tmp.path().to_path_buf();
        while dir.as_os_str().len() < 260 {
            dir.push("a folder with a long name of its own");
        }
        std::fs::create_dir_all(ntfs_acl::to_win32_long_path(&dir)).expect("mkdir");
        let file = dir.join("file.txt");
        std::fs::write(ntfs_acl::to_win32_long_path(&file), b"x").expect("write");

        apply_attributes(&file, true, true).expect("set");
        let both = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN_BIT;
        let now = ntfs_acl::query_raw_attributes(&file).expect("attributes");
        assert_eq!(now & both, both);
        apply_attributes(&file, false, true).expect("clear one");
        let now = ntfs_acl::query_raw_attributes(&file).expect("attributes");
        assert_eq!(now & both, FILE_ATTRIBUTE_HIDDEN_BIT);
        apply_attributes(&file, false, false).expect("clear");

        let missing = apply_attributes(&dir.join("none.txt"), true, false);
        assert_eq!(missing.map_err(|e| e.raw_os_error()), Err(Some(2)));
    }
}
