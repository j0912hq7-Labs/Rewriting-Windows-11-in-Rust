//! Arke-created shortcut receipts. A missing target alone is not consent to
//! remove anything. Only an exact newly-created object in this user's local
//! default folders can be moved, never deleted. Ambiguity preserves the file.
//! Each archive has its matching JSON receipt in LocalAppData\Arke\ShortcutHistory.
pub(super) mod local_file;
mod origin;
pub(super) mod program_events;

use local_file::{Account, Directory, FileId, Stamp, hash};
use origin::Origin;
use parking_lot::Mutex;
use s2c_app_catalog::InstalledApp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData,
    KF_FLAG_DEFAULT, SHGetKnownFolderPath,
};
use windows::core::GUID;

const PRODUCT: &str = "S2C.Arke.Shell.v1";
const GRACE: Duration = Duration::from_secs(4);

fn source_id() -> &'static str {
    env!("ARKE_COMMIT")
}

pub(super) fn known(id: &GUID) -> Option<PathBuf> {
    // SAFETY: caller selects a static folder GUID. The returned path is
    // copied before releasing the system allocation.
    let text = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: on success the returned UTF-16 path is NUL-terminated.
    let path = unsafe { text.to_string() }.ok();
    // SAFETY: release the matching allocation exactly once.
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    path.map(PathBuf::from)
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, Eq, PartialEq)]
pub(super) enum Slot {
    Desktop,
    Taskbar,
}

impl Slot {
    fn folder(self) -> Option<PathBuf> {
        let profile = known(&FOLDERID_Profile)?;
        match self {
            Self::Desktop => {
                let desk = known(&FOLDERID_Desktop)?;
                (desk == profile.join("Desktop")).then_some(desk)
            }
            Self::Taskbar => {
                let roaming = known(&FOLDERID_RoamingAppData)?;
                if roaming != profile.join(r"AppData\Roaming") {
                    return None;
                }
                Some(roaming.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"))
            }
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Receipt {
    product: String,
    created_by: String,
    shell_pid: u32,
    shell_build: String,
    source_id: String,
    slot: Slot,
    name: String,
    parent: FileId,
    output: Stamp,
    origin: Origin,
}

fn shortcut_leaf(name: &str) -> bool {
    local_file::leaf(name)
        && Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}

struct Store {
    dir: PathBuf,
    account: Account,
    _guard: Directory,
}
impl Store {
    fn open(create: bool) -> Option<Self> {
        let account = local_file::current_account().ok()?;
        let profile = known(&FOLDERID_Profile)?;
        let base = known(&FOLDERID_LocalAppData)?;
        if base != profile.join(r"AppData\Local") {
            return None;
        }
        let parent = base.join("Arke");
        let dir = parent.join("ShortcutHistory");
        let _base = Directory::open(&parent).ok()?;
        if create
            && matches!(fs::symlink_metadata(&dir),Err(e)if e.kind()==std::io::ErrorKind::NotFound)
        {
            fs::create_dir(&dir).ok()?;
        }
        let guard = Directory::open(&dir).ok()?;
        Some(Self {
            dir,
            account,
            _guard: guard,
        })
    }

    fn save(&self, receipt: &Receipt) -> Option<String> {
        let bytes = serde_json::to_vec(receipt).ok()?;
        if bytes.len() > 65536 {
            return None;
        }
        let id = hash(&bytes);
        let path = self.dir.join(format!("{id}.json"));
        let written = local_file::create(&path, &bytes, &self.account.files).ok()??;
        (written.sha256 == id).then_some(id)
    }

    fn load(&self, id: &str) -> Option<Receipt> {
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let path = self.dir.join(format!("{id}.json"));
        let fd = local_file::open(&path, false, 65536).ok()?;
        if local_file::owner(&fd).ok()? != self.account.files {
            return None;
        }
        let bytes = local_file::read(&fd).ok()?;
        if hash(&bytes) != id {
            return None;
        }
        let receipt: Receipt = serde_json::from_slice(&bytes).ok()?;
        (receipt.product == PRODUCT
            && receipt.created_by == self.account.user
            && receipt.output.same_owner(&self.account.files)
            && receipt.shell_pid != 0
            && receipt.shell_build == env!("S2C_WINDOWS_BUILD")
            && receipt.source_id == source_id()
            && shortcut_leaf(&receipt.name))
        .then_some(receipt)
    }
}

// A standalone file manager, an installer or a helper can never issue or
// retire a receipt. Unfrozen developer builds cannot issue one.
fn shell_ready() -> bool {
    let id = source_id();
    super::is_shell_owner()
        && !super::is_quitting()
        && !super::is_safe_mode()
        && super::installation::is_installed()
        && id.len() == 12
        && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// None leaves unowned and redirected entries with their existing behavior.
/// Once exclusive creation starts the caller must not retry through a second
/// writer. A failed receipt leaves a normal, permanently unmanaged shortcut.
pub(super) fn create(slot: Slot, source: &Path, path: &Path) -> Option<Result<(), String>> {
    if !shell_ready() {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let root = slot.folder()?;
    if !shortcut_leaf(name) || path.parent()? != root {
        return None;
    }
    let Some((origin, bytes)) = origin::capture(source) else {
        log::info!("s2c-shortcut: unmanaged slot={slot:?} reason=source-or-registration");
        return None;
    };
    let Some(store) = Store::open(true) else {
        log::warn!("s2c-shortcut: unmanaged slot={slot:?} reason=profile-or-token");
        return None;
    };
    let Ok(parent) = Directory::open(&root) else {
        log::info!("s2c-shortcut: unmanaged slot={slot:?} reason=folder");
        return None;
    };
    let dir = parent.identity().ok()?;
    let output = match local_file::create(path, &bytes, &store.account.files) {
        Err(error) => return Some(Err(format!("create shortcut: {error}"))),
        Ok(None) => {
            log::warn!("s2c-shortcut: {slot:?} identity unavailable, preserving");
            return Some(Ok(()));
        }
        Ok(Some(stamp)) => stamp,
    };
    let receipt = Receipt {
        product: PRODUCT.to_owned(),
        created_by: store.account.user.clone(),
        shell_pid: std::process::id(),
        shell_build: env!("S2C_WINDOWS_BUILD").into(),
        source_id: source_id().into(),
        slot,
        name: name.to_owned(),
        parent: dir,
        output,
        origin,
    };
    if let Some(id) = store.save(&receipt) {
        log::info!("s2c-shortcut: recorded slot={slot:?} receipt={id}");
    } else {
        log::warn!("s2c-shortcut: {slot:?} receipt unavailable, preserving");
    }
    Some(Ok(()))
}

#[derive(Default)]
struct Pending(HashMap<String, Instant>);
impl Pending {
    fn observe(&mut self, id: &str, previous: &Self, now: Instant) -> bool {
        let since = previous.0.get(id).copied().unwrap_or(now);
        self.0.insert(id.to_owned(), since);
        now.saturating_duration_since(since) >= GRACE
    }
}
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// Only the existing shell timer can ask for a second catalog snapshot.
/// A scan already in progress takes this map, so no waiting in the UI thread.
pub(super) fn confirmation_due() -> bool {
    PENDING.try_lock().is_some_and(|p| {
        p.as_ref()
            .is_some_and(|pending| pending.0.values().any(|since| since.elapsed() >= GRACE))
    })
}

fn unchanged(record: &Receipt, owner: &str) -> bool {
    let Some(folder) = record.slot.folder() else {
        return false;
    };
    let Ok(held) = Directory::open(&folder) else {
        return false;
    };
    if held.identity().ok().as_ref() != Some(&record.parent) {
        return false;
    }
    local_file::unchanged(&folder.join(&record.name), owner, &record.output)
}

fn retire(
    store: &Store,
    id: &str,
    record: &Receipt,
    packages: &HashMap<String, InstalledApp>,
    complete: bool,
    affected: &mut HashMap<PathBuf, FileId>,
) -> bool {
    let Some(folder) = record.slot.folder() else {
        return false;
    };
    let Ok(held) = Directory::open(&folder) else {
        return false;
    };
    if held.identity().ok().as_ref() != Some(&record.parent) {
        return false;
    }
    let path = folder.join(&record.name);
    let Ok(mut file) = local_file::checked(&path, &store.account.files, &record.output) else {
        return false;
    };
    // Verify the encoded target against the receipt while holding this
    // exact file. Repeat the independent install-state checks last.
    if !record.origin.matches(&mut file)
        || !record
            .origin
            .removed(&record.output.sha256, packages, complete)
    {
        return false;
    }
    let archive = store.dir.join(format!("{id}.lnk.saved"));
    match local_file::archive(&file, &archive) {
        Ok(()) => {
            affected.insert(folder, record.parent.clone());
            log::info!("s2c-shortcut: archived slot={:?} receipt={id}", record.slot);
            true
        }
        Err(error) => {
            log::warn!("s2c-shortcut: retained receipt={id} error={error}");
            false
        }
    }
}

/// The catalog has one serialized worker. A missing registration must be
/// confirmed in two independent scans separated by a grace interval. A
/// partial scan, busy record, account change or reinstallation resets it.
pub(super) fn reconcile(packages: &HashMap<String, InstalledApp>, complete: bool) -> bool {
    let previous = PENDING.lock().take().unwrap_or_default();
    if !complete || !shell_ready() {
        return false;
    }
    let Some(store) = Store::open(false) else {
        return false;
    };
    let Ok(paths) = fs::read_dir(&store.dir) else {
        return false;
    };
    let mut pending = Pending::default();
    let mut affected = HashMap::new();
    let mut changed = false;
    let mut refresh_desktop = false;
    for entry in paths.take(4096) {
        let Ok(entry) = entry else { continue };
        let raw = entry.file_name();
        let Some(id) = raw.to_str().and_then(|s| s.strip_suffix(".json")) else {
            continue;
        };
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let archive = store.dir.join(format!("{id}.lnk.saved"));
        if !matches!(fs::symlink_metadata(&archive),Err(e)if e.kind()==std::io::ErrorKind::NotFound)
        {
            continue;
        }
        let Some(record) = store.load(id) else {
            continue;
        };
        if !record
            .origin
            .removed(&record.output.sha256, packages, complete)
        {
            continue;
        }
        if !unchanged(&record, &store.account.files)
            || !pending.observe(id, &previous, Instant::now())
        {
            continue;
        }
        pending.0.remove(id);
        if retire(&store, id, &record, packages, complete, &mut affected) {
            changed = true;
            refresh_desktop |= record.slot == Slot::Desktop;
        }
    }
    *PENDING.lock() = (!pending.0.is_empty()).then_some(pending);
    // No receipt handles, store guards or state locks may span a Shell
    // notification. Announce only parents actually changed by this scan.
    drop(store);
    for (folder, id) in affected {
        let notified = program_events::notify_parent(&folder, &id);
        log::info!("s2c-shortcut: changed parent notified={notified}");
    }
    if refresh_desktop {
        super::desktop_shortcut::post_desktop_refresh();
    }
    changed
}

#[cfg(test)]
mod tests;
