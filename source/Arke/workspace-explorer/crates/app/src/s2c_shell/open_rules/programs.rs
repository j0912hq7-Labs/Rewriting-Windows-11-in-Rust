//! Where installers register programs, the places of 32-bit programs included.
//!
//! A 32-bit installer writes to `HKLM\SOFTWARE\WOW6432Node` what it asked to be in
//! `HKLM\SOFTWARE`. Windows shares some keys between the two (`Classes`, `App Paths`,
//! `RegisteredApplications`), but installers also name the 32-bit place themselves, and what
//! `RegisteredApplications` points at (`Capabilities`) isn't shared. So each is looked for in both.

use std::path::{Path, PathBuf};

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use super::{expand_env, registry};

/// The registry looked through: this PC's, or a test's own key.
pub(in crate::s2c_shell) struct Places {
    /// The user's and the machine's `Software`, in that order: the root and the key below it.
    software: [(HKEY, String); 2],
}

/// A program registered for a file type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::s2c_shell) struct Registered {
    /// The name the program gave itself, if any.
    pub(in crate::s2c_shell) name: Option<String>,
    pub(in crate::s2c_shell) progid: String,
    /// The command its `open` verb runs.
    pub(in crate::s2c_shell) command: String,
}

impl Places {
    pub(in crate::s2c_shell) fn windows() -> Self {
        Self {
            software: [
                (HKEY_CURRENT_USER, "Software".to_owned()),
                (HKEY_LOCAL_MACHINE, "SOFTWARE".to_owned()),
            ],
        }
    }

    /// `sub` below each `Software`, then below the 32-bit one of each.
    fn both(&self, sub: &str) -> impl Iterator<Item = (HKEY, String)> {
        let wow = self
            .software
            .iter()
            .map(|(root, at)| (*root, format!(r"{at}\WOW6432Node\{sub}")));
        self.software
            .iter()
            .map(|(root, at)| (*root, format!(r"{at}\{sub}")))
            .chain(wow)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// A string below `Classes`, wherever a program of either kind may have put it.
    fn class_string(&self, sub: &str, name: Option<&str>) -> Option<String> {
        self.both(&format!(r"Classes\{sub}"))
            .chain(
                self.software
                    .iter()
                    .map(|(root, at)| (*root, format!(r"{at}\Classes\WOW6432Node\{sub}"))),
            )
            .find_map(|(root, at)| registry::string(root, &at, name))
    }

    /// The command `Applications\<file name>` opens files with: how "Open with" registers a
    /// program.
    pub(in crate::s2c_shell) fn application_command(&self, file_name: &str) -> Option<String> {
        self.class_string(
            &format!(r"Applications\{file_name}\shell\open\command"),
            None,
        )
    }

    /// The program file `App Paths` has for `file_name`, where it exists.
    pub(in crate::s2c_shell) fn app_path(&self, file_name: &str) -> Option<PathBuf> {
        if file_name.contains(['\\', '/']) {
            return None;
        }
        let mut names = vec![file_name.to_owned()];
        if Path::new(file_name).extension().is_none() {
            names.push(format!("{file_name}.exe"));
        }
        names.iter().find_map(|name| {
            self.both(&format!(
                r"Microsoft\Windows\CurrentVersion\App Paths\{name}"
            ))
            .find_map(|(root, at)| {
                let path = registry::string(root, &at, None)?;
                let path = PathBuf::from(expand_env(path.trim().trim_matches('"')));
                path.is_file().then_some(path)
            })
        })
    }

    /// The command for a program known only by its file name (`OpenWithList`).
    pub(in crate::s2c_shell) fn command_of(&self, file_name: &str) -> Option<String> {
        self.application_command(file_name).or_else(|| {
            let program = self.app_path(file_name)?;
            Some(format!("\"{}\" \"%1\"", program.display()))
        })
    }

    /// The command and name of a ProgId.
    pub(in crate::s2c_shell) fn progid(&self, progid: &str) -> Option<Registered> {
        Some(Registered {
            command: self.class_string(&format!(r"{progid}\shell\open\command"), None)?,
            name: self
                .class_string(progid, Some("FriendlyAppName"))
                // A name in another file's resources (`@shell32.dll,-1`): left to the caller.
                .filter(|name| !name.starts_with('@')),
            progid: progid.to_owned(),
        })
    }

    /// The programs whose `Capabilities` take files of `ext` (`.jpg`).
    pub(in crate::s2c_shell) fn capable_of(&self, ext: &str) -> Vec<Registered> {
        let mut found: Vec<Registered> = Vec::new();
        for (root, list) in self.both("RegisteredApplications") {
            for (label, capabilities) in registry::values(root, &list) {
                let Some(progid) = self.capability(root, &capabilities, ext) else {
                    continue;
                };
                if found.iter().any(|f| f.progid.eq_ignore_ascii_case(&progid)) {
                    continue;
                }
                let Some(mut program) = self.progid(&progid) else {
                    continue;
                };
                program.name = program.name.or((!label.is_empty()).then_some(label));
                found.push(program);
            }
        }
        found
    }

    /// The ProgId that `capabilities` (`Software\Vendor\App\Capabilities`) gives `ext`, from the
    /// place it names or the 32-bit one that its installer really wrote to.
    fn capability(&self, root: HKEY, capabilities: &str, ext: &str) -> Option<String> {
        let (first, rest) = capabilities.trim().trim_matches('\\').split_once('\\')?;
        if !first.eq_ignore_ascii_case("software") {
            return None;
        }
        let below = |software: &str, sub: &str| {
            registry::string(
                root,
                &format!(r"{software}\{sub}\FileAssociations"),
                Some(ext),
            )
        };
        self.software
            .iter()
            .filter(|(of, _)| *of == root)
            .find_map(|(_, software)| {
                below(software, rest).or_else(|| below(software, &format!(r"WOW6432Node\{rest}")))
            })
    }
}

#[cfg(test)]
impl Places {
    /// A test's own `Software` keys.
    pub(in crate::s2c_shell) fn under(key: &registry::TestKey) -> Self {
        Self {
            software: [
                (HKEY_CURRENT_USER, key.path("User")),
                (HKEY_CURRENT_USER, key.path("Machine")),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::registry::TestKey;
    use super::*;

    const APP_PATHS: &str = r"Microsoft\Windows\CurrentVersion\App Paths";

    /// A program file in a folder of its own.
    fn program(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, b"MZ").unwrap();
        path
    }

    #[test]
    fn app_paths_of_32_bit_programs_are_found() {
        let key = TestKey::new("programs_app_paths");
        let places = Places::under(&key);
        let dir = tempfile::tempdir().unwrap();
        let viewer = program(dir.path(), "看图 32.exe");
        assert!(places.app_path("viewer.exe").is_none());
        key.set(
            &format!(r"Machine\WOW6432Node\{APP_PATHS}\viewer.exe"),
            None,
            &format!("\"{}\"", viewer.display()),
        );
        assert_eq!(places.app_path("viewer.exe"), Some(viewer.clone()));
        assert_eq!(places.app_path("VIEWER"), Some(viewer.clone()));
        assert_eq!(
            places.command_of("viewer.exe"),
            Some(format!("\"{}\" \"%1\"", viewer.display()))
        );
        assert!(places.app_path(r"..\viewer.exe").is_none());

        // The user's own entry comes first; one whose program is gone is passed over.
        let other = program(dir.path(), "other.exe");
        key.set(
            &format!(r"User\{APP_PATHS}\viewer.exe"),
            None,
            &other.to_string_lossy(),
        );
        assert_eq!(places.app_path("viewer.exe"), Some(other.clone()));
        std::fs::remove_file(other).unwrap();
        assert_eq!(places.app_path("viewer.exe"), Some(viewer));
    }

    #[test]
    fn a_registered_command_beats_app_paths_in_either_view() {
        let key = TestKey::new("programs_applications");
        let places = Places::under(&key);
        let dir = tempfile::tempdir().unwrap();
        let viewer = program(dir.path(), "viewer.exe");
        key.set(
            &format!(r"Machine\{APP_PATHS}\viewer.exe"),
            None,
            &viewer.to_string_lossy(),
        );
        key.set(
            r"Machine\WOW6432Node\Classes\Applications\viewer.exe\shell\open\command",
            None,
            r#""C:\Viewer\viewer.exe" /view "%1""#,
        );
        assert_eq!(
            places.command_of("viewer.exe").as_deref(),
            Some(r#""C:\Viewer\viewer.exe" /view "%1""#)
        );
        key.set(
            r"User\Classes\Applications\viewer.exe\shell\open\command",
            None,
            r#""C:\Mine\viewer.exe" "%1""#,
        );
        assert_eq!(
            places.command_of("viewer.exe").as_deref(),
            Some(r#""C:\Mine\viewer.exe" "%1""#)
        );
        assert!(places.command_of("nobody.exe").is_none());
    }

    #[test]
    fn capabilities_of_32_bit_programs_are_followed() {
        let key = TestKey::new("programs_capabilities");
        let places = Places::under(&key);
        // As a 32-bit installer leaves it: the list is shared, what it names is not.
        key.set(
            r"Machine\RegisteredApplications",
            Some("360看图"),
            r"SOFTWARE\360\360Pic\Capabilities",
        );
        key.set(
            r"Machine\WOW6432Node\360\360Pic\Capabilities\FileAssociations",
            Some(".jpg"),
            "360Pic.jpg",
        );
        key.set(
            r"Machine\Classes\360Pic.jpg\shell\open\command",
            None,
            r#""C:\Program Files (x86)\360\360Pic.exe" "%1""#,
        );
        // One without a command, one that isn't below `Software`, and one listed twice.
        key.set(
            r"Machine\RegisteredApplications",
            Some("Broken"),
            r"SOFTWARE\Broken\Capabilities",
        );
        key.set(
            r"Machine\Broken\Capabilities\FileAssociations",
            Some(".jpg"),
            "Broken.jpg",
        );
        key.set(
            r"Machine\RegisteredApplications",
            Some("Odd"),
            r"SYSTEM\Odd\Capabilities",
        );
        key.set(
            r"Machine\WOW6432Node\RegisteredApplications",
            Some("360看图"),
            r"Software\360\360Pic\Capabilities",
        );
        assert_eq!(
            places.capable_of(".jpg"),
            [Registered {
                name: Some("360看图".to_owned()),
                progid: "360Pic.jpg".to_owned(),
                command: r#""C:\Program Files (x86)\360\360Pic.exe" "%1""#.to_owned(),
            }]
        );
        assert!(places.capable_of(".png").is_empty());

        // The name the program gives itself is better than the list's, unless it is a resource.
        key.set(
            r"Machine\Classes\360Pic.jpg",
            Some("FriendlyAppName"),
            "@C:\\x.dll,-1",
        );
        assert_eq!(
            places.capable_of(".jpg")[0].name.as_deref(),
            Some("360看图")
        );
        key.set(
            r"Machine\Classes\360Pic.jpg",
            Some("FriendlyAppName"),
            "360 看图",
        );
        assert_eq!(
            places.capable_of(".jpg")[0].name.as_deref(),
            Some("360 看图")
        );
    }
}
