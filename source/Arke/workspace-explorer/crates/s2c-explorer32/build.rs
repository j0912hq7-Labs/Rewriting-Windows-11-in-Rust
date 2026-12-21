mod x86_rsrc;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=x86_rsrc.rs");
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let (file_version, version_str) = match std::env::var("S2C_WINDOWS_BUILD").as_deref() {
        Ok("29716") => ([10, 0, 29716, 1001], "10.0.29716.1001"),
        Ok("26100") => ([10, 0, 26100, 1], "10.0.26100.1"),
        _ => {
            println!("cargo::error=Set S2C_WINDOWS_BUILD to a supported image version");
            return;
        }
    };
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        println!("cargo::error=OUT_DIR is missing");
        return;
    };
    let manifest = s2c_win_hardening::build_standard_manifest(
        "S2C.Explorer32",
        "Windows Explorer SysWOW64 Forwarder",
    );
    let meta = s2c_win_hardening::VersionMeta {
        file_version,
        product_name: "S2C Rust Explorer (Arke)",
        file_description: "Windows 资源管理器转发器",
        original_filename: "explorer.exe",
        company_name: "S2C",
        version_str,
    };
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86") {
        let manifest = manifest.replace(
            "processorArchitecture=\"amd64\"",
            "processorArchitecture=\"x86\"",
        );
        let object =
            s2c_win_hardening::build_rsrc_coff(Some(manifest.as_bytes()), None, Some(&meta));
        let bytes = match x86_rsrc::i386_rsrc(object) {
            Ok(bytes) => bytes,
            Err(error) => {
                println!("cargo::error=x86 resource validation failed: {error}");
                return;
            }
        };
        let path = out.join("explorer32.res.obj");
        if let Err(error) = std::fs::write(&path, bytes) {
            println!("cargo::error=cannot write i386 resources: {error}");
            return;
        }
        println!("cargo:rustc-link-arg-bin=explorer32={}", path.display());
        for arg in [
            "/entry:mainCRTStartup",
            "/nodefaultlib",
            "/dependentloadflag:0x800",
            "/nxcompat",
            "/dynamicbase",
            "/Brepro",
        ] {
            println!("cargo:rustc-link-arg-bin=explorer32={arg}");
        }
        return;
    }
    s2c_win_hardening::emit_and_link_rsrc(
        Some("explorer32"),
        &out,
        "explorer32_rsrc.o",
        Some(manifest.as_bytes()),
        None,
        Some(&meta),
    );
    s2c_win_hardening::emit_linker_hardening(Some("explorer32"), true);
}
