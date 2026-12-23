//! S2C (#2445): the other programs' items that say the same as another row of the menu.
//!
//! With the items in the main menu, one of them may say what a row of Arke's or another
//! program's says already ("Copy as path" twice, "Print" twice). Which one is which can't be
//! told, but each is a command of its own, so none is dropped: the later ones go into a submenu
//! at the end of the items. The rows as read (`ContextMenu::source`) are not touched: this only
//! says where each is drawn.
//!
//! It goes by what the rows say and are, not by whether they are read yet, so a row is in the
//! same place before and after (`recall.rs`, #2446). A submenu always stays: it is opened and
//! filled where it is, and it is no second row of a command.

use rust_i18n::t;

use super::MenuEntry;
use crate::shell::rows::names::Captions;

/// A row of the block, and whether it is an item of a program, there now or the last time.
pub(super) type Row = (MenuEntry, bool);

const fn is_submenu(entry: &MenuEntry) -> bool {
    matches!(entry, MenuEntry::Submenu { .. })
}

fn name(entry: &MenuEntry) -> Option<&str> {
    match entry {
        MenuEntry::Item(item) => Some(&item.label),
        MenuEntry::Submenu { label, .. } => Some(label),
        MenuEntry::Actions(_) | MenuEntry::Separator => None,
    }
}

/// `rows` as they are drawn in the menu, without a line at either end or two in a row, and apart
/// from them the items that say the same as another, in their order. `local`: the verbs of
/// Arke's own rows; `pinned`: the items drawn above the block.
pub(super) fn separate(
    rows: Vec<Row>,
    local: &[&str],
    pinned: &[&MenuEntry],
) -> (Vec<MenuEntry>, Vec<MenuEntry>) {
    let mut captions = Captions::default();
    let submenus = rows.iter().map(|(entry, _)| entry);
    let staying = submenus.filter(|entry| is_submenu(entry));
    for label in pinned.iter().copied().chain(staying).filter_map(name) {
        captions.conflict(label, local);
    }
    let mut shown: Vec<MenuEntry> = Vec::with_capacity(rows.len());
    let mut same = Vec::new();
    for (entry, of_program) in rows {
        let line = matches!(entry, MenuEntry::Separator);
        if line
            && shown
                .last()
                .is_none_or(|last| matches!(last, MenuEntry::Separator))
        {
            continue;
        }
        let movable = of_program && !is_submenu(&entry);
        if movable && name(&entry).is_some_and(|label| captions.conflict(label, local)) {
            same.push(entry);
        } else {
            shown.push(entry);
        }
    }
    if matches!(shown.last(), Some(MenuEntry::Separator)) {
        shown.pop();
    }
    (shown, same)
}

/// The submenu with the rows `same`.
pub(super) fn submenu_of(same: Vec<MenuEntry>) -> MenuEntry {
    MenuEntry::Submenu {
        label: t!("menu.more_options").into(),
        access: None,
        enabled: true,
        icon: None,
        glyph: None,
        children: same,
        shell: true,
        lazy: None,
        key: None,
        pin: None,
    }
}

/// Whether `entry`, a row of the block, is [`submenu_of`]: every submenu of a program's is known
/// by a pin key, or greyed.
pub(super) const fn is_submenu_of_same(entry: &MenuEntry) -> bool {
    matches!(
        entry,
        MenuEntry::Submenu {
            shell: true,
            enabled: true,
            pin: None,
            ..
        }
    )
}

#[cfg(test)]
mod tests {
    use super::super::super::recall::grey;
    use super::super::super::{MenuCommand, MenuItem, text_row};
    use super::*;

    fn item(id: u32, label: &str) -> MenuEntry {
        MenuEntry::Item(MenuItem {
            pin: Some(label.to_owned()),
            ..text_row(label.to_owned().into(), None, MenuCommand::Shell(id), true)
        })
    }

    fn submenu(label: &str) -> MenuEntry {
        let MenuEntry::Submenu {
            access,
            enabled,
            icon,
            glyph,
            children,
            shell,
            lazy,
            key,
            ..
        } = submenu_of(Vec::new())
        else {
            unreachable!()
        };
        MenuEntry::Submenu {
            label: label.to_owned().into(),
            access,
            enabled,
            icon,
            glyph,
            children,
            shell,
            lazy,
            key,
            pin: Some(label.to_owned()),
        }
    }

    fn labels(rows: &[MenuEntry]) -> Vec<&str> {
        rows.iter().map(|row| name(row).unwrap_or("—")).collect()
    }

    fn ids(rows: &[MenuEntry]) -> Vec<Option<MenuCommand>> {
        rows.iter()
            .map(|row| match row {
                MenuEntry::Item(item) => Some(item.command),
                _ => None,
            })
            .collect()
    }

    fn of_programs(rows: Vec<MenuEntry>) -> Vec<Row> {
        rows.into_iter()
            .map(|row| {
                let item = !matches!(row, MenuEntry::Separator);
                (row, item)
            })
            .collect()
    }

    /// Two programs' commands of the same name are both there: the second in the submenu, with
    /// its own id. So is one that says what a row of Arke's says.
    #[test]
    fn a_second_command_of_the_same_name_can_still_be_run() {
        let rows = of_programs(vec![
            item(1, "Scan"),
            MenuEntry::Separator,
            item(2, "Scan"),
            item(3, "Rename"),
            MenuEntry::Separator,
            item(4, "Print"),
        ]);
        let (shown, same) = separate(rows, &["rename"], &[]);
        assert_eq!(labels(&shown), ["Scan", "—", "Print"]);
        assert_eq!(
            ids(&same),
            [Some(MenuCommand::Shell(2)), Some(MenuCommand::Shell(3))]
        );
        assert!(is_submenu_of_same(&submenu_of(same)));
    }

    /// One of the two is pinned above the block: the other one is still in the menu.
    #[test]
    fn the_twin_of_a_pinned_command_stays_in_the_menu() {
        let pinned = item(1, "Scan");
        let (shown, same) = separate(of_programs(vec![item(2, "Scan")]), &[], &[&pinned]);
        assert!(shown.is_empty());
        assert_eq!(ids(&same), [Some(MenuCommand::Shell(2))]);
    }

    /// Before the items are read, once they are, and with one of them gone: every row is where it
    /// was, so a click hits the one it was meant for (#2446).
    #[test]
    fn rows_are_in_the_same_place_before_and_after_reading() {
        let rows = |ids: [u32; 3], gone: bool| {
            let mut rows = vec![
                item(ids[0], "Scan"),
                item(ids[1], "Rename"),
                submenu("Scan"),
                item(ids[2], "Share"),
            ];
            if gone {
                grey(&mut rows[1]);
            }
            of_programs(rows)
        };
        let before = separate(rows([0, 0, 0], false), &["rename"], &[]);
        let read = separate(rows([7, 8, 9], false), &["rename"], &[]);
        let gone = separate(rows([7, 8, 9], true), &["rename"], &[]);
        assert_eq!(labels(&before.0), ["Scan", "Share"]);
        assert_eq!(labels(&before.1), ["Scan", "Rename"]);
        for after in [read, gone] {
            assert_eq!(labels(&after.0), labels(&before.0));
            assert_eq!(labels(&after.1), labels(&before.1));
        }
        assert!(!is_submenu_of_same(&submenu("Scan")));
    }

    /// What is no item (a line, "No other options") is never put aside.
    #[test]
    fn notes_stay() {
        let note = |text: &'static str| {
            let row = text_row(text.into(), None, MenuCommand::MoreOptions, false);
            (MenuEntry::Item(row), false)
        };
        let (shown, same) = separate(vec![note("Copy"), note("Copy")], &["copy"], &[]);
        assert_eq!(labels(&shown), ["Copy", "Copy"]);
        assert!(same.is_empty());
    }
}
