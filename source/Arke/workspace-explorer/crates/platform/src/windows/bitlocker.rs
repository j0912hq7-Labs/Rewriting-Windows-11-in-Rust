//! Whether a drive is a BitLocker drive that is locked (#623). A locked drive can't be listed, so
//! Arke shows an Unlock button in place of its contents; the dialog it opens is Windows' own, run
//! with the shell's `unlock-bde` verb (`eject::run_shell_verb`) or, where the shell doesn't offer
//! it, by its program ([`UNLOCK_PROGRAM`]). Nothing is written anywhere.

use std::path::Path;

use arke_core::wide;
use windows::Win32::Foundation::{FVE_E_LOCKED_VOLUME, PROPERTYKEY};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, THREAD_ERROR_MODE};
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::core::{PCWSTR, w};

use crate::windows::eject::letter;
use crate::windows::fileops::Com;

/// `System.Volume.BitLockerProtection` of a locked drive. It is the value the shell's own
/// `unlock-bde` verb is shown for (`AppliesTo` under `HKEY_CLASSES_ROOT\Drive\shell\unlock-bde`).
const LOCKED: u32 = 6;

/// `GetDriveTypeW` results (WinBase.h).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

/// The shell's verb that asks for the password or key of a locked drive.
pub const UNLOCK_VERB: &str = "unlock-bde";

/// What the verb starts, with the drive's root as its argument (S2C). It asks for the password or
/// key also while Windows' BitLocker service is turned off, when the shell takes a locked drive
/// for one without BitLocker and has no verb for it.
pub const UNLOCK_PROGRAM: &str = "bdeunlock.exe";

/// Whether the drive at `root` is a BitLocker drive that is locked now. Asks the shell for the
/// drive's `System.Volume.BitLockerProtection`, which the shell answers itself (no extension of a
/// third party is asked), and the drive itself where the shell can't tell; `false` when neither
/// says so. Background thread.
pub fn is_locked(root: &Path) -> bool {
    let Some(path) = disk(root) else {
        return false;
    };
    protection(&path).is_some_and(|state| state == LOCKED) || refuses(&path)
}

/// The root of the disk drive at `root`, ended with NUL; `None` for any other place.
fn disk(root: &Path) -> Option<Vec<u16>> {
    let c = letter(root)?;
    let path = wide(format!("{c}:\\"));
    // SAFETY: path is NUL-terminated. GetDriveTypeW reads local mount info only.
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(path.as_ptr())) };
    // Only disks have BitLocker: a network drive, or a disc, is never asked (a disc drive may spin
    // up for it).
    matches!(drive_type, DRIVE_REMOVABLE | DRIVE_FIXED).then_some(path)
}

/// Whether the drive at `path` won't say how full it is because it is locked (S2C).
fn refuses(path: &[u16]) -> bool {
    /// `SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX`: an empty slot
    /// asks for no disk.
    const QUIET: THREAD_ERROR_MODE = THREAD_ERROR_MODE(0x8003);
    let mut before = THREAD_ERROR_MODE(0);
    // SAFETY: changes this thread's error mode only, and saves what it was.
    let changed = unsafe { SetThreadErrorMode(QUIET, Some(&raw mut before)) }.is_ok();
    // SAFETY: path is NUL-terminated and outlives the call; no answer is written anywhere.
    let answer = unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), None, None, None) };
    if changed {
        // Ignored: putting back the mode just read can't reasonably fail.
        // SAFETY: as above.
        let _ = unsafe { SetThreadErrorMode(before, None) };
    }
    answer.is_err_and(|e| e.code() == FVE_E_LOCKED_VOLUME)
}

fn protection(path: &[u16]) -> Option<u32> {
    let _com = Com::init().ok()?;
    let mut key = PROPERTYKEY::default();
    // SAFETY: COM is initialized on this thread; the name is a NUL-terminated literal and the key
    // a valid out pointer.
    unsafe { PSGetPropertyKeyFromName(w!("System.Volume.BitLockerProtection"), &raw mut key) }
        .ok()?;
    // SAFETY: as above; path is NUL-terminated and outlives the call.
    let item: IShellItem2 =
        unsafe { SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None) }.ok()?;
    // SAFETY: as above; the key outlives the call.
    unsafe { item.GetUInt32(std::ptr::from_ref(&key)) }.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that is no drive root, or a drive that isn't there, is not a locked drive.
    #[test]
    fn what_is_not_a_drive_is_not_locked() {
        assert!(!is_locked(Path::new(r"C:\no\such\folder\is\a\drive")));
        assert!(!is_locked(Path::new(r"\\server\share")));
    }

    /// The drive Windows runs from can be read, so it isn't locked, however it is asked.
    #[test]
    fn the_system_drive_is_not_locked() {
        let drive = std::env::var("SystemDrive").unwrap();
        let root = std::path::PathBuf::from(format!("{drive}\\"));
        let path = disk(&root).expect("a disk");
        assert!(!refuses(&path));
        assert!(!is_locked(&root));
    }
}
