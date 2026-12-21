//! R3 localization table owned by the taskbar team (taskbar.rs, taskbar_pins.rs, flyouts.rs,
//! net_flyout.rs, start_menu.rs, fallback_explorer.rs). Keys should be prefixed `r3t.`.
//!
//! Strings containing `{ssid}` are templates; callers substitute the network name.

use super::l10n::ShellLang;

/// `[ZhHans, ZhHant, Ja, En]` per key.
const TABLE: &[(&str, [&str; 4])] = &[
    ("r3t.placeholder", ["占位", "佔位", "プレースホルダー", "Placeholder"]),
    // ── Taskbar / Start menu / file context menus ──
    ("r3t.open", ["打开", "開啟", "開く", "Open"]),
    ("r3t.run_as_admin", ["以管理员身份运行", "以系統管理員身分執行", "管理者として実行", "Run as administrator"]),
    ("r3t.pin", ["固定到任务栏", "釘選到工作列", "タスク バーにピン留めする", "Pin to taskbar"]),
    ("r3t.unpin", ["从任务栏取消固定", "從工作列取消釘選", "タスク バーからピン留めを外す", "Unpin from taskbar"]),
    ("r3t.send_to_desktop", ["发送到桌面快捷方式", "傳送到桌面捷徑", "デスクトップ (ショートカットを作成)", "Send to Desktop (create shortcut)"]),
    ("r3t.open_location", ["打开文件位置", "開啟檔案位置", "ファイルの場所を開く", "Open file location"]),
    ("r3t.properties", ["属性", "內容", "プロパティ", "Properties"]),
    ("r3t.open_with", ["打开方式...", "開啟檔案...", "プログラムから開く...", "Open with..."]),
    ("r3t.close_window", ["关闭窗口", "關閉視窗", "ウィンドウを閉じる", "Close window"]),
    ("r3t.close_all_windows", ["关闭所有窗口", "關閉所有視窗", "すべてのウィンドウを閉じる", "Close all windows"]),
    ("r3t.new_window", ["新建窗口", "開新視窗", "新しいウィンドウ", "New window"]),
    ("r3t.pin_failed", ["无法固定到任务栏", "無法釘選到工作列", "タスク バーにピン留めできません", "Could not pin to taskbar"]),
    // ── Network flyout ──
    ("r3t.net.title", ["网络", "網路", "ネットワーク", "Network"]),
    ("r3t.net.current", ["当前连接到:", "目前連線到:", "現在の接続先:", "Currently connected to:"]),
    ("r3t.net.none", ["未连接", "未連線", "未接続", "Not connected"]),
    ("r3t.net.ethernet", ["以太网", "乙太網路", "イーサネット", "Ethernet"]),
    ("r3t.net.wifi", ["无线网络连接", "無線網路連線", "ワイヤレス ネットワーク接続", "Wireless Network Connection"]),
    ("r3t.net.refresh", ["刷新", "重新整理", "更新", "Refresh"]),
    ("r3t.net.scanning", ["正在搜索网络…", "正在搜尋網路…", "ネットワークを検索しています…", "Searching for networks…"]),
    ("r3t.net.connected", ["已连接", "已連線", "接続済み", "Connected"]),
    ("r3t.net.saved", ["已保存", "已儲存", "保存済み", "Saved"]),
    ("r3t.net.secured", ["安全", "安全", "セキュリティ保護あり", "Secured"]),
    ("r3t.net.open", ["开放", "開放", "オープン", "Open"]),
    ("r3t.net.connect", ["连接", "連線", "接続", "Connect"]),
    ("r3t.net.disconnect", ["断开", "中斷連線", "切断", "Disconnect"]),
    ("r3t.net.connecting", ["正在连接到 {ssid}…", "正在連線到 {ssid}…", "{ssid} に接続しています…", "Connecting to {ssid}…"]),
    ("r3t.net.disconnecting", ["正在断开…", "正在中斷連線…", "切断しています…", "Disconnecting…"]),
    ("r3t.net.connect_failed", ["无法连接到 {ssid}", "無法連線到 {ssid}", "{ssid} に接続できません", "Can't connect to {ssid}"]),
    ("r3t.net.no_wifi", ["未检测到无线网卡", "未偵測到無線網路卡", "ワイヤレス アダプターが見つかりません", "No wireless adapter detected"]),
    ("r3t.net.wlan_off", ["WLAN 服务 (WlanSvc) 未运行", "WLAN 服務 (WlanSvc) 未執行", "WLAN サービス (WlanSvc) が実行されていません", "WLAN service (WlanSvc) is not running"]),
    ("r3t.net.no_networks", ["未找到无线网络", "找不到無線網路", "ワイヤレス ネットワークが見つかりません", "No wireless networks found"]),
    ("r3t.net.eth_connected", ["以太网 — 已连接", "乙太網路 — 已連線", "イーサネット — 接続済み", "Ethernet — Connected"]),
    ("r3t.net.eth_unplugged", ["以太网 — 网线未插入", "乙太網路 — 網路線未插上", "イーサネット — ケーブルが接続されていません", "Ethernet — Cable unplugged"]),
    ("r3t.net.eth_none", ["未检测到有线网卡", "未偵測到有線網路卡", "有線アダプターが見つかりません", "No wired adapter detected"]),
    ("r3t.net.settings", ["网络和 Internet 设置", "網路和網際網路設定", "ネットワークとインターネットの設定", "Network & Internet settings"]),
    ("r3t.net.adapters", ["更改适配器设置", "變更介面卡設定", "アダプターの設定の変更", "Change adapter settings"]),
    ("r3t.net.troubleshoot", ["疑难解答", "疑難排解", "トラブルシューティング", "Troubleshoot problems"]),
    ("r3t.net.open_flyout", ["打开网络列表", "開啟網路清單", "ネットワーク一覧を開く", "Show available networks"]),
    ("r3t.net.pwd_title", ["连接到 {ssid}", "連線到 {ssid}", "{ssid} に接続", "Connect to {ssid}"]),
    ("r3t.net.pwd_label", ["网络安全密钥", "網路安全性金鑰", "ネットワーク セキュリティ キー", "Network security key"]),
    ("r3t.net.show_chars", ["显示字符", "顯示字元", "文字を表示する", "Show characters"]),
    ("r3t.net.ok", ["确定", "確定", "OK", "OK"]),
    ("r3t.net.cancel", ["取消", "取消", "キャンセル", "Cancel"]),
    ("r3t.net.key_invalid_wpa", ["密钥须为 8–63 个字符或 64 位十六进制数", "金鑰須為 8–63 個字元或 64 位十六進位數", "キーは 8～63 文字または 16 進数 64 桁で入力してください", "The key must be 8–63 characters or 64 hex digits"]),
    ("r3t.net.key_invalid_wep", ["WEP 密钥须为 5/13 个字符或 10/26 位十六进制数", "WEP 金鑰須為 5/13 個字元或 10/26 位十六進位數", "WEP キーは 5/13 文字または 16 進数 10/26 桁です", "A WEP key is 5/13 characters or 10/26 hex digits"]),
    ("r3t.net.key_empty", ["请输入网络安全密钥", "請輸入網路安全性金鑰", "ネットワーク セキュリティ キーを入力してください", "Enter the network security key"]),
    ("r3t.net.enterprise", ["此网络需要企业身份验证，请在网络设置中连接", "此網路需要企業驗證，請在網路設定中連線", "このネットワークにはエンタープライズ認証が必要です。設定から接続してください", "This network needs enterprise sign-in; connect from Network settings"]),
    ("r3t.net.profile_failed", ["无法保存网络配置文件", "無法儲存網路設定檔", "ネットワーク プロファイルを保存できません", "Could not save the network profile"]),
];

pub fn lookup(lang: ShellLang, key: &str) -> Option<&'static str> {
    let idx = match lang {
        ShellLang::ZhHans => 0,
        ShellLang::ZhHant => 1,
        ShellLang::Ja => 2,
        ShellLang::Ko => return key.strip_prefix("r3t.").and_then(|_| super::l10n_ko::text(key)),
        ShellLang::En => 3,
    };
    TABLE.iter().find(|(k, _)| *k == key).map(|(_, v)| v[idx])
}

/// `tr(key)` with `{ssid}` replaced.
pub fn tr_ssid(key: &str, ssid: &str) -> String {
    super::l10n::tr(key).replace("{ssid}", ssid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_r3t_key_has_four_nonempty_languages_and_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for (k, v) in TABLE {
            assert!(k.starts_with("r3t."), "{k}");
            assert!(seen.insert(*k), "duplicate {k}");
            for s in v {
                assert!(!s.is_empty(), "{k}");
            }
            for lang in [ShellLang::ZhHans, ShellLang::ZhHant, ShellLang::Ja, ShellLang::En] {
                assert!(lookup(lang, k).is_some());
            }
        }
        assert_eq!(lookup(ShellLang::ZhHans, "r3t.pin"), Some("固定到任务栏"));
        assert_eq!(lookup(ShellLang::En, "r3t.unknown"), None);
    }
}
