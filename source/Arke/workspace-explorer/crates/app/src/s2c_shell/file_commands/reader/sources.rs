//! Fixed fan-out for an explicitly requested desktop menu. The shell host
//! still enumerates Windows registrations and owns all COM and process work.
//! Each reply keeps its own session. No global registry or command cache.
use super::{Arc, LazyLock, Provider, Reply, Task, is_blocked, menu_parts};
use crate::shell::{HandlerKind, MenuHandler};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

const LANES: usize = 3;

fn priority(handler: &MenuHandler) -> u8 {
    match handler.kind {
        HandlerKind::Extension if handler.is_send_to() => 3,
        HandlerKind::Extension if handler.name.eq_ignore_ascii_case(&handler.clsid) => 1,
        HandlerKind::Extension => 0,
        HandlerKind::Verb { .. } | HandlerKind::Command => 2,
    }
}

fn plan(mut handlers: Vec<MenuHandler>, blocked: &[String]) -> Vec<MenuHandler> {
    // Match the host's policy before incurring process startup for a known
    // blocked extension. Both policy checks in the worker remain in force.
    let mut seen = std::collections::HashSet::new();
    handlers.retain(|h| {
        if h.kind != HandlerKind::Extension {
            return true;
        }
        !is_blocked(&h.clsid, blocked)
            && !s2c_ipc_contract::is_builtin_blocked_clsid(&h.clsid)
            && seen.insert(h.clsid.to_ascii_lowercase())
    });
    handlers.sort_by_key(priority);
    handlers
}

struct Batch {
    task: Task,
    handlers: Vec<MenuHandler>,
    remaining: AtomicUsize,
    next: AtomicUsize,
    complete: AtomicBool,
}

impl Batch {
    fn run(&self) {
        while self.task.current() {
            let index = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(handler) = self.handlers.get(index) else {
                break;
            };
            if !self.fetch(index, handler) {
                self.complete.store(false, Ordering::Relaxed);
            }
            // Each reply has been sent (or rejected) before its decrement.
            // The final worker publishes exactly one completion for the batch.
            if self.remaining.fetch_sub(1, Ordering::AcqRel) == 1 {
                self.task.emit(Reply::Finished {
                    ok: self.complete.load(Ordering::Acquire),
                });
                break;
            }
        }
    }

    fn fetch(&self, index: usize, handler: &MenuHandler) -> bool {
        let task = &self.task;
        let started = Instant::now();
        let read = crate::shell_host::query_handler(&task.paths, false, true, handler, task.key);
        let elapsed = started.elapsed().as_millis();
        let kind = priority(handler);
        log::info!(
            "s2c-context: part request={} source={index} kind={kind} elapsed_ms={elapsed} ok={}",
            task.key,
            read.is_ok()
        );
        match read {
            Ok((menu, _)) => task.send_menu(menu, Provider::Classic(index)),
            Err(_) => false,
        }
    }
}

fn discover(task: Task, peers: &flume::Sender<Arc<Batch>>) {
    if !task.current() {
        return;
    }
    if !crate::shell_host::isolated() {
        task.emit(Reply::Finished { ok: false });
        return;
    }
    let now = Instant::now();
    let Ok(handlers) = crate::shell_host::menu_handlers(&task.paths, false) else {
        task.emit(Reply::Finished { ok: false });
        return;
    };
    if !task.current() {
        return;
    }
    let count = handlers.len();
    let handlers = plan(handlers, &menu_parts::blocked_extensions());
    let queued = handlers.len();
    log::info!(
        "s2c-context: providers request={} found={count} queued={queued} elapsed_ms={}",
        task.key,
        now.elapsed().as_millis()
    );
    if queued == 0 {
        task.emit(Reply::Finished { ok: true });
        return;
    }
    let batch = Arc::new(Batch {
        task,
        handlers,
        remaining: AtomicUsize::new(queued),
        next: AtomicUsize::new(0),
        complete: AtomicBool::new(true),
    });
    // Help is optional. Discovery and handler queries share the three slots;
    // a slow call never keeps an otherwise idle worker waiting for a join.
    for _ in 1..LANES.min(queued) {
        if peers.try_send(Arc::clone(&batch)).is_err() {
            break;
        }
    }
    batch.run();
}

enum Work {
    Discover(Task),
    Help(Arc<Batch>),
}

fn start() -> Option<flume::Sender<Task>> {
    let (tx, tasks) = flume::bounded(1);
    let (share, peers) = flume::bounded(LANES - 1);
    let mut started = false;
    for _ in 0..LANES {
        let tasks = tasks.clone();
        let peers = peers.clone();
        let share = share.clone();
        let worker = std::thread::Builder::new()
            .name("s2c-menu-part".into())
            .spawn(move || {
                while let Ok(work) = flume::Selector::new()
                    .recv(&tasks, |t| t.map(Work::Discover))
                    .recv(&peers, |b| b.map(Work::Help))
                    .wait()
                {
                    match work {
                        Work::Discover(task) => discover(task, &share),
                        Work::Help(batch) => batch.run(),
                    }
                }
            });
        started |= worker.is_ok();
    }
    started.then_some(tx)
}

pub(super) fn submit(task: Task) -> bool {
    static CLASSIC: LazyLock<Option<flume::Sender<Task>>> = LazyLock::new(start);
    CLASSIC.as_ref().is_some_and(|tx| tx.try_send(task).is_ok())
}
