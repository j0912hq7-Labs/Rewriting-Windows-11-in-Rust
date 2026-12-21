//! Single-item rename on Progman. Keep the dialog and file operation outside the
//! desktop borrow. A queued scan can change an index while a popup is open.
mod dialog;
mod item;

use super::super::{ffi, folder_options};
use super::DesktopTarget;
use arke_core::path::{NAME_MAX, rename_selection, split_hidden_extension, validate_file_name};
use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};

pub(super) const COMMAND: i32 = 0x7107;

thread_local! {
    static EDITING: Cell<bool> = const { Cell::new(false) };
}

struct Editing;

impl Drop for Editing {
    fn drop(&mut self) {
        EDITING.set(false);
    }
}

pub(super) fn shortcut(ctrl: bool, shift: bool, key: usize, flags: isize) -> bool {
    key == ffi::VK_F2 && !ctrl && !shift && flags & ((1 << 29) | (1 << 30)) == 0
}

pub(super) fn append(menu: ffi::HMENU) {
    let label = ffi::wide(dialog::menu_text());
    // SAFETY: the caller owns this popup and AppendMenuW copies our live UTF-16 text.
    if unsafe { ffi::AppendMenuW(menu, ffi::MF_STRING, COMMAND as usize, label.as_ptr()) } == 0 {
        log::warn!("s2c-desktop: rename menu: {}", io::Error::last_os_error());
    }
}

fn invalid() -> io::Error {
    io::Error::from_raw_os_error(123) // ERROR_INVALID_NAME
}

fn verified_actor() -> io::Result<()> {
    if super::super::desktop_actor::eligible() {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(5))
    }
}

/// Supplement the existing Arke component check for DOS aliases including
/// superscript digits. A user edit can never select a parent or a stream.
fn valid(name: &str) -> bool {
    if validate_file_name(name).is_err() || super::is_hidden_desktop_name(name) {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CONIN$" | "CONOUT$")
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| matches!(n, "¹" | "²" | "³"))
}

fn link(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("lnk") || s.eq_ignore_ascii_case("url"))
}

struct Edit<'a> {
    leaf: &'a str,
    text: &'a str,
    suffix: &'a str,
    selection: usize,
    directory: bool,
}

impl<'a> Edit<'a> {
    fn new(leaf: &'a str, directory: bool, hide: bool) -> Self {
        let (text, suffix) = if !directory && (hide || link(leaf)) {
            split_hidden_extension(leaf)
        } else {
            (leaf, "")
        };
        let selected = if suffix.is_empty() {
            &leaf[rename_selection(leaf, directory)]
        } else {
            text
        };
        Self {
            leaf,
            text,
            suffix,
            selection: selected.encode_utf16().count(),
            directory,
        }
    }

    fn proposed(&self, typed: &str) -> io::Result<Option<String>> {
        if typed.trim().is_empty() || typed == self.text {
            return Ok(None);
        }
        if matches!(typed, "." | "..")
            || typed.ends_with([' ', '.'])
            || typed.chars().any(char::is_control)
        {
            return Err(invalid());
        }
        let next = format!("{typed}{}", self.suffix);
        if !valid(&next) || (!self.directory && link(&next) && !link(self.leaf)) {
            return Err(invalid());
        }
        Ok(Some(next))
    }

    fn changes_extension(&self, next: &str) -> bool {
        !self.directory
            && self.suffix.is_empty()
            && !split_hidden_extension(self.leaf)
                .1
                .eq_ignore_ascii_case(split_hidden_extension(next).1)
    }
}

pub(super) struct Request {
    path: PathBuf,
    directory: bool,
    identity: item::Identity,
}

impl Request {
    pub(super) fn capture(target: &DesktopTarget) -> io::Result<Self> {
        verified_actor()?;
        let path = target.fs_path().ok_or_else(invalid)?;
        let directory = matches!(target, DesktopTarget::Dir(_));
        let identity = item::identify(path, directory)?;
        Ok(Self {
            path: path.to_owned(),
            directory,
            identity,
        })
    }

    fn current(&self, hwnd: ffi::HWND) -> bool {
        super::rename_selected(hwnd).is_some_and(|t| {
            t.fs_path() == Some(self.path.as_path())
                && matches!(t, DesktopTarget::Dir(_)) == self.directory
        })
    }

    fn run(&self, hwnd: ffi::HWND) -> io::Result<()> {
        let leaf = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(invalid)?;
        let label =
            folder_options::View::current().label(&self.path, self.directory, leaf.to_owned());
        let edit = Edit::new(leaf, self.directory, label != leaf);
        let mut text = edit.text.to_owned();
        let mut selection = edit.selection;
        while self.current(hwnd) {
            let Some(answer) = dialog::ask(hwnd, &text, selection)? else {
                break;
            };
            text = answer;
            selection = text.encode_utf16().count();
            let next = match edit.proposed(&text) {
                Ok(Some(next)) => next,
                Ok(None) => break,
                Err(error) => {
                    dialog::error(hwnd, &error);
                    continue;
                }
            };
            if edit.changes_extension(&next) && !dialog::confirm_extension(hwnd) {
                continue;
            }
            if !self.current(hwnd) {
                return Err(io::Error::from_raw_os_error(2));
            }
            verified_actor()?;
            match item::rename(&self.path, &next, self.directory, &self.identity) {
                Ok(destination) => {
                    super::rename_done(&self.path, destination, self.directory);
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    dialog::error(hwnd, &error);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

pub(super) fn start(hwnd: ffi::HWND, request: io::Result<Request>) {
    if hwnd.is_null() || EDITING.replace(true) {
        return;
    }
    let _editing = Editing;
    if let Err(error) = request.and_then(|r| r.run(hwnd)) {
        // An outside writer or a failed post-rename directory lookup can
        // change the actual name. Re-read entries instead of assuming a result.
        super::refresh_entries(false);
        dialog::error(hwnd, &error);
    }
}

pub(super) fn keyboard(hwnd: ffi::HWND) {
    if let Some(target) = super::rename_selected(hwnd)
        && target.fs_path().is_some()
    {
        start(hwnd, Request::capture(&target));
    }
}

#[cfg(test)]
mod tests;
