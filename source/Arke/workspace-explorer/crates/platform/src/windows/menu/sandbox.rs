//! Out-of-process COM Shell Extension sandbox bridge (`rex-ext-host.exe`) for Arke.
//!
//! Ensures NO untrusted third-party `shellex\ContextMenuHandlers` COM DLL is ever loaded
//! in-process inside `explorer.exe`:
//! - Dual 16-CLSID + `HKLM`/`HKCU\...\Shell Extensions\Blocked` filtering.
//! - Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) with 500 ms hard timeout.
//! - Persistent per-CLSID 2-fault 0 ms circuit breaker (300 s quarantine).
//! - Full cascading submenu tree (`SUB_START`/`ITEM`/`SEP`/`SUB_END`, e.g. `7-Zip ▸`).
//! - Out-of-process command invocation (`rex-ext-host.exe --invoke`).

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, mpsc};
use std::time::{Duration, Instant};

use parking_lot::Mutex;

use crate::error::PlatformError;
use crate::types::{ShellMenu, ShellMenuEntry, tidy_separators};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXT_TIMEOUT_MS: u64 = 500;
const CIRCUIT_FAULT_THRESHOLD: u32 = 2;
const CIRCUIT_QUARANTINE_SECS: u64 = 300;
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
    fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
    fn CloseHandle(h: RawHandle) -> i32;
}

#[derive(Clone, Debug)]
pub(super) enum SandboxAction {
    /// Out-of-process COM extension invoke via `rex-ext-host.exe --invoke`.
    ExtHost {
        clsid: String,
        cmd_offset: u32,
        target: String,
    },
    /// Safe in-process verb / packaged / SendTo sub-session already created by `one::build`.
    SubSession { session: u64, cmd_id: u32 },
}

#[derive(Default)]
struct SandboxSession {
    actions: HashMap<u32, SandboxAction>,
    owned_sub_sessions: Vec<u64>,
}

#[derive(Default)]
struct CircuitBreaker {
    faults: HashMap<String, (u32, Option<Instant>)>,
}

impl CircuitBreaker {
    fn allow(&mut self, clsid: &str) -> bool {
        let key = clsid.to_ascii_lowercase();
        if let Some((count, opened_at)) = self.faults.get_mut(&key)
            && let Some(at) = *opened_at
        {
            if at.elapsed() < Duration::from_secs(CIRCUIT_QUARANTINE_SECS) {
                return false;
            }
            *count = 0;
            *opened_at = None;
        }
        true
    }

    fn record_success(&mut self, clsid: &str) {
        self.faults.remove(&clsid.to_ascii_lowercase());
    }

    fn record_fault(&mut self, clsid: &str) {
        let key = clsid.to_ascii_lowercase();
        let entry = self.faults.entry(key).or_insert((0, None));
        entry.0 = entry.0.saturating_add(1);
        if entry.0 >= CIRCUIT_FAULT_THRESHOLD {
            entry.1 = Some(Instant::now());
        }
    }
}

static BREAKER: LazyLock<Mutex<CircuitBreaker>> = LazyLock::new(|| Mutex::new(CircuitBreaker::default()));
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

/// Queries one COM shell extension CLSID out-of-process with 500 ms JobObject kill & 2-fault breaker.
/// Returns `Ok((entries, actions, elapsed_ms, fault_note))` — never crashes or stalls the host!
pub(super) fn query_clsid_raw(
    host: &Path,
    target: &str,
    clsid: &str,
    next_id: &mut u32,
    actions: &mut HashMap<u32, SandboxAction>,
    fault_mode: Option<&str>,
) -> (Vec<ShellMenuEntry>, u64, Option<&'static str>) {
    let started = Instant::now();
    if s2c_ipc_contract::is_builtin_blocked_clsid(clsid) {
        return (Vec::new(), 0, Some("blocked-clsid"));
    }
    if !BREAKER.lock().allow(clsid) {
        return (Vec::new(), 0, Some("circuit-open"));
    }

    let mut cmd = Command::new(host);
    cmd.arg("--worker")
        .arg(format!("--clsid={clsid}"))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(fm) = fault_mode {
        cmd.arg(format!("--fault={fm}"));
    }

    let Ok(mut child) = cmd.spawn() else {
        BREAKER.lock().record_fault(clsid);
        return (Vec::new(), started.elapsed().as_millis() as u64, Some("spawn-failed"));
    };

    // SAFETY: Win32 JobObject bound to child lifecycle, closed cleanly before return.
    let job = unsafe { CreateJobObjectW(null_mut(), null()) };
    if !job.is_null() {
        let mut info = JobExtendedLimitInfo::default();
        info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `job` is a valid JobObject handle and `info` is a stack-initialized `JobExtendedLimitInfo`.
        let _ = unsafe {
            SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&raw const info).cast(),
                size_of::<JobExtendedLimitInfo>() as u32,
            )
        };
        let child_handle: RawHandle = child.as_raw_handle().cast();
        // SAFETY: Both `job` and `child_handle` are valid live kernel handles owned by this scope.
        let _ = unsafe { AssignProcessToJobObject(job, child_handle) };
    }

    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{target}");
        let _ = stdin.flush();
    }

    let (tx, rx) = mpsc::sync_channel::<Result<Vec<String>, &'static str>>(1);
    if let Some(stdout) = child.stdout.take() {
        let _ = std::thread::Builder::new()
            .name("arke-sandbox-rx".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                let mut lines = Vec::new();
                let mut saw_end = false;
                for line in reader.lines().map_while(Result::ok) {
                    if line == "END" {
                        saw_end = true;
                        break;
                    }
                    lines.push(line);
                }
                let _ = tx.send(if saw_end { Ok(lines) } else { Err("worker-crashed") });
            });
    }

    let outcome = rx.recv_timeout(Duration::from_millis(EXT_TIMEOUT_MS));
    let elapsed_ms = started.elapsed().as_millis() as u64;
    let (entries, fault) = match outcome {
        Ok(Ok(lines)) => {
            BREAKER.lock().record_success(clsid);
            (parse_wire_tree(&lines, target, next_id, actions), None)
        }
        Ok(Err(reason)) => {
            BREAKER.lock().record_fault(clsid);
            (Vec::new(), Some(reason))
        }
        Err(_) => {
            if !job.is_null() {
                // SAFETY: terminates entire hanging COM worker tree immediately at 500 ms.
                unsafe {
                    let _ = TerminateJobObject(job, 1);
                }
            }
            let _ = child.kill();
            BREAKER.lock().record_fault(clsid);
            (Vec::new(), Some("timeout-500ms-killed"))
        }
    };
    let _ = child.wait();
    if !job.is_null() {
        // SAFETY: valid job handle created above.
        unsafe {
            let _ = CloseHandle(job);
        }
    }
    (entries, elapsed_ms, fault)
}

fn parse_wire_tree(
    lines: &[String],
    target: &str,
    next_id: &mut u32,
    actions: &mut HashMap<u32, SandboxAction>,
) -> Vec<ShellMenuEntry> {
    let mut stack: Vec<(Option<String>, Vec<ShellMenuEntry>)> = vec![(None, Vec::new())];
    for line in lines {
        if line == "SEP" {
            if let Some((_, cur)) = stack.last_mut() {
                cur.push(ShellMenuEntry::Separator);
            }
            continue;
        }
        if let Some(sub_label) = line.strip_prefix("SUB_START\t") {
            let label = sub_label.trim();
            if !label.is_empty() {
                stack.push((Some(label.to_owned()), Vec::new()));
            }
            continue;
        }
        if line == "SUB_END" {
            if stack.len() > 1
                && let Some((Some(label), children)) = stack.pop()
            {
                let children = tidy_separators(children);
                if !children.is_empty()
                    && let Some((_, parent)) = stack.last_mut()
                {
                    parent.push(ShellMenuEntry::Submenu {
                        label,
                        access: None,
                        enabled: true,
                        icon: None,
                        children,
                        lazy: None,
                    });
                }
            }
            continue;
        }
        let mut parts = line.splitn(4, '\t');
        if parts.next() == Some("ITEM")
            && let (Some(clsid), Some(offset_str), Some(label)) =
                (parts.next(), parts.next(), parts.next())
            && let Ok(cmd_offset) = offset_str.parse::<u32>()
            && !label.trim().is_empty()
        {
            let id = *next_id;
            *next_id = next_id.saturating_add(1);
            actions.insert(
                id,
                SandboxAction::ExtHost {
                    clsid: clsid.to_owned(),
                    cmd_offset,
                    target: target.to_owned(),
                },
            );
            if let Some((_, cur)) = stack.last_mut() {
                cur.push(ShellMenuEntry::Item {
                    id,
                    verb: None,
                    label: label.trim().to_owned(),
                    access: None,
                    enabled: true,
                    checked: false,
                    default: false,
                    icon: None,
                });
            }
        }
    }
    while stack.len() > 1 {
        if let Some((Some(label), children)) = stack.pop() {
            let children = tidy_separators(children);
            if !children.is_empty()
                && let Some((_, parent)) = stack.last_mut()
            {
                parent.push(ShellMenuEntry::Submenu {
                    label,
                    access: None,
                    enabled: true,
                    icon: None,
                    children,
                    lazy: None,
                });
            }
        }
    }
    tidy_separators(stack.pop().map_or_else(Vec::new, |(_, v)| v))
}

/// Queries a single third-party `HandlerKind::Extension` out-of-process and stores its session.
pub(super) fn query_single_extension(
    paths: &[PathBuf],
    clsid: &str,
    session_id: u64,
) -> Option<Result<ShellMenu, PlatformError>> {
    let host = host_exe()?;
    let target = paths.first()?.to_string_lossy().into_owned();
    let mut next_id = 1u32;
    let mut actions = HashMap::new();
    let (entries, _ms, _fault) = query_clsid_raw(&host, &target, clsid, &mut next_id, &mut actions, None);
    if !actions.is_empty() {
        SESSIONS.lock().insert(
            session_id,
            SandboxSession {
                actions,
                owned_sub_sessions: Vec::new(),
            },
        );
    }
    Some(Ok(ShellMenu {
        session: session_id,
        entries,
        partial: false,
        filling: Vec::new(),
    }))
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
    let sess = SESSIONS.lock().remove(&session)?;
    let action = sess.actions.get(&id).cloned()?;
    Some((action, sess.owned_sub_sessions))
}

/// Spawns `rex-ext-host.exe --invoke <clsid> <cmd_offset> <target>` out-of-process.
pub(super) fn invoke_ext_host(clsid: &str, cmd_offset: u32, target: &str) -> Result<(), PlatformError> {
    let host = host_exe().ok_or(PlatformError::MenuThreadGone)?;
    let _ = Command::new(host)
        .arg("--invoke")
        .arg(clsid)
        .arg(cmd_offset.to_string())
        .arg(target)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    Ok(())
}

/// Releases a sandboxed session (returns owned `one::build` sub-sessions to also release).
pub(super) fn release(session: u64) -> Option<Vec<u64>> {
    SESSIONS.lock().remove(&session).map(|s| s.owned_sub_sessions)
}

/// Live diagnostic test callable from `explorer.exe --s2c-test-menu <path>` to verify Arke's
/// REAL integrated sandbox pipeline (hang kill @ 500ms, 2-fault 0ms breaker, blocked CLSIDs).
pub fn selftest_integrated_sandbox(target: &Path) -> String {
    let Some(host) = host_exe() else {
        return "ARKE_SANDBOX_INTEGRATED host_found=false".to_owned();
    };
    let target_str = target.to_string_lossy().into_owned();
    let mut next_id = 1u32;
    let mut actions = HashMap::new();

    // 1. 10s hang killed by Arke's integrated JobObject at ~500 ms
    let (_, hang_ms, hang_fault) = query_clsid_raw(
        &host,
        &target_str,
        "{11111111-2222-3333-4444-555555555555}",
        &mut next_id,
        &mut actions,
        Some("hang"),
    );
    // 2. 2nd fault + 3rd call 0ms circuit-open!
    let (_, _, c2_fault) = query_clsid_raw(
        &host,
        &target_str,
        "{11111111-2222-3333-4444-555555555555}",
        &mut next_id,
        &mut actions,
        Some("crash"),
    );
    let (_, c3_ms, c3_fault) = query_clsid_raw(
        &host,
        &target_str,
        "{11111111-2222-3333-4444-555555555555}",
        &mut next_id,
        &mut actions,
        Some("hang"),
    );
    // 3. Blocked CLSID rejected at 0ms
    let (_, blk_ms, blk_fault) = query_clsid_raw(
        &host,
        &target_str,
        "{CB3B0003-8088-4EDE-8769-8B354AB2FF8C}",
        &mut next_id,
        &mut actions,
        None,
    );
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
        "ARKE_SANDBOX_INTEGRATED host_found=true hang_ms={hang_ms} hang_fault={hang_fault:?} c2_fault={c2_fault:?} breaker_3rd_ms={c3_ms} breaker_3rd_fault={c3_fault:?} blocked_ms={blk_ms} blocked_fault={blk_fault:?} real_menu_ok={menu_ok} real_menu_entries={menu_count} sample=[{menu_labels}]"
    )
}
