//! S2C: the classic menu. It has no row of icon buttons (Windows 11's): New folder, Cut, Copy,
//! Rename and Delete are rows above Properties, as in the menus of Windows 7 and 10. And the rows
//! only S2C has: what runs as administrator, an item's owner and permissions, a shortcut on the
//! desktop and the taskbar.
//!
//! The file list's menus (`build.rs`), the ones of places outside it (`side.rs`) and the ones
//! Settings draws (`sample.rs`) all have them from here, so what Settings shows is what opens.

#[cfg(windows)]
use std::path::Path;

use rust_i18n::t;

use super::build::more_options;
use super::{KEYED, MenuCommand, MenuEntry, MenuItem, item, item_if, lab};

/// The rows every menu of items ends with. `new_folder`: a folder's, for the new one in it;
/// `rename`: whether the items can be renamed from here; `owner`: the item is on a disk, which
/// has an owner and permissions of it.
pub(super) fn closing_rows(new_folder: bool, rename: bool, owner: bool) -> Vec<MenuEntry> {
    use MenuCommand as C;
    let mut rows = Vec::with_capacity(12);
    if new_folder {
        rows.push(item(
            lab("new_folder", t!("menu.new_folder")),
            None,
            C::NewFolderIn,
        ));
    }
    rows.extend([
        item(lab("cut", t!("menu.cut")), KEYED, C::Cut),
        item(lab("copy", t!("menu.copy")), KEYED, C::Copy),
        // Works on multiple items too: renames all selected to "name (1)", "name (2)", ...
        item_if(rename, lab("rename", t!("menu.rename")), KEYED, C::Rename),
        item(lab("delete", t!("menu.delete")), KEYED, C::Delete),
        MenuEntry::Separator,
    ]);
    #[cfg(windows)]
    if owner {
        rows.extend(owner_rows());
        rows.push(MenuEntry::Separator);
    }
    #[cfg(not(windows))]
    let _ = owner;
    rows.extend([
        item(
            lab("props", t!("menu.properties")),
            Some("Alt+Enter"),
            C::Properties,
        ),
        MenuEntry::Separator,
        more_options(),
    ]);
    rows
}

/// `buttons`, which would be a row of icons, as rows of the menu `entries` of a place: above
/// "Copy path", where a menu with Copy alone of them has it, or else above "More options". They
/// show no key: Delete and the others do nothing to a folder of the tree, only to the list's.
pub(super) fn insert_rows(entries: &mut Vec<MenuEntry>, buttons: Vec<MenuItem>) {
    let path = |entry: &MenuEntry| matches!(entry, MenuEntry::Item(row) if row.command == MenuCommand::CopyPath);
    let more = |entry: &MenuEntry| matches!(entry, MenuEntry::Submenu { shell: true, .. });
    let at = entries
        .iter()
        .position(path)
        .or_else(|| entries.iter().position(more))
        .unwrap_or(entries.len());
    entries.splice(at..at, buttons.into_iter().map(MenuEntry::Item));
}

/// Whether `path` is an item Windows itself has, on a disk or a share, with attributes to read:
/// what is done with the rows here needs one.
#[cfg(windows)]
pub(super) fn on_disk(path: &Path) -> bool {
    crate::s2c_shell::security_cli::ntfs_acl::query_raw_attributes(path).is_some()
}

/// Files "Run as administrator" is offered for: programs, scripts, installers, consoles and
/// shortcuts (`.exe .com .cmd .bat .ps1 .msi .msc .lnk`).
#[cfg(windows)]
pub(super) fn runas_capable(path: &Path) -> bool {
    crate::s2c_shell::security_cli::is_runas_capable_path(path)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("msc") || e.eq_ignore_ascii_case("com"))
}

/// A row of S2C's own, named by `key` of its text table.
#[cfg(windows)]
fn own_row(key: &str, command: MenuCommand) -> MenuEntry {
    item(crate::s2c_shell::l10n::tr_ui(key), None, command)
}

/// "Run as administrator".
#[cfg(windows)]
pub(super) fn run_as_admin() -> MenuEntry {
    own_row("sec.run_as_admin", MenuCommand::RunAsAdmin)
}

/// The Command Prompt and PowerShell as administrator, below Arke's own terminal row.
#[cfg(windows)]
pub(super) fn admin_terminals() -> [MenuEntry; 2] {
    [
        own_row("sec.open_cmd_admin", MenuCommand::OpenAdminCmd),
        own_row("sec.open_ps_admin", MenuCommand::OpenAdminPowerShell),
    ]
}

/// Taking an item over and its permissions.
#[cfg(windows)]
pub(super) fn owner_rows() -> [MenuEntry; 2] {
    [
        own_row("sec.take_ownership", MenuCommand::TakeSuperAdminOwnership),
        own_row("sec.ntfs_permissions", MenuCommand::NtfsPermissions),
    ]
}

/// "Pin to taskbar", or the row that takes the pin away.
#[cfg(windows)]
pub(super) fn taskbar_pin(pinned: bool) -> MenuEntry {
    if pinned {
        own_row("r3m.menu.unpin_taskbar", MenuCommand::UnpinFromTaskbar)
    } else {
        own_row("r3m.menu.pin_taskbar", MenuCommand::PinToTaskbar)
    }
}

/// R3 (Bug 9): "Send to Desktop (create shortcut)", right in the menu.
#[cfg(windows)]
pub(super) fn send_to_desktop() -> MenuEntry {
    own_row("r3m.menu.send_to_desktop", MenuCommand::SendToDesktop)
}
