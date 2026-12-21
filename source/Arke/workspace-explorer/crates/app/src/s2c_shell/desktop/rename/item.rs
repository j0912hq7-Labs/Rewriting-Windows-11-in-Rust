//! Same-directory rename, by handle. The first snapshot survives the menu and
//! input loop as numbers, never a file lock. Reopen and compare before writing.
use super::{invalid, valid};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf, Prefix};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FileRenameInfo, GetDriveTypeW, GetFileInformationByHandle, READ_CONTROL,
    SetFileInformationByHandle,
};
use windows::Win32::Storage::FileSystem::{FindClose, FindFirstFileW, WIN32_FIND_DATAW};
use windows::core::HSTRING;

fn win32(error: windows::core::Error) -> io::Error {
    let hr = error.code().0 as u32;
    if hr >> 16 == 0x8007 {
        io::Error::from_raw_os_error((hr & 0xffff) as i32)
    } else {
        io::Error::other(error)
    }
}

// Some volumes report success for case-only edits without changing the
// directory entry. Never guess or attempt a temporary second rename.
fn spelling(destination: &Path, name: &str) -> io::Result<()> {
    let path = HSTRING::from(destination.as_os_str());
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: only a literal, validated name; this API fills the supplied record.
    let find = unsafe { FindFirstFileW(&path, &mut data) }.map_err(win32)?;
    // SAFETY: the successful query above gave us this single search handle.
    unsafe { FindClose(find) }.map_err(win32)?;
    if data
        .cFileName
        .iter()
        .copied()
        .take_while(|&n| n != 0)
        .eq(name.encode_utf16())
    {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(50)) // ERROR_NOT_SUPPORTED
    }
}

#[derive(PartialEq, Eq, Debug)]
struct FileId {
    volume: u32,
    index: u64,
    created: u64,
}

#[derive(PartialEq, Eq, Debug)]
pub(super) struct Identity {
    desktop: FileId,
    entry: FileId,
}

fn local_path(path: &Path) -> bool {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    if !matches!(parts.next(), Some(Component::RootDir))
        || !parts.all(|p| matches!(p,Component::Normal(s) if s.to_str().is_some_and(valid)))
    {
        return false;
    }
    let root = HSTRING::from(format!(r"{}:\", char::from(letter)));
    // SAFETY: the drive root is NUL-terminated for this call. Only DRIVE_FIXED is allowed.
    unsafe { GetDriveTypeW(&root) == 3 }
}

fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn inspect(path: &Path, directory: bool, access: u32) -> io::Result<(File, FileId)> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0 | access)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)?;
    let meta = file.metadata()?;
    if meta.is_dir() != directory || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(invalid());
    }
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file remains open with a valid, writable information buffer.
    unsafe { GetFileInformationByHandle(handle(&file), &mut info) }.map_err(win32)?;
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    if index == 0 || (!directory && info.nNumberOfLinks != 1) {
        return Err(invalid());
    }
    Ok((
        file,
        FileId {
            volume: info.dwVolumeSerialNumber,
            index,
            created: meta.creation_time(),
        },
    ))
}

struct Pinned {
    _parents: Vec<File>,
    source: File,
    identity: Identity,
}

fn pin(path: &Path, directory: bool, access: u32) -> io::Result<Pinned> {
    let root = path.parent().ok_or_else(invalid)?;
    if !super::super::desktop_dirs().iter().any(|dir| dir == root) || !local_path(path) {
        return Err(invalid());
    }
    let mut chain = root.ancestors().collect::<Vec<_>>();
    chain.pop(); // do not pin the volume root
    let mut parents = Vec::new();
    let mut last = None;
    let full = crate::s2c_shell::ffi::current_process_elevation().ok_or_else(invalid)?;
    let owner_access = if full { READ_CONTROL.0 } else { 0 };
    for ancestor in chain.into_iter().rev() {
        let (folder, id) = inspect(ancestor, true, if ancestor == root { owner_access } else { 0 })?;
        parents.push(folder);
        last = Some(id);
    }
    let desktop = last.ok_or_else(invalid)?;
    let (source, entry) = inspect(path, directory, access | owner_access)?;
    if full && !crate::s2c_shell::desktop_actor::private_item(
        root, parents.last().ok_or_else(invalid)?, &source,
    ) {
        return Err(io::Error::from_raw_os_error(5));
    }
    if desktop.volume != entry.volume {
        return Err(invalid());
    }
    Ok(Pinned {
        _parents: parents,
        source,
        identity: Identity { desktop, entry },
    })
}

pub(super) fn identify(path: &Path, directory: bool) -> io::Result<Identity> {
    Ok(pin(path, directory, 0)?.identity)
}

fn request(path: &Path) -> io::Result<(Vec<usize>, u32)> {
    let name: Vec<u16> = path.as_os_str().encode_wide().collect();
    if !path.is_absolute() || name.len() > 32766 || name.contains(&0) {
        return Err(invalid());
    }
    let bytes = name.len() * size_of::<u16>();
    let length = size_of::<FILE_RENAME_INFO>() + bytes;
    // Zero-initialization keeps ReplaceIfExists false and RootDirectory NULL.
    let mut buffer = vec![0usize; length.div_ceil(size_of::<usize>())];
    let header = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: aligned storage covers the entire header, the UTF-16 bytes and
    // the trailing NUL. The name length above bounds the conversion to u32.
    unsafe {
        (*header).FileNameLength = bytes as u32;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*header).FileName).cast::<u16>(),
            name.len(),
        );
    }
    Ok((buffer, length as u32))
}

pub(super) fn rename(
    path: &Path,
    name: &str,
    directory: bool,
    expected: &Identity,
) -> io::Result<PathBuf> {
    if !valid(name) {
        return Err(invalid());
    }
    let destination = path.with_file_name(name);
    if destination.parent() != path.parent() || destination.file_name() != Some(name.as_ref()) {
        return Err(invalid());
    }
    let (buffer, length) = request(&destination)?;
    let held = pin(path, directory, DELETE.0)?;
    if &held.identity != expected {
        return Err(io::Error::from_raw_os_error(2));
    }
    // SAFETY: the checked, non-reparse source and all its ancestors remain
    // pinned. The sole mutation is an atomic, non-replacing rename of that
    // exact entry. A regular .lnk is never parsed as a shortcut.
    unsafe {
        SetFileInformationByHandle(
            handle(&held.source),
            FileRenameInfo,
            buffer.as_ptr().cast(),
            length,
        )
        .map_err(win32)?;
    }
    spelling(&destination, name)?;
    Ok(destination)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn by_handle_request_never_enables_replacement() -> io::Result<()> {
        let path = Path::new(r"C:\Users\Sample\Desktop\名字🦊.lnk");
        let (buffer, length) = request(path)?;
        let name: Vec<u16> = path.as_os_str().encode_wide().collect();
        // SAFETY: request returns a complete FILE_RENAME_INFO in aligned storage.
        let info = unsafe { &*buffer.as_ptr().cast::<FILE_RENAME_INFO>() };
        assert_eq!(buffer[0], 0);
        assert!(info.RootDirectory.0.is_null());
        assert_eq!(info.FileNameLength as usize, name.len() * 2);
        assert_eq!(
            length as usize,
            size_of::<FILE_RENAME_INFO>() + name.len() * 2
        );
        Ok(())
    }
}
