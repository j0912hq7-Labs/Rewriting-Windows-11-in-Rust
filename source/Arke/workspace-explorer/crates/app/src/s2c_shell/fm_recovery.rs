//! Render selection belongs to the file worker. The desktop never loads DirectX.
use super::gpu_probe::RenderBackend;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

static CHILD_PID: AtomicU32 = AtomicU32::new(0);
const END_FROM_TRAY: u32 = 0x5332_4301;

// The parent still owns the child handle while this PID is published.
pub(super) fn watching(pid: u32) {
    CHILD_PID.store(pid, Ordering::Release);
}

pub(super) fn end_code(pid: u32) -> u32 {
    if pid != 0 && pid == CHILD_PID.load(Ordering::Acquire) {
        END_FROM_TRAY
    } else {
        1
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Stop,
    Graphics,
    Startup,
}

// lib.rs reports the DirectX initialization and device-loss paths with code 2.
// Never replace a live worker after a failed wait, and never turn a later
// generic termination into a permanent graphics diagnosis.
pub(super) fn failure(code: Option<i32>, elapsed: Duration) -> Failure {
    match code {
        None | Some(0) => Failure::Stop,
        Some(c) if c as u32 == END_FROM_TRAY => Failure::Stop,
        Some(2) => Failure::Graphics,
        Some(_) if elapsed < Duration::from_secs(5) => Failure::Startup,
        Some(_) => Failure::Stop,
    }
}

pub(super) fn cached(
    backend: Option<RenderBackend>,
    saved: Option<&str>,
    adapter: &str,
    confirmed_win32: Option<&str>,
) -> Option<RenderBackend> {
    let backend = backend?;
    if adapter.is_empty() || saved != Some(adapter) {
        return None;
    }
    // Old Win32 entries also came from arbitrary task termination. Re-probe
    // once. A confirmed failure keeps the existing safety net across boots.
    if backend == RenderBackend::Win32 && confirmed_win32 != Some(adapter) {
        return None;
    }
    Some(backend)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Scroll {
    pub page: i32,
    pub max: i32,
    pub pos: i32,
}

impl Scroll {
    pub(super) fn new(page: i32, extent: i32, pos: i32) -> Self {
        let page = page.max(1);
        let max = extent.saturating_sub(page).max(0);
        Self { page, max, pos: pos.clamp(0, max) }
    }

    pub(super) fn last(self) -> i32 {
        self.max.saturating_add(self.page.saturating_sub(1))
    }

    // SB_THUMBTRACK/POSITION are signed 32-bit positions in SCROLLINFO.
    // HIWORD(wParam) truncates for ordinary directories over ~2,048 rows.
    pub(super) fn target(self, command: u16, line: i32, track: Option<i32>) -> i32 {
        let line = line.max(1);
        let next = match command {
            0 => self.pos.saturating_sub(line),
            1 => self.pos.saturating_add(line),
            2 => self.pos.saturating_sub(self.page),
            3 => self.pos.saturating_add(self.page),
            4 | 5 => track.unwrap_or(self.pos),
            6 => 0,
            7 => self.max,
            _ => self.pos,
        };
        next.clamp(0, self.max)
    }

    pub(super) fn wheel(self, delta: i32, line: i32) -> i32 {
        let motion = i64::from(delta) * i64::from(line.max(1)) * 3 / 120;
        (i64::from(self.pos) - motion).clamp(0, i64::from(self.max)) as i32
    }
}
