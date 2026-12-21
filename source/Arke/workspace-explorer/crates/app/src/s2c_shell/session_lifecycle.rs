//! The Tier-1 desktop outlives ordinary application windows. A logoff
//! request can still be canceled and a disconnected session can return.
//! Neither transition is a request to restart Explorer.
use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, ProcessIdToSessionId, WTSRegisterSessionNotification,
    WTSUnRegisterSessionNotification,
};
use windows::Win32::System::Threading::SetProcessShutdownParameters;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_SHUTTINGDOWN, WM_DESTROY, WM_ENDSESSION, WM_QUERYENDSESSION,
    WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT,
    WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_LOGOFF, WTS_SESSION_LOGON,
    WTS_SESSION_UNLOCK,
};

use super::ffi;
const DESKTOP_READY: u32 = 0x0f;
const LAST_APP: u32 = 0x100;
const QUERY_WINDOW: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Default)]
struct State {
    session: Option<u32>,
    registered: bool,
    disconnected: bool,
    pending_since: Option<Instant>,
}

thread_local! {
    static STATE: Cell<State> = Cell::new(State::default());
}

impl State {
    fn transition(&mut self, session: u32, event: u32) -> bool {
        if self.session != Some(session) {
            return false;
        }
        match event {
            WTS_CONSOLE_CONNECT | WTS_REMOTE_CONNECT | WTS_SESSION_UNLOCK | WTS_SESSION_LOGON
            | DESKTOP_READY => {
                self.disconnected = false;
                self.pending_since = None;
                true
            }
            WTS_CONSOLE_DISCONNECT
            | WTS_REMOTE_DISCONNECT
            | WTS_SESSION_LOCK
            | WTS_SESSION_LOGOFF => {
                self.disconnected = true;
                false
            }
            _ => false,
        }
    }

    fn guard_exit(self, shutting_down: bool, now: Instant) -> bool {
        shutting_down
            || self.disconnected
            || self
                .pending_since
                .is_some_and(|when| now.saturating_duration_since(when) < QUERY_WINDOW)
    }
}

pub(super) fn enter() {
    // SAFETY: sets only the calling process's shutdown order. The documented
    // application range ends at 0x100. Keep retry UI and normal Windows consent.
    let priority = unsafe { SetProcessShutdownParameters(LAST_APP, 0) };
    let mut session = 0;
    // SAFETY: this process's ID, writable u32 for the local session number.
    let id = unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) }
        .ok()
        .map(|()| session);
    STATE.set(State {
        session: id,
        ..State::default()
    });
    log::info!(
        "s2c-desktop: pid={} session={id:?} shutdown_level={LAST_APP:#x} result={priority:?}",
        std::process::id()
    );
}

pub(super) fn observe(hwnd: ffi::HWND) {
    let mut state = STATE.get();
    if hwnd.is_null() || state.registered || state.session.is_none() {
        return;
    }
    // SAFETY: only the Tier-1 owner's tray receives its own session's events.
    // Paired with release() before destroying the window.
    let registered = unsafe { WTSRegisterSessionNotification(HWND(hwnd), NOTIFY_FOR_THIS_SESSION) };
    state.registered = registered.is_ok();
    STATE.set(state);
    log::info!("s2c-desktop: session notification result={registered:?}");
}

pub(super) fn release(hwnd: ffi::HWND) {
    let mut state = STATE.get();
    if state.registered {
        state.registered = false;
        STATE.set(state);
        // SAFETY: balanced against exactly one successful registration.
        let _ = unsafe { WTSUnRegisterSessionNotification(HWND(hwnd)) };
    }
}

fn queue_refresh(hwnd: ffi::HWND) {
    super::environment::settings_changed();
    // SAFETY: queue a pointer-free refresh, avoiding nested UI borrows.
    unsafe {
        let _ = ffi::PostMessageW(hwnd, ffi::WM_APP_S2C_REFRESH_DESKTOP, 0, 0);
    }
}

/// The default procedure approves a query. A successful query does not
/// authorize cleanup: another application may still cancel the transition.
/// On an actual logoff Windows ends the process after the end notification.
pub(super) fn surface(
    hwnd: ffi::HWND,
    msg: u32,
    w: ffi::WPARAM,
    l: ffi::LPARAM,
) -> Option<ffi::LRESULT> {
    let mut state = STATE.get();
    match msg {
        WM_QUERYENDSESSION => {
            state.pending_since = Some(Instant::now());
            STATE.set(state);
            log::info!("s2c-desktop: query flags={:#x}", l as u32);
            Some(1)
        }
        WM_ENDSESSION => {
            let flags = l as u32;
            let confirmed = w != 0;
            let queried = state.pending_since.is_some();
            state.pending_since = confirmed.then(Instant::now);
            STATE.set(state);
            log::info!("s2c-desktop: end confirmed={confirmed} flags={flags:#x}");
            if !confirmed {
                queue_refresh(hwnd);
            } else if queried && flags & 1 != 0 && flags & 0x8000_0000 == 0 {
                // ENDSESSION_CLOSEAPP without LOGOFF is a servicing request.
                // In that case we must exit, rather than waiting for logoff.
                super::request_shell_quit();
                // SAFETY: only this owner's message loop receives WM_QUIT.
                unsafe { ffi::PostQuitMessage(0) };
            }
            Some(0)
        }
        WM_WTSSESSION_CHANGE => {
            if !state.registered || u32::try_from(l).ok() != state.session {
                return Some(0);
            }
            let refresh = state.transition(l as u32, w as u32);
            STATE.set(state);
            log::info!("s2c-desktop: wts session={l} event={w:#x} refresh={refresh}");
            if refresh {
                queue_refresh(hwnd);
            }
            Some(0)
        }
        ffi::WM_EXPLORER_EXIT if w == 0 => {
            // SAFETY: SM_SHUTTINGDOWN is a read-only metric for the current session.
            let shutdown = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
            if state.guard_exit(shutdown, Instant::now()) {
                log::info!(
                    "s2c-desktop: explorer exit suppressed during session transition shutdown={shutdown} detached={}",
                    state.disconnected
                );
                Some(0)
            } else {
                // Preserve the normal Task Manager / restart protocol.
                None
            }
        }
        WM_DESTROY => {
            log::info!("s2c-desktop: tray destroyed");
            release(hwnd);
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_or_canceled_logoff_restores_explicit_restart() {
        let now = Instant::now();
        let mut state = State {
            session: Some(1),
            pending_since: Some(now),
            ..State::default()
        };
        assert!(state.guard_exit(false, now));
        assert!(!state.guard_exit(false, now + QUERY_WINDOW));
        state.pending_since = None;
        assert!(!state.guard_exit(false, now));
        assert!(state.guard_exit(true, now));
    }

    #[test]
    fn lock_disconnect_and_reconnect_preserve_the_original_session() {
        let now = Instant::now();
        for (gone, returned) in [
            (WTS_SESSION_LOCK, WTS_SESSION_UNLOCK),
            (WTS_CONSOLE_DISCONNECT, WTS_CONSOLE_CONNECT),
            (WTS_REMOTE_DISCONNECT, WTS_REMOTE_CONNECT),
            (WTS_SESSION_LOGOFF, DESKTOP_READY),
        ] {
            let mut state = State {
                session: Some(1),
                pending_since: Some(now),
                ..State::default()
            };
            assert!(!state.transition(1, gone));
            assert!(!state.transition(2, returned));
            assert!(state.guard_exit(false, now + QUERY_WINDOW));
            assert!(state.transition(1, returned));
            assert!(!state.guard_exit(false, now));
        }
    }
}
