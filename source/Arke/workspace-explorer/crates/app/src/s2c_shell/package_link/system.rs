//! Comparison identities for observed system shortcuts. The shortcut itself
//! is still the launch command. Never infer identity from its filename or title.
//! See MS-SHLLINK 2.1, 2.2, 2.4, 2.5.7 and MS-PROPSTORE 2.2.
//! Restrict this parser to a single root PIDL and a matching AppUserModel.ID.
use super::{APP_MODEL, HEADER, SHELL_LINK, dword, string, word};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, Prefix};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::s2c_shell) enum SystemItem {
    Explorer,
    Control,
    Run,
}

impl SystemItem {
    fn for_clsid(bytes: &[u8]) -> Option<(Self, &'static str)> {
        match bytes {
            // {52205fd8-5dfb-447d-801a-d0b52f2e83e1}
            b"\xd8\x5f\x20\x52\xfb\x5d\x7d\x44\x80\x1a\xd0\xb5\x2f\x2e\x83\xe1" => {
                Some((Self::Explorer, "Microsoft.Windows.Explorer"))
            }
            // {5399e694-6ce5-4d6c-8fce-1d8870fdcba0}
            b"\x94\xe6\x99\x53\xe5\x6c\x6c\x4d\x8f\xce\x1d\x88\x70\xfd\xcb\xa0" => {
                Some((Self::Control, "Microsoft.Windows.ControlPanel"))
            }
            // {2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}
            b"\xf3\xa1\x59\x25\xd7\x21\xd4\x11\xbd\xaf\x00\xc0\x4f\x60\xb9\xf0" => {
                Some((Self::Run, "Microsoft.Windows.Shell.RunDialog"))
            }
            _ => None,
        }
    }

    pub(in crate::s2c_shell) fn read(path: &Path) -> Option<Self> {
        let Component::Prefix(prefix) = path.components().next()? else {
            return None;
        };
        if !matches!(prefix.kind(), Prefix::Disk(_))
            || !path.has_root()
            || !path.extension()?.eq_ignore_ascii_case("lnk")
        {
            return None;
        }
        let metadata = path.symlink_metadata().ok()?;
        if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 || metadata.len() > 8192 {
            return None;
        }
        Self::decode(&super::read_bytes(path)?)
    }

    pub(in crate::s2c_shell) fn decode(data: &[u8]) -> Option<Self> {
        // Exactly HasLinkTargetIDList, HasName, HasIconLocation, IsUnicode,
        // ForceNoLinkInfo. No command-line args, alternate target or children.
        if data.len() > 8192
            || dword(data, 0)? != HEADER
            || data.get(4..20)? != SHELL_LINK
            || dword(data, 20)? != 0x1c5
            || word(data, HEADER)? != 22
            || data.get(78..82)? != [20, 0, 0x1f, 0x80]
            || data.get(98..100)? != [0, 0]
        {
            return None;
        }
        let (item, expected) = Self::for_clsid(data.get(82..98)?)?;
        let mut tail = data.get(100..)?;
        for _ in 0..2 {
            // Display and icon resources are never resolved.
            let count = word(tail, 0)?;
            if !(1..=1024).contains(&count) {
                return None;
            }
            tail = tail.get(2 + count * 2..)?;
        }
        if dword(tail, 0)? != tail.len().checked_sub(4)?
            || dword(tail, 4)? != 0xa000_0009
            || !tail.ends_with(&[0; 8])
        {
            return None;
        }
        let mut stores = tail.get(8..tail.len().checked_sub(8)?)?;
        let mut actual = None;
        while !stores.is_empty() {
            let (store, rest) = stores.split_at_checked(dword(stores, 0)?)?;
            if store.len() < 28 || store.get(4..8)? != b"1SPS" || !store.ends_with(&[0; 4]) {
                return None;
            }
            stores = rest;
            if store.get(8..24)? != APP_MODEL {
                continue;
            }
            if actual.is_some() {
                return None;
            }
            let mut values = store.get(24..store.len() - 4)?;
            while !values.is_empty() {
                let (value, next) = values.split_at_checked(dword(values, 0)?)?;
                if value.len() < 13 {
                    return None;
                }
                match dword(value, 4)? {
                    5 if actual.is_none() => actual = Some(string(value)?),
                    18 => (), // non-launch metadata
                    _ => return None,
                }
                values = next;
            }
            actual.as_ref()?;
        }
        (actual.as_deref() == Some(expected)).then_some(item)
    }
}
