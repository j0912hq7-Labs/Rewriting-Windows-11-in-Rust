//! What the window does when asked: the attribute check boxes, the quick actions, the checksum
//! and closing. Renaming is in `rename.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use arke_core::EntryKind;
use arke_core::takeover::Target;
use gpui::{App, Context, Window};

use super::hash::hash_file;
use super::{CloseProperties, Counting, HashState, Msg, Properties, Tri};
use crate::explorer::{Explorer, spawn_thread};
use crate::settings::SettingsStore;

impl Properties {
    // ───────────────────────────── Attributes ─────────────────────────────

    pub(crate) fn attribute(&self, bit: u32) -> Tri {
        let Some(loaded) = self.loaded.as_ref() else {
            return Tri::Off;
        };
        let have = loaded
            .rows
            .iter()
            .filter(|r| r.entry.attributes & bit != 0)
            .count();
        match have {
            0 => Tri::Off,
            n if n == loaded.rows.len() => Tri::On,
            _ => Tri::Mixed,
        }
    }

    /// A click on a check box: on for all unless it is on for all already. With "apply to items
    /// inside" on, folders pass it on to everything in them.
    pub(super) fn toggle_attribute(&mut self, bit: u32, cx: &mut Context<Self>) {
        let on = self.attribute(bit) != Tri::On;
        let recursive = self.recursive;
        let Some(loaded) = self.loaded.as_mut() else {
            return;
        };
        let before: Vec<u32> = loaded.rows.iter().map(|r| r.entry.attributes).collect();
        let roots: Vec<(PathBuf, bool)> = loaded
            .rows
            .iter()
            .map(|r| (r.path.clone(), r.entry.is_dir_like()))
            .collect();
        for row in &mut loaded.rows {
            if on {
                row.entry.attributes |= bit;
            } else {
                row.entry.attributes &= !bit;
            }
        }
        self.attr_error = None;
        let (set, clear) = if on { (bit, 0) } else { (0, bit) };
        let shell = Arc::clone(&self.services.shell);
        let fs = Arc::clone(&self.services.fs);
        let tx = self.tx.clone();
        spawn_thread("properties-attributes", move || {
            let mut paths: Vec<PathBuf> = roots.iter().map(|(p, _)| p.clone()).collect();
            if recursive {
                for (path, is_dir) in &roots {
                    if *is_dir {
                        paths.extend(descendants(&*fs, path));
                    }
                }
            }
            let result = shell
                .set_attributes(&paths, set, clear)
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Attribute { before, result });
        });
        cx.notify();
    }

    // ───────────────────────────── Actions ─────────────────────────────

    pub(super) fn stop_counting(&mut self, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.counting = Counting::Stopped;
        cx.notify();
    }

    /// Windows' "Choose another app" dialog (opens the file with the pick); afterwards the name
    /// is read again.
    pub(super) fn change_app(&mut self, window: &Window) {
        let Some(row) = self.single() else {
            return;
        };
        let path = row.path.clone();
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        let owner = Explorer::owner_from(window);
        spawn_thread("properties-open-with", move || {
            let result = shell
                .choose_app(&path, owner)
                .map(|()| shell.default_app(&path))
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::App(result));
        });
    }

    /// "Change...": Windows' chooser for the default app of this file type, which opens nothing;
    /// afterwards the name is read again.
    pub(super) fn change_default_app(&mut self, window: &Window) {
        let Some(row) = self.single() else {
            return;
        };
        let path = row.path.clone();
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        let owner = Explorer::owner_from(window);
        spawn_thread("properties-default-app", move || {
            let result = shell
                .set_default_app(&path, owner)
                .map(|()| shell.default_app(&path))
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::App(result));
        });
    }

    pub(super) fn windows_properties(&self, window: &Window) {
        let paths: Vec<PathBuf> = self.targets.iter().map(|(p, _)| p.clone()).collect();
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        let owner = Explorer::owner_from(window);
        spawn_thread("properties-native", move || {
            let result = shell
                .show_properties(&paths, owner)
                .map_err(|e| e.to_string());
            let _ = tx.send(Msg::Native(result));
        });
    }

    /// Shows `path` in Arke: its folder in the window used last, with the item selected.
    pub(crate) fn reveal(path: &Path, cx: &mut Context<Self>) {
        let (folder, select) = arke_core::path::folder_and_name(path).map_or_else(
            || (path.to_path_buf(), Vec::new()),
            |(folder, name)| (folder, vec![Arc::from(name)]),
        );
        cx.defer(move |cx| show_in_arke(folder, select, false, cx));
    }

    /// "Open": a file with its program, a folder or drive in Arke.
    pub(crate) fn open_item(&self, cx: &mut Context<Self>) {
        let Some(row) = self.single() else {
            return;
        };
        let path = row.path.clone();
        if row.entry.is_dir_like() {
            cx.defer(move |cx| show_in_arke(path, Vec::new(), false, cx));
            return;
        }
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        spawn_thread("properties-open", move || {
            let result = shell.open(&path, None).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Action(result));
        });
    }

    /// "Open in new tab": the folder, in a tab of the window used last.
    pub(crate) fn open_in_new_tab(&self, cx: &mut Context<Self>) {
        if let Some(row) = self.single() {
            let path = row.path.clone();
            cx.defer(move |cx| show_in_arke(path, Vec::new(), true, cx));
        }
    }

    /// "Copy path": quoted, one per line, as the menu does.
    pub(crate) fn copy_path(&self) {
        let text = self
            .targets
            .iter()
            .map(|(p, _)| format!("\"{}\"", arke_core::path::shown_text(p)))
            .collect::<Vec<_>>()
            .join("\r\n");
        self.copy_text(text);
    }

    pub(super) fn copy_text(&self, text: String) {
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        spawn_thread("properties-copy", move || {
            let result = shell.set_clipboard_text(&text).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Action(result));
        });
    }

    /// Pins the folder (or drive) to the favorites, or takes it off them.
    pub(crate) fn toggle_favorite(&self, cx: &mut Context<Self>) {
        let (Some(row), Some(loaded)) = (self.single(), self.loaded.as_ref()) else {
            return;
        };
        let path = row.path.clone();
        let places = loaded.places.clone();
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.toggle_pin(&path, &places);
                },
                cx,
            );
        });
    }

    pub(super) fn is_favorite(&self, cx: &mut App) -> bool {
        let (Some(row), Some(loaded)) = (self.single(), self.loaded.as_ref()) else {
            return false;
        };
        SettingsStore::global(cx)
            .read(cx)
            .settings
            .is_pinned(&row.path, &loaded.places)
    }

    /// Removes the internet mark.
    pub(crate) fn unblock(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.single() else {
            return;
        };
        let path = row.path.clone();
        let shell = Arc::clone(&self.services.shell);
        let tx = self.tx.clone();
        self.unblock_error = None;
        spawn_thread("properties-unblock", move || {
            let result = shell.unblock(&path).map_err(|e| e.to_string());
            let _ = tx.send(Msg::Unblocked(result));
        });
        cx.notify();
    }

    /// Starts the SHA-256 of the file. Reads it in pieces, so it can be cancelled.
    pub(crate) fn start_hash(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self
            .single()
            .filter(|r| !r.entry.is_dir_like() && !r.entry.is_cloud_placeholder())
        else {
            return;
        };
        if matches!(self.hash, HashState::Running(_)) {
            return;
        }
        let path = row.path.clone();
        let total = row.entry.size;
        let fs = Arc::clone(&self.services.fs);
        let tx = self.tx.clone();
        self.hash_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.hash_cancel = Arc::clone(&cancel);
        self.hash = HashState::Running(0);
        spawn_thread("properties-hash", move || {
            let state = match hash_file(&*fs, &path, total, &cancel, &mut |percent| {
                let _ = tx.send(Msg::Hash(HashState::Running(percent)));
            }) {
                Ok(Some(hex)) => HashState::Done(hex),
                // Cancelled: the window already knows.
                Ok(None) => return,
                Err(err) => HashState::Failed(err.to_string()),
            };
            let _ = tx.send(Msg::Hash(state));
        });
        cx.notify();
    }

    pub(crate) fn cancel_hash(&mut self, cx: &mut Context<Self>) {
        self.hash_cancel.store(true, Ordering::Relaxed);
        if matches!(self.hash, HashState::Running(_)) {
            self.hash = HashState::Idle;
        }
        cx.notify();
    }

    pub(super) fn close(
        &mut self,
        _: &CloseProperties,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        self.close_window(window);
    }

    /// Closes the window; a folder still being counted stops with it.
    pub(super) fn close_window(&self, window: &mut Window) {
        self.cancel.store(true, Ordering::Relaxed);
        self.hash_cancel.store(true, Ordering::Relaxed);
        window.remove_window();
    }

    // ───────────────────────────── S2C NTFS Security Actions ─────────────────────────────

    #[cfg(windows)]
    pub(super) fn ntfs_select_principal(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(snap) = self.ntfs.snapshot.as_ref()
            && ix < snap.principals.len()
        {
            self.ntfs.selected = ix;
            cx.notify();
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_set_owner_admins(&mut self, cx: &mut Context<Self>) {
        const ADMINISTRATORS: &str = "S-1-5-32-544";
        let owned = |s: &crate::s2c_shell::security_cli::ntfs_acl::NtfsSecuritySnapshot| {
            s.owner_sid == ADMINISTRATORS
        };
        self.ntfs.owner_override =
            (!self.ntfs.saved.as_ref().is_some_and(owned)).then(|| ADMINISTRATORS.to_owned());
        self.ntfs.status = None;
        cx.notify();
    }

    #[cfg(windows)]
    pub(super) fn ntfs_set_inheritance(
        &mut self,
        mode: crate::s2c_shell::security_cli::ntfs_acl::InheritanceMode,
        cx: &mut Context<Self>,
    ) {
        use crate::s2c_shell::security_cli::ntfs_acl::InheritanceMode;
        if let Some(snap) = self.ntfs.snapshot.as_mut() {
            snap.inheritance_mode = mode;
            snap.dacl_protected = !matches!(mode, InheritanceMode::Enable);
            let snap = &*snap;
            let shown = |ix: usize| snap.principals.get(ix).is_some_and(|row| snap.keeps(row));
            if !shown(self.ntfs.selected) {
                self.ntfs.selected = (0..snap.principals.len())
                    .find(|ix| shown(*ix))
                    .unwrap_or(0);
            }
            self.ntfs.status = None;
            cx.notify();
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_add_preset(&mut self, preset: u8, cx: &mut Context<Self>) {
        use crate::s2c_shell::security_cli::ntfs_acl::build_preset_principal_row;
        let Some(snap) = self.ntfs.snapshot.as_mut() else {
            return;
        };
        let (sid, row) = build_preset_principal_row(preset, snap.is_dir);
        if let Some(existing) = snap
            .principals
            .iter()
            .position(|p| p.sid.eq_ignore_ascii_case(sid) && !p.is_inherited)
        {
            self.ntfs.selected = existing;
        } else {
            snap.principals.push(row);
            self.ntfs.selected = snap.principals.len().saturating_sub(1);
        }
        self.ntfs.status = None;
        cx.notify();
    }

    #[cfg(windows)]
    pub(super) fn ntfs_remove_selected(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = self.ntfs.snapshot.as_mut() else {
            return;
        };
        if self.ntfs.selected < snap.principals.len() {
            snap.own_entry(self.ntfs.selected);
            snap.principals.remove(self.ntfs.selected);
            if self.ntfs.selected >= snap.principals.len() && !snap.principals.is_empty() {
                self.ntfs.selected = snap.principals.len() - 1;
            }
            self.ntfs.status = None;
            cx.notify();
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_toggle_deny(&mut self, want_deny: bool, cx: &mut Context<Self>) {
        use crate::s2c_shell::security_cli::ntfs_acl::AccessKind;
        if let Some(row) = self.ntfs.editable_row() {
            row.access_kind = if want_deny {
                AccessKind::Deny
            } else {
                AccessKind::Allow
            };
            self.ntfs.status = None;
            cx.notify();
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_toggle_perm(
        &mut self,
        perm: crate::s2c_shell::security_cli::ntfs_acl::StdPerm,
        enable: bool,
        cx: &mut Context<Self>,
    ) {
        use crate::s2c_shell::security_cli::ntfs_acl::toggle_std_perm_mask;
        if let Some(row) = self.ntfs.editable_row() {
            row.mask = toggle_std_perm_mask(row.mask, perm, enable);
            self.ntfs.status = None;
            cx.notify();
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_apply_now(&mut self, cx: &mut Context<Self>) {
        use crate::s2c_shell::l10n::tr_ui;
        use crate::s2c_shell::security_cli::ntfs_acl::{
            apply_acl_request_elevated_if_needed, read_ntfs_security,
        };
        let (Some(snap), Some(saved)) = (self.ntfs.snapshot.as_ref(), self.ntfs.saved.as_ref())
        else {
            return;
        };
        if !self.ntfs.has_changes() {
            return;
        }
        let owner = self.ntfs.owner_override.clone();
        let req = snap.to_apply_request(saved, owner, self.ntfs.recursive);
        let path = snap.path.clone();
        let tx = self.tx.clone();
        let ok_text = tr_ui("sec.applied_ok").to_owned();
        self.ntfs.status = None;
        spawn_thread(
            "properties-ntfs-apply",
            move || match apply_acl_request_elevated_if_needed(&req) {
                Ok(_) => {
                    let refreshed = read_ntfs_security(&path).ok();
                    let _ = tx.send(Msg::NtfsLoaded(refreshed, Some((true, ok_text))));
                }
                Err(err) => {
                    let _ = tx.send(Msg::NtfsLoaded(None, Some((false, err))));
                }
            },
        );
        cx.notify();
    }

    #[cfg(windows)]
    pub(super) fn ntfs_take_ownership(&mut self, cx: &mut Context<Self>) {
        use crate::s2c_shell::l10n::tr_ui;
        use crate::s2c_shell::security_cli::ntfs_acl::{
            execute_take_ownership_cli, read_ntfs_security,
        };
        let Some(snap) = self.ntfs.snapshot.as_ref() else {
            return;
        };
        let path = snap.path.clone();
        let tx = self.tx.clone();
        let ok_text = tr_ui("sec.applied_ok").to_owned();
        self.ntfs.status = None;
        spawn_thread("properties-ntfs-takeown", move || {
            let status = match execute_take_ownership_cli(&path, false) {
                Ok(_) => (true, ok_text),
                Err(err) => (false, err),
            };
            // Read again after a failure too: the folder itself may have changed, with something in it that did not.
            let refreshed = read_ntfs_security(&path).ok();
            let _ = tx.send(Msg::NtfsLoaded(refreshed, Some(status)));
        });
        cx.notify();
    }

    #[cfg(windows)]
    pub(super) fn ntfs_open_standalone(&self) {
        if let Some(snap) = self.ntfs.snapshot.as_ref() {
            let path = snap.path.clone();
            let tx = self.tx.clone();
            spawn_thread("properties-ntfs-standalone", move || {
                if let Err(err) = crate::s2c_shell::security_cli::spawn_ntfs_security(&path) {
                    let _ = tx.send(Msg::NtfsLoaded(None, Some((false, err))));
                }
            });
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_open_win_security(&self) {
        if let Some(snap) = self.ntfs.snapshot.as_ref() {
            let path = snap.path.clone();
            let tx = self.tx.clone();
            spawn_thread("properties-ntfs-winsec", move || {
                if let Err(err) =
                    crate::s2c_shell::security_cli::spawn_native_properties(&path, Some("Security"))
                {
                    let _ = tx.send(Msg::NtfsLoaded(None, Some((false, err))));
                }
            });
        }
    }

    #[cfg(windows)]
    pub(super) fn ntfs_open_adv_acl(&self) {
        if let Some(snap) = self.ntfs.snapshot.as_ref() {
            let path = snap.path.clone();
            let tx = self.tx.clone();
            spawn_thread("properties-ntfs-advacl", move || {
                if let Err(err) = crate::s2c_shell::security_cli::spawn_advanced_acl(&path) {
                    let _ = tx.send(Msg::NtfsLoaded(None, Some((false, err))));
                }
            });
        }
    }
}

/// Brings Arke's window used last to the front on `folder`, with `select` selected; `new_tab`
/// opens it in a tab of its own.
fn show_in_arke(folder: PathBuf, select: Vec<Arc<str>>, new_tab: bool, cx: &mut App) {
    let last = cx
        .try_global::<crate::workspace::LastActiveWindow>()
        .and_then(|l| l.0)
        .and_then(|w| w.downcast::<crate::workspace::Workspace>());
    let window = last.or_else(|| {
        cx.windows()
            .into_iter()
            .rev()
            .find_map(|w| w.downcast::<crate::workspace::Workspace>())
    });
    let Some(window) = window else {
        return;
    };
    let _ = window.update(cx, |workspace, window, cx| {
        if new_tab {
            workspace.open_tab(folder, usize::MAX, true, window, cx);
        } else {
            workspace.open_external(Target::Folder(folder), select, window, cx);
        }
        window.activate_window();
    });
}

/// Every file and folder below `root`, links not followed. Background thread.
fn descendants(fs: &dyn arke_core::Fs, root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs.read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = dir.join(&*entry.name);
            match entry.kind {
                EntryKind::Dir => {
                    stack.push(path.clone());
                    found.push(path);
                }
                EntryKind::File => found.push(path),
                EntryKind::Link { .. } => {}
            }
        }
    }
    found
}
