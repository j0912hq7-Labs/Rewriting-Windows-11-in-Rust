//! R3 (Bug 9): collision-safe "Send to Desktop (create shortcut)".
//! OWNER: desktop team. API CONTRACT (other teams call these; keep signatures stable):
//!   - `send_to_desktop_shortcut(paths) -> Result<Vec<PathBuf>, String>`: creates one new `.lnk`
//!     per source on the user's Desktop, never overwriting (Name - 快捷方式.lnk,
//!     Name - 快捷方式 (2).lnk, ...), then notifies Progman so the icon shows immediately.
//!   - `WM_S2C_DESKTOP_REFRESH`: message posted to `Progman` to force an immediate rescan.
//!
//! Root cause of Bug 9 (works the 1st time, fails the 2nd/3rd): the target name was fixed, so the
//! second call collided with the first `.lnk`, and the desktop only noticed changes through a
//! 3 s directory-mtime poll. Now every call picks a fresh `(n)` name, saves through
//! `IShellLinkW` + `IPersistFile`, fires `SHChangeNotify(SHCNE_CREATE)` and posts
//! `WM_S2C_DESKTOP_REFRESH` to every top-level `Progman`.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_CREATE, SHCNF_PATHW, SHChangeNotify,
    SHGetKnownFolderPath, ShellLink,
};
use windows::core::{HSTRING, Interface};

use super::ffi::{EnumWindows, GetClassNameW, HWND, LPARAM, PostMessageW};

/// `WM_APP + 0x52`: posted to the `Progman` window to force an immediate desktop rescan.
pub const WM_S2C_DESKTOP_REFRESH: u32 = 0x8000 + 0x52;

/// Creates a desktop shortcut for each source path (see module docs).
pub fn send_to_desktop_shortcut(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    send_impl(paths, false)
}

pub(super) fn send_from_start(source: &Path) -> Result<Vec<PathBuf>, String> {
    send_impl(&[source.to_path_buf()], true)
}

fn send_impl(paths: &[PathBuf], from_start: bool) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let dir = desktop_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let suffix = super::l10n::tr("r3d.shortcut_suffix");
    let out = if from_start {
        let _com = ComGuard::init();
        paths.iter().map(|src| create_one(&dir, src, suffix, true)).collect()
    } else {
        create_shortcuts_in(&dir, paths, suffix)
    };
    let created: Vec<PathBuf> = out.iter().filter_map(|r| r.as_ref().ok().cloned()).collect();
    for p in &created {
        notify_created(p);
    }
    if !created.is_empty() {
        post_desktop_refresh();
    }
    let errors: Vec<String> = out.into_iter().filter_map(Result::err).collect();
    if created.is_empty() {
        return Err(if errors.is_empty() {
            "no shortcut created".to_owned()
        } else {
            errors.join("; ")
        });
    }
    if !errors.is_empty() {
        log::warn!("s2c-desktop: send_to_desktop_shortcut partial failure: {}", errors.join("; "));
    }
    Ok(created)
}

/// The user's Desktop: `SHGetKnownFolderPath(FOLDERID_Desktop)` (handles redirected / OneDrive
/// desktops), fallback `%USERPROFILE%\Desktop`.
pub fn desktop_dir() -> PathBuf {
    // SAFETY: valid GUID pointer; the returned buffer is freed with CoTaskMemFree below.
    if let Ok(pw) = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) } {
        // SAFETY: SHGetKnownFolderPath returned a NUL-terminated UTF-16 string.
        let s = unsafe { pw.to_string() }.unwrap_or_default();
        // SAFETY: the buffer was allocated by the shell with CoTaskMemAlloc.
        unsafe { CoTaskMemFree(Some(pw.0.cast_const().cast())) };
        if !s.trim().is_empty() {
            return PathBuf::from(s);
        }
    }
    std::env::var("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Desktop"))
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Default\Desktop"))
}

/// Display base for a shortcut name: file stem for files, full name for folders, the drive letter
/// for roots (`C:\` -> `C`).
pub fn shortcut_base_name(src: &Path) -> String {
    let is_dir = src.is_dir();
    let name = if is_dir {
        src.file_name().map(|n| n.to_string_lossy().into_owned())
    } else {
        src.file_stem().map(|n| n.to_string_lossy().into_owned())
    };
    match name {
        Some(n) if !n.trim().is_empty() => n,
        _ => {
            let raw = src.to_string_lossy();
            let letter: String = raw.chars().take_while(|c| *c != ':').collect();
            if letter.is_empty() || letter.len() > 2 {
                "Shortcut".to_owned()
            } else {
                letter
            }
        }
    }
}

/// `dir\<stem><ext>`, then `dir\<stem> (2)<ext>`, `(3)`, ... - the first name not taken (a dangling
/// link or a directory also counts as taken).
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let taken = |p: &Path| std::fs::symlink_metadata(p).is_ok();
    let first = dir.join(format!("{stem}{ext}"));
    if !taken(&first) {
        return first;
    }
    for n in 2..=9999u32 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !taken(&p) {
            return p;
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    dir.join(format!("{stem} ({ts}){ext}"))
}

fn is_link_file(p: &Path) -> Option<&'static str> {
    let ext = p.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("lnk") {
        Some(".lnk")
    } else if ext.eq_ignore_ascii_case("url") {
        Some(".url")
    } else {
        None
    }
}

fn has_own_icon(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["exe", "dll", "ico", "cpl", "scr"].iter().any(|x| e.eq_ignore_ascii_case(x))
    })
}

/// Creates one shortcut per source inside `dir` (testable core of `send_to_desktop_shortcut`).
pub fn create_shortcuts_in(dir: &Path, paths: &[PathBuf], suffix: &str) -> Vec<Result<PathBuf, String>> {
    let com = ComGuard::init();
    let out = paths.iter().map(|src| create_one(dir, src, suffix, false)).collect();
    drop(com);
    out
}

fn create_one(dir: &Path, src: &Path, suffix: &str, from_start: bool) -> Result<PathBuf, String> {
    let managed = |path: &Path| {
        if from_start {
            super::managed_shortcut::create(super::managed_shortcut::Slot::Desktop, src, path)
        } else {
            None
        }
    };
    if let Some(title) = super::app_catalog::package_title(src) {
        let dest = unique_path(dir, &title, ".lnk");
        if let Some(result) = managed(&dest) {
            result?;
        } else {
            super::taskbar_pins::create_shortcut(&dest, src, "")?;
        }
        return Ok(dest);
    }
    if std::fs::symlink_metadata(src).is_err() && !is_drive_root(src) {
        return Err(format!("{} does not exist", src.display()));
    }
    if let Some(ext) = is_link_file(src) {
        let stem = src.file_stem().map_or_else(|| "Shortcut".into(), |s| s.to_string_lossy().into_owned());
        let dst = unique_path(dir, &stem, ext);
        if let Some(result) = managed(&dst) {
            result?;
        } else {
            std::fs::copy(src, &dst).map_err(|e| format!("copy {} -> {}: {e}", src.display(), dst.display()))?;
        }
        return Ok(dst);
    }
    let stem = format!("{}{suffix}", shortcut_base_name(src));
    let dst = unique_path(dir, &stem, ".lnk");
    if let Some(result) = managed(&dst) {
        result?;
    } else {
        save_shell_link(src, &dst)?;
    }
    Ok(dst)
}

fn is_drive_root(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let b = s.as_bytes();
    (b.len() == 2 || b.len() == 3) && b[0].is_ascii_alphabetic() && b[1] == b':' && Path::new(&*s).exists()
}

fn save_shell_link(target: &Path, dst: &Path) -> Result<(), String> {
    // SAFETY: COM is initialised on this thread by ComGuard (or was already initialised).
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| format!("CoCreateInstance(ShellLink): {e}"))?;
    let target_h = HSTRING::from(target.as_os_str());
    // SAFETY: valid interface + NUL-terminated HSTRING.
    unsafe { link.SetPath(&target_h) }.map_err(|e| format!("IShellLinkW::SetPath: {e}"))?;
    if !target.is_dir()
        && let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        let wd = HSTRING::from(parent.as_os_str());
        // SAFETY: valid interface + string.
        let _ = unsafe { link.SetWorkingDirectory(&wd) };
    }
    // SAFETY: valid interface + empty string.
    let _ = unsafe { link.SetArguments(&HSTRING::new()) };
    if has_own_icon(target) {
        // SAFETY: valid interface + string.
        let _ = unsafe { link.SetIconLocation(&target_h, 0) };
    }
    let pf: IPersistFile = link.cast().map_err(|e| format!("QueryInterface(IPersistFile): {e}"))?;
    let dst_h = HSTRING::from(dst.as_os_str());
    // SAFETY: valid interface + string.
    unsafe { pf.Save(&dst_h, true) }.map_err(|e| format!("IPersistFile::Save({}): {e}", dst.display()))?;
    if std::fs::metadata(dst).is_err() {
        return Err(format!("{} was not written", dst.display()));
    }
    Ok(())
}

struct ComGuard(bool);

impl ComGuard {
    fn init() -> Self {
        // SAFETY: plain COM initialisation; balanced in Drop only when it succeeded.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK / S_FALSE => we own one reference; RPC_E_CHANGED_MODE => already MTA, still usable.
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx in `init`.
            unsafe { CoUninitialize() };
        }
    }
}

fn notify_created(p: &Path) {
    let w: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: NUL-terminated UTF-16 path valid for the duration of the call.
    unsafe { SHChangeNotify(SHCNE_CREATE, SHCNF_PATHW, Some(w.as_ptr().cast()), None) };
}

unsafe extern "system" fn enum_progman(hwnd: HWND, l: LPARAM) -> i32 {
    // The tests run beside somebody's desktop.
    if cfg!(test) && !super::file_commands::owns_window(hwnd as usize) {
        return 1;
    }
    let mut buf = [0u16; 32];
    // SAFETY: buffer length passed correctly.
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == "Progman" {
        // SAFETY: posting a private message to a top-level window.
        unsafe {
            let _ = PostMessageW(hwnd, l as u32, 0, 0);
        }
    }
    1
}

/// Posts `msg` to every top-level `Progman` window (our desktop, plus any hidden runtime one).
pub fn post_to_all_progman(msg: u32) {
    // SAFETY: callback signature matches EnumWindowsProc.
    unsafe {
        let _ = EnumWindows(enum_progman, msg as LPARAM);
    }
}

/// Posts `WM_S2C_DESKTOP_REFRESH` to every top-level `Progman`.
pub fn post_desktop_refresh() {
    post_to_all_progman(WM_S2C_DESKTOP_REFRESH);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_shortcut_unique_names_never_collide() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let d = tmp.path();
        let a = unique_path(d, "记事本 - 快捷方式", ".lnk");
        assert_eq!(a.file_name().and_then(|n| n.to_str()), Some("记事本 - 快捷方式.lnk"));
        std::fs::write(&a, b"x").expect("write");
        let b = unique_path(d, "记事本 - 快捷方式", ".lnk");
        assert_eq!(b.file_name().and_then(|n| n.to_str()), Some("记事本 - 快捷方式 (2).lnk"));
        std::fs::write(&b, b"x").expect("write");
        let c = unique_path(d, "记事本 - 快捷方式", ".lnk");
        assert_eq!(c.file_name().and_then(|n| n.to_str()), Some("记事本 - 快捷方式 (3).lnk"));
    }

    #[test]
    fn desktop_shortcut_three_consecutive_sends_create_three_distinct_lnk_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_dir = tmp.path().join("src");
        let desk = tmp.path().join("Desktop");
        std::fs::create_dir_all(&src_dir).expect("mkdir");
        std::fs::create_dir_all(&desk).expect("mkdir");
        let src = src_dir.join("report.txt");
        std::fs::write(&src, b"hello").expect("write");

        let mut made = Vec::new();
        for _ in 0..3 {
            let r = create_shortcuts_in(&desk, std::slice::from_ref(&src), " - Shortcut");
            assert_eq!(r.len(), 1);
            let p = r.into_iter().next().and_then(Result::ok).expect("shortcut created");
            assert!(p.is_file(), "{} must exist", p.display());
            made.push(p);
        }
        let names: Vec<String> = made
            .iter()
            .map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
            .collect();
        assert_eq!(
            names,
            vec![
                "report - Shortcut.lnk".to_owned(),
                "report - Shortcut (2).lnk".to_owned(),
                "report - Shortcut (3).lnk".to_owned(),
            ]
        );
        // Real shell links start with the 0x4C header size + LinkCLSID.
        let bytes = std::fs::read(&made[2]).expect("read lnk");
        assert!(bytes.len() > 76 && bytes[0] == 0x4C);
    }

    #[test]
    fn desktop_shortcut_existing_lnk_is_copied_not_wrapped() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let desk = tmp.path().join("Desktop");
        std::fs::create_dir_all(&desk).expect("mkdir");
        let src = tmp.path().join("App.url");
        std::fs::write(&src, b"[InternetShortcut]\r\nURL=https://example.invalid/\r\n").expect("write");
        let r1 = create_shortcuts_in(&desk, std::slice::from_ref(&src), " - Shortcut");
        let r2 = create_shortcuts_in(&desk, std::slice::from_ref(&src), " - Shortcut");
        let p1 = r1.into_iter().next().and_then(Result::ok).expect("copy 1");
        let p2 = r2.into_iter().next().and_then(Result::ok).expect("copy 2");
        assert_eq!(p1.file_name().and_then(|n| n.to_str()), Some("App.url"));
        assert_eq!(p2.file_name().and_then(|n| n.to_str()), Some("App (2).url"));
    }

    #[test]
    fn desktop_shortcut_missing_source_is_an_error_not_a_panic() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let r = create_shortcuts_in(tmp.path(), &[tmp.path().join("nope.exe")], " - Shortcut");
        assert!(r[0].is_err());
    }

    #[test]
    fn desktop_shortcut_base_names() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let f = tmp.path().join("notepad.exe");
        std::fs::write(&f, b"").expect("write");
        assert_eq!(shortcut_base_name(&f), "notepad");
        let d = tmp.path().join("My.Folder");
        std::fs::create_dir_all(&d).expect("mkdir");
        assert_eq!(shortcut_base_name(&d), "My.Folder");
        assert_eq!(shortcut_base_name(Path::new(r"C:\")), "C");
    }

    #[test]
    fn desktop_shortcut_refresh_message_contract_is_stable() {
        assert_eq!(WM_S2C_DESKTOP_REFRESH, 0x8052);
    }
}
