//! File transfers and the Windows extension menu shared by Progman and the GDI
//! folder window. Reuse Arke's CF_HDROP/Preferred DropEffect implementation,
//! interactive file operation engine and isolated Shell menu host.
pub(super) mod integrated;
pub(super) mod reader;

use super::ffi::{self, HMENU, HWND, POINT, wide};
use super::l10n::{self, ShellLang};
use arke_platform::types::{
    ClipboardFiles, FileOp, OpOutcome, ShellMenu, ShellMenuEntry, WindowRef,
};
use arke_platform::windows::fileops;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::ptr::null;
use std::sync::LazyLock;
use std::sync::mpsc::{SyncSender, sync_channel};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW,
};
use windows::core::PCWSTR;

pub(super) const COPY: i32 = 0x7101;
pub(super) const CUT: i32 = 0x7102;
pub(super) const PASTE: i32 = 0x7103;
pub(super) const MORE: i32 = 0x7104;
pub(super) const RECYCLE: i32 = 0x7105;
pub(super) const WM_CHANGED: u32 = ffi::WM_APP + 0x27e;
pub(super) const WM_MENU: u32 = ffi::WM_APP + 0x27f;
const GRAYED: u32 = 1;

/// A slow or empty host reply is visible only after an explicit request to
/// open More or a deferred submenu. No command is mapped to this status row.
pub(super) fn unavailable(source: &reader::Reader) -> Option<HMENU> {
    let labels = match l10n::current_lang() {
        ShellLang::ZhHans => ["没有其他可用选项", "扩展尚未就绪，请稍后重试"],
        ShellLang::ZhHant => ["沒有其他可用選項", "擴充功能尚未就緒，請稍後再試"],
        ShellLang::Ja => ["他の項目はありません", "拡張機能を準備中です。後でもう一度お試しください"],
        ShellLang::Ko => ["다른 옵션이 없습니다", "확장 기능을 준비 중입니다. 나중에 다시 시도하세요"],
        ShellLang::En => ["No more options available", "Extension not ready. Try again later."],
    };
    let label = wide(labels[usize::from(source.incomplete())]);
    // SAFETY: the native menu copies this local buffer. On success the caller
    // owns the menu and will destroy it when tracking returns.
    unsafe {
        let menu = ffi::CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        if ffi::AppendMenuW(menu, GRAYED, 0, label.as_ptr()) == 0 {
            let _ = ffi::DestroyMenu(menu);
            return None;
        }
        Some(menu)
    }
}

fn words(lang: ShellLang) -> [&'static str; 6] {
    match lang {
        ShellLang::ZhHans => [
            "复制(&C)\tCtrl+C",
            "剪切(&X)\tCtrl+X",
            "粘贴(&V)\tCtrl+V",
            "显示更多选项(&M)",
            "删除(&D)\tDel",
            "文件操作",
        ],
        ShellLang::ZhHant => [
            "複製(&C)\tCtrl+C",
            "剪下(&X)\tCtrl+X",
            "貼上(&V)\tCtrl+V",
            "顯示其他選項(&M)",
            "刪除(&D)\tDel",
            "檔案作業",
        ],
        ShellLang::En => [
            "&Copy\tCtrl+C",
            "Cu&t\tCtrl+X",
            "&Paste\tCtrl+V",
            "Show &more options",
            "&Delete\tDel",
            "File operations",
        ],
        ShellLang::Ja => [
            "コピー(&C)\tCtrl+C",
            "切り取り(&X)\tCtrl+X",
            "貼り付け(&V)\tCtrl+V",
            "その他のオプションを確認(&M)",
            "削除(&D)\tDel",
            "ファイル操作",
        ],
        ShellLang::Ko => [
            "복사(&C)\tCtrl+C",
            "잘라내기(&X)\tCtrl+X",
            "붙여넣기(&V)\tCtrl+V",
            "더 많은 옵션 표시(&M)",
            "삭제(&D)\tDel",
            "파일 작업",
        ],
    }
}

pub(super) fn append(menu: HMENU, id: i32) {
    let Some(index) = id.checked_sub(COPY).filter(|i| (0..5).contains(i)) else {
        return;
    };
    let title = wide(words(l10n::current_lang())[index as usize]);
    let disabled = id == PASTE && !fileops::clipboard_has_files();
    // SAFETY: menu belongs to the thread assembling this popup. The API copies text.
    unsafe {
        let _ = ffi::AppendMenuW(
            menu,
            if disabled { GRAYED } else { 0 },
            id as usize,
            title.as_ptr(),
        );
    }
}

/// WM_SYSKEYDOWN bit 29 identifies an Alt chord. The first transition
/// (bit 30 clear) should open a single sheet even during key repeat.
pub(super) fn properties_key(key: ffi::WPARAM, flags: ffi::LPARAM) -> Option<bool> {
    (key == ffi::VK_RETURN && flags & (1 << 29) != 0).then_some(flags & (1 << 30) == 0)
}

const DELETE_PERMANENT: i32 = 0x7106;

/// Decode the message on the UI thread. A held Delete must not advance
/// through a refreshed selection or open a second confirmation.
pub(super) fn shortcut(ctrl: bool, shift: bool, key: usize, flags: isize) -> Option<i32> {
    match (ctrl, key) {
        (true, 0x43) => Some(COPY),
        (true, 0x58) => Some(CUT),
        (true, 0x56) => Some(PASTE),
        (_, ffi::VK_DELETE) if flags & (1 << 30) == 0 => {
            Some(if shift { DELETE_PERMANENT } else { RECYCLE })
        }
        _ => None,
    }
}

/// Both Progman and the folder window handle WM_KEYDOWN themselves.
/// Pass F10 and the menu key to DefWindowProc to generate WM_CONTEXTMENU
/// on the normal Windows key sequence, including a single key-up.
pub(super) fn system_menu_key(key: usize) -> bool {
    matches!(key, 0x79 | 0x5d)
}

fn delete_prompt(lang: ShellLang, paths: &[PathBuf]) -> String {
    let count = paths.len();
    let question = match lang {
        ShellLang::ZhHans => format!("确定永久删除这 {count} 个项目吗？\n删除后无法从回收站还原。"),
        ShellLang::ZhHant => {
            format!("確定要永久刪除這 {count} 個項目嗎？\n刪除後無法從資源回收筒還原。")
        }
        ShellLang::En => format!(
            "Permanently delete the selected items ({count})?\nThey cannot be restored from the Recycle Bin."
        ),
        ShellLang::Ja => {
            format!("選択した {count} 個の項目を完全に削除しますか？\nごみ箱からは復元できません。")
        }
        ShellLang::Ko => format!(
            "선택한 항목 {count}개를 영구적으로 삭제하시겠습니까?\n휴지통에서 복원할 수 없습니다."
        ),
    };
    let mut lines = vec![question, String::new()];
    for path in paths.iter().take(4) {
        // A file name is data, never another line in the confirmation.
        let mut name: Vec<char> = path
            .to_string_lossy()
            .chars()
            .map(|c| match c {
                '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '\u{fffd}',
                _ if c.is_control() => '\u{fffd}',
                _ => c,
            })
            .collect();
        if name.len() > 160 {
            let end = name.len() - 110;
            name.splice(44..end, ['…']);
        }
        lines.push(name.into_iter().collect());
    }
    if count > 4 {
        lines.push("…".into());
    }
    lines.join("\n")
}

fn owns_window(owner: usize) -> bool {
    let mut pid = 0;
    // SAFETY: only query a handle. The window may have closed since enqueue.
    unsafe {
        ffi::GetWindowThreadProcessId(owner as HWND, &raw mut pid) != 0
            && pid == ffi::GetCurrentProcessId()
    }
}

fn confirm_delete(owner: usize, paths: &[PathBuf]) -> bool {
    let lang = l10n::current_lang();
    let title = wide(words(lang)[5]);
    let message = wide(&delete_prompt(lang, paths));
    let parent = windows::Win32::Foundation::HWND(owner as _);
    // SAFETY: local strings remain alive through the modal call. The default
    // is No. Any other result, including a Windows error, cancels the request.
    let answer = unsafe {
        MessageBoxW(
            Some(parent),
            PCWSTR(message.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    answer == IDYES && owns_window(owner)
}

fn delete_request(
    paths: Vec<PathBuf>,
    recycle: bool,
    approve: impl FnOnce(&[PathBuf]) -> bool,
) -> Option<FileOp> {
    use std::path::Component;
    if paths.is_empty()
        || paths.iter().any(|p| {
            !p.is_absolute()
                || p.file_name().is_none()
                || p.components().any(|c| matches!(c, Component::ParentDir))
        })
    {
        return None;
    }
    if !recycle && !approve(&paths) {
        return None;
    }
    Some(FileOp::Delete { paths, recycle })
}

fn report(owner: usize, detail: &str) {
    log::warn!("s2c-shell file operation: {detail}");
    let title = wide(words(l10n::current_lang())[5]);
    let detail = wide(detail);
    let owner = windows::Win32::Foundation::HWND(owner as _);
    // SAFETY: local strings live through this modal call. The owner is a shell HWND.
    unsafe {
        let _ = MessageBoxW(
            Some(owner),
            PCWSTR(detail.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn paste_op(files: ClipboardFiles, dest: PathBuf) -> Option<FileOp> {
    if !dest.is_absolute()
        || files.paths.is_empty()
        || files
            .paths
            .iter()
            .any(|p| !p.is_absolute() || p.file_name().is_none())
    {
        return None;
    }
    Some(if files.cut {
        FileOp::Move {
            sources: files.paths,
            dest,
        }
    } else {
        FileOp::Copy {
            sources: files.paths,
            dest,
        }
    })
}

fn changed(owner: usize) {
    super::desktop_shortcut::post_desktop_refresh();
    // SAFETY: this is a refresh-only message with no pointers.
    unsafe {
        let _ = ffi::PostMessageW(owner as HWND, WM_CHANGED, 0, 0);
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MenuAction {
    Invoke(u32),
    // Some in-process extensions would normally fill this submenu while
    // tracking a popup. A separate click requests it from the isolated host
    // instead of making the desktop wait on an extension in WM_INITMENUPOPUP.
    Expand(u32),
}

enum Work {
    Put(ClipboardFiles),
    Paste(PathBuf),
    Delete { paths: Vec<PathBuf>, recycle: bool },
    Restore(arke_platform::types::RecycledItem),
    Query(Vec<PathBuf>, i32, i32),
    Menu(u64, MenuAction, (i32, i32)),
}

impl Work {
    fn run(self, owner: usize) -> Result<(), String> {
        let window = Some(WindowRef::from_raw(owner as isize));
        match self {
            Self::Put(files) => {
                fileops::set_clipboard_files(&files).map_err(|e| e.to_string())?;
            }
            Self::Paste(dest) => {
                let Some((files, seq)) = fileops::clipboard_files().map_err(|e| e.to_string())?
                else {
                    return Err(std::io::Error::from_raw_os_error(13).to_string());
                };
                let cut = files.cut;
                let op = paste_op(files, dest)
                    .ok_or_else(|| std::io::Error::from_raw_os_error(87).to_string())?;
                let result = fileops::perform(&op, window, false);
                changed(owner);
                if result.map_err(|e| e.to_string())? == OpOutcome::Done && cut {
                    fileops::clear_clipboard_if(seq);
                }
            }
            Self::Restore(item) => {
                use arke_platform::types::{PutBack, Undo};
                use arke_platform::windows::{recycle, shell_notify};
                let leaf = std::path::Path::new(&item.name);
                if !item.from.is_absolute()
                    || leaf.file_name() != Some(leaf.as_os_str())
                    || !recycle::list().map_err(|e| e.to_string())?.contains(&item)
                {
                    changed(owner);
                    return Err(std::io::Error::from_raw_os_error(1168).to_string());
                }
                shell_notify::make_folders(&item.from).map_err(|e| e.to_string())?;
                let undo = Undo::PutBack(vec![PutBack {
                    now: item.now,
                    parent: item.from,
                    name: item.name,
                }]);
                let result = fileops::undo(&undo, window, false);
                changed(owner);
                result.map_err(|e| e.to_string())?;
            }
            Self::Delete { paths, recycle } => {
                if !owns_window(owner) {
                    return Ok(());
                }
                let count = paths.len();
                let Some(op) = delete_request(paths, recycle, |paths| confirm_delete(owner, paths))
                else {
                    log::info!("s2c-shell: delete recycle={recycle} count={count} cancelled");
                    return Ok(());
                };
                let result = fileops::perform(&op, window, false);
                changed(owner);
                let done = result.map_err(|e| e.to_string())? == OpOutcome::Done;
                log::info!("s2c-shell: delete recycle={recycle} count={count} done={done}");
            }
            Self::Query(..) if !owns_window(owner) => return Ok(()),
            Self::Menu(session, ..) if !owns_window(owner) => {
                crate::shell_host::release(session);
                return Ok(());
            }
            Self::Query(paths, x, y) => {
                // Never load an extension into the desktop process, including
                // when the development override has disabled the menu host.
                if !crate::shell_host::isolated() {
                    return Err(std::io::Error::from_raw_os_error(5).to_string());
                }
                let menu =
                    crate::shell_host::query(&paths, false, true).map_err(|e| e.to_string())?;
                publish(owner, reader::filtered(menu), x, y)?;
            }
            Self::Menu(session, MenuAction::Expand(index), (x, y)) => {
                let entries = match crate::shell_host::fill_submenu(session, index) {
                    Ok(items) => items,
                    Err(e) => {
                        crate::shell_host::release(session);
                        return Err(e.to_string());
                    }
                };
                publish(
                    owner,
                    reader::filtered(ShellMenu {
                        session,
                        entries,
                        ..ShellMenu::default()
                    }),
                    x,
                    y,
                )?;
            }
            Self::Menu(session, MenuAction::Invoke(id), point) => {
                let result = crate::shell_host::invoke(session, id, point, window);
                log::info!(
                    "s2c-context: completed session={session} id={id} ok={}",
                    result.is_ok()
                );
                changed(owner);
                result.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

// One ordered queue preserves Ctrl+C then Ctrl+V, without blocking either
// window procedure on clipboard ownership, COM, disk I/O or progress dialogs.
type Task = (usize, Work);
static QUEUE: LazyLock<Result<SyncSender<Task>, String>> = LazyLock::new(|| {
    let (sender, rx) = sync_channel::<Task>(32);
    std::thread::Builder::new()
        .name("s2c-file-commands".into())
        .spawn(move || {
            while let Ok((owner, work)) = rx.recv() {
                if let Err(e) = work.run(owner) {
                    report(owner, &e);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(sender)
});

fn publish(owner: usize, menu: ShellMenu, x: i32, y: i32) -> Result<(), String> {
    let session = menu.session;
    if menu.entries.is_empty() {
        crate::shell_host::release(session);
        return Err(std::io::Error::from_raw_os_error(1168).to_string());
    }
    if !owns_window(owner) {
        crate::shell_host::release(session);
        return Ok(());
    }
    let previous = READY.lock().insert(owner, (menu, x, y));
    if let Some(old) = previous {
        crate::shell_host::release(old.0.session);
    }
    // SAFETY: only a session cookie crosses threads, never a pointer.
    if unsafe { ffi::PostMessageW(owner as HWND, WM_MENU, session as usize, 0) } == 0 {
        forget(owner as HWND);
    }
    Ok(())
}

fn enqueue(owner: HWND, work: Work) {
    let error = match &*QUEUE {
        Ok(sender) => match sender.try_send((owner as usize, work)) {
            Ok(()) => return,
            Err(e) => {
                let detail = e.to_string();
                use std::sync::mpsc::TrySendError::{Disconnected, Full};
                if let Full((_, Work::Menu(session, _, _)))
                | Disconnected((_, Work::Menu(session, _, _))) = e
                {
                    crate::shell_host::release(session);
                }
                detail
            }
        },
        Err(e) => {
            if let Work::Menu(session, _, _) = work {
                crate::shell_host::release(session);
            }
            e.clone()
        }
    };
    report(owner as usize, &error);
}

pub(super) fn restore(owner: HWND, item: arke_platform::types::RecycledItem) {
    enqueue(owner, Work::Restore(item));
}

pub(super) fn dispatch(
    owner: HWND,
    id: i32,
    paths: Vec<PathBuf>,
    destination: Option<PathBuf>,
    point: POINT,
) {
    let work = match id {
        COPY | CUT if !paths.is_empty() => Work::Put(ClipboardFiles {
            paths,
            cut: id == CUT,
        }),
        PASTE => {
            if let Some(dir) = destination {
                Work::Paste(dir)
            } else {
                return;
            }
        }
        RECYCLE | DELETE_PERMANENT if !paths.is_empty() => Work::Delete {
            paths,
            recycle: id == RECYCLE,
        },
        MORE if !paths.is_empty() => Work::Query(paths, point.x, point.y),
        _ => return,
    };
    enqueue(owner, work);
}

type ReadyMenus = std::collections::HashMap<usize, (ShellMenu, i32, i32)>;
static READY: LazyLock<Mutex<ReadyMenus>> = LazyLock::new(|| Mutex::new(ReadyMenus::new()));

pub(super) fn forget(owner: HWND) {
    let old = READY.lock().remove(&(owner as usize));
    if let Some((menu, _, _)) = old {
        crate::shell_host::release(menu.session);
    }
}

pub(super) fn show(owner: HWND, cookie: usize) {
    let job = {
        let mut ready = READY.lock();
        if ready
            .get(&(owner as usize))
            .is_none_or(|v| v.0.session as usize != cookie)
        {
            return;
        }
        ready.remove(&(owner as usize))
    };
    let Some((menu, x, y)) = job else { return };
    let mut actions = integrated::Routes::default();
    let entries: Vec<_> = menu
        .entries
        .into_iter()
        .map(|row| (menu.session, row))
        .collect();
    let Some(root) = actions.popup(&entries) else {
        crate::shell_host::release(menu.session);
        return;
    };
    // SAFETY: no state lock spans this nested message pump, and commands are
    // returned as integers instead of delivered to the owner as WM_COMMAND.
    let selected = unsafe {
        let _ = ffi::SetForegroundWindow(owner);
        let result = ffi::TrackPopupMenu(
            root,
            ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON,
            x,
            y,
            0,
            owner,
            null(),
        );
        let _ = ffi::DestroyMenu(root);
        result
    };
    if let Some(choice) = actions.selected(selected) {
        choice.dispatch(owner, POINT { x, y });
    } else {
        crate::shell_host::release(menu.session);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn labels_and_shortcuts_cover_all_five_locales() {
        for lang in [
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::En,
            ShellLang::Ja,
            ShellLang::Ko,
        ] {
            assert!(words(lang).iter().all(|x| !x.is_empty()));
            for (key, id) in [(b'C', COPY), (b'X', CUT), (b'V', PASTE)] {
                assert_eq!(shortcut(true, false, key as usize, 1), Some(id));
                assert_eq!(shortcut(false, false, key as usize, 1), None);
            }
        }
    }
    #[test]
    fn delete_key_distinguishes_recycle_permanent_and_repeats() {
        for ctrl in [true, false] {
            for shift in [true, false] {
                let expected = if shift { DELETE_PERMANENT } else { RECYCLE };
                assert_eq!(shortcut(ctrl, shift, ffi::VK_DELETE, 1), Some(expected));
                assert_eq!(
                    shortcut(ctrl, shift, ffi::VK_DELETE, (1 << 24) | 1),
                    Some(expected)
                );
                assert_eq!(shortcut(ctrl, shift, ffi::VK_DELETE, 1 << 30), None);
            }
        }
        assert!(system_menu_key(0x79));
        assert!(system_menu_key(0x5d));
        assert!(!system_menu_key(ffi::VK_DELETE));
        assert!(!system_menu_key(ffi::VK_RETURN));
    }

    #[test]
    fn delete_requires_real_paths_and_explicit_consent_for_permanent_mode() {
        let valid = vec![PathBuf::from(r"C:\Users\Public\Desktop\文件.lnk")];
        for paths in [
            vec![],
            vec![PathBuf::from(r"C:\")],
            vec![PathBuf::from(r"::Desktop")],
            vec![PathBuf::from(r"\\Server\share")],
            vec![valid[0].clone(), PathBuf::from(r"C:\Temp\..\other")],
        ] {
            assert!(delete_request(paths, false, |_| panic!("invalid selection")).is_none());
        }
        assert!(delete_request(valid.clone(), false, |_| false).is_none());
        assert!(matches!(
            delete_request(valid.clone(), false, |paths| paths == valid),
            Some(FileOp::Delete { paths, recycle: false }) if paths == valid
        ));
        assert!(matches!(
            delete_request(valid.clone(), true, |_| panic!("unexpected permanent prompt")),
            Some(FileOp::Delete { paths, recycle: true }) if paths == valid
        ));
    }

    #[test]
    fn permanent_delete_confirmation_unambiguous_in_all_languages() {
        let p = PathBuf::from(format!("C:\\data\\{}\n\u{202E}安全.txt", "文".repeat(2048)));
        let paths = vec![p; 6];
        for lang in [
            ShellLang::ZhHans,
            ShellLang::ZhHant,
            ShellLang::En,
            ShellLang::Ja,
            ShellLang::Ko,
        ] {
            let question = delete_prompt(lang, &paths);
            assert!(question.contains('6'));
            assert!(!question.contains('\u{202e}'));
            assert_eq!(question.matches("安全.txt").count(), 4);
            assert_eq!(question.lines().count(), 8);
            assert!(question.chars().count() < 800);
        }
    }
    #[test]
    fn same_folder_paste_duplicates_copies_and_skips_moves() {
        use arke_platform::types::{Landing, SettledOp};
        let dest = PathBuf::from(r"C:\Files");
        let src = dest.join("한글.txt");
        for cut in [true, false] {
            let command = paste_op(
                ClipboardFiles {
                    paths: vec![src.clone()],
                    cut,
                },
                dest.clone(),
            )
            .expect("valid paths");
            let settled = SettledOp::unchecked(command);
            assert!(settled.replaced.is_empty());
            if cut {
                assert!(settled.items.is_empty());
            } else {
                assert_eq!(settled.items.len(), 1);
                assert_eq!(settled.items[0].landing, Landing::Duplicate);
            }
        }
    }
    #[test]
    fn clipboard_operation_preserves_order_and_distinguishes_copy_and_move() {
        let paths = vec![
            PathBuf::from(r"C:\in\中文.txt"),
            PathBuf::from(r"D:\in\한글.lnk"),
        ];
        let dest = PathBuf::from(r"C:\out");
        for cut in [false, true] {
            let files = ClipboardFiles {
                paths: paths.clone(),
                cut,
            };
            let op = paste_op(files, dest.clone()).unwrap();
            if cut {
                assert_eq!(
                    op,
                    FileOp::Move {
                        sources: paths.clone(),
                        dest: dest.clone()
                    }
                );
            } else {
                assert_eq!(
                    op,
                    FileOp::Copy {
                        sources: paths.clone(),
                        dest: dest.clone()
                    }
                );
            }
        }
        for path in [Path::new("relative"), Path::new(r"C:\")] {
            assert!(
                paste_op(
                    ClipboardFiles {
                        paths: vec![path.to_owned()],
                        cut: true
                    },
                    dest.clone()
                )
                .is_none()
            );
        }
    }
}
