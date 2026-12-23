//! "Always use the selected program" in Arke's own dialog: what can be kept without Windows.
//!
//! A rule makes Arke's windows and desktop open the type with the program (`open_rules`), and
//! `HKCU\Software\Classes` does the same for other programs where the user never chose one in
//! Windows. A choice made there is Windows' own: it is signed, and Windows wrote the old one again
//! after SV08 deleted it. So Arke leaves it alone, and the user is told where to change it.

use std::path::Path;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_NONE, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE, RegCreateKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::PCWSTR;

use crate::s2c_shell::ffi::wide;
use crate::s2c_shell::open_rules::registry::{self, Key};
use crate::s2c_shell::open_rules::{self, Association};

/// The program the user picked with "always" ticked.
pub(super) struct Program<'a> {
    pub(super) name: &'a str,
    /// Its file: the program, or the library that `rundll32` runs.
    pub(super) file: &'a str,
    /// The command that opens a file with it; `None` for an app from the Store, which has none.
    pub(super) command: Option<&'a str>,
    /// The ProgId it registered itself, where it did.
    pub(super) progid: Option<&'a str>,
    pub(super) icon: Option<(&'a str, i32)>,
}

/// Who opens the type with the program now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    Everywhere,
    /// Arke's windows and desktop. Other programs keep the one chosen in Windows before.
    InArke,
    /// Nobody yet: only Windows can give the type to an app from the Store.
    Nowhere,
}

/// Makes `program` the one for files of `ext` (`.jpg`), as far as Arke can.
pub(super) fn keep(ext: &str, program: &Program<'_>) -> Result<Kept, String> {
    let Some(command) = program.command else {
        let already = open_rules::leave_to_windows(ext, program.name)?;
        return Ok(if already {
            Kept::Everywhere
        } else {
            Kept::Nowhere
        });
    };
    open_rules::set_default_rule(ext, program.name, program.file, command, program.progid)?;
    let progid = Classes::of_user().register(ext, program, command)?;
    // SAFETY: a plain notification without items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(match Association::read(ext).chosen() {
        Some(chosen) if !chosen.eq_ignore_ascii_case(&progid) => Kept::InArke,
        _ => Kept::Everywhere,
    })
}

/// Where the user's file types are written.
struct Classes {
    root: HKEY,
    /// `Software`, or a test's own key.
    software: String,
}

impl Classes {
    fn of_user() -> Self {
        Self {
            root: HKEY_CURRENT_USER,
            software: "Software".to_owned(),
        }
    }

    /// Registers `program` for `ext` as an installer would, for this user. Returns its ProgId.
    fn register(&self, ext: &str, program: &Program<'_>, command: &str) -> Result<String, String> {
        let library = program.file.to_lowercase().ends_with("photoviewer.dll");
        let (exe, _) = open_rules::split_command(command);
        let own = program
            .progid
            .filter(|progid| !progid.is_empty() && open_rules::opens_files(progid));
        let progid = own.map_or_else(
            || super::progid_for(if library { "PhotoViewer" } else { &exe }),
            str::to_owned,
        );
        if own.is_none() {
            let class = format!(r"Classes\{progid}");
            self.set(&class, None, program.name)?;
            self.set(&class, Some("FriendlyAppName"), program.name)?;
            if let Some((icon, index)) = program.icon {
                self.set(
                    &format!(r"{class}\DefaultIcon"),
                    None,
                    &format!("\"{icon}\",{index}"),
                )?;
            }
            self.set(&format!(r"{class}\shell\open\command"), None, command)?;
        }
        self.set(&format!(r"Classes\{ext}"), None, &progid)?;
        self.set_empty(&format!(r"Classes\{ext}\OpenWithProgids"), &progid)?;
        let file_type = format!(r"Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}");
        self.set_empty(&format!(r"{file_type}\OpenWithProgids"), &progid)?;
        let file_name = Path::new(&exe).file_name().map(|n| n.to_string_lossy());
        if let Some(file_name) = file_name
            && !library
        {
            let open = format!(r"Classes\Applications\{file_name}\shell\open\command");
            if registry::string(self.root, &self.at(&open), None).is_none() {
                self.set(&open, None, command)?;
            }
            self.list(&format!(r"{file_type}\OpenWithList"), &file_name)?;
        }
        Ok(progid)
    }

    /// Puts `file_name` first in Explorer's list of the programs used for a type.
    fn list(&self, sub: &str, file_name: &str) -> Result<(), String> {
        let listed = registry::values(self.root, &self.at(sub));
        let order = listed
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("MRUList"))
            .map(|(_, order)| order.clone())
            .unwrap_or_default();
        let taken = |letter: char| {
            listed
                .iter()
                .any(|(name, _)| name.len() == 1 && name.starts_with(letter))
        };
        let letter = listed
            .iter()
            .find(|(name, program)| name.len() == 1 && program.eq_ignore_ascii_case(file_name))
            .and_then(|(name, _)| name.chars().next())
            .or_else(|| ('a'..='z').find(|&letter| !taken(letter)))
            .unwrap_or('z');
        self.set(sub, Some(&letter.to_string()), file_name)?;
        self.set(sub, Some("MRUList"), &super::mru_with_front(&order, letter))
    }

    fn at(&self, sub: &str) -> String {
        format!(r"{}\{sub}", self.software)
    }

    fn set(&self, sub: &str, name: Option<&str>, text: &str) -> Result<(), String> {
        let data: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
        self.write(sub, name, REG_SZ, &data)
    }

    fn set_empty(&self, sub: &str, name: &str) -> Result<(), String> {
        self.write(sub, Some(name), REG_NONE, &[])
    }

    fn write(
        &self,
        sub: &str,
        name: Option<&str>,
        kind: REG_VALUE_TYPE,
        data: &[u8],
    ) -> Result<(), String> {
        let sub = self.at(sub);
        let path = wide(&sub);
        let mut key = HKEY::default();
        // SAFETY: `path` outlives the call; `key` is a valid out pointer.
        let rc = unsafe {
            RegCreateKeyExW(
                self.root,
                PCWSTR(path.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                None,
                &raw mut key,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(format!(r"HKCU\{sub}: error {}", rc.0));
        }
        let key = Key::own(key);
        let value = name.map(wide);
        let value = value
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
        // SAFETY: the key is open for writing; the name and data outlive the call.
        let rc = unsafe { RegSetValueExW(key.raw(), value, None, kind, Some(data)) };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!(
                r"HKCU\{sub}, {}: error {}",
                name.unwrap_or("(default)"),
                rc.0
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::s2c_shell::open_rules::registry::TestKey;

    fn classes(key: &TestKey) -> Classes {
        Classes {
            root: HKEY_CURRENT_USER,
            software: key.path("Software"),
        }
    }

    const VIEWER: &str = r#""C:\看图\viewer.exe" "%1""#;

    fn viewer<'a>() -> Program<'a> {
        Program {
            name: "看图",
            file: r"c:\看图\viewer.exe",
            command: Some(VIEWER),
            progid: None,
            icon: Some((r"C:\看图\viewer.exe", 0)),
        }
    }

    #[test]
    fn a_program_is_registered_and_windows_own_choice_left_alone() {
        let key = TestKey::new("register_program");
        let file_type = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.jpg";
        let choice = format!(r"{file_type}\UserChoice");
        key.set(&choice, Some("ProgId"), "PBrush");
        key.set(&choice, Some("Hash"), "KqnWydCg77E=");
        let latest = format!(r"{file_type}\UserChoiceLatest\ProgId");
        key.set(&latest, Some("ProgId"), "PBrush");
        let written = registry::written(HKEY_CURRENT_USER, &key.path(&choice));

        let progid = classes(&key).register(".jpg", &viewer(), VIEWER).unwrap();
        assert_eq!(progid, "S2C.OpenWith.viewer");
        let text = |sub: &str, name| registry::string(HKEY_CURRENT_USER, &key.path(sub), name);
        let class = r"Software\Classes\S2C.OpenWith.viewer";
        assert_eq!(text(class, None).as_deref(), Some("看图"));
        assert_eq!(
            text(&format!(r"{class}\shell\open\command"), None).as_deref(),
            Some(VIEWER)
        );
        assert_eq!(
            text(r"Software\Classes\.jpg", None).as_deref(),
            Some("S2C.OpenWith.viewer")
        );
        assert_eq!(
            text(
                r"Software\Classes\Applications\viewer.exe\shell\open\command",
                None
            )
            .as_deref(),
            Some(VIEWER)
        );

        // SV08 took the lock off Windows' choice and deleted it; Windows put it back.
        assert_eq!(text(&choice, Some("ProgId")).as_deref(), Some("PBrush"));
        assert_eq!(text(&choice, Some("Hash")).as_deref(), Some("KqnWydCg77E="));
        assert_eq!(text(&latest, Some("ProgId")).as_deref(), Some("PBrush"));
        assert_eq!(
            registry::written(HKEY_CURRENT_USER, &key.path(&choice)),
            written
        );
    }

    #[test]
    fn the_program_goes_first_in_explorers_list() {
        let key = TestKey::new("register_list");
        let list = r"Software\List";
        key.set(list, Some("a"), "mspaint.exe");
        key.set(list, Some("b"), "Viewer.exe");
        key.set(list, Some("MRUList"), "ab");
        let order = || registry::string(HKEY_CURRENT_USER, &key.path(list), Some("MRUList"));
        classes(&key).list("List", "viewer.exe").unwrap();
        assert_eq!(order().as_deref(), Some("ba"));
        classes(&key).list("List", "other.exe").unwrap();
        assert_eq!(order().as_deref(), Some("cba"));
        assert_eq!(
            registry::string(HKEY_CURRENT_USER, &key.path(list), Some("c")).as_deref(),
            Some("other.exe")
        );
    }
}
