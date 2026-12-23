//! HKLM RunOnce. The unprivileged desktop reads and launches. A separate,
//! explicitly consented instance can only remove a fixed-key value whose name,
//! type and entire UTF-16 data still match. It never launches a registry command.
//! https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys
//! https://learn.microsoft.com/troubleshoot/windows-client/shell-experience/standard-user-cannot-run-commnad-via-runonce

use super::ffi::{self, wide};
use sha2::{Digest, Sha256};
use std::io;
use std::process::ExitCode;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS,
    ERROR_SUCCESS, GetLastError, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType,
    TokenElevationTypeLimited,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ, REG_SZ,
    RegDeleteValueW, RegEnumValueW, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{
    CreateMutexW, CreateProcessW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken,
    PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::core::{Owned, PCWSTR, PWSTR, w};

const ACK: &str = "--s2c-confirm-machine-once";
const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";

fn error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

#[derive(Debug)]
struct Item {
    name: String,
    command: String,
    expand: bool,
    defer: bool,
    digest: String,
}

fn decode(name: &[u16], ty: u32, raw: &[u16], safe_mode: bool) -> Option<Item> {
    if ty != REG_SZ.0 && ty != REG_EXPAND_SZ.0 {
        return None;
    }
    let title = String::from_utf16(name).ok()?;
    let prefix = title.split(|c| c != '*' && c != '!').next()?;
    if safe_mode && !prefix.contains('*') {
        return None;
    }
    let data = raw.strip_suffix(&[0]).unwrap_or(raw);
    if data.len() > 260 || data.contains(&0) {
        return None;
    }
    let command = String::from_utf16(data).ok()?;
    if command.trim().is_empty() {
        return None;
    }
    let mut hash = Sha256::new();
    hash.update(b"S2C HKLM RunOnce\0");
    hash.update(ty.to_le_bytes());
    hash.update((name.len() as u32).to_le_bytes());
    for ch in name.iter().chain(raw) {
        hash.update(ch.to_le_bytes());
    }
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(digest, "{byte:02x}").ok()?;
    }
    Some(Item {
        defer: prefix.contains('!'),
        name: title,
        command,
        expand: ty == REG_EXPAND_SZ.0,
        digest,
    })
}

fn open(write: bool) -> io::Result<Owned<HKEY>> {
    let access = if write {
        KEY_QUERY_VALUE | KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let mut key = HKEY::default();
    // SAFETY: this x64 shell uses the native view and requests only value access.
    let result = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!(r"Software\Microsoft\Windows\CurrentVersion\RunOnce"),
            None,
            access,
            &mut key,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(error(result.0));
    }
    // SAFETY: a successful RegOpenKeyExW gives ownership of one handle.
    Ok(unsafe { Owned::new(key) })
}

fn eligible(key: HKEY, safe_mode: bool) -> io::Result<Vec<Item>> {
    let mut entries = Vec::new();
    let mut name = vec![0u16; 16_384];
    let mut data = [0u16; 261];
    for index in 0..=u32::MAX {
        let mut len = name.len() as u32;
        let mut bytes = size_of_val(&data) as u32;
        let mut ty = 0;
        // SAFETY: name length is in WCHARs and data length in bytes, reset for each value.
        let result = unsafe {
            RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                Some(&mut ty),
                Some(data.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        match result {
            ERROR_NO_MORE_ITEMS => break,
            ERROR_SUCCESS if bytes.is_multiple_of(2) => {
                if let Some(item) = decode(
                    &name[..len as usize],
                    ty,
                    &data[..bytes as usize / 2],
                    safe_mode,
                ) {
                    entries.push(item);
                }
            }
            ERROR_MORE_DATA | ERROR_SUCCESS => {}
            e => return Err(error(e.0)),
        }
    }
    Ok(entries)
}

fn installed_shell() -> io::Result<String> {
    Ok(super::installation::installed_shell()?
        .to_string_lossy()
        .into_owned())
}

fn valid_ack(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn acknowledge(digest: &str) -> io::Result<()> {
    installed_shell()?;
    // SAFETY: the elevated instance is never impersonating. A filtered token
    // cannot enter this path, regardless of writable registry ACLs.
    if !unsafe { IsUserAnAdmin() }.as_bool()
        || !valid_ack(digest)
        || policy_blocks()
        || !super::startup_gate::ready("machine RunOnce acknowledgement")
    {
        return Err(error(5));
    }
    let key = open(true)?;
    // SAFETY: SM_CLEANBOOT takes no pointer argument.
    let safe_mode = unsafe { ffi::GetSystemMetrics(67) } != 0;
    let entries = eligible(*key, safe_mode)?;
    let item = entries
        .iter()
        .find(|entry| entry.digest == digest)
        .ok_or_else(|| error(1168))?;
    let name = wide(&item.name);
    // Revalidate after enumeration, including type and terminator. A replacement
    // written while the user was deciding must survive this request.
    let mut ty = windows::Win32::System::Registry::REG_VALUE_TYPE::default();
    let mut data = [0u16; 261];
    let mut bytes = size_of_val(&data) as u32;
    // SAFETY: a live fixed-size buffer and a valid NUL-terminated registry value name.
    let status = unsafe {
        windows::Win32::System::Registry::RegQueryValueExW(
            *key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut ty),
            Some(data.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS
        || !bytes.is_multiple_of(2)
        || decode(
            &name[..name.len() - 1],
            ty.0,
            &data[..bytes as usize / 2],
            safe_mode,
        )
        .is_none_or(|v| v.digest != digest)
    {
        return Err(error(1168));
    }
    // SAFETY: only the matched value at the fixed HKLM key can be removed.
    let rc = unsafe { RegDeleteValueW(*key, PCWSTR(name.as_ptr())) };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(error(rc.0))
    }
}

pub(super) fn handle_cli(args: &[String]) -> Option<ExitCode> {
    if args.get(1).map(String::as_str) != Some(ACK) {
        return None;
    }
    let [_, _, digest] = args else {
        return Some(ExitCode::from(87));
    };
    Some(match acknowledge(digest) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => ExitCode::from(
            e.raw_os_error()
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| *n != 0)
                .unwrap_or(1),
        ),
    })
}

fn limited_admin() -> io::Result<bool> {
    let mut token = HANDLE::default();
    // SAFETY: query the desktop's own primary token, never a linked or service token.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    // SAFETY: the open call returned an owned token.
    let token = unsafe { Owned::new(token) };
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let mut len = 0;
    // SAFETY: the buffer type and byte count match TokenElevationType.
    unsafe {
        GetTokenInformation(
            *token,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            size_of_val(&kind) as u32,
            &mut len,
        )
    }?;
    Ok(kind == TokenElevationTypeLimited)
}

fn wait(handle: HANDLE, ms: u32) -> io::Result<u32> {
    // SAFETY: caller owns the process handle for the duration of this wait.
    match unsafe { WaitForSingleObject(handle, ms) } {
        WAIT_OBJECT_0 => {
            let mut code = 0;
            // SAFETY: the process ended and code points to a writable DWORD.
            unsafe { GetExitCodeProcess(handle, &mut code) }?;
            Ok(code)
        }
        WAIT_TIMEOUT => Err(error(1460)),
        _ => Err(io::Error::last_os_error()),
    }
}

// A deployment component can still consume its own HKLM value just after
// the first user's desktop appears. Observe only the initial snapshot. A
// replacement is a new task and must never be acknowledged by the old intent.
fn pending(safe_mode: bool) -> io::Result<Vec<Item>> {
    match open(false) {
        Ok(key) => eligible(*key, safe_mode),
        Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.0 as i32) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn keep_matching(entries: &mut Vec<Item>, current: &[Item]) {
    entries.retain(|item| current.iter().any(|entry| entry.digest == item.digest));
}

fn remaining(safe_mode: bool) -> io::Result<Vec<Item>> {
    let mut entries = pending(safe_mode)?;
    if !entries.is_empty() {
        log::info!(
            "s2c-machine-once: snapshot={} observing deployment cleanup",
            entries.len()
        );
        // Only this independent worker waits. HKCU, the Start menu and
        // Winlogon notification are never blocked by a machine-wide task.
        for second in 1..=20 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let previous = entries.len();
            keep_matching(&mut entries, &pending(safe_mode)?);
            if previous != entries.len() {
                log::info!(
                    "s2c-machine-once: remaining={} after {second}s, other values changed or completed externally",
                    entries.len()
                );
            }
            if entries.is_empty() {
                break;
            }
        }
    }
    Ok(entries)
}

// This is an explanation before Windows consent, never a replacement for
// UAC. Avoid rendering a raw command (credentials or scripts) as prompt text.
fn readable_name(name: &str) -> String {
    let mut visible: String = name.chars().take(120).map(|ch| {
        if ch.is_control() || matches!(ch, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            '\u{fffd}'
        } else { ch }
    }).collect();
    if name.chars().count() > 120 {
        visible.push('…');
    }
    visible
}

fn explanation(item: &Item, lang: super::l10n::ShellLang) -> (&'static str, String) {
    use super::l10n::ShellLang::{En, Ja, Ko, ZhHans, ZhHant};
    let (title, before, after, consent) = match lang {
        ZhHans => (
            "一次性登录任务",
            "删除这条一次性启动记录，然后以当前用户身份运行任务。",
            "任务已完成。现在可删除这条一次性启动记录。",
            "只有删除记录需要管理员批准。是否继续？",
        ),
        ZhHant => (
            "一次性登入工作",
            "刪除此一次性啟動記錄，再以目前使用者身分執行工作。",
            "工作已完成。現在可以刪除此一次性啟動記錄。",
            "只有刪除記錄需要系統管理員核准。是否繼續？",
        ),
        Ja => (
            "一度だけ実行するログオン タスク",
            "この起動項目を削除してから、現在のユーザーとしてタスクを実行します。",
            "タスクは完了しました。この起動項目を削除できます。",
            "管理者の承認は項目の削除にのみ必要です。続行しますか？",
        ),
        Ko => (
            "일회성 로그인 작업",
            "이 시작 항목을 삭제한 다음 현재 사용자로 작업을 실행합니다.",
            "작업이 완료되었습니다. 이 시작 항목을 삭제할 수 있습니다.",
            "항목을 삭제할 때만 관리자 승인이 필요합니다. 계속하시겠습니까?",
        ),
        En => (
            "One-time sign-in task",
            "Remove this startup entry, then run the task as the current user.",
            "The task completed. This startup entry can now be removed.",
            "Only removal needs administrator approval. Continue?",
        ),
    };
    let stage = if item.defer { after } else { before };
    let name = readable_name(&item.name);
    let id = &item.digest[..12];
    (
        title,
        format!(
            "{stage}\n\nHKLM\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce\n{name}  [{id}]\n\n{consent}"
        ),
    )
}

fn ask(item: &Item) -> io::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_OKCANCEL, MessageBoxW,
    };
    let (title, text) = explanation(item, super::l10n::current_lang());
    let title = wide(title);
    let text = wide(&text);
    // SAFETY: this dedicated worker owns both strings through modal return.
    // The default is Cancel. Any failure or rejection leaves the entry alone.
    let choice = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OKCANCEL | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if choice == IDOK {
        Ok(())
    } else {
        Err(error(1223))
    }
}

fn still_present(item: &Item, safe_mode: bool) -> io::Result<bool> {
    Ok(pending(safe_mode)?
        .iter()
        .any(|entry| entry.digest == item.digest))
}

fn confirm(item: &Item, safe_mode: bool) -> io::Result<()> {
    if !still_present(item, safe_mode)? {
        return Err(error(1168));
    }
    if policy_blocks() || !super::startup_gate::ready("machine RunOnce prompt") {
        return Err(error(5));
    }
    ask(item)?;
    if !still_present(item, safe_mode)? {
        return Err(error(1168));
    }
    if policy_blocks() || !super::startup_gate::ready("machine RunOnce consent") {
        return Err(error(5));
    }
    let exe = wide(&installed_shell()?);
    let args = wide(&format!("{ACK} {}", item.digest));
    let dir = wide(&super::session::system_directory()?);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: ffi::SW_HIDE,
        ..Default::default()
    };
    // SAFETY: all buffers outlive ShellExecuteExW. The helper receives just
    // the installed image path, one fixed switch, and 64 hexadecimal characters.
    unsafe { ShellExecuteExW(&mut info) }?;
    if info.hProcess.is_invalid() {
        return Err(error(6));
    }
    // SAFETY: SEE_MASK_NOCLOSEPROCESS transfers a single process handle to us.
    let process = unsafe { Owned::new(info.hProcess) };
    let status = wait(*process, 30_000)?;
    if status != 0 {
        return Err(error(status));
    }
    Ok(())
}

fn start(item: &Item) -> io::Result<()> {
    if !limited_admin()? {
        return Err(error(5));
    }
    let command = if item.expand {
        ffi::expand_env_strings(&item.command)
    } else {
        item.command.clone()
    };
    let mut command = wide(&command);
    let directory = wide(&super::session::system_directory()?);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut child = PROCESS_INFORMATION::default();
    // SAFETY: use the ordinary desktop token and the HKLM command line directly.
    // No cmd.exe fallback, service, alternate token, or auto-elevation on error.
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            false,
            windows::Win32::System::Threading::PROCESS_CREATION_FLAGS::default(),
            None,
            PCWSTR(directory.as_ptr()),
            &startup,
            &mut child,
        )
    }?;
    // SAFETY: the successful CreateProcessW call returned two owned handles.
    let (process, _thread) = unsafe { (Owned::new(child.hProcess), Owned::new(child.hThread)) };
    log::info!(
        "s2c-machine-once: dispatched id={} pid={}",
        &item.digest[..12],
        child.dwProcessId
    );
    if item.defer {
        let code = wait(*process, 300_000)?;
        if code != 0 {
            return Err(error(code));
        }
    }
    Ok(())
}

fn policy_blocks() -> bool {
    ffi::reg_read_dword(
        ffi::HKEY_LOCAL_MACHINE,
        POLICY,
        "DisableLocalMachineRunOnce",
    )
    .is_some_and(|v| v != 0)
}

fn process(safe_mode: bool) -> io::Result<()> {
    if !super::startup_gate::ready("machine RunOnce worker") || policy_blocks() {
        return Ok(());
    }
    let entries = remaining(safe_mode)?;
    if entries.is_empty() {
        return Ok(());
    }
    if !limited_admin()? {
        log::warn!(
            "s2c-machine-once: pending={} requires a filtered administrator desktop, no commands dispatched",
            entries.len()
        );
        return Err(error(5));
    }
    if !super::startup_gate::ready("machine RunOnce settled") || policy_blocks() {
        return Err(error(5));
    }
    installed_shell()?;
    let _apartment = super::taskbar_pins::ComGuard::init();
    for item in entries {
        let lock = wide(&format!(r"Global\S2C.MachineOnce.{}", item.digest));
        // SAFETY: this marker is a concurrency guard, never proof of authority.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(lock.as_ptr())) }?;
        // SAFETY: capture the result of CreateMutexW immediately.
        let busy = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        // SAFETY: we own one mutex handle, retained through the command/confirmation.
        let _marker = unsafe { Owned::new(handle) };
        if busy || !still_present(&item, safe_mode)? {
            continue;
        }
        let id = &item.digest[..12];
        // Fail closed on refusal, timeout or changed identity. No second prompt
        // in this logon session after a refusal. Never log the command line.
        if !item.defer {
            log::info!("s2c-machine-once: id={id} awaiting consent before launch");
            confirm(&item, safe_mode)?;
        }
        if let Err(e) = start(&item) {
            log::error!(
                "s2c-machine-once: id={id} dispatch/exit failed ({e}), deferred_value_retained={}",
                item.defer
            );
            continue;
        }
        if item.defer {
            log::info!("s2c-machine-once: id={id} awaiting consent after completion");
            confirm(&item, safe_mode)?;
        }
    }
    Ok(())
}

pub(super) fn schedule(safe_mode: bool) {
    // A user can leave the UAC dialog open without blocking HKCU, Winlogon or
    // the desktop thread. The caller already owns the per-logon startup guard.
    if let Err(e) = std::thread::Builder::new()
        .name("s2c-machine-once".into())
        .spawn(move || {
            if let Err(e) = process(safe_mode) {
                log::warn!("s2c-machine-once: processing stopped, pending entries preserved ({e})");
            }
        })
    {
        log::error!("s2c-machine-once: worker unavailable ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(name: &str, cmd: &str, safe: bool) -> Option<Item> {
        let name = wide(name);
        decode(&name[..name.len() - 1], REG_SZ.0, &wide(cmd), safe)
    }
    #[test]
    fn startup_observation_never_consumes_disappeared_or_replaced_entries() {
        let mut snapshot = vec![
            entry("temporary", "cleanup", false).unwrap(),
            entry("replace", "before", false).unwrap(),
            entry("stable", "retained", false).unwrap(),
        ];
        keep_matching(
            &mut snapshot,
            &[
                entry("replace", "after", false).unwrap(),
                entry("new", "inserted", false).unwrap(),
                entry("stable", "retained", false).unwrap(),
            ],
        );
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].name, "stable");
        keep_matching(&mut snapshot, &[]);
        assert!(snapshot.is_empty());
    }

    #[test]
    fn prompt_identifies_the_registry_value_without_rendering_arguments() {
        use super::super::l10n::ShellLang::{En, Ja, Ko, ZhHans, ZhHant};
        let task = entry("A\nB\u{202e}C", "private data", false).unwrap();
        let done = entry("!task", "secret", false).unwrap();
        for lang in [ZhHans, ZhHant, En, Ja, Ko] {
            let (title, msg) = explanation(&task, lang);
            assert!(!title.is_empty());
            assert!(msg.contains("A�B�C"));
            assert!(msg.contains(&task.digest[..12]));
            assert!(msg.contains("RunOnce"));
            assert!(!msg.contains("private"));
            assert_ne!(
                msg.lines().next(),
                explanation(&done, lang).1.lines().next()
            );
        }
    }

    #[test]
    fn safe_mode_and_deferred_delete_are_independent() {
        assert!(entry("plain", "test", true).is_none());
        assert!(entry("!retry", "test", true).is_none());
        assert!(!entry("*safe", "test", true).unwrap().defer);
        assert!(entry("*!both", "test", true).unwrap().defer);
        assert!(entry("!*both", "test", true).unwrap().defer);
        assert!(!entry("normal!", "test", false).unwrap().defer);
    }
    #[test]
    fn invalid_types_lengths_and_embedded_nuls_never_request_consent() {
        assert!(entry("a", &"a".repeat(260), false).is_some());
        assert!(entry("a", &"a".repeat(261), false).is_none());
        assert!(entry("a", "a\0b", false).is_none());
        assert!(entry("a", "  ", false).is_none());
        assert!(decode(&[1], 4, &[66, 0], false).is_none());
        assert!(!valid_ack("--s2c-confirm-machine-once"));
        assert!(!valid_ack(&"x".repeat(64)));
    }
    #[test]
    fn acknowledgment_matches_name_type_and_exact_data() {
        let item = entry("a", "test", false).unwrap();
        assert!(valid_ack(&item.digest));
        assert_ne!(item.digest, entry("A", "test", false).unwrap().digest);
        assert_ne!(item.digest, entry("a", "test2", false).unwrap().digest);
        assert_ne!(
            item.digest,
            decode(&[97], REG_EXPAND_SZ.0, &wide("test"), false)
                .unwrap()
                .digest
        );
    }
}
