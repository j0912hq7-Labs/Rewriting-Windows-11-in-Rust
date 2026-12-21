//! `arke.exe`. Everything is in the library (`arke_app`, `lib.rs`); this only starts it, so
//! tests and benchmarks can use the same code.

// No console window in release builds; debug builds keep one for the log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    #[cfg(all(windows, target_arch = "x86_64"))]
    s2c_pe_runtime::anchor();
    arke_app::run()
}
