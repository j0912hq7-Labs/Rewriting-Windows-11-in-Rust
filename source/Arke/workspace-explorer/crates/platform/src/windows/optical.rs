//! Tells a blank optical disc from one with something on it, in a few system calls and without
//! reading the disc. Opening a blank disc as a folder takes many seconds to list nothing, so the
//! app asks first (the decision itself is `disc::DiscMedia::from_facts`).
//!
//! Drive type (`GetDriveTypeW`), then on a CD/DVD drive: does it answer
//! `IOCTL_STORAGE_CHECK_VERIFY` (a disc is in), what does `IOCTL_CDROM_READ_TOC` list (a blank
//! disc has no tracks), and is there a volume (`GetVolumeInformationW`). Query-only handles, no
//! admin rights; background thread.

use std::path::Path;

use arke_core::wide;
use windows::Win32::Devices::Cdrom::IOCTL_CDROM_READ_TOC;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumeInformationW};
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, THREAD_ERROR_MODE};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::IOCTL_STORAGE_CHECK_VERIFY;
use windows::core::PCWSTR;

use crate::disc::{DiscMedia, DriveFacts};
use crate::windows::eject::{Handle, letter, open};

const DRIVE_CDROM: u32 = 5;
/// `SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX` (0x8003).
const SUPPRESS_CRITICAL_ERRORS: THREAD_ERROR_MODE = THREAD_ERROR_MODE(0x8003);
/// Bytes of a table of contents: a 4-byte header and up to 100 entries of 8 bytes.
const TOC_BYTES: usize = 4 + 100 * 8;

struct ThreadErrorGuard {
    prev: THREAD_ERROR_MODE,
    restore: bool,
}

impl ThreadErrorGuard {
    fn suppress() -> Self {
        let mut prev = THREAD_ERROR_MODE(0);
        // SAFETY: updates only the calling thread's error mask and saves the previous mask.
        let restore =
            unsafe { SetThreadErrorMode(SUPPRESS_CRITICAL_ERRORS, Some(&raw mut prev)) }.is_ok();
        Self { prev, restore }
    }
}

impl Drop for ThreadErrorGuard {
    fn drop(&mut self) {
        if self.restore {
            // SAFETY: restores the thread error mask captured in `suppress()`.
            let _ = unsafe { SetThreadErrorMode(self.prev, None) };
        }
    }
}

/// Whether the drive at `root` is optical, and if so what its disc is.
pub fn media(root: &Path) -> DiscMedia {
    let _err_guard = ThreadErrorGuard::suppress();
    let Some(c) = letter(root) else {
        return DiscMedia::NotOptical;
    };
    let root_w = wide(format!("{c}:\\"));
    // SAFETY: root_w is NUL-terminated; only queries the drive type.
    if unsafe { GetDriveTypeW(PCWSTR(root_w.as_ptr())) } != DRIVE_CDROM {
        return DiscMedia::NotOptical;
    }
    let mut facts = DriveFacts {
        optical: true,
        ..DriveFacts::default()
    };
    let Some(handle) = open(&format!(r"\\.\{c}:")) else {
        // Could not open raw volume handle: check whether the filesystem volume is mounted rather
        // than blindly assuming media is present on an empty optical drive.
        let recognized = volume_recognized(&root_w);
        return DiscMedia::from_facts(DriveFacts {
            media_present: recognized,
            volume_recognized: recognized,
            ..facts
        });
    };
    facts.media_present = check_verify(&handle);
    if facts.media_present {
        facts.tracks = tracks(&handle);
        if facts.tracks == 0 {
            // Only a disc without tracks needs the volume asked: a blank one has none.
            facts.volume_recognized = volume_recognized(&root_w);
        }
    }
    DiscMedia::from_facts(facts)
}

/// A disc is in the drive and it is ready.
fn check_verify(handle: &Handle) -> bool {
    let mut returned = 0u32;
    // SAFETY: no buffers are passed; synchronous call.
    unsafe {
        DeviceIoControl(
            *handle.0,
            IOCTL_STORAGE_CHECK_VERIFY,
            None,
            0,
            None,
            0,
            Some(&raw mut returned),
            None,
        )
    }
    .is_ok()
}

/// Tracks the table of contents lists; 0 when it can't be read (blank media answers with an
/// error).
fn tracks(handle: &Handle) -> u32 {
    let mut toc = [0u8; TOC_BYTES];
    let mut returned = 0u32;
    // SAFETY: the output buffer is valid for the call with its real size; synchronous.
    let ok = unsafe {
        DeviceIoControl(
            *handle.0,
            IOCTL_CDROM_READ_TOC,
            None,
            0,
            Some(toc.as_mut_ptr().cast()),
            TOC_BYTES as u32,
            Some(&raw mut returned),
            None,
        )
    }
    .is_ok();
    // Header: length (2 bytes), first track, last track.
    if !ok || returned < 4 || toc[2] == 0 || toc[3] < toc[2] {
        return 0;
    }
    u32::from(toc[3] - toc[2]) + 1
}

/// The system could read a volume on the disc.
fn volume_recognized(root: &[u16]) -> bool {
    // SAFETY: root is NUL-terminated; every out parameter is optional and left out.
    unsafe { GetVolumeInformationW(PCWSTR(root.as_ptr()), None, None, None, None, None) }.is_ok()
}
