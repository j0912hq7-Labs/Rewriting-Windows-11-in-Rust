//! Shared property-sheet and NTFS captions. Page routing also recognizes
//! the actual localized native tab, independently of the user's display preference.
use super::l10n::ShellLang;

const CAPTIONS: &[[&str; 5]] = &[
    [
        "Administrator launch canceled.",
        "已取消以管理员身份运行。",
        "已取消以系統管理員身分執行。",
        "管理者としての実行をキャンセルしました。",
        "관리자 권한으로 실행을 취소했습니다.",
    ],
    ["Security", "安全", "安全性", "セキュリティ", "보안"],
    [
        "System Folder",
        "系统虚拟对象",
        "系統資料夾",
        "システム フォルダー",
        "시스템 폴더",
    ],
    ["Type:", "类型", "類型", "種類", "유형"],
    ["Location:", "位置", "位置", "場所", "위치"],
    ["Size:", "大小", "大小", "サイズ", "크기"],
    ["Attributes:", "属性", "屬性", "属性", "특성"],
    [
        "Read-only",
        "只读(R)",
        "唯讀(R)",
        "読み取り専用(R)",
        "읽기 전용(R)",
    ],
    ["Hidden", "隐藏(H)", "隱藏(H)", "隠しファイル(H)", "숨김(H)"],
    ["General", "常规", "一般", "全般", "일반"],
    [
        "Full control",
        "完全控制",
        "完全控制",
        "フル コントロール",
        "모든 권한",
    ],
    ["Modify", "修改", "修改", "変更", "수정"],
    [
        "Read & execute",
        "读取和执行",
        "讀取及執行",
        "読み取りと実行",
        "읽기 및 실행",
    ],
    [
        "List folder contents",
        "列出文件夹内容",
        "列出資料夾內容",
        "フォルダーの内容の一覧表示",
        "폴더 내용 보기",
    ],
    ["Read", "读取", "讀取", "読み取り", "읽기"],
    ["Write", "写入", "寫入", "書き込み", "쓰기"],
    [
        "Traverse folder / execute file",
        "遍历文件夹 / 执行文件",
        "周遊資料夾 / 執行檔案",
        "フォルダーのスキャン / ファイルの実行",
        "폴더 통과 / 파일 실행",
    ],
    [
        "List folder / read data",
        "列出文件夹 / 读取数据",
        "列出資料夾 / 讀取資料",
        "フォルダーの一覧 / データの読み取り",
        "폴더 나열 / 데이터 읽기",
    ],
    [
        "Read attributes",
        "读取属性",
        "讀取屬性",
        "属性の読み取り",
        "특성 읽기",
    ],
    [
        "Read extended attributes",
        "读取扩展属性",
        "讀取擴充屬性",
        "拡張属性の読み取り",
        "확장 특성 읽기",
    ],
    [
        "Create files / write data",
        "创建文件 / 写入数据",
        "建立檔案 / 寫入資料",
        "ファイルの作成 / データの書き込み",
        "파일 만들기 / 데이터 쓰기",
    ],
    [
        "Create folders / append data",
        "创建文件夹 / 附加数据",
        "建立資料夾 / 附加資料",
        "フォルダーの作成 / データの追加",
        "폴더 만들기 / 데이터 추가",
    ],
    [
        "Write attributes",
        "写入属性",
        "寫入屬性",
        "属性の書き込み",
        "특성 쓰기",
    ],
    [
        "Write extended attributes",
        "写入扩展属性",
        "寫入擴充屬性",
        "拡張属性の書き込み",
        "확장 특성 쓰기",
    ],
    [
        "Delete subfolders and files",
        "删除子文件夹及文件",
        "刪除子資料夾及檔案",
        "サブフォルダーとファイルの削除",
        "하위 폴더 및 파일 삭제",
    ],
    ["Delete", "删除", "刪除", "削除", "삭제"],
    [
        "Read permissions",
        "读取权限",
        "讀取權限",
        "アクセス許可の読み取り",
        "사용 권한 읽기",
    ],
    [
        "Change permissions",
        "更改权限",
        "變更權限",
        "アクセス許可の変更",
        "사용 권한 변경",
    ],
    [
        "Take ownership",
        "取得所有权",
        "取得擁有權",
        "所有権の取得",
        "소유권 가져오기",
    ],
    [
        "This folder only",
        "只有该文件夹",
        "只有這個資料夾",
        "このフォルダーのみ",
        "이 폴더만",
    ],
    [
        "This folder, subfolders and files",
        "此文件夹、子文件夹和文件",
        "這個資料夾、子資料夾和檔案",
        "このフォルダー、サブフォルダーおよびファイル",
        "이 폴더, 하위 폴더 및 파일",
    ],
    [
        "This folder and subfolders",
        "此文件夹和子文件夹",
        "這個資料夾和子資料夾",
        "このフォルダーとサブフォルダー",
        "이 폴더 및 하위 폴더",
    ],
    [
        "This folder and files",
        "此文件夹和文件",
        "這個資料夾和檔案",
        "このフォルダーとファイル",
        "이 폴더 및 파일",
    ],
    [
        "Subfolders and files only",
        "只有子文件夹和文件",
        "只有子資料夾和檔案",
        "サブフォルダーとファイルのみ",
        "하위 폴더 및 파일만",
    ],
    [
        "Subfolders only",
        "只有子文件夹",
        "只有子資料夾",
        "サブフォルダーのみ",
        "하위 폴더만",
    ],
    [
        "Files only",
        "只有文件",
        "只有檔案",
        "ファイルのみ",
        "파일만",
    ],
    [
        "NTFS permissions applied successfully.",
        "已应用 NTFS 权限。",
        "已套用 NTFS 權限。",
        "NTFS のアクセス許可を適用しました。",
        "NTFS 사용 권한을 적용했습니다.",
    ],
    [
        "Set Administrators",
        "设为 Administrators",
        "設為 Administrators",
        "Administrators に設定",
        "Administrators로 설정",
    ],
    [
        "Set Current User",
        "设为当前用户",
        "設為目前使用者",
        "現在のユーザーに設定",
        "현재 사용자로 설정",
    ],
    ["Inheritance:", "权限继承", "權限繼承", "継承", "상속"],
    [
        "Enable",
        "启用继承",
        "啟用繼承",
        "継承を有効化",
        "상속 사용",
    ],
    [
        "Disable & Convert",
        "禁用并转为显式权限",
        "停用並轉成明確權限",
        "無効化して明示的に変換",
        "사용 안 함 및 명시적 권한으로 변환",
    ],
    [
        "Disable & Remove",
        "禁用并删除继承权限",
        "停用並移除繼承權限",
        "無効化して継承を削除",
        "사용 안 함 및 상속 권한 제거",
    ],
    [
        "Groups or user names",
        "组或用户名",
        "群組或使用者名稱",
        "グループ名またはユーザー名",
        "그룹 또는 사용자 이름",
    ],
    ["Reload", "刷新", "重新整理", "更新", "새로 고침"],
    [
        "Allow / Deny",
        "切换允许或拒绝",
        "切換允許或拒絕",
        "許可 / 拒否",
        "허용 / 거부",
    ],
    ["- Remove", "移除主体", "移除主體", "削除", "제거"],
    [
        "Standard NTFS Permissions",
        "标准 NTFS 权限",
        "標準 NTFS 權限",
        "標準の NTFS アクセス許可",
        "표준 NTFS 사용 권한",
    ],
    ["Allow", "允许", "允許", "許可", "허용"],
    ["Deny", "拒绝", "拒絕", "拒否", "거부"],
    [
        "Special permissions",
        "特殊权限",
        "特殊權限",
        "特殊なアクセス許可",
        "특수 권한",
    ],
    [
        "Apply recursively to subfolders & files (skips reparse junctions)",
        "应用到所有子文件夹和文件，跳过符号链接和目录联接",
        "套用到所有子資料夾和檔案，略過符號連結和目錄接合點",
        "サブフォルダーとファイルにも適用し、シンボリック リンクとジャンクションは除外",
        "하위 폴더 및 파일에 적용하고 기호 링크와 연결 지점은 건너뛰기",
    ],
    [
        "Windows Security Tab",
        "Windows 安全属性",
        "Windows 安全性屬性",
        "Windows セキュリティ",
        "Windows 보안 탭",
    ],
    [
        "Advanced Security (aclui)",
        "高级安全设置",
        "進階安全性設定",
        "セキュリティの詳細設定",
        "고급 보안 설정",
    ],
    ["Apply", "应用(A)", "套用(A)", "適用(A)", "적용(A)"],
    ["OK", "确定", "確定", "OK", "확인"],
    ["Close", "关闭", "關閉", "閉じる", "닫기"],
    [
        "Super-Admin ownership acquired.",
        "已取得所有权。",
        "已取得擁有權。",
        "所有権を取得しました。",
        "소유권을 가져왔습니다.",
    ],
    [
        "Read, execute & write",
        "读取、执行和写入",
        "讀取、執行及寫入",
        "読み取り、実行、書き込み",
        "읽기, 실행 및 쓰기",
    ],
    [
        "Read & write",
        "读取和写入",
        "讀取及寫入",
        "読み取りと書き込み",
        "읽기 및 쓰기",
    ],
    [
        "Special",
        "特殊权限",
        "特殊權限",
        "特殊なアクセス許可",
        "특수 권한",
    ],
    [
        "Protected System Directory Warning",
        "系统保护目录警告",
        "系統保護目錄警告",
        "保護されたシステム フォルダーの警告",
        "보호된 시스템 폴더 경고",
    ],
    ["Inherited", "继承", "繼承", "継承", "상속됨"],
    ["Explicit", "显式", "明確", "明示", "명시적"],
    ["Owner", "当前所有者", "目前擁有者", "所有者", "소유자"],
    [
        "Permissions for {}",
        "{} 的权限",
        "{} 的權限",
        "{} のアクセス許可",
        "{}의 사용 권한",
    ],
];

pub(super) fn text(lang: ShellLang, key: &'static str) -> &'static str {
    let index = match lang {
        ShellLang::En => 0,
        ShellLang::ZhHans => 1,
        ShellLang::ZhHant => 2,
        ShellLang::Ja => 3,
        ShellLang::Ko => 4,
    };
    CAPTIONS
        .iter()
        .find(|row| row[0] == key)
        .map_or(key, |row| row[index])
}

pub(super) fn security_tab(page: &str) -> bool {
    let page = page.trim();
    page.eq_ignore_ascii_case("Security")
        || matches!(page, "安全" | "安全性" | "セキュリティ" | "보안")
}

pub(super) fn protected_warning(lang: ShellLang, path: &std::path::Path) -> String {
    let path = path.display();
    match lang {
        ShellLang::En => format!(
            "\"{path}\" is a protected Windows system folder.\n\nTransferring TrustedInstaller ownership to Administrators recursively can break Windows servicing and compromise security boundaries.\n\nContinue? The default is No. Press Esc to cancel."
        ),
        ShellLang::ZhHans => format!(
            "“{path}”是受保护的 Windows 系统目录。\n\n递归将 TrustedInstaller 的所有权转给 Administrators可能导致 Windows 维护失败并破坏安全隔离。\n\n是否继续？默认选择“否”。按 Esc 取消。"
        ),
        ShellLang::ZhHant => format!(
            "「{path}」是受保護的 Windows 系統資料夾。\n\n遞迴將 TrustedInstaller 的擁有權轉給 Administrators可能導致 Windows 維護失敗並破壞安全隔離。\n\n是否繼續？預設選擇「否」。按 Esc 取消。"
        ),
        ShellLang::Ja => format!(
            "「{path}」は保護された Windows システム フォルダーです。\n\n配下の TrustedInstaller の所有権を Administrators に一括変更すると、Windows の保守に失敗し、セキュリティ境界が損なわれる可能性があります。\n\n続行しますか？ 既定は「いいえ」です。Esc キーでキャンセルできます。"
        ),
        ShellLang::Ko => format!(
            "“{path}”은(는) 보호된 Windows 시스템 폴더입니다.\n\n하위 항목을 포함하여 TrustedInstaller 소유권을 Administrators로 이전하면 Windows 유지 관리가 실패하거나 보안 경계가 손상될 수 있습니다.\n\n계속하시겠습니까? 기본값은 ‘아니요’입니다. Esc 키를 누르면 취소됩니다."
        ),
    }
}

/// `done` items of a folder tree were changed and `failed` were not; `item` is the first of those, with its reason.
pub(super) fn partly_failed(
    lang: ShellLang,
    done: usize,
    failed: usize,
    item: &std::path::Path,
    reason: &str,
) -> String {
    let item = item.display();
    match lang {
        ShellLang::En => format!(
            "{done} items were changed, {failed} could not be changed.\n\nThe first one: {item}\n{reason}"
        ),
        ShellLang::ZhHans => format!(
            "已更改 {done} 个项目，有 {failed} 个项目无法更改。\n\n第一个：{item}\n{reason}"
        ),
        ShellLang::ZhHant => format!(
            "已變更 {done} 個項目，有 {failed} 個項目無法變更。\n\n第一個：{item}\n{reason}"
        ),
        ShellLang::Ja => format!(
            "{done} 個の項目を変更しました。{failed} 個は変更できませんでした。\n\n最初の項目: {item}\n{reason}"
        ),
        ShellLang::Ko => format!(
            "항목 {done}개를 변경했습니다. {failed}개는 변경하지 못했습니다.\n\n첫 번째 항목: {item}\n{reason}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_localized_property_captions_are_present_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for row in CAPTIONS {
            assert!(seen.insert(row[0]));
            for entry in row {
                assert!(!entry.trim().is_empty());
                assert_eq!(entry.matches("{}").count(), row[0].matches("{}").count());
            }
        }
        assert_eq!(text(ShellLang::Ko, "Security"), "보안");
        assert_eq!(
            text(ShellLang::ZhHans, "Administrator launch canceled."),
            "已取消以管理员身份运行。"
        );
        assert_eq!(text(ShellLang::ZhHant, "General"), "一般");
        assert_eq!(text(ShellLang::Ja, "Read & execute"), "読み取りと実行");
    }
    #[test]
    fn security_tab_routing_and_warning_language_are_consistent() {
        for lang in [
            ShellLang::En,
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::Ja,
            ShellLang::Ko,
        ] {
            assert!(security_tab(text(lang, "Security")));
            assert!(!security_tab(text(lang, "General")));
            let warning = protected_warning(lang, std::path::Path::new("S2C-test"));
            assert!(
                warning.contains("S2C-test")
                    && warning.contains("TrustedInstaller")
                    && warning.contains("Administrators")
                    && warning.contains("Esc")
            );
            let report = partly_failed(lang, 41, 3, std::path::Path::new("S2C-test"), "why");
            for part in ["41", "3", "S2C-test", "why"] {
                assert!(report.contains(part), "{report}");
            }
        }
    }
}
