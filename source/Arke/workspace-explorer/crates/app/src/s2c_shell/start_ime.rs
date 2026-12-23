//! Position the system's composition and candidate windows at the custom
//! search field. The renderer owns the visible caret; the hidden USER32
//! caret supplies the same location to legacy IMEs and accessibility tools.
use super::ffi::{HWND as RawWindow, PostMessageW, RECT as Area, VK_BACK, VK_DELETE, WM_CHAR};
use arke_platform::windows::fileops::clipboard_text;
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{CreateCaret, DestroyCaret, SetCaretPos};

thread_local! {
    static CARET_OWNER: Cell<usize> = const { Cell::new(0) };
    static POSITIONING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Anchor {
    caret: POINT,
    area: RECT,
    height: i32,
}

impl Anchor {
    pub(super) fn new(field: Area, text_x: i32, text_width: i32, line_height: i32) -> Option<Self> {
        if text_x < field.left || text_x >= field.right || field.top >= field.bottom {
            return None;
        }
        let height = line_height.clamp(1, field.height());
        let x = text_x
            .saturating_add(text_width.max(0))
            .min(field.right - 1);
        let y = field.top + (field.height() - height) / 2;
        Some(Self {
            caret: POINT { x, y },
            height,
            area: RECT {
                left: field.left,
                right: field.right,
                top: field.top,
                bottom: field.bottom,
            },
        })
    }

    fn candidate(self, index: u32) -> CANDIDATEFORM {
        CANDIDATEFORM {
            dwIndex: index,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: self.caret,
            rcArea: self.area,
        }
    }

    pub(super) fn position(self, raw: RawWindow, compose: bool, indices: u32) {
        if raw.is_null() || POSITIONING.get() {
            return;
        }
        let hwnd = HWND(raw);
        // SAFETY: same queue only. Never replace another window's caret.
        if unsafe { GetFocus() } != hwnd {
            return;
        }
        POSITIONING.set(true);
        // SAFETY: all calls run on the menu's own thread outside its state
        // borrow. A successfully acquired HIMC is always released below.
        unsafe {
            if CARET_OWNER.get() != raw as usize && CreateCaret(hwnd, None, 1, self.height).is_ok()
            {
                CARET_OWNER.set(raw as usize);
            }
            if CARET_OWNER.get() == raw as usize {
                let _ = SetCaretPos(self.caret.x, self.caret.y);
            }
            if compose {
                let ctx = ImmGetContext(hwnd);
                if !ctx.0.is_null() {
                    let form = COMPOSITIONFORM {
                        dwStyle: CFS_POINT,
                        ptCurrentPos: self.caret,
                        rcArea: self.area,
                    };
                    let applied = ImmSetCompositionWindow(ctx, &raw const form).as_bool();
                    let mut ok = true;
                    for idx in candidate_indices(indices) {
                        let candidate = self.candidate(idx);
                        ok &= ImmSetCandidateWindow(ctx, &raw const candidate).as_bool();
                    }
                    let _ = ImmReleaseContext(hwnd, ctx);
                    log::debug!(
                        "s2c-search-ime: client={},{} composition={applied} candidate={ok}",
                        self.caret.x,
                        self.caret.y
                    );
                }
            }
        }
        POSITIONING.set(false);
    }
}

pub(super) fn blur(raw: RawWindow) {
    if !raw.is_null() && CARET_OWNER.get() == raw as usize {
        CARET_OWNER.set(0);
        // SAFETY: paired with this window's successful CreateCaret.
        unsafe {
            let _ = DestroyCaret();
        }
    }
}

fn candidate_indices(mask: u32) -> impl Iterator<Item = u32> {
    let wanted = if mask == 0 { 1 } else { mask };
    (0..32).filter(move |index| wanted & (1u32 << index) != 0)
}

/// What Ctrl+V sends the search field as a character.
pub(super) const PASTE: usize = 0x16;

/// Types the clipboard's text into the search field of `menu`. It is read on a thread of its own:
/// the program it comes from may take its time to give it, or hang.
pub(super) fn paste(menu: RawWindow) {
    let menu = menu as usize;
    let _ = std::thread::Builder::new()
        .name("s2c-start-paste".into())
        .spawn(move || match clipboard_text() {
            Ok(text) => {
                for unit in typed(&text.unwrap_or_default()) {
                    // SAFETY: a number for a window that takes no harm from it once it is closed.
                    unsafe {
                        PostMessageW(menu as RawWindow, WM_CHAR, usize::from(unit), 0);
                    }
                }
            }
            Err(error) => log::info!("s2c-start: nothing to paste: {error}"),
        });
}

/// The first line of `text` that says something, as far as the search field has room for it. The
/// field takes a control character for a key, and one of them would paste again.
fn typed(text: &str) -> Vec<u16> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty());
    let shown = line.unwrap_or_default().chars().filter(|c| !c.is_control());
    let fits: String = shown.take(LIMIT).collect();
    fits.encode_utf16().collect()
}

/// How many characters the search field takes.
const LIMIT: usize = 64;

/// A Unicode window receives one UTF-16 code unit per WM_CHAR message.
/// Limit the query in Unicode scalars so CJK text has the same capacity.
#[derive(Default, Clone, Copy)]
pub(super) struct Query {
    pub(super) advance: i32,
    pub(super) composing: bool,
    high: Option<u16>,
    selection: Selection,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Selection {
    #[default]
    Caret,
    All,
}

impl Query {
    pub(super) fn selected(&self) -> bool {
        self.selection == Selection::All
    }

    pub(super) fn clear_selection(&mut self) {
        self.selection = Selection::Caret;
    }

    /// The custom field keeps the insertion point at the end. Delete has
    /// no effect there. Let IMM handle any edits to its own preedit text.
    pub(super) fn erase(&mut self, text: &mut String, key: usize) -> bool {
        if self.composing
            || text.is_empty()
            || !matches!(key, VK_BACK | VK_DELETE)
            || (!self.selected() && key != VK_BACK)
        {
            return false;
        }
        if self.selected() {
            text.clear();
        } else {
            text.pop();
        }
        self.reset();
        true
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(super) fn display(&self, committed: &str, placeholder: &str, focused: bool) -> String {
        if self.selected() && self.composing {
            // Preserve the selection until IMM commits a complete scalar.
            // A cancelled composition must leave the previous text intact.
            String::new()
        } else if self.composing || self.selected() {
            // The input method draws the preedit string and caret at the
            // end of the committed prefix. Do not draw a placeholder under it.
            committed.to_owned()
        } else if !committed.is_empty() {
            format!("{committed}|")
        } else if focused {
            format!("|{placeholder}")
        } else {
            placeholder.to_owned()
        }
    }

    pub(super) fn append(&mut self, text: &mut String, unit: usize) -> bool {
        let preceding = self.high.take();
        let Ok(unit) = u16::try_from(unit) else {
            return false;
        };
        let scalar = match unit {
            0xd800..=0xdbff => {
                self.high = Some(unit);
                return false;
            }
            0xdc00..=0xdfff => {
                let Some(high) = preceding else { return false };
                0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(unit) - 0xdc00)
            }
            _ => u32::from(unit),
        };
        let Some(ch) = char::from_u32(scalar) else {
            return false;
        };
        if ch == '\u{1}' && !self.composing && !text.is_empty() {
            // Unicode WM_CHAR for Ctrl+A. The owning menu's keyboard queue
            // is the only source, independent of asynchronous modifier timing.
            self.selection = Selection::All;
            return true;
        }
        if ch.is_control() || (!self.selected() && text.chars().count() >= LIMIT) {
            return false;
        }
        if self.selected() {
            text.clear();
            self.clear_selection();
        }
        text.push(ch);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn composition_owns_the_placeholder_and_caret_until_commit_or_cancel() {
        let mut q = Query::default();
        assert_eq!(q.display("", "搜索", false), "搜索");
        assert_eq!(q.display("", "搜索", true), "|搜索");
        q.composing = true;
        assert_eq!(q.display("", "搜索", true), "");
        assert_eq!(q.display("系统", "搜索", true), "系统");
        q.reset();
        assert_eq!(q.display("系统设置", "搜索", true), "系统设置|");
    }

    #[test]
    fn selecting_the_query_is_reversible_until_a_scalar_commits() {
        for word in ["设置", "日本語", "한글", "test"] {
            let mut q = Query::default();
            let mut text = word.to_string();
            assert!(q.append(&mut text, 1));
            assert!(q.selected());
            assert_eq!(q.display(&text, "search", true), word);
            q.composing = true;
            assert_eq!(q.display(&text, "search", true), "");
            assert!(!q.erase(&mut text, VK_BACK));
            q.composing = false;
            assert_eq!(q.display(&text, "search", true), word);
            assert!(!q.append(&mut text, 0xd840));
            assert!(q.selected());
            assert_eq!(text, word);
            assert!(q.append(&mut text, 0xdc00));
            assert_eq!(text, "𠀀");
            assert!(!q.selected());
        }
    }

    #[test]
    fn delete_and_backspace_clear_selected_text_even_at_capacity() {
        let mut q = Query::default();
        let mut text = "算".repeat(64);
        assert!(!q.append(&mut text, 65));
        assert!(q.append(&mut text, 1));
        assert!(q.append(&mut text, 65));
        assert_eq!(text, "A");
        assert!(!q.erase(&mut text, VK_DELETE));
        assert!(q.append(&mut text, 66));
        assert!(q.erase(&mut text, VK_BACK));
        assert_eq!(text, "A");
        for key in [VK_BACK, VK_DELETE] {
            text.push_str("文字");
            assert!(q.append(&mut text, 1));
            assert!(q.erase(&mut text, key));
            assert!(text.is_empty());
            assert!(!q.selected());
            assert!(!q.append(&mut text, 1));
        }
    }

    #[test]
    fn high_dpi_and_long_queries_remain_inside_the_search_field() {
        for n in [1, 2, 3] {
            let rc = Area {
                left: 10 * n,
                top: 412 * n,
                right: 262 * n,
                bottom: 444 * n,
            };
            let left = Anchor::new(rc, 42 * n, 0, 16 * n).unwrap();
            let right = Anchor::new(rc, 42 * n, i32::MAX, 16 * n).unwrap();
            assert_eq!(left.caret.x, 42 * n);
            assert_eq!(left.caret.y, 420 * n);
            assert_eq!(right.caret.x, rc.right - 1);
            let candidate = right.candidate(2);
            assert_eq!(candidate.dwIndex, 2);
            assert_eq!(candidate.rcArea.top, rc.top);
            assert_eq!(candidate.dwStyle, CFS_EXCLUDE);
        }
        assert!(Anchor::new(Area::default(), 0, 0, 18).is_none());
    }
    #[test]
    fn candidate_mask_preserves_the_requested_list_indices() {
        assert_eq!(candidate_indices(0).collect::<Vec<_>>(), vec![0]);
        assert_eq!(
            candidate_indices(0x8000_0005).collect::<Vec<_>>(),
            vec![0, 2, 31]
        );
    }
    #[test]
    fn one_line_of_what_is_pasted_is_typed() {
        let text = |typed: Vec<u16>| String::from_utf16(&typed).unwrap();
        assert_eq!(text(typed("\r\n\t 记事本 𠮷 \r\n画图")), "记事本 𠮷");
        assert_eq!(text(typed("  \r\n")), "");
        // Ctrl+A and Ctrl+V themselves.
        assert_eq!(text(typed("a\u{1}\t\u{16}b")), "ab");
        assert_eq!(text(typed(&"中".repeat(100))).chars().count(), LIMIT);
    }
    #[test]
    fn unicode_search_decodes_pairs_without_collecting_control_characters() {
        let mut state = Query::default();
        let mut text = String::new();
        for unit in "计算器電卓한글𠮷\u{8}".encode_utf16() {
            state.append(&mut text, unit as usize);
        }
        assert_eq!(text, "计算器電卓한글𠮷");
        assert!(!state.append(&mut text, 0xdc01));
        assert!(!state.append(&mut text, 0xd802));
        state.reset();
        assert!(!state.append(&mut text, 0xdc01));
        for _ in 0..100 {
            state.append(&mut text, '中' as usize);
        }
        assert_eq!(text.chars().count(), 64);
    }
}
