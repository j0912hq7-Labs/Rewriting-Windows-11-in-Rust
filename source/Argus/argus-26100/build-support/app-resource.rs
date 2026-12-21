use std::{env, fs, path::PathBuf};

pub struct Program<'a> {
    pub bin: &'a str,
    pub description: Option<&'a str>,
    pub icon: bool,
    pub version: &'a str,
    pub build: u16,
}

pub fn configure(program: &Program) {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let package = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let root = package
        .ancestors()
        .find(|dir| dir.join("resources/app.json").is_file())
        .expect("resources/app.json above the package");
    let manifest_json = root.join("resources/app.json");
    let metadata: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_json).unwrap()).unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let _pkg_ver = (program.version, program.build);
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    let target = env::var("S2C_WINDOWS_BUILD").unwrap_or_else(|_| "26100".to_owned());
    let (file_ver, pe_version_str) = match target.as_str() {
        "26100" => ([10u16, 0, 26100, 1], "10.0.26100.1"),
        "29716" => ([10u16, 0, 29716, 1001], "10.0.29716.1001"),
        _ => panic!("Unsupported S2C_WINDOWS_BUILD {target}"),
    };
    let ico_path = program.icon.then(|| root.join("resources/icons/icon.ico"));
    if let Some(ref p) = ico_path {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    println!("cargo:rerun-if-changed={}", manifest_json.display());

    let product = metadata["productName"].as_str().unwrap_or("Argus");
    let desc = program.description.unwrap_or("Task Manager (Argus)");
    let company = metadata["publisher"].as_str().unwrap_or("S2C");
    // The Cargo target remains "argus". Only the 29716 in-place GUI has
    // Taskmgr.exe as its installed name. Keep the publisher and product intact.
    let orig_name = if target == "29716" && program.bin == "argus" {
        "Taskmgr.exe".to_owned()
    } else {
        format!("{}.exe", program.bin)
    };

    let manifest_xml =
        s2c_win_hardening::build_standard_manifest(&format!("S2C.{}", program.bin), desc);
    let meta = s2c_win_hardening::VersionMeta {
        file_version: file_ver,
        product_name: product,
        file_description: desc,
        original_filename: &orig_name,
        company_name: company,
        version_str: pe_version_str,
    };
    // For `src-gpui` (`program.bin == "argus"`, single-bin package), link `.rsrc` into all
    // linked targets so `--lib` unit tests also carry `<supportedOS>` for Win8+ layered child
    // taskbar windows; multi-bin packages (`argus-service`) scope `.rsrc` per binary.
    let rsrc_target = (program.bin != "argus").then_some(program.bin);
    s2c_win_hardening::emit_and_link_rsrc(
        rsrc_target,
        &out,
        &format!("{}_rsrc.o", program.bin),
        Some(manifest_xml.as_bytes()),
        ico_path.as_deref(),
        Some(&meta),
    );
    // Strict zero DelayImportRVA (DelayImportRVA == 0, DependentLoadFlags == 0x0800).
    s2c_win_hardening::emit_linker_hardening(Some(program.bin), true);
}
