//! IMAGE_LOAD_CONFIG_DIRECTORY32 through CodeIntegrity (Windows SDK winnt.h).
//! An i386 build cannot use the shared PE32+ layout. This executable imports
//! system libraries only and has no delay-load thunks.

#[repr(C)]
struct ImageLoadConfigDirectory32 {
    size: u32,
    // TimeDateStamp through ProcessAffinityMask. No process-wide overrides.
    reserved: [u32; 12],
    csd_version: u16,
    dependent_load_flags: u16,
    // EditList through CodeIntegrity.
    tail: [u32; 14],
}

const _: () = {
    assert!(core::mem::size_of::<ImageLoadConfigDirectory32>() == 112);
    assert!(core::mem::offset_of!(ImageLoadConfigDirectory32, dependent_load_flags) == 54);
};

// SAFETY: A single linker-recognized data symbol in this i386 executable.
#[unsafe(no_mangle)]
#[used]
static _load_config_used: ImageLoadConfigDirectory32 = ImageLoadConfigDirectory32 {
    size: core::mem::size_of::<ImageLoadConfigDirectory32>() as u32,
    reserved: [0; 12],
    csd_version: 0,
    dependent_load_flags: 0x0800, // LOAD_LIBRARY_SEARCH_SYSTEM32
    tail: [0; 14],
};
