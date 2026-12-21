//! Several files opened by one call (#747): the Shell's default verb on all of them at once, as
//! File Explorer does for Enter on a selection. A player then gets the files as one playlist in
//! one window, and a program registered as single-instance gets them in the one it has, instead
//! of one window per file. The verb's own registration (`MultiSelectModel`: Player, Document or
//! Single) decides how they reach the program: Windows runs a `Single` verb once per file itself.
//!
//! Asked with `CMF_DEFAULTONLY`, which keeps Windows from loading the context-menu extensions
//! it would otherwise ask for their items: only the file type's own verbs are read, as when
//! `ShellExecuteEx` opens one file.

use std::path::PathBuf;

use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, IContextMenu, ILFindLastID,
    ILFree, IShellFolder, SHBindToParent, SHParseDisplayName,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GET_MENU_DEFAULT_ITEM_FLAGS, GetMenuDefaultItem, SW_SHOWNORMAL,
};
use windows::core::{PCSTR, PCWSTR};

use crate::error::PlatformError;

#[cfg(test)]
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
/// Maximum 16-bit `MAKEINTRESOURCE` command offset accepted by `IContextMenu::InvokeCommand`.
const MAX_NUMERIC_VERB: usize = 0xFFFF;
use crate::windows::menu::wide_dir_to_acp_nul;
use arke_core::wide;

/// Absolute PIDLs, freed on drop.
struct Pidls(Vec<*mut ITEMIDLIST>);

impl Drop for Pidls {
    fn drop(&mut self) {
        for &pidl in &self.0 {
            // SAFETY: each pidl was allocated by SHParseDisplayName and is freed once, here.
            unsafe { ILFree(Some(pidl.cast_const())) };
        }
    }
}

/// Runs the default verb of `files` (all in one folder) as one command. Fails, with nothing
/// started, when they are not in one folder or their type has no default verb: the caller opens
/// them one by one then. Returns once the verb has been handed to its program. Background
/// thread: it runs the file types' own Shell code.
pub fn open_together(files: &[PathBuf]) -> Result<(), PlatformError> {
    debug_assert!(!arke_core::fs::is_ui_thread());
    let Some(folder) = files.first().and_then(|f| f.parent()) else {
        return Err(PlatformError::Unsupported);
    };
    if files.iter().any(|f| f.parent() != Some(folder)) {
        return Err(PlatformError::Unsupported);
    }
    let directory = wide(folder.as_os_str());
    // SAFETY: initializes STA on this dedicated background thread; the Shell needs COM.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let result = invoke_default(files, &directory);
    if com.is_ok() {
        // SAFETY: pairs with the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    result
}

fn build_default_invoke_info(
    verb: usize,
    ansi_dir: Option<&[u8]>,
) -> Result<CMINVOKECOMMANDINFOEX, PlatformError> {
    if verb > MAX_NUMERIC_VERB {
        return Err(PlatformError::Unsupported);
    }
    let dir_ptr = ansi_dir
        .filter(|b| b.last() == Some(&0))
        .map_or(PCSTR::null(), |b| PCSTR(b.as_ptr()));
    Ok(CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: 0,
        lpVerb: PCSTR(std::ptr::without_provenance(verb & MAX_NUMERIC_VERB)),
        lpVerbW: PCWSTR::null(),
        lpDirectory: dir_ptr,
        lpDirectoryW: PCWSTR::null(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    })
}

fn invoke_default(files: &[PathBuf], directory: &[u16]) -> Result<(), PlatformError> {
    if files.is_empty() {
        return Err(PlatformError::Unsupported);
    }
    let mut pidls = Pidls(Vec::new());
    for file in files {
        let name = wide(file.as_os_str());
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: name is NUL-terminated; pidl is a valid out pointer, owned by `pidls` on success.
        unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &raw mut pidl, 0, None) }
            .map_err(|source| PlatformError::Path {
                path: file.clone(),
                source: source.into(),
            })?;
        if pidl.is_null() {
            return Err(PlatformError::Path {
                path: file.clone(),
                source: windows::core::Error::from(E_FAIL).into(),
            });
        }
        pidls.0.push(pidl);
    }
    // SAFETY: the first PIDL is a valid non-null absolute PIDL, alive until `pidls` is dropped.
    let parent: IShellFolder = unsafe { SHBindToParent(pidls.0[0], None) }?;
    let mut children: Vec<*const ITEMIDLIST> = Vec::with_capacity(pidls.0.len());
    for &p in &pidls.0 {
        // SAFETY: ILFindLastID points into the same valid PIDL allocation until `pidls` is dropped.
        let last = unsafe { ILFindLastID(p) }.cast_const();
        if last.is_null() {
            return Err(PlatformError::Unsupported);
        }
        children.push(last);
    }
    // SAFETY: the child PIDLs are valid and non-null for the call.
    let menu: IContextMenu = unsafe { parent.GetUIObjectOf(HWND::default(), &children, None) }?;
    // SAFETY: creates an empty popup menu; destroyed below.
    let hmenu = unsafe { CreatePopupMenu() }?;
    let result = (|| {
        // SAFETY: hmenu is valid; command IDs range over 1..=0x7FFF.
        unsafe { menu.QueryContextMenu(hmenu, 0, 1, 0x7FFF, CMF_DEFAULTONLY) }.ok()?;
        // SAFETY: hmenu is valid. The command's ID, not its position; -1 when there is no default.
        let id = unsafe { GetMenuDefaultItem(hmenu, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0)) };
        if id == u32::MAX || id == 0 {
            return Err(PlatformError::Unsupported);
        }
        // MAKEINTRESOURCEA: the 16-bit offset of the command (IDs start at 1 in QueryContextMenu).
        let verb = (id - 1) as usize;
        let ansi_dir = wide_dir_to_acp_nul(directory);
        let info = build_default_invoke_info(verb, ansi_dir.as_deref())?;
        // SAFETY: info is initialized without CMIC_MASK_UNICODE, lpVerbW/lpDirectoryW are null,
        // and `ansi_dir` outlives InvokeCommand.
        let invoked = unsafe { menu.InvokeCommand((&raw const info).cast::<CMINVOKECOMMANDINFO>()) };
        drop(ansi_dir);
        invoked?;
        Ok(())
    })();
    // Ignored: it fails only for a menu that is already gone.
    // SAFETY: hmenu was created above and not yet destroyed.
    let _ = unsafe { DestroyMenu(hmenu) };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_invoke_info_uses_ansi_offset_and_null_wide_pointers() {
        let dir_w = wide(r"C:\Users\Public");
        let ansi = wide_dir_to_acp_nul(&dir_w).expect("ASCII directory converts to CP_ACP");
        assert_eq!(ansi.last(), Some(&0));

        let info = build_default_invoke_info(2, Some(&ansi)).unwrap();
        assert_eq!(info.fMask, 0);
        assert_eq!(info.fMask & CMIC_MASK_UNICODE, 0);
        assert!(info.lpVerbW.is_null());
        assert!(info.lpDirectoryW.is_null());
        assert_eq!(info.lpVerb.0 as usize, 2);
        assert_eq!(info.lpDirectory.0, ansi.as_ptr());

        let empty_dir = build_default_invoke_info(0, None).unwrap();
        assert_eq!(empty_dir.lpVerb.0 as usize, 0);
        assert!(empty_dir.lpVerbW.is_null());
        assert!(empty_dir.lpDirectory.is_null());
        assert!(empty_dir.lpDirectoryW.is_null());

        assert!(build_default_invoke_info(0x1_0000, Some(&ansi)).is_err());
    }
}
