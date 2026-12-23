//! What Windows has under a name: the folders it keeps for the user and the system
//! (`shell:Downloads`, `shell:Common Startup`), wherever they were moved to, and the places that
//! are no folder on a disk (`shell:Libraries`, `::{CLSID}`).

use std::path::PathBuf;

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegOpenKeyExW};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    FOLDERID_Libraries, IKnownFolder, IKnownFolderManager, KF_FLAG_DONT_VERIFY, KnownFolderManager,
    SHGetNameFromIDList, SHParseDisplayName, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING,
    SIGDN_FILESYSPATH,
};
use windows::core::{HSTRING, Owned, PWSTR};

use super::taskbar_pins::ComGuard;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// A folder on a disk. It need not be there.
    Folder(PathBuf),
    /// Something only Windows' own window shows, by the name it is opened with.
    Virtual(String),
}

/// Names people type that Windows has under another one.
const ALSO: [(&str, &str); 8] = [
    ("documents", "Personal"),
    ("pictures", "My Pictures"),
    ("music", "My Music"),
    ("videos", "My Video"),
    ("saved games", "SavedGames"),
    ("localappdata", "Local AppData"),
    ("program files", "ProgramFiles"),
    ("program files x86", "ProgramFilesX86"),
];

/// Where `target` (`shell:name`, `shell:name\below`, `::{CLSID}`) leads. `None`: Windows has
/// nothing under that name.
pub(super) fn find(target: &str) -> Option<Place> {
    let _com = ComGuard::init();
    known_folder(target)
        .map(Place::Folder)
        .or_else(|| parsed(target))
}

/// The folder Windows keeps under the name, which it knows without looking for the folder: the
/// drive or server it was moved to may be away.
fn known_folder(target: &str) -> Option<PathBuf> {
    let (scheme, name) = target.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("shell") || name.starts_with(':') {
        return None;
    }
    let (name, below) = name.split_once('\\').unwrap_or((name, ""));
    let name = name.trim();
    let name = ALSO
        .iter()
        .find(|(typed, _)| typed.eq_ignore_ascii_case(name))
        .map_or(name, |(_, own)| own);
    // SAFETY: COM runs on this thread; the class is one of Windows' own.
    let folders: IKnownFolderManager =
        unsafe { CoCreateInstance(&KnownFolderManager, None, CLSCTX_INPROC_SERVER) }.ok()?;
    // SAFETY: a live object and a name that ends with a NUL.
    let folder: IKnownFolder = unsafe { folders.GetFolderByName(&HSTRING::from(name)) }.ok()?;
    // Libraries are files that stand for folders elsewhere, and only Windows shows them as such.
    // SAFETY: a live object.
    if unsafe { folder.GetId() }.ok()? == FOLDERID_Libraries {
        return None;
    }
    // SAFETY: a live object; the text is ours and freed by `text`. Places without a folder have no
    // path.
    let path = unsafe { folder.GetPath(KF_FLAG_DONT_VERIFY.0 as u32) }.ok()?;
    let path = PathBuf::from(text(path)?);
    let library = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("library-ms"));
    (!library).then(|| {
        if below.is_empty() {
            path
        } else {
            path.join(below)
        }
    })
}

/// What Windows itself reads under the name.
fn parsed(target: &str) -> Option<Place> {
    let mut item: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: the name ends with a NUL, the item is a place for the answer.
    unsafe { SHParseDisplayName(&HSTRING::from(target), None, &mut item, 0, None) }.ok()?;
    let name = |kind: SIGDN| {
        // SAFETY: the item was just made for us and is freed below.
        unsafe { SHGetNameFromIDList(item, kind) }
            .ok()
            .and_then(text)
    };
    let place = name(SIGDN_FILESYSPATH)
        .map(|path| Place::Folder(path.into()))
        .or_else(|| {
            name(SIGDN_DESKTOPABSOLUTEPARSING)
                .filter(|name| registered(name))
                .map(Place::Virtual)
        });
    // SAFETY: made by SHParseDisplayName with the allocator of COM; not used after this.
    unsafe { CoTaskMemFree(Some(item.cast_const().cast())) };
    place
}

/// Whether the classes in a name like `::{CLSID}\::{CLSID}` are there: Windows reads such a name
/// with any number in it.
fn registered(name: &str) -> bool {
    name.split('\\')
        .filter_map(|part| part.strip_prefix("::"))
        .all(|class| {
            let mut key = HKEY::default();
            let path = HSTRING::from(format!(r"CLSID\{class}"));
            // SAFETY: the path ends with a NUL, the key is a place for the answer.
            let opened =
                unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, &path, None, KEY_READ, &mut key) };
            if opened.is_err() {
                return false;
            }
            // SAFETY: just opened for us, closed once.
            drop(unsafe { Owned::new(key) });
            true
        })
}

/// Takes over a text the shell made for us.
fn text(made: PWSTR) -> Option<String> {
    // SAFETY: the shell's texts end with a NUL.
    let text = unsafe { made.to_string() }.ok();
    // SAFETY: made with the allocator of COM; not used after this.
    unsafe { CoTaskMemFree(Some(made.0.cast_const().cast())) };
    text.filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::super::managed_shortcut::known;
    use super::*;
    use windows::Win32::UI::Shell as shell;

    fn folder(name: &str) -> Option<PathBuf> {
        match find(name) {
            Some(Place::Folder(path)) => Some(path),
            _ => None,
        }
    }

    /// A name leads to where Windows has the folder now, not to where it was made: Downloads may
    /// have been moved to another drive.
    #[test]
    fn a_name_leads_to_where_windows_has_the_folder() {
        for (name, id) in [
            ("shell:Desktop", &shell::FOLDERID_Desktop),
            ("shell:Downloads", &shell::FOLDERID_Downloads),
            ("SHELL:downloads", &shell::FOLDERID_Downloads),
            ("shell:Personal", &shell::FOLDERID_Documents),
            ("shell:documents", &shell::FOLDERID_Documents),
            ("shell:Pictures", &shell::FOLDERID_Pictures),
            ("shell:My Video", &shell::FOLDERID_Videos),
            ("shell:saved games", &shell::FOLDERID_SavedGames),
            ("shell:LocalAppData", &shell::FOLDERID_LocalAppData),
            ("shell:Program Files", &shell::FOLDERID_ProgramFiles),
            ("shell:Contacts", &shell::FOLDERID_Contacts),
            ("shell:Links", &shell::FOLDERID_Links),
            ("shell:Startup", &shell::FOLDERID_Startup),
            ("shell:Fonts", &shell::FOLDERID_Fonts),
        ] {
            let path = known(id);
            assert!(path.is_some(), "{name}");
            assert_eq!(folder(name), path, "{name}");
        }
        let music = known(&shell::FOLDERID_Downloads).unwrap().join("Music");
        assert_eq!(folder(r"shell:Downloads\Music"), Some(music));
        // Also when it isn't there: the window says so by its path.
        let startup = folder("shell:Common Startup").unwrap();
        assert!(
            startup.ends_with(r"Start Menu\Programs\Startup"),
            "{startup:?}"
        );
    }

    #[test]
    fn a_place_that_is_no_folder_is_left_to_windows() {
        let libraries = "::{031E4825-7B94-4DC3-B131-E946B44C8DD5}";
        for (name, place) in [
            ("shell:Libraries", libraries),
            (libraries, libraries),
            (
                "shell:NetworkPlacesFolder",
                "::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
            ),
        ] {
            assert_eq!(find(name), Some(Place::Virtual(place.into())), "{name}");
        }
        for name in [
            "shell:nonsense",
            "shell:",
            "shell:::{00000000-1111-2222-3333-444444444444}",
        ] {
            assert_eq!(find(name), None, "{name}");
        }
    }
}
