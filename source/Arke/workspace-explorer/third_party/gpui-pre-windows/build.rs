#![allow(clippy::disallowed_methods, reason = "build scripts are exempt")]

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(all(target_os = "windows", not(debug_assertions)))]
    compile_shaders();
}

#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn compile_shaders() {
    use std::ffi::{CString, c_void};
    use std::fmt::Write as _;
    use std::path::PathBuf;

    #[repr(C)]
    struct ID3DBlobVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_buffer_pointer: unsafe extern "system" fn(*mut c_void) -> *const c_void,
        get_buffer_size: unsafe extern "system" fn(*mut c_void) -> usize,
    }
    #[repr(C)]
    struct ID3DBlob {
        vtbl: *const ID3DBlobVtbl,
    }
    type D3DCompileFromFileFn = unsafe extern "system" fn(
        *const u16,
        *const c_void,
        *const c_void,
        *const i8,
        *const i8,
        u32,
        u32,
        *mut *mut ID3DBlob,
        *mut *mut ID3DBlob,
    ) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, hfile: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(hmod: *mut c_void, name: *const i8) -> *const c_void;
    }

    let shader_path =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/shaders.hlsl");
    let alpha_shader_path =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("src/alpha_correction.hlsl");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    println!("cargo:rerun-if-changed={}", shader_path.display());
    println!("cargo:rerun-if-changed={}", alpha_shader_path.display());

    let dll: Vec<u16> = "d3dcompiler_47.dll\0".encode_utf16().collect();
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), 0x0800) };
    assert!(!hmod.is_null(), "System32\\d3dcompiler_47.dll not found");
    let proc = unsafe { GetProcAddress(hmod, c"D3DCompileFromFile".as_ptr()) };
    assert!(!proc.is_null(), "D3DCompileFromFile missing");
    let compile_fn: D3DCompileFromFileFn = unsafe { std::mem::transmute(proc) };

    let wide_path: Vec<u16> = shader_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let modules = [
        "quad",
        "opaque_quad",
        "shadow",
        "path_tile",
        "underline",
        "monochrome_sprite",
        "subpixel_sprite",
        "polychrome_sprite",
    ];

    let mut out = String::new();
    let mut one = |entry: &str, target: &str, name: &str| {
        let ce = CString::new(entry).unwrap();
        let ct = CString::new(target).unwrap();
        let mut code: *mut ID3DBlob = std::ptr::null_mut();
        let mut errs: *mut ID3DBlob = std::ptr::null_mut();
        let hr = unsafe {
            compile_fn(
                wide_path.as_ptr(),
                std::ptr::null(),
                1usize as *const c_void,
                ce.as_ptr(),
                ct.as_ptr(),
                1 << 15,
                0,
                &mut code,
                &mut errs,
            )
        };
        if hr < 0 || code.is_null() {
            panic!("d3dcompiler_47 failed for {entry} ({target}): 0x{:08X}", hr as u32);
        }
        let bytes = unsafe {
            let ptr = ((*(*code).vtbl).get_buffer_pointer)(code.cast()) as *const u8;
            let len = ((*(*code).vtbl).get_buffer_size)(code.cast());
            let v = std::slice::from_raw_parts(ptr, len).to_vec();
            ((*(*code).vtbl).release)(code.cast());
            if !errs.is_null() {
                ((*(*errs).vtbl).release)(errs.cast());
            }
            v
        };
        let _ = write!(out, "const {name}: &[u8] = &[");
        for (i, b) in bytes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{b}");
        }
        out.push_str("];\n");
    };

    for m in modules {
        let up = m.to_uppercase();
        one(&format!("{m}_vertex"), "vs_4_1", &format!("{up}_VERTEX_BYTES"));
        one(&format!("{m}_fragment"), "ps_4_1", &format!("{up}_FRAGMENT_BYTES"));
    }
    std::fs::write(format!("{out_dir}/shaders_bytes.rs"), out).unwrap();
}
