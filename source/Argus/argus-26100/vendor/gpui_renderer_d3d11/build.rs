#![allow(clippy::disallowed_methods, reason = "build scripts are exempt")]

use std::{
    env, fs,
    path::{Path, PathBuf},
};

const SHADER_MODULES: [&str; 11] = [
    "quad",
    "opaque_quad",
    "shadow",
    "path_tile",
    "underline",
    "monochrome_sprite",
    "subpixel_sprite",
    "polychrome_sprite",
    // Argus patch: see argus_sprites.hlsl and argus_subpixel_backdrop.hlsl.
    "chart_filter",
    "chart_backdrop",
    "subpixel_backdrop",
];

/// Pairs of (entry point suffix, compiled file suffix).
const SHADER_STAGES: [(&str, &str); 2] = [("vertex", "vs"), ("fragment", "ps")];

fn shader_object_name(module: &str, file_suffix: &str) -> String {
    format!("{module}_{file_suffix}.cso")
}

/// Builds that target Windows embed precompiled HLSL shaders.
///
/// On Windows they are compiled in process by the `d3dcompiler_47.dll` that
/// ships in System32 (S2C patch: see s2c_shader_compiler.rs). Other hosts have
/// no such compiler, so set `GPUI_SHADERS_DIR` to a directory containing the
/// `.cso` files from gpui_renderer_d3d11's `OUT_DIR` in a Windows build with the
/// same HLSL sources.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/shaders.hlsl");
    println!("cargo:rerun-if-changed=src/argus_sprites.hlsl");
    println!("cargo:rerun-if-changed=src/argus_subpixel_backdrop.hlsl");
    println!("cargo:rerun-if-changed=s2c_shader_compiler.rs");
    println!("cargo:rerun-if-env-changed=GPUI_SHADERS_DIR");

    let targets_windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if !targets_windows {
        return;
    }
    let debug_assertions = env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    if let Some(shaders_dir) = env::var_os("GPUI_SHADERS_DIR") {
        copy_precompiled_shaders(Path::new(&shaders_dir), &out_dir);
    } else {
        #[cfg(windows)]
        shader_compilation::compile_shaders(&out_dir, debug_assertions);

        #[cfg(not(windows))]
        if debug_assertions {
            write_placeholder_shaders(&out_dir);
        } else {
            panic!(
                "Release builds for Windows compile shaders with d3dcompiler_47.dll, which only runs on Windows. \
                 Set GPUI_SHADERS_DIR to a directory containing the .cso files from gpui_renderer_d3d11's \
                 OUT_DIR in a Windows build."
            );
        }
    }
}

fn copy_precompiled_shaders(shaders_dir: &Path, out_dir: &Path) {
    println!("cargo:rerun-if-changed={}", shaders_dir.display());
    for module in SHADER_MODULES {
        for (_, file_suffix) in SHADER_STAGES {
            let name = shader_object_name(module, file_suffix);
            let source = shaders_dir.join(&name);
            fs::copy(&source, out_dir.join(&name)).unwrap_or_else(|e| {
                panic!(
                    "Failed to copy {} from GPUI_SHADERS_DIR: {e}",
                    source.display()
                )
            });
        }
    }
}

/// Lets debug builds for Windows (e.g. `cargo check`) succeed on hosts without `d3dcompiler_47.dll`.
/// The resulting binary cannot create a D3D11 renderer.
#[cfg(not(windows))]
fn write_placeholder_shaders(out_dir: &Path) {
    for module in SHADER_MODULES {
        for (_, file_suffix) in SHADER_STAGES {
            let path = out_dir.join(shader_object_name(module, file_suffix));
            fs::write(&path, [])
                .unwrap_or_else(|e| panic!("Failed to write {}: {e}", path.display()));
        }
    }
}

// S2C patch: no Windows SDK (`fxc.exe`) is needed to build.
#[cfg(windows)]
#[path = "s2c_shader_compiler.rs"]
mod shader_compilation;
