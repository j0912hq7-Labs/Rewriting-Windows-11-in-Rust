//! Native extension menu routing. The popup owns labels and child menus;
//! this table owns only the bound session/action pairs, never file names.
use super::{
    GRAYED, HMENU, HWND, MenuAction, POINT, ShellMenuEntry, Work, enqueue, ffi, null, wide,
};
use crate::shell::rows::desktop::{Row, caption};

const FIRST: i32 = 0x9000;
const MAX: usize = 4096;
const MAX_DEPTH: u8 = 8;

#[derive(Default)]
pub(in crate::s2c_shell) struct Routes(Vec<Choice>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::s2c_shell) struct Choice {
    pub(in crate::s2c_shell) session: u64,
    action: MenuAction,
    enabled: bool,
}

impl Choice {
    pub(in crate::s2c_shell) fn lazy(self) -> Option<u32> {
        match self.action {
            MenuAction::Invoke(_) | MenuAction::OpenWith(_) => None,
            MenuAction::Expand(index) => Some(index),
        }
    }

    /// The matching owner relinquishes precisely this session to the worker.
    pub(in crate::s2c_shell) fn dispatch(self, owner: HWND, at: POINT) {
        let mut screen = POINT::default();
        let position = match self.action {
            MenuAction::Invoke(_) | MenuAction::OpenWith(_) => {
                // SAFETY: read the owner's client origin into a live local buffer.
                unsafe {
                    let _ = ffi::ClientToScreen(owner, &raw mut screen);
                }
                (at.x.saturating_sub(screen.x), at.y.saturating_sub(screen.y))
            }
            MenuAction::Expand(_) => {
                // SAFETY: the pointer remains valid for this call only.
                if unsafe { ffi::GetCursorPos(&raw mut screen) } != 0 {
                    (screen.x, screen.y)
                } else {
                    (at.x, at.y)
                }
            }
        };
        log::info!(
            "s2c-context: dispatch session={} command={:?}",
            self.session,
            self.action
        );
        enqueue(owner, Work::Menu(self.session, self.action, position));
    }
}

#[derive(Clone, Copy)]
struct Branch {
    depth: u8,
    enabled: bool,
}

const ROOT: Branch = Branch {
    depth: 0,
    enabled: true,
};

/// How item `id` with this verb is run. Pure.
fn run(id: u32, verb: Option<&str>) -> MenuAction {
    if verb.is_some_and(|verb| verb.eq_ignore_ascii_case("openas")) {
        MenuAction::OpenWith(id)
    } else {
        MenuAction::Invoke(id)
    }
}

impl Routes {
    fn assign(&mut self, choice: Choice) -> Option<usize> {
        if self.0.len() >= MAX {
            return None;
        }
        let id = FIRST as usize + self.0.len();
        self.0.push(choice);
        Some(id)
    }

    pub(in crate::s2c_shell) fn selected(&self, id: i32) -> Option<Choice> {
        let index = usize::try_from(id.checked_sub(FIRST)?).ok()?;
        self.0.get(index).copied().filter(|entry| entry.enabled)
    }

    /// No TrackPopupMenu message is trusted as an extension-provided command id.
    /// Assign monotonically increasing local ids and enable only accessible rows.
    fn append_row(
        &mut self,
        to: HMENU,
        session: u64,
        item: &ShellMenuEntry,
        parent: Branch,
    ) -> bool {
        if parent.depth > MAX_DEPTH || self.0.len() >= MAX {
            return false;
        }
        let before = self.0.len();
        let (flags, id, label, branch) = match item {
            ShellMenuEntry::Separator => (ffi::MF_SEPARATOR, 0, None, None),
            ShellMenuEntry::Item {
                id,
                verb,
                label,
                access,
                enabled,
                checked,
                ..
            } => {
                let Some(command) = self.assign(Choice {
                    session,
                    action: run(*id, verb.as_deref()),
                    enabled: *enabled && parent.enabled,
                }) else {
                    return false;
                };
                let flags =
                    if *enabled { 0 } else { GRAYED } | if *checked { ffi::MF_CHECKED } else { 0 };
                (flags, command, Some(caption(label, *access)), None)
            }
            ShellMenuEntry::Submenu {
                label,
                access,
                enabled,
                children,
                lazy: Some(index),
                ..
            } if children.is_empty() => {
                let Some(command) = self.assign(Choice {
                    session,
                    action: MenuAction::Expand(*index),
                    enabled: *enabled && parent.enabled,
                }) else {
                    return false;
                };
                let mut title = caption(label, *access);
                title.push('…');
                (
                    if *enabled { 0 } else { GRAYED },
                    command,
                    Some(title),
                    None,
                )
            }
            ShellMenuEntry::Submenu {
                label,
                access,
                enabled,
                children,
                ..
            } => {
                // SAFETY: the display thread transfers the child tree exactly once.
                let child = unsafe { ffi::CreatePopupMenu() };
                if child.is_null() {
                    return false;
                }
                for entry in children {
                    self.append_row(
                        child,
                        session,
                        entry,
                        Branch {
                            depth: parent.depth + 1,
                            enabled: *enabled && parent.enabled,
                        },
                    );
                }
                if self.0.len() == before {
                    // SAFETY: no parent owns this empty menu.
                    unsafe {
                        let _ = ffi::DestroyMenu(child);
                    }
                    return false;
                }
                (
                    ffi::MF_POPUP | if *enabled { 0 } else { GRAYED },
                    child as usize,
                    Some(caption(label, *access)),
                    Some(child),
                )
            }
        };
        let text = label.as_deref().map(wide);
        // SAFETY: native menus copy labels and take ownership of a child only on success.
        if unsafe { ffi::AppendMenuW(to, flags, id, text.as_ref().map_or(null(), Vec::as_ptr)) }
            != 0
        {
            return true;
        }
        self.0.truncate(before);
        if let Some(child) = branch {
            // SAFETY: failed append left the child with us.
            unsafe {
                let _ = ffi::DestroyMenu(child);
            }
        }
        false
    }

    pub(in crate::s2c_shell) fn append(&mut self, root: HMENU, rows: &[Row]) -> usize {
        rows.iter()
            .filter(|(session, item)| self.append_row(root, *session, item, ROOT))
            .count()
    }

    /// Preserve the original row in More when USER32 could not append it.
    /// Never alias a failed extension id onto a local shell command.
    pub(in crate::s2c_shell) fn leftovers(&mut self, root: HMENU, rows: Vec<Row>) -> Vec<Row> {
        rows.into_iter()
            .filter(|(session, item)| !self.append_row(root, *session, item, ROOT))
            .collect()
    }

    pub(in crate::s2c_shell) fn popup(&mut self, rows: &[Row]) -> Option<HMENU> {
        // SAFETY: owned by this thread and destroyed after tracking or on failure.
        let menu = unsafe { ffi::CreatePopupMenu() };
        if menu.is_null() {
            return None;
        }
        let before = self.0.len();
        self.append(menu, rows);
        if self.0.len() > before {
            return Some(menu);
        }
        // SAFETY: an empty native menu is never attached to its owner.
        unsafe {
            let _ = ffi::DestroyMenu(menu);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_ids_and_equal_handler_ids_keep_their_source_sessions() {
        let mut paths = Routes::default();
        for (session, action, enabled) in [
            (44, MenuAction::Invoke(5), true),
            (55, MenuAction::Invoke(5), true),
            (55, MenuAction::Expand(5), true),
            (66, MenuAction::Invoke(4), false),
        ] {
            assert!(
                paths
                    .assign(Choice {
                        session,
                        action,
                        enabled
                    })
                    .is_some()
            );
        }
        for invalid in [
            i32::MIN,
            -1,
            0,
            1,
            5,
            24,
            0x7104,
            FIRST - 1,
            FIRST + 3,
            FIRST + 4,
            i32::MAX,
        ] {
            assert!(paths.selected(invalid).is_none());
        }
        assert_eq!(paths.selected(FIRST).map(|c| c.session), Some(44));
        assert_eq!(paths.selected(FIRST + 1).map(|c| c.session), Some(55));
        assert_eq!(paths.selected(FIRST + 1).and_then(Choice::lazy), None);
        assert_eq!(paths.selected(FIRST + 2).and_then(Choice::lazy), Some(5));
    }
    /// The menu host isn't in front, so the window would only flash on the taskbar.
    #[test]
    fn choose_another_app_is_asked_from_the_window_not_the_host() {
        assert_eq!(run(7, Some("openas")), MenuAction::OpenWith(7));
        assert_eq!(run(7, Some("OpenAs")), MenuAction::OpenWith(7));
        assert_eq!(run(7, Some("open")), MenuAction::Invoke(7));
        assert_eq!(run(7, None), MenuAction::Invoke(7));
    }
    #[test]
    fn too_many_actions_cannot_wrap_onto_a_native_command() {
        let mut paths = Routes::default();
        for ix in 0..MAX {
            assert_eq!(
                paths.assign(Choice {
                    session: 1,
                    action: MenuAction::Invoke(ix as u32),
                    enabled: true
                }),
                Some(FIRST as usize + ix)
            );
        }
        assert_eq!(
            paths.assign(Choice {
                session: 1,
                action: MenuAction::Invoke(0),
                enabled: true
            }),
            None
        );
        assert!(i32::try_from(MAX).is_ok_and(|limit| paths.selected(FIRST + limit).is_none()));
    }
}
