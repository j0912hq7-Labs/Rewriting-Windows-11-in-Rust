//! Presentation policy for exact built-in shortcuts in the presentation layer.
//! Only an exact built-in path *and* the original link bytes are an identity.
//! Do not filter user shortcuts or low-level file I/O. Search has a separate utility policy.
use arke_core::{IoEvent, SearchResults};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
};

const ADMIN: &str = r"\programdata\microsoft\windows\start menu\programs\administrative tools";
const WINX: &str = r"\users\default\appdata\local\microsoft\windows\winx\group3";
const MAX_LINK: u64 = 128 * 1024;

// Restored and baseline hashes from evidence/client26/frontends/same-disk.json.
const APPROVED: [(&str, &str, &str); 9] = [
    (
        ADMIN,
        "disk cleanup.lnk",
        "B1085DA2D41E01BE689D6B1B22D0E89D80BB045D76B53969D5D8AE89DE38EF92",
    ),
    (
        ADMIN,
        "event viewer.lnk",
        "F0C114FFD691908868060E5CE700D67C86AB721B70599272CC12C06711F5F6B9",
    ),
    (
        ADMIN,
        "memory diagnostics tool.lnk",
        "23FF6A2477AA3A787D59B99D698E01855D3349D43B6918460F286A4560E48E49",
    ),
    (
        ADMIN,
        "odbc data sources (32-bit).lnk",
        "19233F4E52D557210FC9BB78DABA01AE3D506F535B254635EE7DD96A4FD269FB",
    ),
    (
        ADMIN,
        "odbc data sources (64-bit).lnk",
        "66D52FD163003EE986D9F9AD824748A898808B217857AF7F66EAF526E3CD5032",
    ),
    (
        ADMIN,
        "recoverydrive.lnk",
        "BD99DE5ACCC202B64AAB92060C0BCCC1DF12052B4E7784222746E955D9A0FBBE",
    ),
    (
        ADMIN,
        "dfrgui.lnk",
        "DA4598C4C25B914E5F17432C0FE17A00ED74B55D66CFD48289EDB2A85C935853",
    ),
    (
        ADMIN,
        "iscsi initiator.lnk",
        "53E4CB9946FA4618B3DD8FFC913F88CE1D75CBFDDF0EC9B653F38008120364CD",
    ),
    (
        WINX,
        "07 - event viewer.lnk",
        "60E2965C8F44800F649A9555B713E0D703423445F21ECC23BBAB148FCBA677D5",
    ),
];

fn named(leaf: &str) -> bool {
    leaf.len() <= 48
        && leaf.as_bytes().get(leaf.len().saturating_sub(4)) == Some(&b'.')
        && APPROVED
            .iter()
            .any(|&(_, name, _)| name.eq_ignore_ascii_case(leaf))
}

fn system_drive() -> Option<u8> {
    static DRIVE: OnceLock<Option<u8>> = OnceLock::new();
    *DRIVE.get_or_init(|| {
        let system = super::session::system_directory().ok()?;
        let drive = *system.as_bytes().first()?;
        (drive.is_ascii_alphabetic() && system.get(1..3) == Some(":\\")).then_some(drive)
    })
}

fn known_directory(path: &Path, drive: u8) -> Option<&'static str> {
    let raw = path.to_str()?;
    let raw = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    let (volume, tail) = raw.split_at_checked(2)?;
    let [letter, b':'] = volume.as_bytes() else {
        return None;
    };
    if !letter.eq_ignore_ascii_case(&drive) {
        return None;
    }
    let tail = tail.trim_end_matches(['/', '\\']).replace('/', "\\");
    [ADMIN, WINX]
        .into_iter()
        .find(|dir| dir.eq_ignore_ascii_case(&tail))
}

fn expected(path: &Path, drive: u8) -> Option<&'static str> {
    let leaf = path.file_name()?.to_str()?;
    let dir = known_directory(path.parent()?, drive)?;
    APPROVED.iter().find_map(|&(folder, name, hash)| {
        (folder == dir && name.eq_ignore_ascii_case(leaf)).then_some(hash)
    })
}

fn fingerprint(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hash, "{byte:02X}").expect("String formatting is infallible");
    }
    hash
}

fn original(path: &Path, hash: &str) -> std::io::Result<bool> {
    // A redirected folder or a symlink is never the stock shortcut location.
    for parent in path.ancestors().skip(1) {
        let attrs = fs::symlink_metadata(parent)?.file_attributes();
        if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Ok(false);
        }
    }
    let mut link = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let meta = link.metadata()?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || meta.len() == 0
        || meta.len() > MAX_LINK
    {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    (&mut link).take(MAX_LINK + 1).read_to_end(&mut bytes)?;
    Ok(bytes.len() as u64 == meta.len() && fingerprint(&bytes) == hash)
}

fn considered(leaf: &str) -> bool {
    if super::update_entries::applies() {
        leaf.eq_ignore_ascii_case("RecoveryDrive.lnk")
    } else {
        super::uses_rust_management() && named(leaf)
    }
}

pub(crate) fn omit(path: &Path) -> bool {
    if !path.file_name().and_then(|n| n.to_str()).is_some_and(considered) {
        return false;
    }
    system_drive()
        .and_then(|drive| expected(path, drive))
        .is_some_and(|hash| original(path, hash).unwrap_or(false))
}

pub(crate) fn omit_in_search(path: &Path) -> bool {
    omit(path) || super::update_entries::indexed_tool(path)
}

pub(crate) fn candidate_limit(limit: usize) -> usize {
    if super::update_entries::applies() {
        limit.saturating_add(super::update_entries::EXTRA_HITS)
    } else if super::uses_rust_management() {
        limit.saturating_add(APPROVED.len())
    } else {
        limit
    }
}

/// Whether [`Listing::filter`] has anything to look at in `folder`. String handling only.
pub(crate) fn filters(folder: &Path) -> bool {
    (super::uses_rust_management() || super::update_entries::applies())
        && system_drive().is_some_and(|drive| known_directory(folder, drive).is_some())
}

// Executed by DirService's worker or watcher. Keep model sorting and file
// operations unchanged. A replaced link returns as soon as its identity changes.
#[derive(Default)]
pub(crate) struct Listing {
    dir: Mutex<Option<(u64, Option<PathBuf>)>>,
}

impl Listing {
    pub(crate) fn filter(&self, mut event: IoEvent) -> IoEvent {
        if !super::uses_rust_management() && !super::update_entries::applies() {
            return event;
        }
        match &mut event {
            IoEvent::Listing {
                generation,
                path,
                entries,
                ..
            } => {
                let special =
                    system_drive().is_some_and(|drive| known_directory(path, drive).is_some());
                {
                    let mut current = self.dir.lock();
                    if current
                        .as_ref()
                        .is_none_or(|(prior, _)| *prior <= *generation)
                    {
                        *current = Some((*generation, special.then(|| path.clone())));
                    }
                }
                if special {
                    Arc::make_mut(entries)
                        .retain(|entry| !considered(&entry.name) || !omit(&path.join(&*entry.name)));
                }
            }
            IoEvent::Delta { generation, delta } => {
                let path = self.dir.lock().as_ref().and_then(|(prior, path)| {
                    if *prior == *generation {
                        path.clone()
                    } else {
                        None
                    }
                });
                if let Some(path) = path {
                    delta.upserts.retain(|entry| {
                        if considered(&entry.name) && omit(&path.join(&*entry.name)) {
                            delta.removed.push(Arc::clone(&entry.name));
                            false
                        } else {
                            true
                        }
                    });
                }
            }
            _ => {}
        }
        event
    }
}

// SearchService also invokes this on a worker, before any GPUI dispatch.
pub(crate) fn search(mut results: SearchResults) -> SearchResults {
    let candidate = |name: &str| considered(name) || super::update_entries::indexed_name(name);
    if !results.hits.iter().any(|hit| candidate(&hit.entry.name)) {
        return results;
    }
    let n = results.hits.len();
    let split = n.saturating_sub(results.similar);
    let mut index = 0;
    Arc::make_mut(&mut results.hits).retain(|hit| {
        let omit = candidate(&hit.entry.name)
            && omit_in_search(&results.root.join(&*hit.rel));
        if omit && index >= split {
            results.similar -= 1;
        }
        index += 1;
        !omit
    });
    results.matched = results
        .matched
        .saturating_sub(u32::try_from(n - results.hits.len()).unwrap_or(u32::MAX));
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_link_policy_is_exact_and_volume_bound() {
        assert_eq!(APPROVED.len(), 9);
        for (dir, leaf, hash) in APPROVED {
            assert!(named(leaf));
            assert_eq!(hash.len(), 64);
            assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
            let file = format!(r"C:{dir}\{leaf}");
            assert_eq!(expected(Path::new(&file), b'C'), Some(hash));
            let extended = format!(r"\\?\{}", file.to_ascii_uppercase());
            assert_eq!(expected(Path::new(&extended), b'c'), Some(hash));
            assert_eq!(expected(Path::new(&file), b'D'), None);
            for other in [
                format!(r"C:\Users\qa\Desktop\{leaf}"),
                format!(
                    r"C:\Users\qa\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Administrative Tools\{leaf}"
                ),
                format!(r"C:\Users\qa\AppData\Local\Microsoft\Windows\WinX\Group3\{leaf}"),
                format!(r"C:{dir}\Copy\{leaf}"),
                format!(r"C:{dir}\{leaf}.txt"),
                format!(r"\\server\share{dir}\{leaf}"),
            ] {
                assert_eq!(expected(Path::new(&other), b'C'), None);
            }
        }
        for target in [
            r"C:\Windows\System32\eventvwr.exe",
            r"C:\Windows\System32\cleanmgr.exe",
            r"C:\Windows\System32\eventvwr.msc",
            r"C:\Windows\System32\mmc.exe",
        ] {
            assert!(!omit(Path::new(target)));
        }
    }

    /// A window opened on one of these folders lists it once its pane is there, so nothing it
    /// finds skips the filter; every other folder may be listed ahead.
    #[test]
    fn only_the_policy_folders_wait_for_their_pane() {
        let managed =
            super::super::uses_rust_management() || super::super::update_entries::applies();
        let drive = char::from(system_drive().expect("a system drive"));
        for dir in [ADMIN, WINX] {
            assert_eq!(
                filters(Path::new(&format!("{drive}:{dir}"))),
                managed,
                "{dir}"
            );
        }
        for other in [r"C:\Windows", r"\\server\share", "archive://C:/a.zip!"] {
            assert!(!filters(Path::new(other)), "{other}");
        }
    }

    #[test]
    fn changing_link_bytes_revokes_a_match() {
        let dir = tempfile::tempdir().expect("temporary test location");
        let file = dir.path().join("event viewer.lnk");
        let bytes = br"C:\Windows\System32\eventvwr.exe";
        fs::write(&file, bytes).unwrap();
        let hash = fingerprint(bytes);
        assert!(original(&file, &hash).unwrap());
        assert!(!omit(&file));
        fs::write(&file, b"customized by user").unwrap();
        assert!(!original(&file, &hash).unwrap());
        fs::write(&file, b"").unwrap();
        assert!(!original(&file, &hash).unwrap());
        assert!(!omit(&file));
    }

    #[test]
    fn overfetch_only_on_the_managed_line() {
        let delta = match env!("S2C_WINDOWS_BUILD") {
            "29716" => super::super::update_entries::EXTRA_HITS,
            "26100" => 9,
            _ => 0,
        };
        assert_eq!(candidate_limit(31), 31 + delta);
        assert_eq!(candidate_limit(usize::MAX), usize::MAX);
    }
}
