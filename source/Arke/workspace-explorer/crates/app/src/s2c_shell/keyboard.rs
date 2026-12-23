//! Keyboard selection follows the thread with the text input focus. The
//! display language and the shell thread's own HKL do not determine that.
mod winrust_input;
pub(super) mod picker;
use super::ffi::{self, HWND};
use std::cell::Cell;
use std::ptr::null_mut;
use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetGUIThreadInfo};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    hwnd: usize,
    tid: u32,
}
#[derive(Clone, Copy)]
struct Request {
    target: Target,
    expected: usize,
    at: u64,
}
thread_local! {
    static REQUEST:Cell<Option<Request>> = const {Cell::new(None)};
}

pub(super) fn focused(thread: u32) -> HWND {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..GUITHREADINFO::default()
    };
    // SAFETY: caller passes zero for the foreground queue or a numeric thread
    // id. The structure contains output only and lives until the call returns.
    if unsafe { GetGUIThreadInfo(thread, &raw mut info) }.is_ok() {
        info.hwndFocus.0
    } else {
        null_mut()
    }
}

fn owner(window: HWND) -> Option<Target> {
    if window.is_null() {
        return None;
    }
    // SAFETY: stale handles return zero. Only numeric handles and thread IDs
    // survive this query, never a reference to another process's memory.
    let tid = unsafe { ffi::GetWindowThreadProcessId(window, null_mut()) };
    (tid != 0).then_some(Target {
        hwnd: window as usize,
        tid,
    })
}

fn target(tray: HWND, previous: HWND) -> Option<Target> {
    // SAFETY: GetForegroundWindow may return null during activation.
    let foreground = unsafe { ffi::GetForegroundWindow() };
    let using_tray =
        foreground.is_null() || foreground == tray || ffi::is_window_cloaked(foreground);
    let root = if using_tray {
        owner(previous)
    } else {
        owner(foreground)
    }?;
    let focus = focused(root.tid);
    if focus != tray
        && !focus.is_null()
        && let Some(field) = owner(focus)
    {
        return Some(field);
    }
    Some(root)
}

fn abbreviation(hkl: usize) -> &'static str {
    match hkl & 0x3ff {
        0x04 => "中",
        0x11 => "あ",
        0x12 => "한",
        0x09 => "EN",
        0x0c => "FR",
        0x07 => "DE",
        0x19 => "RU",
        0x0a => "ES",
        _ => "⌨",
    }
}

fn read(target: Target) -> Option<usize> {
    let actual = owner(target.hwnd as HWND)?;
    if actual.tid != target.tid {
        return None;
    }
    // SAFETY: numeric thread checked immediately above.
    let layout = unsafe { ffi::GetKeyboardLayout(target.tid) };
    (layout != 0).then_some(layout)
}

pub(super) fn label(tray: HWND, previous: HWND) -> String {
    // Only a read-back confirms a request. Application vetoes and timeouts
    // never optimistically change the taskbar indicator.
    REQUEST.with(|pending| {
        if let Some(request) = pending.get() {
            let actual=read(request.target);
            // SAFETY: GetTickCount64 has no pointer or object arguments.
            let elapsed=unsafe {ffi::GetTickCount64()}.saturating_sub(request.at);
            if actual==Some(request.expected) || actual.is_none() || elapsed>=1500 {
                log::info!("s2c-input: tid={} expected={:#x} actual={actual:x?} elapsed_ms={elapsed} verified={}",request.target.tid,request.expected,actual==Some(request.expected));
                pending.set(None);
            }
        }
    });
    if let Some(field) = target(tray, previous)
        && let Some(hkl) = read(field)
    {
        return winrust_input::label(field.hwnd as HWND, field.tid, hkl)
            .unwrap_or_else(|| abbreviation(hkl).to_owned());
    }
    // SAFETY: thread zero returns the shell's own HKL only when no focused editor exists.
    abbreviation(unsafe { ffi::GetKeyboardLayout(0) }).to_owned()
}

fn successor(layouts: &[usize], current: usize) -> Option<usize> {
    let first = layouts.iter().position(|key| *key == current).or_else(|| {
        layouts
            .iter()
            .position(|key| *key & 0xffff == current & 0xffff)
    });
    let offset = first.map_or(0, |index| index + 1);
    layouts
        .iter()
        .copied()
        .cycle()
        .skip(offset)
        .take(layouts.len())
        .find(|key| *key != 0 && *key != current)
}

/// For a system-reserved Win+Space, remember only the focus identity and
/// HKL before USER32 sees the chord. No key data or text is stored.
#[derive(Clone, Copy)]
pub(super) struct BeforeSwitch {
    target: Target,
    hkl: usize,
    /// When the user asked, in milliseconds since the start of Windows.
    at: u64,
}

pub(super) fn before_switch() -> Option<BeforeSwitch> {
    let target = owner(focused(0)).or_else(|| {
        // SAFETY: read the current, possibly transient foreground.
        owner(unsafe { ffi::GetForegroundWindow() })
    })?;
    Some(BeforeSwitch {
        target,
        hkl: read(target)?,
        // SAFETY: this reads the monotonic tick count without pointers.
        at: unsafe { ffi::GetTickCount64() },
    })
}

/// A switch reaches only the field it was asked for, and only from the layout it had then.
/// WinRust checks the same before its retry since commit f51ec1a (`lang_retry` in
/// plugins/topbar/src/lang.rs, #1356, issue #1337).
fn unchanged(before: BeforeSwitch, recipient: Target, hkl: usize) -> bool {
    before.target == recipient && before.hkl == hkl
}

pub(super) fn complete_switch(before: BeforeSwitch, tray: HWND, previous: HWND) {
    let Some(recipient) = target(tray, previous) else {
        return;
    };
    let Some(current) = read(recipient) else {
        return;
    };
    if !unchanged(before, recipient, current) {
        log::info!(
            "s2c-input: native result tid={} current={current:#x} changed={} same_focus={}",
            recipient.tid,
            current != before.hkl,
            recipient == before.target
        );
        return;
    }
    request_next(recipient, current, false);
}

pub(super) fn cycle(tray: HWND, previous: HWND) {
    let Some(recipient) = target(tray, previous).or_else(|| owner(super::desktop::desktop_hwnd()))
    else {
        return;
    };
    let Some(current) = read(recipient) else {
        return;
    };
    request_next(recipient, current, true);
}

fn offer_settings(explicit_click: bool, count: i32) -> bool {
    explicit_click && count == 1
}

fn request_next(recipient: Target, current: usize, explicit_click: bool) {
    if !super::desktop_actor::destination(recipient.hwnd as HWND) {
        return;
    }
    // SAFETY: first get the count, then pass a matching buffer to USER32.
    let count = unsafe { ffi::GetKeyboardLayoutList(0, null_mut()) };
    if offer_settings(explicit_click, count) {
        super::taskbar_pins::launch_async("ms-settings:regionlanguage".to_owned(), String::new());
        return;
    }
    if !(2..=4096).contains(&count) {
        log::info!("s2c-input: loaded layouts={count}, no switch");
        return;
    }
    let mut list = vec![0; count as usize];
    // SAFETY: the API never writes more than the specified count.
    let copied = unsafe { ffi::GetKeyboardLayoutList(count, list.as_mut_ptr()) };
    list.truncate(copied.clamp(0, count) as usize);
    let Some(next) = successor(&list, current) else {
        return;
    };
    // SAFETY: WM_INPUTLANGCHANGEREQUEST targets the focused control and carries
    // an actual loaded HKL. USER32 forwards it through the window's normal
    // language-change processing. No process-global activation or injection.
    if !super::desktop_actor::destination(recipient.hwnd as HWND) {
        return;
    }
    let ok = unsafe {
        ffi::PostMessageW(
            recipient.hwnd as HWND,
            ffi::WM_INPUTLANGCHANGEREQUEST,
            ffi::INPUTLANGCHANGE_FORWARD,
            next.cast_signed(),
        )
    };
    if ok == 0 {
        log::warn!(
            "s2c-input: language request failed tid={} error={}",
            recipient.tid,
            std::io::Error::last_os_error()
        );
        return;
    }
    log::info!(
        "s2c-input: posted tid={} hwnd={:#x} from={current:#x} requested={next:#x} count={copied}",
        recipient.tid,
        recipient.hwnd
    );
    REQUEST.with(|pending| {
        pending.set(Some(Request {
            target: recipient,
            expected: next,
            // SAFETY: this reads the monotonic tick count without pointers.
            at: unsafe { ffi::GetTickCount64() },
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_never_double_switches_or_targets_another_editor() {
        let editor = Target { hwnd: 9, tid: 1 };
        let before = BeforeSwitch {
            target: editor,
            hkl: 0x04110411,
            at: 0,
        };
        assert!(unchanged(before, editor, 0x04110411));
        assert!(!unchanged(before, editor, 0x04120412));
        assert!(!unchanged(before, Target { hwnd: 10, tid: 1 }, 0x04110411));
        assert!(!unchanged(before, Target { hwnd: 9, tid: 2 }, 0x04110411));
    }

    #[test]
    fn only_user_click_on_one_layout_opens_languages() {
        for count in [-1, 0, 1, 2, 3, 4096, 4097] {
            assert!(!offer_settings(false, count));
            assert_eq!(offer_settings(true, count), count == 1);
        }
    }

    #[test]
    fn input_language_is_independent_of_menu_locale() {
        for (id, text) in [
            (0x08040804, "中"),
            (0x04110411, "あ"),
            (0x04120412, "한"),
            (0x04090409, "EN"),
            (0x04070407, "DE"),
        ] {
            assert_eq!(abbreviation(id), text);
        }
    }

    #[test]
    fn follows_loaded_order_wraps_skips_duplicates_and_empty_lists() {
        let layouts = [0x08040804, 0x04110411, 0x04120412];
        assert_eq!(successor(&layouts, layouts[0]), Some(layouts[1]));
        assert_eq!(successor(&layouts, layouts[1]), Some(layouts[2]));
        assert_eq!(successor(&layouts, layouts[2]), Some(layouts[0]));
        assert_eq!(successor(&layouts, 0xe0010411), Some(layouts[2]));
        assert_eq!(successor(&[0, 1, 1, 2], 1), Some(2));
        assert_eq!(successor(&[1], 1), None);
        assert_eq!(successor(&[], 1), None);
    }
}
