mod x86_rsrc;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=x86_rsrc.rs");
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR missing")?);
    let x86 = env::var("CARGO_CFG_TARGET_ARCH")? == "x86";
    let (file_version, version_str) = match env::var("S2C_WINDOWS_BUILD").as_deref() {
        Ok("29716") => ([10, 0, 29716, 1001], "10.0.29716.1001"),
        Ok("26100") | Err(_) if !x86 => ([10, 0, 26100, 1], "10.0.26100.1"),
        _ => return Err("Unsupported S2C_WINDOWS_BUILD or relay architecture".into()),
    };
    let manifest = s2c_win_hardening::build_standard_manifest(
        "S2C.Taskmgr32",
        "Task Manager SysWOW64 Forwarder",
    );
    let meta = s2c_win_hardening::VersionMeta {
        file_version,
        product_name: if x86 { "Argus" } else { "Task Manager" },
        file_description: "Task Manager Forwarder",
        original_filename: "Taskmgr.exe",
        company_name: "S2C",
        version_str,
    };
    if x86 {
        if env::var("TARGET")? != "i686-pc-windows-msvc" {
            return Err("The x86 relay requires the i686-pc-windows-msvc target".into());
        }
        let manifest = manifest.replace(
            "processorArchitecture=\"amd64\"",
            "processorArchitecture=\"x86\"",
        );
        let icon = PathBuf::from("../../resources/icons/icon.ico");
        println!("cargo:rerun-if-changed={}", icon.display());
        let icon = fs::read(icon)?;
        let object = x86_rsrc::i386_rsrc(s2c_win_hardening::build_rsrc_coff(
            Some(manifest.as_bytes()),
            Some(&icon),
            Some(&meta),
        ))?;
        let path = out.join("taskmgr32_rsrc.obj");
        fs::write(&path, object)?;
        println!("cargo:rustc-link-arg-bin=Taskmgr32={}", path.display());
        for arg in [
            "/entry:mainCRTStartup",
            "/nodefaultlib",
            "/dependentloadflag:0x800",
            "/nxcompat",
            "/dynamicbase",
            "/Brepro",
        ] {
            println!("cargo:rustc-link-arg-bin=Taskmgr32={arg}");
        }
        return Ok(());
    }
    s2c_win_hardening::emit_and_link_rsrc(
        Some("Taskmgr32"),
        &out,
        "taskmgr32_rsrc.o",
        Some(manifest.as_bytes()),
        None,
        Some(&meta),
    );
    s2c_win_hardening::emit_linker_hardening(Some("Taskmgr32"), true);
    Ok(())
}
