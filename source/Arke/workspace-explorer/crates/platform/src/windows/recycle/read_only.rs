//! Passive status for the desktop. No shell objects, prompts, changes to the
//! user's bin, or traversal of deleted payloads. An unreadable bin is unknown.
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::Win32::Foundation::{
    ERROR_CANT_ACCESS_FILE, ERROR_INVALID_DATA, ERROR_NO_TOKEN, ERROR_PATH_NOT_FOUND, HANDLE,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetVolumeInformationByHandleW,
};

use super::{RecycledItem, bin_drives, item_from_record};
use crate::windows::fast_recycle::{HEAD_LEN, head, user_sid};

const MAX_RECORD: usize = HEAD_LEN + 4 + 2 * 32_768;

pub(super) fn invalid() -> io::Error {
    io::Error::from_raw_os_error(ERROR_INVALID_DATA.0.cast_signed())
}

/// Pin the directory while it is inspected. Never open a junction or a link
/// as a folder, even when the entry changes between directory enumerations.
fn open_folder(path: &Path) -> io::Result<Option<File>> {
    let result = fs::OpenOptions::new()
        .access_mode((FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES).0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path);
    let file = match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let meta = file.metadata()?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(io::Error::from_raw_os_error(
            ERROR_CANT_ACCESS_FILE.0.cast_signed(),
        ));
    }
    Ok(Some(file))
}

fn shared_folder(file: &File) -> io::Result<bool> {
    let mut name = [0u16; 64];
    // SAFETY: The open handle is borrowed for the call. The wrapper supplies
    // the UTF-16 capacity of name. No request is made for the volume label.
    unsafe {
        GetVolumeInformationByHandleW(
            HANDLE(file.as_raw_handle()),
            None,
            None,
            None,
            None,
            Some(&mut name),
        )
    }
    .map_err(|error| io::Error::from_raw_os_error(error.code().0 & 0xffff))?;
    let size = name.iter().position(|n| *n == 0).ok_or_else(invalid)?;
    let kind = String::from_utf16(&name[..size]).map_err(|_encoding| invalid())?;
    // The root itself is never a fallback for a missing or inaccessible SID
    // directory. Only a known FAT-family format uses the flat layout.
    Ok(matches!(
        kind.to_ascii_uppercase().as_str(),
        "FAT" | "FAT32" | "EXFAT"
    ))
}

fn visit_drive(
    root: &Path,
    sid: &str,
    visit: &mut dyn FnMut(&Path) -> io::Result<bool>,
) -> io::Result<bool> {
    let base = root.join("$Recycle.Bin");
    let Some(parent) = open_folder(&base)? else {
        return Ok(true);
    };
    if shared_folder(&parent)? {
        return visit(&base);
    }
    let dir = base.join(sid);
    let Some(_guard) = open_folder(&dir)? else {
        return Ok(true);
    };
    visit(&dir)
}

/// A failure on one drive must not hide readable items on another. Report it
/// to the caller after yielding the other drives, without recording filenames.
pub(super) fn visit_bins(
    sid: &str,
    visit: impl FnMut(&Path) -> io::Result<bool>,
) -> io::Result<()> {
    inspect(&bin_drives(), sid, visit)
}

fn inspect(
    drives: &[std::path::PathBuf],
    sid: &str,
    mut visit: impl FnMut(&Path) -> io::Result<bool>,
) -> io::Result<()> {
    if drives.is_empty() {
        return Err(io::Error::from_raw_os_error(
            ERROR_PATH_NOT_FOUND.0.cast_signed(),
        ));
    }
    let mut error = None;
    for root in drives {
        match visit_drive(root, sid, &mut visit) {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => {
                error.get_or_insert_with(|| {
                    io::Error::new(e.kind(), format!("{} {e}", root.display()))
                });
            }
        }
    }
    error.map_or(Ok(()), Err)
}

/// Read one bounded metadata record and validate its declared path length.
/// The matching payload is never opened. A malformed record is left intact.
pub(super) fn record(path: &Path, now: String, is_dir: bool) -> io::Result<RecycledItem> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(arke_core::path::verbatim(path))?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || metadata.len() > MAX_RECORD as u64
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(MAX_RECORD as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_RECORD {
        return Err(invalid());
    }
    let minimum = match head(&bytes).ok_or_else(invalid)?.version {
        1 => HEAD_LEN + 520,
        2 => {
            let (len, _) = bytes[HEAD_LEN..]
                .split_first_chunk::<4>()
                .ok_or_else(invalid)?;
            HEAD_LEN + 4 + 2 * u32::from_le_bytes(*len) as usize
        }
        _ => return Err(invalid()),
    };
    if bytes.len() < minimum {
        return Err(invalid());
    }
    item_from_record(&bytes, now, is_dir).ok_or_else(invalid)
}

fn contains_item(dir: &Path) -> io::Result<bool> {
    let mut payload_seen = false;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_encoding| invalid())?;
        if name.starts_with("$R") {
            payload_seen = true;
        }
        let Some(tag) = name.strip_prefix("$I") else {
            continue;
        };
        if tag.is_empty() {
            return Err(invalid());
        }
        let payload = dir.join(format!("$R{tag}"));
        let kind = fs::symlink_metadata(arke_core::path::verbatim(&payload))?;
        record(
            &entry.path(),
            payload.to_string_lossy().into_owned(),
            kind.is_dir(),
        )?;
        return Ok(true);
    }
    if payload_seen {
        return Err(invalid());
    }
    Ok(false)
}

/// Whether any local fixed drive has a readable pair for this user. No
/// namespace fallback is permitted for an automatic desktop update.
pub fn passive_status() -> io::Result<bool> {
    let sid =
        user_sid().ok_or_else(|| io::Error::from_raw_os_error(ERROR_NO_TOKEN.0.cast_signed()))?;
    status(&bin_drives(), &sid)
}

fn status(drives: &[std::path::PathBuf], sid: &str) -> io::Result<bool> {
    let mut full = false;
    inspect(drives, sid, |dir| {
        full |= contains_item(dir)?;
        Ok(true)
    })?;
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::fast_recycle::encode;
    use crate::windows::recycle::list_bin;
    use std::path::PathBuf;

    const SID: &str = "S-1-5-21-9-8-7-1000";
    const OTHER: &str = "S-1-5-21-9-8-7-1010";

    fn sandbox() -> (tempfile::TempDir, PathBuf) {
        let dir =
            std::env::var_os("S2C_QA_NTFS_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let temp = tempfile::Builder::new()
            .prefix("arke-read-")
            .tempdir_in(dir)
            .unwrap();
        let mine = temp.path().join("$Recycle.Bin").join(SID);
        (temp, mine)
    }

    fn meta() -> Vec<u8> {
        encode(2, 4, 133_770_000_000_000_000, Path::new(r"C:\qa\entry.txt"))
    }

    fn poll(root: &Path) -> io::Result<bool> {
        status(&[root.to_path_buf()], SID)
    }

    fn pair(dir: &Path, record: &[u8]) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("$IABC123.txt"), record).unwrap();
        fs::write(dir.join("$RABC123.txt"), b"keep").unwrap();
    }

    #[test]
    fn missing_personal_bin_is_not_created_and_others_are_not_enumerated() {
        let (root, mine) = sandbox();
        assert!(!poll(root.path()).unwrap());
        assert!(!root.path().join("$Recycle.Bin").exists());
        let other = root.path().join("$Recycle.Bin").join(OTHER);
        pair(&other, b"invalid");
        assert!(!poll(root.path()).unwrap());
        assert!(!mine.exists());
        fs::create_dir(&mine).unwrap();
        fs::write(mine.join("desktop.ini"), b"unchanged").unwrap();
        assert!(!poll(root.path()).unwrap());
        assert_eq!(fs::read(mine.join("desktop.ini")).unwrap(), b"unchanged");
    }

    #[test]
    fn status_changes_on_deletion_and_restore_without_reading_the_payload() {
        let (root, mine) = sandbox();
        pair(&mine, &meta());
        let payload = mine.join("$RABC123.txt");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&payload)
            .unwrap();
        for _ in 0..5 {
            assert!(poll(root.path()).unwrap());
        }
        drop(held);
        // Only the fixture moves its own files. The observer never moves them.
        fs::rename(&payload, root.path().join("restored.txt")).unwrap();
        fs::rename(mine.join("$IABC123.txt"), root.path().join("record")).unwrap();
        assert!(!poll(root.path()).unwrap());
        assert_eq!(fs::read(root.path().join("restored.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(root.path().join("record")).unwrap(), meta());
    }

    #[test]
    fn locked_record_is_an_error_then_recovers_without_writing_it() {
        let (root, mine) = sandbox();
        pair(&mine, &meta());
        let path = mine.join("$IABC123.txt");
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let error = poll(root.path()).unwrap_err();
        assert!(error.to_string().contains("32"));
        assert!(list_bin(&mine, &mut |_| true).is_err());
        drop(held);
        assert!(poll(root.path()).unwrap());
        assert_eq!(fs::read(path).unwrap(), meta());
    }

    #[test]
    fn ordinary_files_in_place_of_a_bin_folder_are_left_alone() {
        let (root, _) = sandbox();
        let collision = root.path().join("$Recycle.Bin");
        fs::write(&collision, b"do not repair").unwrap();
        for _ in 0..10 {
            assert!(poll(root.path()).is_err());
        }
        assert_eq!(fs::read(&collision).unwrap(), b"do not repair");
        let (root, mine) = sandbox();
        fs::create_dir_all(mine.parent().unwrap()).unwrap();
        fs::write(&mine, b"do not repair").unwrap();
        assert!(poll(root.path()).is_err());
        assert_eq!(fs::read(&mine).unwrap(), b"do not repair");
    }

    #[test]
    fn incomplete_item_pairs_are_not_reported_as_an_empty_bin() {
        for name in ["$RONLY", "$IONLY"] {
            let (root, mine) = sandbox();
            fs::create_dir_all(&mine).unwrap();
            fs::write(mine.join(name), meta()).unwrap();
            assert!(poll(root.path()).is_err());
            assert!(list_bin(&mine, &mut |_| true).is_err());
            assert_eq!(fs::read(mine.join(name)).unwrap(), meta());
        }
    }

    #[test]
    fn malformed_and_oversize_records_survive_repeated_polling_and_manual_open() {
        let mut truncated = meta();
        truncated.pop();
        let mut oversized_length = meta();
        oversized_length[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
        for invalid in [
            Vec::new(),
            vec![0; 32],
            truncated,
            oversized_length,
            vec![0; MAX_RECORD + 1],
        ] {
            let (root, mine) = sandbox();
            pair(&mine, &invalid);
            for _ in 0..12 {
                assert!(poll(root.path()).is_err());
            }
            assert!(list_bin(&mine, &mut |_| true).is_err());
            assert_eq!(fs::read(mine.join("$IABC123.txt")).unwrap(), invalid);
            assert_eq!(fs::read(mine.join("$RABC123.txt")).unwrap(), b"keep");
            assert_eq!(fs::read_dir(&mine).unwrap().count(), 2);
        }
    }

    #[test]
    fn a_damaged_drive_does_not_mask_good_drives_or_enable_empty() {
        let (bad, broken) = sandbox();
        let (good, readable) = sandbox();
        pair(&broken, b"partial record");
        pair(&readable, &meta());
        for roots in [
            [bad.path().to_path_buf(), good.path().to_path_buf()],
            [good.path().to_path_buf(), bad.path().to_path_buf()],
        ] {
            assert!(status(&roots, SID).is_err());
            let mut seen = Vec::new();
            let result = inspect(&roots, SID, |dir| {
                list_bin(dir, &mut |items| {
                    seen.extend(items);
                    true
                })
            });
            assert!(result.is_err());
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].name, "entry.txt");
        }
    }
}
