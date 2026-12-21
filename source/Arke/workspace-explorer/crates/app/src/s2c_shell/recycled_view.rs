//! Recycle Bin rows in the software-rendered folder window use the same
//! per-user, cross-volume records as the main file manager. Never browse the
//! first readable SID folder or expose raw $I records as user documents.
use super::fallback_explorer::{DirRow, format_win_filetime};
use super::ffi::{self, HWND, POINT, wide};
use super::l10n::{self, ShellLang};
use arke_platform::types::RecycledItem;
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

#[derive(Default)]
pub(super) struct List {
    items: Vec<RecycledItem>,
    request: Option<Receiver<Result<Vec<RecycledItem>, String>>>,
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
                let result = arke_platform::windows::recycle::list()
                    .map(|mut entries| {
                        entries.sort_by_key(|item| std::cmp::Reverse(item.deleted));
                        entries
                    })
                    .map_err(|e| e.to_string());
                if tx.send(result).is_ok() {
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

    pub(super) fn poll(&mut self, hwnd: HWND) -> Option<Result<Vec<DirRow>, String>> {
        let result = match self.request.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err(std::io::Error::from_raw_os_error(109).to_string())
            }
        };
        self.request = None;
        if std::mem::take(&mut self.again) {
            return Some(Err(self.start(hwnd)));
        }
        Some(result.map(|entries| {
            self.items = entries;
            self.items.iter().map(row).collect()
        }))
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
        if item.is_some() {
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
