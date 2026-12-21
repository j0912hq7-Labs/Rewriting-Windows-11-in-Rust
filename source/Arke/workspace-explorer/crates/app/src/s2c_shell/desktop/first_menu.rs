//! Desktop popups are immutable once shown. Start only on a real request,
//! pre-read after button down, then wait through messages, never in the
//! window procedure. Opening More consumes the same reader and late replies.
use super::{DesktopTarget, action_indices, desktop_hwnd, present_item_context_menu, with_state};
use crate::s2c_shell::{
    ffi::{self, HMENU, HWND, POINT},
    file_commands::{self, integrated::Routes, reader::Reader},
};
use crate::shell::rows::desktop::{self as rows, Row};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    ptr::null,
    time::{Duration, Instant},
};

pub(super) use crate::s2c_shell::file_commands::reader::READY;
pub(super) const TIMER: usize = 303;
const PREVIEW: Duration = Duration::from_millis(1450);
const FIRST: Duration = Duration::from_millis(180);
const MORE: Duration = Duration::from_millis(1250);

thread_local! {
    static PENDING: RefCell<Option<Request>> = const { RefCell::new(None) };
    // A newer context gesture may re-enter while USER32 is tracking a menu.
    // Identical file/selection/foreground values do not identify that gesture.
    static GESTURE: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Selection {
    index: usize,
    target: DesktopTarget,
    group: Vec<DesktopTarget>,
    selected: Vec<usize>,
    focus: Option<usize>,
}

impl Selection {
    fn from(index: usize) -> Option<Self> {
        with_state(|s| {
            let target = s.entries.get(index)?.target.clone();
            target.fs_path()?;
            let group: Option<Vec<_>> = action_indices(s, index)
                .into_iter()
                .map(|i| s.entries.get(i).map(|row| row.target.clone()))
                .collect();
            let group = group?;
            if group.is_empty() || group.iter().any(|item| item.fs_path().is_none()) {
                return None;
            }
            Some(Self {
                index,
                target,
                group,
                selected: s.selected_indices(),
                focus: s.focus,
            })
        })
        .flatten()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Preview,
    First,
    More,
    Lazy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Step {
    Hold,
    Discard,
    Show,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Status {
    Canceled,
    Waiting,
    Ready,
}

fn decide(phase: Phase, age: Duration, status: Status) -> Step {
    if status == Status::Canceled {
        return Step::Discard;
    }
    match phase {
        Phase::Preview if age >= PREVIEW => Step::Discard,
        Phase::First if status == Status::Ready || age >= FIRST => Step::Show,
        Phase::More | Phase::Lazy if status == Status::Ready || age >= MORE => Step::Show,
        _ => Step::Hold,
    }
}

pub(super) struct Request {
    gesture: u64,
    owner: HWND,
    pick: Selection,
    reader: Reader,
    phase: Phase,
    since: Instant,
    point: POINT,
    routes: Routes,
    spare: Vec<Row>,
    local: Vec<&'static str>,
    more: bool,
}

fn active(hwnd: HWND) -> bool {
    desktop_hwnd() == hwnd
        && !hwnd.is_null()
        // SAFETY: read only a visibility bit on our non-null desktop HWND.
        && unsafe { ffi::IsWindowVisible(hwnd) } != 0
        // SAFETY: compare the current foreground without changing it.
        && unsafe { ffi::GetForegroundWindow() } == hwnd
}

impl Request {
    fn prepare(owner: HWND, pick: Selection) -> Option<Self> {
        let paths = pick
            .group
            .iter()
            .filter_map(|t| t.fs_path().map(Path::to_path_buf))
            .collect();
        let reader = Reader::new(owner, paths)?;
        Some(Self {
            gesture: GESTURE.get(),
            owner,
            pick,
            reader,
            phase: Phase::Preview,
            since: Instant::now(),
            point: POINT::default(),
            routes: Routes::default(),
            spare: Vec::new(),
            local: Vec::new(),
            more: false,
        })
    }

    fn valid(&self) -> bool {
        self.gesture == GESTURE.get()
            && active(self.owner)
            && Selection::from(self.pick.index).as_ref() == Some(&self.pick)
    }

    fn park(self) {
        let delay = match self.phase {
            Phase::Preview => PREVIEW,
            Phase::First => FIRST,
            Phase::More | Phase::Lazy => MORE,
        };
        let remain = delay
            .saturating_sub(self.since.elapsed())
            .as_millis()
            .max(1) as u32;
        // SAFETY: timer belongs only to this desktop thread. No callback address.
        let armed = unsafe { ffi::SetTimer(self.owner, TIMER, remain, null()) } != 0;
        if armed {
            PENDING.with_borrow_mut(|slot| *slot = Some(self));
        } else if self.phase != Phase::Preview && self.valid() {
            self.show();
        }
    }

    fn progress(mut self) {
        let done = self.reader.poll();
        let status = if self.phase != Phase::Preview && !self.valid() {
            Status::Canceled
        } else if done {
            Status::Ready
        } else {
            Status::Waiting
        };
        match decide(self.phase, self.since.elapsed(), status) {
            Step::Hold => self.park(),
            Step::Show => self.show(),
            Step::Discard => {}
        }
    }

    fn show(self) {
        match self.phase {
            Phase::Preview => {}
            Phase::First => {
                present_item_context_menu(self.owner, self.pick.index, self.point, Some(self));
            }
            Phase::More | Phase::Lazy => self.show_more(),
        }
    }

    pub(super) fn append(&mut self, menu: HMENU, local: Vec<&'static str>, native: usize) {
        self.local = local;
        let items = self.reader.rows();
        let all = items.len();
        let budget = with_state(|s| {
            let x = self.point.x.saturating_sub(s.origin_x);
            let y = self.point.y.saturating_sub(s.origin_y);
            let work = s
                .grid
                .work_areas()
                .find(|&(left, top, right, bottom)| {
                    x >= left && x < right && y >= top && y < bottom
                })
                .map_or(s.screen_h, |(_, top, _, bottom)| bottom.saturating_sub(top));
            rows::room(work, s.dpi, native)
        })
        .unwrap_or(0);
        let built = rows::plan(items, &self.local, budget);
        let intended = built.first.len();
        self.spare = self.routes.leftovers(menu, built.first);
        let available = intended.saturating_sub(self.spare.len());
        self.spare.extend(built.rest);
        self.more = !self.spare.is_empty() || self.reader.incomplete();
        if self.more {
            file_commands::append(menu, file_commands::MORE);
        }
        log::info!(
            "s2c-context: popup request={} raw={all} local={} exact={} same_name={} overflow={} shown={available} more={} elapsed_ms={}",
            self.reader.key(),
            built.covered,
            built.repeated,
            built.ambiguous,
            built.overflow,
            self.more,
            self.since.elapsed().as_millis()
        );
    }

    fn invoke(mut self, id: i32) {
        if let Some(choice) = self.routes.selected(id)
            && self.valid()
            && self.reader.take(choice.session)
        {
            if let Some(index) = choice.lazy() {
                log::info!(
                    "s2c-context: expand session={} index={index}",
                    choice.session
                );
                if let Some(reader) = Reader::expand(self.owner, choice.session, index) {
                    self.reader = reader;
                    self.routes = Routes::default();
                    self.spare.clear();
                    self.phase = Phase::Lazy;
                    self.since = Instant::now();
                    // SAFETY: the lazy popup starts at the activating pointer.
                    unsafe {
                        let _ = ffi::GetCursorPos(&raw mut self.point);
                    }
                    self.progress();
                }
                return;
            }
            choice.dispatch(self.owner, self.point);
        }
    }

    pub(super) fn handled(mut self, id: i32) -> bool {
        if id == 0 || !self.valid() {
            return true;
        }
        if id == file_commands::MORE {
            if self.more {
                self.phase = Phase::More;
                self.since = Instant::now();
                self.routes = Routes::default();
                // SAFETY: align this second, explicitly requested popup at the pointer.
                unsafe {
                    let _ = ffi::GetCursorPos(&raw mut self.point);
                }
                self.progress();
            }
            return true;
        }
        if self.routes.selected(id).is_none() {
            return false;
        }
        self.invoke(id);
        true
    }

    fn show_more(mut self) {
        self.spare.extend(self.reader.rows());
        let rows = if self.phase == Phase::Lazy {
            std::mem::take(&mut self.spare)
        } else {
            let plan = rows::plan(std::mem::take(&mut self.spare), &self.local, usize::MAX);
            let mut rows = plan.first;
            rows.extend(plan.rest);
            rows
        };
        let Some(menu) = self.routes.popup(&rows).or_else(|| {
            log::info!(
                "s2c-context: empty extension reply request={} incomplete={}",
                self.reader.key(),
                self.reader.incomplete()
            );
            file_commands::unavailable(&self.reader)
        }) else {
            return;
        };
        log::info!(
            "s2c-context: more request={} rows={} elapsed_ms={}",
            self.reader.key(),
            rows.len(),
            self.since.elapsed().as_millis()
        );
        // SAFETY: no RefCell borrow, lock, receiver poll or COM operation is
        // held across the modal popup. Native ownership ends on this thread.
        let command = unsafe {
            ffi::TrackPopupMenu(
                menu,
                ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON,
                self.point.x,
                self.point.y,
                0,
                self.owner,
                null(),
            )
        };
        // SAFETY: the modal call has returned. We own the detached menu.
        unsafe {
            let _ = ffi::DestroyMenu(menu);
        }
        self.invoke(command);
    }
}

fn take() -> Option<Request> {
    let req = PENDING.with_borrow_mut(Option::take)?;
    // SAFETY: stop our timer before entering any nested message loop.
    unsafe {
        let _ = ffi::KillTimer(req.owner, TIMER);
    }
    Some(req)
}

pub(super) fn cancel() {
    drop(take());
}

pub(super) fn ready(owner: HWND, key: Option<usize>) {
    let matches = PENDING.with_borrow(|p| {
        p.as_ref()
            .is_some_and(|req| req.owner == owner && key.is_none_or(|k| k == req.reader.key()))
    });
    if matches && let Some(req) = take() {
        req.progress();
    }
}

pub(super) fn prefetch(owner: HWND, index: Option<usize>) {
    cancel();
    if let Some(pick) = index.and_then(Selection::from)
        && let Some(req) = Request::prepare(owner, pick)
    {
        req.park();
    }
}

pub(super) fn open(owner: HWND, index: usize, point: POINT) {
    let gesture = GESTURE.get().wrapping_add(1);
    GESTURE.set(gesture);
    let warm = take();
    let request = Selection::from(index).and_then(|pick| {
        if let Some(mut request) = warm.filter(|r| {
            r.owner == owner
                && r.pick.index == pick.index
                && r.pick.target == pick.target
                && r.pick.group == pick.group
                && r.phase == Phase::Preview
                && r.since.elapsed() < PREVIEW
        }) {
            request.pick = pick;
            Some(request)
        } else {
            Request::prepare(owner, pick)
        }
    });
    let Some(mut req) = request else {
        present_item_context_menu(owner, index, point, None);
        return;
    };
    req.gesture = gesture;
    req.point = point;
    req.since = Instant::now();
    req.phase = Phase::First;
    // The original popup's single activation at the user's actual mouse-up
    // or context key. Never ask for foreground again on a late result.
    if !active(owner) {
        // SAFETY: this is our own desktop window in this user gesture.
        unsafe {
            let _ = ffi::SetForegroundWindow(owner);
        }
    }
    if active(owner) {
        req.progress();
    }
}

#[cfg(test)]
mod tests {
    use super::{FIRST, MORE, PREVIEW, Phase, Status, Step, decide};
    use std::time::Duration;
    #[test]
    fn pointer_down_alone_never_opens_a_menu() {
        for status in [Status::Ready, Status::Waiting] {
            assert_eq!(decide(Phase::Preview, Duration::ZERO, status), Step::Hold);
            assert_eq!(decide(Phase::Preview, PREVIEW, status), Step::Discard);
        }
    }
    #[test]
    fn ready_and_deadline_do_not_wait_for_a_slow_extension() {
        for (phase, limit) in [
            (Phase::First, FIRST),
            (Phase::More, MORE),
            (Phase::Lazy, MORE),
        ] {
            assert_eq!(decide(phase, Duration::ZERO, Status::Ready), Step::Show);
            assert_eq!(
                decide(
                    phase,
                    limit.saturating_sub(Duration::from_millis(1)),
                    Status::Waiting
                ),
                Step::Hold
            );
            assert_eq!(decide(phase, limit, Status::Waiting), Step::Show);
            assert_eq!(decide(phase, limit + limit, Status::Ready), Step::Show);
        }
    }
    #[test]
    fn a_late_or_canceled_action_cannot_reopen_after_focus_loss() {
        for phase in [Phase::Preview, Phase::First, Phase::More, Phase::Lazy] {
            assert_eq!(
                decide(phase, Duration::ZERO, Status::Canceled),
                Step::Discard
            );
            assert_eq!(decide(phase, MORE, Status::Canceled), Step::Discard);
        }
    }
}
