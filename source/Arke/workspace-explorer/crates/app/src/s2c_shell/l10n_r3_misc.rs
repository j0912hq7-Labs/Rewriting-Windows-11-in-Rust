//! R3 localization table owned by the Arke-menus / Open-With team (open_with_dialog.rs,
//! explorer/menu/*, platform/windows.rs, shell_host). Keys should be prefixed `r3m.`.

use super::l10n::ShellLang;

/// `key` → `[ZhHans, ZhHant, Ja, En]`.
const TABLE: &[(&str, [&str; 4])] = &[
    ("r3m.placeholder", ["占位", "佔位", "プレースホルダー", "Placeholder"]),
    // ── Open-With dialog (Bug 8) ──
    ("r3m.ow.title", ["打开方式", "開啟檔案", "プログラムから開く", "Open With"]),
    (
        "r3m.ow.prompt",
        [
            "选择要用来打开此文件的程序",
            "選擇要用來開啟此檔案的程式",
            "このファイルを開くプログラムを選んでください",
            "Choose the program you want to use to open this file",
        ],
    ),
    ("r3m.ow.recommended", ["推荐的程序", "建議的程式", "推奨されたプログラム", "Recommended Programs"]),
    ("r3m.ow.other", ["其他程序", "其他程式", "その他のプログラム", "Other Programs"]),
    (
        "r3m.ow.always",
        [
            "始终使用选择的程序打开这种文件(&A)",
            "一律使用選取的程式開啟這種檔案(&A)",
            "この種類のファイルを開くときは、選択したプログラムをいつも使う(&A)",
            "&Always use the selected program to open this kind of file",
        ],
    ),
    ("r3m.ow.browse", ["浏览(&B)...", "瀏覽(&B)...", "参照(&B)...", "&Browse..."]),
    ("r3m.ow.once", ["仅本次打开", "僅本次開啟", "1 回のみ開く", "Just once"]),
    ("r3m.ow.ok", ["确定", "確定", "OK", "OK"]),
    ("r3m.ow.cancel", ["取消", "取消", "キャンセル", "Cancel"]),
    ("r3m.ow.filter_programs", ["程序", "程式", "プログラム", "Programs"]),
    ("r3m.ow.filter_all", ["所有文件", "所有檔案", "すべてのファイル", "All Files"]),
    (
        "r3m.ow.browse_title",
        ["打开方式...", "開啟檔案...", "プログラムから開く...", "Open with..."],
    ),
    (
        "r3m.ow.empty",
        [
            "（没有找到可用的程序。请单击“浏览”选择一个程序。）",
            "（找不到可用的程式。請按一下「瀏覽」選擇程式。）",
            "（使用できるプログラムが見つかりません。[参照] で選んでください。）",
            "(No programs found. Click Browse to pick one.)",
        ],
    ),
    (
        "r3m.ow.launch_failed",
        [
            "无法使用所选程序打开此文件：",
            "無法使用選取的程式開啟此檔案：",
            "選択したプログラムでこのファイルを開けませんでした: ",
            "The selected program could not open this file: ",
        ],
    ),
    (
        "r3m.ow.assoc_failed",
        [
            "已打开文件，但无法保存默认程序设置：",
            "已開啟檔案，但無法儲存預設程式設定：",
            "ファイルは開きましたが、既定のプログラムを保存できませんでした: ",
            "The file was opened, but the default program could not be saved: ",
        ],
    ),
    (
        "r3m.ow.default_failed",
        [
            "无法保存默认程序设置：",
            "無法儲存預設程式設定：",
            "既定のプログラムを保存できませんでした: ",
            "The default program could not be saved: ",
        ],
    ),
    // `{app}`: the program's name.
    (
        "r3m.ow.assoc_unsupported",
        [
            "“{app}”只能在 Windows 里设为默认程序。请打开“设置 > 应用 > 默认应用”，为这种文件选择它。",
            "「{app}」只能在 Windows 裡設為預設程式。請開啟「設定 > 應用程式 > 預設應用程式」，為這種檔案選擇它。",
            "「{app}」は Windows でしか既定のアプリに設定できません。[設定] > [アプリ] > [既定のアプリ] で、この種類のファイルに選んでください。",
            "Only Windows can make “{app}” the default. Open Settings > Apps > Default apps and choose it for this kind of file.",
        ],
    ),
    (
        "r3m.ow.assoc_partly",
        [
            "从文件窗口和桌面打开这种文件时，会使用“{app}”。其他程序仍使用以前在 Windows 里选择的程序；要一起更改，请打开“设置 > 应用 > 默认应用”。",
            "從檔案視窗和桌面開啟這種檔案時，會使用「{app}」。其他程式仍使用以前在 Windows 裡選擇的程式；要一起變更，請開啟「設定 > 應用程式 > 預設應用程式」。",
            "ファイルのウィンドウとデスクトップからは「{app}」で開きます。ほかのプログラムは、以前 Windows で選んだものを使い続けます。まとめて変えるには、[設定] > [アプリ] > [既定のアプリ] を開いてください。",
            "File windows and the desktop open this kind of file with “{app}” now. Other programs keep the one chosen in Windows before; to change that too, open Settings > Apps > Default apps.",
        ],
    ),
    (
        "r3m.ow.runs_itself",
        [
            "这种文件由 Windows 直接运行，不能更改它的默认程序。",
            "這種檔案由 Windows 直接執行，不能變更它的預設程式。",
            "この種類のファイルは Windows が直接実行するため、既定のプログラムは変更できません。",
            "Windows runs this kind of file itself, so its default program can't be changed.",
        ],
    ),
    (
        "r3m.ow.no_window",
        [
            "无法显示“打开方式”窗口：",
            "無法顯示「開啟檔案」視窗：",
            "[プログラムから開く] を表示できませんでした: ",
            "The Open With window could not be shown: ",
        ],
    ),
    ("r3m.ow.app.paint", ["画图", "小畫家", "ペイント", "Paint"]),
    (
        "r3m.ow.app.photo_viewer",
        ["Windows 照片查看器", "Windows 相片檢視器", "Windows フォト ビューアー", "Windows Photo Viewer"],
    ),
    ("r3m.ow.app.notepad", ["记事本", "記事本", "メモ帳", "Notepad"]),
    (
        "r3m.ow.app.wmp",
        ["Windows Media Player", "Windows Media Player", "Windows Media Player", "Windows Media Player"],
    ),
    ("r3m.ow.app.wordpad", ["写字板", "WordPad", "ワードパッド", "WordPad"]),
    // ── Arke menus (Bug 9, admin / pin items) ──
    (
        "r3m.menu.send_to_desktop",
        ["发送到桌面快捷方式", "傳送到桌面捷徑", "デスクトップにショートカットを作成", "Send to Desktop (create shortcut)"],
    ),
    ("r3m.menu.pin_taskbar", ["固定到任务栏", "釘選到工作列", "タスク バーにピン留め", "Pin to taskbar"]),
    (
        "r3m.menu.unpin_taskbar",
        ["从任务栏取消固定", "從工作列取消釘選", "タスク バーからピン留めを外す", "Unpin from taskbar"],
    ),
    (
        "r3m.menu.desktop_failed",
        [
            "无法创建桌面快捷方式：",
            "無法建立桌面捷徑：",
            "デスクトップにショートカットを作成できませんでした: ",
            "Could not create the desktop shortcut: ",
        ],
    ),
    (
        "r3m.menu.pin_failed",
        [
            "无法更改任务栏固定项：",
            "無法變更工作列釘選項目：",
            "タスク バーのピン留めを変更できませんでした: ",
            "Could not change the taskbar pin: ",
        ],
    ),
];

pub fn lookup(lang: ShellLang, key: &str) -> Option<&'static str> {
    let column = match lang {
        ShellLang::ZhHans => 0,
        ShellLang::ZhHant => 1,
        ShellLang::Ja => 2,
        ShellLang::Ko => return key.strip_prefix("r3m.").and_then(|_| super::l10n_ko::text(key)),
        ShellLang::En => 3,
    };
    TABLE
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, texts)| texts[column])
}

#[cfg(test)]
mod tests {
    use super::{TABLE, lookup};
    use crate::s2c_shell::l10n::ShellLang;

    #[test]
    fn every_key_is_prefixed_unique_and_filled() {
        for (i, (key, texts)) in TABLE.iter().enumerate() {
            assert!(key.starts_with("r3m."), "{key}");
            assert!(texts.iter().all(|t| !t.is_empty()), "{key}");
            assert!(
                TABLE[..i].iter().all(|(k, _)| k != key),
                "duplicate key {key}"
            );
        }
        assert_eq!(lookup(ShellLang::ZhHans, "r3m.ow.title"), Some("打开方式"));
        assert_eq!(lookup(ShellLang::En, "r3m.nope"), None);
    }
}
