//! R3 (cannot pin to taskbar): pinned taskbar items stored as `.lnk` files in
//! `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar` (same place stock
//! Windows uses), rendered by taskbar.rs.
//! OWNER: taskbar team. API CONTRACT (other teams call these; keep signatures stable):
//!   - `is_pinnable(path) -> bool`
//!   - `is_pinned(path) -> bool`
//!   - `pin_to_taskbar(path) -> Result<(), String>` (also notifies Shell_TrayWnd to repaint)
//!   - `unpin_from_taskbar(path) -> Result<(), String>`
//!
//! Layout on disk (Win7 compatible):
//! - every pin is one `.lnk` in [`pins_dir`] (pinning an `.exe`/`.msc`/`.bat`/… creates a
//!   shortcut, pinning a `.lnk` copies it);
//! - the button order is persisted as `|`-separated file names in
//!   `HKCU\Software\S2C\Taskbar\PinOrder` (files missing from the list are appended by name).
//!
//! Every change posts [`WM_S2C_TASKBAR_PINS_CHANGED`] to `Shell_TrayWnd`, so pins made from the
//! Start menu, the fallback explorer, Arke or any other process show up instantly.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use parking_lot::Mutex;

use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR};

use super::ffi::{
    FindWindowW, HKEY_CURRENT_USER, PostMessageW, expand_env_strings, reg_read_string,
    reg_write_string, wide,
};

/// `WM_APP + 0x262`: posted to `Shell_TrayWnd` whenever the pinned set or order changed.
pub const WM_S2C_TASKBAR_PINS_CHANGED: u32 = 0x8000 + 0x262;

const PIN_ORDER_SUBKEY: &str = r"Software\S2C\Taskbar";
const PIN_ORDER_VALUE: &str = "PinOrder";

/// Extensions that may be pinned (a new `.lnk` is created for everything but `.lnk`).
const PINNABLE_EXTS: [&str; 7] = ["exe", "lnk", "url", "msc", "cpl", "bat", "cmd"];
/// Extensions offered "Run as administrator".
const RUNAS_EXTS: [&str; 7] = ["exe", "lnk", "cmd", "bat", "ps1", "msi", "msc"];

/// `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar`.
pub fn pins_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(
        || {
            let prof = std::env::var("USERPROFILE")
                .unwrap_or_else(|_| r"C:\Users\Administrator".into());
            PathBuf::from(prof).join(r"AppData\Roaming")
        },
        PathBuf::from,
    );
    base.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

fn ext_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

/// Canonical comparison key of a file system path: env-expanded, verbatim prefix and quotes
/// stripped, `/` → `\`, lowercase. Used to match pins with running process images.
pub fn normalize_key(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim().trim_matches('"');
    let expanded = if trimmed.contains('%') {
        expand_env_strings(trimmed)
    } else {
        trimmed.to_owned()
    };
    let mut s = expanded.replace('/', "\\");
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        s = format!(r"\\{rest}");
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        s = rest.to_owned();
    }
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s.to_lowercase()
}

// ───────────────────────────── Shell links (COM) ─────────────────────────────

/// What a `.lnk` points to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutInfo {
    pub target: Option<PathBuf>,
    pub args: String,
    pub workdir: Option<PathBuf>,
}

pub(super) struct ComGuard(bool);

impl ComGuard {
    pub(super) fn init() -> Self {
        // SAFETY: plain COM apartment init for this thread; balanced in Drop when it succeeded.
        // RPC_E_CHANGED_MODE (thread already MTA) is fine: ShellLink is free-threaded ("Both").
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx in `init`.
            unsafe { CoUninitialize() };
        }
    }
}

fn buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Reads a `.lnk` (no `Resolve`, so no UI and no network search).
pub fn resolve_shortcut(lnk: &Path) -> Option<ShortcutInfo> {
    // Older shell-generated virtual links can outlive their package. Read
    // their exact, bounded AppsFolder identity before asking COM to bind it.
    if let Some(target)=super::package_link::read(lnk) {
        return Some(ShortcutInfo {target:Some(PathBuf::from(target)),..Default::default()});
    }
    let _com = ComGuard::init();
    // SAFETY: COM is initialized on this thread; ShellLink is a built-in in-proc server.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let file: IPersistFile = link.cast().ok()?;
    let w = wide(&lnk.to_string_lossy());
    // SAFETY: `w` is NUL-terminated and outlives the call.
    unsafe { file.Load(PCWSTR(w.as_ptr()), STGM_READ) }.ok()?;
    let mut buf = vec![0u16; 1024];
    let mut fd = WIN32_FIND_DATAW::default();
    // SAFETY: valid link object; `buf` / `fd` are valid for the call.
    let target = if unsafe { link.GetPath(&mut buf, &raw mut fd, 0) }.is_ok() {
        let t = buf_to_string(&buf);
        let t = t.trim().trim_matches('"');
        (!t.is_empty()).then(|| PathBuf::from(expand_env_strings(t)))
    } else {
        None
    };
    let mut abuf = vec![0u16; 2048];
    // SAFETY: valid link object; `abuf` is valid for the call.
    let args = if unsafe { link.GetArguments(&mut abuf) }.is_ok() {
        buf_to_string(&abuf).trim().to_owned()
    } else {
        String::new()
    };
    let mut dbuf = vec![0u16; 1024];
    // SAFETY: valid link object; `dbuf` is valid for the call.
    let workdir = if unsafe { link.GetWorkingDirectory(&mut dbuf) }.is_ok() {
        let d = buf_to_string(&dbuf);
        let d = d.trim();
        (!d.is_empty()).then(|| PathBuf::from(expand_env_strings(d)))
    } else {
        None
    };
    let mut args = args;
    let mut target = super::activation::virtual_link(&link, target.is_none()).or(target);
    if let Some(real) = target.as_deref().and_then(|p| super::activation::shortcut_target(p, &args)) {
        target = Some(real);
        args.clear();
    }
    Some(ShortcutInfo { target, args, workdir })
}

/// Creates `lnk` pointing at `target` (working directory = target's folder).
pub fn create_shortcut(lnk: &Path, target: &Path, args: &str) -> Result<(), String> {
    let _com = ComGuard::init();
    // SAFETY: COM is initialized on this thread; ShellLink is a built-in in-proc server.
    let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| format!("CoCreateInstance(ShellLink): {e}"))?;
    let package = super::activation::package_id(target).is_some();
    if package && super::activation::set_package_item(&link, &target.to_string_lossy()).is_ok() {
        let file: IPersistFile = link.cast().map_err(|e| format!("IPersistFile: {e}"))?;
        let lw = wide(&lnk.to_string_lossy());
        // SAFETY: a validated, NUL-terminated local .lnk path.
        unsafe { file.Save(PCWSTR(lw.as_ptr()), true) }.map_err(|e| format!("Save package link: {e}"))?;
        if resolves_to_package(lnk,target) { return Ok(()); }
        log::warn!("s2c-pin: failed PIDL identity roundtrip, trying canonical AppsFolder arguments");
    }
    // Images without the AppsFolder namespace still retain the exact AUMID.
    // The installed shell receives a single validated shell:AppsFolder argument.
    let package_text = target.to_string_lossy();
    let explorer;
    let (target, args) = if package {
        let system = super::session::system_directory().map_err(|e| e.to_string())?;
        explorer = super::installation::shell_at(Path::new(&system).parent().ok_or("no Windows directory")?);
        (explorer.as_path(), package_text.as_ref())
    } else {
        (target, args)
    };
    let tw = wide(&target.to_string_lossy());
    // SAFETY: `tw` is NUL-terminated and outlives the call.
    unsafe { link.SetPath(PCWSTR(tw.as_ptr())) }.map_err(|e| format!("SetPath: {e}"))?;
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        let dw = wide(&parent.to_string_lossy());
        // SAFETY: `dw` is NUL-terminated and outlives the call.
        let _ = unsafe { link.SetWorkingDirectory(PCWSTR(dw.as_ptr())) };
    }
    if !args.is_empty() {
        let aw = wide(args);
        // SAFETY: `aw` is NUL-terminated and outlives the call.
        unsafe { link.SetArguments(PCWSTR(aw.as_ptr())) }.map_err(|e| format!("SetArguments: {e}"))?;
    }
    let file: IPersistFile = link.cast().map_err(|e| format!("IPersistFile: {e}"))?;
    let lw = wide(&lnk.to_string_lossy());
    // SAFETY: `lw` is NUL-terminated and outlives the call.
    unsafe { file.Save(PCWSTR(lw.as_ptr()), true) }.map_err(|e| format!("IPersistFile::Save: {e}"))?;
    if package && !resolves_to_package(lnk,Path::new(package_text.as_ref())) {
        return Err("shortcut does not retain the package AUMID".to_string());
    }
    Ok(())
}

fn resolves_to_package(link:&Path,expected:&Path)->bool {
    resolve_shortcut(link).is_some_and(|info| info.args.is_empty() && info.target
        .as_deref().is_some_and(|actual| normalize_key(actual)==normalize_key(expected)))
}

// ───────────────────────────── Resolution cache ─────────────────────────────

/// Resolved shortcuts keyed by lowercase `.lnk` path, invalidated by the file's mtime.
type LnkCacheMap = HashMap<String, (Option<SystemTime>, ShortcutInfo)>;
static LNK_CACHE: Mutex<Option<LnkCacheMap>> = Mutex::new(None);

fn resolve_cached(lnk: &Path, mtime: Option<SystemTime>) -> ShortcutInfo {
    let key = lnk.to_string_lossy().to_lowercase();
    let hit = mtime.and_then(|m| {
        let guard = LNK_CACHE.lock();
        guard
            .as_ref()
            .and_then(|map| map.get(&key))
            .filter(|(t, _)| *t == Some(m))
            .map(|(_, info)| info.clone())
    });
    if let Some(info) = hit {
        return info;
    }
    let info = resolve_shortcut(lnk).unwrap_or_default();
    let mut guard = LNK_CACHE.lock();
    let map = guard.get_or_insert_with(HashMap::new);
    if map.len() > 512 {
        map.clear();
    }
    map.insert(key, (mtime, info.clone()));
    drop(guard);
    info
}

// ───────────────────────────── Pin store ─────────────────────────────

enum OrderBackend {
    Registry,
    File(PathBuf),
}

/// One pinned shortcut, in button order.
#[derive(Clone, Debug)]
pub struct PinEntry {
    /// Full path of the `.lnk` in the pins folder.
    pub lnk: PathBuf,
    /// File name of the `.lnk` (order key).
    pub name: String,
    /// Display title (shortcut file stem).
    pub title: String,
    pub info: ShortcutInfo,
    /// [`normalize_key`] of the shortcut target (empty when it has no file system target).
    pub target_key: String,
}

/// Pin folder + persisted order. [`PinStore::user`] is the real one; tests use a temp dir.
pub struct PinStore {
    dir: PathBuf,
    order: OrderBackend,
}

/// Pure ordering: saved names first (case-insensitive, existing only), then the rest by name.
pub fn apply_order(mut files: Vec<String>, saved: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(files.len());
    for s in saved {
        if let Some(pos) = files.iter().position(|f| f.eq_ignore_ascii_case(s)) {
            out.push(files.remove(pos));
        }
    }
    files.sort_by_key(|a| a.to_lowercase());
    out.extend(files);
    out
}

fn parse_order(raw: &str) -> Vec<String> {
    raw.split(['|', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

impl PinStore {
    /// The signed-in user's real pin folder, order in `HKCU\Software\S2C\Taskbar\PinOrder`.
    pub fn user() -> Self {
        Self { dir: pins_dir(), order: OrderBackend::Registry }
    }

    /// A store rooted at `dir`, order kept in the text file `order_file` (tests).
    pub fn with_dir(dir: PathBuf, order_file: PathBuf) -> Self {
        Self { dir, order: OrderBackend::File(order_file) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn read_order(&self) -> Vec<String> {
        match &self.order {
            OrderBackend::Registry => reg_read_string(HKEY_CURRENT_USER, PIN_ORDER_SUBKEY, PIN_ORDER_VALUE)
                .map(|s| parse_order(&s))
                .unwrap_or_default(),
            OrderBackend::File(p) => std::fs::read_to_string(p).map(|s| parse_order(&s)).unwrap_or_default(),
        }
    }

    fn write_order(&self, names: &[String]) -> bool {
        let joined = names.join("|");
        match &self.order {
            OrderBackend::Registry => reg_write_string(HKEY_CURRENT_USER, PIN_ORDER_SUBKEY, PIN_ORDER_VALUE, &joined),
            OrderBackend::File(p) => std::fs::write(p, joined).is_ok(),
        }
    }

    /// `.lnk` file names + mtimes currently in the folder (unordered).
    fn raw_files(&self) -> Vec<(String, Option<SystemTime>)> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        rd.flatten()
            .filter_map(|e| {
                let p = e.path();
                if ext_lower(&p) != "lnk" {
                    return None;
                }
                let md = e.metadata().ok()?;
                if md.is_dir() {
                    return None;
                }
                Some((e.file_name().to_string_lossy().into_owned(), md.modified().ok()))
            })
            .collect()
    }

    /// Ordered pin file names.
    pub fn names(&self) -> Vec<String> {
        let files: Vec<String> = self.raw_files().into_iter().map(|(n, _)| n).collect();
        apply_order(files, &self.read_order())
    }

    /// Ordered pins with resolved targets (cached by mtime; COM only for new/changed links).
    pub fn entries(&self) -> Vec<PinEntry> {
        let raw = self.raw_files();
        let mtimes: HashMap<String, Option<SystemTime>> =
            raw.iter().map(|(n, t)| (n.to_lowercase(), *t)).collect();
        let ordered = apply_order(raw.into_iter().map(|(n, _)| n).collect(), &self.read_order());
        ordered
            .into_iter()
            .map(|name| {
                let lnk = self.dir.join(&name);
                let mtime = mtimes.get(&name.to_lowercase()).copied().flatten();
                let info = resolve_cached(&lnk, mtime);
                let target_key = info.target.as_deref().map(normalize_key).unwrap_or_default();
                let title = Path::new(&name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone());
                PinEntry { lnk, name, title, info, target_key }
            })
            .collect()
    }

    /// Whether `path` lies directly in the pin folder.
    fn is_in_dir(&self, path: &Path) -> bool {
        path.parent()
            .is_some_and(|p| normalize_key(p) == normalize_key(&self.dir))
    }

    /// Keep arguments case-sensitive. Different launch profiles of the same
    /// executable must be independently pinnable and removable.
    fn identity(path: &Path) -> (String, String, Option<String>) {
        if ext_lower(path) == "lnk" {
            let info = resolve_shortcut(path).unwrap_or_default();
            match info.target {
                Some(t) => (normalize_key(&t), info.args, None),
                None => (
                    String::new(),
                    String::new(),
                    path.file_name().map(|n| n.to_string_lossy().to_lowercase()),
                ),
            }
        } else {
            (normalize_key(path), String::new(), None)
        }
    }

    /// Pins that represent `path` (the `.lnk` itself, or any pin with the same target).
    pub fn find(&self, path: &Path) -> Vec<PathBuf> {
        let entries = self.entries();
        if self.is_in_dir(path) {
            let key = normalize_key(path);
            // Several old pins can point at the same packaged app. Its
            // single visible button represents the exact AUMID, not its name.
            let package_key=entries.iter().find(|entry|normalize_key(&entry.lnk)==key)
                .filter(|entry|entry.info.target.as_deref().and_then(super::activation::package_id).is_some())
                .map(|entry|entry.target_key.clone());
            return entries
                .into_iter()
                .filter(|e| normalize_key(&e.lnk) == key || package_key.as_ref()==Some(&e.target_key))
                .map(|e| e.lnk)
                .collect();
        }
        let (key, args, name) = Self::identity(path);
        entries
            .into_iter()
            .filter(|e| {
                (!key.is_empty() && e.target_key == key && e.info.args == args)
                    || name.as_deref().is_some_and(|n| e.name.to_lowercase() == n)
            })
            .map(|e| e.lnk)
            .collect()
    }

    pub fn is_pinned(&self, path: &Path) -> bool {
        !self.find(path).is_empty()
    }

    fn unique_name(&self, stem: &str) -> PathBuf {
        let clean: String = stem
            .chars()
            .map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
            .collect();
        let clean = if clean.trim().is_empty() { "App".to_owned() } else { clean.trim().to_owned() };
        let mut cand = self.dir.join(format!("{clean}.lnk"));
        let mut n = 2;
        while cand.exists() && n < 1000 {
            cand = self.dir.join(format!("{clean} ({n}).lnk"));
            n += 1;
        }
        cand
    }

    fn append_to_order(&self, lnk: &Path) {
        let mut names = self.names();
        if let Some(name) = lnk.file_name().map(|n| n.to_string_lossy().into_owned()) {
            names.retain(|n| !n.eq_ignore_ascii_case(&name));
            names.push(name);
        }
        let _ = self.write_order(&names);
    }

    /// Pins `path`; returns the `.lnk` in the pin folder (existing one when already pinned).
    pub fn pin(&self, path: &Path) -> Result<PathBuf, String> {
        self.pin_impl(path, false)
    }

    fn pin_impl(&self, path: &Path, from_shell: bool) -> Result<PathBuf, String> {
        if !is_pinnable(path) {
            return Err(format!("not pinnable: {}", path.display()));
        }
        if self.is_in_dir(path) {
            return Ok(path.to_path_buf());
        }
        if let Some(existing) = self.find(path).into_iter().next() {
            return Ok(existing);
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("create {}: {e}", self.dir.display()))?;
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "App".into());
        let stem = super::app_catalog::package_title(path).unwrap_or(stem);
        let dest = self.unique_name(&stem);
        if from_shell
            && let Some(result) = super::managed_shortcut::create(
                super::managed_shortcut::Slot::Taskbar, path, &dest)
        {
            result?;
        } else if ext_lower(path) == "lnk" {
            std::fs::copy(path, &dest).map_err(|e| format!("copy {} -> {}: {e}", path.display(), dest.display()))?;
        } else {
            create_shortcut(&dest, path, "")?;
        }
        self.append_to_order(&dest);
        Ok(dest)
    }

    /// Removes every pin representing `path`; returns how many were removed.
    pub fn unpin(&self, path: &Path) -> Result<usize, String> {
        let hits = self.find(path);
        if hits.is_empty() {
            return Err(format!("not pinned: {}", path.display()));
        }
        let mut removed = 0;
        let mut last_err = None;
        for h in &hits {
            match std::fs::remove_file(h) {
                Ok(()) => removed += 1,
                Err(e) => last_err = Some(format!("delete {}: {e}", h.display())),
            }
        }
        let names = self.names();
        let _ = self.write_order(&names);
        if removed == 0 {
            return Err(last_err.unwrap_or_else(|| "unpin failed".into()));
        }
        Ok(removed)
    }

    /// Moves the pin at `from` to `to` (indices into [`PinStore::names`]) and persists the order.
    pub fn move_pin(&self, from: usize, to: usize) -> bool {
        let mut names = self.names();
        if from >= names.len() {
            return false;
        }
        let item = names.remove(from);
        let to = to.min(names.len());
        names.insert(to, item);
        self.write_order(&names)
    }

    /// Persists an explicit order (file names).
    pub fn set_order(&self, names: &[String]) -> bool {
        self.write_order(names)
    }
}

// ───────────────────────────── Notification ─────────────────────────────

/// Posts [`WM_S2C_TASKBAR_PINS_CHANGED`] to `Shell_TrayWnd` (works across processes).
pub fn notify_tray() {
    let cls = wide("Shell_TrayWnd");
    // SAFETY: plain window lookup by class name.
    let tray = unsafe { FindWindowW(cls.as_ptr(), std::ptr::null()) };
    if !tray.is_null() {
        // SAFETY: posting a private message to a valid top-level window.
        let _ = unsafe { PostMessageW(tray, WM_S2C_TASKBAR_PINS_CHANGED, 0, 0) };
    }
}

// ───────────────────────────── Public contract ─────────────────────────────

/// Whether `path` can be pinned (exe / lnk / url / msc / cpl / bat / cmd).
pub fn is_pinnable(path: &Path) -> bool {
    if super::activation::package_id(path).is_some() { return true; }
    let ext = ext_lower(path);
    if !PINNABLE_EXTS.contains(&ext.as_str()) {
        return false;
    }
    std::fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// Whether `path` (or a shortcut to it) is currently pinned.
pub fn is_pinned(path: &Path) -> bool {
    PinStore::user().is_pinned(path)
}

/// Only an explicit Start or taskbar action may issue a new managed record.
pub(super) fn pin_from_shell(path: &Path) -> Result<(), String> {
    let result = PinStore::user().pin_impl(path, true).map(|_| ());
    notify_tray();
    result
}

/// Pins `path` to the taskbar (creates/copies a `.lnk`) and notifies `Shell_TrayWnd`.
pub fn pin_to_taskbar(path: &Path) -> Result<(), String> {
    let r = PinStore::user().pin(path).map(|_| ());
    notify_tray();
    r
}

/// Unpins `path` from the taskbar and notifies `Shell_TrayWnd`.
pub fn unpin_from_taskbar(path: &Path) -> Result<(), String> {
    let r = PinStore::user().unpin(path).map(|_| ());
    notify_tray();
    r
}

// ───────────────────────────── Shared shell helpers ─────────────────────────────

/// Whether "以管理员身份运行" applies (exe, lnk, cmd, bat, ps1, msi, msc).
pub fn can_run_as_admin(path: &Path) -> bool {
    super::activation::package_id(path).is_none() && RUNAS_EXTS.contains(&ext_lower(path).as_str())
}

/// Elevates `path` on a background thread (UAC never blocks the shell's UI thread).
pub fn run_as_admin_async(path: PathBuf, params: String) {
    use super::launch::{self, Order};
    spawn_com_task("s2c-runas", move || {
        let elevated = |order: Order| Order {
            verb: Some("runas".to_owned()),
            ..order
        };
        if !params.trim().is_empty() {
            launch::run(&elevated(Order::new(path.to_string_lossy(), params)));
        } else if ext_lower(&path) == "msc" {
            let mmc = r"C:\Windows\System32\mmc.exe";
            launch::run(&elevated(Order::new(
                mmc,
                format!("\"{}\"", path.display()),
            )));
        } else if let Err(e) = super::security_cli::run_as_administrator(&path) {
            launch::complain(&path, e);
        }
    });
}

/// `ShellExecute(open)` on a background STA thread (keeps clicks < 16 ms on the UI thread).
pub fn launch_async(file: String, params: String) {
    spawn_com_task("s2c-launch", move || {
        super::activation::launch(&file, &params);
    });
}

/// Runs `f` on a worker thread with COM (STA) initialized, which stays for as long as the shell
/// goes on with something that began there.
pub fn spawn_com_task(name: &str, f: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _com = ComGuard::init();
            crate::platform::windows::thread_ref::attend(f);
        });
    if let Err(err) = spawned {
        log::error!("s2c-shell: no thread for {name}: {err}");
    }
}

/// The file "打开文件位置" should select: a shortcut's target when it exists, else the file.
pub fn file_location_target(path: &Path) -> PathBuf {
    if ext_lower(path) == "lnk"
        && let Some(t) = resolve_shortcut(path).and_then(|i| i.target)
        && t.exists()
    {
        return t;
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(tmp: &tempfile::TempDir) -> PinStore {
        PinStore::with_dir(tmp.path().join("TaskBar"), tmp.path().join("order.txt"))
    }

    #[test]
    fn apply_order_keeps_saved_then_appends_new_sorted() {
        let files = vec!["c.lnk".to_owned(), "A.lnk".to_owned(), "b.lnk".to_owned()];
        let saved = vec!["B.LNK".to_owned(), "gone.lnk".to_owned(), "c.lnk".to_owned()];
        assert_eq!(apply_order(files, &saved), ["b.lnk", "c.lnk", "A.lnk"]);
        assert_eq!(parse_order("a.lnk| b.lnk |\n|c.lnk"), ["a.lnk", "b.lnk", "c.lnk"]);
    }

    #[test]
    fn normalize_key_is_case_and_prefix_insensitive() {
        assert_eq!(
            normalize_key(Path::new(r"\\?\C:\Windows\System32\CMD.EXE")),
            normalize_key(Path::new("\"c:/windows/system32/cmd.exe\""))
        );
        assert_eq!(normalize_key(Path::new(r"C:\Tools\")), r"c:\tools");
    }

    #[test]
    fn pinnable_and_runas_extension_rules() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let txt = tmp.path().join("readme.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(is_pinnable(&exe));
        assert!(!is_pinnable(&txt));
        assert!(!is_pinnable(tmp.path()));
        assert!(!is_pinnable(&tmp.path().join("missing.exe")));
        for e in ["a.exe", "a.lnk", "a.cmd", "a.bat", "a.ps1", "a.msi", "a.msc"] {
            assert!(can_run_as_admin(Path::new(e)), "{e}");
        }
        assert!(!can_run_as_admin(Path::new("a.txt")));
    }

    #[test]
    fn pin_store_add_remove_order_round_trip_in_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let st = store(&tmp);
        let apps = tmp.path().join("apps");
        std::fs::create_dir_all(&apps).unwrap();
        let a = apps.join("Alpha.exe");
        let b = apps.join("beta.exe");
        let c = apps.join("Gamma.cmd");
        for p in [&a, &b, &c] {
            std::fs::write(p, b"MZ").unwrap();
        }

        // Pin three targets (directory is created on demand); pinning twice is idempotent.
        let la = st.pin(&a).unwrap();
        let lb = st.pin(&b).unwrap();
        let lc = st.pin(&c).unwrap();
        assert!(la.starts_with(st.dir()) && la.exists());
        assert_eq!(st.pin(&a).unwrap(), la);
        assert_eq!(st.names(), ["Alpha.lnk", "beta.lnk", "Gamma.lnk"]);
        assert!(st.is_pinned(&a) && st.is_pinned(&lb) && st.is_pinned(&c));

        // Shortcut targets resolve back to the pinned files.
        let entries = st.entries();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].target_key, normalize_key(&a));
        assert_eq!(entries[2].target_key, normalize_key(&c));

        // Reorder persists through the order file.
        assert!(st.move_pin(2, 0));
        assert_eq!(st.names(), ["Gamma.lnk", "Alpha.lnk", "beta.lnk"]);
        let reopened = store(&tmp);
        assert_eq!(reopened.names(), ["Gamma.lnk", "Alpha.lnk", "beta.lnk"]);

        // Pinning an external .lnk with the same target is recognized as already pinned;
        // a .lnk to a new target is copied.
        let ext_lnk = apps.join("Beta shortcut.lnk");
        create_shortcut(&ext_lnk, &b, "").unwrap();
        assert!(st.is_pinned(&ext_lnk));
        assert_eq!(st.pin(&ext_lnk).unwrap(), lb);
        let d = apps.join("delta.exe");
        std::fs::write(&d, b"MZ").unwrap();
        let d_lnk = apps.join("Delta.lnk");
        create_shortcut(&d_lnk, &d, "--x").unwrap();
        let pinned_d = st.pin(&d_lnk).unwrap();
        assert_eq!(pinned_d.file_name().unwrap(), "Delta.lnk");
        assert_eq!(st.entries().last().unwrap().info.args, "--x");
        assert_eq!(st.names().last().unwrap(), "Delta.lnk");

        // Unpin by target and by pin path; order file stays consistent.
        assert_eq!(st.unpin(&a).unwrap(), 1);
        assert!(!st.is_pinned(&a));
        assert_eq!(st.unpin(&lc).unwrap(), 1);
        assert_eq!(st.names(), ["beta.lnk", "Delta.lnk"]);
        assert!(st.unpin(&a).is_err());
        assert_eq!(store(&tmp).names(), ["beta.lnk", "Delta.lnk"]);
    }

    #[test]
    fn package_pin_roundtrip_works_before_registration() {
        let tmp=tempfile::tempdir().unwrap();
        let store=store(&tmp);
        let target=Path::new(r"shell:AppsFolder\S2C.TestFixture_123456789abcd!Demo");
        let file=store.pin(target).unwrap();
        assert!(resolves_to_package(&file,target));
        assert!(store.is_pinned(target));
        assert_eq!(store.pin(target).unwrap(),file);
        assert_eq!(store.entries().len(),1);
        std::fs::copy(&file,store.dir().join("duplicate.lnk")).unwrap();
        assert_eq!(store.find(target).len(),2);
        assert_eq!(store.unpin(&file).unwrap(),2);
    }

    #[test]
    #[ignore="requires a real current-user AppX registration and a writable temporary directory"]
    fn installed_package_roundtrip_in_temp_pin_store_without_launch() {
        let apps=s2c_app_catalog::catalog_snapshot().unwrap().apps;
        assert!(!apps.is_empty());
        let tmp=tempfile::tempdir().unwrap();
        let store=store(&tmp);
        for app in &apps {
            let target=Path::new(&app.launch_target);
            let file=store.pin(target).unwrap();
            assert!(resolves_to_package(&file,target),"{}",app.aumid);
            assert_eq!(store.pin(target).unwrap(),file);
        }
        assert_eq!(store.entries().len(),apps.len());
        for app in &apps {
            assert_eq!(store.unpin(Path::new(&app.launch_target)).unwrap(),1);
        }
        assert!(store.entries().is_empty());
        println!("AppX identity and temporary pin store roundtrips: {}",apps.len());
    }

    #[test]
    fn separate_shortcut_profiles_keep_distinct_pins_and_orders() {
        let tmp = tempfile::tempdir().unwrap();
        let st = store(&tmp);
        let exe = tmp.path().join("Profile.exe");
        let a = tmp.path().join("Work.lnk");
        let b = tmp.path().join("Home.lnk");
        std::fs::write(&exe, b"MZ").unwrap();
        create_shortcut(&a, &exe, "--profile A").unwrap();
        create_shortcut(&b, &exe, "--profile a").unwrap();
        let first = st.pin(&a).unwrap();
        let second = st.pin(&b).unwrap();
        assert_ne!(first, second);
        assert_eq!(st.pin(&a).unwrap(), first);
        assert!(!st.is_pinned(&exe));
        assert_eq!(st.unpin(&a).unwrap(), 1);
        assert_eq!(st.find(&b), [second]);
    }

    #[test]
    fn colliding_names_get_unique_pins() {
        let tmp = tempfile::tempdir().unwrap();
        let st = store(&tmp);
        let one = tmp.path().join("one");
        let two = tmp.path().join("two");
        std::fs::create_dir_all(&one).unwrap();
        std::fs::create_dir_all(&two).unwrap();
        let x1 = one.join("app.exe");
        let x2 = two.join("app.exe");
        std::fs::write(&x1, b"MZ").unwrap();
        std::fs::write(&x2, b"MZ").unwrap();
        let l1 = st.pin(&x1).unwrap();
        let l2 = st.pin(&x2).unwrap();
        assert_ne!(l1, l2);
        assert_eq!(st.names(), ["app.lnk", "app (2).lnk"]);
        assert_eq!(st.find(&x2), vec![l2]);
    }
}
