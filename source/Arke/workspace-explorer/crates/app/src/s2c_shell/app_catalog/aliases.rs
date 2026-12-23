//! Localized Start search identities. These are comparison keys and immutable
//! search entries. Search strings are never passed to ShellExecute.
use super::{InstalledApp, ItemTarget, MenuItem, Path, ShellLang, command_key, index_builtins};
use crate::s2c_shell::{installation, package_link::SystemItem, start_menu, update_entries};
use std::collections::HashMap;
use std::path::PathBuf;
use windows::Win32::UI::Shell::FOLDERID_ProgramFiles;

fn system_key(item: SystemItem, shell: &Path) -> Option<ItemTarget> {
    match item {
        SystemItem::Explorer if shell.is_absolute() => Some(command_key(shell, "")),
        SystemItem::Control if shell.is_absolute() => Some(command_key(
            &shell.parent()?.join(r"System32\control.exe"),
            "",
        )),
        SystemItem::Run => Some(ItemTarget::RunDialog),
        _ => None,
    }
}

pub(super) fn link_key(link: &Path) -> Option<ItemTarget> {
    let item = SystemItem::read(link)?;
    system_key(item, Path::new(&installation::shell_icon()))
}

/// The inbox Task Manager shortcut passes exactly /7 to identify its source.
/// Compare with the installed manager that has already passed PE identity
/// checks. The shortcut's own action, parameters, and working directory stay intact.
pub(super) fn task_manager_link(
    target: &Path,
    args: &str,
    verified: Option<&str>,
) -> Option<ItemTarget> {
    let manager = Path::new(verified?);
    (args == "/7"
        && manager.is_absolute()
        && manager.file_name()?.eq_ignore_ascii_case("Taskmgr.exe")
        && manager
            .parent()?
            .file_name()?
            .eq_ignore_ascii_case("System32")
        && manager.as_os_str().eq_ignore_ascii_case(target.as_os_str()))
    .then(|| command_key(manager, ""))
}

const STORE_ID: &str = "Microsoft.WindowsStore_8wekyb3d8bbwe!App";

pub(super) fn registered_store_alias(packages: &HashMap<String, InstalledApp>) -> Option<PathBuf> {
    let app = packages.get(&STORE_ID.to_ascii_lowercase())?;
    let root = crate::s2c_shell::managed_shortcut::known(&FOLDERID_ProgramFiles)?;
    private_store_path(app, &root)
}

/// On 29716, store.exe may also appear under the user's App Paths.
/// Match only this exact package version and the known Program Files
/// root. This path is a comparison key, never a launch target.
fn private_store_path(app: &InstalledApp, root: &Path) -> Option<PathBuf> {
    if !root.is_absolute() || store_terms(app).is_empty() {
        return None;
    }
    let full = &app.package_full_name;
    let mut parts = full.split('_');
    let name = parts.next()?;
    let version = parts.next()?;
    let arch = parts.next()?;
    let resource = parts.next()?;
    let publisher = parts.next()?;
    if !name.eq_ignore_ascii_case("Microsoft.WindowsStore")
        || !publisher.eq_ignore_ascii_case("8wekyb3d8bbwe")
        || !matches!(arch, "x64" | "x86" | "arm64" | "arm" | "neutral")
        || !resource.is_empty()
        || parts.next().is_some()
        || version.split('.').count() != 4
        || !version.split('.').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit())
                && part.parse::<u16>().is_ok()
        })
    {
        return None;
    }
    Some(root.join("WindowsApps").join(full).join("store.exe"))
}

pub(super) fn store_terms(app: &InstalledApp) -> &'static str {
    const FAMILY: &str = "Microsoft.WindowsStore_8wekyb3d8bbwe";
    const ID: &str = STORE_ID;
    if app.family.eq_ignore_ascii_case(FAMILY)
        && app.aumid.eq_ignore_ascii_case(ID)
        && s2c_app_catalog::aumid_from_target(&app.launch_target)
            .is_some_and(|id| id.eq_ignore_ascii_case(ID))
    {
        "microsoft store microsoftstore 应用商店 微软商店 應用程式商店 微軟商店 shangdian yingyongshangdian ストア 스토어"
    } else {
        ""
    }
}

struct Page {
    uri: &'static str,
    names: [&'static str; 5],
    terms: &'static str,
}

const PAGES: [Page; 4] = [
    Page {
        uri: "ms-settings:optionalfeatures",
        names: [
            "可选功能",
            "選用功能",
            "オプション機能",
            "선택적 기능",
            "Optional features",
        ],
        terms: "添加可选功能 添加功能 管理可选功能 新增選用功能 add an optional feature optionalfeatures",
    },
    Page {
        uri: "ms-settings:typing",
        names: [
            "输入法和键盘",
            "輸入法與鍵盤",
            "入力とキーボード",
            "입력 및 키보드",
            "Typing and keyboard",
        ],
        terms: "键入 输入设置 键盘设置 中文输入法 拼音 輸入設定 typing keyboard input method ime shurufa srf",
    },
    Page {
        uri: "ms-settings:regionlanguage",
        names: [
            "语言和区域",
            "語言與地區",
            "言語と地域",
            "언어 및 지역",
            "Language and region",
        ],
        terms: "添加语言 显示语言 语言包 切换语言 地区 区域和语言 語言套件 language pack regionlanguage display language add a language",
    },
    Page {
        uri: "ms-settings:about",
        names: [
            "关于你的电脑",
            "關於您的電腦",
            "PC の詳細情報",
            "PC 정보",
            "About your PC",
        ],
        terms: "系统 系统信息 关于 电脑信息 设备规格 设备名称 windows 规格 windows 版本 重命名电脑 系統 系統資訊 關於 裝置規格 重新命名電腦 システム バージョン情報 デバイスの仕様 시스템 장치 사양 system about pc info device specifications rename this pc xitong guanyu",
    },
];

/// Only include pages on a system with the native Settings application. The
/// legacy Windows Features dialog remains a separate, independently gated item.
pub(in crate::s2c_shell) fn system_pages(lang: ShellLang, available: bool) -> Vec<MenuItem> {
    if !available {
        return Vec::new();
    }
    let index = match lang {
        ShellLang::ZhHans => 0,
        ShellLang::ZhHant => 1,
        ShellLang::Ja => 2,
        ShellLang::Ko => 3,
        ShellLang::En => 4,
    };
    let mut pages = PAGES
        .iter()
        .filter(|p| !update_entries::hidden(Path::new(p.uri), ""))
        .map(|p| {
            let title = p.names[index];
            MenuItem {
                title: title.into(),
                search_alias: format!("{} {}", p.names.join(" "), p.terms).to_lowercase(),
                search_target: None,
                icon_hint: String::new(),
                vector_icon: start_menu::vector_icon_for_hint(p.uri, title),
                action: ItemTarget::Exec {
                    file: p.uri.into(),
                    params: String::new(),
                },
            }
        })
        .collect::<Vec<_>>();
    index_builtins(&mut pages);
    pages
}

#[cfg(test)]
mod tests {
    use super::super::{executable, index_readings, packaged, search};
    use super::*;

    fn store() -> InstalledApp {
        let id = "Microsoft.WindowsStore_8wekyb3d8bbwe!App";
        InstalledApp {
            aumid: id.into(),
            display_name: "Microsoft Store".into(),
            publisher: String::new(),
            version: String::new(),
            family: "Microsoft.WindowsStore_8wekyb3d8bbwe".into(),
            package_full_name: String::new(),
            launch_target: s2c_app_catalog::launch_target(id).unwrap(),
            icon_path: None,
            source: String::new(),
        }
    }

    #[test]
    fn only_the_registered_store_executable_under_its_exact_package_can_be_folded() {
        let root = Path::new(r"C:\Program Files");
        let full = "Microsoft.WindowsStore_22604.1400.0.0_x64__8wekyb3d8bbwe";
        let mut app = store();
        app.package_full_name = full.to_owned();
        let path = private_store_path(&app, root).unwrap();
        assert_eq!(
            path,
            Path::new(
                r"C:\Program Files\WindowsApps\Microsoft.WindowsStore_22604.1400.0.0_x64__8wekyb3d8bbwe\store.exe"
            )
        );
        for other in [
            PathBuf::from(r"C:\ThirdParty\store.exe"),
            root.join(full).join("store.exe"),
            root.join("WindowsApps")
                .join(full.replace("22604", "22500"))
                .join("store.exe"),
            root.join("WindowsApps").join(full).join("WindowsStore.exe"),
        ] {
            assert!(!path.as_os_str().eq_ignore_ascii_case(other.as_os_str()));
        }
        assert!(private_store_path(&app, Path::new("relative")).is_none());
        for malformed in [
            full.replace("8wekyb3d8bbwe", "otherpublisher"),
            full.replace("22604", "70000"),
            full.replace("x64", r"..\pkg"),
            full.replace("WindowsStore", "Vendor"),
            full.replace("22604", "22+604"),
            full.replace("1400.", ""),
            format!("{full}_suffix"),
        ] {
            app.package_full_name = malformed;
            assert!(private_store_path(&app, root).is_none());
        }
        app.package_full_name = full.to_owned();
        app.aumid.push('x');
        assert!(private_store_path(&app, root).is_none());
    }

    #[test]
    fn verified_task_manager_shortcut_folds_only_the_inbox_source_argument() {
        let verified = r"C:\WINDOWS\System32\Taskmgr.exe";
        let manager = Path::new(r"c:\windows\system32\taskmgr.exe");
        let mut builtin = executable(Path::new(verified), ShellLang::ZhHans);
        builtin.action = ItemTarget::TaskManager;
        builtin.title = "任务管理器".into();
        index_builtins(std::slice::from_mut(&mut builtin));
        let mut link = builtin.clone();
        link.action = ItemTarget::Exec {
            file: r"C:\Programs\Task Manager.lnk".into(),
            params: String::new(),
        };
        link.search_target = task_manager_link(manager, "/7", Some(verified));
        for query in ["taskmgr", "任务管理器", "renwuguanliqi"] {
            let found = search([&builtin, &link].into_iter(), query);
            assert_eq!(found.len(), 1, "{query}");
            assert_eq!(found[0].action, ItemTarget::TaskManager);
        }
        assert!(matches!(&link.action,ItemTarget::Exec{file,..} if file.ends_with(".lnk")));
        for args in ["/7 /Startup", "/7x", "/2", " /7", "", "/7 "] {
            assert!(task_manager_link(manager, args, Some(verified)).is_none());
        }
        for other in [
            None,
            Some("Taskmgr.exe"),
            Some(r"C:\ThirdParty\Taskmgr.exe"),
            Some(r"C:\WINDOWS\System32\Argus.exe"),
        ] {
            assert!(task_manager_link(manager, "/7", other).is_none());
        }
        assert!(
            task_manager_link(Path::new(r"D:\Other\taskmgr.exe"), "/7", Some(verified)).is_none()
        );
    }

    #[test]
    fn store_alias_requires_matching_registered_package_and_activation() {
        let mut app = store();
        let row = packaged(&app);
        for query in ["商店", "微软商店", "store", "shangdian"] {
            let hits = search([&row, &row].into_iter(), query);
            assert_eq!(hits.len(), 1);
            assert!(
                matches!(&hits[0].action, ItemTarget::Exec {file, params} if file == &app.launch_target && params.is_empty())
            );
        }
        app.launch_target.push_str(" extra");
        assert!(store_terms(&app).is_empty());
        app = store();
        app.family.push('x');
        assert!(store_terms(&app).is_empty());
        app = store();
        app.aumid.push_str("Other");
        assert!(store_terms(&app).is_empty());
        app.aumid = "Vendor.Other_abcdefghijklm!Tool".into();
        app.family = "Vendor.Other_abcdefghijklm".into();
        app.launch_target = s2c_app_catalog::launch_target(&app.aumid).unwrap();
        app.display_name = "Third-party Tool".into();
        assert!(search([&packaged(&app)].into_iter(), "store").is_empty());
    }

    #[test]
    fn settings_locales_are_gated_and_never_interpolate_the_query() {
        for lang in [
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::En,
            ShellLang::Ja,
            ShellLang::Ko,
        ] {
            assert!(system_pages(lang, false).is_empty());
            let pages = system_pages(lang, true);
            assert_eq!(pages.len(), 4);
            for (query, uri) in [
                ("关于", "ms-settings:about"),
                ("系统信息", "ms-settings:about"),
                ("重命名电脑", "ms-settings:about"),
                ("about", "ms-settings:about"),
                ("device specifications", "ms-settings:about"),
                ("可选功能", "ms-settings:optionalfeatures"),
                ("添加可选功能", "ms-settings:optionalfeatures"),
                ("输入法", "ms-settings:typing"),
                ("shurufa", "ms-settings:typing"),
                ("语言", "ms-settings:regionlanguage"),
                ("显示语言", "ms-settings:regionlanguage"),
                ("輸入法", "ms-settings:typing"),
            ] {
                let results = search(pages.iter().chain(pages.iter()), query);
                assert_eq!(results.len(), 1, "{query}");
                assert!(
                    matches!(&results[0].action,ItemTarget::Exec {file, params} if file==uri && params.is_empty())
                );
            }
            assert!(search(pages.iter(), "商店").is_empty());
            let app = packaged(&store());
            for query in [
                "更新",
                "检查更新",
                "更新历史",
                "windowsupdate",
                "更新和安全",
                "windows update",
                "输入法 --windowsupdate",
                "ms-settings:windowsupdate",
            ] {
                assert!(
                    search(pages.iter().chain([&app]), query).is_empty(),
                    "{query}"
                );
            }
        }
    }

    #[test]
    #[ignore = "needs inert local .bin captures from the 29716 test machine"]
    fn captured_pidl_and_builtins_share_one_search_action_but_never_a_launch_command() {
        let folder = std::env::var_os("S2C_QA_PIDL_FIXTURES").unwrap();
        let shell = Path::new(r"C:\Windows\explorer.exe");
        let lang = ShellLang::ZhHans;
        for (stem, title, identity, query) in [
            (
                "File Explorer",
                "文件资源管理器",
                SystemItem::Explorer,
                "wenjian",
            ),
            ("Control Panel", "控制面板", SystemItem::Control, "kongzhi"),
            ("Run", "运行", SystemItem::Run, "运行"),
        ] {
            let b = std::fs::read(Path::new(&folder).join(format!("{stem}.bin"))).unwrap();
            assert_eq!(SystemItem::decode(&b), Some(identity));
            let mut builtin = executable(shell, lang);
            builtin.action = match identity {
                SystemItem::Explorer => ItemTarget::ArkeHome,
                SystemItem::Control => ItemTarget::Exec {
                    file: r"C:\Windows\System32\control.exe".into(),
                    params: String::new(),
                },
                SystemItem::Run => ItemTarget::RunDialog,
            };
            builtin.title = title.to_owned();
            index_builtins(std::slice::from_mut(&mut builtin));
            let mut shortcut = executable(Path::new(&format!(r"C:\User\{stem}.lnk")), lang);
            shortcut.title = title.to_owned();
            shortcut.search_target = system_key(identity, shell);
            index_readings(&mut shortcut);
            for text in [title, query] {
                let results = search([&builtin, &shortcut].into_iter(), text);
                assert_eq!(results.len(), 1, "{text}");
                assert_eq!(results[0].action, builtin.action);
                assert_eq!(search([&shortcut].into_iter(), text).len(), 1);
            }
            assert!(matches!(&shortcut.action,ItemTarget::Exec{file,..} if file.ends_with(".lnk")));
            for count in 0..b.len() {
                assert_eq!(SystemItem::decode(&b[..count]), None, "{count}");
            }
            for (offset, mask) in [
                (0, 1),
                (4, 1),
                (20, 0x20),
                (20, 2),
                (76, 1),
                (78, 1),
                (82, 1),
                (98, 1),
                (100, 2),
                (b.len() - 1, 1),
                (b.len() - 40, 1),
            ] {
                let mut other = b.clone();
                other[offset] ^= mask;
                assert_eq!(SystemItem::decode(&other), None, "{offset}");
            }
            let mut more = b;
            more.extend([0; 4]);
            assert_eq!(SystemItem::decode(&more), None);
        }
    }
}
