#![cfg(windows)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(all(target_arch = "x86", not(test)), no_std, no_main)]

#[cfg(any(test, target_arch = "x86"))]
mod forwarder;
#[cfg(all(target_arch = "x86", not(test)))]
mod x86_load_config;

// Preserve the historical AMD64 target for the original workspace. The
// 29716 build and packing gates require an i386 image at the WOW64 path.
#[cfg(target_arch = "x86_64")]
mod amd64;
#[cfg(target_arch = "x86_64")]
fn main() {
    amd64::main();
}
