//! The selected items as an extension gets them: opened once, one data object for all of them.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use super::{E_INVALIDARG, IID_IDATAOBJECT, IID_ISHELLFOLDER, IShellFolderVtbl, com_release};

/// The paths the caller sends: UTF-16, each ended by a zero. So a name arrives as it is, whatever
/// is in it, and a selection may be longer than a command line.
pub(super) fn decode(bytes: &[u8]) -> Vec<PathBuf> {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    units
        .split(|&unit| unit == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(OsString::from_wide(path)))
        .collect()
}

/// `path` with a zero at the end.
pub(super) fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The items, open.
pub(super) struct Items {
    ids: Vec<*mut c_void>,
    data: *mut c_void,
}

impl Items {
    /// Opens all of `paths` or fails: a command for some of them would leave the others out
    /// without a word. COM must be running on this thread.
    pub(super) fn open(paths: &[PathBuf]) -> Result<Self, i32> {
        let mut items = Self {
            ids: Vec::with_capacity(paths.len()),
            data: null_mut(),
        };
        for path in paths {
            let name = wide(path);
            let mut id: *mut c_void = null_mut();
            // SAFETY: the name ends with a zero; `id` takes the answer.
            let opened = unsafe {
                super::SHParseDisplayName(name.as_ptr(), null_mut(), &raw mut id, 0, null_mut())
            };
            if opened < 0 {
                return Err(opened);
            }
            items.ids.push(id);
        }
        let one_folder = paths
            .windows(2)
            .all(|pair| pair[0].parent() == pair[1].parent());
        items.data = items.data_object(one_folder)?;
        Ok(items)
    }

    /// Their data object. It is there as long as `self`.
    pub(super) const fn data(&self) -> *mut c_void {
        self.data
    }

    /// Items of one folder are asked of that folder by their names in it, as File Explorer asks.
    /// Items of several (search results, the user's desktop and the public one) are asked of the
    /// desktop by their whole IDs. Arke's own menu does the same (`items_object` in `menu.rs`).
    fn data_object(&self, one_folder: bool) -> Result<*mut c_void, i32> {
        let first = *self.ids.first().ok_or(E_INVALIDARG)?;
        let count = u32::try_from(self.ids.len()).map_err(|_| E_INVALIDARG)?;
        let mut folder: *mut c_void = null_mut();
        let mut names: Vec<*const c_void> = Vec::with_capacity(self.ids.len());
        let bound = if one_folder {
            for &id in &self.ids {
                // SAFETY: a whole ID, valid as long as `self`; the answer lies inside it.
                names.push(unsafe { super::ILFindLastID(id) });
            }
            // SAFETY: a whole ID; `folder` takes the answer.
            unsafe { super::SHBindToParent(first, &IID_ISHELLFOLDER, &raw mut folder, null_mut()) }
        } else {
            names.extend(self.ids.iter().map(|id| id.cast_const()));
            // SAFETY: `folder` takes the answer.
            unsafe { super::SHGetDesktopFolder(&raw mut folder) }
        };
        if bound < 0 {
            return Err(bound);
        }
        let mut data: *mut c_void = null_mut();
        // SAFETY: a COM object starts with the pointer to its table.
        let table = unsafe { *folder.cast::<*const IShellFolderVtbl>() };
        // SAFETY: a folder with `count` names in it; `data` takes the answer.
        let asked = unsafe {
            ((*table).get_ui_object_of)(
                folder,
                null_mut(),
                count,
                names.as_ptr(),
                &IID_IDATAOBJECT,
                null_mut(),
                &raw mut data,
            )
        };
        // SAFETY: the one reference from above.
        unsafe { com_release(folder) };
        if asked < 0 { Err(asked) } else { Ok(data) }
    }
}

impl Drop for Items {
    fn drop(&mut self) {
        // SAFETY: the one reference from `open`, or null, which is left alone.
        unsafe { com_release(self.data) };
        for &id in &self.ids {
            // SAFETY: from SHParseDisplayName, freed once.
            unsafe { super::CoTaskMemFree(id) };
        }
    }
}
