//! A pointer over the right column is not a keyboard selection. Match
//! explicit search navigation by launch identity across async catalog changes.
use super::super::ffi;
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

    pub(super) fn navigate(&mut self, items: &[MenuItem], scroll: &mut usize, step: Step) {
        let at = items.iter().position(|item| self.selected(item));
        let next = step.take(at, scroll, items.len(), MAX_LEFT_VISIBLE_ROWS);
        self.0 = next.map(|index| items[index].action.clone());
    }
}

/// The item on the row at `place`, in a list that begins with item `scroll`. The list may have
/// moved since its rows were painted, and a row keeps its place on the screen.
pub(super) fn on_row(rows: &[usize], place: Option<usize>, scroll: usize) -> Option<usize> {
    let row = rows.iter().position(|row| Some(*row) == place)?;
    Some(scroll + row)
}

/// Where a key goes in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

impl Step {
    pub(super) const fn of(key: usize) -> Option<Self> {
        Some(match key {
            ffi::VK_UP => Self::Up,
            ffi::VK_DOWN => Self::Down,
            ffi::VK_PRIOR => Self::PageUp,
            ffi::VK_NEXT => Self::PageDown,
            ffi::VK_HOME => Self::First,
            ffi::VK_END => Self::Last,
            _ => return None,
        })
    }

    /// The next item in a list of `count`, of which `page` are visible from `scroll` on. The list
    /// moves as far as it has to. Without a chosen item the first visible one is next.
    pub(super) fn take(
        self,
        at: Option<usize>,
        scroll: &mut usize,
        count: usize,
        page: usize,
    ) -> Option<usize> {
        *scroll = (*scroll).min(count.saturating_sub(page));
        let last = count.checked_sub(1)?;
        // One item stays in sight.
        let far = page.saturating_sub(1).max(1);
        let next = match (self, at) {
            (Self::First, _) => 0,
            (Self::Last, _) => last,
            (_, None) => *scroll,
            (Self::Up, Some(at)) => at.saturating_sub(1),
            (Self::Down, Some(at)) => at + 1,
            (Self::PageUp, Some(at)) => at.saturating_sub(far),
            (Self::PageDown, Some(at)) => at + far,
        }
        .min(last);
        *scroll = (*scroll).min(next).max((next + 1).saturating_sub(page));
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{app_catalog::system_pages, l10n::ShellLang};
    use super::*;

    #[test]
    fn enter_uses_the_first_real_result_and_explicit_arrows_are_stable() {
        let mut choices = system_pages(ShellLang::ZhHans, true);
        assert_eq!(choices.len(), 4);
        let optional = choices[0].action.clone();
        let typing = choices[1].action.clone();
        let mut selection = Choice::default();
        assert_eq!(
            selection.enter(&choices, "可选功能").0.unwrap().action,
            optional
        );
        let mut scroll = 0;
        selection.navigate(&choices, &mut scroll, Step::Down);
        assert_eq!(
            selection.enter(&choices, "输入").0.unwrap().action,
            optional
        );
        selection.navigate(&choices, &mut scroll, Step::Down);
        choices.swap(1, 2);
        assert_eq!(selection.enter(&choices, "输入").0.unwrap().action, typing);
        choices.retain(|choice| choice.action != typing);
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
            choice.navigate(&rows, &mut scroll, Step::Down);
            assert!(choice.selected(row));
        }
        assert_eq!(scroll, 5);
        for _ in 0..rows.len() {
            choice.navigate(&rows, &mut scroll, Step::Up);
        }
        assert_eq!(scroll, 0);
        assert!(choice.selected(&rows[0]));
        choice.navigate(&[], &mut scroll, Step::Down);
        assert_eq!(choice.enter(&[], "  cmd  ").1, "cmd");
    }

    #[test]
    fn enter_right_after_a_page_takes_the_item_of_the_new_page() {
        // Nine rows, painted while the list began with its first item. The keyboard is on the last.
        let rows: Vec<usize> = (4..13).collect();
        let (mut scroll, mut place) = (0, Some(12));
        let at = on_row(&rows, place, scroll);
        assert_eq!(at, Some(8));
        let next = Step::PageDown.take(at, &mut scroll, 30, rows.len());
        assert_eq!(next, Some(16));
        place = next.and_then(|next| rows.get(next - scroll).copied());
        // Nothing has been painted since.
        assert_eq!(on_row(&rows, place, scroll), Some(16));
        // On the button for the power, or on nothing.
        assert_eq!(on_row(&rows, Some(2), scroll), None);
        assert_eq!(on_row(&rows, None, scroll), None);
    }

    #[test]
    fn pages_and_ends_reach_every_part_of_a_long_list() {
        let mut scroll = 0;
        let mut go = |step: Step, at| {
            let next = step.take(at, &mut scroll, 30, 9);
            (next, scroll)
        };
        assert_eq!(go(Step::PageDown, None), (Some(0), 0));
        assert_eq!(go(Step::PageDown, Some(0)), (Some(8), 0));
        assert_eq!(go(Step::PageDown, Some(8)), (Some(16), 8));
        assert_eq!(go(Step::PageUp, Some(16)), (Some(8), 8));
        assert_eq!(go(Step::PageUp, Some(8)), (Some(0), 0));
        assert_eq!(go(Step::Last, None), (Some(29), 21));
        assert_eq!(go(Step::PageDown, Some(29)), (Some(29), 21));
        assert_eq!(go(Step::Down, Some(29)), (Some(29), 21));
        assert_eq!(go(Step::First, Some(29)), (Some(0), 0));
        assert_eq!(go(Step::Up, Some(0)), (Some(0), 0));
        // A list that became shorter, and one without anything in it.
        scroll = 21;
        assert_eq!(Step::Up.take(None, &mut scroll, 10, 9), Some(1));
        assert_eq!(scroll, 1);
        assert_eq!(Step::Last.take(None, &mut scroll, 0, 9), None);
        assert_eq!(scroll, 0);
    }
}
