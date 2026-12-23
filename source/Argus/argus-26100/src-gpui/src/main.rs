#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[global_allocator]
static ALLOCATOR: argus_native::CountingAllocator = argus_native::CountingAllocator::new();

fn main() -> anyhow::Result<()> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    s2c_pe_runtime::anchor();
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetErrorMode(mode: u32) -> u32;
            fn SetThreadErrorMode(new_mode: u32, old_mode: *mut u32) -> i32;
        }
        // SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX = 0x8003
        unsafe {
            let _ = SetErrorMode(0x8003);
            let _ = SetThreadErrorMode(0x8003, std::ptr::null_mut());
        }
    }
    ALLOCATOR.register();
    argus_native::run()
}
