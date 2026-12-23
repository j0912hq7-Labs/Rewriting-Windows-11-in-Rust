//! The icon of a document: the one its type has now.
//!
//! The shell reads a type once per process and answers out of that memory from then on. Measured
//! on build 29706, with a type that was given to another program: `SHGetFileInfoW`, `IExtractIconW`
//! and `IShellItemImageFactory` keep the first program's icon, after `SHCNE_ASSOCCHANGED` too.
//! `AssocQueryStringW` follows at once, and what it names is what the shell draws: the same pixels
//! for all 677 types registered there with a plain icon place. So the place is asked for here, and
//! the icon taken from there. Only what looks at the file itself is left to the shell.

use std::collections::BTreeMap;
use std::path::Path;

use parking_lot::Mutex;
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR, ASSOCSTR_DEFAULTICON, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW,
    SHGSI_ICON, SHGSI_LARGEICON, SHGSI_SMALLICON, SHGetStockIconInfo, SHSTOCKICONINFO,
    SIID_DOCNOASSOC,
};
use windows::Win32::UI::WindowsAndMessaging::CreateIcon;
use windows::core::{PCWSTR, PWSTR};

use super::ffi::{self, HICON, wide};

/// Where the icon of a type lies.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// A file with icons, and which one.
    Icon(String, i32),
    /// A packaged app names a picture in its package (`@{…}`).
    Picture(String),
    /// Nothing is registered: the blank page.
    Nowhere,
    /// In each file, or a handler looks at it.
    InTheFile,
}

/// The places last asked for, by extension: what is on show.
static SHOWN: Mutex<BTreeMap<String, Place>> = Mutex::new(BTreeMap::new());
/// More types than that are in no folder anyone looks at.
const SHOWN_MAX: usize = 512;

impl Place {
    /// The place for files of `ext` (`.jpg`), as Windows has it at this moment.
    fn of(ext: &str) -> Self {
        Self::from_answers(
            asked(ext, ASSOCSTR_SHELLEXTENSION, Some("IconHandler")).is_some(),
            asked(ext, ASSOCSTR_DEFAULTICON, None),
        )
    }

    fn from_answers(handler: bool, place: Option<String>) -> Self {
        let place = place.unwrap_or_default();
        let place = place.trim();
        if handler || place.contains("%1") {
            Self::InTheFile
        } else if place.is_empty() {
            Self::Nowhere
        } else if place.starts_with('@') {
            Self::Picture(place.to_owned())
        } else {
            let (file, index) =
                super::desktop::parse_icon_location(&ffi::expand_env_strings(place));
            Self::Icon(file, index)
        }
    }

    fn load(&self, large: bool) -> HICON {
        match self {
            Self::Icon(file, index) => ffi::extract_file_icon_at(file, *index, large),
            Self::Picture(name) => picture(name, if large { 48 } else { 16 }),
            Self::Nowhere => blank_page(large),
            Self::InTheFile => std::ptr::null_mut(),
        }
    }
}

/// The icon for the document `path`; `None` when the shell must look at the file, or nothing can
/// be read at the place. The caller destroys it.
pub(super) fn get(path: &str, large: bool) -> Option<HICON> {
    let ext = Path::new(path).extension()?.to_str()?;
    let ext = format!(".{}", ext.to_lowercase());
    let place = Place::of(&ext);
    let icon = place.load(large);
    remember(ext, place);
    (!icon.is_null()).then_some(icon)
}

/// `ext` is on show with the icon at `place`.
fn remember(ext: String, place: Place) {
    let mut shown = SHOWN.lock();
    if shown.len() < SHOWN_MAX || shown.contains_key(&ext) {
        shown.insert(ext, place);
    }
}

/// Whether a type that was asked for has its icon elsewhere by now. True once for each change.
pub(super) fn moved() -> bool {
    let known: Vec<String> = SHOWN.lock().keys().cloned().collect();
    let mut moved = false;
    for ext in known {
        // Asked without the lock: it takes a fraction of a millisecond each time.
        let now = Place::of(&ext);
        if let Some(place) = SHOWN.lock().get_mut(&ext)
            && *place != now
        {
            log::info!("s2c-desktop: {ext} files have another icon now");
            *place = now;
            moved = true;
        }
    }
    moved
}

/// What Windows answers about files of `ext` (`.jpg`); `extra` narrows some questions down.
fn asked(ext: &str, what: ASSOCSTR, extra: Option<&str>) -> Option<String> {
    let ext = wide(ext);
    let extra = extra.map(wide);
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: the names are NUL-terminated and outlive the call; the buffer holds `len` characters.
    let answer = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            what,
            PCWSTR(ext.as_ptr()),
            extra
                .as_ref()
                .map_or(PCWSTR::null(), |e| PCWSTR(e.as_ptr())),
            Some(PWSTR(buffer.as_mut_ptr())),
            &raw mut len,
        )
    };
    answer
        .is_ok()
        .then(|| ffi::from_wide_nul(&buffer))
        .filter(|answer| !answer.trim().is_empty())
}

fn blank_page(large: bool) -> HICON {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    let size = if large {
        SHGSI_LARGEICON
    } else {
        SHGSI_SMALLICON
    };
    // SAFETY: a writable structure with its size set. The caller owns the icon.
    match unsafe { SHGetStockIconInfo(SIID_DOCNOASSOC, SHGSI_ICON | size, &raw mut info) } {
        Ok(()) => info.hIcon.0,
        Err(_) => std::ptr::null_mut(),
    }
}

/// Largest picture that is read: a package's logos are a few kilobytes.
const PICTURE_MAX: u64 = 4 * 1024 * 1024;

/// The picture a packaged app names for its type (`@{package?ms-resource://…}`), `px` wide.
fn picture(name: &str, px: u32) -> HICON {
    let file = ffi::load_indirect_string(name).unwrap_or_default();
    if file.is_empty() || std::fs::metadata(&file).is_ok_and(|m| m.len() > PICTURE_MAX) {
        return std::ptr::null_mut();
    }
    std::fs::read(&file)
        .ok()
        .and_then(|bytes| arke_core::thumbs::decode_thumbnail(&bytes, px).ok())
        .map_or(std::ptr::null_mut(), |picture| {
            icon_of(&picture.rgba, picture.width, picture.height)
        })
}

/// An icon of `rgba` pixels (not premultiplied).
fn icon_of(rgba: &[u8], width: u32, height: u32) -> HICON {
    let mut colors = rgba.to_vec();
    for pixel in colors.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    // One bit per pixel, rows of whole words; the colours' own alpha says what is see-through.
    let mask = vec![0u8; (width.div_ceil(16) * 2 * height) as usize];
    if colors.len() != (width * height * 4) as usize || colors.is_empty() {
        return std::ptr::null_mut();
    }
    // SAFETY: both buffers hold `width` times `height` pixels in the depths given.
    let icon = unsafe {
        CreateIcon(
            None,
            width as i32,
            height as i32,
            1,
            32,
            mask.as_ptr(),
            colors.as_ptr(),
        )
    };
    icon.map_or(std::ptr::null_mut(), |icon| icon.0)
}

#[cfg(test)]
mod tests {
    use super::super::open_rules::registry::TestKey;
    use super::*;

    #[test]
    fn a_place_is_read_from_what_windows_answers() {
        let place = |text: &str| Place::from_answers(false, Some(text.to_owned()));
        assert_eq!(
            place(r"C:\Windows\System32\imageres.dll,-72"),
            Place::Icon(r"C:\Windows\System32\imageres.dll".into(), -72)
        );
        assert_eq!(
            place(r#""C:\Program Files\App\app.exe",3"#),
            Place::Icon(r"C:\Program Files\App\app.exe".into(), 3)
        );
        // A program without an icon for its documents: its own one.
        assert_eq!(
            place(r"C:\Windows\notepad.exe"),
            Place::Icon(r"C:\Windows\notepad.exe".into(), 0)
        );
        assert_eq!(place("%1"), Place::InTheFile);
        assert!(matches!(
            place("@{App_1.0?ms-resource://App/Files/a.png}"),
            Place::Picture(_)
        ));
        assert_eq!(Place::from_answers(false, None), Place::Nowhere);
        // A handler has the last word about each file, whatever else is registered.
        let both = Place::from_answers(true, Some(r"C:\Windows\System32\url.dll,5".into()));
        assert_eq!(both, Place::InTheFile);
    }

    #[test]
    fn what_is_registered_nowhere_is_a_blank_page_and_a_picture_becomes_an_icon() {
        for large in [true, false] {
            let icon = Place::Nowhere.load(large);
            assert!(!icon.is_null());
            drop(Owned(icon));
        }
        let red = [200u8, 10, 20, 255].repeat(20 * 20);
        let icon = Owned(icon_of(&red, 20, 20));
        assert_eq!(icon.pixel(10, 10), [20, 10, 200], "blue, green, red");
        assert!(icon_of(&red, 21, 20).is_null(), "fewer pixels than it says");
    }

    struct Owned(HICON);
    impl Drop for Owned {
        fn drop(&mut self) {
            // SAFETY: the test's own icon.
            let _ = unsafe { ffi::DestroyIcon(self.0) };
        }
    }
    impl Owned {
        /// The icon on white, 32 pixels wide: blue, green, red and a byte of nothing.
        fn drawn(&self) -> Vec<u8> {
            use windows::Win32::Graphics::Gdi::{
                BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
                DeleteDC, DeleteObject, PatBlt, SelectObject, WHITENESS,
            };
            use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON};
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 32,
                    biHeight: -32,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            // SAFETY: a picture in memory of the test's own; every object is freed below, and the
            // pixels are copied while the bitmap lives.
            unsafe {
                let dc = CreateCompatibleDC(None);
                let bitmap = CreateDIBSection(
                    Some(dc),
                    &raw const info,
                    DIB_RGB_COLORS,
                    &raw mut bits,
                    None,
                    0,
                )
                .unwrap();
                let before = SelectObject(dc, bitmap.into());
                assert!(PatBlt(dc, 0, 0, 32, 32, WHITENESS).as_bool());
                DrawIconEx(dc, 0, 0, HICON(self.0), 32, 32, 0, None, DI_NORMAL).unwrap();
                let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), 32 * 32 * 4).to_vec();
                SelectObject(dc, before);
                assert!(DeleteObject(bitmap.into()).as_bool());
                assert!(DeleteDC(dc).as_bool());
                pixels
            }
        }

        fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
            let at = (y * 32 + x) * 4;
            self.drawn()[at..at + 3].try_into().unwrap()
        }
    }

    const ALONE: &str = "S2C_TYPE_ICON_TEST";

    /// The default program changes while the shell runs. In a process of its own: the classes it
    /// looks at are the test's, for the whole process.
    #[test]
    fn the_icon_follows_the_default_program() {
        let me = std::env::current_exe().unwrap();
        let name = "s2c_shell::type_icon::tests::in_a_process_of_its_own";
        let done = std::process::Command::new(me)
            .args(["--exact", name, "--ignored", "--nocapture"])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(
            done.status.success(),
            "{said}\n{}",
            String::from_utf8_lossy(&done.stderr)
        );
        assert!(said.contains("1 passed"), "{said}");
    }

    #[test]
    #[ignore = "run by the_icon_follows_the_default_program, in a process of its own"]
    fn in_a_process_of_its_own() {
        use windows::Win32::System::Registry::{
            HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, RegOverridePredefKey,
        };
        if std::env::var_os(ALONE).is_none() {
            return;
        }
        let library = r"C:\Windows\System32\shell32.dll";
        let of = |index| Owned(ffi::extract_file_icon_at(library, index, true)).drawn();
        let key = TestKey::new("type_icon");
        for (class, index) in [("First", -16), ("Second", -44)] {
            key.set(
                &format!(r"{class}\DefaultIcon"),
                None,
                &format!("{library},{index}"),
            );
        }
        key.set(".s2ctype", None, "First");
        let classes = super::super::open_rules::registry::open(HKEY_CURRENT_USER, &key.path(""));
        let classes = classes.expect("the test's own key");
        // SAFETY: an open key; only this process sees its classes there.
        let here = unsafe { RegOverridePredefKey(HKEY_CLASSES_ROOT, Some(classes.raw())) };
        assert!(here.is_ok(), "{here:?}");
        let _com = super::super::taskbar_pins::ComGuard::init();

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a document.s2ctype");
        std::fs::write(&file, b"").unwrap();
        let shown = || Owned(ffi::get_path_icon(&file.to_string_lossy(), false, true)).drawn();
        assert_ne!(of(-16), of(-44));
        assert!(shown() == of(-16), "the first program's icon");
        assert!(!moved(), "nothing changed");

        key.set(".s2ctype", None, "Second");
        assert!(
            shown() == of(-44),
            "the second program's icon, in the same process"
        );

        key.set(".s2ctype", None, "First");
        assert!(
            moved(),
            "the change is noticed without anyone asking for the icon"
        );
        assert!(!moved(), "once");
        assert!(shown() == of(-16));
        // SAFETY: puts the system's classes back.
        let back = unsafe { RegOverridePredefKey(HKEY_CLASSES_ROOT, None) };
        assert!(back.is_ok(), "{back:?}");
    }
}
