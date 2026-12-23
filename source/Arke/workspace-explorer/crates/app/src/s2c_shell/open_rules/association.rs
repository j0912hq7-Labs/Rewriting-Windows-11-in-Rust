//! What Windows opens a file type with now, and whether the user chose that after an Arke rule.
//!
//! Read in `shell32.dll` of build 29716: a choice is kept below `FileExts\<ext>` in `UserChoice`
//! (values `ProgId` and `Hash`), `UserChoiceLatest` or `UserChoiceConsumer` (`Hash`, and `ProgId`
//! in a key of its own below), and switches inside Windows decide which one counts. One whose hash
//! isn't Windows' own doesn't count at all. So Windows is asked what it opens the type with
//! (`AssocQueryStringW`), and the keys only say whether something was chosen since. Arke never
//! writes them: only Windows can.

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER};
use windows::Win32::UI::Shell::{
    ASSOCF_NONE, ASSOCSTR, ASSOCSTR_FRIENDLYAPPNAME, ASSOCSTR_PROGID, AssocQueryStringW,
};
use windows::core::{PCWSTR, PWSTR};

use super::OpenRule;
use super::registry;
use crate::s2c_shell::ffi::wide;

/// Where Explorer keeps what the user chose for each extension.
const FILE_EXTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";
/// The keys a choice can be in.
const CHOICES: [&str; 3] = ["UserChoice", "UserChoiceLatest", "UserChoiceConsumer"];
/// 1970-01-01 as a `FILETIME`.
const UNIX_EPOCH: u64 = 116_444_736_000_000_000;
/// SV08 deleted the user's choice when it made a rule, and Windows wrote the same one again within
/// moments. Seconds after such a rule in which a choice isn't taken for a new one.
const WRITTEN_AGAIN: u64 = 600;

/// A choice as one of the keys has it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice {
    key: &'static str,
    progid: String,
    hash: String,
    /// When the key was last written (`FILETIME`).
    written: u64,
}

impl Choice {
    fn read(root: HKEY, file_type: &str, key: &'static str) -> Option<Self> {
        let at = format!(r"{file_type}\{key}");
        let below = format!(r"{at}\ProgId");
        let value = |name| {
            registry::string(root, &at, Some(name))
                .or_else(|| registry::string(root, &below, Some(name)))
        };
        Some(Self {
            key,
            progid: value("ProgId")?,
            hash: value("Hash").unwrap_or_default(),
            written: registry::written(root, &at).max(registry::written(root, &below))?,
        })
    }

    /// When it was made, in seconds since 1970.
    const fn written_unix(&self) -> u64 {
        self.written.saturating_sub(UNIX_EPOCH) / 10_000_000
    }
}

/// A file type as Windows has it at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::s2c_shell) struct Association {
    choices: Vec<Choice>,
    /// The ProgId Windows opens the type with, chosen or not.
    progid: Option<String>,
}

impl Association {
    /// The type of `ext` (with or without its dot) now.
    pub(in crate::s2c_shell) fn read(ext: &str) -> Self {
        let ext = dotted(ext);
        let progid = asked(&ext, ASSOCSTR_PROGID);
        Self::read_in(HKEY_CURRENT_USER, FILE_EXTS, &ext, progid)
    }

    fn read_in(root: HKEY, file_exts: &str, ext: &str, progid: Option<String>) -> Self {
        let file_type = format!(r"{file_exts}\{ext}");
        Self {
            choices: CHOICES
                .into_iter()
                .filter_map(|key| Choice::read(root, &file_type, key))
                .collect(),
            progid,
        }
    }

    /// The user's choice that Windows follows. `None` where the user chose nothing, and for a
    /// choice Windows doesn't accept.
    fn in_force(&self) -> Option<&Choice> {
        let progid = self.progid.as_deref()?;
        self.choices
            .iter()
            .find(|choice| choice.progid.eq_ignore_ascii_case(progid))
    }

    /// The ProgId of the user's choice, where Windows follows one.
    pub(in crate::s2c_shell) fn chosen(&self) -> Option<&str> {
        self.in_force().map(|choice| choice.progid.as_str())
    }

    /// Whether the user chose a program in Windows between `before` and this, the same one again
    /// included.
    pub(in crate::s2c_shell) fn chosen_since(&self, before: &Self) -> bool {
        self.choices != before.choices && self.in_force().is_some()
    }

    /// What tells these choices from later ones, for a rule to keep ([`OpenRule::windows_choice`]).
    pub(in crate::s2c_shell) fn mark(&self) -> String {
        let marks: Vec<String> = self
            .choices
            .iter()
            .map(|c| format!("{}={}:{}", c.key, c.progid, c.hash))
            .collect();
        marks.join(";")
    }

    /// Whether the user chose a program in Windows after `rule` was made: that choice counts.
    /// SV08's rules say only when they were made.
    pub(super) fn is_newer_than(&self, rule: &OpenRule) -> bool {
        let Some(choice) = self.in_force() else {
            return false;
        };
        match &rule.windows_choice {
            Some(then) => *then != self.mark(),
            None => choice.written_unix() > rule.updated_unix.saturating_add(WRITTEN_AGAIN),
        }
    }
}

/// The name of the program Windows opens files of `ext` with (its dot is optional).
pub(super) fn windows_app_name(ext: &str) -> Option<String> {
    asked(&dotted(ext), ASSOCSTR_FRIENDLYAPPNAME)
}

fn dotted(ext: &str) -> String {
    format!(".{}", ext.trim_start_matches('.'))
}

/// What Windows answers about files of `ext` (`.jpg`), or addresses of a protocol (`mailto`).
pub(in crate::s2c_shell) fn asked(ext: &str, what: ASSOCSTR) -> Option<String> {
    let ext = wide(ext);
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: `ext` is NUL-terminated; the buffer holds `len` characters.
    let answer = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            what,
            PCWSTR(ext.as_ptr()),
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &raw mut len,
        )
    };
    if answer.is_err() {
        return None;
    }
    let answer = crate::s2c_shell::ffi::from_wide_nul(&buffer);
    (!answer.is_empty()).then_some(answer)
}

#[cfg(test)]
impl Association {
    /// A type whose one choice Windows follows.
    pub(in crate::s2c_shell) fn of(progid: &str, hash: &str, written_unix: u64) -> Self {
        Self {
            choices: vec![Choice {
                key: CHOICES[0],
                progid: progid.to_owned(),
                hash: hash.to_owned(),
                written: written_unix * 10_000_000 + UNIX_EPOCH,
            }],
            progid: Some(progid.to_owned()),
        }
    }

    /// The same keys, while Windows opens the type with `progid`.
    pub(in crate::s2c_shell) fn followed_by(mut self, progid: &str) -> Self {
        self.progid = Some(progid.to_owned());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::super::registry::TestKey;
    use super::*;

    fn read(key: &TestKey, ext: &str, progid: Option<&str>) -> Association {
        Association::read_in(
            HKEY_CURRENT_USER,
            &key.path("FileExts"),
            ext,
            progid.map(str::to_owned),
        )
    }

    #[test]
    fn a_choice_is_read_from_each_key_windows_uses() {
        let key = TestKey::new("association_keys");
        assert_eq!(read(&key, ".jpg", None), Association::default());

        key.set(r"FileExts\.jpg\UserChoice", Some("ProgId"), "PBrush");
        key.set(r"FileExts\.jpg\UserChoice", Some("Hash"), "KqnWydCg77E=");
        let first = read(&key, ".jpg", Some("PBrush"));
        assert_eq!(first.chosen(), Some("PBrush"));
        assert_eq!(first.mark(), "UserChoice=PBrush:KqnWydCg77E=");

        // The newer key has its ProgId one level further down, and Windows says it counts.
        key.set(r"FileExts\.jpg\UserChoiceLatest", Some("Hash"), "new=");
        key.set(
            r"FileExts\.jpg\UserChoiceLatest\ProgId",
            Some("ProgId"),
            "S2C.OpenWith.FSViewer",
        );
        let second = read(&key, ".jpg", Some("s2c.openwith.fsviewer"));
        assert_eq!(second.chosen(), Some("S2C.OpenWith.FSViewer"));
        assert!(second.chosen_since(&first));
        assert!(!second.chosen_since(&second.clone()));
        // Another type is another matter.
        assert_eq!(read(&key, ".png", None).mark(), "");
    }

    /// The keys alone prove nothing: one that Windows doesn't follow is no choice of the user's.
    #[test]
    fn a_choice_windows_does_not_follow_does_not_count() {
        let forged = Association::of("Evil.App", "bad=", 2_000).followed_by("PBrush");
        assert_eq!(forged.chosen(), None);
        assert!(!forged.chosen_since(&Association::default()));
        assert!(!forged.is_newer_than(&OpenRule {
            updated_unix: 1_000,
            ..OpenRule::default()
        }));
    }

    #[test]
    fn choosing_the_same_program_again_counts_too() {
        let before = Association::of("PBrush", "a=", 1_000);
        let again = Association::of("PBrush", "a=", 1_030);
        assert!(again.chosen_since(&before));
        assert!(!before.chosen_since(&before.clone()));
    }

    #[test]
    fn a_later_choice_in_windows_is_newer_than_a_rule() {
        let then = Association::of("PBrush", "a=", 1_000);
        let mut rule = OpenRule {
            updated_unix: 5_000,
            windows_choice: Some(then.mark()),
            ..OpenRule::default()
        };
        assert!(!then.is_newer_than(&rule), "it was there before the rule");
        // Whatever the clock said.
        let later = Association::of("S2C.OpenWith.FSViewer", "b=", 900);
        assert!(later.is_newer_than(&rule));
        assert!(!Association::default().is_newer_than(&rule));

        // SV08's rules know only when they were made, and that SV08 made Windows write the old
        // choice again right after.
        rule.windows_choice = None;
        assert!(!then.is_newer_than(&rule));
        assert!(!Association::of("PBrush", "b=", 5_030).is_newer_than(&rule));
        assert!(Association::of("PBrush", "b=", 9_000).is_newer_than(&rule));
        assert!(!Association::default().is_newer_than(&rule));
    }

    /// What this PC has is read, and nothing written: a type it always knows, and one it can't.
    #[test]
    fn windows_is_asked_about_a_type_with_or_without_its_dot() {
        let text = Association::read(".txt");
        assert!(text.progid.is_some());
        assert_eq!(Association::read("txt"), text);
        assert!(windows_app_name("txt").is_some());
        let unknown = Association::read("s2c-sv09-no-such-type");
        assert_eq!((unknown.chosen(), unknown.mark().as_str()), (None, ""));
    }
}
