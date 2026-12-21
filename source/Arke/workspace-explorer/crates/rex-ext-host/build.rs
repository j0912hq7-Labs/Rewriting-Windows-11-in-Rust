use std::path::PathBuf;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let manifest = s2c_win_hardening::build_standard_manifest(
        "S2C.RexExtHost",
        "S2C Out-of-Process Shell Extension Sandbox",
    );
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    let (file_version, version_str) = match std::env::var("S2C_WINDOWS_BUILD").as_deref() {
        Ok("29716") => ([10, 0, 29716, 1001], "10.0.29716.1001"),
        Ok("26100") | Err(std::env::VarError::NotPresent) => ([10, 0, 26100, 1], "10.0.26100.1"),
        _ => {
            println!("cargo::error=Unsupported S2C_WINDOWS_BUILD");
            return;
        }
    };
    let meta = s2c_win_hardening::VersionMeta {
        file_version,
        product_name: "S2C Rust Explorer Sandbox",
        file_description: "Out-of-Process Shell Extension Host",
        original_filename: "rex-ext-host.exe",
        company_name: "S2C",
        version_str,
    };
    s2c_win_hardening::emit_and_link_rsrc(
        Some("rex-ext-host"),
        &out,
        "rex_ext_host_rsrc.o",
        Some(manifest.as_bytes()),
        None,
        Some(&meta),
    );
    // CRITICAL: HIGH_ENTROPY_VA = NO (`allow_high_entropy_va = false`) so legacy 32-bit-truncating
    // third-party Shell Extension DLLs loaded inside this isolated worker never fault above 4 GiB.
    s2c_win_hardening::emit_linker_hardening(Some("rex-ext-host"), false);
}
