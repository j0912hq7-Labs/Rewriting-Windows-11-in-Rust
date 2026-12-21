//! The WOW64 relay has one destination. Keep the original UTF-16 argument tail,
//! including empty arguments, embedded quotes and unpaired surrogates.

const APPLICATION: &[u8] = br"\explorer.exe";
const CHILD_NAME: &[u8] = APPLICATION;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

fn command_tail(input: &[u16]) -> &[u16] {
    let mut quoted = false;
    for (index, &unit) in input.iter().enumerate() {
        match unit {
            34 => quoted = !quoted,
            9 | 32 if !quoted => return &input[index..],
            _ => {}
        }
    }
    &[]
}

fn wait_requested(tail: &[u16]) -> bool {
    let Some(first) = tail
        .split(|unit| matches!(unit, 9 | 32 | 34))
        .find(|word| !word.is_empty())
    else {
        return false;
    };
    let starts = |prefix: &[u8]| {
        first.len() >= prefix.len()
            && first
                .iter()
                .zip(prefix)
                .all(|(&unit, byte)| unit <= 127 && (unit as u8).eq_ignore_ascii_case(byte))
    };
    starts(b"--s2c-") || starts(b"/factory,") || (first.len() == 8 && starts(b"/factory"))
}

fn prepare(app: &mut [u16], windows_len: usize, line: &mut [u16], tail: &[u16]) -> Result<(), u32> {
    let suffix = windows_len + 1;
    let tail_at = suffix + CHILD_NAME.len() + 1;
    if windows_len == 0
        || windows_len + APPLICATION.len() >= app.len()
        || tail_at + tail.len() >= line.len()
    {
        return Err(ERROR_INSUFFICIENT_BUFFER);
    }
    // Both CreateProcessW and argv[0] use the shared Windows directory.
    // Do not resolve an executable from the current directory or PATH.
    line[0] = 34;
    line[1..suffix].copy_from_slice(&app[..windows_len]);
    for (i, &byte) in APPLICATION.iter().enumerate() {
        app[windows_len + i] = u16::from(byte);
    }
    app[windows_len + APPLICATION.len()] = 0;
    for (i, &byte) in CHILD_NAME.iter().enumerate() {
        line[suffix + i] = u16::from(byte);
    }
    line[tail_at - 1] = 34;
    line[tail_at..tail_at + tail.len()].copy_from_slice(tail);
    line[tail_at + tail.len()] = 0;
    Ok(())
}

#[cfg(all(target_arch = "x86", not(test)))]
mod native {
    use super::{ERROR_INSUFFICIENT_BUFFER, command_tail, prepare, wait_requested};
    use core::{ffi::c_void, mem::size_of, ptr::null_mut};

    const CAPACITY: usize = 32768;
    const MEM_COMMIT_RESERVE: u32 = 0x3000;
    const PAGE_READWRITE: u32 = 4;
    const WAIT_OBJECT_0: u32 = 0;
    const INFINITE: u32 = u32::MAX;
    const ERROR_INVALID_DATA: u32 = 13;
    type Handle = *mut c_void;

    #[repr(C)]
    struct Buffers {
        app: [u16; CAPACITY],
        line: [u16; CAPACITY],
    }

    #[repr(C)]
    struct StartupInfo {
        cb: u32,
        // The fields after cb all have the documented null / zero defaults.
        unused: [u32; 16],
    }

    #[repr(C)]
    struct ProcessInfo {
        process: Handle,
        thread: Handle,
        pid: u32,
        tid: u32,
    }

    const _: () = {
        assert!(size_of::<StartupInfo>() == 68);
        assert!(size_of::<ProcessInfo>() == 16);
    };

    #[link(
        name = "kernel32",
        kind = "raw-dylib",
        import_name_type = "undecorated"
    )]
    unsafe extern "system" {
        fn GetLastError() -> u32;
        fn GetSystemWindowsDirectoryW(path: *mut u16, size: u32) -> u32;
        fn GetBinaryTypeW(app: *const u16, kind: *mut u32) -> i32;
        fn GetCommandLineW() -> *const u16;
        fn VirtualAlloc(addr: Handle, size: usize, alloc: u32, protect: u32) -> Handle;
        fn CreateProcessW(
            app: *const u16,
            line: *mut u16,
            process_attributes: Handle,
            thread_attributes: Handle,
            inherit_handles: i32,
            flags: u32,
            environment: Handle,
            cwd: *const u16,
            startup: *const StartupInfo,
            info: *mut ProcessInfo,
        ) -> i32;
        fn WaitForSingleObject(handle: Handle, timeout: u32) -> u32;
        fn GetExitCodeProcess(handle: Handle, status: *mut u32) -> i32;
        fn ExitProcess(code: u32) -> !;
    }

    // No CRT. LLVM can lower a variable-size slice copy to memcpy.
    // SAFETY: There is no other runtime definition of this C symbol.
    #[unsafe(no_mangle)]
    unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, count: usize) -> *mut c_void {
        for i in 0..count {
            // SAFETY: The C caller guarantees two disjoint regions of count bytes.
            // Volatile byte accesses keep this leaf from lowering to itself.
            unsafe {
                dst.cast::<u8>()
                    .add(i)
                    .write_volatile(src.cast::<u8>().add(i).read_volatile())
            };
        }
        dst
    }

    #[panic_handler]
    fn failure(_: &core::panic::PanicInfo) -> ! {
        // SAFETY: No pointer arguments. No unwinding or runtime shutdown.
        unsafe { ExitProcess(ERROR_INVALID_DATA) }
    }

    fn forward() -> Result<u32, u32> {
        // SAFETY: VirtualAlloc reserves one zero-initialized, suitably aligned
        // allocation for this invocation. The entry point always terminates
        // with ExitProcess, which releases it and closes both process handles.
        let memory = unsafe {
            VirtualAlloc(
                null_mut(),
                size_of::<Buffers>(),
                MEM_COMMIT_RESERVE,
                PAGE_READWRITE,
            )
        };
        if memory.is_null() {
            // SAFETY: Read immediately after the failing allocation.
            return Err(unsafe { GetLastError() });
        }
        // SAFETY: No alias to the fresh writable allocation exists.
        let buffers = unsafe { &mut *memory.cast::<Buffers>() };
        // SAFETY: The buffer contains CAPACITY writable UTF-16 code units.
        let length =
            unsafe { GetSystemWindowsDirectoryW(buffers.app.as_mut_ptr(), CAPACITY as u32) }
                as usize;
        if length == 0 {
            // SAFETY: Read immediately after the failing directory lookup.
            return Err(unsafe { GetLastError() });
        }
        if length >= CAPACITY {
            return Err(ERROR_INSUFFICIENT_BUFFER);
        }
        // SAFETY: The OS owns this NUL-terminated process string. No writer
        // or second thread runs in this executable before the child is started.
        let raw = unsafe { GetCommandLineW() };
        if raw.is_null() {
            return Err(ERROR_INVALID_DATA);
        }
        let mut n = 0;
        // SAFETY: Read each element only until the first NUL.
        while n < CAPACITY && unsafe { *raw.add(n) } != 0 {
            n += 1;
        }
        if n == CAPACITY {
            return Err(ERROR_INSUFFICIENT_BUFFER);
        }
        // SAFETY: The preceding scan counted exactly n initialized units.
        let tail = command_tail(unsafe { core::slice::from_raw_parts(raw, n) });
        prepare(&mut buffers.app, length, &mut buffers.line, tail)?;
        // Prevent a bad deployment or an unexpected redirection from
        // recursively starting the 32-bit forwarder as the main shell.
        let mut kind = 0;
        // SAFETY: prepare terminated the fixed path and kind is writable.
        if unsafe { GetBinaryTypeW(buffers.app.as_ptr(), &raw mut kind) } == 0 {
            // SAFETY: Retain the actual Win32 error.
            return Err(unsafe { GetLastError() });
        }
        if kind != 6 {
            return Err(193); // ERROR_BAD_EXE_FORMAT
        }
        let startup = StartupInfo {
            cb: size_of::<StartupInfo>() as u32,
            unused: [0; 16],
        };
        let mut info = ProcessInfo {
            process: null_mut(),
            thread: null_mut(),
            pid: 0,
            tid: 0,
        };
        // SAFETY: Both paths are terminated, distinct and stable for the call.
        // The command line is writable. No handles or custom token are inherited.
        let created = unsafe {
            CreateProcessW(
                buffers.app.as_ptr(),
                buffers.line.as_mut_ptr(),
                null_mut(),
                null_mut(),
                0,
                0,
                null_mut(),
                core::ptr::null(),
                &startup,
                &mut info,
            )
        };
        if created == 0 {
            // SAFETY: Read immediately after CreateProcessW failed.
            return Err(unsafe { GetLastError() });
        }
        if !wait_requested(tail) {
            return Ok(0);
        }
        let mut status = 0;
        // SAFETY: The child process handle is live and the status slot writable.
        if unsafe { WaitForSingleObject(info.process, INFINITE) } != WAIT_OBJECT_0
            || unsafe { GetExitCodeProcess(info.process, &mut status) } == 0
        {
            // SAFETY: Read immediately after the failed wait or status query.
            return Err(unsafe { GetLastError() });
        }
        Ok(status)
    }

    // SAFETY: Single PE entry point. No CRT startup is linked into this image.
    #[unsafe(no_mangle)]
    pub extern "C" fn mainCRTStartup() -> ! {
        let status = match forward() {
            Ok(code) | Err(code) => code,
        };
        // SAFETY: This is the only thread. The relay owns no persistent state.
        unsafe { ExitProcess(status) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    #[test]
    fn preserves_tail_without_reinterpreting_parameters() {
        for prefix in [
            r#""D:\Win System\SysWOW64\explorer.exe""#,
            r"explorer",
            r#"D:\"Win System"\explorer.exe"#,
        ] {
            for suffix in [
                "",
                r" /select,C:\Windows\notepad.exe",
                "\t/6",
                r#"  --out "E:\日志 A\结果.txt" """#,
            ] {
                let line = units(&format!("{prefix}{suffix}"));
                assert_eq!(command_tail(&line), units(suffix));
            }
        }
        assert_eq!(command_tail(&[65, 32, 0xd800]), &[32, 0xd800]);
    }

    #[test]
    fn uses_the_shared_windows_directory_for_both_paths() {
        let windows = units(r"D:\Win System");
        let mut app = [0u16; 128];
        let mut line = [0u16; 128];
        app[..windows.len()].copy_from_slice(&windows);
        prepare(
            &mut app,
            windows.len(),
            &mut line,
            &units(r" /select,C:\Windows\notepad.exe"),
        )
        .unwrap();
        let as_text = |s: &[u16]| String::from_utf16(s.split(|&u| u == 0).next().unwrap()).unwrap();
        assert_eq!(as_text(&app), r"D:\Win System\explorer.exe");
        assert_eq!(
            as_text(&line),
            r#""D:\Win System\explorer.exe" /select,C:\Windows\notepad.exe"#
        );
        assert_eq!(
            prepare(&mut app, 0, &mut line, &[]),
            Err(ERROR_INSUFFICIENT_BUFFER)
        );
        assert_eq!(
            prepare(&mut app, windows.len(), &mut line, &[0; 127]),
            Err(ERROR_INSUFFICIENT_BUFFER)
        );
    }

    #[test]
    fn only_diagnostic_modes_keep_the_forwarder_alive() {
        for arg in [
            r#" "--s2c-selftest""#,
            " /FACTORY,{5BD95610-9434-43C2-886C-57852CC8A120}",
            " /factory {5BD95610-9434-43C2-886C-57852CC8A120}",
        ] {
            assert!(wait_requested(&units(arg)));
        }
        for arg in [
            "",
            " /select,C:\\a",
            " /factory-file",
            " /e,C:\\",
            r#" "C:\test --s2c-demo""#,
            " abc--s2c-",
        ] {
            assert!(!wait_requested(&units(arg)));
        }
    }
}
