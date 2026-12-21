//! The Winlogon shell can either replace Explorer on the original images or
//! coexist with it on either client. Never infer an executable to launch
//! from PATH, the shell registration, a file association or the caller's CWD.

use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, GetBinaryTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW,
    VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::core::PCWSTR;

use super::{ffi::wide, session::system_directory};

const BUILD: &str = env!("S2C_WINDOWS_BUILD");

// Compare all four fixed-version fields. The local Argus must come from
// this image's release line, even though both images share one shell core.
fn release_version(build: &str) -> Option<u32> {
    match build {
        "26100" => Some((26100 << 16) + 1),
        "29716" => Some((29716 << 16) + 1001),
        _ => None,
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Layout {
    Original,
    Coexisting,
}

impl Layout {
    const fn image(self) -> &'static str {
        match self {
            Self::Original => "explorer.exe",
            Self::Coexisting => "Arke.exe",
        }
    }

    fn identify(build: &str, root: &Path, exe: &Path) -> Option<Self> {
        release_version(build)?;
        if !root.is_absolute() || !exe.is_absolute() {
            return None;
        }
        [Self::Original, Self::Coexisting]
            .into_iter()
            .find(|layout| {
                root.join(layout.image())
                    .as_os_str()
                    .eq_ignore_ascii_case(exe.as_os_str())
            })
    }
}

fn windows_dir() -> io::Result<PathBuf> {
    let system = system_directory()?;
    Path::new(&system)
        .parent()
        .filter(|p| p.is_absolute())
        .map(Path::to_owned)
        .ok_or_else(|| io::Error::from_raw_os_error(3))
}

fn layout() -> Option<Layout> {
    static CURRENT: OnceLock<Option<Layout>> = OnceLock::new();
    *CURRENT.get_or_init(|| {
        let root = windows_dir().ok()?;
        let exe = std::env::current_exe().ok()?;
        Layout::identify(BUILD, &root, &exe)
    })
}

/// For the RunOnce consent entry point, require the *running image* to be
/// installed. The fallback used to draw icons is never used to elevate.
pub(super) fn installed_shell() -> io::Result<PathBuf> {
    let installed = layout().ok_or_else(|| io::Error::from_raw_os_error(5))?;
    Ok(windows_dir()?.join(installed.image()))
}

pub(super) fn is_installed() -> bool {
    layout().is_some()
}

pub(super) fn coexisting() -> bool {
    layout() == Some(Layout::Coexisting)
}

pub(super) fn native_desktop() -> bool {
    BUILD == "29716" && layout() == Some(Layout::Original) && !super::is_safe_mode()
}

/// Only a legacy, side-by-side installation can delegate Start. 29716
/// owns the Start surface even if servicing has staged a Microsoft package.
/// A staged executable alone is never a shortcut owner.
pub(super) fn has_inbox_start() -> bool {
    BUILD != "29716" && coexisting()
        && windows_dir().is_ok_and(|root| {
            local_file(&root.join(
                r"SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe",
            ))
        })
}

pub(super) fn shell_at(root: &Path) -> PathBuf {
    root.join(layout().unwrap_or(Layout::Original).image())
}

pub(super) fn shell_icon() -> String {
    windows_dir()
        .map(|root| shell_at(&root).to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Only a known shell runner and an independently validated single AppsFolder
/// argument denote a packaged shortcut. Ignore similarly named user programs.
pub(super) fn shortcut_runner(path: &Path) -> bool {
    if path.as_os_str().eq_ignore_ascii_case("explorer.exe") {
        return true;
    }
    windows_dir().is_ok_and(|root| Layout::identify(BUILD, &root, path).is_some())
}

pub(super) fn local_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.is_file() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0)
}

// Read the version resource as data only. It is compatibility metadata, not an
// authentication token. The trusted path comes from GetSystemDirectoryW.
fn version_value<'a>(data: &'a [u8], key: &str, text: bool) -> Option<&'a [u8]> {
    let query = wide(key);
    let mut ptr = std::ptr::null_mut();
    let mut count = 0;
    // SAFETY: data contains the resource returned by GetFileVersionInfoW. The
    // query is NUL terminated. Validate the returned range before reading it.
    if !unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            PCWSTR(query.as_ptr()),
            &raw mut ptr,
            &raw mut count,
        )
    }
    .as_bool()
        || ptr.is_null()
        || count == 0
    {
        return None;
    }
    let offset = ptr.addr().checked_sub(data.as_ptr().addr())?;
    let bytes = (count as usize).checked_mul(if text { 2 } else { 1 })?;
    data.get(offset..offset.checked_add(bytes)?)
}

pub(super) fn argus_identity(path: &Path, image: &str) -> Option<()> {
    let name = wide(path.to_str()?);
    let pc = PCWSTR(name.as_ptr());
    let mut kind = 0;
    // SAFETY: pc and kind live through the call. 6 is SCS_64BIT_BINARY.
    unsafe { GetBinaryTypeW(pc, &raw mut kind) }.ok()?;
    if kind != 6 {
        return None;
    }
    // SAFETY: pc refers to a NUL-terminated UTF-16 file name.
    let n = unsafe { GetFileVersionInfoSizeW(pc, None) };
    if !(1..=4 * 1024 * 1024).contains(&n) {
        return None;
    }
    let mut data = vec![0u8; n as usize];
    // SAFETY: data has exactly the capacity the API requested.
    unsafe { GetFileVersionInfoW(pc, None, n, data.as_mut_ptr().cast()) }.ok()?;
    let root = version_value(&data, r"\", false)?;
    if root.len() < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: all fields are 32-bit values. Size is checked, alignment is
    // deliberately not assumed for the byte buffer.
    let v = unsafe { root.as_ptr().cast::<VS_FIXEDFILEINFO>().read_unaligned() };
    if v.dwSignature != 0xfeef04bd
        || v.dwFileType != 1
        || v.dwFileVersionMS != 10 << 16
        || v.dwFileVersionLS != release_version(BUILD)?
        || v.dwProductVersionMS != v.dwFileVersionMS
        || v.dwProductVersionLS != v.dwFileVersionLS
    {
        return None;
    }
    let lang = version_value(&data, r"\VarFileInfo\Translation", false)?.get(..4)?;
    let block = format!(
        "{:04X}{:04X}",
        u16::from_le_bytes([lang[0], lang[1]]),
        u16::from_le_bytes([lang[2], lang[3]])
    );
    for (key, expected) in [
        ("ProductName", "Argus"),
        ("InternalName", image),
        ("OriginalFilename", image),
    ] {
        let field = version_value(&data, &format!(r"\StringFileInfo\{block}\{key}"), true)?;
        let words: Vec<_> = field
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        if !String::from_utf16(&words)
            .ok()?
            .trim_end_matches('\0')
            .eq_ignore_ascii_case(expected)
        {
            return None;
        }
    }
    Some(())
}

fn choose_manager(system: &Path, use_argus: bool, verified: impl FnOnce(&Path) -> bool) -> PathBuf {
    if use_argus {
        let candidate = system.join("Argus.exe");
        if verified(&candidate) {
            return candidate;
        }
    }
    system.join("Taskmgr.exe")
}

fn manager() -> io::Result<PathBuf> {
    let system = system_directory()?;
    let path = choose_manager(Path::new(&system), coexisting(), |p| {
        local_file(p) && argus_identity(p, "argus.exe").is_some()
    });
    if !local_file(&path) {
        return Err(io::Error::from_raw_os_error(2));
    }
    // The system command must keep working if servicing has restored the
    // native program. Record that regression without labelling it as Argus.
    if BUILD == "29716"
        && path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("Taskmgr.exe"))
        && argus_identity(&path, "Taskmgr.exe").is_none()
    {
        log::warn!(
            "s2c-manager: {} is not the expected in-place Argus build",
            path.display()
        );
    }
    Ok(path)
}

pub(super) fn manager_icon() -> Option<String> {
    manager().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Comparison of built-in search entries needs a verified in-place product.
/// The ordinary launch path intentionally tolerates a serviced system image.
pub(super) fn verified_manager_icon() -> Option<String> {
    if !native_desktop() {
        return None;
    }
    let path = PathBuf::from(system_directory().ok()?).join("Taskmgr.exe");
    if !local_file(&path) {
        return None;
    }
    argus_identity(&path, "Taskmgr.exe")?;
    path.to_str().map(str::to_owned)
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ManagerSource {
    Start,
    WinX,
    Taskbar,
}

impl ManagerSource {
    fn arguments(self, build: &str, path: &Path) -> &'static str {
        if build != "29716"
            || !path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("Taskmgr.exe"))
        {
            return "";
        }
        match self {
            Self::Start => "",
            Self::WinX => "/0",
            Self::Taskbar => "/4",
        }
    }
}

pub(super) fn open_manager() {
    open_manager_for(ManagerSource::Start);
}

pub(super) fn open_manager_for(source: ManagerSource) {
    // Always re-read the target at selection time, even if Start was built
    // before a package update. Never intercept the OS Ctrl+Shift+Esc path.
    super::taskbar_pins::spawn_com_task("s2c-manager", move || match manager() {
        Ok(path) => {
            let args = source.arguments(BUILD, &path);
            log::info!("s2c-manager: image={} source={source:?} args={args}", path.display());
            super::ffi::shell_launch(&path.to_string_lossy(), args);
        }
        Err(e) => log::error!("s2c-manager: no eligible system image: {e}"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_place_manager_keeps_native_user_entry_arguments() {
        let path = Path::new(r"D:\Windows\System32\Taskmgr.exe");
        assert_eq!(ManagerSource::WinX.arguments("29716", path), "/0");
        assert_eq!(ManagerSource::Taskbar.arguments("29716", path), "/4");
        assert_eq!(ManagerSource::Start.arguments("29716", path), "");
        assert_eq!(ManagerSource::Taskbar.arguments("other", path), "");
        assert_eq!(
            ManagerSource::WinX.arguments("29716", Path::new(r"D:\Windows\Argus.exe")),
            ""
        );
    }

    #[test]
    fn exact_shell_location_distinguishes_both_layouts() {
        let root = Path::new(r"D:\Windows");
        for build in ["29716", "26100"] {
            assert_eq!(
                Layout::identify(build, root, Path::new(r"d:\WINDOWS\Explorer.Exe")),
                Some(Layout::Original)
            );
            assert_eq!(
                Layout::identify(build, root, &root.join("arke.exe")),
                Some(Layout::Coexisting)
            );
            for invalid in [
                r"Arke.exe",
                r"D:\Arke.exe",
                r"D:\Windows\Arke.exe.bak",
                r"C:\Windows\Arke.exe",
                r"D:\Windows\System32\Arke.exe",
                r"D:\Windows\..\Windows\Arke.exe",
                r"D:\Users\explorer.exe",
            ] {
                assert_eq!(Layout::identify(build, root, Path::new(invalid)), None);
            }
        }
        for unrecognized in ["", "26100.1", "29716.1001", "26099", "29717"] {
            assert_eq!(
                Layout::identify(unrecognized, root, &root.join("Arke.exe")),
                None
            );
            assert_eq!(
                Layout::identify(unrecognized, root, &root.join("explorer.exe")),
                None
            );
        }
        assert!(!is_installed());
        assert!(installed_shell().is_err());
    }

    #[test]
    fn only_a_verified_manager_can_replace_the_legacy_entry() {
        let system = Path::new(r"E:\Windows\System32");
        let taskmgr = system.join("Taskmgr.exe");
        let argus = system.join("Argus.exe");
        assert_eq!(
            choose_manager(system, false, |_| panic!("legacy must never probe Argus")),
            taskmgr
        );
        assert_eq!(
            choose_manager(system, true, |p| {
                assert_eq!(p, argus);
                false
            }),
            taskmgr
        );
        assert_eq!(choose_manager(system, true, |p| p == argus), argus);
    }

    #[test]
    fn app_links_accept_only_known_runners() {
        let root = windows_dir().unwrap();
        assert!(shortcut_runner(Path::new("Explorer.EXE")));
        assert!(shortcut_runner(&root.join("explorer.exe")));
        assert!(shortcut_runner(&root.join("Arke.exe")));
        assert!(!shortcut_runner(&root.join("Subdir").join("Arke.exe")));
        assert!(!shortcut_runner(Path::new("Arke.exe")));
        assert!(argus_identity(&std::env::current_exe().unwrap(), "argus.exe").is_none());
    }

    #[test]
    #[ignore = "requires both independent, external Argus PE fixtures"]
    fn validate_release_metadata_without_loading_or_running_the_application() {
        let dir = PathBuf::from(std::env::var_os("S2C_QA_ARGUS").unwrap());
        for build in ["26100", "29716"] {
            let exe = dir.join(build).join("argus.exe");
            assert!(local_file(&exe));
            assert_eq!(argus_identity(&exe, "argus.exe").is_some(), build == BUILD);
            assert!(argus_identity(&exe, "Taskmgr.exe").is_none());
        }
    }
}
