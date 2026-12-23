//! The command line this program was started with.
use std::ffi::OsString;

/// The arguments, the program's own name first. Windows takes any 16-bit
/// values there, also ones that are no valid text (half of a surrogate pair in
/// a file name): those become replacement characters, where
/// `std::env::args` would end the program before it shows a window.
pub fn arguments() -> Vec<String> {
    readable(std::env::args_os())
}

fn readable(raw: impl IntoIterator<Item = OsString>) -> Vec<String> {
    raw.into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{arguments, readable};
    use std::ffi::OsString;

    #[cfg(windows)]
    #[test]
    fn an_argument_that_is_no_text_does_not_end_the_program() {
        use std::os::windows::ffi::OsStringExt;
        let broken = OsString::from_wide(&[u16::from(b'a'), 0xD800, u16::from(b'b')]);
        assert!(broken.to_str().is_none());
        assert_eq!(
            readable(["Taskmgr.exe".into(), broken, "/7".into()]),
            ["Taskmgr.exe", "a\u{FFFD}b", "/7"]
        );
    }

    #[test]
    fn ordinary_arguments_stay_as_they_are() {
        assert_eq!(arguments(), std::env::args().collect::<Vec<_>>());
        assert_eq!(readable(["任务 管理器".into()]), ["任务 管理器"]);
    }
}
