//! Modal Explorer Options applet. Standard dialog controls provide keyboard
//! navigation, scaling, focus cues, accessibility and system theme behavior.
use super::ffi;
use super::folder_options::{self, KEYS};
use super::l10n::{self, ShellLang};
use std::cell::Cell;
use std::io;
use std::process::ExitCode;
use std::ptr::null;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_MULTILINE,
    BS_PUSHLIKE, DS_CENTER, DS_MODALFRAME, DS_SETFONT, DialogBoxIndirectParamW, EndDialog,
    GetDlgItem, MB_ICONERROR, MB_OK, MessageBoxW, PostMessageW, SW_HIDE, SW_SHOW, SendMessageW,
    ShowWindow, WM_CLOSE, WM_COMMAND, WM_INITDIALOG, WS_CAPTION, WS_CHILD, WS_GROUP, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::PCWSTR;

const SECTION: u16 = 100;
const TOGGLE: u16 = 110;
const OK: u16 = 1;
const CANCEL: u16 = 2;
const APPLY: u16 = 3;
const DEFAULTS: u16 = 4;
const WM_SAVED: u32 = ffi::WM_APP + 0x27c;
const WM_SWITCH: u32 = ffi::WM_APP + 0x27d;

#[derive(Clone, Copy)]
struct Dialog {
    original: u16,
    page: usize,
    applying: bool,
    close_after: bool,
}

thread_local! {
    static STATE: Cell<Dialog> = const { Cell::new(Dialog { original:0, page:0, applying:false, close_after:false }) };
}

fn labels(lang: ShellLang) -> [&'static str; 17] {
    match lang {
        ShellLang::ZhHans => [
            "文件资源管理器选项",
            "常规",
            "查看",
            "搜索",
            "单击打开项目",
            "双击空白处返回上一级文件夹",
            "记住各文件夹的视图设置",
            "显示隐藏的文件、文件夹和驱动器",
            "显示已知文件类型的扩展名",
            "显示受保护的操作系统文件",
            "按 Ctrl+K 时搜索整台电脑",
            "使用最近打开的文件和文件夹改进搜索结果排序",
            "全局搜索跳过编译目录和软件包缓存",
            "确定",
            "取消",
            "应用",
            "还原默认值",
        ],
        ShellLang::ZhHant => [
            "檔案總管選項",
            "一般",
            "檢視",
            "搜尋",
            "按一下開啟項目",
            "按兩下空白處回到上一層資料夾",
            "記住各資料夾的檢視設定",
            "顯示隱藏的檔案、資料夾和磁碟機",
            "顯示已知檔案類型的副檔名",
            "顯示受保護的作業系統檔案",
            "按 Ctrl+K 時搜尋整部電腦",
            "以最近開啟的檔案和資料夾改善搜尋結果排序",
            "全域搜尋略過編譯目錄和套件快取",
            "確定",
            "取消",
            "套用",
            "還原預設值",
        ],
        ShellLang::En => [
            "File Explorer Options",
            "General",
            "View",
            "Search",
            "Single-click to open an item",
            "Double-click empty space to go up one folder",
            "Remember view settings for each folder",
            "Show hidden files, folders and drives",
            "Show extensions for known file types",
            "Show protected operating system files",
            "Search the whole PC with Ctrl+K",
            "Use recent files and folders to rank search results",
            "Skip build and package cache folders in global search",
            "OK",
            "Cancel",
            "Apply",
            "Restore Defaults",
        ],
        ShellLang::Ja => [
            "エクスプローラーのオプション",
            "全般",
            "表示",
            "検索",
            "シングルクリックで項目を開く",
            "空白部分をダブルクリックして上の階層に移動",
            "フォルダーごとの表示設定を記憶する",
            "隠しファイル、隠しフォルダー、隠しドライブを表示する",
            "登録されている拡張子を表示する",
            "保護されたオペレーティング システム ファイルを表示する",
            "Ctrl+K で PC 全体を検索する",
            "最近開いたファイルとフォルダーを検索結果の順位に反映する",
            "全体検索でビルドとパッケージ キャッシュのフォルダーを除外する",
            "OK",
            "キャンセル",
            "適用",
            "既定値に戻す",
        ],
        ShellLang::Ko => [
            "파일 탐색기 옵션",
            "일반",
            "보기",
            "검색",
            "한 번 클릭해서 항목 열기",
            "빈 곳을 두 번 클릭하여 상위 폴더로 이동",
            "각 폴더의 보기 설정 기억",
            "숨김 파일, 폴더 및 드라이브 표시",
            "알려진 파일 형식의 파일 확장명 표시",
            "보호된 운영 체제 파일 표시",
            "Ctrl+K로 PC 전체 검색",
            "최근 파일과 폴더를 검색 결과 정렬에 반영",
            "전체 검색에서 빌드 폴더 및 패키지 캐시 제외",
            "확인",
            "취소",
            "적용",
            "기본값 복원",
        ],
    }
}

// DLGTEMPLATE entries use 16-bit fields with DWORD-aligned item boundaries.
fn dword(out: &mut Vec<u16>, n: u32) {
    out.extend([n as u16, (n >> 16) as u16]);
}
fn button(out: &mut Vec<u16>, id: u16, text: &str, rect: [u16; 4], extra: u32) {
    if !out.len().is_multiple_of(2) {
        out.push(0);
    }
    dword(out, WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | extra);
    dword(out, 0);
    out.extend(rect);
    out.extend([id, 0xffff, 0x0080]); // BUTTON class atom
    out.extend(ffi::wide(text));
    out.push(0);
}

fn template(lang: ShellLang) -> Vec<u32> {
    let words = labels(lang);
    let mut data = Vec::new();
    let style =
        WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | (DS_CENTER | DS_MODALFRAME | DS_SETFONT) as u32;
    dword(&mut data, style);
    dword(&mut data, 0);
    data.extend([16, 0, 0, 304, 164, 0, 0]); // controls, x, y, width, height, no menu, dialog class
    data.extend(ffi::wide(words[0]));
    data.push(9);
    data.extend(ffi::wide("Segoe UI"));
    for i in 0..3u16 {
        let group = if i == 0 { WS_GROUP.0 } else { 0 };
        button(
            &mut data,
            SECTION + i,
            words[1 + i as usize],
            [10 + i * 96, 10, 92, 19],
            group | (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32,
        );
    }
    for i in 0..9u16 {
        button(
            &mut data,
            TOGGLE + i,
            words[4 + i as usize],
            [15, 36 + (i % 3) * 24, 276, 22],
            WS_GROUP.0 | (BS_AUTOCHECKBOX | BS_MULTILINE) as u32,
        );
    }
    button(&mut data, DEFAULTS, words[16], [10, 109, 87, 18], 0);
    button(
        &mut data,
        OK,
        words[13],
        [107, 136, 59, 18],
        BS_DEFPUSHBUTTON as u32,
    );
    button(&mut data, CANCEL, words[14], [171, 136, 59, 18], 0);
    button(&mut data, APPLY, words[15], [235, 136, 59, 18], 0);
    if data.len() % 2 != 0 {
        data.push(0);
    }
    data.chunks_exact(2)
        .map(|x| u32::from(x[0]) | (u32::from(x[1]) << 16))
        .collect()
}

fn control(hwnd: HWND, id: u16) -> Option<HWND> {
    // SAFETY: the ID is always one of the template's controls.
    unsafe { GetDlgItem(Some(hwnd), i32::from(id)) }.ok()
}

fn checked(hwnd: HWND, id: u16, value: bool) {
    if let Some(child) = control(hwnd, id) {
        // SAFETY: BM_SETCHECK takes an integer, no borrowed pointer.
        unsafe {
            SendMessageW(child, BM_SETCHECK, Some(WPARAM(usize::from(value))), None);
        }
    }
}

fn values(hwnd: HWND) -> u16 {
    let mut value = 0;
    for i in 0..KEYS.len() as u16 {
        if let Some(child) = control(hwnd, TOGGLE + i) {
            // SAFETY: all toggle HWNDs are check buttons on the dialog thread.
            if unsafe { SendMessageW(child, BM_GETCHECK, None, None) }.0 == 1 {
                value |= 1 << i;
            }
        }
    }
    value
}

fn enable(hwnd: HWND, id: u16, active: bool) {
    if let Some(child) = control(hwnd, id) {
        // SAFETY: child is resolved immediately before use on the UI thread.
        unsafe {
            let _ = EnableWindow(child, active);
        }
    }
}

fn switch_page(hwnd: HWND, selected: usize) {
    if selected > 2 {
        return;
    }
    STATE.set(Dialog {
        page: selected,
        ..STATE.get()
    });
    for page in 0..3u16 {
        checked(hwnd, SECTION + page, page as usize == selected);
    }
    for i in 0..KEYS.len() as u16 {
        if let Some(child) = control(hwnd, TOGGLE + i) {
            let show = i as usize / 3 == selected;
            // SAFETY: toggle controls stay alive even on the hidden pages.
            unsafe {
                let _ = ShowWindow(child, if show { SW_SHOW } else { SW_HIDE });
            }
        }
    }
}

fn set_busy(hwnd: HWND, busy: bool) {
    STATE.set(Dialog {
        applying: busy,
        ..STATE.get()
    });
    for id in (OK..=DEFAULTS)
        .chain(SECTION..SECTION + 3)
        .chain(TOGGLE..TOGGLE + 9)
    {
        enable(hwnd, id, !busy);
    }
}

fn report(owner: Option<HWND>, error: &io::Error) {
    log::error!("s2c-options: {error}");
    let title = ffi::wide(labels(l10n::current_lang())[0]);
    let text = ffi::wide(&error.to_string());
    // SAFETY: local UTF-16 strings outlive the modal message box.
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn finish(hwnd: HWND, status: isize) {
    // SAFETY: this procedure was created by DialogBoxIndirectParamW.
    unsafe {
        let _ = EndDialog(hwnd, status);
    }
}

fn apply_async(hwnd: HWND, close: bool) {
    let after = values(hwnd);
    let before = STATE.get().original;
    if before == after {
        if close {
            finish(hwnd, 1);
        }
        return;
    }
    STATE.set(Dialog {
        close_after: close,
        ..STATE.get()
    });
    set_busy(hwnd, true);
    let id = hwnd.0 as usize;
    let spawn = std::thread::Builder::new()
        .name("s2c-options-save".into())
        .spawn(move || {
            let status = match folder_options::apply(before, after) {
                Ok(()) => 0,
                Err(e) => {
                    log::error!("s2c-options: saving failed: {e}");
                    e.raw_os_error().unwrap_or(31)
                }
            };
            // SAFETY: the modal dialog stays alive while applying. Only integer data crosses threads.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(id as *mut _)),
                    WM_SAVED,
                    WPARAM(after as usize),
                    LPARAM(status as isize),
                );
            }
        });
    if let Err(e) = spawn {
        set_busy(hwnd, false);
        report(Some(hwnd), &e);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    let state = STATE.get();
    match msg {
        WM_INITDIALOG => {
            for i in 0..KEYS.len() as u16 {
                checked(hwnd, TOGGLE + i, state.original & (1 << i) != 0);
            }
            switch_page(hwnd, state.page);
            enable(hwnd, APPLY, false);
        }
        WM_SWITCH if !state.applying => switch_page(hwnd, w.0),
        WM_COMMAND => {
            if state.applying {
                return 1;
            }
            match w.0 as u16 {
                OK => apply_async(hwnd, true),
                CANCEL => finish(hwnd, 0),
                APPLY => apply_async(hwnd, false),
                DEFAULTS => {
                    let defaults = folder_options::defaults();
                    for i in (state.page * 3)..(state.page * 3 + 3) {
                        checked(hwnd, TOGGLE + i as u16, defaults & (1 << i) != 0);
                    }
                    enable(hwnd, APPLY, values(hwnd) != state.original);
                }
                id if (SECTION..SECTION + 3).contains(&id) => {
                    switch_page(hwnd, usize::from(id - SECTION));
                }
                id if (TOGGLE..TOGGLE + 9).contains(&id) => {
                    enable(hwnd, APPLY, values(hwnd) != state.original);
                }
                _ => return 0,
            }
        }
        WM_SAVED if state.applying => {
            set_busy(hwnd, false);
            if l.0 == 0 {
                STATE.set(Dialog {
                    original: w.0 as u16,
                    ..STATE.get()
                });
                enable(hwnd, APPLY, false);
                if state.close_after {
                    finish(hwnd, 1);
                }
            } else {
                report(Some(hwnd), &io::Error::from_raw_os_error(l.0 as i32));
            }
        }
        WM_CLOSE => {
            if !state.applying {
                finish(hwnd, 0);
            }
        }
        _ => return 0,
    }
    1
}

pub(super) fn title() -> &'static str {
    labels(l10n::current_lang())[0]
}

pub(super) fn run(page: usize) -> ExitCode {
    let lang = l10n::current_lang();
    let title = ffi::wide(labels(lang)[0]);
    let class = ffi::wide("#32770");
    // SAFETY: the class name and title are stable for the duration of the call.
    let existing = unsafe { ffi::FindWindowW(class.as_ptr(), title.as_ptr()) };
    if !existing.is_null() {
        // SAFETY: page is a bounded integer and no arbitrary command is sent.
        unsafe {
            ffi::PostMessageW(existing, WM_SWITCH, page, 0);
            ffi::SetForegroundWindow(existing);
        }
        return ExitCode::SUCCESS;
    }
    let original = match folder_options::read() {
        Ok(value) => value,
        Err(err) => {
            report(None, &err);
            return ExitCode::FAILURE;
        }
    };
    STATE.set(Dialog {
        original,
        page,
        applying: false,
        close_after: false,
    });
    let template = template(lang);
    // SAFETY: NULL asks for the current process module.
    let module = HINSTANCE(unsafe { ffi::GetModuleHandleW(null()) });
    // SAFETY: Vec<u32> supplies DWORD alignment and remains live throughout the modal loop.
    let code = unsafe {
        DialogBoxIndirectParamW(
            Some(module),
            template.as_ptr().cast(),
            None,
            Some(procedure),
            LPARAM(0),
        )
    };
    if code < 0 {
        report(None, &io::Error::last_os_error());
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_language_has_three_pages_nine_options_and_four_commands() {
        for lang in [
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::En,
            ShellLang::Ja,
            ShellLang::Ko,
        ] {
            let labels = labels(lang);
            assert!(labels.iter().all(|text| !text.is_empty()));
            assert!(labels[10].contains("Ctrl+K"));
            assert!(!labels[10].contains("Ctrl+T"));
            let data = template(lang);
            assert_eq!(data[2] as u16, 16);
            assert_eq!(data.as_ptr().align_offset(4), 0);
            let words: Vec<u16> = data
                .iter()
                .flat_map(|x| [*x as u16, (*x >> 16) as u16])
                .collect();
            assert_eq!(
                words.windows(2).filter(|x| *x == [0xffff, 0x0080]).count(),
                16
            );
        }
    }
}
