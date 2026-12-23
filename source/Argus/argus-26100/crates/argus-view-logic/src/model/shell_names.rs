//! The names of Windows' own programs and of the S2C shell in more than the
//! one language their version resource answers in (S2C; Argus issue 768).
//!
//! `dwm.exe` calls itself 桌面窗口管理器 on a Chinese Windows whatever
//! language Argus shows. The list shows the name in Argus' language instead,
//! and the search finds the process by either name and by its file name.
//! This is presentation only, never a trust or elevation decision.
//!
//! The names are those the version resources hold, to compare with and to
//! show as they are, not text of the interface: i18n-ignore-file.
use argus_core::ProcessRow;
use argus_core::i18n::Locale;

/// Programs of Windows, with their description in its English and its
/// Simplified Chinese edition (read from 10.0.29706). Those described in
/// English in both are left out: their description is found as it is.
const WINDOWS_PROGRAMS: &[(&str, &str, &str)] = &[
    (
        "alg.exe",
        "Application Layer Gateway Service",
        "应用程序层网关服务",
    ),
    (
        "audiodg.exe",
        "Windows Audio Device Graph Isolation",
        "Windows 音频设备图形隔离",
    ),
    ("charmap.exe", "Character Map", "字符映射表"),
    (
        "cleanmgr.exe",
        "Disk Space Cleanup Manager for Windows",
        "Windows 磁盘空间清理管理器",
    ),
    (
        "cmd.exe",
        "Windows Command Processor",
        "Windows 命令处理程序",
    ),
    (
        "compattelrunner.exe",
        "Microsoft Compatibility Telemetry",
        "Microsoft 兼容性遥测",
    ),
    ("conhost.exe", "Console Window Host", "控制台窗口主机"),
    (
        "consent.exe",
        "Consent UI for administrative applications",
        "允许将 UI 用于管理应用程序",
    ),
    ("ctfmon.exe", "CTF Loader", "CTF 加载程序"),
    ("dataexchangehost.exe", "Data Exchange Host", "数据交换主机"),
    (
        "defrag.exe",
        "Disk Defragmenter Module",
        "磁盘碎片整理程序模块",
    ),
    (
        "dfrgui.exe",
        "Microsoft® Drive Optimizer",
        "Microsoft® 驱动器优化程序",
    ),
    (
        "dism.exe",
        "Dism Image Servicing Utility",
        "DISM 映像服务实用程序",
    ),
    ("dwm.exe", "Desktop Window Manager", "桌面窗口管理器"),
    (
        "eventvwr.exe",
        "Event Viewer Snapin Launcher",
        "事件查看器管理单元启动程序",
    ),
    ("explorer.exe", "Windows Explorer", "Windows 资源管理器"),
    (
        "magnify.exe",
        "Microsoft Screen Magnifier",
        "Microsoft 屏幕放大镜",
    ),
    (
        "mmc.exe",
        "Microsoft Management Console",
        "Microsoft 管理控制台",
    ),
    (
        "msconfig.exe",
        "System Configuration Utility",
        "系统配置实用程序",
    ),
    (
        "msdtc.exe",
        "Microsoft Distributed Transaction Coordinator Service",
        "Microsoft 分布式事务处理协调器服务",
    ),
    (
        "mshta.exe",
        "Microsoft (R) HTML Application host",
        "Microsoft (R) HTML 应用程序主机",
    ),
    ("msiexec.exe", "Windows® installer", "Windows® 安装程序"),
    ("msinfo32.exe", "System Information", "系统信息"),
    ("mspaint.exe", "Paint", "画图"),
    ("mstsc.exe", "Remote Desktop Connection", "远程桌面连接"),
    ("narrator.exe", "Screen Reader", "屏幕阅读器"),
    ("openwith.exe", "Pick an app", "选取应用"),
    ("optionalfeatures.exe", "Windows Features", "Windows 功能"),
    (
        "osk.exe",
        "Accessibility On-Screen Keyboard",
        "辅助功能屏幕键盘",
    ),
    (
        "perfmon.exe",
        "Resource and Performance Monitor",
        "资源和性能监视器",
    ),
    ("rdpclip.exe", "RDP Clipboard Monitor", "RDP 剪贴板监视程序"),
    ("regedit.exe", "Registry Editor", "注册表编辑器"),
    (
        "regsvr32.exe",
        "Microsoft(C) Register Server",
        "Microsoft(C) 注册服务器",
    ),
    (
        "rundll32.exe",
        "Windows host process (Rundll32)",
        "Windows 主进程 (Rundll32)",
    ),
    (
        "searchindexer.exe",
        "Microsoft Windows Search Indexer",
        "Microsoft Windows Search 索引器",
    ),
    (
        "services.exe",
        "Services and Controller app",
        "服务和控制器应用",
    ),
    (
        "slui.exe",
        "Windows Activation Client",
        "Windows 激活客户端",
    ),
    ("smss.exe", "Windows Session Manager", "Windows 会话管理器"),
    ("sndvol.exe", "Volume Mixer", "音量合成器"),
    ("snippingtool.exe", "Snipping Tool", "截图工具"),
    (
        "spoolsv.exe",
        "Spooler SubSystem App",
        "后台处理程序子系统应用",
    ),
    (
        "sppsvc.exe",
        "Microsoft Software Protection Platform Service",
        "Microsoft 软件保护平台服务",
    ),
    (
        "svchost.exe",
        "Host Process for Windows Services",
        "Windows 服务主进程",
    ),
    (
        "taskhostw.exe",
        "Host Process for Windows Tasks",
        "Windows 任务的主机进程",
    ),
    ("taskmgr.exe", "Task Manager", "任务管理器"),
    (
        "textinputhost.exe",
        "Windows Input Experience",
        "Windows 输入体验",
    ),
    (
        "trustedinstaller.exe",
        "Windows Modules Installer",
        "Windows 模块安装程序",
    ),
    ("vds.exe", "Virtual Disk Service", "虚拟磁盘服务"),
    (
        "vmcompute.exe",
        "Hyper-V Host Compute Service",
        "Hyper-V 主机计算服务",
    ),
    (
        "vmwp.exe",
        "Virtual Machine Worker Process",
        "虚拟机工作进程",
    ),
    (
        "vssvc.exe",
        "Microsoft® Volume Shadow Copy Service",
        "Microsoft (R) 卷影复制服务",
    ),
    (
        "werfault.exe",
        "Windows Problem Reporting",
        "Windows 问题报告",
    ),
    (
        "wininit.exe",
        "Windows Start-Up Application",
        "Windows 启动应用程序",
    ),
    (
        "winlogon.exe",
        "Windows Logon Application",
        "Windows 登录应用程序",
    ),
    (
        "wmiapsrv.exe",
        "WMI Performance Reverse Adapter",
        "WMI 性能反向适配器",
    ),
    (
        "wudfhost.exe",
        "Windows Driver Foundation - User-mode Driver Framework Host Process",
        "Windows 驱动程序基础 - 用户模式驱动程序框架主机进程",
    ),
    (
        "wusa.exe",
        "Windows Update Standalone Installer",
        "Windows 更新独立安装程序",
    ),
    ("wwahost.exe", "Microsoft WWA Host", "Microsoft WWA 主机"),
];

/// A product's description in a language.
type Label = fn(Locale) -> &'static str;

/// The languages the image's own programs are described in.
const LABELLED: [Locale; 4] = [Locale::ZhCn, Locale::ZhTw, Locale::JaJp, Locale::EnUs];

/// The image's program `exe_name` is. Older S2C builds share file names with
/// inbox programs, so only an exact product description tells.
fn product(exe_name: &str, description: &str) -> Option<Label> {
    let named = |names: [&str; 2]| names.iter().any(|name| exe_name.eq_ignore_ascii_case(name));
    let described = |brand: &str, label: Label| {
        (description == brand
            || LABELLED
                .into_iter()
                .any(|language| description == label(language)))
        .then_some(label)
    };
    if named(["argus.exe", "taskmgr.exe"]) {
        return described("Argus", |language| match language {
            Locale::ZhCn => "任务管理器 (Argus)",
            Locale::ZhTw => "工作管理員 (Argus)",
            Locale::JaJp => "タスク マネージャー (Argus)",
            _ => "Task Manager (Argus)",
        });
    }
    if named(["arke.exe", "explorer.exe"]) {
        return described("Arke", |language| match language {
            Locale::ZhCn => "Windows 资源管理器 (Arke)",
            Locale::ZhTw => "Windows 檔案總管 (Arke)",
            Locale::JaJp => "Windows エクスプローラー (Arke)",
            _ => "Windows Explorer (Arke)",
        });
    }
    if exe_name.eq_ignore_ascii_case("taskmgrsvc.exe")
        && (description.contains("任务管理器") || description.contains("Task Manager"))
    {
        return Some(|language| match language {
            Locale::ZhCn => "Windows 任务管理器特权辅助服务",
            Locale::ZhTw => "Windows 工作管理員特權輔助服務",
            Locale::JaJp => "Windows タスク マネージャー特権サービス",
            _ => "Task Manager Privileged Service",
        });
    }
    None
}

/// The English and the Chinese description of `p`, one of Windows' programs.
/// A program of the same name from elsewhere is not one: where the file is
/// and what it says of itself decide (`ProcessRow::windows_process`), or that
/// Windows treats it as its own (`ProcessRow::windows_core`).
fn windows_program(p: &ProcessRow) -> Option<(&'static str, &'static str)> {
    if !p.windows_process && !p.windows_core {
        return None;
    }
    WINDOWS_PROGRAMS
        .iter()
        .find(|(name, ..)| p.name.eq_ignore_ascii_case(name))
        .map(|&(_, english, chinese)| (english, chinese))
}

fn contains_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32, 0x3400..=0x9FFF | 0xF900..=0xFAFF))
}

/// The description shown for `p` in `locale`, where it is another than the
/// one in its version resource: that of a program of the image, and the
/// English one of a program of Windows that answers in Chinese while Argus
/// shows another language.
pub(super) fn description_in(p: &ProcessRow, locale: Locale) -> Option<&'static str> {
    let description = p.description.as_deref().unwrap_or("");
    if let Some(label) = product(&p.name, description) {
        return Some(label(locale));
    }
    if matches!(locale, Locale::ZhCn | Locale::ZhTw) || !contains_cjk(description) {
        return None;
    }
    windows_program(p).map(|(english, _)| english)
}

/// Whether `finds` accepts one of the names of `p` in any language: the one
/// typed need not be that of Windows or of Argus.
pub(super) fn any_name(p: &ProcessRow, finds: impl Fn(&str) -> bool) -> bool {
    let description = p.description.as_deref().unwrap_or("");
    if let Some(label) = product(&p.name, description) {
        return LABELLED.into_iter().any(|language| finds(label(language)));
    }
    windows_program(p).is_some_and(|(english, chinese)| finds(english) || finds(chinese))
}

#[cfg(test)]
mod tests {
    use super::super::{ProcessOptions, process_rows};
    use super::{WINDOWS_PROGRAMS, contains_cjk, description_in};
    use crate::columns::ProcessColumn;
    use crate::views::ProcessView;
    use argus_core::i18n::Locale;
    use argus_core::{ProcessRow, Snapshot};
    use serde_json::{Value, json};
    use std::collections::{HashMap, HashSet};
    use std::sync::Arc;

    fn process(row: Value) -> ProcessRow {
        serde_json::from_value(row).unwrap()
    }

    fn described(name: &str, description: Option<&str>) -> ProcessRow {
        process(json!({"pid": 1, "name": name, "description": description}))
    }

    /// The processes `query` finds, in the view `mode` with every group and
    /// branch unfolded.
    fn found(processes: &[Value], mode: ProcessView, query: &str) -> Vec<u32> {
        let snapshot = Arc::new(Snapshot {
            processes: processes.iter().cloned().map(process).collect(),
            ..Default::default()
        });
        let none = HashSet::new();
        let hosted = HashMap::new();
        let mut pids = process_rows(
            &snapshot,
            ProcessOptions {
                mode,
                query,
                sort: ProcessColumn::Cpu,
                descending: true,
                expanded: &none,
                tree_expanded: &none,
                sections: &none,
                hosted: &hosted,
                visibility: None,
                featured: None,
                users: None,
                user_folds: &none,
                open: true,
            },
        )
        .iter()
        .filter_map(|row| row.pid())
        .collect::<Vec<_>>();
        pids.sort_unstable();
        pids.dedup();
        pids
    }

    #[test]
    fn windows_programs_are_found_by_file_name_and_by_both_descriptions() {
        // The version resource answers in Chinese or, on an English Windows,
        // in English; the search does not depend on Argus' language either.
        for (dwm, services) in [
            ("桌面窗口管理器", "服务和控制器应用"),
            ("Desktop Window Manager", "Services and Controller app"),
        ] {
            let processes = [
                json!({"pid":10,"createTime":1,"name":"dwm.exe","description":dwm,"windowsProcess":true}),
                json!({"pid":20,"createTime":2,"name":"services.exe","description":services,"windowsCore":true}),
                json!({"pid":30,"createTime":3,"name":"notepad.exe","description":"Notepad3","windowsProcess":true}),
                // The names of Windows' programs, but other people's programs.
                json!({"pid":40,"createTime":4,"name":"dwm.exe","description":"Contoso","path":r"D:\Contoso\dwm.exe"}),
                json!({"pid":50,"createTime":5,"name":"services.exe","path":r"D:\Contoso\services.exe"}),
            ];
            for mode in [ProcessView::Apps, ProcessView::Tree, ProcessView::List] {
                for (query, pids) in [
                    ("dwm.exe", &[10, 40][..]),
                    ("桌面窗口管理器", &[10]),
                    ("Desktop Window Manager", &[10]),
                    ("desktop window", &[10]),
                    ("SERVICES.EXE", &[20, 50]),
                    ("服务和控制器", &[20]),
                    ("services and controller", &[20]),
                    ("桌面窗口|控制器应用", &[10, 20]),
                    ("Contoso", &[40, 50]),
                    ("Notepad3", &[30]),
                    ("记事本", &[]),
                ] {
                    assert_eq!(found(&processes, mode, query), pids, "{mode:?} {query}");
                }
            }
        }
    }

    #[test]
    fn the_programs_of_the_image_are_found_by_their_names_in_each_language() {
        let processes = [
            json!({"pid":10,"createTime":1,"name":"Taskmgr.exe","description":"任务管理器 (Argus)"}),
            json!({"pid":20,"createTime":2,"name":"explorer.exe","description":"Windows 资源管理器 (Arke)"}),
        ];
        for (query, pid) in [
            ("任务管理器", 10),
            ("Task Manager", 10),
            ("工作管理員", 10),
            ("argus", 10),
            ("资源管理器", 20),
            ("Windows Explorer", 20),
            ("arke", 20),
        ] {
            assert_eq!(
                found(&processes, ProcessView::List, query),
                [pid],
                "{query}"
            );
        }
    }

    #[test]
    fn a_chinese_description_shows_in_english_beside_another_language_only() {
        let dwm =
            json!({"pid":10,"name":"dwm.exe","description":"桌面窗口管理器","windowsProcess":true});
        let shown = |row: &Value, locale| description_in(&process(row.clone()), locale);
        assert_eq!(shown(&dwm, Locale::EnUs), Some("Desktop Window Manager"));
        assert_eq!(shown(&dwm, Locale::DeDe), Some("Desktop Window Manager"));
        assert_eq!(shown(&dwm, Locale::ZhCn), None);
        assert_eq!(shown(&dwm, Locale::ZhTw), None);
        // Another program of that name keeps what it says of itself.
        let other = json!({"pid":10,"name":"dwm.exe","description":"桌面助手","path":r"D:\Contoso\dwm.exe"});
        assert_eq!(shown(&other, Locale::EnUs), None);
        // So does a description in English, and a program not listed.
        for (name, description) in [
            ("dwm.exe", "Desktop Window Manager"),
            ("notepad.exe", "Notepad3"),
            ("notepad.exe", "记事本"),
        ] {
            let row = json!({"pid":10,"name":name,"description":description,"windowsProcess":true});
            assert_eq!(shown(&row, Locale::EnUs), None, "{description}");
        }
    }

    #[test]
    fn each_program_is_listed_once_with_a_name_in_both_languages() {
        let mut names = HashSet::new();
        for (name, english, chinese) in WINDOWS_PROGRAMS {
            assert!(names.insert(name), "{name}");
            assert!(name.ends_with(".exe") && !name.contains(char::is_uppercase));
            assert!(
                !english.is_empty() && !contains_cjk(english) && contains_cjk(chinese),
                "{name}"
            );
        }
    }

    #[test]
    fn shell_identity_requires_a_matching_executable_and_product_description() {
        for locale in Locale::ALL {
            for (legacy, current, product, resource, generic) in [
                (
                    "TASKMGR.EXE",
                    "Argus.exe",
                    "Argus",
                    "任务管理器 (Argus)",
                    "任务管理器",
                ),
                (
                    "Explorer.exe",
                    "ARKE.EXE",
                    "Arke",
                    "Windows 资源管理器 (Arke)",
                    "Windows 资源管理器",
                ),
            ] {
                let translated = description_in(&described(legacy, Some(resource)), locale);
                assert!(translated.is_some());
                for exe in [legacy, current] {
                    for branded in [Some(resource), Some(product), translated] {
                        assert_eq!(description_in(&described(exe, branded), locale), translated);
                    }
                    for raw in [
                        None,
                        Some(""),
                        Some(generic),
                        Some("Task Manager"),
                        Some("Windows Explorer"),
                        Some("Argus helper"),
                        Some("Arke Tools"),
                        Some("Contoso (Argus)"),
                        Some("Contoso (Arke)"),
                    ] {
                        assert!(description_in(&described(exe, raw), locale).is_none());
                    }
                }
                assert!(description_in(&described("other.exe", Some(resource)), locale).is_none());
            }
        }
    }

    #[test]
    fn localized_shell_descriptions_follow_active_locale() {
        for (exe, raw, locale, shown) in [
            (
                "Taskmgr.exe",
                "任务管理器 (Argus)",
                Locale::EnUs,
                "Task Manager (Argus)",
            ),
            (
                "Taskmgr.exe",
                "任务管理器 (Argus)",
                Locale::ZhCn,
                "任务管理器 (Argus)",
            ),
            (
                "explorer.exe",
                "Windows 资源管理器 (Arke)",
                Locale::EnUs,
                "Windows Explorer (Arke)",
            ),
            (
                "explorer.exe",
                "Windows 资源管理器 (Arke)",
                Locale::ZhCn,
                "Windows 资源管理器 (Arke)",
            ),
            (
                "TaskmgrSvc.exe",
                "Windows 任务管理器特权辅助服务",
                Locale::EnUs,
                "Task Manager Privileged Service",
            ),
        ] {
            assert_eq!(
                description_in(&described(exe, Some(raw)), locale),
                Some(shown)
            );
        }
        // With the Chinese resources of a Chinese Windows, in English too.
        for (exe, raw, shown) in [
            ("dwm.exe", "桌面窗口管理器", "Desktop Window Manager"),
            (
                "services.exe",
                "服务和控制器应用",
                "Services and Controller app",
            ),
            ("ctfmon.exe", "CTF 加载程序", "CTF Loader"),
            (
                "TextInputHost.exe",
                "Windows 输入体验",
                "Windows Input Experience",
            ),
        ] {
            let mut row = described(exe, Some(raw));
            row.windows_process = true;
            assert_eq!(description_in(&row, Locale::EnUs), Some(shown));
        }
    }
}
