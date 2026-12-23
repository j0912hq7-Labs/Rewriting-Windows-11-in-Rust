//! Recycle Bin rows in the software-rendered folder window use the same
//! per-user, cross-volume records as the main file manager. Never browse the
//! first readable SID folder or expose raw $I records as user documents.
use super::fallback_explorer::{DirRow, format_win_filetime};
use super::ffi::{self, HWND, POINT, wide};
use super::l10n::{self, ShellLang};
use arke_platform::types::{OpProgress, RecycledItem};
use arke_platform::windows::{fileops, recycle};
use std::ptr::null;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

pub(super) const WM_READY: u32 = ffi::WM_APP + 0x321;
pub(super) const WM_NAVIGATE: u32 = ffi::WM_APP + 0x322;
pub(super) fn labels() -> [&'static str; 4] {
    match l10n::current_lang() {
        ShellLang::ZhHans => ["还原(&R)", "删除日期", "原位置", "正在读取回收站…"],
        ShellLang::ZhHant => ["還原(&R)", "刪除日期", "原始位置", "正在讀取資源回收筒…"],
        ShellLang::En => [
            "&Restore",
            "Date deleted",
            "Original location",
            "Reading Recycle Bin…",
        ],
        ShellLang::Ja => [
            "元に戻す(&R)",
            "削除日時",
            "元の場所",
            "ごみ箱を読み込んでいます…",
        ],
        ShellLang::Ko => ["복원(&R)", "삭제한 날짜", "원래 위치", "휴지통을 읽는 중…"],
    }
}

fn row(item: &RecycledItem) -> DirRow {
    let ticks = item
        .deleted
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|d| u64::try_from(d.as_nanos() / 100).ok())
        .and_then(|t| t.checked_add(116_444_736_000_000_000))
        .unwrap_or_default();
    DirRow {
        name: item.name.clone(),
        path: item.from.join(&item.name),
        is_dir: item.is_dir,
        size_bytes: item.size,
        modified_text: format_win_filetime(ticks),
        type_text: item.from.display().to_string(),
        icon_key: ":file".into(),
    }
}

/// What the bins hold, newest first, and what couldn't be read. One damaged
/// record or drive never hides the items beside it (Arke #2444).
type Listed = (Vec<RecycledItem>, Option<String>);

fn listed(
    read: impl FnOnce(&mut dyn FnMut(Vec<RecycledItem>) -> bool) -> Result<(), String>,
) -> Listed {
    let mut items = Vec::new();
    let result = read(&mut |found| {
        items.extend(found);
        true
    });
    items.sort_by_key(|item| std::cmp::Reverse(item.deleted));
    (items, result.err())
}

/// Empties the bins. Windows' own command (`windows`) asks, and deletes the items it can read. It
/// leaves the ones whose record is damaged or gone, so they go after the others went, or after a
/// question of their own where there are no others. Blocks: call from a background thread.
pub(super) fn empty_bins(owner: usize, windows: impl FnOnce()) {
    let read = || listed(|found| recycle::list_each(found).map_err(|e| e.to_string())).0;
    let (known, left): (Vec<_>, Vec<_>) = read().into_iter().partition(RecycledItem::has_origin);
    if !known.is_empty() || left.is_empty() {
        windows();
    }
    if left.is_empty() {
        return;
    }
    let agreed = if known.is_empty() {
        let paths: Vec<_> = left.iter().map(|item| item.now.clone().into()).collect();
        super::file_commands::confirm_delete(owner, &paths)
    } else {
        // Answered no, or not all of them could go: these stay as well.
        !read().iter().any(RecycledItem::has_origin)
    };
    if agreed && let Err(e) = fileops::purge_recycled(&left, &OpProgress::default()) {
        super::file_commands::report(owner, &e.to_string());
    }
}

/// Whether the bins still hold `item`. An error only counts when it wasn't found.
pub(super) fn holds(item: &RecycledItem) -> Result<bool, String> {
    let mut there = false;
    let result = recycle::list_each(&mut |found| {
        there = found.contains(item);
        !there
    });
    match result {
        Err(e) if !there => Err(e.to_string()),
        _ => Ok(there),
    }
}

#[derive(Default)]
pub(super) struct List {
    items: Vec<RecycledItem>,
    request: Option<Receiver<Listed>>,
    again: bool,
}

impl List {
    pub(super) fn start(&mut self, hwnd: HWND) -> String {
        self.items.clear();
        if self.request.is_some() {
            self.again = true;
            return labels()[3].into();
        }
        let owner = hwnd as usize;
        let (tx, rx) = sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("s2c-recycle-list".into())
            .spawn(move || {
                let found = listed(|found| recycle::list_each(found).map_err(|e| e.to_string()));
                if tx.send(found).is_ok() {
                    // SAFETY: no borrowed pointer crosses threads. The receiving
                    // browser owns the matching channel, including after navigation.
                    unsafe {
                        let _ = ffi::PostMessageW(owner as HWND, WM_READY, 0, 0);
                    }
                }
            });
        if let Err(err) = worker {
            return err.to_string();
        }
        self.request = Some(rx);
        labels()[3].into()
    }

    /// The rows once they are read, and what the status bar says about them.
    pub(super) fn poll(&mut self, hwnd: HWND) -> Option<(Vec<DirRow>, Option<String>)> {
        let (items, note) = match self.request.as_ref()?.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                let gone = std::io::Error::from_raw_os_error(109).to_string();
                (Vec::new(), Some(gone))
            }
        };
        self.request = None;
        if std::mem::take(&mut self.again) {
            return Some((Vec::new(), Some(self.start(hwnd))));
        }
        self.items = items;
        Some((self.items.iter().map(row).collect(), note))
    }
    pub(super) fn item(&self, index: usize) -> Option<RecycledItem> {
        self.items.get(index).cloned()
    }
    pub(super) fn empty(&self) -> bool {
        self.items.is_empty()
    }
}

pub(super) fn menu(owner: HWND, point: POINT, item: Option<RecycledItem>, empty: bool) {
    // SAFETY: this call runs on the browser thread after releasing BrowserState.
    // TrackPopupMenu returns local integer choices and never sends WM_COMMAND.
    let selection = unsafe {
        let popup = ffi::CreatePopupMenu();
        if popup.is_null() {
            return;
        }
        if item.as_ref().is_some_and(RecycledItem::has_origin) {
            ffi::AppendMenuW(popup, ffi::MF_STRING, 1, wide(labels()[0]).as_ptr());
            ffi::AppendMenuW(popup, ffi::MF_SEPARATOR, 0, null());
        }
        ffi::AppendMenuW(
            popup,
            ffi::MF_STRING,
            2,
            wide(l10n::tr("desk.refresh")).as_ptr(),
        );
        ffi::AppendMenuW(
            popup,
            if empty { 1 } else { 0 },
            3,
            wide(l10n::tr("r3d.empty_recycle")).as_ptr(),
        );
        let _ = ffi::SetForegroundWindow(owner);
        super::menu_letters::mark(popup);
        let selected = ffi::TrackPopupMenu(
            popup,
            ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            owner,
            null(),
        );
        let _ = ffi::DestroyMenu(popup);
        selected
    };
    match selection {
        1 => {
            if let Some(item) = item {
                super::file_commands::restore(owner, item);
            }
        }
        2 => {
            // SAFETY: posts only an invalidation request to the current owner.
            unsafe {
                let _ = ffi::PostMessageW(owner, super::file_commands::WM_CHANGED, 0, 0);
            }
        }
        3 if !empty => super::desktop::empty_recycle_bin_async(owner),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arke #2444: a bin that can't be read is said beside the items of the others.
    #[test]
    fn a_damaged_bin_does_not_hide_the_other_items() {
        let item = |name: &str, day: u64| RecycledItem {
            now: format!(r"C:\$Recycle.Bin\S-1-5-21-test\$R{name}"),
            name: name.into(),
            from: r"C:\old".into(),
            deleted: Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(day * 86_400)),
            size: 1,
            is_dir: false,
        };
        let (items, note) = listed(|found| {
            assert!(found(vec![item("first.txt", 1), item("second.txt", 3)]));
            assert!(found(vec![item("third.txt", 2)]));
            Err("D: damaged".into())
        });
        let names: Vec<_> = items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["second.txt", "third.txt", "first.txt"]);
        assert_eq!(note.as_deref(), Some("D: damaged"));
        assert_eq!(listed(|_| Ok(())), (Vec::new(), None));
    }

    #[test]
    fn recycle_rows_show_original_name_and_location_without_executing_deleted_file() {
        let item = RecycledItem {
            now: r"C:\$Recycle.Bin\S-1-5-21-test\$R123.exe".into(),
            name: "한글.exe".into(),
            from: r"D:\桌面".into(),
            deleted: None,
            size: 2707,
            is_dir: false,
        };
        let visible = row(&item);
        assert_eq!(visible.name, "한글.exe");
        assert_eq!(visible.type_text, r"D:\桌面");
        assert_eq!(visible.path.to_string_lossy(), r"D:\桌面\한글.exe");
        assert!(visible.modified_text.is_empty());
        assert_eq!(visible.size_bytes, 2707);
    }
}
