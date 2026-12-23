//! Record the source of explicit Start or taskbar actions only. A package must
//! have complete registration metadata. A machine program must have a unique
//! installation record, a trusted executable and, for copied links, an exact
//! trusted link from the common Programs folder.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use s2c_app_catalog::InstalledApp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistStream, STREAM_SEEK_CUR, STREAM_SEEK_SET,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_ProgramFiles, IShellLinkW, SHCreateMemStream, SLGP_RAWPATH,
    ShellLink,
};
use windows::core::{HSTRING, Interface, PWSTR};

use super::super::{activation, app_catalog, package_link};
use super::{known, local_file as file};

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Origin {
    Package {
        aumid: String,
        family: String,
        full_name: String,
        publisher: String,
    },
    Machine {
        input: MachineInput,
        executable: PathBuf,
        registration: String,
        source_sha256: String,
        executable_sha256: String,
        executable_owner: String,
    },
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum MachineInput {
    Direct,
    Common {
        shortcut: PathBuf,
        link_owner: String,
    },
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetPackagesByPackageFamily(
        family: *const u16,
        count: *mut u32,
        names: *mut *mut u16,
        length: *mut u32,
        buffer: *mut u16,
    ) -> u32;
}

/// Read the number of packages for this family and this user. A query error
/// or a partial package catalog is never evidence of removal.
/// https://learn.microsoft.com/windows/win32/api/appmodel/nf-appmodel-getpackagesbypackagefamily
fn family_present(family: &str) -> Option<bool> {
    let value = HSTRING::from(family);
    let mut count = 0;
    let mut length = 0;
    // SAFETY: documented size query; no output arrays are requested.
    let result = unsafe {
        GetPackagesByPackageFamily(
            value.as_ptr(),
            &mut count,
            std::ptr::null_mut(),
            &mut length,
            std::ptr::null_mut(),
        )
    };
    if result == ERROR_SUCCESS.0 && count == 0 && length == 0 {
        return Some(false);
    }
    if result == ERROR_INSUFFICIENT_BUFFER.0 && count > 0 && length > 0 {
        return Some(true);
    }
    None
}

fn package_bytes(path: &Path) -> Option<Vec<u8>> {
    // SAFETY: the Start menu worker owns an initialized apartment. The
    // built-in ShellLink and the private stream never leave that apartment.
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    activation::set_package_item(&link, path.to_str()?).ok()?;
    let bytes = serialize(&link)?;
    package_link::decode(&bytes)?
        .eq_ignore_ascii_case(path.to_str()?)
        .then_some(bytes)
}

pub(super) fn direct_bytes(path: &Path) -> Option<Vec<u8>> {
    // SAFETY: the calling worker owns a COM apartment.
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let exe = HSTRING::from(path.to_str()?);
    let directory = HSTRING::from(path.parent()?.to_str()?);
    // SAFETY: both strings are live through the calls. This mirrors the
    // original direct pin behavior, with no arguments, verb or elevation.
    unsafe {
        link.SetPath(&exe).ok()?;
        link.SetWorkingDirectory(&directory).ok()?;
    }
    let bytes = serialize(&link)?;
    (machine_target(&bytes)?.as_path() == path).then_some(bytes)
}

fn serialize(link: &IShellLinkW) -> Option<Vec<u8>> {
    let save: IPersistStream = link.cast().ok()?;
    // SAFETY: null initializer requests a new, empty in-memory stream.
    let stream = unsafe { SHCreateMemStream(None) }?;
    let mut len = 0;
    // SAFETY: both COM objects are live. The second seek resets for a read.
    unsafe {
        save.Save(&stream, false).ok()?;
        stream.Seek(0, STREAM_SEEK_CUR, Some(&mut len)).ok()?;
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    }
    if !(1..=file::LIMIT).contains(&len) {
        return None;
    }
    let mut bytes = vec![0u8; len as usize];
    let mut n = 0;
    // SAFETY: read at most the size of the owned buffer.
    unsafe { stream.Read(bytes.as_mut_ptr().cast(), len as u32, Some(&mut n)) }
        .ok()
        .ok()?;
    (u64::from(n) == len).then_some(bytes)
}

pub(super) fn machine_target(bytes: &[u8]) -> Option<PathBuf> {
    // SAFETY: the caller holds a live apartment, immutable bounded bytes and
    // an in-process ShellLink. No Resolve call, UI, search or launch.
    let link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let load: IPersistStream = link.cast().ok()?;
    // SAFETY: SHCreateMemStream copies the provided slice.
    let stream = unsafe { SHCreateMemStream(Some(bytes)) }?;
    let mut buf = vec![0u16; 32768];
    // SAFETY: all storage lives through Load and GetArguments.
    unsafe {
        load.Load(&stream).ok()?;
        link.GetArguments(&mut buf).ok()?;
    }
    if buf[0] != 0 {
        return None;
    }
    buf.fill(0);
    // SAFETY: request only the stored local path. No filesystem search
    // or find data. A removed target must remain verifiable by identity.
    // https://learn.microsoft.com/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishelllinkw-getpath
    unsafe { link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) }.ok()?;
    let n = buf.iter().position(|c| *c == 0)?;
    if n == 0 || n >= 259 {
        return None;
    }
    let raw = String::from_utf16(&buf[..n]).ok()?;
    if raw.contains('%') {
        return None;
    }
    let target = PathBuf::from(raw);
    (file::local(&target) && target.extension()?.eq_ignore_ascii_case("exe")).then_some(target)
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: this guard only owns non-predefined keys opened below.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
fn open_key(path: &str) -> Result<Key, u32> {
    let mut opened = HKEY::default();
    // SAFETY: read-only, bounded, NUL-terminated subkey name.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(path),
            None,
            KEY_READ,
            &mut opened,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(Key(opened))
    } else {
        Err(status.0)
    }
}
fn location(key: &Key) -> Result<Option<PathBuf>, ()> {
    let mut data = vec![0u16; 32768];
    let mut size = (data.len() * 2) as u32;
    // SAFETY: read a string only, with a bounded UTF-16 byte count.
    let result = unsafe {
        RegGetValueW(
            key.0,
            None,
            windows::core::w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if result != ERROR_SUCCESS || size < 2 || !size.is_multiple_of(2) {
        return Err(());
    }
    let end = size as usize / 2 - 1;
    if data.get(end) != Some(&0) || data[..end].contains(&0) {
        return Err(());
    }
    let text = String::from_utf16(&data[..end]).map_err(|_encoding| ())?;
    Ok((!text.is_empty()).then(|| PathBuf::from(text)))
}

/// Require a single exact machine registration. Ambiguous names, damaged
/// records, unsupported types and inaccessible keys do not become receipts.
fn registration(dir: &Path) -> Option<String> {
    let root = open_key(UNINSTALL).ok()?;
    let mut found = None;
    for i in 0..4096u32 {
        let mut name = [0u16; 256];
        let mut n = name.len() as u32;
        // SAFETY: writable subkey buffer with an explicit character count.
        let result = unsafe {
            RegEnumKeyExW(
                root.0,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut n,
                None,
                None,
                None,
                None,
            )
        };
        if result == ERROR_NO_MORE_ITEMS {
            return found;
        }
        if result != ERROR_SUCCESS {
            return None;
        }
        let leaf = String::from_utf16(name.get(..n as usize)?).ok()?;
        if !file::leaf(&leaf) {
            return None;
        }
        let child = open_key(&format!(r"{UNINSTALL}\{leaf}")).ok()?;
        if let Some(path) = location(&child).ok()?
            && path == dir
        {
            if found.is_some() {
                return None;
            }
            found = Some(leaf);
        }
    }
    None
}

fn machine_owner(account: &str) -> bool {
    matches!(
        account,
        "S-1-5-18"
            | "S-1-5-32-544"
            | "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
    )
}
/// A program under Program Files, in a folder of its own.
fn installed_program(path: &Path, root: &Path) -> bool {
    under(path, root, "exe") && path.parent().is_some_and(|d| d != root)
}
/// A shortcut in the Start menu of all users. Installers put many right into its Programs folder.
pub(super) fn installed_link(path: &Path, root: &Path) -> bool {
    under(path, root, "lnk")
}
fn under(path: &Path, root: &Path, suffix: &str) -> bool {
    file::local(path)
        && path.starts_with(root)
        && path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case(suffix))
}
fn confirmed_absent(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    match file::Directory::open(parent) {
        Ok(_held) => {
            matches!(std::fs::symlink_metadata(path),Err(error) if error.kind()==std::io::ErrorKind::NotFound)
        }
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

pub(super) fn capture(path: &Path) -> Option<(Origin, Vec<u8>)> {
    if let Some(id) = activation::package_id(path) {
        let app = app_catalog::installed_package(id)?;
        if !app.aumid.eq_ignore_ascii_case(id)
            || app.publisher.is_empty()
            || app.package_full_name.is_empty()
            || !id.split_once('!')?.0.eq_ignore_ascii_case(&app.family)
            || family_present(&app.family) != Some(true)
        {
            return None;
        }
        return Some((
            Origin::Package {
                aumid: app.aumid,
                family: app.family,
                full_name: app.package_full_name,
                publisher: app.publisher,
            },
            package_bytes(path)?,
        ));
    }
    let programs = known(&FOLDERID_ProgramFiles)?;
    let (input, target, original) = if installed_program(path, &programs) {
        (MachineInput::Direct, path.to_owned(), None)
    } else {
        if !installed_link(path, &known(&FOLDERID_CommonPrograms)?) {
            return None;
        }
        let _source_dir = file::Directory::open(path.parent()?).ok()?;
        let source = file::open(path, false, file::LIMIT).ok()?;
        let link_owner = file::owner(&source).ok()?;
        if !machine_owner(&link_owner) {
            return None;
        }
        let data = file::read(&source).ok()?;
        let target = machine_target(&data)?;
        (
            MachineInput::Common {
                shortcut: path.to_path_buf(),
                link_owner,
            },
            target,
            Some(data),
        )
    };
    if !installed_program(&target, &programs) {
        return None;
    }
    let dir = target.parent()?;
    let _binary_dir = file::Directory::open(dir).ok()?;
    let exe = file::open(&target, false, 64 * 1024 * 1024).ok()?;
    let executable_owner = file::owner(&exe).ok()?;
    if !machine_owner(&executable_owner) || exe.metadata().ok()?.len() == 0 {
        return None;
    }
    let mut digest = Sha256::new();
    let mut buf = [0u8; 8192];
    let mut reader = &exe;
    loop {
        let n = reader.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    let registration = registration(dir)?;
    let data = match original {
        Some(bytes) => bytes,
        None => direct_bytes(&target)?,
    };
    Some((
        Origin::Machine {
            input,
            executable: target,
            registration,
            source_sha256: file::hash(&data),
            executable_sha256: file::digest_hex(&digest.finalize()),
            executable_owner,
        },
        data,
    ))
}

impl Origin {
    pub(super) fn matches(&self, file: &mut std::fs::File) -> bool {
        use std::io::Seek;
        if file.rewind().is_err() {
            return false;
        }
        let Ok(bytes) = file::read(file) else {
            return false;
        };
        match self {
            Self::Package { aumid, .. } => package_link::decode(&bytes)
                .as_deref()
                .and_then(s2c_app_catalog::aumid_from_target)
                .is_some_and(|id| id.eq_ignore_ascii_case(aumid)),
            Self::Machine {
                executable,
                source_sha256,
                ..
            } => {
                file::hash(&bytes) == *source_sha256
                    && machine_target(&bytes).as_ref() == Some(executable)
            }
        }
    }
    pub(super) fn removed(
        &self,
        hash: &str,
        packages: &HashMap<String, InstalledApp>,
        complete: bool,
    ) -> bool {
        match self {
            Self::Package {
                aumid,
                family,
                full_name,
                publisher,
            } => {
                complete
                    && s2c_app_catalog::valid_aumid(aumid)
                    && aumid
                        .split_once('!')
                        .is_some_and(|(f, _)| f.eq_ignore_ascii_case(family))
                    && !full_name.is_empty()
                    && !publisher.is_empty()
                    && !packages.contains_key(&aumid.to_ascii_lowercase())
                    && !packages
                        .values()
                        .any(|p| p.family.eq_ignore_ascii_case(family))
                    && family_present(family) == Some(false)
            }
            Self::Machine {
                input,
                executable,
                registration,
                source_sha256,
                executable_sha256,
                executable_owner,
            } => {
                if source_sha256 != hash
                    || executable_sha256.len() != 64
                    || !executable_sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    || !file::leaf(registration)
                    || !machine_owner(executable_owner)
                {
                    return false;
                }
                let Some(programs) = known(&FOLDERID_ProgramFiles) else {
                    return false;
                };
                if !installed_program(executable, &programs) {
                    return false;
                }
                let (Ok(_programs), Ok(_root)) =
                    (file::Directory::open(&programs), open_key(UNINSTALL))
                else {
                    return false;
                };
                if let MachineInput::Common {
                    shortcut,
                    link_owner,
                } = input
                {
                    let Some(common) = known(&FOLDERID_CommonPrograms) else {
                        return false;
                    };
                    if !machine_owner(link_owner) || !installed_link(shortcut, &common) {
                        return false;
                    }
                    let Ok(_common) = file::Directory::open(&common) else {
                        return false;
                    };
                    if !confirmed_absent(shortcut) {
                        return false;
                    }
                }
                confirmed_absent(executable)
                    && matches!(open_key(&format!(r"{UNINSTALL}\{registration}")),Err(code) if code==ERROR_FILE_NOT_FOUND.0)
            }
        }
    }
}
