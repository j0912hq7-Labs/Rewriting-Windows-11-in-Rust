//! Desktop refreshes must not block the tray, Start, or the shell hotkeys.
//! No COM interfaces or pointers travel in messages. A stale message can
//! only ask the UI thread to poll its own single, bounded result channel.
use super::super::app_catalog::Scan;
use super::{ComInit, DesktopEntry, DirFingerprint, SortMode};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::Instant;

pub(super) const READY: u32 = super::WM_APP + 0x266;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refresh {
    Watch,
    Update,
    Reflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    hwnd: usize,
    sort: SortMode,
    bin: Option<bool>,
}
impl View {
    fn current(st: &super::DesktopState) -> Self {
        Self {
            hwnd: st.hwnd as usize,
            sort: st.sort_mode(),
            bin: st.recycle_full,
        }
    }
}

struct Request {
    view: View,
    known: Option<DirFingerprint>,
}

struct Report {
    view: View,
    fingerprint: DirFingerprint,
    observed_change: bool,
    entries: Option<Vec<DesktopEntry>>,
}

fn run(job: Request) -> Report {
    let started = Instant::now();
    let _apartment = ComInit::sta();
    let fingerprint = super::fingerprint_dirs(&super::desktop_dirs());
    let checked = started.elapsed();
    let entries = (job.known != Some(fingerprint))
        .then(|| super::scan_desktop_entries(job.view.sort, job.view.bin));
    let elapsed = started.elapsed();
    if elapsed.as_millis() > 400 {
        log::warn!(
            "s2c-shell: slow desktop worker fingerprint_ms={} entries_ms={}",
            checked.as_millis(),
            elapsed.saturating_sub(checked).as_millis()
        );
    }
    Report {
        view: job.view,
        fingerprint,
        observed_change: job.known.is_some() && entries.is_some(),
        entries,
    }
}

struct Scanner {
    phase: Scan,
    submit: SyncSender<Request>,
    completed: Receiver<Report>,
}

impl Scanner {
    fn create() -> std::io::Result<Self> {
        let (submit, queue) = sync_channel::<Request>(1);
        let (reply, completed) = sync_channel(1);
        std::thread::Builder::new()
            .name("s2c-desktop-scan".into())
            .spawn(move || {
                while let Ok(job) = queue.recv() {
                    let target = job.view.hwnd;
                    if super::desktop_hwnd() as usize != target || reply.try_send(run(job)).is_err()
                    {
                        break;
                    }
                    if super::desktop_hwnd() as usize == target {
                        super::post_self(READY, 0, 0);
                    }
                }
            })?;
        Ok(Self {
            phase: Scan::Idle,
            submit,
            completed,
        })
    }
}

#[derive(Default)]
struct State {
    worker: Option<Scanner>,
    retry: bool,
}
thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

impl State {
    fn schedule(&mut self, mut job: Request, reason: Refresh) {
        let force = reason != Refresh::Watch;
        if self.worker.is_none() {
            match Scanner::create() {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.retry |= force;
                    log::warn!("s2c-shell: desktop scan unavailable: {error}");
                    return;
                }
            }
        }
        let Some(worker) = self.worker.as_mut() else {
            return;
        };
        if !worker.phase.request(force) {
            return;
        }
        if force || self.retry {
            self.retry = false;
            job.known = None;
        }
        if worker.submit.try_send(job).is_err() {
            self.retry = true;
            self.worker = None;
            log::warn!("s2c-shell: desktop scan deferred until next watch");
        }
    }

    fn poll(&mut self) -> Option<(Report, bool)> {
        let worker = self.worker.as_mut()?;
        match worker.completed.try_recv() {
            Ok(result) => {
                let again = std::mem::replace(&mut worker.phase, Scan::Idle) == Scan::Pending;
                Some((result, again))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                self.retry = true;
                None
            }
        }
    }
}

pub(super) fn request(reason: Refresh) {
    let force = reason != Refresh::Watch;
    let job = super::with_state_mut(|st| {
        st.reflow_pending |= reason == Refresh::Reflow;
        if !st.mouse.is_idle() {
            st.refresh_after_drag |= force;
            return None;
        }
        Some(Request {
            view: View::current(st),
            known: Some(st.fingerprint),
        })
    });
    match job {
        Some(Some(job)) => STATE.with(|state| state.borrow_mut().schedule(job, reason)),
        None if force => STATE.with(|state| state.borrow_mut().retry = true),
        _ => {}
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Ignore,
    AfterDrag,
    Rescan,
    Publish,
}

#[derive(Clone, Copy)]
struct Completion {
    idle: bool,
    again: bool,
    changed: bool,
}

fn action(old: View, current: View, status: Completion) -> Action {
    if old.hwnd != current.hwnd || (!status.changed && !status.again) {
        Action::Ignore
    } else if !status.idle {
        Action::AfterDrag
    } else if status.again || old != current {
        Action::Rescan
    } else {
        Action::Publish
    }
}

pub(super) fn ready() {
    let Some((report, again)) = STATE.with(|state| state.borrow_mut().poll()) else {
        return;
    };
    let next = super::with_state_mut(|st| {
        let next = action(
            report.view,
            View::current(st),
            Completion {
                idle: st.mouse.is_idle(),
                again,
                changed: report.entries.is_some(),
            },
        );
        st.refresh_after_drag |= next == Action::AfterDrag;
        next
    });
    match next {
        None => STATE.with(|state| state.borrow_mut().retry = true),
        Some(Action::Rescan) => request(Refresh::Update),
        Some(Action::Publish) => {
            if let Some(entries) = report.entries {
                super::install_entries(entries, report.fingerprint);
                if report.observed_change {
                    super::spawn_recycle_query();
                }
            }
        }
        _ => {}
    }
}

pub(super) fn stop() {
    // Dropping the channels retires the worker without waiting on the STA.
    STATE.with(|state| *state.borrow_mut() = State::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: View = View {
        hwnd: 99,
        sort: SortMode::Name,
        bin: Some(false),
    };

    const COMPLETE: Completion = Completion {
        idle: true,
        again: false,
        changed: true,
    };

    #[test]
    fn desktop_worker_accepts_only_live_matching_view() {
        let changed_sort = View {
            sort: SortMode::Kind,
            ..VIEW
        };
        let changed_bin = View {
            bin: Some(true),
            ..VIEW
        };
        let replaced = View { hwnd: 100, ..VIEW };
        assert_eq!(action(VIEW, VIEW, COMPLETE), Action::Publish);
        for changed in [changed_sort, changed_bin] {
            assert_eq!(action(VIEW, changed, COMPLETE), Action::Rescan);
        }
        assert_eq!(
            action(
                VIEW,
                replaced,
                Completion {
                    again: true,
                    ..COMPLETE
                }
            ),
            Action::Ignore
        );
        assert_eq!(
            action(
                VIEW,
                VIEW,
                Completion {
                    changed: false,
                    ..COMPLETE
                }
            ),
            Action::Ignore
        );
    }

    #[test]
    fn desktop_worker_never_changes_icons_during_drag() {
        for again in [true, false] {
            assert_eq!(
                action(
                    VIEW,
                    VIEW,
                    Completion {
                        idle: false,
                        again,
                        ..COMPLETE
                    }
                ),
                Action::AfterDrag
            );
        }
        let drag = Completion {
            idle: false,
            again: true,
            changed: false,
        };
        assert_eq!(action(VIEW, VIEW, drag), Action::AfterDrag);
        assert_eq!(
            action(
                VIEW,
                VIEW,
                Completion {
                    again: false,
                    ..drag
                }
            ),
            Action::Ignore
        );
    }

    #[test]
    fn desktop_worker_coalesces_invalidations_without_blocking() {
        let (submit, queue) = sync_channel(1);
        let (reply, completed) = sync_channel(1);
        let mut state = State {
            worker: Some(Scanner {
                phase: Scan::Idle,
                submit,
                completed,
            }),
            retry: false,
        };
        let job = || Request {
            view: VIEW,
            known: Some(DirFingerprint::default()),
        };
        state.schedule(job(), Refresh::Watch);
        assert!(queue.try_recv().unwrap().known.is_some());
        for reason in [
            Refresh::Watch,
            Refresh::Update,
            Refresh::Reflow,
            Refresh::Watch,
        ] {
            state.schedule(job(), reason);
            assert!(queue.try_recv().is_err());
        }
        assert!(
            reply
                .try_send(Report {
                    view: VIEW,
                    fingerprint: DirFingerprint::default(),
                    observed_change: false,
                    entries: None,
                })
                .is_ok()
        );
        let (reply, again) = state.poll().unwrap();
        assert_eq!(
            action(
                reply.view,
                VIEW,
                Completion {
                    again,
                    changed: false,
                    ..COMPLETE
                }
            ),
            Action::Rescan
        );
        state.schedule(job(), Refresh::Update);
        assert!(queue.try_recv().unwrap().known.is_none());
        assert!(state.poll().is_none());
    }

    #[test]
    fn desktop_worker_transfers_only_owned_entries() {
        fn transferable<T: Send>() {}
        transferable::<Report>();
    }
}
