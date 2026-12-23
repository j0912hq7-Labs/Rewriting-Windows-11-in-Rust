//! What starts at sign-in, in Explorer's order.
//!
//! For a shell that is not Explorer, Windows starts these items from `ShellAppRuntime.exe`, with the
//! code of `runonce.exe`. Two things go wrong there on build 29716, both checked in a VM against
//! Explorer on the same installation. Entries the user switched off on the Startup page start
//! anyway, because the filter is handed a null object for 64-bit and per-user `Run` entries. And the
//! two Startup folders are never opened.
//!
//! So the shell takes the session mark before it starts `ShellAppRuntime`, which then leaves
//! everything but the per-user `RunOnce` entries alone, and starts the items itself. Machine
//! `RunOnce` and 32-bit `Run` entries stay with `runonce.exe`, whose `/Explorer` and `/Run6432`
//! work. Taking the mark is one atomic registry call: whoever comes second does nothing, so an item
//! can't start twice and a shell that restarts in the same session starts nothing again.
//! https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys
use super::ffi::{self, wide};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_SUCCESS, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_WOW64_64KEY, KEY_WRITE,
    REG_CREATE_KEY_DISPOSITION, REG_CREATED_NEW_KEY, REG_EXPAND_SZ, REG_OPTION_VOLATILE, REG_SZ,
    RegCreateKeyExW, RegEnumValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegQueryValueExW,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonStartup, FOLDERID_Startup, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI,
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, Owned, PCWSTR, PWSTR};

const CURRENT: &str = r"Software\Microsoft\Windows\CurrentVersion";
/// Explorer's own names, so either shell sees what the other one did.
const ITEMS_MARK: &str = "RunStuffHasBeenRun";
const FOLDERS_MARK: &str = "StartupHasBeenRun";
/// Machine one-time entries finish before anything else starts, as documented, but an installer that
/// waits for an answer must not keep the user's programs away for good.
const ONE_TIME_LIMIT: Duration = Duration::from_secs(120);

static CLAIMED: AtomicBool = AtomicBool::new(false);

struct RunKey {
    root: HKEY,
    path: &'static str,
    /// The policy value that switches this key off
    policy: Option<&'static str>,
    /// Policy entries are not on the Startup page
    page: bool,
}

/// Explorer's table, in its order. 32-bit machine entries follow through `runonce.exe`.
const RUN_KEYS: [RunKey; 4] = [
    RunKey {
        root: HKEY_LOCAL_MACHINE,
        path: r"Policies\Explorer\Run",
        policy: None,
        page: false,
    },
    RunKey {
        root: HKEY_LOCAL_MACHINE,
        path: "Run",
        policy: Some("DisableLocalMachineRun"),
        page: true,
    },
    RunKey {
        root: HKEY_CURRENT_USER,
        path: r"Policies\Explorer\Run",
        policy: None,
        page: false,
    },
    RunKey {
        root: HKEY_CURRENT_USER,
        path: "Run",
        policy: Some("DisableCurrentUserRun"),
        page: true,
    },
];

fn open(root: HKEY, path: &str) -> Option<Owned<HKEY>> {
    let path = wide(path);
    let mut key = HKEY::default();
    // SAFETY: a NUL-terminated path and a live out pointer; success hands over one handle.
    unsafe {
        (RegOpenKeyExW(
            root,
            PCWSTR(path.as_ptr()),
            None,
            KEY_QUERY_VALUE | KEY_WOW64_64KEY,
            &mut key,
        ) == ERROR_SUCCESS)
            .then(|| Owned::new(key))
    }
}

/// The key's text values, in the registry's order
fn commands(key: HKEY) -> Vec<(String, String)> {
    let (mut names, mut bytes) = (0u32, 0u32);
    // SAFETY: only the two size out pointers are given.
    if unsafe {
        RegQueryInfoKeyW(
            key,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&mut names),
            Some(&mut bytes),
            None,
            None,
        )
    } != ERROR_SUCCESS
    {
        return Vec::new();
    }
    let mut name = vec![0u16; names as usize + 1];
    // An odd length would be damaged data; one more character always ends the text.
    let mut data = vec![0u16; bytes as usize / 2 + 2];
    let mut found = Vec::new();
    for index in 0..=u32::MAX {
        let (mut len, mut size, mut kind) = (name.len() as u32, (data.len() * 2 - 2) as u32, 0);
        data.fill(0);
        // SAFETY: both buffers are live and their sizes are reset for every value.
        let status = unsafe {
            RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                Some(&mut kind),
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        if kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0 {
            found.push((
                String::from_utf16_lossy(&name[..len as usize]),
                ffi::from_wide_nul(&data),
            ));
        }
    }
    found
}

/// Whether the Startup page lets an entry start: the first byte of its record is odd when it is off.
/// Without a record it is on.
fn allowed(record: Option<&[u8]>) -> bool {
    record
        .and_then(<[u8]>::first)
        .is_none_or(|state| state & 1 == 0)
}

/// The Startup page's record of one entry. `list` is `Run` or `StartupFolder`.
fn on_page(root: HKEY, list: &str, name: &str) -> bool {
    let Some(key) = open(root, &format!(r"{CURRENT}\Explorer\StartupApproved\{list}")) else {
        return true;
    };
    let name = wide(name);
    let mut data = [0u8; 64];
    let mut size = data.len() as u32;
    // SAFETY: the buffer is live and its size is given.
    let status = unsafe {
        RegQueryValueExW(
            *key,
            PCWSTR(name.as_ptr()),
            None,
            None,
            Some(data.as_mut_ptr()),
            Some(&mut size),
        )
    };
    allowed((status == ERROR_SUCCESS).then(|| &data[..(size as usize).min(data.len())]))
}

fn denied(policy: &str) -> bool {
    let path = format!(r"{CURRENT}\Policies\Explorer");
    [ffi::HKEY_LOCAL_MACHINE, ffi::HKEY_CURRENT_USER]
        .into_iter()
        .any(|root| ffi::reg_read_dword(root, &path, policy).is_some_and(|value| value != 0))
}

/// The program and its arguments. A path with spaces and no quotes is tried up to each space, the
/// way `CreateProcess` reads it.
fn split(command: &str, is_file: impl Fn(&str) -> bool) -> (String, String) {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let (file, args) = rest.split_once('"').unwrap_or((rest, ""));
        return (file.to_owned(), args.trim().to_owned());
    }
    let ends = command
        .match_indices(' ')
        .map(|(at, _)| at)
        .chain([command.len()]);
    let end = ends
        .filter(|&end| command[..end].contains('\\'))
        .find(|&end| is_file(&command[..end]) || is_file(&format!("{}.exe", &command[..end])))
        .or_else(|| command.find(' '))
        .unwrap_or(command.len());
    (command[..end].to_owned(), command[end..].trim().to_owned())
}

fn open_item(file: &str, args: &str) -> bool {
    super::environment::before_launch();
    let (file, args) = (wide(file), wide(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // No message box for a program that is gone: nobody asked for it just now.
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the structure and both texts outlive the call.
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

fn run_keys() {
    for key in RUN_KEYS {
        if key.policy.is_some_and(denied) {
            continue;
        }
        let Some(open) = open(key.root, &format!(r"{CURRENT}\{}", key.path)) else {
            continue;
        };
        for (name, command) in commands(*open) {
            if command.trim().is_empty() {
                continue;
            }
            if key.page && !on_page(key.root, "Run", &name) {
                log::info!("s2c-logon: {name:?} is switched off");
                continue;
            }
            let command = ffi::expand_env_strings(&command);
            let (file, args) = split(&command, |path| Path::new(path).is_file());
            let started = open_item(&file, &args);
            log::info!("s2c-logon: {name:?} started={started}");
        }
    }
}

fn folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the shell allocates the text, and it is freed once it has been copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        text.ok().map(PathBuf::from)
    }
}

/// `desktop.ini` and other hidden files belong to the folder, not to the user's programs.
fn startable(attributes: u32) -> bool {
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
    attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_DIRECTORY).0 == 0
}

fn startup_folders() {
    use std::os::windows::fs::MetadataExt;
    for (id, root) in [
        (FOLDERID_CommonStartup, HKEY_LOCAL_MACHINE),
        (FOLDERID_Startup, HKEY_CURRENT_USER),
    ] {
        let Some(items) = folder(&id).and_then(|path| std::fs::read_dir(path).ok()) else {
            continue;
        };
        for item in items.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            if !item
                .metadata()
                .is_ok_and(|data| startable(data.file_attributes()))
            {
                continue;
            }
            if !on_page(root, "StartupFolder", &name) {
                log::info!("s2c-logon: {name:?} is switched off");
                continue;
            }
            let started = open_item(&item.path().to_string_lossy(), "");
            log::info!("s2c-logon: {name:?} from a Startup folder started={started}");
        }
    }
}

/// Starts one of Windows' own helpers with exactly this command line: it compares its arguments as
/// text, and `ShellExecuteEx` would add a space.
fn helper(folder: &str, switch: &str) -> Option<Owned<HANDLE>> {
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let program = format!(r"{windows}\{folder}\runonce.exe");
    let mut line = wide(&format!("{program} {switch}"));
    let program = wide(&program);
    let start = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: a writable command line, live structures, and both new handles are owned here.
    unsafe {
        let result = CreateProcessW(
            PCWSTR(program.as_ptr()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &raw const start,
            &mut made,
        );
        if let Err(error) = result {
            log::warn!("s2c-logon: {folder} helper {switch}: {error}");
            return None;
        }
        drop(Owned::new(made.hThread));
        Some(Owned::new(made.hProcess))
    }
}

fn has_entries(path: &str) -> bool {
    let Some(key) = open(HKEY_LOCAL_MACHINE, path) else {
        return false;
    };
    let (mut keys, mut values) = (0, 0);
    // SAFETY: only the two count out pointers are given.
    let status = unsafe {
        RegQueryInfoKeyW(
            *key,
            None,
            None,
            None,
            Some(&mut keys),
            None,
            None,
            Some(&mut values),
            None,
            None,
            None,
            None,
        )
    };
    status == ERROR_SUCCESS && (keys != 0 || values != 0)
}

const WOW: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion";

fn machine_one_time() {
    // `runonce.exe` needs rights the desktop of a limited account doesn't have.
    if ffi::current_process_elevation() == Some(false) {
        super::machine_once::schedule(super::is_safe_mode());
        return;
    }
    if ![CURRENT, WOW].into_iter().any(|base| {
        has_entries(&format!(r"{base}\RunOnce")) || has_entries(&format!(r"{base}\RunOnceEx"))
    }) {
        return;
    }
    let Some(process) = helper("System32", "/Explorer") else {
        return;
    };
    // SAFETY: a live process handle and a bounded wait.
    let done = unsafe { WaitForSingleObject(*process, ONE_TIME_LIMIT.as_millis() as u32) };
    log::info!(
        "s2c-logon: machine one-time entries finished={}",
        done == WAIT_OBJECT_0
    );
}

fn machine_32_bit() {
    if !denied("DisableLocalMachineRun") && has_entries(&format!(r"{WOW}\Run")) {
        drop(helper("SysWOW64", "/Run6432"));
    }
}

/// Packaged apps open through `ShellAppRuntime`, which can take longer than the desktop.
fn runtime_ready() -> bool {
    for _ in 0..300 {
        if super::immersive::last_start_hr() == 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log::warn!("s2c-logon: no packaged startup tasks without ShellAppRuntime");
    false
}

/// Startup tasks of packaged apps. Only Windows' internal list knows which ones the user switched on,
/// and it leaves out the others; `runonce.exe` reads the same list. The interfaces are undocumented,
/// so every step may fail and then only the packaged apps are missing.
mod packaged {
    use std::ffi::c_void;
    use std::time::Duration;
    use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface};

    const LIST: &str = "Windows.ApplicationModel.Internal.StartupTaskInternal";
    const LIST_STATICS: GUID = GUID::from_u128(0x9A3392CE_BB67_4D5D_A130_59B6CA9EE5A3);
    const STARTER: &str = "Windows.ApplicationModel.Internal.StartupTaskActivator";
    const STARTER_INTERFACE: GUID = GUID::from_u128(0x104BA70F_4EED_4A8E_A5B5_CF4A5B86C218);
    const ASYNC_INFO: GUID = GUID::from_u128(0x00000036_0000_0000_C000_000000000046);

    /// The entry `slot` of an object's method table
    ///
    /// # Safety
    /// `F` must be the signature of that method.
    unsafe fn method<F: Copy>(object: &IUnknown, slot: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY: a live COM object starts with its table, and the caller vouches for slot and type.
        unsafe {
            let table = *object.as_raw().cast::<*const *const c_void>();
            std::mem::transmute_copy(&*table.add(slot))
        }
    }

    type GetObject = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type GetNumber = unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT;
    type GetItem = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT;
    type Start = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u32) -> HRESULT;

    fn take(result: HRESULT, object: *mut c_void) -> windows::core::Result<IUnknown> {
        result.ok()?;
        if object.is_null() {
            return Err(windows::Win32::Foundation::E_POINTER.into());
        }
        // SAFETY: a successful call handed over one reference.
        Ok(unsafe { IUnknown::from_raw(object) })
    }

    fn object(source: &IUnknown, slot: usize) -> windows::core::Result<IUnknown> {
        let mut out = std::ptr::null_mut();
        // SAFETY: the callers name slots that return one object.
        let result = unsafe { method::<GetObject>(source, slot)(source.as_raw(), &mut out) };
        take(result, out)
    }

    fn number(source: &IUnknown, slot: usize) -> windows::core::Result<u32> {
        let mut out = 0;
        // SAFETY: the callers name slots that return one 32-bit number.
        unsafe { method::<GetNumber>(source, slot)(source.as_raw(), &mut out) }.ok()?;
        Ok(out)
    }

    fn query(source: &IUnknown, iid: &GUID) -> windows::core::Result<IUnknown> {
        let mut out = std::ptr::null_mut();
        // SAFETY: a live object, a live id and an out pointer.
        let result = unsafe { source.query(iid, &mut out) };
        take(result, out)
    }

    /// The tasks that are switched on
    fn list() -> windows::core::Result<Vec<IUnknown>> {
        let class = HSTRING::from(LIST);
        let mut out = std::ptr::null_mut();
        // SAFETY: HSTRING is one pointer, borrowed for the call.
        let result = unsafe {
            s2c_pe_runtime::RoGetActivationFactory(
                std::mem::transmute_copy(&class),
                std::ptr::from_ref(&LIST_STATICS).cast(),
                &mut out,
            )
        };
        let operation = object(&take(HRESULT(result), out)?, 7)?;
        let state = query(&operation, &ASYNC_INFO)?;
        for _ in 0..500 {
            // 0 is "started"; GetResults reports any failure itself.
            if number(&state, 7)? != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let tasks = object(&operation, 8)?;
        (0..number(&tasks, 7)?)
            .map(|index| {
                let mut out = std::ptr::null_mut();
                // SAFETY: slot 6 of a vector view is GetAt.
                let result =
                    unsafe { method::<GetItem>(&tasks, 6)(tasks.as_raw(), index, &mut out) };
                take(result, out)
            })
            .collect()
    }

    fn start(task: &IUnknown) -> windows::core::Result<u32> {
        let class = HSTRING::from(STARTER);
        let mut out = std::ptr::null_mut();
        // SAFETY: as above.
        let result = unsafe {
            s2c_pe_runtime::RoActivateInstance(std::mem::transmute_copy(&class), &mut out)
        };
        let starter = query(&take(HRESULT(result), out)?, &STARTER_INTERFACE)?;
        let mut process = 0;
        // SAFETY: slot 6 of this interface takes the task and returns the process id.
        unsafe { method::<Start>(&starter, 6)(starter.as_raw(), task.as_raw(), &mut process) }
            .ok()?;
        Ok(process)
    }

    pub(super) fn run() {
        match list() {
            Ok(tasks) => {
                for task in &tasks {
                    match start(task) {
                        Ok(process) => log::info!("s2c-logon: packaged task pid={process}"),
                        Err(error) => log::warn!("s2c-logon: packaged task: {error}"),
                    }
                }
            }
            Err(error) => log::warn!("s2c-logon: packaged tasks unavailable: {error}"),
        }
    }
}

/// Takes one of the session's marks. `true` means nobody had it: the caller does the work.
fn take_mark(name: &str) -> bool {
    let mut session = 0;
    // SAFETY: reads this process's own session number.
    if unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.is_err() {
        return false;
    }
    let path = wide(&format!(r"{CURRENT}\Explorer\SessionInfo\{session}\{name}"));
    let mut key = HKEY::default();
    let mut made = REG_CREATE_KEY_DISPOSITION::default();
    // SAFETY: a NUL-terminated path and live out pointers; the handle is owned below. The key is
    // volatile, so it goes away with the user's registry.
    unsafe {
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            None,
            None,
            REG_OPTION_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            Some(&mut made),
        ) != ERROR_SUCCESS
        {
            return false;
        }
        drop(Owned::new(key));
    }
    made == REG_CREATED_NEW_KEY
}

/// Call before `ShellAppRuntime` starts. During setup, or when the call fails, the mark stays free
/// and `ShellAppRuntime` starts the items as before. `false` means another shell of this session took
/// the mark earlier, so this one replaces it.
pub(super) fn claim() -> bool {
    if super::is_safe_mode() || !super::startup_gate::ready("sign-in items") {
        return true;
    }
    let claimed = take_mark(ITEMS_MARK);
    CLAIMED.store(claimed, Ordering::Release);
    log::info!("s2c-logon: sign-in items belong to this shell={claimed}");
    claimed
}

/// Starts the items on their own thread. The desktop and the taskbar must exist, because programs put
/// icons into the notification area as soon as they run.
pub(super) fn start() {
    let safe_mode = super::is_safe_mode();
    if !super::startup_gate::ready("logon") {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("s2c-logon-items".into())
        .spawn(move || {
            // SAFETY: this thread owns its apartment; ShellExecuteEx needs one.
            let com =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if safe_mode {
                // Only one-time entries marked with an asterisk, and `runonce.exe` knows them.
                machine_one_time();
            } else {
                let claimed = CLAIMED.swap(false, Ordering::AcqRel);
                if claimed {
                    machine_one_time();
                    run_keys();
                    machine_32_bit();
                }
                if take_mark(FOLDERS_MARK) {
                    startup_folders();
                }
                // Last, because packaged apps can only start once ShellAppRuntime is ready.
                if claimed && !denied("DisableCurrentUserRun") && runtime_ready() {
                    packaged::run();
                }
            }
            if com.is_ok() {
                // SAFETY: balances the successful call above on the same thread.
                unsafe { CoUninitialize() };
            }
        });
    if spawned.is_err() {
        // SAFETY: reads this thread's last error.
        log::error!("s2c-logon: no thread for the sign-in items: {:?}", unsafe {
            GetLastError()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_page_switches_an_entry_off_with_an_odd_first_byte() {
        for (record, on) in [
            (None, true),
            (Some(&[][..]), true),
            (Some(&[2, 0, 0, 0][..]), true),
            (Some(&[6, 0, 0, 0][..]), true),
            (Some(&[0; 12][..]), true),
            (Some(&[3, 0, 0, 0, 1, 2, 3, 4][..]), false),
            (Some(&[1][..]), false),
            (Some(&[7, 0][..]), false),
        ] {
            assert_eq!(allowed(record), on, "{record:?}");
        }
    }

    #[test]
    fn a_command_line_is_split_the_way_createprocess_reads_it() {
        let files = [
            r"C:\Program Files\Some App\app.exe",
            r"C:\Tools\sync.exe",
            r"D:\a b.cmd",
        ];
        let check = |command: &str, file: &str, args: &str| {
            let is_file = |path: &str| files.iter().any(|f| f.eq_ignore_ascii_case(path));
            assert_eq!(
                split(command, is_file),
                (file.into(), args.into()),
                "{command}"
            );
        };
        check(
            r#""C:\Program Files\Some App\app.exe" /min"#,
            files[0],
            "/min",
        );
        check(r#""C:\Program Files\Some App\app.exe""#, files[0], "");
        check(
            r#""C:\Program Files\Some App\app.exe"--tray -x "a b""#,
            files[0],
            r#"--tray -x "a b""#,
        );
        check(r"C:\Program Files\Some App\app.exe /min", files[0], "/min");
        check(
            r"C:\Program Files\Some App\app /min",
            r"C:\Program Files\Some App\app",
            "/min",
        );
        check(r"  C:\Tools\sync.exe  -a  -b ", files[1], "-a  -b");
        check(r"D:\a b.cmd", files[2], "");
        check(
            r"rundll32.exe C:\x.dll,Start 1",
            "rundll32.exe",
            r"C:\x.dll,Start 1",
        );
        check("ctfmon.exe", "ctfmon.exe", "");
        check(r"C:\Gone Away\app.exe -q", r"C:\Gone", r"Away\app.exe -q");
        check(r#""C:\open quote"#, r"C:\open quote", "");
        check("", "", "");
    }

    #[test]
    fn a_startup_folder_keeps_its_own_files_to_itself() {
        assert!(startable(0x20) && startable(0x80) && startable(0x1));
        for hidden in [0x2, 0x4, 0x6, 0x26, 0x10, 0x12] {
            assert!(!startable(hidden), "{hidden:#x}");
        }
    }
}
