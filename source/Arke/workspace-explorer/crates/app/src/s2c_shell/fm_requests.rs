//! Folder windows belong to one process, the file manager's worker. Here is the line of requests
//! in front of it: each of them reaches the worker once, in the order they were made.
//!
//! * One thread hands them over. When there is no worker, one is started for the first request and
//!   finds it on its command line; the others wait until it listens.
//! * A worker whose last window was closed exists for a moment longer and takes nothing any more.
//!   What is asked for then waits for its end and starts the next one.
//! * A worker that dies of the graphics driver is started again with a lower way of drawing, and
//!   is asked again for what it had been asked for.
//! * What cannot be done is said: in the log, and to the user in a box.

use std::collections::VecDeque;
use std::io;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::{ERROR_PROCESS_ABORTED, ERROR_TIMEOUT, WIN32_ERROR};

use super::fm_recovery::{self, Failure};
use super::gpu_probe::RenderBackend;
use super::{FmLaunchSpec, l10n, launch};
use crate::instance::{Page, SendOutcome};

/// The worker's process, as this line sees it.
trait Worker: Sync {
    /// Hands `spec` to the one that runs, whoever started it.
    fn give(&self, spec: &FmLaunchSpec) -> SendOutcome;
    /// How one draws that is started for `spec`.
    fn drawing(&self, spec: &FmLaunchSpec) -> RenderBackend;
    /// Starts one for `spec` and returns with its exit code when it has ended.
    fn run(&self, spec: &FmLaunchSpec, drawing: RenderBackend) -> io::Result<Option<i32>>;
    /// How the next one draws after one that failed; `None` when there is no other way.
    fn lower(
        &self,
        drawing: RenderBackend,
        failure: Failure,
        spec: &FmLaunchSpec,
    ) -> Option<RenderBackend>;
    /// Opens `spec` in a process of its own beside a worker that hangs.
    fn beside(&self, spec: &FmLaunchSpec, drawing: RenderBackend) -> io::Result<()>;
    /// Says that nothing came of `spec`.
    fn tell(&self, spec: &FmLaunchSpec, why: &io::Error);
    /// Whether the shell ends: nobody waits for a window any more.
    fn over(&self) -> bool;
}

/// How long is waited for what.
struct Limits {
    /// For a worker that starts, ends or says no.
    patience: Duration,
    /// A worker that says no only after this long did not get to it: its windows hang.
    hangs: Duration,
    /// One that fails before this is asked again for everything it was asked for. Later the user
    /// may have closed all but the last.
    young: Duration,
}

struct Line<W> {
    worker: W,
    limits: Limits,
    state: Mutex<State>,
}

struct State {
    waiting: VecDeque<FmLaunchSpec>,
    /// A thread hands over what waits.
    handing: bool,
    /// A thread looks after a worker: it starts, runs or ends.
    watching: bool,
    drawing: RenderBackend,
    /// What the worker that is looked after was asked for.
    given: Vec<FmLaunchSpec>,
}

/// Runs when its thread ends by a panic: the next request must not wait for that thread.
struct IfPanicking<F: Fn()>(F);

impl<F: Fn()> Drop for IfPanicking<F> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            (self.0)();
        }
    }
}

const PAUSE: Duration = Duration::from_millis(35);
/// After a no: the graphics driver may be gone, and the worker with it in a moment.
const PAUSE_AFTER_NO: Duration = Duration::from_millis(250);
/// How many requests a worker gets again at most.
const REMEMBERED: usize = 32;

impl<W: Worker> Line<W> {
    const fn new(worker: W, limits: Limits) -> Self {
        Self {
            worker,
            limits,
            state: Mutex::new(State {
                waiting: VecDeque::new(),
                handing: false,
                watching: false,
                drawing: RenderBackend::Hardware,
                given: Vec::new(),
            }),
        }
    }

    /// Adds a request and returns at once. False when it cannot be taken care of.
    fn put(&'static self, spec: FmLaunchSpec) -> bool {
        self.state.lock().waiting.push_back(spec);
        self.hand_over()
    }

    /// Makes sure that somebody hands over what waits.
    fn hand_over(&'static self) -> bool {
        {
            let mut state = self.state.lock();
            if state.handing || state.waiting.is_empty() {
                return true;
            }
            state.handing = true;
        }
        let started = std::thread::Builder::new()
            .name("s2c-fm-requests".into())
            .spawn(move || {
                let _again = IfPanicking(|| {
                    self.state.lock().handing = false;
                    self.hand_over();
                });
                while let Some(spec) = self.next() {
                    self.place(spec);
                }
            });
        if let Err(err) = started {
            log::error!("s2c-shell: no thread for the folder window: {err}");
            let mut state = self.state.lock();
            state.handing = false;
            state.waiting.clear();
            drop(state);
            return false;
        }
        true
    }

    fn next(&self) -> Option<FmLaunchSpec> {
        let mut state = self.state.lock();
        let next = state.waiting.pop_front();
        state.handing = next.is_some();
        next
    }

    /// Brings `spec` to the worker, or starts one for it.
    fn place(&'static self, spec: FmLaunchSpec) {
        let asked = Instant::now();
        while !self.worker.over() {
            let tried = Instant::now();
            let said = self.worker.give(&spec);
            if said == SendOutcome::Delivered {
                return self.remember(spec);
            }
            if self.start(&spec) {
                return;
            }
            if said == SendOutcome::Failed && tried.elapsed() >= self.limits.hangs {
                log::warn!("s2c-shell: the file manager hangs, a window of its own for {spec:?}");
                let drawing = self.state.lock().drawing;
                if let Err(err) = self.worker.beside(&spec, drawing) {
                    self.worker.tell(&spec, &err);
                }
                return;
            }
            if asked.elapsed() >= self.limits.patience {
                self.worker.tell(&spec, &windows_error(ERROR_TIMEOUT));
                return;
            }
            std::thread::sleep(if said == SendOutcome::Failed {
                PAUSE_AFTER_NO
            } else {
                PAUSE
            });
        }
    }

    /// Notes what the worker was asked for. One that somebody else started is not looked after.
    fn remember(&self, spec: FmLaunchSpec) {
        let mut state = self.state.lock();
        if state.watching {
            state.given.push(spec);
            let extra = state.given.len().saturating_sub(REMEMBERED);
            state.given.drain(..extra);
        }
    }

    /// Starts a worker for `spec`, unless one is being looked after.
    fn start(&'static self, spec: &FmLaunchSpec) -> bool {
        {
            let mut state = self.state.lock();
            if state.watching {
                return false;
            }
            state.watching = true;
            state.given = vec![spec.clone()];
        }
        let spec = spec.clone();
        let started = std::thread::Builder::new()
            .name("s2c-fm-supervisor".into())
            .spawn(move || {
                let _free = IfPanicking(|| self.state.lock().watching = false);
                self.look_after(spec);
                self.state.lock().watching = false;
            });
        if let Err(err) = started {
            log::error!("s2c-shell: no thread for the file manager: {err}");
            self.state.lock().watching = false;
            return false;
        }
        true
    }

    /// Runs the worker until it ends for good.
    fn look_after(&'static self, mut spec: FmLaunchSpec) {
        let mut drawing = self.worker.drawing(&spec);
        while !self.worker.over() {
            self.state.lock().drawing = drawing;
            let started = Instant::now();
            let code = match self.worker.run(&spec, drawing) {
                Ok(code) => code,
                Err(err) => return self.worker.tell(&spec, &err),
            };
            if self.worker.over() {
                return;
            }
            let lived = started.elapsed();
            let failure = fm_recovery::failure(code, lived);
            log::info!(
                "s2c-shell: file manager (backend={}) exit={code:?} elapsed_ms={} action={failure:?}",
                drawing.as_reg_str(),
                lived.as_millis()
            );
            if failure == Failure::Stop {
                return;
            }
            let Some(lower) = self.worker.lower(drawing, failure, &spec) else {
                return self
                    .worker
                    .tell(&spec, &windows_error(ERROR_PROCESS_ABORTED));
            };
            drawing = lower;
            spec = self.once_more(lived);
        }
    }

    /// What a worker that failed after `lived` had been asked for: the first request for the start
    /// of the next one, the others at the head of the line.
    fn once_more(&'static self, lived: Duration) -> FmLaunchSpec {
        let mut state = self.state.lock();
        let mut asked = VecDeque::from(std::mem::take(&mut state.given));
        // One in the background shows nothing. It counts when there was nothing else.
        if asked.iter().any(|spec| !spec.background) {
            asked.retain(|spec| !spec.background);
        } else {
            asked.truncate(1);
        }
        if lived >= self.limits.young {
            asked.drain(..asked.len().saturating_sub(1));
        }
        let mut first = asked.pop_front().unwrap_or_default();
        if first.background {
            // A window that was on its way over COM, which nobody here knows: at least one opens.
            first.background = false;
            if first.path.is_none() && first.page.is_none() {
                first.page = Some(Page::Home);
            }
        }
        for spec in asked.into_iter().rev() {
            state.waiting.push_front(spec);
        }
        state.given = vec![first.clone()];
        drop(state);
        self.hand_over();
        first
    }
}

fn windows_error(code: WIN32_ERROR) -> io::Error {
    io::Error::from_raw_os_error(code.0.cast_signed())
}

struct FileManager;

static REQUESTS: Line<FileManager> = Line::new(
    FileManager,
    Limits {
        patience: Duration::from_secs(30),
        hangs: Duration::from_secs(5),
        young: Duration::from_secs(15),
    },
);

/// Asks for a folder window. For the shell's own process; returns at once. False when nobody can
/// take care of it.
pub(super) fn put(spec: FmLaunchSpec) -> bool {
    REQUESTS.put(spec)
}

impl Worker for FileManager {
    fn give(&self, spec: &FmLaunchSpec) -> SendOutcome {
        super::give_to_live_worker(spec)
    }

    fn drawing(&self, spec: &FmLaunchSpec) -> RenderBackend {
        super::worker_backend(spec)
    }

    fn run(&self, spec: &FmLaunchSpec, drawing: RenderBackend) -> io::Result<Option<i32>> {
        let mut child = super::build_fm_worker_command(spec, drawing)?.spawn()?;
        fm_recovery::watching(child.id());
        let ended = child.wait();
        fm_recovery::watching(0);
        // A wait that fails is no worker that failed.
        Ok(ended
            .inspect_err(|err| log::warn!("s2c-shell: file manager wait failed ({err})"))
            .ok()
            .and_then(|status| status.code()))
    }

    fn lower(
        &self,
        drawing: RenderBackend,
        failure: Failure,
        spec: &FmLaunchSpec,
    ) -> Option<RenderBackend> {
        super::next_backend(drawing, failure, super::diagnostic_render_override(spec))
    }

    fn beside(&self, spec: &FmLaunchSpec, drawing: RenderBackend) -> io::Result<()> {
        super::build_fm_worker_command(spec, drawing)?
            .arg("--no-resident")
            .spawn()
            .map(drop)
    }

    fn tell(&self, spec: &FmLaunchSpec, why: &io::Error) {
        log::error!("s2c-shell: no folder window for {spec:?}: {why}");
        if spec.background {
            return;
        }
        let this = spec.select.as_ref().or(spec.path.as_ref());
        let name = match (this, spec.page) {
            (Some(path), _) => path.clone(),
            (None, Some(Page::RecycleBin)) => l10n::tr("place.recycle_bin").into(),
            (None, _) => l10n::tr("place.this_pc").into(),
        };
        let shown = name.file_name().unwrap_or(name.as_os_str());
        let text = rust_i18n::t!(
            "error.open_failed",
            name = shown.to_string_lossy(),
            error = launch::reason(why)
        );
        launch::complain(&name, text);
    }

    fn over(&self) -> bool {
        super::is_quitting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    type Life = Box<dyn FnOnce(&Fake) -> io::Result<Option<i32>> + Send>;

    /// A worker that lives as the test tells it.
    #[derive(Default)]
    struct Fake {
        listens: AtomicBool,
        hangs: AtomicBool,
        lives: Mutex<VecDeque<Life>>,
        seen: Mutex<Vec<String>>,
    }

    impl Fake {
        fn note(&self, what: &str, spec: &FmLaunchSpec) {
            let place = spec.path.as_ref().map_or_else(
                || format!("{:?}", spec.page),
                |path| path.display().to_string(),
            );
            self.seen.lock().push(format!("{what} {place}"));
        }
    }

    impl Worker for Fake {
        fn give(&self, spec: &FmLaunchSpec) -> SendOutcome {
            if self.hangs.load(Ordering::SeqCst) {
                std::thread::sleep(LIMITS.hangs);
                return SendOutcome::Failed;
            }
            if !self.listens.load(Ordering::SeqCst) {
                return SendOutcome::NoServer;
            }
            self.note("given", spec);
            SendOutcome::Delivered
        }
        fn drawing(&self, _: &FmLaunchSpec) -> RenderBackend {
            RenderBackend::Hardware
        }
        fn run(&self, spec: &FmLaunchSpec, drawing: RenderBackend) -> io::Result<Option<i32>> {
            self.note(&format!("started {}", drawing.as_reg_str()), spec);
            let life = self.lives.lock().pop_front().expect("one start too many");
            life(self)
        }
        fn lower(
            &self,
            drawing: RenderBackend,
            _: Failure,
            _: &FmLaunchSpec,
        ) -> Option<RenderBackend> {
            drawing.downgrade()
        }
        fn beside(&self, spec: &FmLaunchSpec, _: RenderBackend) -> io::Result<()> {
            self.note("beside", spec);
            Ok(())
        }
        fn tell(&self, spec: &FmLaunchSpec, why: &io::Error) {
            let code = why.raw_os_error().unwrap_or_default();
            self.note(&format!("told {code}"), spec);
        }
        fn over(&self) -> bool {
            false
        }
    }

    const LIMITS: Limits = Limits {
        patience: Duration::from_millis(400),
        hangs: Duration::from_millis(60),
        young: Duration::from_secs(5),
    };

    fn line(lives: Vec<Life>) -> &'static Line<Fake> {
        let fake = Fake {
            lives: Mutex::new(lives.into()),
            ..Fake::default()
        };
        Box::leak(Box::new(Line::new(fake, LIMITS)))
    }

    fn folder(name: &str) -> FmLaunchSpec {
        FmLaunchSpec {
            path: Some(name.into()),
            ..FmLaunchSpec::default()
        }
    }

    /// What became of the requests, once there are `count` entries and nothing goes on any more.
    fn seen(line: &Line<Fake>, count: usize) -> Vec<String> {
        let started = Instant::now();
        while line.worker.seen.lock().len() < count || line.state.lock().handing {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "{:?}",
                line.worker.seen.lock()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        line.worker.seen.lock().clone()
    }

    const FOR_EVER: Duration = Duration::from_secs(60);

    /// The second request used to take the first one's place on the command line, and was handed
    /// over once more through the pipe.
    #[test]
    fn every_request_opens_once_and_in_order_while_the_worker_starts() {
        let line = line(vec![Box::new(|fake| {
            std::thread::sleep(Duration::from_millis(200));
            fake.listens.store(true, Ordering::SeqCst);
            std::thread::sleep(FOR_EVER);
            Ok(Some(0))
        })]);
        for name in ["one", "two", "three"] {
            assert!(line.put(folder(name)));
        }
        assert_eq!(
            seen(line, 3),
            ["started Hardware one", "given two", "given three"]
        );
    }

    /// Such a request used to wait four seconds for the worker that had gone, and then went too.
    #[test]
    fn what_is_asked_for_while_the_worker_ends_starts_the_next_one() {
        let (ending, ended) = std::sync::mpsc::channel();
        let line = line(vec![
            Box::new(move |_| {
                ending.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(150));
                Ok(Some(0))
            }),
            Box::new(|fake| {
                fake.listens.store(true, Ordering::SeqCst);
                std::thread::sleep(FOR_EVER);
                Ok(Some(0))
            }),
        ]);
        line.put(folder("one"));
        ended.recv().unwrap();
        line.put(folder("two"));
        line.put(folder("three"));
        assert_eq!(
            seen(line, 3),
            [
                "started Hardware one",
                "started Hardware two",
                "given three"
            ]
        );
    }

    #[test]
    fn after_a_failure_the_next_one_is_asked_for_everything_again() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let line = line(vec![
            Box::new(move |fake| {
                fake.listens.store(true, Ordering::SeqCst);
                wait.recv().unwrap();
                fake.listens.store(false, Ordering::SeqCst);
                Ok(Some(2))
            }),
            Box::new(|fake| {
                fake.listens.store(true, Ordering::SeqCst);
                std::thread::sleep(FOR_EVER);
                Ok(Some(0))
            }),
        ]);
        for name in ["one", "two"] {
            line.put(folder(name));
        }
        seen(line, 2);
        go.send(()).unwrap();
        assert_eq!(
            seen(line, 4),
            [
                "started Hardware one",
                "given two",
                "started Warp one",
                "given two"
            ]
        );
    }

    #[test]
    fn long_after_the_start_only_the_last_window_comes_back() {
        let line = line(Vec::new());
        let given = |line: &Line<Fake>, specs: &[FmLaunchSpec]| {
            line.state.lock().given = specs.to_vec();
        };
        given(line, &[folder("one"), folder("two")]);
        assert_eq!(line.once_more(LIMITS.young), folder("two"));
        assert_eq!(line.state.lock().given, [folder("two")]);

        let quiet = FmLaunchSpec {
            background: true,
            ..FmLaunchSpec::default()
        };
        given(line, &[quiet.clone(), folder("one")]);
        assert_eq!(line.once_more(Duration::ZERO), folder("one"));
        given(line, &[quiet.clone(), quiet]);
        let home = line.once_more(Duration::ZERO);
        assert_eq!((home.page, home.background), (Some(Page::Home), false));
        assert!(line.state.lock().waiting.is_empty());
    }

    #[test]
    fn what_does_not_open_is_told() {
        // One that never listens, then one that cannot be started at all.
        let never = line(vec![Box::new(|_| {
            std::thread::sleep(FOR_EVER);
            Ok(Some(0))
        })]);
        never.put(folder("one"));
        never.put(folder("two"));
        assert_eq!(seen(never, 2), ["started Hardware one", "told 1460 two"]);
        let broken = line(vec![Box::new(|_| Err(io::Error::from_raw_os_error(2)))]);
        broken.put(folder("one"));
        assert_eq!(seen(broken, 2), ["started Hardware one", "told 2 one"]);
        // One that dies whichever way it draws.
        let dies = line(
            (0..3)
                .map(|_| -> Life { Box::new(|_| Ok(Some(2))) })
                .collect(),
        );
        dies.put(folder("one"));
        assert_eq!(
            seen(dies, 4),
            [
                "started Hardware one",
                "started Warp one",
                "started Win32 one",
                "told 1067 one"
            ]
        );
    }

    #[test]
    fn a_worker_that_hangs_gets_a_window_beside_it() {
        let line = line(vec![Box::new(|fake| {
            fake.hangs.store(true, Ordering::SeqCst);
            std::thread::sleep(FOR_EVER);
            Ok(Some(0))
        })]);
        line.put(folder("one"));
        seen(line, 1);
        line.put(folder("two"));
        assert_eq!(seen(line, 2), ["started Hardware one", "beside two"]);
    }
}
