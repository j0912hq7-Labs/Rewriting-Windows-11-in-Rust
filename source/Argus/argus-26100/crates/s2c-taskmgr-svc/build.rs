use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let manifest =
        s2c_win_hardening::build_standard_manifest("S2C.TaskmgrSvc", "S2C Task Manager Service");
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    let (file_version, version_str) = match std::env::var("S2C_WINDOWS_BUILD").as_deref() {
        Ok("29716") => ([10, 0, 29716, 1001], "10.0.29716.1001"),
        Ok("26100") | Err(_) => ([10, 0, 26100, 1], "10.0.26100.1"),
        Ok(other) => panic!("Unsupported S2C_WINDOWS_BUILD {other}"),
    };
    let meta = s2c_win_hardening::VersionMeta {
        file_version,
        product_name: "S2C TaskmgrSvc",
        file_description: "Windows 任务管理器特权辅助服务",
        original_filename: "TaskmgrSvc.exe",
        company_name: "S2C",
        version_str,
    };
    s2c_win_hardening::emit_and_link_rsrc(
        Some("TaskmgrSvc"),
        &out,
        "taskmgrsvc_rsrc.o",
        Some(manifest.as_bytes()),
        None,
        Some(&meta),
    );
    // Strict zero DelayImportRVA (wtsapi32.dll & userenv.dll are dynamically loaded via
    // LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32) instead of /DELAYLOAD).
    s2c_win_hardening::emit_linker_hardening(Some("TaskmgrSvc"), true);
}
