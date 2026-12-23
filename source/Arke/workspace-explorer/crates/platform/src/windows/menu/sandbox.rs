//! Out-of-process COM Shell Extension sandbox bridge (`rex-ext-host.exe`) for Arke.
//!
//! Ensures NO untrusted third-party `shellex\ContextMenuHandlers` COM DLL is ever loaded
//! in-process inside `explorer.exe`:
//! - Dual 16-CLSID + `HKLM`/`HKCU\...\Shell Extensions\Blocked` filtering.
//! - A helper process per extension in a Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`),
//!   ended with all it started when its time is up. The extension's time counts from the moment
//!   the items are open: what a slow disk or a server takes is not held against it.
//! - Two faults in a row, and it is left alone for five minutes. Each fault is in the log with the
//!   class, the reason and the time.
//! - Full cascading submenu tree (`SUB_START`/`ITEM`/`SEP`/`SUB_END`, e.g. `7-Zip ▸`).
//! - Out-of-process command invocation: the helper says how it went and stays while the command
//!   goes on.
//!
//! Rows and commands are always asked for all selected items. What the two processes say to each
//! other is described in `crates/rex-ext-host/src/main.rs`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock, mpsc};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::HRESULT;

use crate::error::PlatformError;
use crate::menu_handler::MenuHandler;
use crate::types::{ShellMenu, ShellMenuEntry, tidy_separators};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long the helper may take until the items are open. That is not the extension's doing: a
/// server that sleeps, a disk that has to spin up, the start of the process itself.
const OPEN_LIMIT: Duration = Duration::from_secs(5);
/// How long an extension may take for its rows when nothing is known of it: its files come from
/// the disk, and some bring a whole runtime with them.
const FIRST_LIMIT: Duration = Duration::from_secs(3);
/// Later it gets three times what it took, but no less than this.
const LEAST_LIMIT: Duration = Duration::from_secs(1);
/// The whole menu is there after that time, with the extensions that have answered. Its reader
/// gives up after ten seconds (`QUERY_TIMEOUT` in `shell_host.rs`).
const WHOLE_LIMIT: Duration = Duration::from_secs(8);
/// Extensions asked at the same time.
const AT_ONCE: usize = 8;
/// A helper that has said all is given this long to end by itself.
const LAST_WORK: Duration = Duration::from_secs(1);
const FAULTS: u32 = 2;
const PAUSE: Duration = Duration::from_secs(300);
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

type RawHandle = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct JobBasicLimitInfo {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_op: u64,
    write_op: u64,
    other_op: u64,
    read_xfer: u64,
    write_xfer: u64,
    other_xfer: u64,
}

#[repr(C)]
#[derive(Default)]
struct JobExtendedLimitInfo {
    basic: JobBasicLimitInfo,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> RawHandle;
    fn SetInformationJobObject(job: RawHandle, class: u32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: RawHandle, proc: RawHandle) -> i32;
    fn CloseHandle(h: RawHandle) -> i32;
    fn WaitForSingleObject(h: RawHandle, milliseconds: u32) -> u32;
}

/// An extension and what it is asked about.
#[derive(Debug)]
pub(super) struct Asked {
    /// Its COM class, `{...}`.
    clsid: String,
    /// The key below `HKEY_CLASSES_ROOT` it is registered under, handed to it as File Explorer does.
    key: String,
    /// Its registered name, for the log.
    name: String,
    /// Shift was held.
    extended: bool,
    /// All selected items.
    items: Arc<[PathBuf]>,
}

impl Asked {
    pub(super) fn new(handler: &MenuHandler, items: &Arc<[PathBuf]>, extended: bool) -> Arc<Self> {
        Arc::new(Self {
            clsid: handler.clsid.clone(),
            key: handler.key.clone(),
            name: handler.name.clone(),
            extended,
            items: Arc::clone(items),
        })
    }

    /// The helper that does `what`. Rows and commands are asked for with the same words: a command
    /// is found again by its place among the rows.
    fn helper(&self, host: &Path, what: &str) -> Command {
        let mut command = Command::new(host);
        command
            .arg(what)
            .arg(format!("--clsid={}", self.clsid))
            .arg(format!("--key={}", self.key));
        if self.extended {
            command.arg("--extended");
        }
        command
    }
}

#[derive(Clone, Debug)]
pub(super) enum SandboxAction {
    /// Out-of-process COM extension invoke via `rex-ext-host.exe --invoke`.
    ExtHost { asked: Arc<Asked>, cmd_offset: u32 },
    /// Safe in-process verb / packaged / SendTo sub-session already created by `one::build`.
    SubSession { session: u64, cmd_id: u32 },
}

#[derive(Default)]
struct SandboxSession {
    actions: HashMap<u32, SandboxAction>,
    owned_sub_sessions: Vec<u64>,
}

/// What is known of an extension since this process started.
#[derive(Default)]
struct Record {
    /// Faults since it last answered.
    faults: u32,
    paused: Option<Instant>,
    /// The longest it took to answer.
    longest: Option<Duration>,
}

impl Record {
    fn allowed(&mut self) -> bool {
        if self.paused.is_some_and(|since| since.elapsed() < PAUSE) {
            return false;
        }
        if self.paused.take().is_some() {
            self.faults = 0;
        }
        true
    }

    /// How long it may take this time.
    fn limit(&self) -> Duration {
        self.longest.map_or(FIRST_LIMIT, |longest| {
            (longest * 3).clamp(LEAST_LIMIT, FIRST_LIMIT)
        })
    }

    fn answered(&mut self, took: Duration) {
        self.faults = 0;
        self.longest = self.longest.max(Some(took));
    }

    /// A fault of its own. Whether it is left alone from now on.
    fn failed(&mut self) -> bool {
        // Should it only have been slower than usual, it gets all the time there is.
        self.longest = None;
        self.faults += 1;
        if self.faults >= FAULTS {
            self.paused = Some(Instant::now());
        }
        self.paused.is_some()
    }
}

static RECORDS: LazyLock<Mutex<HashMap<String, Record>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn record<R>(clsid: &str, change: impl FnOnce(&mut Record) -> R) -> R {
    change(
        RECORDS
            .lock()
            .entry(clsid.to_ascii_lowercase())
            .or_default(),
    )
}

/// Why an extension has no rows to show.
#[derive(Debug)]
enum Fault {
    /// On the list of what this product keeps out.
    Blocked,
    /// It failed before and is left alone for a while.
    Paused,
    NotStarted(std::io::Error),
    /// The items cannot be opened.
    Items(HRESULT),
    ItemsSlow,
    /// The helper ended before the extension was at work.
    NeverReady,
    /// The menu had to be shown before the extension's own time was up.
    NoTimeLeft,
    /// The helper ended with the extension at work.
    Ended,
    TooSlow(Duration),
}

impl Fault {
    /// Whether it is the extension's own.
    const fn counts(&self) -> bool {
        matches!(self, Self::Ended | Self::TooSlow(_))
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked => f.write_str("kept out"),
            Self::Paused => f.write_str("left alone after its faults"),
            Self::NotStarted(error) => write!(f, "its helper did not start: {error}"),
            Self::Items(code) => write!(f, "the items cannot be opened: {}", code.message()),
            Self::ItemsSlow => write!(f, "the items were not open after {OPEN_LIMIT:?}"),
            Self::NeverReady => f.write_str("its helper ended before the items were open"),
            Self::NoTimeLeft => f.write_str("the menu could wait no longer"),
            Self::Ended => f.write_str("its helper ended while it was at work"),
            Self::TooSlow(limit) => write!(f, "no answer in {limit:?}"),
        }
    }
}

static SESSIONS: LazyLock<Mutex<HashMap<u64, SandboxSession>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Resolves `rex-ext-host.exe` next to `explorer.exe` or inside `%SystemRoot%\System32`.
pub(super) fn host_exe() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("rex-ext-host.exe");
        if sibling.is_file() {
            return Some(sibling);
        }
        let sys32 = dir.join("System32").join("rex-ext-host.exe");
        if sys32.is_file() {
            return Some(sys32);
        }
    }
    let windir = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let fallback = windir.join("System32").join("rex-ext-host.exe");
    fallback.is_file().then_some(fallback)
}

/// The items' paths as the helper reads them: UTF-16, each ended by a zero. A command line would be
/// too short for a large selection.
fn encoded(items: &[PathBuf]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|path| path.as_os_str().encode_wide().chain([0]))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// Starts a helper, sends it the items and listens to what it says, line by line.
fn start(
    mut command: Command,
    items: &Arc<[PathBuf]>,
) -> std::io::Result<(Child, mpsc::Receiver<String>)> {
    let mut child = command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let items = Arc::clone(items);
        // A pipe holds a few kilobytes: with more, a helper that hangs would hold up its caller.
        std::thread::Builder::new()
            .name("arke-ext-items".into())
            .spawn(move || {
                if let Err(error) = stdin.write_all(&encoded(&items)) {
                    log::debug!("menu extension: its helper did not take the items: {error}");
                }
            })?;
    }
    let (said, lines) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        std::thread::Builder::new()
            .name("arke-sandbox-rx".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    if said.send(line).is_err() {
                        return;
                    }
                }
            })?;
    }
    Ok((child, lines))
}

/// A job for a helper: closed, it ends the helper and all that was started from it.
struct Job(RawHandle);

// SAFETY: a kernel handle, which any thread may use and close.
unsafe impl Send for Job {}

impl Job {
    fn of(child: &Child) -> Option<Self> {
        // SAFETY: a new job without a name.
        let job = unsafe { CreateJobObjectW(null_mut(), null()) };
        if job.is_null() {
            return None;
        }
        let job = Self(job);
        let mut info = JobExtendedLimitInfo::default();
        info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the job is open and `info` complete.
        let limited = unsafe {
            SetInformationJobObject(
                job.0,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&raw const info).cast(),
                size_of::<JobExtendedLimitInfo>() as u32,
            )
        } != 0;
        // SAFETY: both handles are open.
        let joined = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle().cast()) } != 0;
        (limited && joined).then_some(job)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: opened in `of`, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Ends a helper that is not needed any more. One that has said all may end by itself first:
/// extensions put their things in order when they are unloaded. Nobody waits for that.
fn put_away(mut child: Child, job: Option<Job>, finished: bool) {
    let end = move || {
        if finished {
            // SAFETY: the handle is open as long as `child`.
            unsafe {
                WaitForSingleObject(child.as_raw_handle().cast(), LAST_WORK.as_millis() as u32)
            };
        }
        drop(job);
        // Without a job this ends at least the helper. It fails for one that has ended.
        let _ = child.kill();
        let _ = child.wait();
    };
    // Without a thread the job, dropped with the closure, ends the helper at once.
    if let Err(error) = std::thread::Builder::new()
        .name("arke-ext-end".into())
        .spawn(end)
    {
        log::debug!("menu extension: its helper is ended early: {error}");
    }
}

/// The code of a line `FAILED`, step, code.
fn failure(line: &str) -> Option<(&str, HRESULT)> {
    let (step, code) = line.strip_prefix("FAILED\t")?.split_once('\t')?;
    let code = u32::from_str_radix(code.trim_start_matches("0x"), 16).ok()?;
    Some((step, HRESULT(code.cast_signed())))
}

/// The rows out of what a helper says, and how long the extension took for them. `own` is the
/// extension's time from the moment the items are open; after `until` nobody waits.
fn rows_from(
    lines: &mpsc::Receiver<String>,
    own: Duration,
    until: Instant,
) -> Result<(Vec<String>, Duration), Fault> {
    let open_until = until.min(Instant::now() + OPEN_LIMIT);
    loop {
        match lines.recv_timeout(open_until.saturating_duration_since(Instant::now())) {
            Ok(line) if line == "READY" => break,
            Ok(line) => {
                if let Some((_, code)) = failure(&line) {
                    return Err(Fault::Items(code));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Fault::NeverReady),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(Fault::ItemsSlow),
        }
    }
    let ready = Instant::now();
    let limit = own.min(until.saturating_duration_since(ready));
    let mut rows = Vec::new();
    loop {
        match lines.recv_timeout(limit.saturating_sub(ready.elapsed())) {
            Ok(line) if line == "END" => return Ok((rows, ready.elapsed())),
            Ok(line) => rows.push(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Fault::Ended),
            Err(mpsc::RecvTimeoutError::Timeout) if limit < own => return Err(Fault::NoTimeLeft),
            Err(mpsc::RecvTimeoutError::Timeout) => return Err(Fault::TooSlow(own)),
        }
    }
}

/// The rows of one extension, asked for in a helper process of its own. Never crashes or stalls
/// this one. `fault_mode` lets the helper fail on purpose (diagnosis).
fn ask(
    host: &Path,
    asked: &Asked,
    until: Instant,
    fault_mode: Option<&str>,
) -> Result<Vec<String>, Fault> {
    let started = Instant::now();
    let answer = ask_helper(host, asked, until, fault_mode);
    let (name, clsid, ms) = (&asked.name, &asked.clsid, started.elapsed().as_millis());
    match answer {
        Ok((rows, took)) => {
            record(clsid, |r| r.answered(took));
            for note in rows.iter().filter_map(|row| row.strip_prefix("NOTE\t")) {
                log::debug!("menu extension {name}: nothing for these items: {note}");
            }
            Ok(rows)
        }
        Err(fault @ (Fault::Blocked | Fault::Paused)) => {
            log::debug!("menu extension {name} {clsid}: {fault}");
            Err(fault)
        }
        Err(fault) => {
            let paused = fault.counts() && record(clsid, Record::failed);
            let then = if paused {
                format!("; it is left alone for {PAUSE:?}")
            } else {
                String::new()
            };
            log::warn!("menu extension {name} {clsid}: {fault}; {ms} ms in all{then}");
            Err(fault)
        }
    }
}

fn ask_helper(
    host: &Path,
    asked: &Asked,
    until: Instant,
    fault_mode: Option<&str>,
) -> Result<(Vec<String>, Duration), Fault> {
    if s2c_ipc_contract::is_builtin_blocked_clsid(&asked.clsid) {
        return Err(Fault::Blocked);
    }
    let own = record(&asked.clsid, |r| r.allowed().then(|| r.limit())).ok_or(Fault::Paused)?;
    let mut command = asked.helper(host, "--worker");
    if let Some(mode) = fault_mode {
        command.arg(format!("--fault={mode}"));
    }
    let (child, lines) = start(command, &asked.items).map_err(Fault::NotStarted)?;
    let job = Job::of(&child);
    let answer = rows_from(&lines, own, until);
    put_away(child, job, answer.is_ok());
    answer
}

/// The rows of each of `asked`, in that order, several asked at a time: one that takes long holds
/// up none of the others.
fn ask_all(host: &Path, asked: &[Arc<Asked>], until: Instant) -> Vec<Result<Vec<String>, Fault>> {
    let answers: Vec<OnceLock<_>> = asked.iter().map(|_| OnceLock::new()).collect();
    let next = AtomicUsize::new(0);
    let work = || {
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let (Some(asked), Some(answer)) = (asked.get(n), answers.get(n)) else {
                return;
            };
            let _ = answer.set(ask(host, asked, until, None));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..asked.len().min(AT_ONCE) {
            let thread = std::thread::Builder::new().name("arke-ext-ask".into());
            // This thread asks, too: without the others it only takes longer.
            if let Err(error) = thread.spawn_scoped(scope, work) {
                log::debug!("menu extensions: asked one after the other: {error}");
            }
        }
        work();
    });
    answers
        .into_iter()
        .map(|answer| answer.into_inner().unwrap_or(Err(Fault::NoTimeLeft)))
        .collect()
}

/// The rows of the extensions `asked` in a menu under construction, in their order, and whether
/// any of them may have more than is there.
pub(super) fn rows_of_all(
    host: &Path,
    asked: &[Arc<Asked>],
    started: Instant,
    next_id: &mut u32,
    actions: &mut HashMap<u32, SandboxAction>,
) -> (Vec<ShellMenuEntry>, bool) {
    let mut entries = Vec::new();
    let mut partial = false;
    let answers = ask_all(host, asked, started + WHOLE_LIMIT);
    for (asked, answer) in asked.iter().zip(answers) {
        match answer {
            Ok(rows) => entries.append(&mut parse_wire_tree(&rows, asked, next_id, actions)),
            Err(fault) => partial |= !matches!(fault, Fault::Blocked),
        }
    }
    (entries, partial)
}

/// A row's text and its access key.
type Label = (String, Option<crate::types::Access>);

fn parse_wire_tree(
    lines: &[String],
    asked: &Arc<Asked>,
    next_id: &mut u32,
    actions: &mut HashMap<u32, SandboxAction>,
) -> Vec<ShellMenuEntry> {
    let mut stack: Vec<(Option<Label>, Vec<ShellMenuEntry>)> = vec![(None, Vec::new())];
    for line in lines {
        if line == "SEP" {
            if let Some((_, cur)) = stack.last_mut() {
                cur.push(ShellMenuEntry::Separator);
            }
            continue;
        }
        if let Some(text) = line.strip_prefix("SUB_START\t") {
            stack.push((Some(super::read_label(text)), Vec::new()));
            continue;
        }
        if line == "SUB_END" {
            if stack.len() > 1 {
                close_submenu(&mut stack);
            }
            continue;
        }
        let mut parts = line.splitn(5, '\t');
        if parts.next() == Some("ITEM")
            && let (Some(_), Some(offset_str), Some(verb), Some(text)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            && let Ok(cmd_offset) = offset_str.parse::<u32>()
            && let (label, access) = super::read_label(text)
            && !label.is_empty()
        {
            let id = *next_id;
            *next_id = next_id.saturating_add(1);
            actions.insert(
                id,
                SandboxAction::ExtHost {
                    asked: Arc::clone(asked),
                    cmd_offset,
                },
            );
            if let Some((_, cur)) = stack.last_mut() {
                cur.push(ShellMenuEntry::Item {
                    id,
                    verb: (!verb.is_empty()).then(|| verb.to_owned()),
                    label,
                    access,
                    enabled: true,
                    checked: false,
                    default: false,
                    icon: None,
                });
            }
        }
    }
    while stack.len() > 1 {
        close_submenu(&mut stack);
    }
    tidy_separators(stack.pop().map_or_else(Vec::new, |(_, v)| v))
}

/// The submenu read last goes into the menu it was found in, unless it is empty.
fn close_submenu(stack: &mut Vec<(Option<Label>, Vec<ShellMenuEntry>)>) {
    if let Some((Some((label, access)), children)) = stack.pop() {
        let children = tidy_separators(children);
        if !label.is_empty()
            && !children.is_empty()
            && let Some((_, parent)) = stack.last_mut()
        {
            parent.push(ShellMenuEntry::Submenu {
                label,
                access,
                enabled: true,
                icon: None,
                children,
                lazy: None,
            });
        }
    }
}

/// Queries a single third-party `HandlerKind::Extension` out-of-process and stores its session.
pub(super) fn query_single_extension(
    paths: &[PathBuf],
    handler: &MenuHandler,
    extended: bool,
    session_id: u64,
) -> Option<ShellMenu> {
    let host = host_exe()?;
    if paths.is_empty() {
        return None;
    }
    let asked = Asked::new(handler, &paths.into(), extended);
    let mut next_id = 1u32;
    let mut actions = HashMap::new();
    let (entries, partial) = rows_of_all(
        &host,
        std::slice::from_ref(&asked),
        Instant::now(),
        &mut next_id,
        &mut actions,
    );
    if !actions.is_empty() {
        register_composite(session_id, actions, Vec::new());
    }
    Some(ShellMenu {
        session: session_id,
        entries,
        partial,
        filling: Vec::new(),
    })
}

/// Registers a composite sandboxed whole-menu session (safe verbs + out-of-process COM extensions).
pub(super) fn register_composite(
    session_id: u64,
    actions: HashMap<u32, SandboxAction>,
    owned_sub_sessions: Vec<u64>,
) {
    SESSIONS.lock().insert(
        session_id,
        SandboxSession {
            actions,
            owned_sub_sessions,
        },
    );
}

/// Rewrites entry IDs of a sub-session (`one::build`) into the composite ID namespace.
pub(super) fn remap_sub_entries(
    entries: Vec<ShellMenuEntry>,
    sub_session: u64,
    next_id: &mut u32,
    actions: &mut HashMap<u32, SandboxAction>,
) -> Vec<ShellMenuEntry> {
    entries
        .into_iter()
        .map(|entry| match entry {
            ShellMenuEntry::Item {
                id,
                verb,
                label,
                access,
                enabled,
                checked,
                default,
                icon,
            } => {
                let new_id = *next_id;
                *next_id = next_id.saturating_add(1);
                actions.insert(
                    new_id,
                    SandboxAction::SubSession {
                        session: sub_session,
                        cmd_id: id,
                    },
                );
                ShellMenuEntry::Item {
                    id: new_id,
                    verb,
                    label,
                    access,
                    enabled,
                    checked,
                    default,
                    icon,
                }
            }
            ShellMenuEntry::Submenu {
                label,
                access,
                enabled,
                icon,
                children,
                lazy: _,
            } => ShellMenuEntry::Submenu {
                label,
                access,
                enabled,
                icon,
                children: remap_sub_entries(children, sub_session, next_id, actions),
                lazy: None,
            },
            ShellMenuEntry::Separator => ShellMenuEntry::Separator,
        })
        .collect()
}

/// Looks up a sandboxed session command to invoke. Returns `Some(action)` if `session` belongs to sandbox.
pub(super) fn take_invoke_action(session: u64, id: u32) -> Option<(SandboxAction, Vec<u64>)> {
    let action = SESSIONS.lock().get(&session)?.actions.get(&id).cloned()?;
    let sess = SESSIONS.lock().remove(&session)?;
    Some((action, sess.owned_sub_sessions))
}

/// What a helper says about a command: nothing yet, or how it went. A command the user has
/// cancelled did not fail.
fn outcome(line: &str) -> Option<Result<(), PlatformError>> {
    use windows::Win32::Foundation::{E_ABORT, ERROR_CANCELLED};
    use windows::Win32::UI::Shell::COPYENGINE_E_USER_CANCELLED;
    if line == "DONE" {
        return Some(Ok(()));
    }
    let (step, code) = failure(line)?;
    if [
        ERROR_CANCELLED.to_hresult(),
        E_ABORT,
        COPYENGINE_E_USER_CANCELLED,
    ]
    .contains(&code)
    {
        return Some(Ok(()));
    }
    log::warn!(
        "menu extension: a command failed at \"{step}\", {:#010x}",
        code.0
    );
    Some(Err(windows::core::Error::from_hresult(code).into()))
}

/// Runs row `cmd_offset` of the extension for all items in a helper process, and comes back when
/// the extension does. The helper stays as long as the command goes on.
pub(super) fn invoke_ext_host(asked: &Asked, cmd_offset: u32) -> Result<(), PlatformError> {
    let host = host_exe().ok_or(PlatformError::MenuThreadGone)?;
    let ran = run_row(&host, asked, cmd_offset);
    let (name, clsid, items) = (&asked.name, &asked.clsid, asked.items.len());
    match &ran {
        Ok(()) => log::info!("menu extension {name}: row {cmd_offset} ran for {items} items"),
        Err(error) => {
            log::warn!("menu extension {name} {clsid}: row {cmd_offset}, {items} items: {error}");
        }
    }
    ran
}

fn run_row(host: &Path, asked: &Asked, cmd_offset: u32) -> Result<(), PlatformError> {
    let command = asked.helper(host, &format!("--invoke={cmd_offset}"));
    let (mut child, lines) = start(command, &asked.items)?;
    // The user has clicked here: what the command opens may come to the front.
    crate::windows::process::allow_foreground(child.id());
    let mut ended = false;
    loop {
        match lines.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => {
                if let Some(outcome) = outcome(&line) {
                    return outcome;
                }
            }
            // A program that was started from the helper may hold the pipe open after its end.
            Err(mpsc::RecvTimeoutError::Timeout) if !ended => {
                ended = matches!(child.try_wait(), Ok(Some(_)));
            }
            Err(_) => {
                log::warn!(
                    "menu extension {}: its helper ended without a word: {:?}",
                    asked.name,
                    child.try_wait()
                );
                return Err(PlatformError::HostGone);
            }
        }
    }
}

/// Releases a sandboxed session (returns owned `one::build` sub-sessions to also release).
pub(super) fn release(session: u64) -> Option<Vec<u64>> {
    SESSIONS.lock().remove(&session).map(|s| s.owned_sub_sessions)
}

/// Live diagnostic test callable from `explorer.exe --s2c-test-menu <path>` to verify Arke's
/// REAL integrated sandbox pipeline (hang kill, slow items, 2-fault breaker, blocked CLSIDs).
pub fn selftest_integrated_sandbox(target: &Path) -> String {
    const NOBODY: &str = "{11111111-2222-3333-4444-555555555555}";
    const SLOW: &str = "{11111111-2222-3333-4444-666666666666}";
    let Some(host) = host_exe() else {
        return "ARKE_SANDBOX_INTEGRATED host_found=false".to_owned();
    };
    let items: Arc<[PathBuf]> = Arc::from([target.to_path_buf()]);
    let try_out = |clsid: &str, fault_mode: Option<&str>| {
        let handler = MenuHandler {
            key: "*".to_owned(),
            clsid: clsid.to_owned(),
            name: "diagnosis".to_owned(),
            kind: crate::menu_handler::HandlerKind::Extension,
            parent: None,
        };
        let started = Instant::now();
        let asked = Asked::new(&handler, &items, false);
        let fault = ask(&host, &asked, started + WHOLE_LIMIT, fault_mode).err();
        (started.elapsed().as_millis(), fault)
    };

    // 1. An extension that hangs is ended when its time is up
    let (hang_ms, hang_fault) = try_out(NOBODY, Some("hang"));
    // 2. 2nd fault + 3rd call: left alone
    let (_, c2_fault) = try_out(NOBODY, Some("crash"));
    let (c3_ms, c3_fault) = try_out(NOBODY, Some("hang"));
    // 3. Items that take a second to open are nobody's fault; a blocked CLSID is not asked
    let (slow_ms, slow_fault) = try_out(SLOW, Some("slow-items"));
    let (blk_ms, blk_fault) = try_out("{CB3B0003-8088-4EDE-8769-8B354AB2FF8C}", None);
    // 4. Real whole-menu query through Arke's real `menu::query()`!
    let menu_res = super::query(&[target.to_path_buf()], false, false);
    let (menu_ok, menu_count, menu_labels) = match menu_res {
        Ok(m) => {
            let labels: Vec<String> = m
                .entries
                .iter()
                .filter_map(|e| match e {
                    ShellMenuEntry::Item { label, .. } => Some(label.clone()),
                    ShellMenuEntry::Submenu { label, children, .. } => {
                        Some(format!("{label}({})", children.len()))
                    }
                    ShellMenuEntry::Separator => None,
                })
                .take(12)
                .collect();
            let count = m.entries.len();
            super::release(m.session);
            (true, count, labels.join("|"))
        }
        Err(_) => (false, 0, String::new()),
    };

    format!(
        "ARKE_SANDBOX_INTEGRATED host_found=true hang_ms={hang_ms} hang_fault={hang_fault:?} c2_fault={c2_fault:?} breaker_3rd_ms={c3_ms} breaker_3rd_fault={c3_fault:?} slow_items_ms={slow_ms} slow_items_fault={slow_fault:?} blocked_ms={blk_ms} blocked_fault={blk_fault:?} real_menu_ok={menu_ok} real_menu_entries={menu_count} sample=[{menu_labels}]"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_handler::HandlerKind;

    fn asked(clsid: &str, items: &[&str], extended: bool) -> Arc<Asked> {
        let items: Vec<PathBuf> = items.iter().map(PathBuf::from).collect();
        let handler = MenuHandler {
            key: "*".to_owned(),
            clsid: clsid.to_owned(),
            name: "test".to_owned(),
            kind: HandlerKind::Extension,
            parent: None,
        };
        Asked::new(&handler, &items.into(), extended)
    }

    const CLASS: &str = "{5D1F7C90-2E0B-4C57-9B7B-0C1D2E3F4A5B}";

    /// What a helper says, each line after a while; then it ends.
    fn helper(says: &[(u64, &'static str)]) -> mpsc::Receiver<String> {
        let (said, lines) = mpsc::channel();
        let says = says.to_vec();
        std::thread::spawn(move || {
            for (after, line) in says {
                std::thread::sleep(Duration::from_millis(after));
                let _ = said.send(line.to_owned());
            }
        });
        lines
    }

    const OWN: Duration = Duration::from_millis(150);
    fn later(ms: u64) -> Instant {
        Instant::now() + Duration::from_millis(ms)
    }

    /// The process start and a slow disk used to be taken from the extension's 500 ms.
    #[test]
    fn what_the_items_take_is_not_held_against_the_extension() {
        let lines = helper(&[(400, "READY"), (20, "ITEM\t{A}\t0\t\tRow"), (0, "END")]);
        let (rows, took) = rows_from(&lines, OWN, later(5_000)).unwrap();
        assert_eq!(rows, ["ITEM\t{A}\t0\t\tRow"]);
        assert!(took < OWN, "{took:?}");

        let slow = helper(&[(400, "READY"), (0, "END")]);
        let fault = rows_from(&slow, OWN, later(100)).unwrap_err();
        assert!(matches!(fault, Fault::ItemsSlow), "{fault}");
        assert!(!fault.counts());
        let gone = helper(&[(0, "FAILED\titems\t0x80070002"), (0, "END")]);
        let fault = rows_from(&gone, OWN, later(5_000)).unwrap_err();
        assert!(
            matches!(fault, Fault::Items(HRESULT(code)) if code as u32 == 0x8007_0002),
            "{fault}"
        );
        assert!(!fault.counts());
        let fault = rows_from(&helper(&[]), OWN, later(5_000)).unwrap_err();
        assert!(matches!(fault, Fault::NeverReady) && !fault.counts());
    }

    #[test]
    fn an_extension_that_takes_too_long_or_ends_early_is_at_fault() {
        let hangs = helper(&[(0, "READY"), (600, "END")]);
        let fault = rows_from(&hangs, OWN, later(5_000)).unwrap_err();
        assert!(matches!(fault, Fault::TooSlow(OWN)) && fault.counts());
        let crashes = helper(&[(0, "READY"), (0, "ITEM\t{A}\t0\t\tRow")]);
        let fault = rows_from(&crashes, OWN, later(5_000)).unwrap_err();
        assert!(matches!(fault, Fault::Ended) && fault.counts());
        // The menu has to be shown: the extension had not its whole time.
        let cut = helper(&[(0, "READY"), (600, "END")]);
        let fault = rows_from(&cut, Duration::from_secs(3), later(100)).unwrap_err();
        assert!(matches!(fault, Fault::NoTimeLeft) && !fault.counts());
    }

    #[test]
    fn two_faults_in_a_row_pause_an_extension_and_the_first_answer_may_take_longest() {
        let mut record = Record::default();
        assert_eq!(record.limit(), FIRST_LIMIT);
        record.answered(Duration::from_millis(80));
        assert_eq!(record.limit(), LEAST_LIMIT);
        record.answered(Duration::from_millis(700));
        record.answered(Duration::from_millis(90));
        assert_eq!(record.limit(), Duration::from_millis(2_100));
        assert!(!record.failed(), "once is no pattern");
        assert_eq!(record.limit(), FIRST_LIMIT, "it may only have been slow");
        assert!(record.allowed());
        record.answered(Duration::from_millis(90));
        assert!(!record.failed(), "it has answered in between");
        assert!(record.failed());
        assert!(!record.allowed());
        record.paused = Instant::now().checked_sub(PAUSE);
        assert!(record.allowed());
        assert!(!record.failed(), "it starts anew");
    }

    #[test]
    fn a_command_is_for_all_items_and_asked_for_with_the_same_words() {
        let items = [r"C:\a b\1.txt", r"C:\a b\二.txt", r"\\server\share\3"];
        let asked = asked(CLASS, &items, true);
        let rows = ["SUB_START\tTool", "ITEM\t{A}\t7\t\tPack", "SUB_END"].map(str::to_owned);
        let (mut id, mut actions) = (1, HashMap::new());
        let entries = parse_wire_tree(&rows, &asked, &mut id, &mut actions);
        assert!(
            matches!(&entries[..], [ShellMenuEntry::Submenu { children, .. }] if children.len() == 1)
        );
        register_composite(u64::MAX, actions, Vec::new());
        let Some((SandboxAction::ExtHost { asked, cmd_offset }, _)) =
            take_invoke_action(u64::MAX, 1)
        else {
            panic!("a command of the extension");
        };
        assert_eq!(cmd_offset, 7);
        assert_eq!(*asked.items, items.map(PathBuf::from));

        let sent = encoded(&asked.items);
        let units: Vec<u16> = sent
            .as_chunks::<2>()
            .0
            .iter()
            .map(|unit| u16::from_le_bytes(*unit))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert_eq!(text, items.map(|item| format!("{item}\0")).concat());

        let words = |what: &str| -> Vec<String> {
            asked
                .helper(Path::new("x"), what)
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(words("--worker")[1..], words("--invoke=7")[1..]);
        assert_eq!(
            words("--worker"),
            [
                "--worker",
                &format!("--clsid={CLASS}"),
                "--key=*",
                "--extended"
            ]
        );
    }

    /// Windows' "Open with" came here without the verb of its last row, so the file window did
    /// not know it for the one it has its own of and showed it twice.
    #[test]
    fn a_row_keeps_its_verb_and_its_access_key() {
        fn told(entries: &[ShellMenuEntry]) -> Vec<String> {
            let mut out = Vec::new();
            for entry in entries {
                match entry {
                    ShellMenuEntry::Separator => out.push("-".to_owned()),
                    ShellMenuEntry::Item {
                        id,
                        verb,
                        label,
                        access,
                        ..
                    } => {
                        let key = access.map(|key| (key.key, key.at));
                        out.push(format!("{id} {label} {verb:?} {key:?}"));
                    }
                    ShellMenuEntry::Submenu {
                        label,
                        access,
                        children,
                        ..
                    } => {
                        let key = access.map(|key| (key.key, key.at));
                        out.push(format!("{label} {key:?}:"));
                        out.append(&mut told(children));
                    }
                }
            }
            out
        }
        let rows = [
            "SUB_START\t打开方式(&H)",
            "ITEM\t{A}\t0\t\t画图",
            "SEP",
            "ITEM\t{A}\t1\topenas\t选择其他应用(&C)",
            "SUB_END",
            "ITEM\t{A}\t2\tcopyaspath\t&Copy as path",
            "ITEM\t{A}\t3\t\t&",
            "SUB_START\tEmpty",
            "SUB_END",
        ]
        .map(str::to_owned);
        let asked = asked(CLASS, &["x"], false);
        let entries = parse_wire_tree(&rows, &asked, &mut 1, &mut HashMap::new());
        assert_eq!(
            told(&entries),
            [
                "打开方式 Some(('H', None)):",
                "1 画图 None None",
                "-",
                r#"2 选择其他应用 Some("openas") Some(('C', None))"#,
                r#"3 Copy as path Some("copyaspath") Some(('C', Some(0)))"#,
            ]
        );
    }

    #[test]
    fn a_command_that_fails_says_so_and_one_the_user_cancels_does_not() {
        assert!(matches!(outcome("DONE"), Some(Ok(()))));
        assert!(outcome("anything else").is_none());
        for cancelled in ["0x800704c7", "0x80004004", "0x80270000"] {
            let said = outcome(&format!("FAILED\trun\t{cancelled}"));
            assert!(matches!(said, Some(Ok(()))), "{cancelled}");
        }
        let Some(Err(PlatformError::Os(error))) = outcome("FAILED\titems\t0x80070002") else {
            panic!("an error of the system");
        };
        assert_eq!(error.code() as u32, 0x8007_0002);
    }

    /// Both used to be taken for success.
    #[test]
    fn a_helper_that_does_not_start_or_ends_without_a_word_is_an_error() {
        let asked = asked(CLASS, &[r"C:\Windows\notepad.exe"], false);
        let missing = run_row(Path::new(r"C:\Windows\no-such-helper.exe"), &asked, 0);
        assert!(matches!(missing, Err(PlatformError::Io(_))), "{missing:?}");
        // A program that knows nothing of all this.
        let system = std::env::var_os("SystemRoot").unwrap();
        let other = Path::new(&system).join(r"System32\where.exe");
        let silent = run_row(&other, &asked, 0);
        assert!(matches!(silent, Err(PlatformError::HostGone)), "{silent:?}");
        let fault = ask(&other, &asked, later(8_000), None).unwrap_err();
        assert!(matches!(fault, Fault::NeverReady), "{fault}");
    }

    /// The real helper, with Windows' own extension for .zip files. Runs no command that shows
    /// anything.
    #[test]
    #[ignore = "needs the built helper: cargo build -p rex-ext-host"]
    #[expect(
        clippy::print_stderr,
        reason = "a by-hand measurement prints what it found"
    )]
    fn the_built_helper_answers_for_all_items() {
        let exe = std::env::current_exe().unwrap();
        let host = exe
            .ancestors()
            .map(|dir| dir.join("rex-ext-host.exe"))
            .find(|host| host.is_file())
            .expect("cargo build -p rex-ext-host");
        let tmp = crate::windows::long_tempdir("arke-ext-host-");
        let empty_zip = [b"PK\x05\x06".as_slice(), &[0; 18]].concat();
        let zips: Vec<PathBuf> = (0..3_000)
            .map(|n| {
                let zip = tmp.path().join(format!("归档 {n}.zip"));
                std::fs::write(&zip, &empty_zip).unwrap();
                zip
            })
            .collect();
        let handler = MenuHandler {
            key: r"CompressedFolder".to_owned(),
            clsid: "{b8cdcb65-b1bf-4b42-9428-1dfdb7ee92af}".to_owned(),
            name: "zip".to_owned(),
            kind: HandlerKind::Extension,
            parent: None,
        };
        let one = Asked::new(&handler, &zips[..1].into(), false);
        let started = Instant::now();
        let rows = ask(&host, &one, later(8_000), None).unwrap();
        let alone = started.elapsed();
        assert!(rows.iter().any(|row| row.starts_with("ITEM\t")), "{rows:?}");
        // More than a pipe or a command line holds. Windows offers nothing for several.
        let all = Asked::new(&handler, &zips.into(), false);
        let started = Instant::now();
        let rows = ask(&host, &all, later(8_000), None).unwrap();
        eprintln!("one: {alone:?}; 3000: {:?}: {rows:?}", started.elapsed());
        // A row that isn't there: the extension refuses it, and that comes back.
        let refused = run_row(&host, &one, 77);
        assert!(matches!(refused, Err(PlatformError::Os(_))), "{refused:?}");
    }
}
