//! An icon that belongs to the taskbar.
use std::ptr::null_mut;

use super::super::ffi::{self, HDC, HICON};

/// Two are equal when they are the same copy.
#[derive(PartialEq, Eq)]
pub(super) struct Picture(HICON);

impl Picture {
    /// What another program hands over is only good until the answer to its message.
    pub(super) fn copy(icon: HICON) -> Option<Self> {
        // SAFETY: a stale handle gives null.
        let own = if icon.is_null() {
            icon
        } else {
            unsafe { ffi::CopyIcon(icon) }
        };
        (!own.is_null()).then_some(Self(own))
    }

    /// Good for as long as the picture is.
    pub(super) fn icon(&self) -> HICON {
        self.0
    }

    pub(super) fn draw(&self, dc: HDC, x: i32, y: i32, side: i32) {
        // SAFETY: an icon that lives as long as this, into the caller's device context.
        unsafe {
            ffi::DrawIconEx(dc, x, y, self.0, side, side, 0, null_mut(), ffi::DI_NORMAL);
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: a copy that nobody else has.
        unsafe {
            ffi::DestroyIcon(self.0);
        }
    }
}
