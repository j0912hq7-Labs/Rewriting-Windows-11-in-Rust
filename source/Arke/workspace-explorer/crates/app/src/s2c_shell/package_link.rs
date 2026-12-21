//! Recover an old S2C AppsFolder pin after the package disappeared. Its
//! virtual namespace item may no longer bind, but the link still contains
//! a complete serialized AppUserModel.ID. Handle only the observed two-item
//! AppsFolder layout. Unknown layouts go to ordinary shell-link resolution.
//! This reader never invokes, resolves, loads or modifies a shortcut.
use std::io::Read;
use std::path::Path;
mod system;
pub(super) use system::SystemItem;

const SHELL_LINK: &[u8; 16] = &[1, 20, 2, 0, 0, 0, 0, 0, 192, 0, 0, 0, 0, 0, 0, 70];
const APPS_FOLDER: &[u8; 16] = &[
    0x9b, 0xd4, 0x34, 0x42, 0x45, 0x02, 0xf3, 0x4d, 0xb7, 0x80, 0x38, 0x93, 0x94, 0x34, 0x56, 0xe1,
];
const APP_MODEL: &[u8; 16] = &[
    0x55, 0x28, 0x4c, 0x9f, 0x79, 0x9f, 0x39, 0x4b, 0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3,
];
const HEADER: usize = 76;
const LIMIT: usize = HEADER + 2 + u16::MAX as usize + 4 + 512;

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_le_bytes(data.get(offset..offset.checked_add(2)?)?.try_into().ok()?) as usize)
}

fn dword(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(offset..offset.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// MS-PROPSTORE integer property. Accept a single bounded VT_LPWSTR
/// including its terminator, with no embedded NUL or command text.
fn string(value: &[u8]) -> Option<String> {
    if value.get(8..13)? != [0, 31, 0, 0, 0] {
        return None;
    }
    let count = dword(value, 13)?;
    if !(2..=131).contains(&count) {
        return None;
    }
    // MS-OLEPS 2.7 counts the terminal UTF-16 NUL, but excludes any
    // zero padding to a four-byte boundary. It is not a second terminator.
    // https://learn.microsoft.com/openspecs/windows_protocols/ms-oleps/9660cb24-953a-4e60-adf2-37cc0e779d19
    let bytes = value.get(17..)?;
    if bytes.len() != (2 * count).next_multiple_of(4)
        || bytes[2 * count..].iter().any(|byte| *byte != 0)
    {
        return None;
    }
    let bytes = &bytes[..2 * count];
    let mut chars = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    if chars.pop() != Some(0) || chars.contains(&0) {
        return None;
    }
    String::from_utf16(&chars).ok()
}

fn property_store(mut data: &[u8]) -> Option<String> {
    let mut id = None;
    let mut family = None;
    let mut found = false;
    while data != [0u8; 4] {
        let size = dword(data, 0)?;
        if size < 28 || data.get(4..8)? != b"1SPS" {
            return None;
        }
        let (store, rest) = data.split_at_checked(size)?;
        data = rest;
        if &store[8..24] != APP_MODEL {
            continue;
        }
        if found {
            return None;
        }
        found = true;
        let mut values = &store[24..];
        while values != [0u8; 4] {
            let size = dword(values, 0)?;
            if size < 13 {
                return None;
            }
            let (value, rest) = values.split_at_checked(size)?;
            values = rest;
            match dword(value, 4)? {
                5 if id.is_none() => id = Some(string(value)?),
                17 if family.is_none() => family = Some(string(value)?),
                5 | 17 => return None,
                _ => {}
            }
        }
    }
    let id = id?;
    if !id.split_once('!')?.0.eq_ignore_ascii_case(&family?) {
        return None;
    }
    s2c_app_catalog::launch_target(&id)
}

/// Newer Arke links mirror the PIDL AppUserModel.ID in a single
/// PropertyStoreDataBlock. Require the exact recorded layout, the single
/// string property and all three terminators. Never accept the mirror as
/// an alternative to the independently identified AppsFolder PIDL.
/// https://learn.microsoft.com/openspecs/windows_protocols/ms-shllink/36463387-0708-40f6-a3a5-452fe42be585
/// https://learn.microsoft.com/windows/win32/properties/props-system-appusermodel-id
fn mirrored_id(tail: &[u8]) -> Option<String> {
    if !(61..=512).contains(&tail.len())
        || dword(tail, 0)? != tail.len() - 4
        || dword(tail, 4)? != 0xa000_0009
        || dword(tail, 8)? != tail.len() - 16
        || tail.get(12..16)? != b"1SPS"
        || tail.get(16..32)? != APP_MODEL
        || dword(tail, 32)? != tail.len() - 44
        || dword(tail, 36)? != 5
        || tail.get(tail.len() - 12..)? != [0u8; 12]
    {
        return None;
    }
    string(tail.get(32..tail.len() - 12)?)
}

pub(super) fn decode(data: &[u8]) -> Option<String> {
    // MS-SHLLINK ShellLinkHeader and LinkTargetIDList. Flags are deliberately
    // exact: no file target, relative path, arguments, or alternate activation.
    if data.len() > LIMIT
        || dword(data, 0)? != HEADER
        || data.get(4..20)? != SHELL_LINK
        || dword(data, 20)? != 0x81
    {
        return None;
    }
    let bytes = word(data, HEADER)?;
    let (items, tail) = data.get(HEADER + 2..)?.split_at_checked(bytes)?;
    if word(items, 0)? != 20 || items.get(2..4)? != [0x1f, 0x80] || items.get(4..20)? != APPS_FOLDER
    {
        return None;
    }
    let end = items.len().checked_sub(2)?;
    let app = items.get(20..end)?;
    if items.get(end..)? != [0, 0]
        || word(app, 0)? != app.len()
        || word(app, 2)? != 0
        || word(app, 4)? + 6 != app.len()
        || app.get(6..10)? != b"APPS"
        || word(app, 10)? + 24 != app.len()
        || word(app, 12)? != 8
        || dword(app, 14)? != 3
        || dword(app, 18)? != 0
        || !app.ends_with(&[0, 0])
    {
        return None;
    }
    let target = property_store(app.get(22..app.len().checked_sub(2)?)?)?;
    if tail != [0u8; 4] && mirrored_id(tail)? != s2c_app_catalog::aumid_from_target(&target)? {
        return None;
    }
    Some(target)
}

pub(super) fn read(path: &Path) -> Option<String> {
    decode(&read_bytes(path)?)
}

fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
    if !(HEADER..=LIMIT).contains(&len) {
        return None;
    }
    let mut data = Vec::with_capacity(len);
    file.take((LIMIT + 1) as u64).read_to_end(&mut data).ok()?;
    (data.len() == len).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn value(key: u32, text: &str) -> Vec<u8> {
        let units = text.encode_utf16().chain([0u16]).collect::<Vec<_>>();
        let size = 17 + (units.len() * 2).next_multiple_of(4);
        let mut out = (size as u32).to_le_bytes().to_vec();
        out.extend(key.to_le_bytes());
        out.extend([0, 31, 0, 0, 0]);
        out.extend((units.len() as u32).to_le_bytes());
        out.extend(units.into_iter().flat_map(u16::to_le_bytes));
        out.resize(size, 0);
        out
    }
    #[test]
    fn unicode_padding_is_exact_and_not_a_second_terminator() {
        for name in ["Examples", "Example", "中文", "计算器"] {
            let mut data = value(5, name);
            assert_eq!(string(&data).as_deref(), Some(name));
            let mut extra = data.clone();
            extra.extend([0, 0]);
            assert!(string(&extra).is_none());
            data.pop();
            assert!(string(&data).is_none());
        }
        let mut padded = value(5, "Examples");
        *padded.last_mut().unwrap() = 1;
        assert!(string(&padded).is_none());
    }
    fn fixture(id: &str) -> Vec<u8> {
        let mut properties = value(17, "Example_Publisher");
        properties.extend(value(5, id));
        properties.extend([0; 4]);
        let mut store = ((24 + properties.len()) as u32).to_le_bytes().to_vec();
        store.extend(b"1SPS");
        store.extend(APP_MODEL);
        store.extend(properties);
        store.extend([0; 4]);
        let length = (24 + store.len()) as u16;
        let mut data = vec![0; HEADER];
        data[0] = HEADER as u8;
        data[4..20].copy_from_slice(SHELL_LINK);
        data[20] = 0x81;
        data.extend((length + 22).to_le_bytes());
        data.extend([20, 0, 0x1f, 0x80]);
        data.extend(APPS_FOLDER);
        data.extend(length.to_le_bytes());
        data.extend([0, 0]);
        data.extend((length - 6).to_le_bytes());
        data.extend(b"APPS");
        data.extend((length - 24).to_le_bytes());
        data.extend([8, 0, 3, 0, 0, 0, 0, 0, 0, 0]);
        data.extend(store);
        data.extend([0; 8]);
        data
    }
    #[test]
    fn old_apps_folder_link_is_parseable_without_an_installed_package() {
        let data = fixture("Example_Publisher!App");
        assert_eq!(
            decode(&data).as_deref(),
            Some(r"shell:AppsFolder\Example_Publisher!App")
        );
        for n in 0..data.len() {
            assert!(decode(&data[..n]).is_none());
        }
    }
    #[test]
    fn ambiguous_or_malformed_package_data_is_never_used_for_launch() {
        for id in [
            "Other_Publisher!App",
            "Example_Publisher!App extra",
            "Example_Publisher!A\0B",
        ] {
            assert!(decode(&fixture(id)).is_none());
        }
        for index in [0, 4, 20, 76, 78, 82, 98, 104, 108, 120, 124, 128, 144] {
            let mut data = fixture("Example_Publisher!App");
            data[index] ^= 0x40;
            assert!(decode(&data).is_none(), "corrupted field at byte {index}");
        }
    }
    #[test]
    #[ignore = "requires a captured AppsFolder binary from the QA fixture"]
    fn read_qa_capture_as_inert_bytes() {
        let path = std::env::var_os("S2C_QA_PIN_BYTES").unwrap();
        let data = std::fs::read(path).unwrap();
        let id = decode(&data).unwrap();
        println!(
            "Read-only AppsFolder binary. Length {}, identity {id}",
            data.len()
        );
        assert_eq!(
            id,
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        );
    }
}
