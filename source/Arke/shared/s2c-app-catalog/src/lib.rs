//! Shared current-user package catalog. Enumerate on a worker thread.
//! No package registration changes, registry scraping, shelling out or elevation.
//!
//! Microsoft contracts:
//! https://learn.microsoft.com/uwp/api/windows.management.deployment.packagemanager.findpackagesforuser
//! https://learn.microsoft.com/uwp/api/windows.applicationmodel.package.getapplistentries
use std::collections::BTreeMap;
use std::io;
use std::path::{Component, PathBuf};

use windows::ApplicationModel::Package;
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::WinRT::{
    RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize,
};
use windows::core::{Error, HSTRING, Result as WinResult};

const APPS_FOLDER: &str = r"shell:AppsFolder\";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstalledApp {
    pub aumid: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub family: String,
    pub package_full_name: String,
    pub launch_target: String,
    pub icon_path: Option<PathBuf>,
    pub source: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CatalogIssue {
    pub name: Option<String>,
    pub hresult: i32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CatalogSnapshot {
    pub apps: Vec<InstalledApp>,
    /// Individual packages that couldn't be read (e.g. during an update).
    /// Do not prune cached pins from a partial snapshot.
    pub issues: Vec<CatalogIssue>,
}

/// Accept the package family and application ID, never free-form command text.
pub fn valid_aumid(id: &str) -> bool {
    let Some((family, app)) = id.split_once('!') else {
        return false;
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    id.len() <= 130 && family.contains('_') && valid(family) && valid(app)
}

pub fn launch_target(id: &str) -> Option<String> {
    valid_aumid(id).then(|| format!("{APPS_FOLDER}{id}"))
}

pub fn aumid_from_target(target: &str) -> Option<&str> {
    let (scheme, id) = target.split_at_checked(APPS_FOLDER.len())?;
    (scheme.eq_ignore_ascii_case(APPS_FOLDER) && valid_aumid(id)).then_some(id)
}

fn io_error(code: i32) -> io::Error {
    // Preserve Win32 denied/not-found classifications for the callers.
    if (code as u32 & 0xffff_0000) == 0x8007_0000 {
        io::Error::from_raw_os_error(code & 0xffff)
    } else {
        io::Error::other(Error::from_hresult(windows::core::HRESULT(code)))
    }
}

struct Apartment;
impl Apartment {
    fn enter() -> WinResult<Self> {
        // SAFETY: balance each successful initialization, including S_FALSE.
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Err(e) if e.code().0 as u32 == 0x8001_0106 => {
                // SAFETY: the caller already owns an STA (RPC_E_CHANGED_MODE).
                unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }?;
            }
            result => result?,
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: no COM objects escape this thread and all locals drop first.
        unsafe { RoUninitialize() };
    }
}

fn first_name(names: &[String]) -> String {
    names
        .iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty() && !s.to_ascii_lowercase().starts_with("ms-resource:"))
        .unwrap_or_default()
        .to_owned()
}

fn icon_path(package: &Package) -> Option<PathBuf> {
    let uri = package.Logo().ok()?;
    let root = PathBuf::from(package.InstalledPath().ok()?.to_os_string());
    if !root.is_absolute() {
        return None;
    }
    let uri_path = uri.Path().ok()?.to_string_lossy().replace('/', "\\");
    let name = uri_path.trim_start_matches('\\');
    let icon = match uri.SchemeName().ok()?.to_string_lossy().as_str() {
        "file" => PathBuf::from(name),
        "ms-appx" => root.join(name),
        _ => return None,
    };
    if !icon.starts_with(&root) || icon.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    icon.is_file().then_some(icon)
}

fn read_package(package: &Package) -> WinResult<Vec<InstalledApp>> {
    if package.IsFramework()? || package.IsResourcePackage()? || package.IsBundle()? {
        return Ok(Vec::new());
    }
    let entries = package.GetAppListEntries()?;
    let n = entries.Size()?;
    if n == 0 {
        return Ok(Vec::new());
    }
    let id = package.Id()?;
    let family = id.FamilyName()?.to_string_lossy();
    let package_full_name = id.FullName()?.to_string_lossy();
    let package_name = id.Name()?.to_string_lossy();
    let v = id.Version()?;
    let version = format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision);
    let publisher = first_name(&[
        package
            .PublisherDisplayName()
            .unwrap_or_default()
            .to_string_lossy(),
        id.Publisher().unwrap_or_default().to_string_lossy(),
    ]);
    let package_label = package.DisplayName().unwrap_or_default().to_string_lossy();
    let icon = icon_path(package);
    let mut result = Vec::new();
    for index in 0..n {
        let entry = entries.GetAt(index)?;
        let aumid = entry.AppUserModelId()?.to_string_lossy();
        let Some(target) = launch_target(&aumid) else {
            continue;
        };
        if !aumid
            .split_once('!')
            .is_some_and(|(f, _)| family.eq_ignore_ascii_case(f))
        {
            continue;
        }
        let display_name = first_name(&[
            entry
                .DisplayInfo()
                .and_then(|d| d.DisplayName())
                .unwrap_or_default()
                .to_string_lossy(),
            package_label.clone(),
            package_name.clone(),
            aumid.clone(),
        ]);
        result.push(InstalledApp {
            aumid,
            display_name,
            publisher: publisher.clone(),
            version: version.clone(),
            family: family.clone(),
            package_full_name: package_full_name.clone(),
            launch_target: target,
            icon_path: icon.clone(),
            source: "AppX/MSIX".to_owned(),
        });
    }
    Ok(result)
}

fn rows(apps: impl IntoIterator<Item = InstalledApp>) -> Vec<InstalledApp> {
    let mut map = BTreeMap::new();
    for app in apps {
        map.insert(app.aumid.to_ascii_lowercase(), app);
    }
    let mut apps: Vec<_> = map.into_values().collect();
    apps.sort_by_cached_key(|app| app.display_name.to_lowercase());
    apps
}

fn query() -> WinResult<CatalogSnapshot> {
    let _apartment = Apartment::enter()?;
    let manager = PackageManager::new()?;
    // Empty SID is the documented current-user query. An all-users query would
    // require elevation and can expose entries unavailable to this account.
    let registered = manager.FindPackagesByUserSecurityId(&HSTRING::new())?;
    let iter = registered.First()?;
    let mut snapshot = CatalogSnapshot::default();
    // Check each HRESULT explicitly. Iterator adapters can turn an enumeration
    // failure into a successful empty/partial list.
    while iter.HasCurrent()? {
        let package = iter.Current()?;
        match read_package(&package) {
            Ok(apps) => snapshot.apps.extend(apps),
            Err(error) => snapshot.issues.push(CatalogIssue {
                name: package
                    .Id()
                    .and_then(|id| id.FullName())
                    .ok()
                    .map(|s| s.to_string_lossy()),
                hresult: error.code().0,
            }),
        }
        iter.MoveNext()?;
    }
    snapshot.apps = rows(snapshot.apps);
    Ok(snapshot)
}

/// A complete absence is distinguishable from denied access and a partial scan.
pub fn catalog_snapshot() -> io::Result<CatalogSnapshot> {
    let snapshot = query().map_err(|err| io_error(err.code().0))?;
    if snapshot.apps.is_empty()
        && let Some(issue) = snapshot.issues.first()
    {
        return Err(io_error(issue.hresult));
    }
    Ok(snapshot)
}

pub fn installed_apps() -> io::Result<Vec<InstalledApp>> {
    catalog_snapshot().map(|snapshot| snapshot.apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_routes_accept_ids_and_reject_paths_or_arguments() {
        let id = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App";
        let target = launch_target(id).unwrap();
        assert_eq!(aumid_from_target(&target), Some(id));
        for invalid in [
            "",
            "cmd.exe",
            "a_b!",
            "a_b!c!d",
            "a_b!app /X",
            "a_b!x\\a",
            "a_b!x\0",
        ] {
            assert!(launch_target(invalid).is_none());
        }
        assert!(aumid_from_target("test 🧮한글アプリ").is_none());
    }

    #[test]
    fn app_identity_survives_locale_and_version_changes() {
        fn item(id: &str, version: &str, name: &str) -> InstalledApp {
            InstalledApp {
                aumid: id.into(),
                display_name: name.into(),
                publisher: String::new(),
                version: version.into(),
                family: "a_b".into(),
                package_full_name: format!("a_{version}_b"),
                launch_target: launch_target(id).unwrap(),
                icon_path: None,
                source: "AppX/MSIX".into(),
            }
        }
        let apps = rows([
            item("a_b!app", "1", "Calculator"),
            item("a_b!App", "2", "계산기"),
            item("a_b!Other", "2", "계산기"),
        ]);
        assert_eq!(apps.len(), 2);
        assert!(
            apps.iter()
                .all(|app| app.version == "2" && app.display_name == "계산기")
        );
    }

    #[test]
    fn denied_access_and_invalid_resources_are_not_empty_successes() {
        let denied = io_error(0x8007_0005u32 as i32);
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            first_name(&["ms-resource:AppName".into(), "计算器".into()]),
            "计算器"
        );
    }
}
