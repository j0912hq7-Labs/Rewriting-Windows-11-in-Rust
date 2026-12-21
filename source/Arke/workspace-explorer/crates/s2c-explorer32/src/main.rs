//! SysWOW64\explorer.exe forwards only to the shared system explorer.exe.
#![cfg(windows)]
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(all(target_arch = "x86", not(test)), no_std, no_main)]

#[cfg(any(target_arch = "x86", test))]
mod forwarder;
#[cfg(all(target_arch = "x86", not(test)))]
mod x86_load_config;

// A host-native development build can also route the same shell verb. The
// 29716 shipping gate independently requires the i386 PE and its resources.
#[cfg(all(target_arch = "x86_64", not(test)))]
fn main() -> std::io::Result<()> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::process::Command;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemWindowsDirectoryW(buffer: *mut u16, len: u32) -> u32;
    }
    s2c_pe_runtime::anchor();
    let mut buffer = [0u16; 32768];
    // SAFETY: the output buffer is correctly sized and writable.
    let n =
        unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if n == 0 || n >= buffer.len() {
        return Err(std::io::Error::last_os_error());
    }
    let target = PathBuf::from(OsString::from_wide(&buffer[..n])).join("explorer.exe");
    if std::env::current_exe()?
        .as_os_str()
        .eq_ignore_ascii_case(target.as_os_str())
    {
        return Err(std::io::Error::from_raw_os_error(193));
    }
    let mut args = std::env::args_os().skip(1).peekable();
    let wait = args.peek().is_some_and(|arg| {
        let prefix = arg.to_string_lossy().to_ascii_lowercase();
        prefix.starts_with("--s2c-") || prefix.starts_with("/factory,") || prefix == "/factory"
    });
    let mut child = Command::new(target).args(args).spawn()?;
    if wait {
        std::process::exit(child.wait()?.code().unwrap_or(1));
    }
    Ok(())
}
