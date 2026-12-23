//! Pure-Rust Windows PE resource (.rsrc COFF) emitter, d3dcompiler_47 HLSL compiler,
//! and linker hardening flags for S2C Scheme B binaries (zero windres/rc/fxc dependencies).

use std::ffi::{CString, c_void};
use std::fs;
use std::path::Path;

pub struct VersionMeta<'a> {
    pub file_version: [u16; 4],
    pub product_name: &'a str,
    pub file_description: &'a str,
    pub original_filename: &'a str,
    pub company_name: &'a str,
    pub version_str: &'a str,
}

/// Standard Windows 11 SegmentHeap + PerMonitorV2 + ComCtl32 v6 + longPathAware + asInvoker manifest.
pub fn build_standard_manifest(assembly_name: &str, description: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="{assembly_name}" type="win32"/>
  <description>{description}</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="amd64" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
      <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
</assembly>
"#
    )
}

fn push_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn push_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn align4(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(4) {
        v.push(0);
    }
}

fn encode_utf16_nul(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((s.len() + 1) * 2);
    for u in s.encode_utf16().chain(std::iter::once(0)) {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn ver_node(key: &str, val_type: u16, val_len: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    push_u16(&mut body, 0); // wLength placeholder
    push_u16(&mut body, val_len);
    push_u16(&mut body, val_type);
    body.extend_from_slice(&encode_utf16_nul(key));
    align4(&mut body);
    body.extend_from_slice(value);
    align4(&mut body);
    for ch in children {
        body.extend_from_slice(ch);
        align4(&mut body);
    }
    let len = body.len() as u16;
    body[0..2].copy_from_slice(&len.to_le_bytes());
    body
}

fn build_version_info_blob(meta: &VersionMeta<'_>) -> Vec<u8> {
    // VS_FIXEDFILEINFO (52 bytes)
    let mut fixed = Vec::with_capacity(52);
    push_u32(&mut fixed, 0xFEEF_04BD); // dwSignature
    push_u32(&mut fixed, 0x0001_0000); // dwStrucVersion
    let ms = ((meta.file_version[0] as u32) << 16) | (meta.file_version[1] as u32);
    let ls = ((meta.file_version[2] as u32) << 16) | (meta.file_version[3] as u32);
    push_u32(&mut fixed, ms); // dwFileVersionMS
    push_u32(&mut fixed, ls); // dwFileVersionLS
    push_u32(&mut fixed, ms); // dwProductVersionMS
    push_u32(&mut fixed, ls); // dwProductVersionLS
    push_u32(&mut fixed, 0x3F); // dwFileFlagsMask
    push_u32(&mut fixed, 0); // dwFileFlags
    push_u32(&mut fixed, 0x0004_0004); // VOS_NT_WINDOWS32
    push_u32(&mut fixed, 1); // VFT_APP
    push_u32(&mut fixed, 0); // dwFileSubtype
    push_u32(&mut fixed, 0); // dwFileDateMS
    push_u32(&mut fixed, 0); // dwFileDateLS

    let kv = |k: &str, v: &str| {
        let bytes = encode_utf16_nul(v);
        ver_node(k, 1, (bytes.len() / 2) as u16, &bytes, &[])
    };
    let strings = vec![
        kv("CompanyName", meta.company_name),
        kv("FileDescription", meta.file_description),
        kv("FileVersion", meta.version_str),
        kv("InternalName", meta.original_filename),
        kv("OriginalFilename", meta.original_filename),
        kv("ProductName", meta.product_name),
        kv("ProductVersion", meta.version_str),
    ];
    let string_table = ver_node("040904B0", 1, 0, &[], &strings);
    let sfi = ver_node("StringFileInfo", 1, 0, &[], &[string_table]);
    let trans = [0x09u8, 0x04, 0xB0, 0x04]; // 0x0409, 1200
    let var_trans = ver_node("Translation", 0, 4, &trans, &[]);
    let vfi = ver_node("VarFileInfo", 1, 0, &[], &[var_trans]);
    ver_node("VS_VERSION_INFO", 0, fixed.len() as u16, &fixed, &[sfi, vfi])
}

type ParsedIco = (Vec<u8>, Vec<(u32, Vec<u8>)>);
type ResourceEntry = (u32, u32, u32, Vec<u8>);

/// Parses an `.ico` file into `(RT_GROUP_ICON payload, Vec<(icon_id, RT_ICON payload)>)`.
fn parse_ico(ico: &[u8]) -> Option<ParsedIco> {
    if ico.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 || ico.len() < 6 + count * 16 {
        return None;
    }
    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&ico[0..6]);
    let mut icons = Vec::with_capacity(count);
    for i in 0..count {
        let off = 6 + i * 16;
        let bytes_in_res = u32::from_le_bytes([ico[off + 8], ico[off + 9], ico[off + 10], ico[off + 11]]) as usize;
        let img_offset = u32::from_le_bytes([ico[off + 12], ico[off + 13], ico[off + 14], ico[off + 15]]) as usize;
        if img_offset + bytes_in_res > ico.len() {
            return None;
        }
        let icon_id = (i + 1) as u16;
        // GRPICONDIRENTRY (14 bytes): first 12 bytes of ICONDIRENTRY + u16 nID
        group.extend_from_slice(&ico[off..off + 12]);
        group.extend_from_slice(&icon_id.to_le_bytes());
        icons.push((icon_id as u32, ico[img_offset..img_offset + bytes_in_res].to_vec()));
    }
    Some((group, icons))
}

/// Builds a valid x86_64 COFF `.o` containing `.rsrc` with optional icons, version info, and manifest.
/// All resource types are sorted in ascending numeric ID order as required by Windows PE loader.
pub fn build_rsrc_coff(
    manifest_xml: Option<&[u8]>,
    ico_bytes: Option<&[u8]>,
    version_meta: Option<&VersionMeta<'_>>,
) -> Vec<u8> {
    // Map: TypeId -> Vec<(ResId, LangId, CodePage, Vec<u8>)>
    let mut types: std::collections::BTreeMap<u32, Vec<ResourceEntry>> =
        std::collections::BTreeMap::new();

    if let Some(ico) = ico_bytes
        && let Some((group, icons)) = parse_ico(ico)
    {
        let rt_icon = types.entry(3).or_default();
        for (id, data) in icons {
            rt_icon.push((id, 0x0409, 0, data));
        }
        types.entry(14).or_default().push((1, 0x0409, 0, group));
    }
    if let Some(meta) = version_meta {
        types
            .entry(16)
            .or_default()
            .push((1, 0x0409, 1200, build_version_info_blob(meta)));
    }
    if let Some(manifest) = manifest_xml {
        types
            .entry(24)
            .or_default()
            .push((1, 0x0409, 65001, manifest.to_vec()));
    }
    for items in types.values_mut() {
        items.sort_by_key(|x| x.0);
    }

    // Two-pass layout of `.rsrc` section:
    // 1. Root dir (16 + 8*T)
    // 2. For each Type: ID dir (16 + 8*N_i)
    // 3. For each (Type, ID): Lang dir (16 + 8*1 = 24)
    // 4. For each entry: IMAGE_RESOURCE_DATA_ENTRY (16) -> records relocation offset
    // 5. All payload blobs aligned to 4 bytes
    let num_types = types.len();
    let total_entries: usize = types.values().map(Vec::len).sum();

    let root_size = 16 + 8 * num_types;
    let mut type_dir_offsets = Vec::with_capacity(num_types);
    let mut cur = root_size;
    for items in types.values() {
        type_dir_offsets.push(cur);
        cur += 16 + 8 * items.len();
    }
    let lang_dir_base = cur;
    cur += total_entries * 24;
    let data_entry_base = cur;
    cur += total_entries * 16;
    let payload_base = cur;

    // Precompute payload offsets
    let mut payload_offsets = Vec::with_capacity(total_entries);
    let mut pcur = payload_base;
    for items in types.values() {
        for (_, _, _, data) in items {
            payload_offsets.push(pcur as u32);
            pcur += (data.len() + 3) & !3;
        }
    }

    let mut rsrc = Vec::with_capacity(pcur);
    let mut reloc_offsets: Vec<u32> = Vec::with_capacity(total_entries);

    // 1. Root directory
    push_u32(&mut rsrc, 0);
    push_u32(&mut rsrc, 0);
    push_u16(&mut rsrc, 0);
    push_u16(&mut rsrc, 0);
    push_u16(&mut rsrc, 0);
    push_u16(&mut rsrc, num_types as u16);
    for ((&type_id, _), &dir_off) in types.iter().zip(&type_dir_offsets) {
        push_u32(&mut rsrc, type_id);
        push_u32(&mut rsrc, 0x8000_0000 | (dir_off as u32));
    }

    // 2. Type (ID) directories
    let mut entry_idx = 0usize;
    for items in types.values() {
        push_u32(&mut rsrc, 0);
        push_u32(&mut rsrc, 0);
        push_u16(&mut rsrc, 0);
        push_u16(&mut rsrc, 0);
        push_u16(&mut rsrc, 0);
        push_u16(&mut rsrc, items.len() as u16);
        for (res_id, _, _, _) in items {
            let lang_off = (lang_dir_base + entry_idx * 24) as u32;
            push_u32(&mut rsrc, *res_id);
            push_u32(&mut rsrc, 0x8000_0000 | lang_off);
            entry_idx += 1;
        }
    }

    // 3. Language directories
    entry_idx = 0;
    for items in types.values() {
        for (_, lang_id, _, _) in items {
            let de_off = (data_entry_base + entry_idx * 16) as u32;
            push_u32(&mut rsrc, 0);
            push_u32(&mut rsrc, 0);
            push_u16(&mut rsrc, 0);
            push_u16(&mut rsrc, 0);
            push_u16(&mut rsrc, 0);
            push_u16(&mut rsrc, 1);
            push_u32(&mut rsrc, *lang_id);
            push_u32(&mut rsrc, de_off);
            entry_idx += 1;
        }
    }

    // 4. IMAGE_RESOURCE_DATA_ENTRY entries
    entry_idx = 0;
    for items in types.values() {
        for (_, _, codepage, data) in items {
            reloc_offsets.push(rsrc.len() as u32);
            push_u32(&mut rsrc, payload_offsets[entry_idx]); // OffsetToData (relocated via ADDR32NB)
            push_u32(&mut rsrc, data.len() as u32);
            push_u32(&mut rsrc, *codepage);
            push_u32(&mut rsrc, 0);
            entry_idx += 1;
        }
    }

    // 5. Payloads
    for items in types.values() {
        for (_, _, _, data) in items {
            rsrc.extend_from_slice(data);
            align4(&mut rsrc);
        }
    }

    // Wrap in x86_64 COFF object file
    let raw_data_ptr: u32 = 60;
    let reloc_ptr: u32 = raw_data_ptr + rsrc.len() as u32;
    let symtab_ptr: u32 = reloc_ptr + (reloc_offsets.len() as u32) * 10;

    let mut obj = Vec::with_capacity(symtab_ptr as usize + 18 + 4);
    // IMAGE_FILE_HEADER
    push_u16(&mut obj, 0x8664); // IMAGE_FILE_MACHINE_AMD64
    push_u16(&mut obj, 1); // NumberOfSections
    push_u32(&mut obj, 0); // TimeDateStamp
    push_u32(&mut obj, symtab_ptr); // PointerToSymbolTable
    push_u32(&mut obj, 1); // NumberOfSymbols
    push_u16(&mut obj, 0); // SizeOfOptionalHeader
    push_u16(&mut obj, 0); // Characteristics

    // IMAGE_SECTION_HEADER (.rsrc)
    obj.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut obj, 0);
    push_u32(&mut obj, 0);
    push_u32(&mut obj, rsrc.len() as u32);
    push_u32(&mut obj, raw_data_ptr);
    push_u32(&mut obj, reloc_ptr);
    push_u32(&mut obj, 0);
    push_u16(&mut obj, reloc_offsets.len() as u16);
    push_u16(&mut obj, 0);
    push_u32(&mut obj, 0x4000_0040); // CNT_INITIALIZED_DATA | MEM_READ

    obj.extend_from_slice(&rsrc);

    for off in &reloc_offsets {
        push_u32(&mut obj, *off);
        push_u32(&mut obj, 0); // symbol 0 (.rsrc)
        push_u16(&mut obj, 3); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol 0: .rsrc
    obj.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut obj, 0);
    push_u16(&mut obj, 1);
    push_u16(&mut obj, 0);
    obj.push(3); // IMAGE_SYM_CLASS_STATIC
    obj.push(0);

    // String table size
    push_u32(&mut obj, 4);
    obj
}

pub fn emit_and_link_rsrc(
    bin_name: Option<&str>,
    out_dir: &Path,
    obj_name: &str,
    manifest_xml: Option<&[u8]>,
    ico_path: Option<&Path>,
    version_meta: Option<&VersionMeta<'_>>,
) {
    let ico_bytes = ico_path.and_then(|p| fs::read(p).ok());
    let coff = build_rsrc_coff(manifest_xml, ico_bytes.as_deref(), version_meta);
    let obj_path = out_dir.join(obj_name);
    fs::write(&obj_path, coff).expect("write COFF .rsrc object");
    match bin_name {
        Some(bin) => println!("cargo:rustc-link-arg-bin={bin}={}", obj_path.display()),
        None => println!("cargo:rustc-link-arg={}", obj_path.display()),
    }
}

/// Emits standard Windows security hardening flags for MSVC or GNU (`rust-lld`) linkers:
/// - `/DEPENDENTLOADFLAG:0x800` (`LOAD_LIBRARY_SEARCH_SYSTEM32` enforced by PE loader)
/// - `/GUARD:CF` (Control Flow Guard)
/// - `/NXCOMPAT` + `/DYNAMICBASE` + `/HIGHENTROPYVA` (or disabled for `rex-ext-host`)
pub fn emit_linker_hardening(bin_name: Option<&str>, allow_high_entropy_va: bool) {
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let emit = |arg: &str| match bin_name {
        Some(bin) => println!("cargo:rustc-link-arg-bin={bin}={arg}"),
        None => println!("cargo:rustc-link-arg={arg}"),
    };
    if env == "msvc" {
        emit("/DEPENDENTLOADFLAG:0x800");
        emit("/GUARD:CF");
        emit("/NXCOMPAT");
        emit("/DYNAMICBASE");
        if allow_high_entropy_va {
            emit("/HIGHENTROPYVA");
        } else {
            emit("/HIGHENTROPYVA:NO");
        }
    } else if env == "gnu" {
        // Direct flags for LLVM `rust-lld -flavor gnu -m i386pep` (`-C linker-flavor=ld.lld`).
        // Note: --guard-cf is omitted on x86_64-pc-windows-gnu because precompiled libstd/crt2.o
        // lacks .gfids tables (enabling kernel CFG without CFG-built std faults with 0xC0000409).
        emit("--dependent-load-flag=0x800");
        emit("--nxcompat");
        emit("--dynamicbase");
        if allow_high_entropy_va {
            emit("--high-entropy-va");
        } else {
            emit("--disable-high-entropy-va");
        }
    }
}

/// Emits PE `/DELAYLOAD` linker directives for optional graphics/shell DLLs so binaries
/// load cleanly on WinPE and Server Core and reach their adaptive UI fallback gate.
pub fn emit_delayloads(bin_name: Option<&str>, dlls: &[&str]) {
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let emit = |arg: &str| match bin_name {
        Some(bin) => println!("cargo:rustc-link-arg-bin={bin}={arg}"),
        None => println!("cargo:rustc-link-arg={arg}"),
    };
    for dll in dlls {
        if env == "msvc" {
            emit(&format!("/DELAYLOAD:{dll}"));
        } else if env == "gnu" {
            emit(&format!("--delayload={dll}"));
        }
    }
}

/// Standard optional graphics/shell/WinRT DLLs to delay-load for `Taskmgr.exe` (WinPE & Server Core safe).
pub const TASKMGR_DELAYLOAD_DLLS: &[&str] = &[
    "d3d11.dll",
    "d3d12.dll",
    "dcomp.dll",
    "dwrite.dll",
    "dwmapi.dll",
    "dxgi.dll",
    "uiautomationcore.dll",
    "pdh.dll",
    "wtsapi32.dll",
    "ktmw32.dll",
    "rstrtmgr.dll",
    "wintrust.dll",
    "imm32.dll",
    "winmm.dll",
    "setupapi.dll",
    "cfgmgr32.dll",
    "crypt32.dll",
    "secur32.dll",
    "iphlpapi.dll",
    "ws2_32.dll",
    "oleaut32.dll",
    "version.dll",
    "api-ms-win-shcore-scaling-l1-1-1.dll",
    "api-ms-win-core-winrt-l1-1-0.dll",
    "api-ms-win-core-winrt-error-l1-1-0.dll",
];

/// Standard optional graphics/shell/WinRT DLLs to delay-load for `explorer.exe` (`Arke`).
pub const EXPLORER_DELAYLOAD_DLLS: &[&str] = &[
    "d3d11.dll",
    "dcomp.dll",
    "dwrite.dll",
    "dwmapi.dll",
    "dxgi.dll",
    "mfplat.dll",
    "cldapi.dll",
    "winhttp.dll",
    "uiautomationcore.dll",
    "rstrtmgr.dll",
    "wtsapi32.dll",
    "mpr.dll",
    "netapi32.dll",
    "setupapi.dll",
    "cfgmgr32.dll",
    "imm32.dll",
    "winmm.dll",
    "propsys.dll",
    "ws2_32.dll",
    "oleaut32.dll",
    "version.dll",
    "api-ms-win-shcore-scaling-l1-1-1.dll",
    "api-ms-win-core-winrt-l1-1-0.dll",
    "api-ms-win-core-winrt-error-l1-1-0.dll",
];

/// Compiles HLSL modules into `OUT_DIR/shaders_bytes.rs` directly via Windows `d3dcompiler_47.dll`
/// (`D3DCompileFromFile`) without requiring Windows SDK `fxc.exe`.
#[cfg(windows)]
pub fn compile_hlsl_with_d3dcompiler47(
    shader_path: &Path,
    modules: &[&str],
    out_rust_binding: &Path,
) {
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
        p_file_name: *const u16,
        p_defines: *const c_void,
        p_include: *const c_void,
        p_entrypoint: *const i8,
        p_target: *const i8,
        flags1: u32,
        flags2: u32,
        pp_code: *mut *mut ID3DBlob,
        pp_error_msgs: *mut *mut ID3DBlob,
    ) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, hfile: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(hmod: *mut c_void, name: *const i8) -> *const c_void;
    }

    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    const D3D_COMPILE_STANDARD_FILE_INCLUDE: *const c_void = std::ptr::dangling::<c_void>();
    const D3DCOMPILE_OPTIMIZATION_LEVEL3: u32 = 1 << 15;

    let dll_name: Vec<u16> = "d3dcompiler_47.dll\0".encode_utf16().collect();
    let hmod = unsafe {
        LoadLibraryExW(
            dll_name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    assert!(
        !hmod.is_null(),
        "Failed to load System32\\d3dcompiler_47.dll"
    );
    let proc = unsafe { GetProcAddress(hmod, c"D3DCompileFromFile".as_ptr()) };
    assert!(!proc.is_null(), "D3DCompileFromFile missing in d3dcompiler_47.dll");
    let compile_fn: D3DCompileFromFileFn = unsafe { std::mem::transmute(proc) };

    let wide_path: Vec<u16> = shader_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut out = String::new();
    let mut compile_one = |entry: &str, target: &str, const_name: &str| {
        let c_entry = CString::new(entry).unwrap();
        let c_target = CString::new(target).unwrap();
        let mut code: *mut ID3DBlob = std::ptr::null_mut();
        let mut errs: *mut ID3DBlob = std::ptr::null_mut();
        let hr = unsafe {
            compile_fn(
                wide_path.as_ptr(),
                std::ptr::null(),
                D3D_COMPILE_STANDARD_FILE_INCLUDE,
                c_entry.as_ptr(),
                c_target.as_ptr(),
                D3DCOMPILE_OPTIMIZATION_LEVEL3,
                0,
                &mut code,
                &mut errs,
            )
        };
        if hr < 0 || code.is_null() {
            let msg = if !errs.is_null() {
                unsafe {
                    let ptr = ((*(*errs).vtbl).get_buffer_pointer)(errs.cast()) as *const u8;
                    let len = ((*(*errs).vtbl).get_buffer_size)(errs.cast());
                    let s = String::from_utf8_lossy(std::slice::from_raw_parts(ptr, len)).into_owned();
                    ((*(*errs).vtbl).release)(errs.cast());
                    s
                }
            } else {
                format!("HRESULT=0x{:08X}", hr as u32)
            };
            panic!("HLSL compile failed for {entry} ({target}): {msg}");
        }
        let bytes = unsafe {
            let ptr = ((*(*code).vtbl).get_buffer_pointer)(code.cast()) as *const u8;
            let len = ((*(*code).vtbl).get_buffer_size)(code.cast());
            let slice = std::slice::from_raw_parts(ptr, len).to_vec();
            ((*(*code).vtbl).release)(code.cast());
            if !errs.is_null() {
                ((*(*errs).vtbl).release)(errs.cast());
            }
            slice
        };
        use std::fmt::Write as _;
        let _ = write!(out, "const {const_name}: &[u8] = &[");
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
        compile_one(&format!("{m}_vertex"), "vs_4_1", &format!("{up}_VERTEX_BYTES"));
        compile_one(&format!("{m}_fragment"), "ps_4_1", &format!("{up}_FRAGMENT_BYTES"));
    }
    fs::write(out_rust_binding, out).expect("write shaders_bytes.rs");
}
