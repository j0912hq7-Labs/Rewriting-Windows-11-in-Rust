//! Two bounded request queues. Classic sources arrive separately on the
//! installed desktop. No COM or worker waits on the desktop UI thread.
mod sources;
use super::{HWND, ShellMenu, ffi, owns_window};
use crate::shell::rows::{desktop::Row, is_blocked, next_request, without_blocked};
use crate::shell::{MenuHandler, kind_matches};
use arke_platform::windows::{menu_parts, packaged};
use std::path::PathBuf;
use std::sync::{
    Arc, LazyLock,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, SyncSender},
};

pub(in crate::s2c_shell) const READY: u32 = ffi::WM_APP + 0x2d1;

pub(super) fn filtered(mut menu: ShellMenu) -> ShellMenu {
    let blocked = menu_parts::blocked_extensions();
    menu.entries = without_blocked(menu.entries, &blocked);
    menu
}

struct Lease {
    session: Option<u64>,
    entries: Vec<super::ShellMenuEntry>,
    packaged: bool,
    order: usize,
    partial: bool,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(id) = self.session.take() {
            crate::shell_host::release(id);
        }
    }
}

enum Reply {
    Menu(Lease),
    Finished { ok: bool },
}

enum Provider {
    Classic(usize),
    Packaged,
}

struct Task {
    owner: usize,
    key: u64,
    paths: Arc<[PathBuf]>,
    sender: SyncSender<Reply>,
    alive: Arc<AtomicBool>,
}

impl Task {
    fn current(&self) -> bool {
        self.alive.load(Ordering::Acquire) && owns_window(self.owner)
    }

    fn emit(&self, reply: Reply) -> bool {
        if !self.current() || self.sender.send(reply).is_err() {
            return false;
        }
        // SAFETY: the two integers are a private message and a cookie. No
        // pointer or file command crosses this boundary.
        unsafe { ffi::PostMessageW(self.owner as HWND, READY, self.key as usize, 0) != 0 }
    }

    fn send_menu(&self, menu: ShellMenu, source: Provider) -> bool {
        let (packaged, order) = match source {
            Provider::Classic(index) => (false, index),
            Provider::Packaged => (true, 0),
        };
        let data = filtered(menu);
        let count = data.entries.len();
        let lease = Lease {
            session: Some(data.session),
            entries: data.entries,
            packaged,
            order,
            partial: data.partial,
        };
        log::info!(
            "s2c-context: read request={} session={} packaged={packaged} rows={count} partial={} source={order}",
            self.key,
            data.session,
            data.partial
        );
        if count == 0 {
            return true;
        }
        self.emit(Reply::Menu(lease))
    }

    fn classic(&self) -> bool {
        if !self.current() || !crate::shell_host::isolated() {
            return false;
        }
        match crate::shell_host::query(&self.paths, false, true) {
            Ok(menu) => self.send_menu(menu, Provider::Classic(0)),
            Err(_) => false,
        }
    }

    fn packages(&self) -> bool {
        if !self.current() || !crate::shell_host::isolated() {
            return false;
        }
        let Some(kind) = menu_parts::item_kind(&self.paths, false) else {
            return true;
        };
        let blocked = menu_parts::blocked_extensions();
        let mut ok = true;
        let mut seen = std::collections::HashSet::new();
        for (class, kinds) in packaged::commands_kept().iter() {
            if !self.current() {
                return false;
            }
            if !kind_matches(kinds, &kind)
                || is_blocked(class, &blocked)
                || !seen.insert(class.to_ascii_lowercase())
            {
                continue;
            }
            let handler = MenuHandler::command(class);
            match crate::shell_host::query_handler(&self.paths, false, true, &handler, self.key) {
                Ok((menu, _)) => {
                    if !self.send_menu(menu, Provider::Packaged) {
                        return false;
                    }
                }
                Err(_) => ok = false,
            }
        }
        ok
    }
}

fn spawn(name: &str, read: fn(&Task) -> bool) -> Option<SyncSender<Task>> {
    let (tx, rx) = mpsc::sync_channel::<Task>(1);
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            while let Ok(task) = rx.recv() {
                if !task.current() {
                    continue;
                }
                let ok = read(&task);
                task.emit(Reply::Finished { ok });
            }
        })
        .ok()?;
    Some(tx)
}

static CLASSIC: LazyLock<Option<SyncSender<Task>>> =
    LazyLock::new(|| spawn("s2c-classic-menu", Task::classic));
static PACKAGED: LazyLock<Option<SyncSender<Task>>> =
    LazyLock::new(|| spawn("s2c-packaged-menu", Task::packages));

struct Expansion {
    parent: Lease,
    target: Task,
    index: u32,
}

fn spawn_expansion() -> Option<SyncSender<Expansion>> {
    let (tx, rx) = mpsc::sync_channel::<Expansion>(1);
    std::thread::Builder::new()
        .name("s2c-submenu".into())
        .spawn(move || {
            while let Ok(Expansion {
                mut parent,
                target,
                index,
            }) = rx.recv()
            {
                if !target.current() {
                    continue;
                }
                let Some(session) = parent.session else {
                    continue;
                };
                let mut ok = false;
                if crate::shell_host::isolated()
                    && let Ok(rows) = crate::shell_host::fill_submenu(session, index)
                {
                    parent.entries = without_blocked(rows, &menu_parts::blocked_extensions());
                    ok = target.emit(Reply::Menu(parent));
                }
                target.emit(Reply::Finished { ok });
            }
        })
        .ok()?;
    Some(tx)
}

static EXPANSIONS: LazyLock<Option<SyncSender<Expansion>>> = LazyLock::new(spawn_expansion);

pub(in crate::s2c_shell) struct Reader {
    id: u64,
    alive: Arc<AtomicBool>,
    receiver: Receiver<Reply>,
    leases: Vec<Lease>,
    waiting: usize,
    partial: bool,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        // Drop also drains the receiver. Every unclaimed Lease releases its
        // own session, including a reply sent between the last poll and here.
    }
}

impl Reader {
    /// Takes an existing session, never reconstructs a command by its name.
    /// An unavailable worker or full queue automatically releases the lease.
    pub(in crate::s2c_shell) fn expand(owner: HWND, session: u64, index: u32) -> Option<Self> {
        let parent = Lease {
            session: Some(session),
            entries: Vec::new(),
            packaged: false,
            order: 0,
            partial: false,
        };
        let (sender, receiver) = mpsc::sync_channel(2);
        let alive = Arc::new(AtomicBool::new(true));
        let id = next_request();
        let target = Task {
            owner: owner as usize,
            key: id,
            paths: Arc::from([]),
            sender,
            alive: Arc::clone(&alive),
        };
        EXPANSIONS
            .as_ref()?
            .try_send(Expansion {
                parent,
                target,
                index,
            })
            .ok()?;
        Some(Self {
            id,
            alive,
            receiver,
            leases: Vec::new(),
            waiting: 1,
            partial: false,
        })
    }

    pub(in crate::s2c_shell) fn new(owner: HWND, paths: Vec<PathBuf>) -> Option<Self> {
        if owner.is_null() || paths.is_empty() || !crate::shell_host::isolated() {
            return None;
        }
        let id = next_request();
        let alive = Arc::new(AtomicBool::new(true));
        let (sender, receiver) = mpsc::sync_channel(8);
        let paths: Arc<[PathBuf]> = paths.into();
        let task = || Task {
            owner: owner as usize,
            key: id,
            paths: Arc::clone(&paths),
            sender: sender.clone(),
            alive: Arc::clone(&alive),
        };
        let classic = if super::super::installation::native_desktop() {
            sources::submit(task())
        } else {
            CLASSIC
                .as_ref()
                .is_some_and(|tx| tx.try_send(task()).is_ok())
        };
        let packaged = PACKAGED
            .as_ref()
            .is_some_and(|tx| tx.try_send(task()).is_ok());
        let waiting = usize::from(classic) + usize::from(packaged);
        if waiting == 0 {
            return None;
        }
        Some(Self {
            id,
            alive,
            receiver,
            leases: Vec::new(),
            waiting,
            partial: waiting < 2,
        })
    }

    pub(in crate::s2c_shell) fn key(&self) -> usize {
        self.id as usize
    }

    pub(in crate::s2c_shell) fn poll(&mut self) -> bool {
        // One wake can consume at most the channel capacity, avoiding an
        // unbounded UI turn even when many packages respond simultaneously.
        for reply in self.receiver.try_iter().take(8) {
            match reply {
                Reply::Menu(lease) => {
                    self.partial |= lease.partial;
                    self.leases.push(lease);
                }
                Reply::Finished { ok } => {
                    self.waiting = self.waiting.saturating_sub(1);
                    self.partial |= !ok;
                }
            }
        }
        self.waiting == 0
    }

    pub(in crate::s2c_shell) fn incomplete(&self) -> bool {
        self.waiting != 0 || self.partial
    }

    pub(in crate::s2c_shell) fn rows(&mut self) -> Vec<Row> {
        let mut rows = Vec::new();
        // A provider that finished first must not win a duplicate caption
        // merely because its reply raced the other readers.
        self.leases.sort_by_key(|b| (b.packaged, b.order));
        for extra in [false, true] {
            for batch in self.leases.iter_mut().filter(|b| b.packaged == extra) {
                if let Some(id) = batch.session {
                    rows.extend(batch.entries.drain(..).map(|row| (id, row)));
                }
            }
        }
        rows
    }

    /// Transfer exactly one session to the ordered file command worker.
    pub(in crate::s2c_shell) fn take(&mut self, session: u64) -> bool {
        self.leases
            .iter_mut()
            .find(|lease| lease.session == Some(session))
            .and_then(|lease| lease.session.take())
            .is_some()
    }
}
