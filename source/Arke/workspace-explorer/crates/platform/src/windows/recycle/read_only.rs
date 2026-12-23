//! Passive status for the desktop. No shell objects, prompts, changes to the
//! user's bin, or traversal of deleted payloads. An unreadable bin is unknown.
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{
    ERROR_CANT_ACCESS_FILE, ERROR_INVALID_DATA, ERROR_NO_TOKEN, ERROR_PATH_NOT_FOUND,
    ERROR_UNRECOGNIZED_VOLUME, FVE_E_LOCKED_VOLUME, HANDLE,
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

fn is_invalid(error: &io::Error) -> bool {
    error.raw_os_error() == invalid().raw_os_error()
}

/// A drive that is locked by BitLocker or not formatted. Nobody can list, restore or empty
/// anything on it now, and Windows passes over it too: the user is not told each time that its
/// bin can't be read, and the other drives' say whether the bin is empty.
fn is_closed(error: &io::Error) -> bool {
    error.raw_os_error().is_some_and(|code| {
        code == FVE_E_LOCKED_VOLUME.0 || code == ERROR_UNRECOGNIZED_VOLUME.0.cast_signed()
    })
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
        Err(e) if e.kind() == io::ErrorKind::NotFound || is_closed(&e) => return Ok(None),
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
fn record(path: &Path, now: String, is_dir: bool) -> io::Result<RecycledItem> {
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

/// The part of an item's name in the bin that its record shares: `$RABC123.txt` has `ABC123.txt`.
/// `None` for records and other files.
pub(super) fn tag_of(name: &OsStr) -> io::Result<Option<&str>> {
    let name = name.to_str().ok_or_else(invalid)?;
    match name.strip_prefix("$R") {
        // Nothing the bin's names have, though it isn't nothing either.
        Some("") => Err(invalid()),
        tag => Ok(tag),
    }
}

/// The item `$R{tag}` of the bin at `dir`, as its record tells it. Where that is damaged or gone,
/// the item has its name in the bin and no place to go back to (S2C): Windows doesn't list such a
/// one, nor empty it with the others. `None` once it has left the bin.
pub(super) fn item(dir: &Path, tag: &str, is_dir: bool) -> io::Result<Option<RecycledItem>> {
    let name = format!("$R{tag}");
    let payload = dir.join(&name);
    let now = payload.to_string_lossy().into_owned();
    match record(&dir.join(format!("$I{tag}")), now.clone(), is_dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound || is_invalid(&e) => {}
        read => return read.map(Some),
    }
    let size = match fs::symlink_metadata(arke_core::path::verbatim(&payload)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        // A folder's total isn't known without its record.
        found => found.ok().filter(|_| !is_dir).map_or(0, |meta| meta.len()),
    };
    Ok(Some(RecycledItem {
        now,
        name,
        from: PathBuf::new(),
        deleted: None,
        size,
        is_dir,
    }))
}

/// Whether the bin has an item ([`item`]). What can't be read only matters where nothing else is
/// there: the answer isn't "empty" then. A record whose item is gone (restored or purged by a
/// program that left it behind) counts for nothing, and Windows doesn't show it either.
fn contains_item(dir: &Path) -> io::Result<bool> {
    let mut unreadable = None;
    for entry in fs::read_dir(dir)? {
        match tag_of(&entry?.file_name()) {
            Ok(Some(_)) => return Ok(true),
            Ok(None) => {}
            Err(error) => {
                unreadable.get_or_insert(error);
            }
        }
    }
    unreadable.map_or(Ok(false), Err)
}

/// Whether any local fixed drive has an item of this user's. A drive that can't be read
/// only matters where no other one has any. No namespace fallback is permitted for an automatic
/// desktop update.
pub fn passive_status() -> io::Result<bool> {
    let sid =
        user_sid().ok_or_else(|| io::Error::from_raw_os_error(ERROR_NO_TOKEN.0.cast_signed()))?;
    status(&bin_drives(), &sid)
}

fn status(drives: &[std::path::PathBuf], sid: &str) -> io::Result<bool> {
    let mut full = false;
    let read = inspect(drives, sid, |dir| {
        full = contains_item(dir)?;
        Ok(!full)
    });
    if full { Ok(true) } else { read.map(|()| false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::fast_recycle::encode;
    use crate::windows::recycle::list_bin;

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
        assert!(poll(root.path()).unwrap(), "its item is there");
        let error = list_bin(&mine, &mut |_| true).unwrap_err();
        assert_eq!(error.raw_os_error(), Some(32));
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

    /// It has its name in the bin, and no place to go back to.
    #[test]
    fn an_item_without_its_record_is_not_reported_as_an_empty_bin() {
        let (root, mine) = sandbox();
        fs::create_dir_all(mine.join("$RFOLDER")).unwrap();
        fs::write(mine.join("$RONLY.txt"), b"keep").unwrap();
        assert!(poll(root.path()).unwrap());
        let (mut items, unread) = listed(&mine);
        items.sort_by(|a, b| a.name.cmp(&b.name));
        assert!(!unread);
        let told: Vec<_> = items
            .iter()
            .map(|i| (i.name.as_str(), i.has_origin(), i.size, i.is_dir))
            .collect();
        assert_eq!(
            told,
            [
                ("$RFOLDER", false, 0, true),
                ("$RONLY.txt", false, 4, false)
            ]
        );
        assert_eq!(items[1].now, mine.join("$RONLY.txt").to_string_lossy());
        assert_eq!(fs::read(mine.join("$RONLY.txt")).unwrap(), b"keep");
    }

    /// Not a name an item has: said, and not called empty.
    #[test]
    fn a_bare_prefix_is_no_item_and_not_an_empty_bin() {
        let (root, mine) = sandbox();
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("$R"), meta()).unwrap();
        assert!(poll(root.path()).is_err());
        assert_eq!(names(&mine), (vec![], true));
    }

    /// What is listed, and whether something couldn't be read.
    fn listed(dir: &Path) -> (Vec<RecycledItem>, bool) {
        let mut seen = Vec::new();
        let read = list_bin(dir, &mut |items| {
            seen.extend(items);
            true
        });
        (seen, read.is_err())
    }

    /// The names listed, in order, and whether something couldn't be read.
    fn names(dir: &Path) -> (Vec<String>, bool) {
        let (items, unread) = listed(dir);
        let mut names: Vec<String> = items.into_iter().map(|item| item.name).collect();
        names.sort();
        (names, unread)
    }

    /// Records whose items are gone stay behind in everyday use. They hid the items after them
    /// from the desktop, whose "Empty Recycle Bin" stayed greyed then.
    #[test]
    fn a_record_left_behind_neither_counts_nor_is_in_the_way() {
        let (root, mine) = sandbox();
        fs::create_dir_all(&mine).unwrap();
        for left in ["$IAAAAAA.txt", "$IZZZZZZ"] {
            fs::write(mine.join(left), meta()).unwrap();
        }
        assert!(!poll(root.path()).unwrap());
        assert_eq!(names(&mine), (vec![], false));
        pair(&mine, &meta());
        assert!(poll(root.path()).unwrap());
        assert_eq!(names(&mine), (vec!["entry.txt".to_owned()], false));
        assert_eq!(fs::read_dir(&mine).unwrap().count(), 4, "nothing is tidied");
    }

    /// Whichever comes first in the folder: a damaged record, a payload without one, and a name
    /// that isn't Unicode don't hide the good item (#2444).
    #[test]
    fn what_cannot_be_read_does_not_hide_a_good_item() {
        use std::os::windows::ffi::OsStringExt as _;
        for tag in ["AAAAAA", "ZZZZZZ"] {
            let odd = |start: &str| {
                let units = start.encode_utf16().chain([0xD800]);
                std::ffi::OsString::from_wide(&units.collect::<Vec<u16>>())
            };
            let damage: [&dyn Fn(&Path); 3] = [
                &|dir| {
                    fs::write(dir.join(format!("$I{tag}")), b"cut").unwrap();
                    fs::write(dir.join(format!("$R{tag}")), b"keep").unwrap();
                },
                &|dir| fs::write(dir.join(format!("$R{tag}")), b"keep").unwrap(),
                &|dir| fs::write(dir.join(odd(&format!("$R{tag}."))), b"keep").unwrap(),
            ];
            for (kind, damage) in damage.into_iter().enumerate() {
                let (root, mine) = sandbox();
                pair(&mine, &meta());
                damage(&mine);
                assert!(poll(root.path()).unwrap(), "{tag} {kind}");
                // The first two can be deleted for good; a name that isn't Unicode is said.
                let mut there = vec!["entry.txt".to_owned()];
                if kind != 2 {
                    there.insert(0, format!("$R{tag}"));
                }
                assert_eq!(names(&mine), (there, kind == 2), "{tag} {kind}");
                fs::remove_file(mine.join("$RABC123.txt")).unwrap();
                fs::remove_file(mine.join("$IABC123.txt")).unwrap();
                assert!(poll(root.path()).unwrap_or(true), "{tag} {kind}: not empty");
            }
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
                assert!(poll(root.path()).unwrap());
            }
            assert_eq!(names(&mine), (vec!["$RABC123.txt".to_owned()], false));
            assert_eq!(fs::read(mine.join("$IABC123.txt")).unwrap(), invalid);
            assert_eq!(fs::read(mine.join("$RABC123.txt")).unwrap(), b"keep");
            assert_eq!(fs::read_dir(&mine).unwrap().count(), 2);
        }
    }

    /// A locked or unformatted drive has no bin for now; one that is damaged, asleep or refuses
    /// this user is told.
    #[test]
    fn a_locked_drive_has_no_bin_to_complain_about() {
        for (code, closed) in [
            (0x8031_0000_u32, true),
            (1005, true),
            (5, false),
            (21, false),
            (1392, false),
            (1393, false),
        ] {
            let error = io::Error::from_raw_os_error(code.cast_signed());
            assert_eq!(is_closed(&error), closed, "{code:#x}");
        }
    }

    /// A drive that is damaged stays so: the items on the others can be emptied all the same.
    #[test]
    fn a_damaged_drive_does_not_mask_the_items_of_good_ones() {
        let (bad, broken) = sandbox();
        let (good, readable) = sandbox();
        let (empty, _) = sandbox();
        fs::create_dir_all(broken.parent().unwrap()).unwrap();
        fs::write(&broken, b"not a folder").unwrap();
        pair(&readable, &meta());
        let (bad, good, empty) = (bad.path(), good.path(), empty.path());
        for roots in [[bad, empty], [empty, bad]] {
            let roots = roots.map(Path::to_path_buf);
            assert!(status(&roots, SID).is_err(), "not known to be empty");
        }
        for roots in [[bad, good], [good, bad]] {
            let roots = roots.map(Path::to_path_buf);
            assert!(status(&roots, SID).unwrap());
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
