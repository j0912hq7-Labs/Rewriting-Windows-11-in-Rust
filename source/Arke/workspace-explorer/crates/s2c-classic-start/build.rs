use std::path::PathBuf;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let manifest = s2c_win_hardening::build_standard_manifest(
        "S2C.ClassicStart",
        "S2C Classic Dual-Column Start Menu (Arke/Argus 1:1)",
    );
    let meta = s2c_win_hardening::VersionMeta {
        file_version: [1, 0, 0, 29716],
        product_name: "S2C Classic Shell",
        file_description: "S2C Classic Dual-Column Start Menu",
        original_filename: "s2c-classic-start.exe",
        company_name: "S2C",
        version_str: "1.0.0.29716",
    };
    s2c_win_hardening::emit_and_link_rsrc(
        Some("s2c-classic-start"),
        &out,
        "s2c_classic_start_rsrc.o",
        Some(manifest.as_bytes()),
        None,
        Some(&meta),
    );
    s2c_win_hardening::emit_linker_hardening(Some("s2c-classic-start"), true);
    s2c_win_hardening::emit_delayloads(Some("s2c-classic-start"), &["dwmapi.dll"]);
}
