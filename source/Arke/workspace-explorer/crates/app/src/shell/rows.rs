//! Windows context-menu classification shared by Explorer and the ordinary desktop.
//! Never infer a command or its destination from its user-visible name.

use super::{ShellMenuEntry, tidy_separators};

/// One counter per process. A newer group supersedes earlier handler sessions.
pub(crate) fn next_request() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(windows)]
pub(crate) mod desktop;

pub(crate) mod names;

pub(crate) fn covered(verb: &str, local: &[&str]) -> bool {
    local.iter().any(|v| v.eq_ignore_ascii_case(verb))
}

/// Windows menu items that are of no use outside File Explorer. Pinning to Start only works from
/// there: to any other program Windows answers "access denied" (#344), and Files hides it too. A
/// file's "Add to Favorites" adds it to File Explorer's Home, so in Arke, which has favorites of
/// its own, it looked as if nothing happened (#666).
pub(crate) const EXPLORER_ONLY_VERBS: &[&str] =
    &["pintostartscreen", "unpinfromstartscreen", "pintohomefile"];

/// Whether `verb` is a packaged app's command (its class id, `{...}`).
pub(crate) fn is_class_id(verb: Option<&str>) -> bool {
    verb.is_some_and(|v| v.len() == 38 && v.starts_with('{') && v.ends_with('}'))
}

/// The Windows menu without what is blocked for File Explorer (`Shell Extensions\Blocked`,
/// #731): the rows whose canonical verb is a blocked class id (a packaged app's command), at any
/// level. A submenu left with nothing goes too.
pub(crate) fn without_blocked(
    entries: Vec<ShellMenuEntry>,
    blocked: &[String],
) -> Vec<ShellMenuEntry> {
    if blocked.is_empty() {
        return entries;
    }
    let kept = entries
        .into_iter()
        .filter_map(|entry| match entry {
            ShellMenuEntry::Item {
                verb: Some(ref verb),
                ..
            } if is_blocked(verb, blocked) => None,
            ShellMenuEntry::Submenu {
                label,
                access,
                enabled,
                icon,
                children,
                lazy,
            } => {
                let had = !children.is_empty();
                let children = without_blocked(children, blocked);
                (!had || !children.is_empty() || lazy.is_some()).then_some(
                    ShellMenuEntry::Submenu {
                        label,
                        access,
                        enabled,
                        icon,
                        children,
                        lazy,
                    },
                )
            }
            other => Some(other),
        })
        .collect();
    tidy_separators(kept)
}

/// Whether two menu texts are the same, case and the spaces around them aside.
pub(crate) fn same_label(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Whether class id `clsid` (`{...}`, any case, with braces or without) is among `blocked`.
pub(crate) fn is_blocked(clsid: &str, blocked: &[String]) -> bool {
    let bare = |s: &str| {
        s.trim()
            .trim_start_matches('{')
            .trim_end_matches('}')
            .to_ascii_lowercase()
    };
    let clsid = bare(clsid);
    clsid.len() == 36 && blocked.iter().any(|b| bare(b) == clsid)
}
