//! The context menu's backing rows and command objects stay untouched.
//! Only the expanded view moves ambiguous *static* labels out of the first
//! layer. Dynamic submenus must retain their current fill/open path.
use super::{MenuEntry, entry_pin};
use crate::shell::rows::names::Captions;

fn dynamic(entry: &MenuEntry) -> bool {
    match entry {
        MenuEntry::Submenu { children, lazy, .. } => lazy.is_some() || children.iter().any(dynamic),
        MenuEntry::Actions(_) | MenuEntry::Item(_) | MenuEntry::Separator => false,
    }
}

fn name(entry: &MenuEntry) -> Option<&str> {
    match entry {
        MenuEntry::Item(item) => Some(&item.label),
        MenuEntry::Submenu { label, .. } => Some(label),
        MenuEntry::Actions(_) | MenuEntry::Separator => None,
    }
}

pub(super) fn separate(
    rows: &mut Vec<MenuEntry>,
    local: &[&str],
    pinned: &[&MenuEntry],
) -> Vec<MenuEntry> {
    let mut captions = Captions::default();
    let mut extra = Vec::new();
    for entry in pinned
        .iter()
        .copied()
        .chain(rows.iter().filter(|entry| dynamic(entry)))
    {
        if let Some(label) = name(entry) {
            let _ = captions.conflict(label, local);
        }
    }
    for item in std::mem::take(rows) {
        if matches!(item, MenuEntry::Separator) {
            if rows
                .last()
                .is_some_and(|last| !matches!(last, MenuEntry::Separator))
            {
                rows.push(item);
            }
            continue;
        }
        if entry_pin(&item).is_some()
            && !dynamic(&item)
            && name(&item).is_some_and(|text| captions.conflict(text, local))
        {
            extra.push(item);
        } else {
            rows.push(item);
        }
    }
    if matches!(rows.last(), Some(MenuEntry::Separator)) {
        rows.pop();
    }
    extra
}
