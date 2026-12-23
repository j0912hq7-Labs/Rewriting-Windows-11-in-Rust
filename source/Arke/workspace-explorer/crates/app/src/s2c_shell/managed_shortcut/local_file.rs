//! Local, single-owner shortcuts. Only a handle verified in this call may be
//! renamed. No path-based removal, shell recycle calls or overwrite semantics.
//! https://learn.microsoft.com/windows/win32/api/winbase/ns-winbase-file_rename_info
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, Prefix};
use windows::Win32::Foundation::{GENERIC_READ, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_ELEVATION,
    TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenSessionId, TokenUIAccess, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    FILE_RENAME_INFO, FILE_SHARE_READ, FILE_SHARE_WRITE, FileBasicInfo, FileRenameInfo,
    GetDriveTypeW, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetVolumeInformationByHandleW, READ_CONTROL, SetFileInformationByHandle,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, Owned, PWSTR};

use crate::s2c_shell::desktop_actor;

pub(super) const LIMIT: u64 = 256 * 1024;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not a managed shortcut")
}

fn raw(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: owned allocations from GetSecurityInfo / ConvertSidToStringSidW.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0)));
        }
    }
}

pub(in crate::s2c_shell) fn sid_text(sid: PSID) -> io::Result<String> {
    if sid.0.is_null() {
        return Err(invalid());
    }
    let mut name = PWSTR::null();
    // SAFETY: the descriptor or token data containing sid is still live.
    unsafe { ConvertSidToStringSidW(sid, &mut name) }?;
    let _guard = Local(name.0.cast());
    // SAFETY: the owned NUL-terminated string lives until the guard is dropped.
    unsafe { name.to_string() }.map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Who this shell runs for, and who gets the files it makes: the user, or with an administrator's
/// full rights often the group Administrators.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Account {
    pub(super) user: String,
    pub(super) files: String,
}

/// The account the shortcuts of this shell belong to. With full rights only the administrator this
/// desktop was found to belong to; without them, the user of this process.
pub(super) fn current_account() -> io::Result<Account> {
    let desktop = || {
        let (user, files) = desktop_actor::accounts()?;
        Some(Account {
            user: user.to_owned(),
            files: files.to_owned(),
        })
    };
    of_the_shell(process_user()?, desktop)
}

/// `user`: this process's, `None` with full rights.
fn of_the_shell(
    user: Option<String>,
    desktop: impl FnOnce() -> Option<Account>,
) -> io::Result<Account> {
    match user {
        Some(user) => Ok(Account {
            files: user.clone(),
            user,
        }),
        None => desktop().ok_or_else(invalid),
    }
}

/// The user of this process, `None` when it has full rights.
fn process_user() -> io::Result<Option<String>> {
    let mut token = HANDLE::default();
    // SAFETY: query the primary token of this shell process only.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    // SAFETY: the token returned by OpenProcessToken is owned.
    let token = unsafe { Owned::new(token) };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0;
    // SAFETY: TokenElevation is fixed-size. An API failure or unexpected
    // structure means that this actor is ineligible.
    unsafe {
        GetTokenInformation(
            *token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of_val(&elevation) as u32,
            &mut returned,
        )
    }?;
    if returned as usize != size_of_val(&elevation) {
        return Err(invalid());
    }
    if elevation.TokenIsElevated != 0 {
        return Ok(None);
    }
    for class in [TokenUIAccess, TokenSessionId] {
        let mut value = 0u32;
        // SAFETY: both queries return one DWORD. The token is still live.
        unsafe {
            GetTokenInformation(
                *token,
                class,
                Some((&raw mut value).cast()),
                4,
                &mut returned,
            )
        }?;
        if returned != 4
            || (class == TokenUIAccess && value != 0)
            || (class == TokenSessionId && value == 0)
        {
            return Err(invalid());
        }
    }
    let mut data = [0usize; 64];
    let mut used = 0;
    // SAFETY: aligned storage, bounded byte count. An insufficient buffer is
    // returned as an error and can never authorize managing a shortcut.
    unsafe {
        GetTokenInformation(
            *token,
            TokenUser,
            Some(data.as_mut_ptr().cast()),
            size_of_val(&data) as u32,
            &mut used,
        )
    }?;
    if (used as usize) < size_of::<TOKEN_USER>() {
        return Err(invalid());
    }
    // SAFETY: TokenUser returned a complete TOKEN_USER with a live inline SID.
    let user = unsafe { &*data.as_ptr().cast::<TOKEN_USER>() };
    sid_text(user.User.Sid).map(Some)
}

pub(in crate::s2c_shell) fn owner(file: &File) -> io::Result<String> {
    let mut sid = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: borrow a live handle, retrieve only its owner and descriptor.
    unsafe {
        GetSecurityInfo(
            raw(file),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut sid),
            None,
            None,
            None,
            Some(&mut sd),
        )
    }
    .ok()?;
    let _guard = Local(sd.0);
    sid_text(sid)
}

fn reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let unit = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    unit.is_some_and(|number| {
        matches!(
            number,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
    })
}

pub(super) fn leaf(name: &str) -> bool {
    !name.is_empty()
        && name.encode_utf16().count() <= 255
        && !reserved(name)
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '<' | '>' | '|' | '?' | '"')
        })
        && matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
}

pub(super) fn local(path: &Path) -> bool {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if !matches!(parts.next(), Some(Component::RootDir))
        || !parts.all(|p| matches!(p,Component::Normal(o) if o.to_str().is_some_and(leaf)))
    {
        return false;
    }
    let root = HSTRING::from(format!(r"{}:\", char::from(letter)));
    // SAFETY: NUL-terminated drive root. Only DRIVE_FIXED is eligible.
    unsafe { GetDriveTypeW(&root) == 3 }
}

/// Pin every component of a known local path. Reject junctions (including
/// directory mount points), redirections and links without traversing them.
pub(super) struct Directory {
    _parents: Vec<File>,
    handle: File,
}
impl Directory {
    pub(super) fn open(dir: &Path) -> io::Result<Self> {
        if !local(dir) {
            return Err(invalid());
        }
        let mut parents = Vec::new();
        let mut chain = dir.ancestors().collect::<Vec<_>>();
        // Do not hold a handle on the root of a volume.
        chain.pop();
        for path in chain.into_iter().rev() {
            let file = fs::OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES.0)
                .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
                .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
                .open(path)?;
            let meta = file.metadata()?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                return Err(invalid());
            }
            parents.push(file);
        }
        let handle = parents.pop().ok_or_else(invalid)?;
        let mut fsname = [0u16; 16];
        // SAFETY: the file remains open, the wrapper supplies the buffer size.
        unsafe {
            GetVolumeInformationByHandleW(raw(&handle), None, None, None, None, Some(&mut fsname))
        }?;
        if fsname[..5] != [78, 84, 70, 83, 0] {
            return Err(invalid());
        }
        Ok(Self {
            _parents: parents,
            handle,
        })
    }

    pub(super) fn identity(&self) -> io::Result<FileId> {
        file_id(&self.handle, false)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileId {
    volume: u32,
    index: u64,
    created: u64,
}

fn file_id(file: &File, single: bool) -> io::Result<FileId> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: borrow the handle; info is writable storage for this API.
    unsafe { GetFileInformationByHandle(raw(file), &mut info) }?;
    if single && info.nNumberOfLinks != 1 {
        return Err(invalid());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    if index == 0 {
        return Err(invalid());
    }
    Ok(FileId {
        volume: info.dwVolumeSerialNumber,
        index,
        created: file.metadata()?.creation_time(),
    })
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stamp {
    id: FileId,
    user: String,
    modified: i64,
    changed: i64,
    attributes: u32,
    size: u64,
    pub(super) sha256: String,
}

impl Stamp {
    /// `owner`: of the file, see [`Account::files`].
    pub(super) fn same_owner(&self, owner: &str) -> bool {
        self.user == owner
    }
}

pub(super) fn hash(data: &[u8]) -> String {
    digest_hex(&Sha256::digest(data))
}

pub(super) fn digest_hex(digest: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(2 * digest.len());
    for &byte in digest {
        output.push(char::from(DIGITS[usize::from(byte >> 4)]));
        output.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    output
}

pub(super) fn open(path: &Path, can_rename: bool, limit: u64) -> io::Result<File> {
    let access = GENERIC_READ.0 | READ_CONTROL.0 | if can_rename { DELETE.0 } else { 0 };
    let file = fs::OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.len() > limit
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
    {
        return Err(invalid());
    }
    Ok(file)
}

pub(super) fn read(file: &File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > LIMIT {
        return Err(invalid());
    }
    Ok(bytes)
}

fn stamp(file: &File, expected: &str) -> io::Result<Stamp> {
    let account = owner(file)?;
    if account != expected {
        return Err(invalid());
    }
    let mut basic = FILE_BASIC_INFO::default();
    // SAFETY: a live file handle and a correctly sized FILE_BASIC_INFO.
    unsafe {
        GetFileInformationByHandleEx(
            raw(file),
            FileBasicInfo,
            (&raw mut basic).cast(),
            size_of_val(&basic) as u32,
        )
    }?;
    let bytes = read(file)?;
    Ok(Stamp {
        id: file_id(file, true)?,
        user: account,
        modified: basic.LastWriteTime,
        changed: basic.ChangeTime,
        attributes: basic.FileAttributes,
        size: bytes.len() as u64,
        sha256: hash(&bytes),
    })
}

/// The first handle is exclusive. Windows can finalize timestamps only after
/// it closes. Reopen, check the NTFS identity again and compare every byte.
/// An unconfirmed write must never create a receipt or trigger a second copy.
pub(super) fn create(path: &Path, content: &[u8], owner: &str) -> io::Result<Option<Stamp>> {
    if content.is_empty() || content.len() as u64 > LIMIT {
        return Err(invalid());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .share_mode(0)
        .open(path)?;
    file.write_all(content)?;
    file.sync_all()?;
    let Ok(id) = file_id(&file, true) else {
        return Ok(None);
    };
    drop(file);
    let Ok(check) = open(path, false, LIMIT) else {
        return Ok(None);
    };
    let Ok(observed) = stamp(&check, owner) else {
        return Ok(None);
    };
    Ok((observed.id == id && observed.sha256 == hash(content)).then_some(observed))
}

pub(super) fn unchanged(path: &Path, owner: &str, expected: &Stamp) -> bool {
    let Ok(file) = open(path, false, LIMIT) else {
        return false;
    };
    stamp(&file, owner).ok().as_ref() == Some(expected)
}

pub(super) fn checked(path: &Path, owner: &str, expected: &Stamp) -> io::Result<File> {
    let file = open(path, true, LIMIT)?;
    if stamp(&file, owner)? != *expected {
        return Err(invalid());
    }
    Ok(file)
}

/// Called only with our fixed archive directory held open. FILE_RENAME_INFO
/// defaults to ReplaceIfExists=false. A locked file, full disk or collision
/// keeps the original in place. Never fall back to deletion or a second path.
pub(super) fn archive(file: &File, path: &Path) -> io::Result<()> {
    let name = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if !path.is_absolute() || name.len() > 32766 || name.contains(&0) {
        return Err(invalid());
    }
    let bytes = name.len() * size_of::<u16>();
    let length = size_of::<FILE_RENAME_INFO>() + bytes;
    let mut buf = vec![0usize; length.div_ceil(size_of::<usize>())];
    let base = buf.as_mut_ptr().cast::<u8>();
    // SAFETY: the pointer is aligned as FILE_RENAME_INFO. The allocated
    // length includes the header, variable name and an extra zero character.
    // The opened source is still the exact file for which we verified the ID.
    unsafe {
        (*base.cast::<FILE_RENAME_INFO>()).FileNameLength = bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            base.add(std::mem::offset_of!(FILE_RENAME_INFO, FileName))
                .cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            raw(file),
            FileRenameInfo,
            base.cast_const().cast(),
            length as u32,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full rights alone are no reason to refuse: with the prompt switched off every administrator
    /// has them. They have to be those of the one this desktop belongs to.
    #[test]
    fn full_rights_are_accepted_from_the_owner_of_the_desktop_only() {
        let admin = || Account {
            user: "S-1-5-21-20-30-40-500".into(),
            files: "S-1-5-32-544".into(),
        };
        assert_eq!(of_the_shell(None, || Some(admin())).unwrap(), admin());
        assert!(of_the_shell(None, || None).is_err());
        let me = of_the_shell(Some("S-1-5-21-20-30-40-1001".into()), || Some(admin())).unwrap();
        assert_eq!(me.user, "S-1-5-21-20-30-40-1001");
        assert_eq!(me.files, me.user);
    }

    /// A test is not the shell of any desktop, whatever its rights are.
    #[test]
    fn a_program_that_isnt_the_shell_has_only_its_own_user() {
        match process_user().unwrap() {
            Some(user) => assert_eq!(current_account().unwrap().user, user),
            None => assert!(current_account().is_err()),
        }
    }
}
