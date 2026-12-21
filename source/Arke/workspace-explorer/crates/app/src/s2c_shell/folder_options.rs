//! User-scoped File Explorer Options. The running GPUI process owns its settings
//! file. Pass a masked delta through its same-user pipe instead of replacing any
//! in-memory navigation history with an old copy of the file.
//!
//! Canonical control-panel name:
//! https://learn.microsoft.com/windows/win32/shell/controlpanel-canonical-names
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use super::ffi;
use crate::instance::{self, Request, SendOutcome};
use crate::settings::Settings;

pub(super) const FLAG: &str = "--s2c-folder-options";
const CLSID: &str = "{6DFD7C5C-2451-11D3-A299-00C04F8EF6AF}";
const ADVANCED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
pub(super) const KEYS: [&str; 9] = [
    "single_click",
    "double_click_up",
    "remember_folder_views",
    "show_hidden",
    "show_extensions",
    "show_protected",
    "global_search",
    "search_history",
    "search_skip_build_dirs",
];
const SHELL_KEYS: [&str; 3] = ["Hidden", "HideFileExt", "ShowSuperHidden"];
pub(super) const VIEW_CHANGE: usize = 0x5332_6346;
const VIEW_MASK: u16 = 0b111 << 3;
const VALID_MASK: u16 = (1 << KEYS.len()) - 1;

pub(super) fn page(args: &[String]) -> Option<usize> {
    match args {
        [_, flag]
            if flag.eq_ignore_ascii_case(FLAG)
                || flag.eq_ignore_ascii_case("Microsoft.FolderOptions")
                || flag.eq_ignore_ascii_case(&format!("shell:::{CLSID}"))
                || flag.eq_ignore_ascii_case(&format!("::{CLSID}")) =>
        {
            Some(0)
        }
        [_, flag, value] if flag.eq_ignore_ascii_case(FLAG) => {
            match value.to_ascii_lowercase().as_str() {
                "0" | "general" => Some(0),
                "1" | "view" => Some(1),
                "2" | "search" => Some(2),
                _ => None,
            }
        }
        [_, name, app]
            if name.eq_ignore_ascii_case("/name")
                && app.eq_ignore_ascii_case("Microsoft.FolderOptions") =>
        {
            Some(0)
        }
        _ => None,
    }
}

pub(super) fn defaults() -> u16 {
    let s = Settings::default();
    let fields = [
        s.single_click,
        s.double_click_up,
        s.remember_folder_views,
        s.show_hidden,
        s.show_extensions,
        s.show_protected,
        s.global_search,
        s.search_history,
        s.search_skip_build_dirs,
    ];
    fields
        .iter()
        .enumerate()
        .fold(0, |v, (i, on)| v | (u16::from(*on) << i))
}

pub(crate) fn update_settings(s: &mut Settings, mask: u16, values: u16) {
    let fields = [
        &mut s.single_click,
        &mut s.double_click_up,
        &mut s.remember_folder_views,
        &mut s.show_hidden,
        &mut s.show_extensions,
        &mut s.show_protected,
        &mut s.global_search,
        &mut s.search_history,
        &mut s.search_skip_build_dirs,
    ];
    for (index, field) in fields.into_iter().enumerate() {
        if mask & (1 << index) != 0 {
            *field = values & (1 << index) != 0;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct View {
    hidden: bool,
    extensions: bool,
    protected: bool,
}

impl View {
    pub(super) fn current() -> Self {
        let read = |key| ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, ADVANCED, key);
        Self {
            hidden: read("Hidden") == Some(1),
            extensions: read("HideFileExt").unwrap_or(0) == 0,
            protected: read("ShowSuperHidden") == Some(1),
        }
    }

    pub(super) fn show_dot_files(self) -> bool {
        self.hidden
    }

    pub(super) fn visible(self, attributes: u32) -> bool {
        let is_hidden = attributes & 2 != 0;
        let is_system = attributes & 4 != 0;
        !is_hidden || (self.hidden && (!is_system || self.protected))
    }

    pub(super) fn label(self, path: &Path, is_dir: bool, name: String) -> String {
        if is_dir {
            return name;
        }
        let link = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk") || ext.eq_ignore_ascii_case("url"));
        let Some(stem) = path.file_stem() else {
            return name;
        };
        if link || !self.extensions {
            if path.file_name().is_some_and(|n| n == name.as_str()) {
                return stem.to_string_lossy().into_owned();
            }
        } else if name == stem.to_string_lossy()
            && let Some(full) = path.file_name()
        {
            return full.to_string_lossy().into_owned();
        }
        name
    }
}

fn settings_path() -> io::Result<PathBuf> {
    crate::settings::default_path().ok_or_else(|| io::Error::from_raw_os_error(3))
}

fn read_json(path: &Path) -> io::Result<serde_json::Value> {
    let bytes = match std::fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(serde_json::json!({})),
        Err(e) => return Err(e),
    };
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
    let root: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if !root.is_object() {
        return Err(io::Error::from_raw_os_error(13));
    }
    Ok(root)
}

pub(super) fn read() -> io::Result<u16> {
    let file = read_json(&settings_path()?)?;
    let mut options = defaults();
    for (i, key) in KEYS.iter().enumerate() {
        if let Some(on) = file.get(key).and_then(serde_json::Value::as_bool) {
            options = (options & !(1 << i)) | (u16::from(on) << i);
        }
    }
    Ok(inherit_view_bits(options, &file, user_view))
}

fn user_view(key: &str) -> Option<u32> {
    ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, ADVANCED, key)
}

// Use a registry value only when the user does not already have an Arke
// override. Initializing a JSON file must not silently reset an inherited
// display preference. Neither this path nor the dialog's read writes HKCU.
fn inherit_view_bits(
    mut bits: u16,
    file: &serde_json::Value,
    read: impl Fn(&str) -> Option<u32>,
) -> u16 {
    for (i, key) in SHELL_KEYS.iter().enumerate() {
        let index = i + 3;
        if file.get(KEYS[index]).is_some() {
            continue;
        }
        let Some(value) = read(key) else {
            continue;
        };
        let on = match (i, value) {
            (0 | 2, 1) | (1, 0) => true,
            (0, 2) | (1, 1) | (2, 0) => false,
            _ => continue,
        };
        bits = (bits & !(1 << index)) | (u16::from(on) << index);
    }
    bits
}

pub(crate) fn inherit_missing_view(s: &mut Settings, original: &[u8]) {
    let bytes = original
        .strip_prefix(&[0xef, 0xbb, 0xbf])
        .unwrap_or(original);
    let Ok(file) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return;
    };
    let current = (u16::from(s.show_hidden) << 3)
        | (u16::from(s.show_extensions) << 4)
        | (u16::from(s.show_protected) << 5);
    update_settings(s, VIEW_MASK, inherit_view_bits(current, &file, user_view));
}

fn patch_file(path: &Path, mask: u16, bits: u16) -> io::Result<()> {
    if mask == 0 || mask & !VALID_MASK != 0 || bits & !VALID_MASK != 0 {
        return Err(io::Error::from_raw_os_error(87));
    }
    let mut root = read_json(path)?;
    for (i, key) in KEYS.iter().enumerate() {
        if mask & (1 << i) != 0 {
            root[*key] = serde_json::Value::Bool(bits & (1 << i) != 0);
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let data = serde_json::to_vec_pretty(&root).map_err(io::Error::other)?;
    let tmp = path.with_extension(format!("folder-options-{}.tmp", std::process::id()));
    arke_core::fs::replace_file(path, &tmp, data)
}

pub(crate) fn save_offline(mask: u16, bits: u16) -> io::Result<()> {
    patch_file(&settings_path()?, mask, bits)
}

fn write_view(name: &str, value: Option<u32>) -> io::Result<()> {
    let sub = ffi::wide(ADVANCED);
    let name = ffi::wide(name);
    let mut h = null_mut();
    // SAFETY: a fixed HKCU subkey and an output HKEY. No machine-wide writes.
    let rc = unsafe {
        ffi::RegCreateKeyExW(
            ffi::HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            null(),
            0,
            0x0002,
            null(),
            &mut h,
            null_mut(),
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    let rc = if let Some(dword) = value {
        // SAFETY: writable handle, validated value name, one native DWORD.
        unsafe {
            ffi::RegSetValueExW(
                h,
                name.as_ptr(),
                0,
                ffi::REG_DWORD,
                (&raw const dword).cast(),
                4,
            )
        }
    } else {
        // SAFETY: rollback only the change introduced by this operation.
        unsafe { ffi::RegDeleteValueW(h, name.as_ptr()) }
    };
    // SAFETY: exactly one successful RegCreateKeyExW on this thread.
    unsafe {
        ffi::RegCloseKey(h);
    }
    if rc == 0 || (value.is_none() && rc == 2) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(rc))
    }
}

fn home_view_value(i: usize, enabled: bool) -> u32 {
    match i {
        0 => {
            if enabled {
                1
            } else {
                2
            }
        }
        1 => u32::from(!enabled),
        _ => u32::from(enabled),
    }
}

fn verify_settings(mask: u16, desired: u16) -> io::Result<()> {
    // The resident replies on accepting the delta and coalesces writes for
    // 500 ms. This poll is on the dialog worker, never a shell/UI thread.
    let path = settings_path()?;
    let started = std::time::Instant::now();
    loop {
        let json = read_json(&path)?;
        if KEYS.iter().enumerate().all(|(i, key)| {
            mask & (1 << i) == 0
                || json.get(key).and_then(serde_json::Value::as_bool)
                    == Some(desired & (1 << i) != 0)
        }) {
            return Ok(());
        }
        if started.elapsed() >= std::time::Duration::from_secs(5) {
            return Err(io::Error::from_raw_os_error(1460));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

pub(super) fn apply(before: u16, after: u16) -> io::Result<()> {
    let mask = before ^ after;
    if mask == 0 {
        return Ok(());
    }
    if (before | after) & !VALID_MASK != 0 {
        return Err(io::Error::from_raw_os_error(87));
    }
    let mut changed = Vec::new();
    let result = (|| {
        for (i, &name) in SHELL_KEYS.iter().enumerate() {
            let bit = 1 << (i + 3);
            if mask & bit == 0 {
                continue;
            }
            let old = ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, ADVANCED, name);
            let desired = home_view_value(i, after & bit != 0);
            if old != Some(desired) {
                write_view(name, Some(desired))?;
                changed.push((name, old, desired));
                if ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, ADVANCED, name) != Some(desired) {
                    return Err(io::Error::from_raw_os_error(29));
                }
            }
        }
        match instance::send(
            &Request::FolderOptions {
                mask,
                values: after,
            },
            instance::OPEN_TIMEOUT,
        ) {
            SendOutcome::Delivered => verify_settings(mask, after),
            SendOutcome::NoServer => {
                save_offline(mask, after)?;
                verify_settings(mask, after)
            }
            SendOutcome::Failed => Err(io::Error::from_raw_os_error(1460)),
        }
    })();
    if let Err(err) = result {
        for (name, old, desired) in changed.into_iter().rev() {
            if ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, ADVANCED, name) == Some(desired)
                && let Err(undo) = write_view(name, old)
            {
                log::error!("s2c-options: rollback {name}: {undo}");
            }
        }
        return Err(err);
    }
    if mask & VIEW_MASK != 0 {
        // SAFETY: only an invalidation code, no borrowed pointers pass between processes.
        let mut ignored = 0usize;
        unsafe {
            ffi::SendMessageTimeoutW(
                ffi::HWND_BROADCAST,
                ffi::WM_SETTINGCHANGE,
                VIEW_CHANGE,
                0,
                ffi::SMTO_ABORTIFHUNG,
                150,
                &mut ignored,
            );
        }
        super::desktop_shortcut::post_desktop_refresh();
    }
    log::info!("s2c-options: applied fields mask={mask:#x} values={after:#x}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_explicit_and_never_capture_a_real_folder() {
        for (arg, page_no) in [("general", 0), ("view", 1), ("search", 2)] {
            assert_eq!(
                page(&["explorer.exe".into(), FLAG.into(), arg.into()]),
                Some(page_no)
            );
        }
        assert_eq!(
            page(&["explorer.exe".into(), format!("shell:::{CLSID}")]),
            Some(0)
        );
        assert_eq!(
            page(&["explorer.exe".into(), r"C:\Microsoft.FolderOptions".into()]),
            None
        );
        assert_eq!(
            page(&["explorer.exe".into(), FLAG.into(), "--apply".into()]),
            None
        );
    }

    #[test]
    fn masked_delta_preserves_unknown_data_and_unrelated_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, br#"{"future":{"x":123},"show_extensions":true}"#).unwrap();
        patch_file(&path, 8, 8).unwrap();
        let root = read_json(&path).unwrap();
        assert_eq!(root["future"]["x"], 123);
        assert_eq!(root["show_hidden"], true);
        assert_eq!(root["show_extensions"], true);
        let mut s = Settings::default();
        let old = s.search_history;
        update_settings(&mut s, 8, 8);
        assert!(s.show_hidden);
        assert_eq!(s.search_history, old);
        std::fs::write(&path, b"broken").unwrap();
        assert!(patch_file(&path, 8, 8).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"broken");
    }

    #[test]
    fn inherited_view_settings_are_consistent_and_preserve_explicit_choices() {
        let read = |key: &str| match key {
            "Hidden" | "HideFileExt" | "ShowSuperHidden" => Some(1),
            _ => None,
        };
        let missing = serde_json::json!({});
        let seed = 0b010 << 3;
        assert_eq!(inherit_view_bits(seed, &missing, read), 0b101 << 3);
        assert_eq!(inherit_view_bits(seed, &missing, |_| Some(99)), seed);
        assert_eq!(inherit_view_bits(seed, &missing, |_| None), seed);
        let explicit =
            serde_json::json!({"show_hidden":false,"show_extensions":true,"show_protected":false});
        assert_eq!(inherit_view_bits(seed, &explicit, read), seed);
        let some = serde_json::json!({"show_hidden":false});
        assert_eq!(inherit_view_bits(seed, &some, read), 0b100 << 3);
    }
    #[test]
    fn every_view_option_is_persisted_even_at_its_default() {
        for desired in [defaults(), 0, VALID_MASK] {
            let mut settings = Settings::default();
            update_settings(&mut settings, VALID_MASK, desired);
            let value = serde_json::to_value(settings).unwrap();
            for (i, key) in KEYS.iter().enumerate() {
                assert_eq!(
                    value[*key].as_bool(),
                    Some(desired & (1 << i) != 0),
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn hidden_and_protected_modes_and_extension_names_are_independent() {
        let mut view = View {
            hidden: false,
            extensions: false,
            protected: false,
        };
        assert!(!view.visible(2));
        assert!(view.visible(32));
        view.hidden = true;
        assert!(view.visible(2));
        assert!(!view.visible(6));
        view.protected = true;
        assert!(view.visible(6));
        assert_eq!(
            view.label(Path::new("test.txt"), false, "test.txt".into()),
            "test"
        );
        view.extensions = true;
        assert_eq!(
            view.label(Path::new("test.txt"), false, "test".into()),
            "test.txt"
        );
        assert_eq!(
            view.label(Path::new("test.lnk"), false, "test.lnk".into()),
            "test"
        );
        assert_eq!(home_view_value(1, true), 0);
        assert_eq!(home_view_value(0, false), 2);
    }
}
