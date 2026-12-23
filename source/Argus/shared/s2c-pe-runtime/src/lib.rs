//! Pure-Rust PE64 Load Configuration (`_load_config_used`) and hardened `/DELAYLOAD` helper
//! (`__delayLoadHelper2`) for LLVM `rust-lld` on Windows.
//!
//! Guarantees loader-enforced security BEFORE `main()` runs:
//! - `DependentLoadFlags = 0x0800` (`LOAD_LIBRARY_SEARCH_SYSTEM32`): blocks CWD DLL planting
//!   even for static non-KnownDLL imports (`dwmapi.dll`, `pdh.dll`, `version.dll`, etc.).
//! - Hardened `__delayLoadHelper2` using `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)`
//!   so WinPE & Server Core binaries never fail at loader time on missing graphics DLLs.

#![cfg(all(windows, target_arch = "x86_64"))]
#![allow(
    non_snake_case,
    non_camel_case_types,
    reason = "PE64 Load Config and DelayImport descriptor field names match Windows SDK headers"
)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[repr(C)]
pub struct ImageLoadConfigDirectory64 {
    pub size: u32,
    pub time_date_stamp: u32,
    pub major_version: u16,
    pub minor_version: u16,
    pub global_flags_clear: u32,
    pub global_flags_set: u32,
    pub critical_section_default_timeout: u32,
    pub de_commit_free_block_threshold: u64,
    pub de_commit_total_free_threshold: u64,
    pub lock_prefix_table: u64,
    pub maximum_allocation_size: u64,
    pub virtual_memory_threshold: u64,
    pub process_affinity_mask: u64,
    pub process_heap_flags: u32,
    pub csd_version: u16,
    pub dependent_load_flags: u16,
    pub edit_list: u64,
    pub security_cookie: u64,
    pub se_handler_table: u64,
    pub se_handler_count: u64,
    pub guard_cf_check_function_pointer: u64,
    pub guard_cf_dispatch_function_pointer: u64,
    pub guard_cf_function_table: u64,
    pub guard_cf_function_count: u64,
    pub guard_flags: u32,
    pub code_integrity_flags: u16,
    pub code_integrity_catalog: u16,
    pub code_integrity_catalog_offset: u32,
    pub code_integrity_reserved: u32,
}

#[unsafe(no_mangle)]
#[used]
pub static _load_config_used: ImageLoadConfigDirectory64 = ImageLoadConfigDirectory64 {
    size: std::mem::size_of::<ImageLoadConfigDirectory64>() as u32,
    time_date_stamp: 0,
    major_version: 0,
    minor_version: 0,
    global_flags_clear: 0,
    global_flags_set: 0,
    critical_section_default_timeout: 0,
    de_commit_free_block_threshold: 0,
    de_commit_total_free_threshold: 0,
    lock_prefix_table: 0,
    maximum_allocation_size: 0,
    virtual_memory_threshold: 0,
    process_affinity_mask: 0,
    process_heap_flags: 0,
    csd_version: 0,
    dependent_load_flags: LOAD_LIBRARY_SEARCH_SYSTEM32 as u16,
    edit_list: 0,
    security_cookie: 0,
    se_handler_table: 0,
    se_handler_count: 0,
    guard_cf_check_function_pointer: 0,
    guard_cf_dispatch_function_pointer: 0,
    guard_cf_function_table: 0,
    guard_cf_function_count: 0,
    guard_flags: 0,
    code_integrity_flags: 0,
    code_integrity_catalog: 0,
    code_integrity_catalog_offset: 0,
    code_integrity_reserved: 0,
};

#[repr(C)]
pub struct ImgDelayDescr {
    pub grAttrs: u32,
    pub rvaDLLName: u32,
    pub rvaHmod: u32,
    pub rvaIAT: u32,
    pub rvaINT: u32,
    pub rvaBoundIAT: u32,
    pub rvaUnloadIAT: u32,
    pub dwTimeStamp: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, hfile: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(hmod: *mut c_void, name: *const i8) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn RaiseException(code: u32, flags: u32, n_args: u32, args: *const usize);
}

/// Hardened PE64 `/DELAYLOAD` thunk resolver.
/// Loads delay-loaded system DLLs strictly via `LOAD_LIBRARY_SEARCH_SYSTEM32` (zero CWD hijack).
///
/// # Safety
/// Must only be invoked by the PE delay-load thunk with a valid `ImgDelayDescr` pointer and
/// IAT entry pointer belonging to the current executable image.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn __delayLoadHelper2(
    pidd: *const ImgDelayDescr,
    ppfnIATEntry: *mut *mut c_void,
) -> *mut c_void {
    if pidd.is_null() || ppfnIATEntry.is_null() {
        // SAFETY: Raising structured delay-load exception and aborting on invalid thunk state.
        unsafe {
            RaiseException(0xC06D_007E, 0, 0, null());
        }
        std::process::abort();
    }
    // SAFETY: Caller (PE linker thunk) guarantees `pidd` and `ppfnIATEntry` reside within the
    // loaded image; bounds and alignment checks below defend against malformed descriptors.
    unsafe {
        let base = GetModuleHandleW(null()) as usize;
        if base == 0 {
            RaiseException(0xC06D_007E, 0, 0, null());
            std::process::abort();
        }
        let desc = &*pidd;
        let Some(dll_addr) = base.checked_add(desc.rvaDLLName as usize) else {
            std::process::abort();
        };
        let dll_cstr = dll_addr as *const u8;
        let mut len = 0usize;
        while *dll_cstr.add(len) != 0 && len < 256 {
            len += 1;
        }
        let mut dll_w = [0u16; 260];
        for (dst, i) in dll_w.iter_mut().zip(0..len) {
            *dst = u16::from(*dll_cstr.add(i));
        }
        dll_w[len] = 0;

        let Some(hmod_addr) = base.checked_add(desc.rvaHmod as usize) else {
            std::process::abort();
        };
        if !hmod_addr.is_multiple_of(std::mem::align_of::<AtomicPtr<c_void>>()) {
            std::process::abort();
        }
        let hmod_slot = &*(hmod_addr as *const AtomicPtr<c_void>);
        let mut hmod = hmod_slot.load(Ordering::Acquire);
        if hmod.is_null() {
            hmod = LoadLibraryExW(dll_w.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if hmod.is_null() {
                RaiseException(0xC06D_007E, 0, 0, null());
                std::process::abort();
            }
            hmod_slot.store(hmod, Ordering::Release);
        }

        let Some(iat_base) = base.checked_add(desc.rvaIAT as usize) else {
            std::process::abort();
        };
        let iat_entry_addr = ppfnIATEntry as usize;
        let ptr_size = std::mem::size_of::<usize>();
        if iat_entry_addr < iat_base
            || !(iat_entry_addr - iat_base).is_multiple_of(ptr_size)
            || !iat_entry_addr.is_multiple_of(std::mem::align_of::<AtomicPtr<c_void>>())
        {
            std::process::abort();
        }
        let idx = (iat_entry_addr - iat_base) / ptr_size;
        let Some(int_base) = base.checked_add(desc.rvaINT as usize) else {
            std::process::abort();
        };
        let int_entry = *((int_base as *const usize).add(idx));
        let proc = if (int_entry & (1usize << 63)) != 0 {
            GetProcAddress(hmod, (int_entry & 0xFFFF) as *const i8)
        } else {
            let Some(name_addr) = base.checked_add(int_entry).and_then(|a| a.checked_add(2)) else {
                std::process::abort();
            };
            GetProcAddress(hmod, name_addr as *const i8)
        };
        if proc.is_null() {
            RaiseException(0xC06D_007F, 0, 0, null());
            std::process::abort();
        }
        let iat_slot = &*(ppfnIATEntry as *const AtomicPtr<c_void>);
        iat_slot.store(proc, Ordering::Release);
        proc
    }
}

/// Dynamic `System32\combase.dll` resolver eliminating `api-ms-win-core-winrt-*.dll` static imports
/// so `arke.exe` and `argus.exe` carry zero AppX/WinRT API-Set static IAT entries and load cleanly on WinPE.
fn resolve_combase_export(slot: &AtomicPtr<c_void>, symbol: &'static std::ffi::CStr) -> *mut c_void {
    static COMBASE_MOD: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    const MISSING_SENTINEL: usize = 1;

    let cached = slot.load(Ordering::Acquire);
    if !cached.is_null() {
        return if cached as usize == MISSING_SENTINEL {
            null_mut()
        } else {
            cached
        };
    }
    let mut hmod = COMBASE_MOD.load(Ordering::Acquire);
    if hmod.is_null() {
        const COMBASE_W: [u16; 12] = [
            b'c' as u16, b'o' as u16, b'm' as u16, b'b' as u16, b'a' as u16, b's' as u16,
            b'e' as u16, b'.' as u16, b'd' as u16, b'l' as u16, b'l' as u16, 0,
        ];
        // SAFETY: Null-terminated `combase.dll` loaded strictly from System32 (`0x0800`).
        let loaded = unsafe { LoadLibraryExW(COMBASE_W.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        hmod = if loaded.is_null() {
            MISSING_SENTINEL as *mut c_void
        } else {
            loaded
        };
        COMBASE_MOD.store(hmod, Ordering::Release);
    }
    if hmod as usize == MISSING_SENTINEL {
        slot.store(MISSING_SENTINEL as *mut c_void, Ordering::Release);
        return null_mut();
    }
    // SAFETY: `hmod` is a valid module handle and `symbol` is a static NUL-terminated CStr.
    let proc = unsafe { GetProcAddress(hmod, symbol.as_ptr()) };
    if proc.is_null() {
        slot.store(MISSING_SENTINEL as *mut c_void, Ordering::Release);
        null_mut()
    } else {
        slot.store(proc, Ordering::Release);
        proc
    }
}

/// Dynamic `combase.dll!RoOriginateErrorW` shim replacing `api-ms-win-core-winrt-error-l1-1-0.dll`.
///
/// # Safety
/// Forwards verbatim ABI parameters to `combase.dll!RoOriginateErrorW` when present.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RoOriginateErrorW(error: i32, cchMax: u32, message: *const u16) -> i32 {
    static FN_PTR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    type FnTy = unsafe extern "system" fn(i32, u32, *const u16) -> i32;
    let p = resolve_combase_export(&FN_PTR, c"RoOriginateErrorW");
    if p.is_null() {
        0
    } else {
        // SAFETY: `p` is the resolved `combase.dll!RoOriginateErrorW` entry point.
        let f: FnTy = unsafe { std::mem::transmute(p) };
        // SAFETY: Caller upholds `RoOriginateErrorW` ABI contract.
        unsafe { f(error, cchMax, message) }
    }
}

/// Dynamic `combase.dll!RoGetActivationFactory` shim replacing `api-ms-win-core-winrt-l1-1-0.dll`.
///
/// # Safety
/// Forwards verbatim ABI parameters to `combase.dll!RoGetActivationFactory` when present.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RoGetActivationFactory(
    activatableClassId: *mut c_void,
    iid: *const c_void,
    factory: *mut *mut c_void,
) -> i32 {
    static FN_PTR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    type FnTy = unsafe extern "system" fn(*mut c_void, *const c_void, *mut *mut c_void) -> i32;
    let p = resolve_combase_export(&FN_PTR, c"RoGetActivationFactory");
    if p.is_null() {
        if !factory.is_null() {
            // SAFETY: Zeroing out-pointer on graceful fallback.
            unsafe {
                *factory = null_mut();
            }
        }
        0x8004_0154u32 as i32
    } else {
        // SAFETY: `p` is the resolved `combase.dll!RoGetActivationFactory` entry point.
        let f: FnTy = unsafe { std::mem::transmute(p) };
        // SAFETY: Caller upholds `RoGetActivationFactory` ABI contract.
        unsafe { f(activatableClassId, iid, factory) }
    }
}

/// Dynamic `combase.dll!RoActivateInstance` shim replacing `api-ms-win-core-winrt-l1-1-0.dll`.
///
/// # Safety
/// Forwards verbatim ABI parameters to `combase.dll!RoActivateInstance` when present.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RoActivateInstance(
    activatableClassId: *mut c_void,
    instance: *mut *mut c_void,
) -> i32 {
    static FN_PTR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    type FnTy = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let p = resolve_combase_export(&FN_PTR, c"RoActivateInstance");
    if p.is_null() {
        if !instance.is_null() {
            // SAFETY: Zeroing out-pointer on graceful fallback.
            unsafe {
                *instance = null_mut();
            }
        }
        0x8004_0154u32 as i32
    } else {
        // SAFETY: `p` is the resolved `combase.dll!RoActivateInstance` entry point.
        let f: FnTy = unsafe { std::mem::transmute(p) };
        // SAFETY: Caller upholds `RoActivateInstance` ABI contract.
        unsafe { f(activatableClassId, instance) }
    }
}

/// Dynamic `combase.dll!RoInitialize` shim replacing `api-ms-win-core-winrt-l1-1-0.dll`.
///
/// # Safety
/// Forwards verbatim ABI parameters to `combase.dll!RoInitialize` when present.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RoInitialize(initType: i32) -> i32 {
    static FN_PTR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    type FnTy = unsafe extern "system" fn(i32) -> i32;
    let p = resolve_combase_export(&FN_PTR, c"RoInitialize");
    if p.is_null() {
        0x8000_4001u32 as i32
    } else {
        // SAFETY: `p` is the resolved `combase.dll!RoInitialize` entry point.
        let f: FnTy = unsafe { std::mem::transmute(p) };
        // SAFETY: Caller upholds `RoInitialize` ABI contract.
        unsafe { f(initType) }
    }
}

/// Dynamic `combase.dll!RoUninitialize` shim replacing `api-ms-win-core-winrt-l1-1-0.dll`.
///
/// # Safety
/// Forwards to `combase.dll!RoUninitialize` when present.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn RoUninitialize() {
    static FN_PTR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    type FnTy = unsafe extern "system" fn();
    let p = resolve_combase_export(&FN_PTR, c"RoUninitialize");
    if !p.is_null() {
        // SAFETY: `p` is the resolved `combase.dll!RoUninitialize` entry point.
        let f: FnTy = unsafe { std::mem::transmute(p) };
        // SAFETY: Caller upholds `RoUninitialize` ABI contract.
        unsafe { f() };
    }
}

#[unsafe(no_mangle)]
#[used]
pub static __imp_RoOriginateErrorW: unsafe extern "system" fn(i32, u32, *const u16) -> i32 =
    RoOriginateErrorW;

#[unsafe(no_mangle)]
#[used]
pub static __imp_RoGetActivationFactory: unsafe extern "system" fn(
    *mut c_void,
    *const c_void,
    *mut *mut c_void,
) -> i32 = RoGetActivationFactory;

#[unsafe(no_mangle)]
#[used]
pub static __imp_RoActivateInstance: unsafe extern "system" fn(
    *mut c_void,
    *mut *mut c_void,
) -> i32 = RoActivateInstance;

#[unsafe(no_mangle)]
#[used]
pub static __imp_RoInitialize: unsafe extern "system" fn(i32) -> i32 = RoInitialize;

#[unsafe(no_mangle)]
#[used]
pub static __imp_RoUninitialize: unsafe extern "system" fn() = RoUninitialize;

/// Ensures `_load_config_used` and `combase.dll` `__imp_Ro*` shims are retained in the linking unit.
#[inline(never)]
pub fn anchor() {
    std::hint::black_box(&raw const _load_config_used);
    std::hint::black_box(&raw const __imp_RoOriginateErrorW);
    std::hint::black_box(&raw const __imp_RoGetActivationFactory);
    std::hint::black_box(&raw const __imp_RoActivateInstance);
    std::hint::black_box(&raw const __imp_RoInitialize);
    std::hint::black_box(&raw const __imp_RoUninitialize);
}
