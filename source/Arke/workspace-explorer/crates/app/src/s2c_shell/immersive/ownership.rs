//! The visible Arke desktop is independent of USER32's single shell window.
//! The inbox runtime needs that window during its own startup. In particular,
//! a six-second UI deadline is not evidence that the server is absent.
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};

use super::super::ffi::{
    GetShellWindow, GetWindowThreadProcessId, HWND, query_process_image_basename_lower,
    set_progman_window, set_shell_window,
};
use super::{RUNTIME_EXE, lifeline, session_hosts};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
enum Stage {
    Waiting,
    Ready,
    Local,
    Inconclusive,
}

impl Stage {
    fn load() -> Self {
        match STAGE.load(Ordering::Acquire) {
            x if x == Self::Waiting as u8 => Self::Waiting,
            x if x == Self::Ready as u8 => Self::Ready,
            x if x == Self::Local as u8 => Self::Local,
            _ => Self::Inconclusive,
        }
    }
}

static STAGE: AtomicU8 = AtomicU8::new(Stage::Waiting as u8);

pub(super) fn begin() {
    STAGE.store(Stage::Waiting as u8, Ordering::Release);
}

pub(super) fn safe_mode() {
    STAGE.store(Stage::Local as u8, Ordering::Release);
}

fn completion(ready: bool, observed_runtime: Result<Option<u32>, ()>) -> Stage {
    if ready {
        Stage::Ready
    } else if let Ok(None) = observed_runtime {
        Stage::Local
    } else {
        Stage::Inconclusive
    }
}

/// Only the completed worker may authorize a fallback after a normal boot.
/// An absent shell HWND or a deadline alone cannot prove an absent process.
pub(super) fn finish(hr: i32) {
    let runtime = if hr == 0 {
        // A successful COM call needs no process enumeration.
        Ok(None)
    } else {
        session_hosts()
            .map(|seen| seen.runtime.filter(|pid| lifeline::runs(*pid)))
            .map_err(|error| log::warn!("s2c-ownership: inventory unavailable: {error}"))
    };
    let stage = completion(hr == 0, runtime);
    STAGE.store(stage as u8, Ordering::Release);
    log::info!(
        "s2c-ownership: completed stage={stage:?} hr=0x{:08X} shell={:?}",
        hr as u32,
        snapshot()
    );
}

pub(super) fn snapshot() -> (usize, u32) {
    // SAFETY: GetShellWindow returns a nullable borrowed handle for this desktop.
    let hwnd = unsafe { GetShellWindow() };
    let mut pid = 0;
    if !hwnd.is_null() {
        // SAFETY: pid is writable. A stale handle leaves its value at zero.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }
    }
    (hwnd as usize, pid)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct View {
    desktop: usize,
    stage: Stage,
    shell: (usize, u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Wait,
    Local,
    ProgmanOnly,
}

fn action(view: View, runtime_owner: bool) -> Action {
    if view.desktop == 0 {
        return Action::Wait;
    }
    match (view.stage, view.shell) {
        (Stage::Local, (0, 0)) => Action::Local,
        (Stage::Ready, (hwnd, pid)) if hwnd != 0 && pid != 0 && runtime_owner => {
            Action::ProgmanOnly
        }
        _ => Action::Wait,
    }
}

thread_local! {
    static OBSERVED: Cell<Option<View>> = const { Cell::new(None) };
}

/// Called on the Progman thread at creation and by the existing desktop watch.
/// Record each transition before any re-entrant window operations. Never clear
/// another shell's registration, send it synchronous messages or kill its host.
pub(in crate::s2c_shell) fn publish(desktop: HWND) {
    if desktop.is_null() {
        return;
    }
    let view = View {
        desktop: desktop as usize,
        stage: Stage::load(),
        shell: snapshot(),
    };
    if OBSERVED.with(|last| last.replace(Some(view))) == Some(view) {
        return;
    }
    let runtime_owner = view.stage == Stage::Ready
        && view.shell.1 != 0
        && query_process_image_basename_lower(view.shell.1)
            .is_some_and(|name| name.eq_ignore_ascii_case(RUNTIME_EXE));
    let plan = action(view, runtime_owner);
    log::info!(
        "s2c-ownership: desktop={:#x} stage={:?} shell_hwnd={:#x} shell_pid={} action={plan:?}",
        view.desktop,
        view.stage,
        view.shell.0,
        view.shell.1
    );
    if plan == Action::Wait || snapshot() != view.shell {
        return;
    }
    if plan == Action::Local {
        let registered = set_shell_window(desktop);
        let now = snapshot();
        log::info!("s2c-ownership: local registration result={registered} shell={now:?}");
        if now != (view.desktop, std::process::id()) {
            return;
        }
    }
    let registered = set_progman_window(desktop);
    log::info!(
        "s2c-ownership: progman result={registered} shell={:?}",
        snapshot()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: usize = 0x200B8;
    const RUNTIME: (usize, u32) = (0x100EC, 1316);

    #[test]
    fn waiting_never_publishes_even_before_the_host_has_a_window() {
        for stage in [Stage::Waiting, Stage::Inconclusive] {
            for shell in [(0, 0), RUNTIME, (0x100EC, 0), (DESK, 3180)] {
                for runtime in [false, true] {
                    assert_eq!(
                        action(
                            View {
                                desktop: DESK,
                                stage,
                                shell
                            },
                            runtime
                        ),
                        Action::Wait
                    );
                }
            }
        }
    }

    #[test]
    fn a_late_host_owns_the_shell_while_arke_only_registers_progman() {
        let mut view = View {
            desktop: DESK,
            stage: Stage::Waiting,
            shell: (0, 0),
        };
        assert_eq!(action(view, false), Action::Wait);
        view.shell = RUNTIME;
        assert_eq!(action(view, true), Action::Wait);
        view.stage = completion(true, Ok(Some(1316)));
        assert_eq!(action(view, false), Action::Wait);
        assert_eq!(action(view, true), Action::ProgmanOnly);
        view.shell = (0, 0);
        assert_eq!(action(view, false), Action::Wait);
        assert_eq!(action(view, true), Action::Wait);
    }

    #[test]
    fn no_fallback_while_a_host_is_running_or_inventory_failed() {
        assert_eq!(completion(false, Ok(Some(1316))), Stage::Inconclusive);
        assert_eq!(completion(false, Err(())), Stage::Inconclusive);
        assert_eq!(completion(true, Err(())), Stage::Ready);
        assert_eq!(completion(false, Ok(None)), Stage::Local);
    }

    #[test]
    fn a_local_desktop_requires_a_vacant_shell_window() {
        let mut view = View {
            desktop: DESK,
            stage: Stage::Local,
            shell: (0, 0),
        };
        assert_eq!(action(view, false), Action::Local);
        for shell in [RUNTIME, (0x200B8, 0), (0, 3180), (DESK, 3180)] {
            view.shell = shell;
            assert_eq!(action(view, false), Action::Wait);
            assert_eq!(action(view, true), Action::Wait);
        }
        assert_eq!(
            action(
                View {
                    desktop: 0,
                    stage: Stage::Local,
                    shell: (0, 0)
                },
                false
            ),
            Action::Wait
        );
    }
}
