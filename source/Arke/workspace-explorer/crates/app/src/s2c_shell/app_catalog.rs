//! The shell's live catalog joins Start-menu links and registered Win32
//! applications with the shared, per-user AppX/MSIX snapshot. Discovery is
//! off the message thread. The snapshot stores no COM pointers or window data.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::ffi::{self, HWND, wide};
use super::l10n::{self, ShellLang};
use super::start_menu::{self, ItemTarget, MenuItem};
use super::taskbar_pins::{self, normalize_key};
use parking_lot::Mutex;
use s2c_app_catalog::{InstalledApp, aumid_from_target};
mod aliases;
pub(super) use aliases::system_pages;

pub(super) const WM_CATALOG_READY: u32 = ffi::WM_APP + 0x276;
// Forced invalidations (installation, removal, UI-language change) arriving
// during enumeration must not disappear behind the regular four-second cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scan {
    Idle,
    Running,
    Pending,
}
impl Scan {
    pub(super) fn request(&mut self, force: bool) -> bool {
        if *self == Self::Idle {
            *self = Self::Running;
            return true;
        }
        if force {
            *self = Self::Pending;
        }
        false
    }
    pub(super) fn finish(&mut self) -> bool {
        if *self == Self::Pending {
            *self = Self::Running;
            return true;
        }
        *self = Self::Idle;
        false
    }
}
static SCAN: Mutex<Scan> = Mutex::new(Scan::Idle);
static CATALOG: Mutex<Option<Cache>> = Mutex::new(None);
// A known registration change can restore a target without touching its
// existing pin, its display name, or any package. Consume the hint at the
// start of enumeration so a change during enumeration survives to the rerun.
static PINS_DIRTY: AtomicBool = AtomicBool::new(false);

pub(super) fn retry_pins() {
    PINS_DIRTY.store(true, Ordering::Release);
}

pub(super) fn programs_changed() {
    retry_pins();
    super::taskbar::refresh_catalog(true);
}

struct Cache {
    lang: ShellLang,
    at: Instant,
    items: Vec<MenuItem>,
    packages: HashMap<String, InstalledApp>,
    package_complete: bool,
}

pub(super) fn installed_package(aumid: &str) -> Option<InstalledApp> {
    CATALOG
        .lock()
        .as_ref()
        .filter(|cache| cache.package_complete)
        .and_then(|cache| cache.packages.get(&aumid.to_ascii_lowercase()))
        .cloned()
}

pub(super) fn package_title(path: &Path) -> Option<String> {
    let id = super::activation::package_id(path)?;
    let name = CATALOG
        .lock()
        .as_ref()
        .and_then(|c| c.packages.get(&id.to_ascii_lowercase()))
        .map(|a| a.display_name.clone())
        .unwrap_or_else(|| id.to_owned());
    let clean: String = name
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .take(100)
        .collect();
    let clean = clean.trim_matches([' ', '.']);
    Some(if clean.is_empty() {
        id.to_owned()
    } else {
        clean.to_owned()
    })
}

/// A missing package is authoritative only after a complete, successful scan.
/// Do not delete users' links: reinstallations may restore the same identity.
pub(super) fn missing(target: &Path) -> bool {
    if let Some(id) = super::activation::package_id(target) {
        return CATALOG.lock().as_ref().is_some_and(|c| {
            c.package_complete && !c.packages.contains_key(&id.to_ascii_lowercase())
        });
    }
    // Preserve UNC, removable/redirected and inaccessible locations. A definite
    // absence on the OS drive is safe to omit from the current view.
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    target.is_absolute()
        && target
            .to_string_lossy()
            .get(..2)
            .is_some_and(|d| d.eq_ignore_ascii_case(&system))
        && matches!(target.try_exists(), Ok(false))
}

/// Derive one visible button per installed AUMID. Classic links with
/// distinct arguments stay independent. A partial enumeration cannot prove
/// removal, so preserve the user's link and honor it again after reinstall.
pub(super) struct PinFilter {
    registered: Option<HashSet<String>>,
    seen: HashSet<String>,
}
impl PinFilter {
    pub(super) fn current() -> Self {
        let registered = CATALOG
            .lock()
            .as_ref()
            .filter(|cache| cache.package_complete)
            .map(|cache| cache.packages.keys().cloned().collect());
        Self {
            registered,
            seen: HashSet::new(),
        }
    }
    pub(super) fn accept(&mut self, target: Option<&Path>) -> bool {
        let Some(target) = target else {
            return true;
        };
        let Some(id) = super::activation::package_id(target) else {
            return !target.to_str().is_some_and(super::update_entries::virtual_entry)
                && !missing(target);
        };
        if super::update_entries::package(id) {
            return false;
        }
        let canonical = id.to_ascii_lowercase();
        self.registered
            .as_ref()
            .is_none_or(|live| live.contains(&canonical))
            && self.seen.insert(canonical)
    }
}

pub(super) fn cached(lang: ShellLang) -> Vec<MenuItem> {
    CATALOG
        .lock()
        .as_ref()
        .filter(|c| c.lang == lang)
        .map(|c| c.items.clone())
        .unwrap_or_default()
}

pub(super) fn refresh(hwnd: HWND, force: bool) {
    if !force
        && CATALOG
            .lock()
            .as_ref()
            .is_some_and(|c| c.at.elapsed() < Duration::from_secs(4))
    {
        return;
    }
    if !SCAN.lock().request(force) {
        return;
    }
    let tray = hwnd as usize;
    let spawn = std::thread::Builder::new()
        .name("s2c-app-catalog".into())
        .spawn(move || {
            let _com = taskbar_pins::ComGuard::init();
            loop {
                refresh_once(tray);
                if !SCAN.lock().finish() {
                    break;
                }
            }
        });
    if let Err(e) = spawn {
        *SCAN.lock() = Scan::Idle;
        log::error!("s2c-shell: app catalog worker: {e}");
    }
}

fn should_reload_pins(
    previous: Option<&Cache>,
    items: &[MenuItem],
    packages: &HashMap<String, InstalledApp>,
    package_complete: bool,
    invalidated: bool,
) -> bool {
    invalidated
        || previous.is_none_or(|cache| {
            cache.package_complete != package_complete
                || &cache.packages != packages
                // Cover changes detected by the periodic scan even when
                // registration notifications aren't available. Compare
                // launch identities, never just the number of entries.
                || cache
                    .items
                    .iter()
                    .map(|m| &m.action)
                    .ne(items.iter().map(|m| &m.action))
        })
}

fn refresh_once(tray: usize) {
    super::start_menu::capabilities::refresh(tray);
    let dirty = PINS_DIRTY.swap(false, Ordering::AcqRel);
    let lang = l10n::current_lang();
    let (packages, package_complete) = load_packages();
    let items = enumerate(lang, &packages, package_complete);
    let count = items.len();
    let package_count = packages.len();
    let archived = super::managed_shortcut::reconcile(&packages, package_complete);
    let pins_changed = {
        let mut cache = CATALOG.lock();
        let changed = should_reload_pins(
            cache.as_ref(),
            &items,
            &packages,
            package_complete,
            dirty || archived,
        );
        *cache = Some(Cache {
            lang,
            items,
            at: Instant::now(),
            packages,
            package_complete,
        });
        changed
    };
    log::info!(
        "s2c-shell: catalog entries={count} packages={package_count} complete={package_complete}"
    );
    // SAFETY: post an invalidation only, never a pointer into the worker.
    let posted =
        unsafe { ffi::PostMessageW(tray as HWND, WM_CATALOG_READY, usize::from(pins_changed), 0) };
    if posted == 0 && pins_changed {
        retry_pins();
        log::warn!("s2c-shell: catalog notification failed, retry pins on next scan");
    }
}

fn load_packages() -> (HashMap<String, InstalledApp>, bool) {
    let previous = || {
        CATALOG
            .lock()
            .as_ref()
            .map(|c| c.packages.clone())
            .unwrap_or_default()
    };
    match s2c_app_catalog::catalog_snapshot() {
        Ok(snapshot) => {
            let complete = snapshot.issues.is_empty();
            let mut apps = if complete { HashMap::new() } else { previous() };
            for issue in snapshot.issues {
                log::warn!(
                    "s2c-shell: skipped package {:?} HRESULT={:#010x}",
                    issue.name,
                    issue.hresult
                );
            }
            for app in snapshot.apps {
                apps.insert(app.aumid.to_ascii_lowercase(), app);
            }
            (apps, complete)
        }
        Err(error) => {
            log::warn!("s2c-shell: package enumeration unavailable: {error}");
            (previous(), false)
        }
    }
}

// These App Paths refer to background package entry points with
// AppListEntry="none". Preserve same-named Win32 programs elsewhere.
fn internal_package_server(path: &Path) -> bool {
    let Some(file) = path.file_name() else { return false };
    let Some(dir) = path.parent() else { return false };
    let Some(owner) = dir.file_name().and_then(|s| s.to_str()) else { return false };
    let Some(root) = dir.parent() else { return false };
    if file.eq_ignore_ascii_case(std::ffi::OsStr::new("ShellMcpServers.Packaging.exe")) {
        return owner.eq_ignore_ascii_case("MicrosoftWindows.Client.Core_cw5n1h2txyewy")
            && root.as_os_str().eq_ignore_ascii_case(std::ffi::OsStr::new(r"C:\Windows\SystemApps"));
    }
    let product = if file.eq_ignore_ascii_case(std::ffi::OsStr::new("XboxPcAppAdminServer.exe")) {
        "Microsoft.GamingApp"
    } else if file.eq_ignore_ascii_case(std::ffi::OsStr::new("WindowsPackageManagerServer.exe"))
        || file.eq_ignore_ascii_case(std::ffi::OsStr::new("WindowsPackageManagerMCPServer.exe"))
    {
        "Microsoft.DesktopAppInstaller"
    } else {
        return false;
    };
    let mut fields = owner.split('_');
    let (Some(name), Some(version), Some(arch), Some(""), Some(publisher), None) = (
        fields.next(), fields.next(), fields.next(),
        fields.next(), fields.next(), fields.next(),
    ) else { return false };
    name.eq_ignore_ascii_case(product)
        && publisher.eq_ignore_ascii_case("8wekyb3d8bbwe")
        && arch.eq_ignore_ascii_case("x64")
        && version.split('.').count() == 4
        && version.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && root.as_os_str().eq_ignore_ascii_case(std::ffi::OsStr::new(r"C:\Program Files\WindowsApps"))
}

/// Programs of Windows that show nothing when somebody opens them by themselves: Internet Explorer
/// hands over to a browser that is not here, and the others wait for a document or a script. They
/// have an App Path, or a shortcut that Windows made when a script ran (`cscript.exe`). Preserve
/// same-named programs elsewhere.
fn without_window(path: &Path) -> bool {
    [
        r"C:\Program Files\Internet Explorer\IEDIAGCMD.EXE",
        r"C:\Program Files\Internet Explorer\IEXPLORE.EXE",
        r"C:\Program Files (x86)\Internet Explorer\IEXPLORE.EXE",
        r"C:\Windows\System32\licensemanagershellext.exe",
        r"C:\Windows\System32\cscript.exe",
        r"C:\Windows\System32\wscript.exe",
    ]
    .iter()
    .any(|known| path.as_os_str().eq_ignore_ascii_case(known))
}

fn registered_programs() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for (hive, key) in [
        (
            ffi::HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\App Paths",
        ),
        (
            ffi::HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\App Paths",
        ),
        (
            ffi::HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths",
        ),
    ] {
        let mut root = null_mut();
        let sub = wide(key);
        // SAFETY: fixed read-only key, with a writable output handle.
        if unsafe { ffi::RegOpenKeyExW(hive, sub.as_ptr(), 0, ffi::KEY_READ, &mut root) } != 0 {
            continue;
        }
        let mut index = 0;
        loop {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            // SAFETY: enumerate the open key with a bounded WCHAR buffer.
            let rc = unsafe {
                ffi::RegEnumKeyExW(
                    root,
                    index,
                    name.as_mut_ptr(),
                    &mut n,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if rc != 0 {
                break;
            }
            index += 1;
            let name = ffi::from_wide_nul(&name);
            if let Some(value) = ffi::reg_read_string(root, &name, "") {
                let path = PathBuf::from(value.trim().trim_matches('"'));
                if path.is_absolute()
                    && path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
                    && !path.to_string_lossy().starts_with(r"\\")
                    && !internal_package_server(&path)
                    && !without_window(&path)
                    && path.is_file()
                {
                    files.push(path);
                }
            }
        }
        // SAFETY: root is the owned handle, never a predefined root hive.
        unsafe {
            ffi::RegCloseKey(root);
        }
    }
    files
}

fn terms(stem: &str) -> String {
    let mut aliases = stem.to_lowercase();
    for lang in [
        ShellLang::ZhHans,
        ShellLang::ZhHant,
        ShellLang::En,
        ShellLang::Ja,
        ShellLang::Ko,
    ] {
        if let Some(text) = l10n::localize_shortcut_stem(stem, lang) {
            aliases.push(' ');
            aliases.push_str(&text.to_lowercase());
        }
    }
    aliases
}

fn index_readings(item: &mut MenuItem) {
    for spelling in arke_core::search::pinyin_aliases(&item.title) {
        item.search_alias.push(' ');
        item.search_alias.push_str(&spelling.to_lowercase());
    }
}

fn command_key(target: &Path, params: &str) -> ItemTarget {
    ItemTarget::Exec {
        file: normalize_key(target),
        params: params.trim().to_owned(),
    }
}

/// Home and Task Manager have no direct launch string in the menu. Their
/// icon hints are the exact installed executable paths selected by the shell.
/// A name or a file stem alone can never establish equivalence.
pub(super) fn index_builtins(items: &mut [MenuItem]) {
    for item in items {
        index_readings(item);
        item.search_target = match &item.action {
            ItemTarget::ArkeHome | ItemTarget::TaskManager
                if Path::new(&item.icon_hint).is_absolute() =>
            {
                Some(command_key(Path::new(&item.icon_hint), ""))
            }
            ItemTarget::Exec { file, params } => Some(command_key(Path::new(file), params)),
            _ => None,
        };
    }
}

fn packaged(app: &InstalledApp) -> MenuItem {
    let package = app.family.split('_').next().unwrap_or_default();
    let short = package.rsplit('.').next().unwrap_or_default();
    let aliases = format!(
        "{} {} {} {} {} {} {} appx msix {}",
        app.display_name,
        app.family,
        app.aumid,
        app.publisher,
        app.version,
        terms(short),
        terms(short.strip_prefix("Windows").unwrap_or(short)),
        aliases::store_terms(app)
    )
    .to_lowercase();
    MenuItem {
        title: app.display_name.clone(),
        search_alias: aliases,
        icon_hint: app.launch_target.clone(),
        vector_icon: start_menu::vector_icon_for_hint(&app.family, &app.display_name),
        search_target: None,
        action: ItemTarget::Exec {
            file: app.launch_target.clone(),
            params: String::new(),
        },
    }
}

fn executable(path: &Path, lang: ShellLang) -> MenuItem {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let title = l10n::localize_shortcut_stem(&stem, lang)
        .unwrap_or(&stem)
        .to_owned();
    let file = path.to_string_lossy().into_owned();
    MenuItem {
        vector_icon: start_menu::vector_icon_for_hint(&stem, &title),
        title,
        search_alias: terms(&stem),
        icon_hint: file.clone(),
        search_target: None,
        action: ItemTarget::Exec {
            file,
            params: String::new(),
        },
    }
}

/// Distinguish names without relying on display text as an identity.
fn label_collisions(items: &mut [MenuItem]) {
    let mut counts = HashMap::new();
    for item in items.iter() {
        *counts.entry(item.title.to_lowercase()).or_insert(0usize) += 1;
    }
    let mut seen = HashSet::new();
    for item in items {
        if counts[&item.title.to_lowercase()] < 2 {
            continue;
        }
        let ItemTarget::Exec { file, .. } = &item.action else {
            continue;
        };
        let kind = if aumid_from_target(file).is_some() {
            "AppX"
        } else {
            "Win32"
        };
        let base = format!("{} ({kind})", item.title);
        let mut label = base.clone();
        let mut index = 2;
        while !seen.insert(label.to_lowercase()) {
            label = format!("{base} {index}");
            index += 1;
        }
        item.title = label;
    }
}

fn enumerate(
    lang: ShellLang,
    packages: &HashMap<String, InstalledApp>,
    package_complete: bool,
) -> Vec<MenuItem> {
    let shortcuts = start_menu::scan_start_menu_shortcuts_for_lang(lang);
    let store_alias = aliases::registered_store_alias(packages);
    let mut identities: HashMap<(String, String), usize> = HashMap::new();
    let mut items = Vec::<MenuItem>::new();
    for mut item in shortcuts
        .into_iter()
        .chain(registered_programs().iter().map(|p| executable(p, lang)))
    {
        let ItemTarget::Exec { file, params } = &item.action else {
            continue;
        };
        let path = Path::new(file);
        let is_link = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        let resolved = if is_link {
            let Some(link) = taskbar_pins::resolve_shortcut(path) else {
                continue;
            };
            Some(link)
        } else {
            None
        };
        let target = resolved
            .as_ref()
            .and_then(|info| info.target.as_deref())
            .unwrap_or(path);
        let args = resolved
            .as_ref()
            .map_or(params.as_str(), |info| info.args.as_str());
        if !is_link && args.is_empty() && store_alias.as_deref().is_some_and(|alias| {
            alias.as_os_str().eq_ignore_ascii_case(target.as_os_str())
        }) {
            // The same user's registered AppListEntry owns its display name,
            // activation and Store context actions. Do not list the private EXE.
            continue;
        }
        if super::update_entries::hidden(target, args)
            || (args.is_empty() && without_window(target))
        {
            continue;
        }
        if let Some(id) = super::activation::package_id(target) {
            // The package catalog owns the display name, registration state and launch target.
            if package_complete || packages.contains_key(&id.to_ascii_lowercase()) {
                continue;
            }
        } else if missing(target) {
            continue;
        }
        let stem = target.file_stem().unwrap_or_default().to_string_lossy();
        item.search_alias = format!(
            "{} {} {} win32",
            item.search_alias,
            terms(&item.title),
            terms(&stem)
        )
        .to_lowercase();
        let key = (normalize_key(target), args.to_owned());
        if let Some(&existing) = identities.get(&key) {
            let alias = format!(" {} {}", item.title.to_lowercase(), item.search_alias);
            items[existing].search_alias.push_str(&alias);
            continue;
        }
        identities.insert(key, items.len());
        let special = if is_link && args == "/7" {
            aliases::task_manager_link(target, args, super::installation::verified_manager_icon().as_deref())
        } else if args.is_empty() && resolved.as_ref().is_some_and(|link| link.target.is_none()) {
            aliases::link_key(path)
        } else {
            None
        };
        item.search_target = special.or_else(|| Some(command_key(target, args)));
        items.push(item);
    }
    // Do not prune the package registry snapshot: omission is never an uninstall.
    items.extend(
        packages
            .values()
            .filter(|app| !super::update_entries::package(&app.aumid))
            .map(packaged),
    );
    for item in &mut items {
        index_readings(item);
    }
    items.sort_by_cached_key(|item| (item.title.to_lowercase(), item.icon_hint.to_lowercase()));
    label_collisions(&mut items);
    items
}

pub(super) fn search<'a>(items: impl Iterator<Item = &'a MenuItem>, query: &str) -> Vec<MenuItem> {
    let mut seen = HashSet::new();
    let mut out: Vec<MenuItem> = items
        .filter(|m| {
            (m.title.to_lowercase().contains(query) || m.search_alias.contains(query))
                && seen.insert(m.search_target.as_ref().unwrap_or(&m.action))
        })
        .cloned()
        .collect();
    label_collisions(&mut out);
    out.sort_by_cached_key(|m| {
        let label = m.title.to_lowercase();
        if label == query {
            0
        } else if label.starts_with(query) {
            1
        } else {
            2
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_only_programs_of_windows_that_open_nothing() {
        for name in [
            r"C:\Program Files\Internet Explorer\iexplore.exe",
            r"C:\PROGRAM FILES\Internet Explorer\IEDIAGCMD.EXE",
            r"c:\windows\system32\LicenseManagerShellExt.exe",
            r"C:\Windows\System32\cscript.exe",
        ] {
            assert!(without_window(Path::new(name)), "{name}");
        }
        for name in [
            r"D:\Tools\iexplore.exe",
            r"C:\Program Files\Internet Explorer\other.exe",
            r"C:\Windows\System32\SnippingTool.exe",
            r"C:\Users\a\cscript.exe",
        ] {
            assert!(!without_window(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn skip_only_observed_background_package_aliases() {
        for name in [
            r"C:\Windows\SystemApps\MicrosoftWindows.Client.Core_cw5n1h2txyewy\ShellMcpServers.Packaging.exe",
            r"C:\Program Files\WindowsApps\Microsoft.DesktopAppInstaller_1.29.380.0_x64__8wekyb3d8bbwe\WindowsPackageManagerServer.exe",
            r"C:\Program Files\WindowsApps\Microsoft.DesktopAppInstaller_1.29.380.0_x64__8wekyb3d8bbwe\WindowsPackageManagerMCPServer.exe",
            r"C:\Program Files\WindowsApps\Microsoft.GamingApp_2605.1001.13.0_x64__8wekyb3d8bbwe\XboxPcAppAdminServer.exe",
        ] {
            assert!(internal_package_server(Path::new(name)), "{name}");
            assert!(internal_package_server(Path::new(&name.to_ascii_lowercase())));
        }
    }

    #[test]
    fn keep_package_frontends_and_same_named_tools() {
        for name in [
            r"C:\Program Files\WindowsApps\Microsoft.GamingApp_2605.1001.13.0_x64__8wekyb3d8bbwe\XboxPcAppCE.exe",
            r"C:\Program Files\WindowsApps\Microsoft.DesktopAppInstaller_1.29.380.0_x64__8wekyb3d8bbwe\winget.exe",
            r"C:\Program Files\WindowsApps\Microsoft.WindowsStore_22604.1400.0.0_x64__8wekyb3d8bbwe\store.exe",
            r"C:\工具\ShellMcpServers.Packaging.exe",
            r"C:\Windows\SystemApps\Other_cw5n1h2txyewy\ShellMcpServers.Packaging.exe",
            r"C:\Program Files\WindowsApps\Microsoft.DesktopAppInstaller_1.2.3.4_x64__different\WindowsPackageManagerServer.exe",
            r"C:\Program Files\WindowsApps\Microsoft.GamingApp_1.2.x.4_x64__8wekyb3d8bbwe\XboxPcAppAdminServer.exe",
            r"D:\其他\WindowsPackageManagerServer.exe",
            r"C:\Other\Microsoft.GamingApp_1.2.3.4_x64__8wekyb3d8bbwe\XboxPcAppAdminServer.exe",
            r"C:\Windows\System32\cmd.exe",
            "XboxPcAppAdminServer.exe",
        ] {
            assert!(!internal_package_server(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn explorer_shortcut_and_builtin_share_one_search_hit_without_rewriting_the_link() {
        let mut home = executable(Path::new(r"C:\WINDOWS\explorer.exe"), ShellLang::ZhHans);
        home.action = ItemTarget::ArkeHome;
        home.title = "文件资源管理器".into();
        index_builtins(std::slice::from_mut(&mut home));
        let mut shortcut = executable(
            Path::new(r"C:\Users\user\Programs\File Explorer.lnk"),
            ShellLang::ZhHans,
        );
        shortcut.title = home.title.clone();
        shortcut.search_target = Some(command_key(Path::new(r"c:\windows\Explorer.exe"), ""));
        index_readings(&mut shortcut);
        let rows = [home, shortcut];
        for query in ["文件", "wenjian", "wjzyglq", "wenjianziyuanguanliqi"] {
            let results = search(rows.iter(), query);
            assert_eq!(results.len(), 1, "{query}");
            assert_eq!(results[0].action, ItemTarget::ArkeHome);
        }
        assert!(matches!(&rows[1].action, ItemTarget::Exec {file,..} if file.ends_with(".lnk")));
    }

    #[test]
    fn shared_executable_and_title_keep_distinct_arguments_and_other_applications() {
        let rows: Vec<_> = [
            (r"C:\Windows\explorer.exe", ""),
            (r"C:\Windows\explorer.exe", "/select,C:\\data.txt"),
            (r"C:\Custom\explorer.exe", ""),
        ]
        .into_iter()
        .map(|(file, args)| {
            let mut row = executable(Path::new(file), ShellLang::ZhHans);
            row.title = "文件资源管理器".into();
            row.search_target = Some(command_key(Path::new(file), args));
            index_readings(&mut row);
            row
        })
        .collect();
        let hits = search(rows.iter(), "wenjian");
        assert_eq!(hits.len(), 3);
        assert_eq!(hits.iter().map(|m| &m.title).collect::<HashSet<_>>().len(), 3);
    }
    #[test]
    #[ignore = "requires inert AppsFolder QA bytes"]
    fn captured_package_is_omitted_if_removed_and_reappears_once_on_reinstall() {
        let path = std::env::var_os("S2C_QA_PIN_BYTES").unwrap();
        let text = super::super::package_link::read(Path::new(&path)).unwrap();
        let path = Path::new(&text);
        let id = super::super::activation::package_id(path).unwrap();
        let mut filter = PinFilter {
            registered: Some(HashSet::new()),
            seen: HashSet::new(),
        };
        assert!(!filter.accept(Some(path)));
        filter.registered = Some(HashSet::from([id.to_ascii_lowercase()]));
        assert!(filter.accept(Some(path)));
        assert!(!filter.accept(Some(path)));
        println!(
            "Read-only identity {id}, simulated complete snapshots: absent hidden, registered shown once"
        );
    }

    #[test]
    fn dedicated_link_pins_do_not_change_registered_packages() {
        if !super::super::update_entries::applies() {
            return;
        }
        let ids = [
            "Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI",
            "MicrosoftWindows.Client.CoreAI_cw5n1h2txyewy!ClickToDoApp",
            "Microsoft.Copilot_8wekyb3d8bbwe!App",
            "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
        ];
        let all: HashSet<_> = ids.iter().map(|s| s.to_ascii_lowercase()).collect();
        let mut filter = PinFilter {
            registered: Some(all.clone()),
            seen: HashSet::new(),
        };
        for (i, id) in ids.iter().enumerate() {
            let path = s2c_app_catalog::launch_target(id).unwrap();
            assert_eq!(filter.accept(Some(Path::new(&path))), i == 3);
        }
        assert!(!filter.accept(Some(Path::new("windowsdefender:"))));
        assert_eq!(filter.registered, Some(all));
        assert_eq!(filter.seen.len(), 1);
    }

    #[test]
    fn appx_remove_reinstall_and_duplicate_pins_use_full_identity() {
        let id = "Vendor.Tools_abcdefghijklm!Calculator";
        let path = s2c_app_catalog::launch_target(id).unwrap();
        let target = Some(Path::new(&path));
        let mut filter = PinFilter {
            registered: None,
            seen: HashSet::new(),
        };
        assert!(filter.accept(target));
        assert!(!filter.accept(Some(Path::new(&path.to_uppercase()))));
        filter.seen.clear();
        filter.registered = Some(HashSet::new());
        assert!(!filter.accept(target));
        filter.registered = Some(HashSet::from([id.to_ascii_lowercase()]));
        assert!(filter.accept(target));
        assert!(!filter.accept(target));
        assert!(!filter.accept(Some(Path::new(
            r"shell:AppsFolder\Other.Tools_abcdefghijklm!Calculator"
        ))));
    }

    #[test]
    fn unchanged_user_pin_reloads_on_program_events_and_missed_catalog_changes() {
        let item = executable(Path::new(r"C:\Programs\One\Editor.lnk"), ShellLang::ZhHans);
        let previous = Cache {
            lang: ShellLang::ZhHans,
            at: Instant::now(),
            items: vec![item.clone()],
            packages: HashMap::new(),
            package_complete: true,
        };
        let check = |items: &[MenuItem], invalidated| {
            should_reload_pins(Some(&previous), items, &HashMap::new(), true, invalidated)
        };
        assert!(!check(&previous.items, false));
        assert!(check(&previous.items, true));
        assert!(check(&[], false));
        let replaced = executable(Path::new(r"C:\Programs\Two\Editor.lnk"), ShellLang::ZhHans);
        assert!(check(&[replaced], false));
        let mut renamed = item;
        renamed.title = "Editor alias".to_owned();
        assert!(!check(&[renamed], false));
        let empty = Cache {
            items: Vec::new(),
            ..previous
        };
        let installed = executable(Path::new(r"C:\Programs\One\Editor.lnk"), ShellLang::ZhHans);
        assert!(should_reload_pins(
            Some(&empty),
            &[installed],
            &HashMap::new(),
            true,
            false
        ));
        assert!(should_reload_pins(
            Some(&empty),
            &[],
            &HashMap::new(),
            false,
            false
        ));
    }

    #[test]
    fn pin_reload_handoff_cannot_strand_a_request() {
        let mut state = Scan::Idle;
        assert!(state.request(true));
        // Requests received before completion are coalesced.
        assert!(!state.request(true));
        assert!(!state.request(true));
        assert!(state.finish());
        assert!(!state.finish());
        // A request after completion starts a new worker.
        assert!(state.request(true));
        assert!(!state.finish());
        assert_eq!(state, Scan::Idle);
    }

    #[test]
    fn coalesces_forced_uninstall_refresh_during_a_slow_catalog_read() {
        let mut state = Scan::Idle;
        assert!(state.request(false));
        assert!(!state.request(false));
        assert!(!state.request(true));
        assert!(!state.request(true));
        assert!(state.finish());
        assert!(!state.request(false));
        assert!(!state.finish());
        assert!(state.request(true));
        assert!(!state.finish());
    }

    #[test]
    fn matching_names_survive_and_english_and_chinese_find_both() {
        let app = InstalledApp {
            aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            family: "Microsoft.WindowsCalculator_8wekyb3d8bbwe".into(),
            display_name: "计算器".into(),
            publisher: "Microsoft".into(),
            version: "11".into(),
            package_full_name: "Calculator".into(),
            launch_target: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            icon_path: None,
            source: "AppX/MSIX".into(),
        };
        let mut rows = vec![
            packaged(&app),
            executable(
                Path::new(r"C:\Windows\System32\calc.exe"),
                ShellLang::ZhHans,
            ),
        ];
        label_collisions(&mut rows);
        assert_ne!(rows[0].title, rows[1].title);
        for query in ["计算器", "calculator", "계산기", "電卓"] {
            assert_eq!(search(rows.iter().chain(rows.iter()), query).len(), 2);
        }
        assert_eq!(search(rows.iter(), "appx").len(), 1);
        assert_eq!(search(rows.iter(), "win32").len(), 1);
    }

    #[test]
    fn custom_system_tool_targets_are_not_menu_identities() {
        for path in [
            r"C:\Windows\System32\eventvwr.exe",
            r"C:\Users\Public\Desktop\Event Viewer.lnk",
            r"C:\Users\qa\Documents\Disk Cleanup.lnk",
        ] {
            assert!(!super::super::product_entries::omit(Path::new(path)));
        }
    }
}
