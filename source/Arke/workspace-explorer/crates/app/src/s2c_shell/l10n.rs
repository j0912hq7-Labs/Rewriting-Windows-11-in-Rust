//! Dynamic OS-UI-language localization for the pure-Rust Windows Shell
//! (Start Menu, Desktop, Taskbar, and System Tray Flyouts).
//!
//! Reads `kernel32!GetUserDefaultUILanguage()` dynamically so switching Windows display language
//! (`zh-CN`, `zh-TW`/`zh-HK`, `ja-JP`, `en-US`, etc.) adapts every shell label automatically!

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellLang {
    ZhHans,
    ZhHant,
    Ja,
    Ko,
    En,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

/// Resolves a Windows LANGID (`GetUserDefaultUILanguage()`) into our shell language bucket.
pub const fn from_langid(langid: u16) -> ShellLang {
    let primary = langid & 0x03FF;
    let sub = (langid >> 10) & 0x3F;
    match primary {
        0x04 => match sub {
            // SUBLANG_CHINESE_TRADITIONAL (0x01), HONGKONG (0x03), MACAU (0x05)
            0x01 | 0x03 | 0x05 => ShellLang::ZhHant,
            _ => ShellLang::ZhHans,
        },
        0x11 => ShellLang::Ja,
        0x12 => ShellLang::Ko,
        _ => ShellLang::En,
    }
}

/// Resolves a BCP-47 language tag (e.g. `en-US`, `zh-Hans-CN`, `zh-Hant-TW`, `ja-JP`)
/// into our shell language bucket.
pub fn from_locale_tag(tag: &str) -> Option<ShellLang> {
    let clean = tag.trim();
    if clean.is_empty() {
        return None;
    }
    let mut parts = clean.split(['-', '_']);
    let primary = parts.next()?.to_ascii_lowercase();
    if primary == "zh" {
        let subtags: Vec<String> = parts.map(|p| p.to_ascii_lowercase()).collect();
        if subtags.iter().any(|s| s == "hant" || s == "cht" || s == "tw" || s == "hk" || s == "mo")
        {
            return Some(ShellLang::ZhHant);
        }
        return Some(ShellLang::ZhHans);
    }
    if primary == "ja" {
        return Some(ShellLang::Ja);
    }
    if primary == "ko" { return Some(ShellLang::Ko); }
    Some(ShellLang::En)
}

/// Returns the installed OS base UI language (`GetUserDefaultUILanguage()`).
pub fn os_base_lang() -> ShellLang {
    #[cfg(windows)]
    {
        from_langid(unsafe { GetUserDefaultUILanguage() })
    }
    #[cfg(not(windows))]
    {
        ShellLang::En
    }
}

/// Resolves the active user UI language, honoring explicit per-user Windows language preferences
/// (`PreferredUILanguages`, `PreferredUILanguagesPending`, and top `User Profile\Languages`)
/// before falling back to `GetUserDefaultUILanguage()`.
pub fn current_lang() -> ShellLang {
    #[cfg(windows)]
    {
        use super::ffi::{HKEY_CURRENT_USER, reg_read_multi_sz_first};
        for (subkey, value) in [
            (r"Control Panel\Desktop", "PreferredUILanguages"),
            (r"Control Panel\Desktop", "PreferredUILanguagesPending"),
            (r"Control Panel\International\User Profile", "Languages"),
        ] {
            if let Some(tag) = reg_read_multi_sz_first(HKEY_CURRENT_USER, subkey, value)
                && let Some(lang) = from_locale_tag(&tag)
            {
                return lang;
            }
        }
        os_base_lang()
    }
    #[cfg(not(windows))]
    {
        ShellLang::En
    }
}

/// Returns a localized static UI string for the active Windows display language.
pub fn tr(key: &str) -> &'static str {
    tr_for(current_lang(), key)
}

/// The Control Panel as the shell's menus call it, for the file manager's address bar.
pub fn control_panel() -> &'static str {
    tr("place.control_panel")
}

/// Returns a localized static UI string honoring Arke's active `rust_i18n::locale()` first
/// (so GPUI tests and UI language hot-switches match Arke's locale), falling back to [`current_lang`].
pub fn tr_ui(key: &str) -> &'static str {
    tr_for(ui_lang(), key)
}

/// The language of Arke's own windows.
pub fn ui_lang() -> ShellLang {
    from_locale_tag(&rust_i18n::locale()).unwrap_or_else(current_lang)
}

pub fn tr_for(lang: ShellLang, key: &str) -> &'static str {
    if lang == ShellLang::Ko { return super::l10n_ko::text(key).unwrap_or_else(|| tr_for(ShellLang::En, key)); }
    match (lang, key) {
        // === Start Menu ===
        (ShellLang::ZhHans, "start.window_title") => "开始",
        (ShellLang::ZhHant, "start.window_title") => "開始",
        (ShellLang::Ja, "start.window_title") => "スタート",
        (ShellLang::En, "start.window_title") => "Start",

        (ShellLang::ZhHans, "start.pinned") => "常用程序",
        (ShellLang::ZhHant, "start.pinned") => "常用程式",
        (ShellLang::Ja, "start.pinned") => "ピン留め済み",
        (ShellLang::En, "start.pinned") => "Pinned Apps",

        (ShellLang::ZhHans, "start.all_programs") => "所有程序",
        (ShellLang::ZhHant, "start.all_programs") => "所有程式",
        (ShellLang::Ja, "start.all_programs") => "すべてのアプリ",
        (ShellLang::En, "start.all_programs") => "All Programs",

        (ShellLang::ZhHans, "start.search_results") => "搜索结果",
        (ShellLang::ZhHant, "start.search_results") => "搜尋結果",
        (ShellLang::Ja, "start.search_results") => "検索結果",
        (ShellLang::En, "start.search_results") => "Search Results",

        (ShellLang::ZhHans, "start.back_to_pinned") => "◂  返回常用程序",
        (ShellLang::ZhHant, "start.back_to_pinned") => "◂  返回常用程式",
        (ShellLang::Ja, "start.back_to_pinned") => "◂  戻る",
        (ShellLang::En, "start.back_to_pinned") => "◂  Back",

        (ShellLang::ZhHans, "start.back_to_pinned_clean") => "返回常用程序",
        (ShellLang::ZhHant, "start.back_to_pinned_clean") => "返回常用程式",
        (ShellLang::Ja, "start.back_to_pinned_clean") => "ピン留めに戻る",
        (ShellLang::En, "start.back_to_pinned_clean") => "Back to Pinned",

        (ShellLang::ZhHans, "start.search_placeholder") => "搜索程序和文件... (直接键入)",
        (ShellLang::ZhHant, "start.search_placeholder") => "搜尋程式和檔案... (直接輸入)",
        (ShellLang::Ja, "start.search_placeholder") => "アプリやファイルを検索...",
        (ShellLang::En, "start.search_placeholder") => "Search programs and files...",

        (ShellLang::ZhHans, "start.search_placeholder_argus") => "搜索程序、设置和文件...",
        (ShellLang::ZhHant, "start.search_placeholder_argus") => "搜尋程式、設定和檔案...",
        (ShellLang::Ja, "start.search_placeholder_argus") => "アプリ、設定、ファイルを検索...",
        (ShellLang::En, "start.search_placeholder_argus") => "Search apps, settings, and files...",

        (ShellLang::ZhHans, "start.local_admin") => "本地管理员",
        (ShellLang::ZhHant, "start.local_admin") => "本機系統管理員",
        (ShellLang::Ja, "start.local_admin") => "ローカル管理者",
        (ShellLang::En, "start.local_admin") => "Local Administrator",

        (ShellLang::ZhHans, "start.local_account") => "本地账户",
        (ShellLang::ZhHant, "start.local_account") => "本機帳戶",
        (ShellLang::Ja, "start.local_account") => "ローカル アカウント",
        (ShellLang::En, "start.local_account") => "Local Account",

        (ShellLang::ZhHans, "start.vitals_prefix") => "Argus 实时监控 · CPU",
        (ShellLang::ZhHant, "start.vitals_prefix") => "Argus 即時監控 · CPU",
        (ShellLang::Ja, "start.vitals_prefix") => "Argus モニター · CPU",
        (ShellLang::En, "start.vitals_prefix") => "Argus Live · CPU",

        (ShellLang::ZhHans, "start.cpu") => "CPU",
        (ShellLang::ZhHant, "start.cpu") => "CPU",
        (ShellLang::Ja, "start.cpu") => "CPU",
        (ShellLang::En, "start.cpu") => "CPU",

        (ShellLang::ZhHans, "start.mem") => "内存",
        (ShellLang::ZhHant, "start.mem") => "記憶體",
        (ShellLang::Ja, "start.mem") => "メモリ",
        (ShellLang::En, "start.mem") => "Memory",

        (ShellLang::ZhHans, "start.disk") => "磁盘",
        (ShellLang::ZhHant, "start.disk") => "磁碟",
        (ShellLang::Ja, "start.disk") => "ディスク",
        (ShellLang::En, "start.disk") => "Disk",

        (ShellLang::ZhHans, "start.net") => "网络",
        (ShellLang::ZhHant, "start.net") => "網路",
        (ShellLang::Ja, "start.net") => "ネットワーク",
        (ShellLang::En, "start.net") => "Network",

        (ShellLang::ZhHans, "app.file_explorer") => "文件资源管理器",
        (ShellLang::ZhHant, "app.file_explorer") => "檔案總管",
        (ShellLang::Ja, "app.file_explorer") => "エクスプローラー",
        (ShellLang::En, "app.file_explorer") => "File Explorer",

        (ShellLang::ZhHans, "app.task_manager") => "任务管理器",
        (ShellLang::ZhHant, "app.task_manager") => "工作管理員",
        (ShellLang::Ja, "app.task_manager") => "タスク マネージャー",
        (ShellLang::En, "app.task_manager") => "Task Manager",

        (ShellLang::ZhHans, "app.notepad") => "记事本",
        (ShellLang::ZhHant, "app.notepad") => "記事本",
        (ShellLang::Ja, "app.notepad") => "メモ帳",
        (ShellLang::En, "app.notepad") => "Notepad",

        (ShellLang::ZhHans, "app.cmd") => "命令提示符",
        (ShellLang::ZhHant, "app.cmd") => "命令提示字元",
        (ShellLang::Ja, "app.cmd") => "コマンド プロンプト",
        (ShellLang::En, "app.cmd") => "Command Prompt",

        (ShellLang::ZhHans, "place.this_pc") => "此电脑",
        (ShellLang::ZhHant, "place.this_pc") => "本機",
        (ShellLang::Ja, "place.this_pc") => "PC",
        (ShellLang::En, "place.this_pc") => "This PC",

        (ShellLang::ZhHans, "place.network") => "网络",
        (ShellLang::ZhHant, "place.network") => "網路",
        (ShellLang::Ja, "place.network") => "ネットワーク",
        (ShellLang::En, "place.network") => "Network",

        (ShellLang::ZhHans, "place.recycle_bin") => "回收站",
        (ShellLang::ZhHant, "place.recycle_bin") => "資源回收筒",
        (ShellLang::Ja, "place.recycle_bin") => "ごみ箱",
        (ShellLang::En, "place.recycle_bin") => "Recycle Bin",

        (ShellLang::ZhHans, "place.settings") => "设置",
        (ShellLang::ZhHant, "place.settings") => "設定",
        (ShellLang::Ja, "place.settings") => "設定",
        (ShellLang::En, "place.settings") => "Settings",

        (ShellLang::ZhHans, "place.control_panel") => "控制面板",
        (ShellLang::ZhHant, "place.control_panel") => "控制台",
        (ShellLang::Ja, "place.control_panel") => "コントロール パネル",
        (ShellLang::En, "place.control_panel") => "Control Panel",

        (ShellLang::ZhHans, "place.windows_features") => "Windows 功能",
        (ShellLang::ZhHant, "place.windows_features") => "Windows 功能",
        (ShellLang::Ja, "place.windows_features") => "Windows の機能",
        (ShellLang::En, "place.windows_features") => "Windows Features",

        (ShellLang::ZhHans, "place.bluetooth") => "蓝牙和设备",
        (ShellLang::ZhHant, "place.bluetooth") => "藍牙與裝置",
        (ShellLang::Ja, "place.bluetooth") => "Bluetooth とデバイス",
        (ShellLang::En, "place.bluetooth") => "Bluetooth & Devices",

        (ShellLang::ZhHans, "place.device_manager") => "设备管理器",
        (ShellLang::ZhHant, "place.device_manager") => "裝置管理員",
        (ShellLang::Ja, "place.device_manager") => "デバイス マネージャー",
        (ShellLang::En, "place.device_manager") => "Device Manager",

        (ShellLang::ZhHans, "place.regedit") => "注册表编辑器",
        (ShellLang::ZhHant, "place.regedit") => "登錄編輯程式",
        (ShellLang::Ja, "place.regedit") => "レジストリ エディター",
        (ShellLang::En, "place.regedit") => "Registry Editor",

        (ShellLang::ZhHans, "place.run") => "运行...",
        (ShellLang::ZhHant, "place.run") => "執行...",
        (ShellLang::Ja, "place.run") => "ファイル名を指定して実行...",
        (ShellLang::En, "place.run") => "Run...",

        (ShellLang::ZhHans, "power.shutdown") => "关机",
        (ShellLang::ZhHant, "power.shutdown") => "關機",
        (ShellLang::Ja, "power.shutdown") => "シャットダウン",
        (ShellLang::En, "power.shutdown") => "Shut down",

        (ShellLang::ZhHans, "power.switch_user") => "切换用户",
        (ShellLang::ZhHant, "power.switch_user") => "切換使用者",
        (ShellLang::Ja, "power.switch_user") => "ユーザーの切り替え",
        (ShellLang::En, "power.switch_user") => "Switch user",

        (ShellLang::ZhHans, "power.sign_out") => "注销",
        (ShellLang::ZhHant, "power.sign_out") => "登出",
        (ShellLang::Ja, "power.sign_out") => "サインアウト",
        (ShellLang::En, "power.sign_out") => "Sign out",

        (ShellLang::ZhHans, "power.lock") => "锁定 (Win+L)",
        (ShellLang::ZhHant, "power.lock") => "鎖定 (Win+L)",
        (ShellLang::Ja, "power.lock") => "ロック (Win+L)",
        (ShellLang::En, "power.lock") => "Lock (Win+L)",

        (ShellLang::ZhHans, "power.lock_clean") => "锁定",
        (ShellLang::ZhHant, "power.lock_clean") => "鎖定",
        (ShellLang::Ja, "power.lock_clean") => "ロック",
        (ShellLang::En, "power.lock_clean") => "Lock",

        (ShellLang::ZhHans, "power.sleep") => "睡眠",
        (ShellLang::ZhHant, "power.sleep") => "睡眠",
        (ShellLang::Ja, "power.sleep") => "スリープ",
        (ShellLang::En, "power.sleep") => "Sleep",

        (ShellLang::ZhHans, "power.restart") => "重新启动",
        (ShellLang::ZhHant, "power.restart") => "重新啟動",
        (ShellLang::Ja, "power.restart") => "再起動",
        (ShellLang::En, "power.restart") => "Restart",

        (ShellLang::ZhHans, "power.restart_clean") => "重启",
        (ShellLang::ZhHant, "power.restart_clean") => "重新啟動",
        (ShellLang::Ja, "power.restart_clean") => "再起動",
        (ShellLang::En, "power.restart_clean") => "Restart",

        // === Desktop Context Menu ===
        (ShellLang::ZhHans, "desk.view") => "查看(V)",
        (ShellLang::ZhHant, "desk.view") => "檢視(V)",
        (ShellLang::Ja, "desk.view") => "表示(V)",
        (ShellLang::En, "desk.view") => "View",

        (ShellLang::ZhHans, "desk.view_large") => "大图标(R)",
        (ShellLang::ZhHant, "desk.view_large") => "大圖示(R)",
        (ShellLang::Ja, "desk.view_large") => "大アイコン(R)",
        (ShellLang::En, "desk.view_large") => "Large icons",

        (ShellLang::ZhHans, "desk.view_medium") => "中等图标(M)",
        (ShellLang::ZhHant, "desk.view_medium") => "中圖示(M)",
        (ShellLang::Ja, "desk.view_medium") => "中アイコン(M)",
        (ShellLang::En, "desk.view_medium") => "Medium icons",

        (ShellLang::ZhHans, "desk.view_small") => "小图标(N)",
        (ShellLang::ZhHant, "desk.view_small") => "小圖示(N)",
        (ShellLang::Ja, "desk.view_small") => "小アイコン(N)",
        (ShellLang::En, "desk.view_small") => "Small icons",

        (ShellLang::ZhHans, "desk.sort") => "排序方式(O)",
        (ShellLang::ZhHant, "desk.sort") => "排序方式(O)",
        (ShellLang::Ja, "desk.sort") => "並べ替え(O)",
        (ShellLang::En, "desk.sort") => "Sort by",

        (ShellLang::ZhHans, "desk.sort_name") => "名称",
        (ShellLang::ZhHant, "desk.sort_name") => "名稱",
        (ShellLang::Ja, "desk.sort_name") => "名前",
        (ShellLang::En, "desk.sort_name") => "Name",

        (ShellLang::ZhHans, "desk.sort_kind") => "项目类型",
        (ShellLang::ZhHant, "desk.sort_kind") => "項目類型",
        (ShellLang::Ja, "desk.sort_kind") => "項目の種類",
        (ShellLang::En, "desk.sort_kind") => "Item type",

        (ShellLang::ZhHans, "desk.sort_modified") => "修改日期",
        (ShellLang::ZhHant, "desk.sort_modified") => "修改日期",
        (ShellLang::Ja, "desk.sort_modified") => "更新日時",
        (ShellLang::En, "desk.sort_modified") => "Date modified",

        (ShellLang::ZhHans, "desk.refresh") => "刷新(E)",
        (ShellLang::ZhHant, "desk.refresh") => "重新整理(E)",
        (ShellLang::Ja, "desk.refresh") => "最新の情報に更新(E)",
        (ShellLang::En, "desk.refresh") => "Refresh",

        (ShellLang::ZhHans, "desk.new") => "新建(W)",
        (ShellLang::ZhHant, "desk.new") => "新增(W)",
        (ShellLang::Ja, "desk.new") => "新規作成(W)",
        (ShellLang::En, "desk.new") => "New",

        (ShellLang::ZhHans, "desk.new_folder") => "文件夹(F)",
        (ShellLang::ZhHant, "desk.new_folder") => "資料夾(F)",
        (ShellLang::Ja, "desk.new_folder") => "フォルダー(F)",
        (ShellLang::En, "desk.new_folder") => "Folder",

        (ShellLang::ZhHans, "desk.new_txt") => "文本文档",
        (ShellLang::ZhHant, "desk.new_txt") => "文字文件",
        (ShellLang::Ja, "desk.new_txt") => "テキスト ドキュメント",
        (ShellLang::En, "desk.new_txt") => "Text Document",

        (ShellLang::ZhHans, "desk.new_folder_stem") => "新建文件夹",
        (ShellLang::ZhHant, "desk.new_folder_stem") => "新增資料夾",
        (ShellLang::Ja, "desk.new_folder_stem") => "新しいフォルダー",
        (ShellLang::En, "desk.new_folder_stem") => "New folder",

        (ShellLang::ZhHans, "desk.new_txt_stem") => "新建文本文档",
        (ShellLang::ZhHant, "desk.new_txt_stem") => "新增文字文件",
        (ShellLang::Ja, "desk.new_txt_stem") => "新しいテキスト ドキュメント",
        (ShellLang::En, "desk.new_txt_stem") => "New Text Document",

        (ShellLang::ZhHans, "desk.open_cmd") => "在此处打开命令窗口",
        (ShellLang::ZhHant, "desk.open_cmd") => "在此開啟命令視窗",
        (ShellLang::Ja, "desk.open_cmd") => "ここでコマンド ウィンドウを開く",
        (ShellLang::En, "desk.open_cmd") => "Open command window here",

        (ShellLang::ZhHans, "desk.open_ps_admin") => "在终端中打开 (管理员)",
        (ShellLang::ZhHant, "desk.open_ps_admin") => "在終端機中開啟 (系統管理員)",
        (ShellLang::Ja, "desk.open_ps_admin") => "ターミナルで開く (管理者)",
        (ShellLang::En, "desk.open_ps_admin") => "Open in Terminal (Admin)",

        (ShellLang::ZhHans, "desk.display_settings") => "显示设置(D)",
        (ShellLang::ZhHant, "desk.display_settings") => "顯示設定(D)",
        (ShellLang::Ja, "desk.display_settings") => "ディスプレイ設定(D)",
        (ShellLang::En, "desk.display_settings") => "Display settings",

        (ShellLang::ZhHans, "desk.personalize") => "个性化(R)",
        (ShellLang::ZhHant, "desk.personalize") => "個人化(R)",
        (ShellLang::Ja, "desk.personalize") => "個人用設定(R)",
        (ShellLang::En, "desk.personalize") => "Personalize",

        (ShellLang::ZhHans, "desk.open") => "打开(O)",
        (ShellLang::ZhHant, "desk.open") => "開啟(O)",
        (ShellLang::Ja, "desk.open") => "開く(O)",
        (ShellLang::En, "desk.open") => "Open",

        (ShellLang::ZhHans, "desk.edit_notepad") => "使用 Notepad3 编辑",
        (ShellLang::ZhHant, "desk.edit_notepad") => "使用 Notepad3 編輯",
        (ShellLang::Ja, "desk.edit_notepad") => "Notepad3 で編集",
        (ShellLang::En, "desk.edit_notepad") => "Edit with Notepad3",

        (ShellLang::ZhHans, "desk.reveal_arke") => "在文件资源管理器中定位",
        (ShellLang::ZhHant, "desk.reveal_arke") => "在檔案總管中顯示",
        (ShellLang::Ja, "desk.reveal_arke") => "エクスプローラーで表示",
        (ShellLang::En, "desk.reveal_arke") => "Show in File Explorer",

        (ShellLang::ZhHans, "desk.copy_path") => "复制文件地址(A)",
        (ShellLang::ZhHant, "desk.copy_path") => "複製路徑(A)",
        (ShellLang::Ja, "desk.copy_path") => "パスのコピー(A)",
        (ShellLang::En, "desk.copy_path") => "Copy as path",

        (ShellLang::ZhHans, "desk.regsvr") => "注册组件 (regsvr32)",
        (ShellLang::ZhHant, "desk.regsvr") => "註冊元件 (regsvr32)",
        (ShellLang::Ja, "desk.regsvr") => "コンポーネント登録 (regsvr32)",
        (ShellLang::En, "desk.regsvr") => "Register (regsvr32)",

        (ShellLang::ZhHans, "desk.unregsvr") => "反注册组件 (regsvr32 /u)",
        (ShellLang::ZhHant, "desk.unregsvr") => "取消註冊元件 (regsvr32 /u)",
        (ShellLang::Ja, "desk.unregsvr") => "コンポーネント登録解除 (regsvr32 /u)",
        (ShellLang::En, "desk.unregsvr") => "Unregister (regsvr32 /u)",

        (ShellLang::ZhHans, "desk.delete") => "删除(D)",
        (ShellLang::ZhHant, "desk.delete") => "刪除(D)",
        (ShellLang::Ja, "desk.delete") => "削除(D)",
        (ShellLang::En, "desk.delete") => "Delete",

        (ShellLang::ZhHans, "desk.properties") => "属性(R)",
        (ShellLang::ZhHant, "desk.properties") => "內容(R)",
        (ShellLang::Ja, "desk.properties") => "プロパティ(R)",
        (ShellLang::En, "desk.properties") => "Properties",

        (ShellLang::ZhHans, "desk.safe_mode") => "安全模式",
        (ShellLang::ZhHant, "desk.safe_mode") => "安全模式",
        (ShellLang::Ja, "desk.safe_mode") => "セーフ モード",
        (ShellLang::En, "desk.safe_mode") => "Safe Mode",

        // === Flyouts ===
        (ShellLang::ZhHans, "flyout.title") => "系统面板",
        (ShellLang::ZhHant, "flyout.title") => "系統面板",
        (ShellLang::Ja, "flyout.title") => "システム パネル",
        (ShellLang::En, "flyout.title") => "System Flyout",

        (ShellLang::ZhHans, "flyout.vol_muted") => "扬声器 (已静音)",
        (ShellLang::ZhHant, "flyout.vol_muted") => "喇叭 (已靜音)",
        (ShellLang::Ja, "flyout.vol_muted") => "スピーカー (ミュート)",
        (ShellLang::En, "flyout.vol_muted") => "Speakers (Muted)",

        (ShellLang::ZhHans, "flyout.vol_master") => "主音量",
        (ShellLang::ZhHant, "flyout.vol_master") => "主音量",
        (ShellLang::Ja, "flyout.vol_master") => "マスター音量",
        (ShellLang::En, "flyout.vol_master") => "Master Volume",

        (ShellLang::ZhHans, "flyout.unmute") => "取消静音",
        (ShellLang::ZhHant, "flyout.unmute") => "取消靜音",
        (ShellLang::Ja, "flyout.unmute") => "ミュート解除",
        (ShellLang::En, "flyout.unmute") => "Unmute",

        (ShellLang::ZhHans, "flyout.mute") => "静音",
        (ShellLang::ZhHant, "flyout.mute") => "靜音",
        (ShellLang::Ja, "flyout.mute") => "ミュート",
        (ShellLang::En, "flyout.mute") => "Mute",

        (ShellLang::ZhHans, "flyout.sound_settings") => "声音设置",
        (ShellLang::ZhHant, "flyout.sound_settings") => "音效設定",
        (ShellLang::Ja, "flyout.sound_settings") => "サウンド設定",
        (ShellLang::En, "flyout.sound_settings") => "Sound settings",

        (ShellLang::ZhHans, "flyout.sound_panel") => "声音控制面板",
        (ShellLang::ZhHant, "flyout.sound_panel") => "音效控制台",
        (ShellLang::Ja, "flyout.sound_panel") => "サウンド パネル",
        (ShellLang::En, "flyout.sound_panel") => "Sound panel",

        (ShellLang::ZhHans, "flyout.vol_no_device") => "没有音频输出设备",
        (ShellLang::ZhHant, "flyout.vol_no_device") => "沒有音訊輸出裝置",
        (ShellLang::Ja, "flyout.vol_no_device") => "オーディオ出力デバイスがありません",
        (ShellLang::En, "flyout.vol_no_device") => "No audio output device",

        (ShellLang::ZhHans, "flyout.vol_service") => "Windows 音频服务 (Audiosrv) 没有运行",
        (ShellLang::ZhHant, "flyout.vol_service") => "Windows 音訊服務 (Audiosrv) 沒有執行",
        (ShellLang::Ja, "flyout.vol_service") => "Audiosrv サービスが停止しています",
        (ShellLang::En, "flyout.vol_service") => "Windows Audio (Audiosrv) is not running",

        (ShellLang::ZhHans, "flyout.vol_failed") => "无法更改音量",
        (ShellLang::ZhHant, "flyout.vol_failed") => "無法變更音量",
        (ShellLang::Ja, "flyout.vol_failed") => "音量を変更できません",
        (ShellLang::En, "flyout.vol_failed") => "Can't change the volume",

        (ShellLang::ZhHans, "flyout.output_failed") => "无法切换输出设备",
        (ShellLang::ZhHant, "flyout.output_failed") => "無法切換輸出裝置",
        (ShellLang::Ja, "flyout.output_failed") => "出力デバイスを切り替えられません",
        (ShellLang::En, "flyout.output_failed") => "Can't switch the output device",

        (ShellLang::ZhHans, "flyout.asking") => "正在读取…",
        (ShellLang::ZhHant, "flyout.asking") => "正在讀取…",
        (ShellLang::Ja, "flyout.asking") => "読み込み中…",
        (ShellLang::En, "flyout.asking") => "Loading…",

        (ShellLang::ZhHans, "flyout.bt_header") => "蓝牙设备",
        (ShellLang::ZhHant, "flyout.bt_header") => "藍牙裝置",
        (ShellLang::Ja, "flyout.bt_header") => "Bluetooth デバイス",
        (ShellLang::En, "flyout.bt_header") => "Bluetooth",

        (ShellLang::ZhHans, "flyout.bt_adapters") => "适配器",
        (ShellLang::ZhHant, "flyout.bt_adapters") => "介面卡",
        (ShellLang::Ja, "flyout.bt_adapters") => "アダプター",
        (ShellLang::En, "flyout.bt_adapters") => "adapters",

        (ShellLang::ZhHans, "flyout.refresh") => "刷新",
        (ShellLang::ZhHant, "flyout.refresh") => "重新整理",
        (ShellLang::Ja, "flyout.refresh") => "更新",
        (ShellLang::En, "flyout.refresh") => "Refresh",

        (ShellLang::ZhHans, "flyout.bt_no_radio") => "没有可用的蓝牙适配器，或蓝牙已关闭",
        (ShellLang::ZhHant, "flyout.bt_no_radio") => "沒有可用的藍牙介面卡，或藍牙已關閉",
        (ShellLang::Ja, "flyout.bt_no_radio") => "Bluetooth アダプターがないか、オフです",
        (ShellLang::En, "flyout.bt_no_radio") => "No Bluetooth adapter, or Bluetooth is off",

        (ShellLang::ZhHans, "flyout.bt_service") => "蓝牙支持服务 (bthserv) 没有运行",
        (ShellLang::ZhHant, "flyout.bt_service") => "藍牙支援服務 (bthserv) 沒有執行",
        (ShellLang::Ja, "flyout.bt_service") => "bthserv サービスが停止しています",
        (ShellLang::En, "flyout.bt_service") => "Bluetooth service (bthserv) is not running",

        (ShellLang::ZhHans, "flyout.bt_no_devices") => "暂无已配对蓝牙设备",
        (ShellLang::ZhHant, "flyout.bt_no_devices") => "暫無已配對藍牙裝置",
        (ShellLang::Ja, "flyout.bt_no_devices") => "ペアリング済みデバイスはありません",
        (ShellLang::En, "flyout.bt_no_devices") => "No paired Bluetooth devices",

        (ShellLang::ZhHans, "flyout.bt_connected") => "已连接",
        (ShellLang::ZhHant, "flyout.bt_connected") => "已連線",
        (ShellLang::Ja, "flyout.bt_connected") => "接続済み",
        (ShellLang::En, "flyout.bt_connected") => "Connected",

        (ShellLang::ZhHans, "flyout.bt_paired") => "已配对",
        (ShellLang::ZhHant, "flyout.bt_paired") => "已配對",
        (ShellLang::Ja, "flyout.bt_paired") => "ペアリング済み",
        (ShellLang::En, "flyout.bt_paired") => "Paired",

        (ShellLang::ZhHans, "flyout.bt_settings") => "蓝牙设置",
        (ShellLang::ZhHant, "flyout.bt_settings") => "藍牙設定",
        (ShellLang::Ja, "flyout.bt_settings") => "Bluetooth 設定",
        (ShellLang::En, "flyout.bt_settings") => "Bluetooth Settings",

        (ShellLang::ZhHans, "flyout.bt_options") => "更多蓝牙选项",
        (ShellLang::ZhHant, "flyout.bt_options") => "更多藍牙選項",
        (ShellLang::Ja, "flyout.bt_options") => "その他のオプション",
        (ShellLang::En, "flyout.bt_options") => "More options",

        // === Taskbar Menus ===
        (ShellLang::ZhHans, "tb.winx_terminal") => "终端 (PowerShell)",
        (ShellLang::ZhHant, "tb.winx_terminal") => "終端機 (PowerShell)",
        (ShellLang::Ja, "tb.winx_terminal") => "ターミナル (PowerShell)",
        (ShellLang::En, "tb.winx_terminal") => "Terminal (PowerShell)",

        (ShellLang::ZhHans, "tb.winx_cmd_admin") => "命令提示符 (管理员)",
        (ShellLang::ZhHant, "tb.winx_cmd_admin") => "命令提示字元 (系統管理員)",
        (ShellLang::Ja, "tb.winx_cmd_admin") => "コマンド プロンプト (管理者)",
        (ShellLang::En, "tb.winx_cmd_admin") => "Command Prompt (Admin)",

        (ShellLang::ZhHans, "tb.winx_diskmgmt") => "磁盘管理",
        (ShellLang::ZhHant, "tb.winx_diskmgmt") => "磁碟管理",
        (ShellLang::Ja, "tb.winx_diskmgmt") => "ディスクの管理",
        (ShellLang::En, "tb.winx_diskmgmt") => "Disk Management",

        (ShellLang::ZhHans, "tb.winx_net") => "网络连接",
        (ShellLang::ZhHant, "tb.winx_net") => "網路連線",
        (ShellLang::Ja, "tb.winx_net") => "ネットワーク接続",
        (ShellLang::En, "tb.winx_net") => "Network Connections",

        // Win+X -> Settings' About page, named as in Windows' own Win+X menu.
        (ShellLang::ZhHans, "tb.winx_system") => "系统",
        (ShellLang::ZhHant, "tb.winx_system") => "系統",
        (ShellLang::Ja, "tb.winx_system") => "システム",
        (ShellLang::En, "tb.winx_system") => "System",

        (ShellLang::ZhHans, "tb.qe_home") => "打开主页 / 此电脑",
        (ShellLang::ZhHant, "tb.qe_home") => "開啟首頁 / 本機",
        (ShellLang::Ja, "tb.qe_home") => "ホーム / PC を開く",
        (ShellLang::En, "tb.qe_home") => "Open Home / This PC",

        (ShellLang::ZhHans, "tb.qe_c") => "打开本地磁盘 (C:)",
        (ShellLang::ZhHant, "tb.qe_c") => "開啟本機磁碟 (C:)",
        (ShellLang::Ja, "tb.qe_c") => "ローカル ディスク (C:) を開く",
        (ShellLang::En, "tb.qe_c") => "Open Local Disk (C:)",

        (ShellLang::ZhHans, "tb.qe_user") => "打开用户文件夹",
        (ShellLang::ZhHant, "tb.qe_user") => "開啟使用者資料夾",
        (ShellLang::Ja, "tb.qe_user") => "ユーザー フォルダーを開く",
        (ShellLang::En, "tb.qe_user") => "Open User Folder",

        (ShellLang::ZhHans, "tb.qe_recycle") => "打开回收站",
        (ShellLang::ZhHant, "tb.qe_recycle") => "開啟資源回收筒",
        (ShellLang::Ja, "tb.qe_recycle") => "ごみ箱を開く",
        (ShellLang::En, "tb.qe_recycle") => "Open Recycle Bin",

        (ShellLang::ZhHans, "tb.restore") => "还原(R)",
        (ShellLang::ZhHant, "tb.restore") => "還原(R)",
        (ShellLang::Ja, "tb.restore") => "元のサイズに戻す(R)",
        (ShellLang::En, "tb.restore") => "Restore",

        (ShellLang::ZhHans, "tb.minimize") => "最小化(N)",
        (ShellLang::ZhHant, "tb.minimize") => "最小化(N)",
        (ShellLang::Ja, "tb.minimize") => "最小化(N)",
        (ShellLang::En, "tb.minimize") => "Minimize",

        (ShellLang::ZhHans, "tb.maximize") => "最大化(X)",
        (ShellLang::ZhHant, "tb.maximize") => "最大化(X)",
        (ShellLang::Ja, "tb.maximize") => "最大化(X)",
        (ShellLang::En, "tb.maximize") => "Maximize",

        (ShellLang::ZhHans, "tb.close") => "关闭窗口(C)",
        (ShellLang::ZhHant, "tb.close") => "關閉視窗(C)",
        (ShellLang::Ja, "tb.close") => "ウィンドウを閉じる(C)",
        (ShellLang::En, "tb.close") => "Close window",

        (ShellLang::ZhHans, "tb.end_task") => "结束任务",
        (ShellLang::ZhHant, "tb.end_task") => "結束工作",
        (ShellLang::Ja, "tb.end_task") => "タスクの終了",
        (ShellLang::En, "tb.end_task") => "End task",

        (ShellLang::ZhHans, "tb.taskmgr") => "任务管理器(K)",
        (ShellLang::ZhHant, "tb.taskmgr") => "工作管理員(K)",
        (ShellLang::Ja, "tb.taskmgr") => "タスク マネージャー(K)",
        (ShellLang::En, "tb.taskmgr") => "Task Manager",

        (ShellLang::ZhHans, "tb.show_desktop") => "显示桌面(S)",
        (ShellLang::ZhHant, "tb.show_desktop") => "顯示桌面(S)",
        (ShellLang::Ja, "tb.show_desktop") => "デスクトップを表示(S)",
        (ShellLang::En, "tb.show_desktop") => "Show the desktop",

        (ShellLang::ZhHans, "tb.refresh_shell") => "刷新桌面与任务栏",
        (ShellLang::ZhHant, "tb.refresh_shell") => "重新整理桌面與工作列",
        (ShellLang::Ja, "tb.refresh_shell") => "デスクトップとタスクバーを更新",
        (ShellLang::En, "tb.refresh_shell") => "Refresh Desktop & Taskbar",

        (ShellLang::ZhHans, "tb.taskbar_settings") => "任务栏设置",
        (ShellLang::ZhHant, "tb.taskbar_settings") => "工作列設定",
        (ShellLang::Ja, "tb.taskbar_settings") => "タスクバーの設定",
        (ShellLang::En, "tb.taskbar_settings") => "Taskbar settings",

        // === Run Dialog ===
        (ShellLang::ZhHans, "run.title") => "运行",
        (ShellLang::ZhHant, "run.title") => "執行",
        (ShellLang::Ja, "run.title") => "ファイル名を指定して実行",
        (ShellLang::En, "run.title") => "Run",

        (ShellLang::ZhHans, "run.prompt") => "请键入程序、文件夹、文档或 Internet 资源的名称，Windows 将为你打开它。",
        (ShellLang::ZhHant, "run.prompt") => "請輸入程式、資料夾、文件或網際網路資源的名稱，Windows 將為您開啟它。",
        (ShellLang::Ja, "run.prompt") => "開くプログラム、フォルダー、ドキュメント、またはインターネット リソースの名前を入力してください。",
        (ShellLang::En, "run.prompt") => "Type the name of a program, folder, document, or Internet resource, and Windows will open it for you.",

        // === Pure-Win32 Fallback File Browser ===
        (ShellLang::ZhHans, "fb.devices_drives") => "设备和驱动器",
        (ShellLang::ZhHant, "fb.devices_drives") => "裝置和磁碟機",
        (ShellLang::Ja, "fb.devices_drives") => "デバイスとドライブ",
        (ShellLang::En, "fb.devices_drives") => "Devices and drives",

        (ShellLang::ZhHans, "fb.quick_access") => "快速访问",
        (ShellLang::ZhHant, "fb.quick_access") => "快速存取",
        (ShellLang::Ja, "fb.quick_access") => "クイック アクセス",
        (ShellLang::En, "fb.quick_access") => "Quick Access",

        (ShellLang::ZhHans, "fb.desktop") => "桌面",
        (ShellLang::ZhHant, "fb.desktop") => "桌面",
        (ShellLang::Ja, "fb.desktop") => "デスクトップ",
        (ShellLang::En, "fb.desktop") => "Desktop",

        (ShellLang::ZhHans, "fb.downloads") => "下载",
        (ShellLang::ZhHant, "fb.downloads") => "下載",
        (ShellLang::Ja, "fb.downloads") => "ダウンロード",
        (ShellLang::En, "fb.downloads") => "Downloads",

        (ShellLang::ZhHans, "fb.documents") => "文档",
        (ShellLang::ZhHant, "fb.documents") => "文件",
        (ShellLang::Ja, "fb.documents") => "ドキュメント",
        (ShellLang::En, "fb.documents") => "Documents",

        (ShellLang::ZhHans, "fb.pictures") => "图片",
        (ShellLang::ZhHant, "fb.pictures") => "圖片",
        (ShellLang::Ja, "fb.pictures") => "ピクチャ",
        (ShellLang::En, "fb.pictures") => "Pictures",

        (ShellLang::ZhHans, "fb.local_disk") => "本地磁盘",
        (ShellLang::ZhHant, "fb.local_disk") => "本機磁碟",
        (ShellLang::Ja, "fb.local_disk") => "ローカル ディスク",
        (ShellLang::En, "fb.local_disk") => "Local Disk",

        (ShellLang::ZhHans, "fb.removable_disk") => "可移动磁盘",
        (ShellLang::ZhHant, "fb.removable_disk") => "卸除式磁碟",
        (ShellLang::Ja, "fb.removable_disk") => "リムーバブル ディスク",
        (ShellLang::En, "fb.removable_disk") => "Removable Disk",

        (ShellLang::ZhHans, "fb.optical_drive") => "DVD 驱动器",
        (ShellLang::ZhHant, "fb.optical_drive") => "DVD 光碟機",
        (ShellLang::Ja, "fb.optical_drive") => "DVD ドライブ",
        (ShellLang::En, "fb.optical_drive") => "DVD Drive",

        (ShellLang::ZhHans, "fb.network_drive") => "网络驱动器",
        (ShellLang::ZhHant, "fb.network_drive") => "網路磁碟機",
        (ShellLang::Ja, "fb.network_drive") => "ネットワーク ドライブ",
        (ShellLang::En, "fb.network_drive") => "Network Drive",

        (ShellLang::ZhHans, "fb.ram_disk") => "RAM 磁盘",
        (ShellLang::ZhHant, "fb.ram_disk") => "RAM 磁碟",
        (ShellLang::Ja, "fb.ram_disk") => "RAM ディスク",
        (ShellLang::En, "fb.ram_disk") => "RAM Disk",

        (ShellLang::ZhHans, "fb.no_media") => "无介质 (请插入光盘或存储卡)",
        (ShellLang::ZhHant, "fb.no_media") => "無媒體 (請插入光碟或記憶卡)",
        (ShellLang::Ja, "fb.no_media") => "メディアなし",
        (ShellLang::En, "fb.no_media") => "No media inserted",

        (ShellLang::ZhHans, "fb.raw_volume") => "未格式化 (RAW 分区)",
        (ShellLang::ZhHant, "fb.raw_volume") => "未格式化 (RAW 分割區)",
        (ShellLang::Ja, "fb.raw_volume") => "未フォーマット (RAW)",
        (ShellLang::En, "fb.raw_volume") => "Unformatted (RAW)",

        (ShellLang::ZhHans, "fb.bitlocker_locked") => "BitLocker 已锁定",
        (ShellLang::ZhHant, "fb.bitlocker_locked") => "BitLocker 已鎖定",
        (ShellLang::Ja, "fb.bitlocker_locked") => "BitLocker ロック中",
        (ShellLang::En, "fb.bitlocker_locked") => "BitLocker Locked",

        (ShellLang::ZhHans, "fb.unreadable") => "无法读取 (磁盘可能已损坏)",
        (ShellLang::ZhHant, "fb.unreadable") => "無法讀取 (磁碟可能已損毀)",
        (ShellLang::Ja, "fb.unreadable") => "読み取れません",
        (ShellLang::En, "fb.unreadable") => "Can't be read",

        (ShellLang::ZhHans, "fb.col_name") => "名称",
        (ShellLang::ZhHant, "fb.col_name") => "名稱",
        (ShellLang::Ja, "fb.col_name") => "名前",
        (ShellLang::En, "fb.col_name") => "Name",

        (ShellLang::ZhHans, "fb.col_modified") => "修改日期",
        (ShellLang::ZhHant, "fb.col_modified") => "修改日期",
        (ShellLang::Ja, "fb.col_modified") => "更新日時",
        (ShellLang::En, "fb.col_modified") => "Date modified",

        (ShellLang::ZhHans, "fb.col_type") => "类型",
        (ShellLang::ZhHant, "fb.col_type") => "類型",
        (ShellLang::Ja, "fb.col_type") => "種類",
        (ShellLang::En, "fb.col_type") => "Type",

        (ShellLang::ZhHans, "fb.col_size") => "大小",
        (ShellLang::ZhHant, "fb.col_size") => "大小",
        (ShellLang::Ja, "fb.col_size") => "サイズ",
        (ShellLang::En, "fb.col_size") => "Size",

        (ShellLang::ZhHans, "fb.type_folder") => "文件夹",
        (ShellLang::ZhHant, "fb.type_folder") => "資料夾",
        (ShellLang::Ja, "fb.type_folder") => "フォルダー",
        (ShellLang::En, "fb.type_folder") => "File folder",

        (ShellLang::ZhHans, "fb.type_file") => "文件",
        (ShellLang::ZhHant, "fb.type_file") => "檔案",
        (ShellLang::Ja, "fb.type_file") => "ファイル",
        (ShellLang::En, "fb.type_file") => "File",

        (ShellLang::ZhHans, "fb.empty_folder") => "此文件夹为空",
        (ShellLang::ZhHant, "fb.empty_folder") => "此資料夾是空的",
        (ShellLang::Ja, "fb.empty_folder") => "このフォルダーは空です",
        (ShellLang::En, "fb.empty_folder") => "This folder is empty",

        (ShellLang::ZhHans, "fb.up") => "返回上一级",
        (ShellLang::ZhHant, "fb.up") => "回上一層",
        (ShellLang::Ja, "fb.up") => "上の階層へ",
        (ShellLang::En, "fb.up") => "Up one level",

        (ShellLang::ZhHans, "fb.mode_safe") => "安全模式 · 纯 Win32 浏览器",
        (ShellLang::ZhHant, "fb.mode_safe") => "安全模式 · 純 Win32 瀏覽器",
        (ShellLang::Ja, "fb.mode_safe") => "セーフ モード · Win32 ブラウザー",
        (ShellLang::En, "fb.mode_safe") => "Safe Mode · Win32 Browser",

        (ShellLang::ZhHans, "fb.mode_fallback") => "零显卡兼容模式 · 纯 Win32 浏览器",
        (ShellLang::ZhHant, "fb.mode_fallback") => "零顯卡相容模式 · 純 Win32 瀏覽器",
        (ShellLang::Ja, "fb.mode_fallback") => "互換モード · Win32 ブラウザー",
        (ShellLang::En, "fb.mode_fallback") => "Zero-GPU Fallback · Win32 Browser",

        // === S2C NTFS Security, Super-Admin Ownership & Run-as-Administrator ===
        (ShellLang::ZhHans, "sec.window_title") => "NTFS 权限管理",
        (ShellLang::ZhHant, "sec.window_title") => "NTFS 權限管理",
        (ShellLang::Ja, "sec.window_title") => "NTFS アクセス許可の管理",
        (ShellLang::En, "sec.window_title") => "NTFS Permissions",

        (ShellLang::ZhHans, "sec.ntfs_permissions") => "NTFS 权限管理",
        (ShellLang::ZhHant, "sec.ntfs_permissions") => "NTFS 權限管理",
        (ShellLang::Ja, "sec.ntfs_permissions") => "NTFS アクセス許可",
        (ShellLang::En, "sec.ntfs_permissions") => "NTFS Permissions",

        (ShellLang::ZhHans, "sec.take_ownership") => "获取超级管理员权限",
        (ShellLang::ZhHant, "sec.take_ownership") => "取得超級管理員權限",
        (ShellLang::Ja, "sec.take_ownership") => "特権管理者の所有権を取得",
        (ShellLang::En, "sec.take_ownership") => "Take Super Admin Ownership",

        (ShellLang::ZhHans, "sec.run_as_admin") => "以管理员身份运行",
        (ShellLang::ZhHant, "sec.run_as_admin") => "以系統管理員身分執行",
        (ShellLang::Ja, "sec.run_as_admin") => "管理者として実行",
        (ShellLang::En, "sec.run_as_admin") => "Run as administrator",

        (ShellLang::ZhHans, "sec.open_cmd_admin") => "在此处打开命令窗口 (管理员)",
        (ShellLang::ZhHant, "sec.open_cmd_admin") => "在此開啟命令視窗 (系統管理員)",
        (ShellLang::Ja, "sec.open_cmd_admin") => "ここでコマンド ウィンドウを開く (管理者)",
        (ShellLang::En, "sec.open_cmd_admin") => "Open command window here (Admin)",

        (ShellLang::ZhHans, "sec.open_ps_admin") => "在此处打开 PowerShell (管理员)",
        (ShellLang::ZhHant, "sec.open_ps_admin") => "在此開啟 PowerShell (系統管理員)",
        (ShellLang::Ja, "sec.open_ps_admin") => "ここで PowerShell を開く (管理者)",
        (ShellLang::En, "sec.open_ps_admin") => "Open PowerShell here (Admin)",

        (ShellLang::ZhHans, "sec.open_file_loc") => "打开文件所在的位置",
        (ShellLang::ZhHant, "sec.open_file_loc") => "開啟檔案位置",
        (ShellLang::Ja, "sec.open_file_loc") => "ファイルの場所を開く",
        (ShellLang::En, "sec.open_file_loc") => "Open file location",

        (ShellLang::ZhHans, "sec.card_title") => "安全 / NTFS 权限",
        (ShellLang::ZhHant, "sec.card_title") => "安全性 / NTFS 權限",
        (ShellLang::Ja, "sec.card_title") => "セキュリティ / NTFS アクセス許可",
        (ShellLang::En, "sec.card_title") => "Security / NTFS Permissions",

        (ShellLang::ZhHans, "sec.owner") => "所有者",
        (ShellLang::ZhHant, "sec.owner") => "擁有者",
        (ShellLang::Ja, "sec.owner") => "所有者",
        (ShellLang::En, "sec.owner") => "Owner",

        (ShellLang::ZhHans, "sec.set_admins") => "设为 Administrators",
        (ShellLang::ZhHant, "sec.set_admins") => "設為 Administrators",
        (ShellLang::Ja, "sec.set_admins") => "Administrators に設定",
        (ShellLang::En, "sec.set_admins") => "Set Administrators",

        (ShellLang::ZhHans, "sec.inheritance") => "权限继承",
        (ShellLang::ZhHant, "sec.inheritance") => "權限繼承",
        (ShellLang::Ja, "sec.inheritance") => "継承モード",
        (ShellLang::En, "sec.inheritance") => "Inheritance",

        (ShellLang::ZhHans, "sec.inh_enable") => "启用继承",
        (ShellLang::ZhHant, "sec.inh_enable") => "啟用繼承",
        (ShellLang::Ja, "sec.inh_enable") => "継承を有効化",
        (ShellLang::En, "sec.inh_enable") => "Enable",

        (ShellLang::ZhHans, "sec.inh_keep") => "禁用并保留",
        (ShellLang::ZhHant, "sec.inh_keep") => "停用並保留",
        (ShellLang::Ja, "sec.inh_keep") => "無効化(変換)",
        (ShellLang::En, "sec.inh_keep") => "Disable & Keep",

        (ShellLang::ZhHans, "sec.inh_remove") => "禁用并移除",
        (ShellLang::ZhHant, "sec.inh_remove") => "停用並移除",
        (ShellLang::Ja, "sec.inh_remove") => "無効化(削除)",
        (ShellLang::En, "sec.inh_remove") => "Disable & Remove",

        (ShellLang::ZhHans, "sec.principals") => "组或用户",
        (ShellLang::ZhHant, "sec.principals") => "群組或使用者",
        (ShellLang::Ja, "sec.principals") => "グループ名 / ユーザー名",
        (ShellLang::En, "sec.principals") => "Principals",

        (ShellLang::ZhHans, "sec.remove_principal") => "移除主体",
        (ShellLang::ZhHant, "sec.remove_principal") => "移除主體",
        (ShellLang::Ja, "sec.remove_principal") => "削除",
        (ShellLang::En, "sec.remove_principal") => "Remove",

        (ShellLang::ZhHans, "sec.deny_entry") => "拒绝条目 (Deny ACE)",
        (ShellLang::ZhHant, "sec.deny_entry") => "拒絕項目 (Deny ACE)",
        (ShellLang::Ja, "sec.deny_entry") => "拒否エントリ (Deny)",
        (ShellLang::En, "sec.deny_entry") => "Deny entry (Deny ACE)",

        (ShellLang::ZhHans, "sec.perm_full") => "完全控制",
        (ShellLang::ZhHant, "sec.perm_full") => "完全控制",
        (ShellLang::Ja, "sec.perm_full") => "フル コントロール",
        (ShellLang::En, "sec.perm_full") => "Full control",

        (ShellLang::ZhHans, "sec.perm_modify") => "修改",
        (ShellLang::ZhHant, "sec.perm_modify") => "修改",
        (ShellLang::Ja, "sec.perm_modify") => "変更",
        (ShellLang::En, "sec.perm_modify") => "Modify",

        (ShellLang::ZhHans, "sec.perm_rx") => "读取和执行",
        (ShellLang::ZhHant, "sec.perm_rx") => "讀取及執行",
        (ShellLang::Ja, "sec.perm_rx") => "読み取りと実行",
        (ShellLang::En, "sec.perm_rx") => "Read & execute",

        (ShellLang::ZhHans, "sec.perm_list") => "列出文件夹内容",
        (ShellLang::ZhHant, "sec.perm_list") => "列出資料夾內容",
        (ShellLang::Ja, "sec.perm_list") => "フォルダーの内容の一覧表示",
        (ShellLang::En, "sec.perm_list") => "List folder contents",

        (ShellLang::ZhHans, "sec.perm_read") => "读取",
        (ShellLang::ZhHant, "sec.perm_read") => "讀取",
        (ShellLang::Ja, "sec.perm_read") => "読み取り",
        (ShellLang::En, "sec.perm_read") => "Read",

        (ShellLang::ZhHans, "sec.perm_write") => "写入",
        (ShellLang::ZhHant, "sec.perm_write") => "寫入",
        (ShellLang::Ja, "sec.perm_write") => "書き込み",
        (ShellLang::En, "sec.perm_write") => "Write",

        (ShellLang::ZhHans, "sec.perm_special") => "包含特殊权限",
        (ShellLang::ZhHant, "sec.perm_special") => "包含特殊權限",
        (ShellLang::Ja, "sec.perm_special") => "特殊なアクセス許可あり",
        (ShellLang::En, "sec.perm_special") => "Special permissions active",

        (ShellLang::ZhHans, "sec.recursive_apply") => "递归应用到所有子目录与文件（自动跳过重解析点）",
        (ShellLang::ZhHant, "sec.recursive_apply") => "遞迴套用到所有子目錄與檔案（自動略過重解析點）",
        (ShellLang::Ja, "sec.recursive_apply") => "サブフォルダーとファイルに再帰適用 (ジャンクション除外)",
        (ShellLang::En, "sec.recursive_apply") => "Apply recursively to subfolders & files (skips junctions)",

        (ShellLang::ZhHans, "sec.apply_now") => "立即应用权限",
        (ShellLang::ZhHant, "sec.apply_now") => "立即套用權限",
        (ShellLang::Ja, "sec.apply_now") => "アクセス許可を適用",
        (ShellLang::En, "sec.apply_now") => "Apply Permissions",

        (ShellLang::ZhHans, "sec.standalone_btn") => "独立权限窗口",
        (ShellLang::ZhHant, "sec.standalone_btn") => "獨立權限視窗",
        (ShellLang::Ja, "sec.standalone_btn") => "独立権限ウィンドウ",
        (ShellLang::En, "sec.standalone_btn") => "Standalone Window",

        (ShellLang::ZhHans, "sec.win_sec_tab") => "Windows 原生安全页",
        (ShellLang::ZhHant, "sec.win_sec_tab") => "Windows 原生安全性頁",
        (ShellLang::Ja, "sec.win_sec_tab") => "Windows セキュリティ タブ",
        (ShellLang::En, "sec.win_sec_tab") => "Windows Security Tab",

        (ShellLang::ZhHans, "sec.adv_acl_btn") => "高级安全设置",
        (ShellLang::ZhHant, "sec.adv_acl_btn") => "進階安全性設定",
        (ShellLang::Ja, "sec.adv_acl_btn") => "セキュリティの詳細設定",
        (ShellLang::En, "sec.adv_acl_btn") => "Advanced Security",

        (ShellLang::ZhHans, "sec.applied_ok") => "NTFS 权限已成功写入磁盘",
        (ShellLang::ZhHant, "sec.applied_ok") => "NTFS 權限已成功寫入磁碟",
        (ShellLang::Ja, "sec.applied_ok") => "NTFS アクセス許可を適用しました",
        (ShellLang::En, "sec.applied_ok") => "NTFS permissions applied",

        // R3: new keys live in per-team tables (`l10n_r3_*.rs`) so parallel work never collides.
        _ => super::l10n_r3_desktop::lookup(lang, key)
            .or_else(|| super::l10n_r3_taskbar::lookup(lang, key))
            .or_else(|| super::l10n_r3_misc::lookup(lang, key))
            .unwrap_or(""),
    }
}

/// Complete 4-language (`ZhHans` / `ZhHant` / `Ja` / `En`) localization table for all built-in
/// Windows Start Menu (`System Tools`, `Administrative Tools`, `Accessories`, `Accessibility`,
/// `Windows PowerShell`) `.lnk` shortcut stems and raw executable/snap-in stems.
/// Ensures zero English `.lnk` leakage even when `desktop.ini` or MUI `.mui` files are stripped.
pub fn localize_shortcut_stem(stem: &str, lang: ShellLang) -> Option<&'static str> {
    // `(aliases, zh_hans, zh_hant, ja, en)`
    const TABLE: &[(&[&str], &str, &str, &str, &str)] = &[
        (
            &["Administrative Tools", "Windows Administrative Tools", "Windows Tools"],
            "管理工具",
            "系統管理工具",
            "管理ツール",
            "Administrative Tools",
        ),
        (
            &["Calculator", "calc", "win32calc"],
            "计算器",
            "小算盤",
            "電卓",
            "Calculator",
        ),
        (
            &["Character Map", "charmap"],
            "字符映射表",
            "字元對應表",
            "文字コード表",
            "Character Map",
        ),
        (
            &["Command Prompt", "cmd"],
            "命令提示符",
            "命令提示字元",
            "コマンド プロンプト",
            "Command Prompt",
        ),
        (
            &["Component Services", "comexp", "dcomcnfg"],
            "组件服务",
            "元件服務",
            "コンポーネント サービス",
            "Component Services",
        ),
        (
            &["Computer Management", "compmgmt"],
            "计算机管理",
            "電腦管理",
            "コンピューターの管理",
            "Computer Management",
        ),
        (
            &["Control Panel", "control"],
            "控制面板",
            "控制台",
            "コントロール パネル",
            "Control Panel",
        ),
        (
            &["dfrgui", "Defragment and Optimize Drives", "Optimize Drives"],
            "碎片整理和优化驱动器",
            "重組並最佳化磁碟機",
            "ドライブのデフラグと最適化",
            "Defragment and Optimize Drives",
        ),
        (
            &["Disk Cleanup", "cleanmgr"],
            "磁盘清理",
            "磁碟清理",
            "ディスク クリーンアップ",
            "Disk Cleanup",
        ),
        (
            &["Event Viewer", "eventvwr"],
            "事件查看器",
            "事件檢視器",
            "イベント ビューアー",
            "Event Viewer",
        ),
        (
            &["File Explorer", "Windows Explorer", "explorer"],
            "文件资源管理器",
            "檔案總管",
            "エクスプローラー",
            "File Explorer",
        ),
        (
            &["iSCSI Initiator", "iscsicpl"],
            "iSCSI 发起程序",
            "iSCSI 啟動器",
            "iSCSI イニシエーター",
            "iSCSI Initiator",
        ),
        (
            &["Local Security Policy", "secpol"],
            "本地安全策略",
            "本機安全性原則",
            "ローカル セキュリティ ポリシー",
            "Local Security Policy",
        ),
        (
            &["Memory Diagnostics", "Windows Memory Diagnostic", "mdsched"],
            "Windows 内存诊断",
            "Windows 記憶體診斷",
            "Windows メモリ診断",
            "Windows Memory Diagnostic",
        ),
        (
            &["ODBC Data Sources", "odbcad32"],
            "ODBC 数据源",
            "ODBC 資料來源",
            "ODBC データ ソース",
            "ODBC Data Sources",
        ),
        (
            &["ODBC Data Sources (64-bit)"],
            "ODBC 数据源 (64 位)",
            "ODBC 資料來源 (64 位元)",
            "ODBC データ ソース (64 ビット)",
            "ODBC Data Sources (64-bit)",
        ),
        (
            &["ODBC Data Sources (32-bit)"],
            "ODBC 数据源 (32 位)",
            "ODBC 資料來源 (32 位元)",
            "ODBC データ ソース (32 ビット)",
            "ODBC Data Sources (32-bit)",
        ),
        (
            &["Performance Monitor", "perfmon"],
            "性能监视器",
            "效能監視器",
            "パフォーマンス モニター",
            "Performance Monitor",
        ),
        (
            &["Print Management", "printmanagement"],
            "打印管理",
            "列印管理",
            "印刷の管理",
            "Print Management",
        ),
        (
            &["Recovery Drive", "recoverydrive"],
            "恢复驱动器",
            "修復磁碟機",
            "回復ドライブ",
            "Recovery Drive",
        ),
        (
            &["Registry Editor", "regedit"],
            "注册表编辑器",
            "登錄編輯程式",
            "レジストリ エディター",
            "Registry Editor",
        ),
        (
            &["Remote Desktop Connection", "mstsc"],
            "远程桌面连接",
            "遠端桌面連線",
            "リモート デスクトップ接続",
            "Remote Desktop Connection",
        ),
        (
            &["Resource Monitor", "resmon"],
            "资源监视器",
            "資源監視器",
            "リソース モニター",
            "Resource Monitor",
        ),
        (
            &["Run"],
            "运行",
            "執行",
            "ファイル名を指定して実行",
            "Run",
        ),
        (
            &["Services", "services"],
            "服务",
            "服務",
            "サービス",
            "Services",
        ),
        (
            &["Steps Recorder", "psr"],
            "步骤记录器",
            "步驟收錄程式",
            "ステップ記録ツール",
            "Steps Recorder",
        ),
        (
            &["System Configuration", "msconfig"],
            "系统配置",
            "系統設定",
            "システム構成",
            "System Configuration",
        ),
        (
            &["System Information", "msinfo32"],
            "系统信息",
            "系統資訊",
            "システム情報",
            "System Information",
        ),
        (
            &["Task Manager", "taskmgr"],
            "任务管理器",
            "工作管理員",
            "タスク マネージャー",
            "Task Manager",
        ),
        (
            &["Task Scheduler", "taskschd"],
            "任务计划程序",
            "工作排程器",
            "タスク スケジューラ",
            "Task Scheduler",
        ),
        (
            &[
                "Windows Defender Firewall with Advanced Security",
                "Windows Firewall with Advanced Security",
                "wf",
            ],
            "高级安全 Windows Defender 防火墙",
            "具有進階安全性的 Windows Defender 防火牆",
            "セキュリティが強化された Windows Defender ファイアウォール",
            "Windows Defender Firewall with Advanced Security",
        ),
        (
            &["Windows PowerShell", "powershell"],
            "Windows PowerShell",
            "Windows PowerShell",
            "Windows PowerShell",
            "Windows PowerShell",
        ),
        (
            &["Windows PowerShell (x86)"],
            "Windows PowerShell (x86)",
            "Windows PowerShell (x86)",
            "Windows PowerShell (x86)",
            "Windows PowerShell (x86)",
        ),
        (
            &["Windows PowerShell ISE", "powershell_ise"],
            "Windows PowerShell ISE",
            "Windows PowerShell ISE",
            "Windows PowerShell ISE",
            "Windows PowerShell ISE",
        ),
        (
            &["Windows PowerShell ISE (x86)"],
            "Windows PowerShell ISE (x86)",
            "Windows PowerShell ISE (x86)",
            "Windows PowerShell ISE (x86)",
            "Windows PowerShell ISE (x86)",
        ),
        (
            &["Notepad", "notepad"],
            "记事本",
            "記事本",
            "メモ帳",
            "Notepad",
        ),
        (
            &["Paint", "mspaint"],
            "画图",
            "小畫家",
            "ペイント",
            "Paint",
        ),
        (
            &["Snipping Tool", "snippingtool"],
            "截图工具",
            "剪取工具",
            "Snipping Tool",
            "Snipping Tool",
        ),
        (
            &["Magnifier", "magnify"],
            "放大镜",
            "放大鏡",
            "拡大鏡",
            "Magnifier",
        ),
        (
            &["Narrator", "narrator"],
            "讲述人",
            "朗讀程式",
            "ナレーター",
            "Narrator",
        ),
        (
            &["On-Screen Keyboard", "osk"],
            "屏幕键盘",
            "螢幕小鍵盤",
            "スクリーン キーボード",
            "On-Screen Keyboard",
        ),
        (
            &["Device Manager", "devmgmt"],
            "设备管理器",
            "裝置管理員",
            "デバイス マネージャー",
            "Device Manager",
        ),
        (
            &["Disk Management", "diskmgmt"],
            "磁盘管理",
            "磁碟管理",
            "ディスクの管理",
            "Disk Management",
        ),
        (
            &["Windows Features", "OptionalFeatures"],
            "Windows 功能",
            "Windows 功能",
            "Windows の機能",
            "Windows Features",
        ),
        (
            &["WordPad", "wordpad"],
            "写字板",
            "WordPad",
            "ワードパッド",
            "WordPad",
        ),
        (
            &["Windows Terminal", "Terminal", "wt"],
            "终端",
            "終端機",
            "ターミナル",
            "Terminal",
        ),
        (
            &["Windows Security"],
            "Windows 安全中心",
            "Windows 安全性",
            "Windows セキュリティ",
            "Windows Security",
        ),
        (
            &["Quick Assist"],
            "快速助手",
            "快速助手",
            "クイック アシスト",
            "Quick Assist",
        ),
        (
            &["Windows Media Player", "wmplayer"],
            "Windows Media Player",
            "Windows Media Player",
            "Windows Media Player",
            "Windows Media Player",
        ),
        (
            &["Hyper-V Manager", "virtmgmt"],
            "Hyper-V 管理器",
            "Hyper-V 管理員",
            "Hyper-V マネージャー",
            "Hyper-V Manager",
        ),
    ];

    let trimmed = stem.trim();
    let trimmed = trimmed
        .strip_suffix(".lnk")
        .or_else(|| trimmed.strip_suffix(".LNK"))
        .or_else(|| trimmed.strip_suffix(".exe"))
        .or_else(|| trimmed.strip_suffix(".EXE"))
        .or_else(|| trimmed.strip_suffix(".msc"))
        .or_else(|| trimmed.strip_suffix(".MSC"))
        .unwrap_or(trimmed);

    for &(aliases, zh_hans, zh_hant, ja, en) in TABLE {
        if aliases.iter().any(|a| a.eq_ignore_ascii_case(trimmed))
            || [zh_hans, zh_hant, ja, en].contains(&trimmed)
            || super::l10n_ko::shortcut(en) == Some(trimmed) {
            return Some(match lang {
                ShellLang::ZhHans => zh_hans,
                ShellLang::ZhHant => zh_hant,
                ShellLang::Ja => ja,
                ShellLang::Ko => super::l10n_ko::shortcut(en).unwrap_or(en),
                ShellLang::En => en,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_langids_accurately() {
        assert_eq!(from_langid(0x0804), ShellLang::ZhHans); // zh-CN
        assert_eq!(from_langid(0x1004), ShellLang::ZhHans); // zh-SG
        assert_eq!(from_langid(0x0404), ShellLang::ZhHant); // zh-TW
        assert_eq!(from_langid(0x0C04), ShellLang::ZhHant); // zh-HK
        assert_eq!(from_langid(0x0411), ShellLang::Ja);     // ja-JP
        assert_eq!(from_langid(0x0409), ShellLang::En);     // en-US
        assert_eq!(from_langid(0x0407), ShellLang::En);     // de-DE -> English fallback
    }

    #[test]
    fn every_language_has_settings_and_no_empty_core_labels() {
        let keys = [
            "start.window_title",
            "start.pinned",
            "start.all_programs",
            "start.search_results",
            "place.settings",
            "place.control_panel",
            "place.bluetooth",
            "desk.view",
            "desk.display_settings",
            "desk.personalize",
            "sec.window_title",
            "sec.ntfs_permissions",
            "sec.take_ownership",
            "sec.run_as_admin",
            "sec.open_cmd_admin",
            "sec.open_ps_admin",
            "sec.open_file_loc",
            "sec.card_title",
            "sec.owner",
            "sec.set_admins",
            "sec.inheritance",
            "sec.inh_enable",
            "sec.inh_keep",
            "sec.inh_remove",
            "sec.principals",
            "sec.remove_principal",
            "sec.deny_entry",
            "sec.perm_full",
            "sec.perm_modify",
            "sec.perm_rx",
            "sec.perm_list",
            "sec.perm_read",
            "sec.perm_write",
            "sec.perm_special",
            "sec.recursive_apply",
            "sec.apply_now",
            "sec.standalone_btn",
            "sec.win_sec_tab",
            "sec.adv_acl_btn",
            "sec.applied_ok",
        ];
        for lang in [ShellLang::ZhHans, ShellLang::ZhHant, ShellLang::Ja, ShellLang::En] {
            for key in keys {
                let s = tr_for(lang, key);
                assert!(!s.is_empty(), "missing translation for ({lang:?}, {key})");
            }
        }
        assert_eq!(tr_for(ShellLang::ZhHans, "place.settings"), "设置");
        assert_eq!(tr_for(ShellLang::En, "place.settings"), "Settings");
        assert_eq!(tr_for(ShellLang::ZhHans, "desk.safe_mode"), "安全模式");
        assert_eq!(tr_for(ShellLang::En, "desk.safe_mode"), "Safe Mode");
    }

    #[test]
    fn maps_bcp47_locale_tags_accurately() {
        assert_eq!(from_locale_tag("zh-Hans-CN"), Some(ShellLang::ZhHans));
        assert_eq!(from_locale_tag("zh-CN"), Some(ShellLang::ZhHans));
        assert_eq!(from_locale_tag("zh-Hant-TW"), Some(ShellLang::ZhHant));
        assert_eq!(from_locale_tag("zh-HK"), Some(ShellLang::ZhHant));
        assert_eq!(from_locale_tag("ja-JP"), Some(ShellLang::Ja));
        assert_eq!(from_locale_tag("en-US"), Some(ShellLang::En));
        assert_eq!(from_locale_tag("en-GB"), Some(ShellLang::En));
        assert_eq!(from_locale_tag("   "), None);
    }
}
