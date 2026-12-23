//! S2C patch: compiles the shaders in process with the `d3dcompiler_47.dll`
//! that every supported Windows has in System32, instead of running `fxc.exe`.
//! The build then needs no Windows SDK, which the windows-gnu toolchain of the
//! S2C image does not have. The compiler and the options are the ones `fxc.exe`
//! uses: that program is a front end of the same library.

use std::{
    ffi::{CString, c_char, c_void},
    os::windows::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    ptr,
};

/// `/Zi`, `/Od` and `/O3` of `fxc.exe`.
const D3DCOMPILE_DEBUG: u32 = 1 << 0;
const D3DCOMPILE_SKIP_OPTIMIZATION: u32 = 1 << 2;
const D3DCOMPILE_OPTIMIZATION_LEVEL3: u32 = 1 << 15;
/// `D3D_COMPILE_STANDARD_FILE_INCLUDE`: `#include` resolves next to the source.
const STANDARD_FILE_INCLUDE: *const c_void = ptr::without_provenance(1);
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0800;

#[repr(C)]
struct BlobTable {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    buffer_pointer: unsafe extern "system" fn(*mut Blob) -> *const u8,
    buffer_size: unsafe extern "system" fn(*mut Blob) -> usize,
}

/// `ID3DBlob`.
#[repr(C)]
struct Blob {
    table: *const BlobTable,
}

type CompileFromFile = unsafe extern "system" fn(
    file_name: *const u16,
    defines: *const c_void,
    include: *const c_void,
    entry_point: *const c_char,
    target: *const c_char,
    flags1: u32,
    flags2: u32,
    code: *mut *mut Blob,
    errors: *mut *mut Blob,
) -> i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
}

/// Copies a blob out and releases it; nothing when the compiler returned none.
fn take(blob: *mut Blob) -> Option<Vec<u8>> {
    if blob.is_null() {
        return None;
    }
    // SAFETY: the compiler returned a live `ID3DBlob`, and this is its only
    // reference. The buffer belongs to the blob and is copied before release.
    unsafe {
        let table = &*(*blob).table;
        let bytes =
            std::slice::from_raw_parts((table.buffer_pointer)(blob), (table.buffer_size)(blob))
                .to_vec();
        (table.release)(blob);
        Some(bytes)
    }
}

fn load_compiler() -> CompileFromFile {
    let name: Vec<u16> = "d3dcompiler_47.dll\0".encode_utf16().collect();
    // SAFETY: the name is null-terminated, and the module stays loaded for the
    // life of the build script, so the function pointer stays valid.
    unsafe {
        let module = LoadLibraryExW(name.as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        assert!(!module.is_null(), "System32\\d3dcompiler_47.dll not found");
        let function = GetProcAddress(module, c"D3DCompileFromFile".as_ptr());
        assert!(
            !function.is_null(),
            "d3dcompiler_47.dll has no D3DCompileFromFile"
        );
        std::mem::transmute::<*const c_void, CompileFromFile>(function)
    }
}

pub fn compile_shaders(out_dir: &Path, debug_assertions: bool) {
    let shader_path =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/shaders.hlsl");
    let file_name: Vec<u16> = shader_path.as_os_str().encode_wide().chain([0]).collect();
    let compile = load_compiler();
    let flags = if debug_assertions {
        D3DCOMPILE_DEBUG | D3DCOMPILE_SKIP_OPTIMIZATION
    } else {
        D3DCOMPILE_OPTIMIZATION_LEVEL3
    };

    for module in super::SHADER_MODULES {
        for (entry_point_suffix, file_suffix) in super::SHADER_STAGES {
            let entry_point = format!("{module}_{entry_point_suffix}");
            let profile = CString::new(format!("{file_suffix}_4_1")).unwrap();
            let entry = CString::new(entry_point.as_str()).unwrap();
            let (mut code, mut errors) = (ptr::null_mut(), ptr::null_mut());
            // SAFETY: every string is null-terminated and outlives the call,
            // and both results are written to live locals.
            let result = unsafe {
                compile(
                    file_name.as_ptr(),
                    ptr::null(),
                    STANDARD_FILE_INCLUDE,
                    entry.as_ptr(),
                    profile.as_ptr(),
                    flags,
                    0,
                    &mut code,
                    &mut errors,
                )
            };
            let errors = take(errors).unwrap_or_default();
            match take(code) {
                Some(code) if result >= 0 => {
                    let output_path = out_dir.join(super::shader_object_name(module, file_suffix));
                    std::fs::write(&output_path, code).unwrap_or_else(|e| {
                        panic!("Failed to write {}: {e}", output_path.display())
                    });
                }
                _ => panic!(
                    "Shader compilation failed for {entry_point}: 0x{result:08X}\n{}",
                    String::from_utf8_lossy(&errors)
                ),
            }
        }
    }
}
