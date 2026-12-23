//! The letters of the native menus. In Chinese, Japanese and Korean the letter of a row stands in
//! brackets behind it, "打开方式(H)", and Windows only takes the key when an "&" marks it. The
//! texts of the shell are used for buttons and lists too and have no mark, so the rows get it here,
//! when their menu opens.
use windows::Win32::UI::WindowsAndMessaging::{
    GetMenuItemCount, GetMenuItemInfoW, HMENU, MENUITEMINFOW, MFT_OWNERDRAW, MFT_SEPARATOR,
    MIIM_FTYPE, MIIM_STRING, MIIM_SUBMENU, SetMenuItemInfoW,
};
use windows::core::PWSTR;

use super::ffi;

/// Deeper than any menu of the shell.
const MOST_DEPTH: u32 = 8;
/// A row is one line. Longer ones have no letter.
const LONGEST: usize = 512;

/// "打开方式(H)..." as "打开方式(&H)...". `None` for a text without such a letter, and for one
/// that has a mark already.
fn marked(text: &str) -> Option<String> {
    // Behind a tab stands the key that does the same without the menu.
    let label = text.split('\t').next().unwrap_or_default();
    let label = label.trim_end_matches(['.', '…', ' ']);
    let before = label.strip_suffix(')')?;
    let (at, letter) = before.char_indices().next_back()?;
    let is_letter = letter.is_ascii_uppercase() || letter.is_ascii_digit();
    (is_letter && before[..at].ends_with('(') && !text.contains('&'))
        .then(|| format!("{}&{}", &text[..at], &text[at..]))
}

/// Marks the letters of all rows of `menu` and of the menus in it.
pub(super) fn mark(menu: ffi::HMENU) {
    level(HMENU(menu), 0);
}

fn level(menu: HMENU, depth: u32) {
    // SAFETY: Windows checks the handle.
    let count = unsafe { GetMenuItemCount(Some(menu)) };
    for row in 0..u32::try_from(count).unwrap_or(0) {
        let mut text = [0u16; LONGEST];
        let mut info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STRING | MIIM_SUBMENU,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            cch: LONGEST as u32,
            ..Default::default()
        };
        // SAFETY: the structure has its size, and the buffer the length given with it.
        if unsafe { GetMenuItemInfoW(menu, row, true, &raw mut info) }.is_err() {
            continue;
        }
        if !info.hSubMenu.is_invalid() && depth < MOST_DEPTH {
            level(info.hSubMenu, depth + 1);
        }
        // A row that its owner draws has no text of its own.
        if info.fType.0 & (MFT_OWNERDRAW.0 | MFT_SEPARATOR.0) != 0 {
            continue;
        }
        let Some(text) = marked(&ffi::from_wide_nul(&text)) else {
            continue;
        };
        let mut text = ffi::wide(&text);
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_STRING,
            dwTypeData: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        // SAFETY: the text ends with a zero and is copied. Picture and state stay as they are.
        if let Err(error) = unsafe { SetMenuItemInfoW(menu, row, true, &raw const info) } {
            log::debug!("s2c-shell: a row of a menu has no letter: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn the_letter_in_brackets_is_marked_once() {
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(marked("打开方式(H)..."), some("打开方式(&H)..."));
        assert_eq!(marked("打开方式(H)…"), some("打开方式(&H)…"));
        assert_eq!(marked("刷新(E)"), some("刷新(&E)"));
        assert_eq!(marked("删除(D)\tDel"), some("删除(&D)\tDel"));
        assert_eq!(marked("(X)"), some("(&X)"));
        for text in [
            "刷新",
            "",
            "()",
            ")",
            "打开(&O)",
            "R&&D(A)",
            "新建(文件)",
            "新建(a)",
            "报告(AB)",
            "报告(A) 副本",
            "还原\tCtrl+(Z)",
        ] {
            assert_eq!(marked(text), None, "{text}");
        }
    }

    #[test]
    fn rows_of_a_menu_and_of_the_menus_in_it_get_their_letter() {
        const GRAYED: u32 = 1;
        let text = |menu, row| {
            let mut buffer = [0u16; 64];
            // SAFETY: a menu made below, and a buffer with its length.
            let length = unsafe {
                windows::Win32::UI::WindowsAndMessaging::GetMenuStringW(
                    HMENU(menu),
                    row,
                    Some(&mut buffer),
                    windows::Win32::UI::WindowsAndMessaging::MF_BYPOSITION,
                )
            };
            String::from_utf16(&buffer[..length as usize]).unwrap()
        };
        // SAFETY: menus of this test, destroyed at the end. The texts live through the calls.
        unsafe {
            let (menu, inner) = (ffi::CreatePopupMenu(), ffi::CreatePopupMenu());
            let row = |menu, flags, id, text: &str| {
                assert_ne!(
                    ffi::AppendMenuW(menu, flags, id, ffi::wide(text).as_ptr()),
                    0
                );
            };
            row(inner, ffi::MF_STRING, 1, "大图标(R)");
            row(menu, ffi::MF_POPUP, inner as usize, "查看(V)");
            assert_ne!(ffi::AppendMenuW(menu, ffi::MF_SEPARATOR, 0, null_mut()), 0);
            row(menu, GRAYED, 2, "清空回收站(B)");
            row(menu, ffi::MF_STRING, 3, "属性");
            for _ in 0..2 {
                mark(menu);
                assert_eq!(text(inner, 0), "大图标(&R)");
                assert_eq!(text(menu, 0), "查看(&V)");
                assert_eq!(text(menu, 1), "");
                assert_eq!(text(menu, 2), "清空回收站(&B)");
                assert_eq!(text(menu, 3), "属性");
            }
            let state = |id| {
                windows::Win32::UI::WindowsAndMessaging::GetMenuState(
                    HMENU(menu),
                    id,
                    windows::Win32::UI::WindowsAndMessaging::MF_BYCOMMAND,
                )
            };
            assert_eq!(state(2) & GRAYED, GRAYED);
            assert_eq!(state(3) & GRAYED, 0);
            assert_ne!(ffi::DestroyMenu(menu), 0);
        }
    }
}
