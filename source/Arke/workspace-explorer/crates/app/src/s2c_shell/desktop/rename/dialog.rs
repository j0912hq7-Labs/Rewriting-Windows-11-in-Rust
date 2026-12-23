//! Native Unicode modal input, so IME, tab order, Enter and Escape use USER32.
use super::super::super::ffi;
use super::super::super::l10n::{self, ShellLang};
use super::super::super::shell_loop::modal;
use super::{NAME_MAX, invalid};
use std::cell::Cell;
use std::io;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    BS_DEFPUSHBUTTON, DS_CENTER, DS_MODALFRAME, DS_SETFONT, DialogBoxIndirectParamW,
    ES_AUTOHSCROLL, EndDialog, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, IDOK,
    MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_OKCANCEL, MessageBoxW, SendMessageW,
    SetWindowTextW, WM_CLOSE, WM_COMMAND, WM_INITDIALOG, WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::PCWSTR;

const EDIT: u16 = 100;
const OK: u16 = 1;
const CANCEL: u16 = 2;
const EM_SETSEL: u32 = 0x00b1;

thread_local! {
    // The single active editor on this UI thread moves the initial/reply text.
    // No application pointer is passed to the dialog or stored in a window.
    static TEXT: Cell<Option<String>> = const { Cell::new(None) };
}

struct Words {
    menu: &'static str,
    title: &'static str,
    prompt: &'static str,
    ok: &'static str,
    cancel: &'static str,
    extension: &'static str,
}

fn words() -> Words {
    let (menu, title, prompt, ok, cancel, extension) = match l10n::current_lang() {
        ShellLang::ZhHans => (
            "重命名(&N)\tF2",
            "重命名",
            "新名称(&N)",
            "确定",
            "取消",
            "更改扩展名可能导致文件无法打开。确定要更改吗？",
        ),
        ShellLang::ZhHant => (
            "重新命名(&N)\tF2",
            "重新命名",
            "新名稱(&N)",
            "確定",
            "取消",
            "變更副檔名可能會導致檔案無法開啟。確定要變更嗎？",
        ),
        ShellLang::En => (
            "Re&name\tF2",
            "Rename",
            "&New name",
            "OK",
            "Cancel",
            "Changing the extension may make this file unusable. Continue?",
        ),
        ShellLang::Ja => (
            "名前の変更(&N)\tF2",
            "名前の変更",
            "新しい名前(&N)",
            "OK",
            "キャンセル",
            "拡張子を変更するとファイルを開けなくなることがあります。変更しますか？",
        ),
        ShellLang::Ko => (
            "이름 바꾸기(&N)\tF2",
            "이름 바꾸기",
            "새 이름(&N)",
            "확인",
            "취소",
            "확장자를 변경하면 파일을 열지 못할 수 있습니다. 계속하시겠습니까?",
        ),
    };
    Words {
        menu,
        title,
        prompt,
        ok,
        cancel,
        extension,
    }
}

pub(super) fn menu_text() -> &'static str {
    words().menu
}

pub(super) fn error(owner: ffi::HWND, failure: &io::Error) {
    let title = ffi::wide(words().title);
    let text = ffi::wide(&failure.to_string());
    // SAFETY: both UTF-16 buffers live through this modal call.
    modal(|| unsafe {
        MessageBoxW(
            Some(HWND(owner)),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    });
}

pub(super) fn confirm_extension(owner: ffi::HWND) -> bool {
    let copy = words();
    let title = ffi::wide(copy.title);
    let text = ffi::wide(copy.extension);
    // SAFETY: the buffers are owned here. Cancel, Escape and failure all decline the change.
    modal(|| unsafe {
        MessageBoxW(
            Some(HWND(owner)),
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDOK
    })
}

fn dword(data: &mut Vec<u16>, value: u32) {
    data.extend([value as u16, (value >> 16) as u16]);
}

fn control(data: &mut Vec<u16>, id: u16, atom: u16, rect: [u16; 4], style: u32, text: &str) {
    if !data.len().is_multiple_of(2) {
        data.push(0);
    }
    dword(data, WS_CHILD.0 | WS_VISIBLE.0 | style);
    dword(data, 0);
    data.extend(rect);
    data.extend([id, 0xffff, atom]);
    data.extend(ffi::wide(text));
    data.push(0);
}

fn template(copy: &Words) -> Vec<u32> {
    let mut data = Vec::new();
    let style =
        WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | (DS_CENTER | DS_MODALFRAME | DS_SETFONT) as u32;
    dword(&mut data, style);
    dword(&mut data, 0);
    data.extend([4, 0, 0, 268, 81, 0, 0]);
    data.extend(ffi::wide(copy.title));
    data.push(9);
    data.extend(ffi::wide("Segoe UI"));
    control(&mut data, 101, 0x82, [10, 8, 248, 12], 0, copy.prompt);
    control(
        &mut data,
        EDIT,
        0x81,
        [10, 22, 248, 17],
        WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32,
        "",
    );
    control(
        &mut data,
        OK,
        0x80,
        [132, 52, 59, 18],
        WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
        copy.ok,
    );
    control(
        &mut data,
        CANCEL,
        0x80,
        [199, 52, 59, 18],
        WS_TABSTOP.0,
        copy.cancel,
    );
    if !data.len().is_multiple_of(2) {
        data.push(0);
    }
    data.as_chunks::<2>()
        .0
        .iter()
        .map(|s| u32::from(s[0]) | (u32::from(s[1]) << 16))
        .collect()
}

fn edit(hwnd: HWND) -> io::Result<HWND> {
    // SAFETY: this is the ID of the EDIT in the current template.
    Ok(unsafe { GetDlgItem(Some(hwnd), i32::from(EDIT)) }?)
}

fn initialize(hwnd: HWND, selection: LPARAM) -> io::Result<()> {
    let input = edit(hwnd)?;
    let text = TEXT.take().ok_or_else(invalid)?;
    let value = ffi::wide(&text);
    // SAFETY: controls belong to the current UI thread. SetWindowTextW copies
    // the text, and EM_SETSEL uses UTF-16 offsets, not string pointers.
    unsafe {
        SetWindowTextW(input, PCWSTR(value.as_ptr()))?;
        ffi::SetFocus(input.0);
        SendMessageW(input, EM_SETSEL, Some(WPARAM(0)), Some(selection));
    }
    Ok(())
}

fn answer(hwnd: HWND) -> io::Result<String> {
    let input = edit(hwnd)?;
    let mut value = [0u16; NAME_MAX + 1];
    // SAFETY: valid edit and a sized UTF-16 destination including the NUL.
    let (count, got) = unsafe {
        (
            GetWindowTextLengthW(input),
            GetWindowTextW(input, &mut value),
        )
    };
    if count < 0 || count as usize > NAME_MAX || got != count {
        return Err(invalid());
    }
    String::from_utf16(&value[..count as usize]).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

fn finish(hwnd: HWND, status: isize) {
    // SAFETY: only called inside the active modal dialog's own procedure.
    if let Err(e) = unsafe { EndDialog(hwnd, status) } {
        log::warn!("s2c-desktop: ending rename dialog: {e}");
    }
}

// SAFETY: USER32 invokes this DLGPROC synchronously on the dialog thread. We
// consume only control IDs and a numeric selection offset, never raw pointers.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            if let Err(e) = initialize(hwnd, l) {
                log::warn!("s2c-desktop: initializing rename dialog: {e}");
                finish(hwnd, -1);
            }
            return 0; // We set focus and the initial selection ourselves.
        }
        WM_CLOSE => finish(hwnd, 0),
        WM_COMMAND => match w.0 as u16 {
            CANCEL => finish(hwnd, 0),
            OK => match answer(hwnd) {
                Ok(s) => {
                    TEXT.set(Some(s));
                    finish(hwnd, 1);
                }
                Err(e) => error(hwnd.0, &e),
            },
            _ => return 0,
        },
        _ => return 0,
    }
    1
}

pub(super) fn ask(owner: ffi::HWND, text: &str, selection: usize) -> io::Result<Option<String>> {
    let data = template(&words());
    TEXT.set(Some(text.to_owned()));
    // SAFETY: synchronous dialog, DWORD-aligned template and a live owner.
    // Only a bounded integer (the selection length) travels in LPARAM.
    let result = modal(|| unsafe {
        let module = HINSTANCE(ffi::GetModuleHandleW(std::ptr::null()));
        DialogBoxIndirectParamW(
            Some(module),
            data.as_ptr().cast(),
            Some(HWND(owner)),
            Some(procedure),
            LPARAM(selection as isize),
        )
    });
    let reply = TEXT.take();
    match result {
        0 => Ok(None),
        1 => reply.map(Some).ok_or_else(invalid),
        _ => Err(io::Error::last_os_error()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after_text(data: &[u16], from: usize) -> usize {
        from + data[from..].iter().take_while(|&&n| n != 0).count() + 1
    }

    #[test]
    fn native_dialog_has_aligned_edit_and_default_buttons() {
        let data: Vec<_> = template(&words())
            .iter()
            .flat_map(|n| [*n as u16, (n >> 16) as u16])
            .collect();
        assert_eq!(data[4], 4);
        assert_eq!(&data[9..11], &[0, 0]); // default menu and class
        let title_end = after_text(&data, 11);
        assert_eq!(data[title_end], 9);
        let mut cursor = after_text(&data, title_end + 1);
        for (id, atom) in [(101, 0x82), (EDIT, 0x81), (OK, 0x80), (CANCEL, 0x80)] {
            let at = cursor.next_multiple_of(2);
            assert_eq!(&data[at + 8..at + 11], &[id, 0xffff, atom]);
            if id == OK {
                assert_ne!(data[at] & BS_DEFPUSHBUTTON as u16, 0);
            }
            cursor = after_text(&data, at + 11);
            assert_eq!(data[cursor], 0); // no creation data
            cursor += 1;
        }
        assert_eq!(cursor.next_multiple_of(2), data.len());
    }
}
