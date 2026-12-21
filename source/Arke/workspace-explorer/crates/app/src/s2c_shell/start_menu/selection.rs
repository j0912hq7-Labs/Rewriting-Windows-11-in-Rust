//! A pointer over the right column is not a keyboard selection. Match
//! explicit search navigation by launch identity across async catalog changes.
use super::{ItemTarget, MAX_LEFT_VISIBLE_ROWS, MenuItem};

#[derive(Default)]
pub(super) struct Choice(Option<ItemTarget>);

impl Choice {
    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    pub(super) fn selected(&self, item: &MenuItem) -> bool {
        self.0.as_ref() == Some(&item.action)
    }

    /// Missing explicit choices fail closed. Never run the raw query after
    /// an uninstall removed the user's selection.
    pub(super) fn enter(&self, items: &[MenuItem], query: &str) -> (Option<MenuItem>, String) {
        if self.0.is_some() {
            let item = items.iter().find(|item| self.selected(item));
            return (item.cloned(), String::new());
        }
        // Start's no-result path otherwise forwards an exact settings URI to
        // ShellExecute. Do not change a selected file, the Run dialog or a CLI.
        if items.is_empty() && super::super::update_entries::virtual_entry(query) {
            return (None, String::new());
        }
        (items.first().cloned(), query.trim().to_owned())
    }

    pub(super) fn navigate(&mut self, items: &[MenuItem], scroll: &mut usize, down: bool) {
        if items.is_empty() {
            self.clear();
            *scroll = 0;
            return;
        }
        *scroll = (*scroll).min(items.len().saturating_sub(MAX_LEFT_VISIBLE_ROWS));
        let index = match items.iter().position(|item| self.selected(item)) {
            None => *scroll,
            Some(i) if down => (i + 1).min(items.len() - 1),
            Some(i) => i.saturating_sub(1),
        };
        *scroll = (*scroll)
            .min(index)
            .max((index + 1).saturating_sub(MAX_LEFT_VISIBLE_ROWS));
        self.0 = Some(items[index].action.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{app_catalog::system_pages, l10n::ShellLang};
    use super::*;

    #[test]
    fn enter_uses_the_first_real_result_and_explicit_arrows_are_stable() {
        let mut choices = system_pages(ShellLang::ZhHans, true);
        assert_eq!(choices.len(), 3);
        let optional = choices[0].action.clone();
        let typing = choices[1].action.clone();
        let mut selection = Choice::default();
        assert_eq!(
            selection.enter(&choices, "可选功能").0.unwrap().action,
            optional
        );
        let mut scroll = 0;
        selection.navigate(&choices, &mut scroll, true);
        assert_eq!(
            selection.enter(&choices, "输入").0.unwrap().action,
            optional
        );
        selection.navigate(&choices, &mut scroll, true);
        choices.swap(1, 2);
        assert_eq!(selection.enter(&choices, "输入").0.unwrap().action, typing);
        choices.pop();
        let (picked, fallback) = selection.enter(&choices, "输入");
        assert!(picked.is_none() && fallback.is_empty());
        selection.clear();
        assert_eq!(
            selection.enter(&choices, "可选功能").0.unwrap().action,
            optional
        );
    }

    #[test]
    fn empty_start_search_does_not_reopen_hidden_pages() {
        let choice = Choice::default();
        let limited = env!("S2C_WINDOWS_BUILD") == "29716";
        for query in [
            "MS-settings:windowsupdate",
            "ms-settings:troubleshoot#section",
            " ms-settings:recovery?from=Start ",
            "shell:::{9FE63AFD-59CF-4419-9775-ABCC3849F861}",
            "ms-contact-support://?ActivationType=NetworkDiagnostics&Invoker=ControlPanelSearch",
        ] {
            let (item, value) = choice.enter(&[], query);
            assert!(item.is_none());
            assert_eq!(value, if limited { "" } else { query.trim() });
        }
        for query in [
            " ms-settings:typing ",
            "ms-settings:optionalfeatures",
            "ms-settings:regionlanguage",
            "ms-windows-store://downloadsandupdates",
            "https://example.invalid/?query=ms-settings:recovery",
            r"C:\Docs\系统还原和修复.docx",
            "sfc.exe",
            "cmd",
        ] {
            assert_eq!(choice.enter(&[], query).1, query.trim());
        }
    }

    #[test]
    fn navigation_is_independent_of_the_last_painted_hit_rectangles() {
        let first = system_pages(ShellLang::En, true)[0].clone();
        let rows: Vec<_> = (0..MAX_LEFT_VISIBLE_ROWS + 5)
            .map(|n| MenuItem {
                action: ItemTarget::ArkePath(n.to_string()),
                ..first.clone()
            })
            .collect();
        let mut choice = Choice::default();
        let mut scroll = 0;
        for row in &rows {
            choice.navigate(&rows, &mut scroll, true);
            assert!(choice.selected(row));
        }
        assert_eq!(scroll, 5);
        for _ in 0..rows.len() {
            choice.navigate(&rows, &mut scroll, false);
        }
        assert_eq!(scroll, 0);
        assert!(choice.selected(&rows[0]));
        choice.navigate(&[], &mut scroll, true);
        assert_eq!(choice.enter(&[], "  cmd  ").1, "cmd");
    }
}
