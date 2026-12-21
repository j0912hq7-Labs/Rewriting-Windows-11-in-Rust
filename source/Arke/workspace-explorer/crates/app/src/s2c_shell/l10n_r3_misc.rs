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
        "r3m.ow.assoc_unsupported",
        [
            "此程序不能设为这种文件的默认程序",
            "此程式不能設為這種檔案的預設程式",
            "このプログラムは既定のプログラムに設定できません",
            "This program cannot be set as the default for this kind of file",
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
