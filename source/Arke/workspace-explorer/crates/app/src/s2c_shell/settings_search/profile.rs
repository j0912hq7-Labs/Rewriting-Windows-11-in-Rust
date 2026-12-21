//! Profile-scoped policy. Call only after Arke owns the interactive desktop.
//! This code has no API for an arbitrary file, credential or registry write.
use super::index::{self, Action, Backup, Counts, Fault, VISIBILITY};
use std::ffi::{OsString, c_void};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
type Handle = *mut c_void;
type Result<T> = std::result::Result<T, Fault>;
const CUR: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
const POLICY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const SEARCH: &str = r"Packages\windows.immersivecontrolpanel_cw5n1h2txyewy\LocalState\Search";
const BACKUP: &str = r"S2C\SettingsSearch";
const WAIT_TIMEOUT: u32 = 258;
const U32: u32 = 0x10;
const SZ: u32 = 2;
const HKLM: Handle = (-2_147_483_646isize) as Handle;

#[repr(C)]
struct Blob {
    len: u32,
    ptr: *mut u8,
}
#[repr(C, align(4))]
struct Guid([u8; 16]);
static LOCAL: Guid = Guid([
    0x85, 0x27, 0xb3, 0xf1, 0xba, 0x6f, 0xcf, 0x4f, 0x9d, 0x55, 0x7b, 0x8e, 0x7f, 0x15, 0x70, 0x91,
]);
#[link(name = "advapi32")]
// SAFETY: These declarations follow the system ABI and use Win32-sized access masks and buffer lengths.
unsafe extern "system" {
    fn RegGetValueW(
        root: Handle,
        key: *const u16,
        name: *const u16,
        flags: u32,
        ty: *mut u32,
        data: Handle,
        size: *mut u32,
    ) -> i32;
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: u32,
        data: Handle,
        cap: u32,
        written: *mut u32,
    ) -> i32;
    fn IsValidSid(sid: Handle) -> i32;
    fn GetSidSubAuthorityCount(sid: Handle) -> *mut u8;
    fn GetSidSubAuthority(sid: Handle, index: u32) -> *mut u32;
}
#[link(name = "kernel32")]
// SAFETY: The kernel32 ABI uses pointer-sized handles and 32-bit BOOL, DWORD and wait values.
unsafe extern "system" {
    fn CloseHandle(h: Handle) -> i32;
    fn LocalFree(p: Handle) -> Handle;
    fn FindFirstChangeNotificationW(dir: *const u16, recursive: i32, filter: u32) -> Handle;
    fn FindNextChangeNotification(h: Handle) -> i32;
    fn FindCloseChangeNotification(h: Handle) -> i32;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
}
#[link(name = "shell32")]
// SAFETY: Guid has the 16-byte Win32 GUID layout. The returned wide path uses the COM allocator.
unsafe extern "system" {
    fn SHGetKnownFolderPath(
        guid: *const Guid,
        flags: u32,
        token: Handle,
        result: *mut *mut u16,
    ) -> i32;
}
#[link(name = "ole32")]
// SAFETY: CoTaskMemFree accepts only allocations returned by the COM allocator.
unsafe extern "system" {
    fn CoTaskMemFree(p: Handle);
}
#[link(name = "crypt32")]
// SAFETY: The DATA_BLOB representation is C-compatible. These declarations use the system ABI.
unsafe extern "system" {
    fn CryptProtectData(
        src: *const Blob,
        description: *const u16,
        entropy: *const Blob,
        reserved: Handle,
        prompt: Handle,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
    fn CryptUnprotectData(
        src: *const Blob,
        description: *mut *mut u16,
        entropy: *const Blob,
        reserved: Handle,
        prompt: Handle,
        flags: u32,
        out: *mut Blob,
    ) -> i32;
}
struct Token(Handle);
impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: OpenProcessToken transferred ownership to this guard and no other owner closes the handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn ordinary() -> Result<()> {
    if super::scope::full()? {
        return Ok(());
    }
    let mut raw = null_mut();
    // SAFETY: The pseudo-handle names the current process. raw is writable and only TOKEN_QUERY is requested.
    if unsafe { OpenProcessToken(-1isize as Handle, 8, &raw mut raw) } == 0 {
        return Err(Fault::Policy);
    }
    let t = Token(raw);
    let mut len = 0;
    for (class, want_zero) in [(20, true), (26, true), (12, false)] {
        let mut value = 0u32;
        let slot = (&raw mut value).cast();
        // SAFETY: These token classes each return one DWORD. Both output pointers refer to live writable storage.
        let rc = unsafe { GetTokenInformation(t.0, class, slot, 4, &raw mut len) };
        if rc == 0 || len != 4 || ((value == 0) != want_zero) {
            return Err(Fault::Policy);
        }
    }
    let mut buf = [0usize; 40];
    let size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: buf is pointer-aligned and the byte count covers its entire storage for TOKEN_MANDATORY_LABEL.
    if unsafe { GetTokenInformation(t.0, 25, buf.as_mut_ptr().cast(), size, &raw mut len) } == 0
        || len > size
    {
        return Err(Fault::Policy);
    }
    let sid = buf[0] as Handle;
    // SAFETY: The successful integrity query returned a label with a SID inside the still-live token buffer.
    if sid.is_null() || unsafe { IsValidSid(sid) } == 0 {
        return Err(Fault::Policy);
    }
    // SAFETY: IsValidSid accepted sid and its backing buffer remains live and unchanged.
    let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
    if count_ptr.is_null() {
        return Err(Fault::Policy);
    }
    // SAFETY: The count field belongs to the validated SID in buf and the pointer was checked.
    let count = unsafe { *count_ptr };
    let last = count.checked_sub(1).ok_or(Fault::Policy)?;
    // SAFETY: last is strictly smaller than the subauthority count of this same live SID.
    let rid = unsafe { GetSidSubAuthority(sid, u32::from(last)) };
    if rid.is_null() {
        return Err(Fault::Policy);
    }
    // SAFETY: The validated subauthority has DWORD alignment and remains owned by buf.
    if unsafe { *rid } != 8192 {
        return Err(Fault::Policy);
    }
    Ok(())
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn value(key: &str, name: &str, kind: u32) -> Result<Option<String>> {
    let mut data = [0u16; 2048];
    let mut len = 4096;
    // SAFETY: Both key strings are terminated for this call. len is the exact byte capacity of data.
    let rc = unsafe {
        RegGetValueW(
            HKLM,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            kind | 0x0001_0000,
            null_mut(),
            data.as_mut_ptr().cast(),
            &raw mut len,
        )
    };
    if rc == 2 {
        return Ok(None);
    }
    if rc != 0 || len > 4096 {
        return Err(Fault::Policy);
    }
    if kind == U32 && len == 4 {
        return Ok(Some(
            (u32::from(data[0]) | ((u32::from(data[1])) << 16)).to_string(),
        ));
    }
    if kind != SZ || len < 2 || len % 2 != 0 {
        return Err(Fault::Policy);
    }
    let n = (len / 2 - 1) as usize;
    if data[n] != 0 || data[..n].contains(&0) {
        return Err(Fault::Policy);
    }
    let Ok(text) = String::from_utf16(&data[..n]) else {
        return Err(Fault::Policy);
    };
    Ok(Some(text))
}
fn policy() -> Result<String> {
    ordinary()?;
    for (field, kind, expected) in [
        ("EditionID", SZ, "IoTEnterprise"),
        (
            "BuildLabEx",
            SZ,
            "29716.1001.amd64fre.rs_prerelease.261118-1702",
        ),
        ("UBR", U32, "1001"),
        ("CurrentBuildNumber", SZ, "29716"),
    ] {
        if value(CUR, field, kind)?.as_deref() != Some(expected) {
            return Err(Fault::Policy);
        }
    }
    let current = value(POLICY, "SettingsPageVisibility", SZ)?.unwrap_or_default();
    if current != VISIBILITY && !current.is_empty() {
        return Err(Fault::Policy);
    }
    Ok(current)
}
fn local() -> Result<PathBuf> {
    if super::scope::full()? {
        return super::scope::local();
    }
    let mut text = null_mut();
    // SAFETY: LOCAL is a fixed known-folder GUID. text receives an owned wide string for the current user.
    let hr = unsafe { SHGetKnownFolderPath(&raw const LOCAL, 0, null_mut(), &raw mut text) };
    if hr < 0 || text.is_null() {
        if !text.is_null() {
            // SAFETY: A non-null result is allocated by the shell with the COM allocator, including on failure.
            unsafe { CoTaskMemFree(text.cast()) }
        }
        return Err(Fault::Path);
    }
    let mut n = 0;
    // SAFETY: Success returns a terminated wide string. The scan stops at its terminator or the length cap.
    while n < 32767 && unsafe { *text.wrapping_add(n) } != 0 {
        n += 1;
    }
    // SAFETY: The scan validated n readable UTF-16 code units. OsString copies them before the free.
    let p = PathBuf::from(OsString::from_wide(unsafe {
        std::slice::from_raw_parts(text, n)
    }));
    // SAFETY: text came from SHGetKnownFolderPath and no slice of it survives the copy above.
    unsafe { CoTaskMemFree(text.cast()) };
    if n == 32767 || !p.is_absolute() || !p.starts_with(r"C:\Users") {
        return Err(Fault::Path);
    }
    Ok(p)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Protection {
    Seal,
    Unseal,
}
fn protect(bytes: &[u8], operation: Protection) -> Result<Vec<u8>> {
    if bytes.is_empty() || bytes.len() > 1_100_000 {
        return Err(Fault::Size);
    }
    let src = Blob {
        len: bytes.len() as u32,
        ptr: bytes.as_ptr().cast_mut(),
    };
    let mut out = Blob {
        len: 0,
        ptr: null_mut(),
    };
    // DPAPI current-user protection, UI forbidden. No user credentials are supplied or read.
    let rc = if operation == Protection::Unseal {
        // SAFETY: Input lives through the synchronous request. The API allocates the result in out.
        unsafe {
            CryptUnprotectData(
                &raw const src,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                1,
                &raw mut out,
            )
        }
    } else {
        // SAFETY: The borrowed payload does not outlive bytes. Output storage belongs to this call.
        unsafe {
            CryptProtectData(
                &raw const src,
                null(),
                null(),
                null_mut(),
                null_mut(),
                1,
                &raw mut out,
            )
        }
    };
    if rc == 0 || out.ptr.is_null() {
        return Err(Fault::Backup);
    }
    let bytes = if out.len as usize <= 1_100_000 {
        // SAFETY: A successful DPAPI call returned a non-null blob. Copy its bounded payload before LocalFree.
        Ok(unsafe { std::slice::from_raw_parts(out.ptr, out.len as usize) }.to_vec())
    } else {
        Err(Fault::Size)
    };
    // SAFETY: The system supplied out.ptr via LocalAlloc, and the only borrowed view has expired.
    unsafe {
        LocalFree(out.ptr.cast());
    }
    bytes
}
fn load_backup(path: &Path) -> Result<Backup> {
    let _held = index::pin_file(path)?;
    let _owner = super::scope::backup_file(path)?;
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .map_err(|err| Fault::Io(err.kind()))?
        .take(1_100_001)
        .read_to_end(&mut raw)
        .map_err(|err| Fault::Io(err.kind()))?;
    Backup::decode(&protect(&raw, Protection::Unseal)?)
}
fn save_backup(local: &Path, b: &Backup) -> Result<()> {
    let mut dir = local.to_path_buf();
    let mut pins = vec![index::pin_folder(local)?];
    for part in Path::new(BACKUP).components() {
        dir.push(part.as_os_str());
        match fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            _ => return Err(Fault::Backup),
        }
        pins.push(index::pin_folder(&dir)?);
        super::scope::backup_dir(&dir)?;
    }
    let bytes = b.encode()?;
    let dest = dir.join(b.filename()?);
    let protected = protect(&bytes, Protection::Seal)?;
    match OpenOptions::new().create_new(true).write(true).open(&dest) {
        Ok(mut f) => {
            f.write_all(&protected)
                .and_then(|()| f.sync_all())
                .map_err(|err| Fault::Io(err.kind()))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        _ => return Err(Fault::Backup),
    }
    if load_backup(&dest)? != *b {
        return Err(Fault::Backup);
    }
    Ok(())
}

// A read-only sample is useful for the diagnostic program and for verifying a post-commit read.
pub(super) fn inspect() -> Result<Counts> {
    let desired = policy()?;
    let db = local()?.join(SEARCH).join("settings.db");
    let _scope = super::scope::database(&db)?;
    index::examine(&db, &desired, Action::Inspect, None, |_| Err(Fault::Policy))
}

// Reconcile once on login and on file notifications. Read-only on stable or unknown profiles.
pub(super) fn once() -> Result<Counts> {
    let desired = policy()?;
    let base = local()?;
    let db = base.join(SEARCH).join("settings.db");
    let _scope = super::scope::database(&db)?;
    if desired == VISIBILITY {
        let before = inspect()?;
        if before.targets == [0; 3] {
            return Ok(before);
        }
        if before.total == index::REBUILT && before.targets == index::TERMS {
            return index::repair_rebuilt_terms(
                &db,
                |name| load_backup(&base.join(BACKUP).join(name)),
                || {
                    if policy()? == VISIBILITY {
                        Ok(())
                    } else {
                        Err(Fault::Policy)
                    }
                },
            );
        }
        index::examine(&db, &desired, Action::Apply, None, |b| {
            if policy()? != VISIBILITY {
                return Err(Fault::Policy);
            }
            save_backup(&base, b)
        })
    } else {
        // Restore only a protected backup for this user's current revision if the hide policy was removed.
        let path = base.join(BACKUP);
        let _pin = index::pin_folder(&path)?;
        for entry in fs::read_dir(&path)
            .map_err(|err| Fault::Io(err.kind()))?
            .take(32)
            .flatten()
        {
            let name = entry.file_name();
            let Some(s) = name.to_str() else { continue };
            if !s.starts_with("r4-")
                || Path::new(s).extension().and_then(|e| e.to_str()) != Some("bin")
                || s.len() != 94
            {
                continue;
            }
            let Ok(saved) = load_backup(&entry.path()) else {
                continue;
            };
            if saved.filename()? != s {
                continue;
            }
            if !policy()?.is_empty() {
                return Err(Fault::Policy);
            }
            match index::examine(&db, "", Action::Restore, Some(&saved), |_| {
                Err(Fault::Policy)
            }) {
                Err(Fault::Backup) => (),
                r => return r,
            }
        }
        Err(Fault::Backup)
    }
}
struct Change(Handle);
impl Drop for Change {
    fn drop(&mut self) {
        // SAFETY: The guard owns the valid notification handle and no other thread closes it.
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}
fn open_watch(root: &Path, base: &Path) -> Result<(PathBuf, Change)> {
    for parent in root.ancestors().take_while(|p| *p != base) {
        match index::pin_folder(parent) {
            Err(Fault::NoFile) => (),
            Err(e) => return Err(e),
            Ok(held) => {
                let wide: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
                let filter = if parent == root { 1 | 2 | 8 | 16 } else { 2 };
                // SAFETY: The pinned directory and terminated wide path outlive the call. Invalid handles are rejected.
                let raw = unsafe { FindFirstChangeNotificationW(wide.as_ptr(), 0, filter) };
                drop(held);
                if raw as isize == -1 || raw.is_null() {
                    return Err(Fault::Path);
                }
                return Ok((parent.to_path_buf(), Change(raw)));
            }
        }
    }
    Err(Fault::NoFile)
}
fn stamp(path: &Path) -> Option<[(u64, u64, u64); 2]> {
    let mut values = [(0, 0, 0); 2];
    for (i, name) in ["settings.db", "settings.db-wal"].iter().enumerate() {
        match fs::symlink_metadata(path.join(name)) {
            Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 => {
                values[i] = (m.creation_time(), m.last_write_time(), m.file_size());
            }
            Err(e) if i == 1 && e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return None,
        }
    }
    Some(values)
}
/// Runs on one shell-owned worker. Stop is checked at least once per second while waiting.
/// The caller supplies identity, ownership, exit checks and a count-only diagnostic callback.
pub(super) fn observe(
    mut permitted: impl FnMut() -> bool,
    report: impl FnMut(Result<Counts>),
) -> Result<()> {
    if !permitted() {
        return Err(Fault::Policy);
    }
    let _initial = policy()?;
    let base = local()?;
    watch_profile(base, permitted, once, report)
}
fn watch_profile(
    base: PathBuf,
    mut permitted: impl FnMut() -> bool,
    mut reconcile: impl FnMut() -> Result<Counts>,
    mut report: impl FnMut(Result<Counts>),
) -> Result<()> {
    let root = base.join(SEARCH);
    let mut previous = None;
    let mut last = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    let mut failures = 0u32;
    while permitted() {
        let (path, watch) = match open_watch(&root, &base) {
            Ok(w) => w,
            Err(Fault::NoFile) => {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            Err(e) => return Err(e),
        };
        let mut retry = false;
        'wait: loop {
            if !permitted() {
                return Ok(());
            }
            let state = stamp(&root);
            if state.is_some() && (previous != state || retry) {
                let gap = if retry {
                    100u64 << failures.min(4)
                } else {
                    120
                };
                let rest = Duration::from_millis(gap).saturating_sub(last.elapsed());
                if !rest.is_zero() {
                    std::thread::sleep(rest);
                }
                if !permitted() {
                    return Ok(());
                }
                last = Instant::now();
                let result = reconcile();
                if matches!(result, Err(Fault::Policy)) {
                    return Err(Fault::Policy);
                }
                if result.is_ok() {
                    failures = 0;
                } else {
                    failures = failures.saturating_add(1);
                }
                report(result);
                retry = failures > 0 && failures < 5;
                // Revisit our own commit once. A rebuild may complete before the notification
                // worker sees the final stamp. Suppressing that event could expose the old rows.
                previous = state;
                if result.is_ok() && stamp(&root) != state {
                    continue;
                }
                if retry {
                    continue;
                }
            } else if state.is_none() {
                previous = None;
                failures = 0;
            }
            loop {
                if !permitted() {
                    return Ok(());
                }
                // SAFETY: watch exclusively holds the notification object until after the wait returns.
                match unsafe { WaitForSingleObject(watch.0, 900) } {
                    0 => {
                        // SAFETY: The wait observed a change on this live handle. It can now be rearmed by the same worker.
                        if unsafe { FindNextChangeNotification(watch.0) } == 0 {
                            break 'wait;
                        }
                        if path != root || !root.is_dir() {
                            break 'wait;
                        }
                        break;
                    }
                    WAIT_TIMEOUT => {
                        if (path != root && root.is_dir()) || !path.is_dir() {
                            break 'wait;
                        }
                    }
                    _ => return Err(Fault::Path),
                }
            }
        }
    }
    Ok(())
}
