//! Group *visible* captions only. The original translated text, verb, menu
//! session and command id stay on the row. A match here never invokes a
//! command and cannot establish that two commands have the same function.
use super::covered;
use std::collections::HashSet;

fn strip_access(text: &str) -> &str {
    for (left, right) in [('(', ')'), ('（', '）')] {
        if let Some((head, key)) = text.strip_suffix(right).and_then(|s| s.rsplit_once(left)) {
            let key = key.strip_prefix('&').unwrap_or(key);
            if matches!(key.as_bytes(), [byte] if byte.is_ascii_alphanumeric()) {
                return head.trim_end();
            }
        }
    }
    text
}

fn folded(label: &str) -> String {
    let original = label.split('\t').next().unwrap_or_default().trim();
    let plain = strip_access(original.trim_end_matches(['.', '…']).trim_end());
    let trimmed = plain.trim_end_matches(['.', '…']).trim_end();
    let value = trimmed.to_lowercase();
    match value.as_str() {
        "open" | "打开" | "開啟" | "開く" | "열기" => "open",
        "open with"
        | "打开方式"
        | "開啟檔案"
        | "開啟方式"
        | "プログラムから開く"
        | "연결 프로그램" => "openas",
        "copy as path" | "copy path" | "复制路径" | "复制文件地址" | "复制为路径" | "複製路徑"
        | "複製為路徑" | "複製檔案位址" | "パスのコピー" | "パスをコピー" | "경로로 복사"
        | "경로 복사" => "copyaspath",
        "rename" | "重命名" | "重新命名" | "名前の変更" | "이름 바꾸기" => {
            "rename"
        }
        "print" | "打印" | "列印" | "印刷" | "인쇄" => "print",
        "copy" | "复制" | "複製" | "コピー" | "복사" => "copy",
        "cut" | "剪切" | "剪下" | "切り取り" | "잘라내기" => "cut",
        "paste" | "粘贴" | "貼上" | "貼り付け" | "붙여넣기" => "paste",
        "delete" | "删除" | "刪除" | "削除" | "삭제" => "delete",
        "properties" | "属性" | "內容" | "プロパティ" | "속성" => "properties",
        // Do not treat arbitrary words as canonical verbs. Punctuation and
        // suffixes in a product name can distinguish unrelated commands.
        _ => return format!("label:{}", original.to_lowercase()),
    }
    .to_owned()
}

#[derive(Default)]
pub(crate) struct Captions(HashSet<String>);

impl Captions {
    /// True moves the original row to the overflow surface, preserving ids.
    pub(crate) fn conflict(&mut self, label: &str, local: &[&str]) -> bool {
        let visible = folded(label);
        covered(&visible, local) || !self.0.insert(visible)
    }
}

#[cfg(test)]
mod tests {
    use super::Captions;

    #[test]
    fn zh_labels_compare_by_known_action_only() {
        let mut caps = Captions::default();
        let local = ["openas", "copyaspath"];
        for name in [
            "打开方式(H)...",
            "打开方式(&H)…",
            "打开方式（H）",
            " 复制文件地址(A) ",
            "复制文件地址(&A)\tCtrl+Shift+C",
            "复制路径",
            "Copy as path",
        ] {
            assert!(caps.conflict(name, &local), "{name}");
        }
        assert!(!caps.conflict("打印(&P)", &local));
        assert!(caps.conflict("Print…", &local));
        assert!(!caps.conflict("打印 2 份", &local));
        assert!(!caps.conflict("复制路径并打开位置", &local));
        assert!(!caps.conflict("产品 (V)", &local));
        assert!(!caps.conflict("产品", &local));
        assert!(!caps.conflict("copyaspath", &local));
    }

    #[test]
    fn no_hidden_dependent_commands_when_the_local_menu_lacks_them() {
        let mut caps = Captions::default();
        assert!(!caps.conflict("打开方式(H)...", &[]));
        assert!(!caps.conflict("复制文件地址(&A)", &[]));
        assert!(caps.conflict("Open with...", &[]));
        assert!(caps.conflict("复制路径", &[]));
        assert!(!caps.conflict("A & B", &[]));
        assert!(!caps.conflict("A B", &[]));
    }
}
