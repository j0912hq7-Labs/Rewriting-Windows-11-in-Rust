//! The resident Arke's notification area icon and its menu.

use gpui::App;

use crate::explorer::Services;
use crate::settings;

/// S2C Scheme B Native System Explorer (`C:\Windows\explorer.exe`):
/// NEVER register a third-party Arke tray icon or "Quit" menu in the taskbar!
pub(crate) fn install_tray(
    _cx: &mut App,
    _services: &Services,
    _store: &gpui::Entity<settings::SettingsStore>,
) {
    // Permanently disabled: native Windows Explorer must never appear as a quittable tray app.
}
