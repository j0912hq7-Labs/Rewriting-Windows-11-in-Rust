//! Reading the registry for the open-with code. Nothing here writes.

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_EXPAND_SZ, REG_SZ, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::s2c_shell::ffi::wide;

/// An open key, closed on drop.
pub(in crate::s2c_shell) struct Key(HKEY);

impl Key {
    /// Takes over `key`, which this code opened and nothing else closes.
    pub(in crate::s2c_shell) const fn own(key: HKEY) -> Self {
        Self(key)
    }

    pub(in crate::s2c_shell) const fn raw(&self) -> HKEY {
        self.0
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: a key this code opened, closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Opens `sub` for reading; `None` when it isn't there or can't be read.
pub(in crate::s2c_shell) fn open(root: HKEY, sub: &str) -> Option<Key> {
    let sub = wide(sub);
    let mut key = HKEY::default();
    // SAFETY: `sub` outlives the call; `key` is a valid out pointer.
    let rc = unsafe { RegOpenKeyExW(root, PCWSTR(sub.as_ptr()), None, KEY_READ, &raw mut key) };
    (rc == ERROR_SUCCESS).then_some(Key(key))
}

/// A string value (`None` names the default one); `None` when it is missing, empty or no string.
pub(in crate::s2c_shell) fn string(root: HKEY, sub: &str, name: Option<&str>) -> Option<String> {
    let sub = wide(sub);
    let name = name.map(wide);
    let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let kinds = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let mut size = 0u32;
    // SAFETY: only asks for the size; the strings outlive the call.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub.as_ptr()),
            name,
            kinds,
            None,
            None,
            Some(&raw mut size),
        )
    };
    if rc != ERROR_SUCCESS || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: `buf` holds `bytes` bytes; the strings outlive the call.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub.as_ptr()),
            name,
            kinds,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&raw mut bytes),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..len]);
    (!text.trim().is_empty()).then_some(text)
}

/// A key's values: each name with its text (empty for a value that is no string).
pub(in crate::s2c_shell) fn values(root: HKEY, sub: &str) -> Vec<(String, String)> {
    let Some(key) = open(root, sub) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // Value names are at most 16,383 characters; what is listed here is far shorter.
    let mut name = vec![0u16; 16_384];
    let mut data = vec![0u8; 4096];
    for index in 0..2048u32 {
        let mut name_len = name.len() as u32;
        let mut data_len = data.len() as u32;
        let mut kind = 0u32;
        // SAFETY: the buffers and their lengths are ours and match.
        let rc = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &raw mut name_len,
                None,
                Some(&raw mut kind),
                Some(data.as_mut_ptr()),
                Some(&raw mut data_len),
            )
        };
        // Something large (an icon, a block of settings) between the texts: none of ours.
        if rc == ERROR_MORE_DATA {
            continue;
        }
        if rc != ERROR_SUCCESS {
            break;
        }
        let text = if kind == REG_SZ.0 || kind == REG_EXPAND_SZ.0 {
            let units: Vec<u16> = data[..data_len as usize]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&c| c != 0)
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            String::new()
        };
        out.push((String::from_utf16_lossy(&name[..name_len as usize]), text));
    }
    out
}

/// When `sub` was last written, as a `FILETIME`; `None` when it isn't there.
pub(in crate::s2c_shell) fn written(root: HKEY, sub: &str) -> Option<u64> {
    let key = open(root, sub)?;
    let mut time = FILETIME::default();
    // SAFETY: only the time is asked for, into our own variable.
    let rc = unsafe {
        RegQueryInfoKeyW(
            key.0,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&raw mut time),
        )
    };
    (rc == ERROR_SUCCESS)
        .then(|| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime))
}

/// A key of its own for a test, under `HKCU\Software\S2C-SV09-Test-<pid>`, deleted on drop.
#[cfg(test)]
pub(in crate::s2c_shell) struct TestKey(String);

#[cfg(test)]
impl TestKey {
    const PARENT: &str = r"Software\S2C-SV09-Test";

    /// `name` tells the tests of one process apart.
    pub(in crate::s2c_shell) fn new(name: &str) -> Self {
        let key = Self(format!("{}-{}\\{name}", Self::PARENT, std::process::id()));
        key.delete();
        key
    }

    /// A path below the key, for `HKEY_CURRENT_USER`.
    pub(in crate::s2c_shell) fn path(&self, sub: &str) -> String {
        format!("{}\\{sub}", self.0)
    }

    /// Writes a string value (`None` names the default one), with the keys above it.
    pub(in crate::s2c_shell) fn set(&self, sub: &str, name: Option<&str>, value: &str) {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegSetKeyValueW};
        let path = wide(&self.path(sub));
        let name = name.map(wide);
        let value = wide(value);
        // SAFETY: the strings outlive the call; the size is the value's own, in bytes.
        let rc = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())),
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                (value.len() * 2) as u32,
            )
        };
        assert_eq!(rc, ERROR_SUCCESS, "can't write the test's own key");
    }

    /// Deletes `sub` with everything below it.
    pub(in crate::s2c_shell) fn remove(&self, sub: &str) {
        delete_tree(&self.path(sub));
    }

    fn delete(&self) {
        delete_tree(&self.0);
    }
}

#[cfg(test)]
impl Drop for TestKey {
    fn drop(&mut self) {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyW};
        self.delete();
        // The parent goes with the last test: a key that still has others below it stays.
        let parent = wide(&format!("{}-{}", Self::PARENT, std::process::id()));
        // SAFETY: the test's own key; the string outlives the call.
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(parent.as_ptr())) };
    }
}

#[cfg(test)]
fn delete_tree(path: &str) {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    assert!(
        path.starts_with(TestKey::PARENT),
        "only the test's own keys"
    );
    let path = wide(path);
    // SAFETY: a key made by a test; the string outlives the call.
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr())) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    #[test]
    fn strings_values_and_times_are_read() {
        let key = TestKey::new("registry_reads");
        assert!(string(HKEY_CURRENT_USER, &key.path("a"), None).is_none());
        assert!(written(HKEY_CURRENT_USER, &key.path("a")).is_none());
        key.set("a", None, "default");
        key.set("a", Some("名称"), "值");
        key.set("a", Some("empty"), "");
        // Longer than one read of the list takes: it is passed over, not the end of the list.
        key.set("a", Some("large"), &"x".repeat(5000));
        key.set("a", Some("z"), "last");
        let at = key.path("a");
        assert_eq!(
            string(HKEY_CURRENT_USER, &at, None).as_deref(),
            Some("default")
        );
        assert_eq!(
            string(HKEY_CURRENT_USER, &at, Some("名称")).as_deref(),
            Some("值")
        );
        assert!(string(HKEY_CURRENT_USER, &at, Some("empty")).is_none());
        assert_eq!(
            string(HKEY_CURRENT_USER, &at, Some("large")).map(|v| v.len()),
            Some(5000)
        );
        let listed = values(HKEY_CURRENT_USER, &at);
        assert!(listed.contains(&("名称".to_owned(), "值".to_owned())));
        assert!(listed.contains(&("z".to_owned(), "last".to_owned())));
        assert!(written(HKEY_CURRENT_USER, &at).is_some_and(|t| t > 0));
        key.remove("a");
        assert!(string(HKEY_CURRENT_USER, &at, None).is_none());
    }
}
