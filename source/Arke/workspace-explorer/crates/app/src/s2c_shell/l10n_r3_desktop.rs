//! R3 localization table owned by the desktop team (desktop.rs, desktop_layout.rs,
//! desktop_shortcut.rs, wallpaper_com.rs). Keys should be prefixed `r3d.`.

use super::l10n::ShellLang;

/// Every key this table provides (tests check all 4 languages are filled in).
pub const R3D_KEYS: &[&str] = &[
    "r3d.placeholder",
    "r3d.shortcut_suffix",
    "r3d.auto_arrange",
    "r3d.align_grid",
    "r3d.empty_recycle",
    "r3d.open_with",
    "r3d.pin_taskbar",
    "r3d.unpin_taskbar",
    "r3d.create_shortcut",
];

pub fn lookup(lang: ShellLang, key: &str) -> Option<&'static str> {
    if lang == ShellLang::Ko { return key.strip_prefix("r3d.").and_then(|_| super::l10n_ko::text(key)); }
    let s = match (lang, key) {
        (ShellLang::ZhHans, "r3d.placeholder") => "占位",
        (ShellLang::ZhHant, "r3d.placeholder") => "佔位",
        (ShellLang::Ja, "r3d.placeholder") => "プレースホルダー",
        (ShellLang::En, "r3d.placeholder") => "Placeholder",

        // Name suffix of new shortcuts: "<名称> - 快捷方式.lnk"
        (ShellLang::ZhHans, "r3d.shortcut_suffix") => " - 快捷方式",
        (ShellLang::ZhHant, "r3d.shortcut_suffix") => " - 捷徑",
        (ShellLang::Ja, "r3d.shortcut_suffix") => " - ショートカット",
        (ShellLang::En, "r3d.shortcut_suffix") => " - Shortcut",

        (ShellLang::ZhHans, "r3d.auto_arrange") => "自动排列图标(A)",
        (ShellLang::ZhHant, "r3d.auto_arrange") => "自動排列圖示(A)",
        (ShellLang::Ja, "r3d.auto_arrange") => "アイコンの自動整列(A)",
        (ShellLang::En, "r3d.auto_arrange") => "Auto arrange icons",

        (ShellLang::ZhHans, "r3d.align_grid") => "将图标与网格对齐(I)",
        (ShellLang::ZhHant, "r3d.align_grid") => "將圖示對齊格線(I)",
        (ShellLang::Ja, "r3d.align_grid") => "アイコンを等間隔に整列(I)",
        (ShellLang::En, "r3d.align_grid") => "Align icons to grid",

        (ShellLang::ZhHans, "r3d.empty_recycle") => "清空回收站(B)",
        (ShellLang::ZhHant, "r3d.empty_recycle") => "清理資源回收筒(B)",
        (ShellLang::Ja, "r3d.empty_recycle") => "ごみ箱を空にする(B)",
        (ShellLang::En, "r3d.empty_recycle") => "Empty Recycle Bin",

        (ShellLang::ZhHans, "r3d.open_with") => "打开方式(H)...",
        (ShellLang::ZhHant, "r3d.open_with") => "開啟檔案(H)...",
        (ShellLang::Ja, "r3d.open_with") => "プログラムから開く(H)...",
        (ShellLang::En, "r3d.open_with") => "Open with...",

        (ShellLang::ZhHans, "r3d.pin_taskbar") => "固定到任务栏(K)",
        (ShellLang::ZhHant, "r3d.pin_taskbar") => "釘選到工作列(K)",
        (ShellLang::Ja, "r3d.pin_taskbar") => "タスク バーにピン留めする(K)",
        (ShellLang::En, "r3d.pin_taskbar") => "Pin to taskbar",

        (ShellLang::ZhHans, "r3d.unpin_taskbar") => "从任务栏取消固定(K)",
        (ShellLang::ZhHant, "r3d.unpin_taskbar") => "從工作列取消釘選(K)",
        (ShellLang::Ja, "r3d.unpin_taskbar") => "タスク バーからピン留めを外す(K)",
        (ShellLang::En, "r3d.unpin_taskbar") => "Unpin from taskbar",

        (ShellLang::ZhHans, "r3d.create_shortcut") => "创建快捷方式(S)",
        (ShellLang::ZhHant, "r3d.create_shortcut") => "建立捷徑(S)",
        (ShellLang::Ja, "r3d.create_shortcut") => "ショートカットの作成(S)",
        (ShellLang::En, "r3d.create_shortcut") => "Create shortcut",

        _ => return None,
    };
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_r3d_strings_cover_all_four_languages() {
        for k in R3D_KEYS {
            assert!(k.starts_with("r3d."));
            for lang in [ShellLang::ZhHans, ShellLang::ZhHant, ShellLang::Ja, ShellLang::En] {
                let s = lookup(lang, k);
                assert!(s.is_some_and(|v| !v.trim().is_empty()), "{k} missing for {lang:?}");
                assert_eq!(super::super::l10n::tr_for(lang, k), s.unwrap_or_default());
            }
        }
        assert_eq!(lookup(ShellLang::ZhHans, "r3d.empty_recycle"), Some("清空回收站(B)"));
        assert_eq!(lookup(ShellLang::ZhHans, "r3d.shortcut_suffix"), Some(" - 快捷方式"));
    }
}
