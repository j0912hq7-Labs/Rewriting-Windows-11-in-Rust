//! Selection applies on the next file-worker launch. Never close folders or file jobs.
use super::{ffi::{self, HWND, wide}, gpu_probe, l10n::{self, ShellLang}};
use windows::Win32::UI::WindowsAndMessaging::{
    MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
};
use windows::core::PCWSTR;

struct Text {
    auto: &'static str,
    fallback: &'static str,
    retry: &'static str,
    saved: &'static str,
    failed: &'static str,
    protected: &'static str,
}

fn text() -> Text {
    match l10n::current_lang() {
        ShellLang::ZhHans => Text {
            auto: "文件窗口 · 自动检测",
            fallback: "文件窗口 · 兼容模式",
            retry: "兼容模式 · 重试标准视图 (F6)",
            saved: "已保存。完成文件操作后，关闭所有文件窗口再打开。标准视图不可用时会自动使用兼容模式。",
            failed: "无法保存文件窗口设置。",
            protected: "安全模式或启动参数指定了渲染方式，当前无法切换。",
        },
        ShellLang::ZhHant => Text {
            auto: "檔案視窗 · 自動偵測",
            fallback: "檔案視窗 · 相容模式",
            retry: "相容模式 · 重試標準檢視 (F6)",
            saved: "已儲存。完成檔案操作後，關閉所有檔案視窗再開啟。標準檢視無法使用時會自動切換至相容模式。",
            failed: "無法儲存檔案視窗設定。",
            protected: "安全模式或啟動參數已指定顯示方式，現在無法切換。",
        },
        ShellLang::Ja => Text {
            auto: "ファイル画面 · 自動検出",
            fallback: "ファイル画面 · 互換モード",
            retry: "互換モード · 標準表示を再試行 (F6)",
            saved: "保存しました。ファイル操作が完了したら、すべてのファイル画面を閉じて開き直してください。標準表示を使用できない場合は互換モードに切り替わります。",
            failed: "設定を保存できませんでした。",
            protected: "セーフモードまたは起動オプションにより切り替えられません。",
        },
        ShellLang::Ko => Text {
            auto: "파일 창 · 자동 감지",
            fallback: "파일 창 · 호환 모드",
            retry: "호환 모드 · 표준 보기 다시 시도 (F6)",
            saved: "저장했습니다. 파일 작업을 마친 후 모든 파일 창을 닫고 다시 여세요. 표준 보기를 사용할 수 없으면 호환 모드로 전환합니다.",
            failed: "파일 창 설정을 저장할 수 없습니다.",
            protected: "안전 모드 또는 시작 옵션으로 인해 변경할 수 없습니다.",
        },
        ShellLang::En => Text {
            auto: "File windows · Detect automatically",
            fallback: "File windows · Compatibility mode",
            retry: "Compatibility · Retry standard view (F6)",
            saved: "Saved. Finish file operations, then close all file windows and reopen a folder. Compatibility mode remains available if standard view fails.",
            failed: "Could not save the file window setting.",
            protected: "Safe Mode or a launch option controls rendering for this session.",
        },
    }
}

pub(super) fn retry_label() -> &'static str {
    text().retry
}

pub(super) fn menu(menu: ffi::HMENU) {
    let t = text();
    let pinned = gpu_probe::manual_compatibility();
    // SAFETY: the caller owns this popup, and the UTF-16 buffers live through each copy.
    unsafe {
        let _ = ffi::AppendMenuW(menu, ffi::MF_SEPARATOR, 0, std::ptr::null());
        for (id, title, check) in [(6, t.auto, !pinned), (7, t.fallback, pinned)] {
            let flags = ffi::MF_STRING | if check { ffi::MF_CHECKED } else { 0 };
            let _ = ffi::AppendMenuW(menu, flags, id, wide(title).as_ptr());
        }
    }
}

/// The taskbar must not own the message box. An owner takes no clicks until the box is closed.
pub(super) fn select_from_taskbar(compatible: bool) {
    let spawned = std::thread::Builder::new()
        .name("s2c-fm-view".into())
        .spawn(move || select(std::ptr::null_mut(), compatible));
    if let Err(e) = spawned {
        log::warn!("s2c-shell: file window mode not changed: {e}");
    }
}

/// `hwnd` is the owner of the message box, or null on a thread without windows.
pub(super) fn select(hwnd: HWND, compatible: bool) {
    let t = text();
    let (notice, icon) = if super::is_safe_mode() || gpu_probe::current_force_env().is_some() {
        (t.protected, MB_ICONINFORMATION)
    } else if gpu_probe::select_compatibility(compatible) {
        (t.saved, MB_ICONINFORMATION)
    } else {
        (t.failed, MB_ICONERROR)
    };
    let title = wide(if compatible { t.fallback } else { t.auto });
    let body = wide(notice);
    let owner = (!hwnd.is_null()).then_some(windows::Win32::Foundation::HWND(hwnd));
    // SAFETY: UI thread, owned window and local buffers. Call only after releasing browser borrows.
    unsafe {
        let _ = MessageBoxW(
            owner,
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_SETFOREGROUND | icon,
        );
    }
}
