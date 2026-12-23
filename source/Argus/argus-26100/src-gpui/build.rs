#[path = "../build-support/app-resource.rs"]
mod app_resource;
#[path = "../build-support/build-version.rs"]
mod build_version;
#[path = "../build-support/windows-runtime.rs"]
mod windows_runtime;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(s2c_managed)");
    println!("cargo:rerun-if-env-changed=S2C_WINDOWS_BUILD");
    if std::env::var("S2C_WINDOWS_BUILD").as_deref() == Ok("29716") {
        println!("cargo:rustc-cfg=s2c_managed");
    }
    windows_runtime::configure();
    let version = build_version::detect();
    println!("cargo:rustc-env=ARGUS_VERSION={}", version.full);
    println!("cargo:rustc-env=ARGUS_BUILD_NUMBER={}", version.build);
    app_resource::configure(&app_resource::Program {
        bin: "argus",
        description: Some("任务管理器 (Argus)"),
        icon: true,
        version: &version.full,
        build: version.build,
    });
    // Upstream embeds the helpers of the Task Manager replacement here
    // (argus-taskmgr-launcher and -recover). This program is Taskmgr.exe
    // itself, so it carries none.
}
