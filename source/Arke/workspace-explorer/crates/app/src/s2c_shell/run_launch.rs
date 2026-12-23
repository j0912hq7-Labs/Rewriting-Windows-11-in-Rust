//! Observe a confirmed native Run dialog on its own STA. Windows Terminal
//! can open behind the previous ApplicationFrameWindow. Correct only a new
//! console host that has a new matching console client as its owned window.
//! Ordinary local directories belong to Arke. Ctrl+Shift+Enter is consumed once
//! and requests the operating system's explicit runas verb. Supported settings
//! URIs are rewritten only for the ordinary managed route.
mod directory {
    // A confirmed Run request may name one local directory. A probe cannot launch
    // anything. Only the owning dialog may accept a result and enqueue the path.
    use std::os::windows::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn literal(raw: &str) -> Option<PathBuf> {
        if raw.chars().any(char::is_control) {
            return None;
        }
        let text = raw.trim_matches(' ');
        let quoted = text.starts_with('"');
        let value = if let Some(inner) = text.strip_prefix('"') {
            inner.strip_suffix('"')?
        } else {
            text
        };
        let bytes = value.as_bytes();
        if bytes.len() < 3
            || !bytes[0].is_ascii_alphabetic()
            || &bytes[1..3] != b":\\"
            || value.encode_utf16().count() >= 260
            || value[3..].contains(['"', ':', '/', '*', '?', '|', '<', '>', '%'])
        {
            return None;
        }
        if value.len() > 3 {
            let tail = value[3..].strip_suffix('\\').unwrap_or(&value[3..]);
            for part in tail.split('\\') {
                if part.is_empty() || part.trim() != part || part.ends_with('.') {
                    return None;
                }
                // Try the entire path, including spaces. Never split a command
                // or consume syntax that looks like a program and its arguments.
                if !quoted
                    && part.match_indices(char::is_whitespace).any(|(i, _)| {
                        part[..i].contains('.') || part[i..].trim_start().starts_with('-')
                    })
                {
                    return None;
                }
            }
        }
        Some(PathBuf::from(value))
    }

    fn bounded(
        busy: &'static AtomicBool,
        limit: Duration,
        probe: impl FnOnce() -> bool + Send + 'static,
    ) -> bool {
        // At most one pending read, even if a device stops responding.
        struct Slot(&'static AtomicBool);
        impl Drop for Slot {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let start = Instant::now();
        if busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        let slot = Slot(busy);
        let (tx, rx) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("s2c-run-local-check".into())
            .spawn(move || {
                let found = probe();
                drop(slot);
                let _ = tx.send(found);
            });
        worker.is_ok()
            && limit
                .checked_sub(start.elapsed())
                .is_some_and(|left| rx.recv_timeout(left) == Ok(true))
    }

    fn existing(path: &Path, drive: impl FnOnce(&str) -> u32) -> bool {
        const REPARSE: u32 = 0x400;
        let ancestors: Vec<_> = path.ancestors().collect();
        let Some(root) = ancestors.last().and_then(|p| p.to_str()) else {
            return false;
        };
        matches!(drive(root), 2 | 3)
            && ancestors.into_iter().rev().all(|part| {
                std::fs::symlink_metadata(part)
                    .is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE == 0)
            })
    }

    // None preserves the original Windows submission. A changed request stays in
    // the dialog. After accepting an Arke dispatch never submit IDOK a second time.
    pub(super) fn submit(
        raw: &str,
        drive: fn(&str) -> u32,
        still_confirmed: impl FnOnce() -> bool,
        enqueue: impl FnOnce(PathBuf) -> bool,
    ) -> Option<bool> {
        static BUSY: AtomicBool = AtomicBool::new(false);
        let path = literal(raw)?;
        let candidate = path.clone();
        if !bounded(&BUSY, Duration::from_millis(35), move || {
            existing(&candidate, drive)
        }) {
            return None;
        }
        if !still_confirmed() {
            return Some(false);
        }
        enqueue(path).then_some(true)
    }
    #[cfg(test)]
    mod checks {
        use super::*;

        #[test]
        fn accepts_complete_literal_paths_and_unicode() {
            for (s, want) in [
                (r"E:\", r"E:\"),
                (r"c:\windows", r"c:\windows"),
                (r"C:\Program Files\System", r"C:\Program Files\System"),
                (r#""E:\目录 空格\子目录\""#, r"E:\目录 空格\子目录\"),
                (r#" "F:\日本語\가나다" "#, r"F:\日本語\가나다"),
                (r#" "E:\" "#, r"E:\"),
                (r"C:\用户\目录甲", r"C:\用户\目录甲"),
                (r"E:\A B\C D\", r"E:\A B\C D\"),
                (r"E:\文档\🌐", r"E:\文档\🌐"),
            ] {
                assert_eq!(literal(s).unwrap().to_str(), Some(want), "{s}");
            }
        }
        #[test]
        fn preserves_native_non_directory_syntax() {
            let cases = [
                "",
                " ",
                "\t",
                "\n",
                "notepad",
                "notepad.exe",
                "cmd /k",
                "C:",
                r"C:folder",
                r"\windows",
                r".\tmp",
                r"..\tmp",
                r"\\server\share",
                r"\\?\C:\Windows",
                r"\\.\PhysicalDrive0",
                r"C:\one\..\two",
                r"E:\one\.\two",
                r"E:/Windows",
                r"E:\\",
                r"E:\one\\two",
                r"C:\x.",
                r"C:\a:stream",
                r"C:\x ",
                r"C:\*.dll",
                r"C:\tmp?",
                r"C:\tmp|whoami",
                r"E:\foo -x",
                r"C:\app.exe arg",
                r"C:\app.exe /k",
                r"C:\test.cmd arg1 arg2",
                r"C:\test.bat -v",
                r#""C:\Program Files\A.exe" "C:\Windows""#,
                r#""C:\Windows" /x"#,
                r#""C:\Windows"#,
                r#"C:\Windows""#,
                r#"""C:\Windows"""#,
                r#""E:\dir ""#,
                "shell:startup",
                "shell:::{guid}",
                "control.exe",
                "ms-settings:display",
                "https://example.test",
                r"%SystemRoot%",
                r"C:\%TEMP%",
                "E:\\x\0cmd",
                "E:\\x\ncmd",
                "👋",
            ];
            for s in cases {
                if s == r"C:\x " {
                    assert_eq!(literal(s), Some(PathBuf::from(r"C:\x")));
                    continue;
                }
                assert_eq!(literal(s), None, "did not defer {s:?}");
            }
            assert_eq!(literal(&format!("E:\\{}", "文".repeat(257))), None);
        }
    }
}
mod elevated;

fn local_drive(root: &str) -> u32 {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::core::HSTRING;
    let wide = HSTRING::from(root);
    // SAFETY: the wide drive root remains NUL-terminated throughout this call.
    unsafe { GetDriveTypeW(&wide) }
}

/// Where the phones and other portable devices are, written as the path bar takes it: `mtp:`,
/// `mtp://Pixel 7/DCIM`. Windows itself has no program for these.
fn device_place(raw: &str) -> Option<std::path::PathBuf> {
    use arke_core::remote::{RemoteUrl, spelled_out};
    let text = arke_core::path::unquote(raw);
    RemoteUrl::parse_input(&spelled_out(text))
        .filter(|url| url.scheme.is_mtp())
        .map(|url| url.to_path())
}

/// Both Run dialogs use the same confirmation policy. Preserve explicit
/// elevation first. Only the installed 29716 desktop may enqueue a folder.
pub(super) fn submit_action(dialog: ffi::HWND, confirmed: bool) -> Option<bool> {
    if let Some(result) = elevated::submit(dialog) {
        return Some(result);
    }
    let active = || {
        super::is_shell_owner()
            && !super::is_quitting()
            && super::installation::native_desktop()
            && foreground::current() == dialog
    };
    if !confirmed || !active() {
        return None;
    }
    let (field, text) = confirmed_text(dialog)?;
    let open = |path| {
        super::fm_requests::put(super::FmLaunchSpec {
            path: Some(path),
            ..Default::default()
        })
    };
    if let Some(place) = device_place(&text) {
        return open(place).then_some(true);
    }
    directory::submit(
        &text,
        local_drive,
        || {
            active()
                && confirmed_text(dialog)
                    .is_some_and(|(edit, current)| edit == field && current == text)
        },
        open,
    )
}
use super::{ffi, foreground, window_cycle::Window};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    IDCANCEL, IDOK, SetWindowTextW, WM_CLOSE, WM_COMMAND, WM_NCDESTROY,
};
use windows::core::PCWSTR;

const SUBCLASS: usize = 0x5234;
const DEADLINE: Duration = Duration::from_millis(2200);
const NATIVE_HANDOFF: Duration = Duration::from_millis(140);

thread_local! {
    static SUBMITTED: Cell<Option<Request>> = const { Cell::new(None) };
}

pub(super) fn observe(dialog: ffi::HWND) {
    SUBMITTED.set(None);
    // SAFETY: called only by the STA that enumerated its own native dialog.
    if !unsafe { SetWindowSubclass(HWND(dialog), Some(observer), SUBCLASS, 0) }.as_bool() {
        log::warn!("s2c-run-launch: dialog observer unavailable");
    }
}

unsafe extern "system" fn observer(
    dialog: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        super::run_focus::gate::REFOCUS => {
            super::run_focus::gate::refocus(dialog.0, w.0);
            return LRESULT(0);
        }
        // High word zero means BN_CLICKED or dialog confirmation. Never
        // inspect individual keystrokes, history changes, or canceled input.
        WM_COMMAND if w.0 == IDOK.0 as usize => {
            if let Some(accepted) = submit_action(dialog.0, true) {
                SUBMITTED.set(None);
                if accepted {
                    // SAFETY: close through the native cancel path. Sending
                    // IDOK as well would execute the submitted command twice.
                    return unsafe {
                        DefSubclassProc(dialog, WM_COMMAND, WPARAM(IDCANCEL.0 as usize), LPARAM(0))
                    };
                }
                return LRESULT(0);
            }
            super::environment::before_launch();
            let request = if prepare_settings(dialog.0) {
                None
            } else {
                Request::capture(dialog.0)
            };
            if request.is_some() {
                log::info!("s2c-run-launch: confirmed console request over application frame");
            }
            SUBMITTED.set(request);
            // Keep ordinary execution inside Shell32. A confirmed request may
            // hide the dialog before its underlying hand-off returns.
            let _handoff = super::run_focus::gate::submit(dialog.0);
            // SAFETY: this is the original, confirmed WM_COMMAND.
            return unsafe { DefSubclassProc(dialog, msg, w, l) };
        }
        WM_COMMAND if w.0 == IDCANCEL.0 as usize => SUBMITTED.set(None),
        WM_CLOSE => SUBMITTED.set(None),
        WM_NCDESTROY => {
            super::run_focus::gate::close(dialog.0);
            // SAFETY: remove only this subclass, on its owning STA.
            unsafe {
                let _ = RemoveWindowSubclass(dialog, Some(observer), id);
            }
        }
        _ => {}
    }
    // SAFETY: pass all ordinary messages to the original procedure.
    unsafe { DefSubclassProc(dialog, msg, w, l) }
}

pub(super) fn finish() {
    let Some(request) = SUBMITTED.take() else {
        return;
    };
    if request.since.elapsed() < DEADLINE
        && let Err(error) = std::thread::Builder::new()
            .name("s2c-run-launch".to_owned())
            .spawn(move || request.confirm())
    {
        log::warn!("s2c-run-launch: cannot verify activation: {error}");
    }
}

// Only a known executable identity survives this function. No arguments,
// paths, or submitted text are stored in the request or written to logs.
fn console_image(text: &str) -> Option<&'static str> {
    let text = text.trim_start();
    let exe = if let Some(quoted) = text.strip_prefix('"') {
        let (path, rest) = quoted.split_once('"')?;
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            return None;
        }
        path
    } else {
        text.split_whitespace().next()?
    };
    match exe
        .rsplit(['\\', '/'])
        .next()?
        .to_ascii_lowercase()
        .as_str()
    {
        "cmd" | "cmd.exe" | "%comspec%" => Some("cmd.exe"),
        "powershell" | "powershell.exe" => Some("powershell.exe"),
        "pwsh" | "pwsh.exe" => Some("pwsh.exe"),
        "wsl" | "wsl.exe" => Some("wsl.exe"),
        // A submitted .cmd or .bat uses the same command interpreter. Never
        // invoke, expand or retain the file name. Only a fresh, verified
        // cmd.exe / terminal pair can satisfy the independent checks below.
        leaf if (leaf.ends_with(".cmd") || leaf.ends_with(".bat"))
            && leaf.len() > 4
            && !exe.contains("://")
            && !leaf.contains([':', '?', '*']) =>
        {
            Some("cmd.exe")
        }
        _ => None,
    }
}

fn prepare_settings(dialog: ffi::HWND) -> bool {
    if !super::uses_rust_management() || foreground::current() != dialog {
        return false;
    }
    let Some((edit, text)) = confirmed_text(dialog) else {
        return false;
    };
    let Some(super::VirtualAction::Launch { app, args }) =
        super::control_route::managed_settings(&text)
    else {
        return false;
    };
    if app.contains(['%', '"']) {
        return false;
    }
    let value = format!("\"{app}\" {args}");
    let wide = ffi::wide(&value);
    if wide.len() >= 280 {
        return false;
    }
    // SAFETY: confirmed_text checked this thread's own Edit control, and the
    // system path plus allowlisted URI remain NUL-terminated across the call.
    if unsafe { SetWindowTextW(HWND(edit), PCWSTR(wide.as_ptr())) }.is_err() {
        log::warn!("s2c-run: cannot select managed settings destination");
        return false;
    }
    if confirmed_text(dialog).is_some_and(|(same, current)| same == edit && current == value) {
        log::info!("s2c-run: managed settings destination confirmed");
        return true;
    }
    let original = ffi::wide(&text);
    // SAFETY: restore the same NUL-terminated edit text on the owning STA.
    if unsafe { SetWindowTextW(HWND(edit), PCWSTR(original.as_ptr())) }.is_err() {
        log::warn!("s2c-run: cannot restore original field");
    }
    false
}

fn confirmed_text(dialog: ffi::HWND) -> Option<(ffi::HWND, String)> {
    let edit = super::run_focus::edit(dialog);
    let owner = foreground::window(edit)?;
    // SAFETY: restrict the read to our own modal Run field, at confirmation.
    if owner.pid != std::process::id() || owner.tid != unsafe { ffi::GetCurrentThreadId() } {
        return None;
    }
    // The native field is not guaranteed to have a MAX_PATH limit.
    // Never launch a truncated command after explicit elevation.
    let mut prefix = vec![0u16; 32_768];
    // SAFETY: the edit control belongs to this thread. USER32 receives the
    // actual capacity, including the terminating NUL.
    let n = unsafe { ffi::GetWindowTextW(edit, prefix.as_mut_ptr(), prefix.len() as i32) };
    if n <= 0 || n as usize >= prefix.len() - 1 {
        return None;
    }
    Some((edit, String::from_utf16(&prefix[..n as usize]).ok()?))
}

fn command(dialog: ffi::HWND) -> Option<&'static str> {
    let (_, text) = confirmed_text(dialog)?;
    console_image(&text)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Pair {
    client: Window,
    host: Window,
}

impl Pair {
    fn fresh(self, before: &[Window]) -> bool {
        self.client.pid != self.host.pid
            && !before.contains(&self.client)
            && !before.contains(&self.host)
    }

    fn identify(client: Window, expected: &str) -> Option<Self> {
        let hwnd = client.hwnd as ffi::HWND;
        if !foreground::class(hwnd, "PseudoConsoleWindow")
            || ffi::query_process_image_basename_lower(client.pid).as_deref() != Some(expected)
        {
            return None;
        }
        // SAFETY: GW_OWNER links this console client to its particular host
        // HWND, including when another terminal shares the same PID and TID.
        let root = unsafe { ffi::GetWindow(hwnd, ffi::GW_OWNER) };
        let host = foreground::window(root)?;
        if !foreground::class(root, "CASCADIA_HOSTING_WINDOW_CLASS")
            || ffi::query_process_image_basename_lower(host.pid).as_deref() != Some("windowsterminal.exe")
            // SAFETY: only a live, visible, restored host can receive focus.
            || unsafe { ffi::IsWindowVisible(root) == 0 || ffi::IsIconic(root) != 0 }
            || ffi::is_window_cloaked(root)
            || foreground::window(hwnd) != Some(client)
            || foreground::window(root) != Some(host)
        {
            return None;
        }
        Some(Self { client, host })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Activate(Pair),
    Done,
    Cancel,
}

fn decide(
    original: Window,
    front: Option<Window>,
    mut arrivals: impl Iterator<Item = Pair>,
    unchanged: bool,
    elapsed: Duration,
) -> Step {
    let first = arrivals.next();
    if arrivals.next().is_some() {
        return Step::Cancel;
    }
    if let Some(pair) = first
        && front == Some(pair.host)
    {
        return Step::Done;
    }
    if !unchanged {
        return Step::Cancel;
    }
    // During ShellExecute the native dialog and the previous app may
    // briefly yield foreground to a transient window. Observe that interval
    // without changing focus. A later user input always cancels immediately.
    if elapsed < NATIVE_HANDOFF {
        return Step::Wait;
    }
    if front.is_some_and(|active| active != original) {
        return Step::Cancel;
    }
    if front != Some(original) {
        return Step::Wait;
    }
    first.map_or(Step::Wait, Step::Activate)
}

struct Request {
    image: &'static str,
    original: Window,
    before: Vec<Window>,
    input: u32,
    enter_down: bool,
    since: Instant,
}

impl Request {
    fn capture(dialog: ffi::HWND) -> Option<Self> {
        if foreground::current() != dialog {
            return None;
        }
        let since = Instant::now();
        let input = foreground::input_stamp()?;
        // SAFETY: observe only the Enter transition for this confirmation.
        let enter_down = unsafe { ffi::GetAsyncKeyState(0x0d) < 0 };
        let image = command(dialog)?;
        let before = foreground::top_level();
        let original = before.iter().copied().find(|w| {
            let root = w.hwnd as ffi::HWND;
            w.pid != std::process::id()
                // SAFETY: querying minimized state does not transfer ownership.
                && unsafe { ffi::IsIconic(root) == 0 }
                && super::taskbar::is_taskbar_window(root)
        })?;
        if !foreground::class(original.hwnd as ffi::HWND, "ApplicationFrameWindow") {
            return None;
        }
        Some(Self {
            image,
            original,
            before,
            input,
            enter_down,
            since,
        })
    }

    fn input_unchanged(&mut self) -> bool {
        let Some(last) = foreground::input_stamp() else {
            return false;
        };
        // The Enter-up immediately after a keyboard submission is still
        // part of that gesture. A later input sample cancels the handoff.
        if self.enter_down
            // SAFETY: VK_RETURN is queried on the same input desktop.
            && unsafe { ffi::GetAsyncKeyState(0x0d) >= 0 }
        {
            self.enter_down = false;
            if last.wrapping_sub(self.input) <= 180 && self.since.elapsed().as_millis() <= 240 {
                self.input = last;
            }
        }
        self.input == last
    }

    fn sample(&mut self) -> Step {
        let now = foreground::top_level();
        let unchanged = self.input_unchanged();
        let candidates = now
            .into_iter()
            .filter(|client| !self.before.contains(client))
            .filter_map(|client| Pair::identify(client, self.image))
            .filter(|pair| pair.fresh(&self.before));
        decide(
            self.original,
            foreground::window(foreground::current()),
            candidates,
            unchanged,
            self.since.elapsed(),
        )
    }

    fn confirm(mut self) {
        let mut requests = 0;
        let mut requested = None;
        let mut result = "timeout";
        while self.since.elapsed() < DEADLINE {
            match self.sample() {
                Step::Wait => {}
                Step::Done => {
                    result = "verified";
                    break;
                }
                Step::Cancel => {
                    result = "superseded";
                    break;
                }
                Step::Activate(pair) => {
                    // Give the native handoff time to succeed first. Never
                    // redirect a pending request to a second terminal.
                    if requests >= 3 || requested.is_some_and(|target| target != pair) {
                        result = "unconfirmed";
                        break;
                    }
                    if !ffi::is_window_cloaked(self.original.hwnd as ffi::HWND)
                        && foreground::window(foreground::current()) == Some(self.original)
                        && self.input_unchanged()
                        && Pair::identify(pair.client, self.image) == Some(pair)
                        && self.since.elapsed() < DEADLINE
                    {
                        requested = Some(pair);
                        requests += 1;
                        // SAFETY: only the uniquely verified new terminal may
                        // receive this request. USER32 retains foreground policy.
                        unsafe {
                            let _ = ffi::SetForegroundWindow(pair.host.hwnd as ffi::HWND);
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(if requests == 0 { 48 } else { 105 }));
        }
        log::info!(
            "s2c-run-launch: original={:#x} target={requested:?} requests={requests} result={result} foreground={:#x} elapsed_ms={}",
            self.original.hwnd,
            foreground::current() as usize,
            self.since.elapsed().as_millis()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FRAME: Window = Window {
        hwnd: 0x102a6,
        pid: 5104,
        tid: 764,
    };
    const OLD: Window = Window {
        hwnd: 0x60280,
        pid: 5772,
        tid: 1428,
    };
    const HOST: Window = Window {
        hwnd: 0x2030a,
        ..OLD
    };
    const CLIENT: Window = Window {
        hwnd: 0x2030e,
        pid: 3808,
        tid: 2832,
    };
    const PAIR: Pair = Pair {
        client: CLIENT,
        host: HOST,
    };

    #[test]
    fn only_a_device_address_goes_to_the_file_window() {
        for (typed, place) in [
            ("mtp:", "mtp://"),
            ("mtp:/", "mtp://"),
            (" MTP:// ", "mtp://"),
            (r#""mtp://""#, "mtp://"),
            ("mtp://小米 13/DCIM", "mtp://小米 13/DCIM"),
        ] {
            assert_eq!(device_place(typed), Some(place.into()), "{typed}");
        }
        for other in [
            "",
            "mtp",
            "mtpx:",
            r"C:\mtp",
            "ftp://nas/pub",
            "https://example.test",
            "ms-settings:about",
            "notepad mtp://",
        ] {
            assert_eq!(device_place(other), None, "{other}");
        }
    }

    #[test]
    fn known_console_image_only_no_arguments_survive() {
        assert_eq!(
            console_image("cmd /k powercfg /q scheme_current sub_video videoidle"),
            Some("cmd.exe")
        );
        assert_eq!(
            console_image(r#""C:\Windows\System32\CMD.EXE" /c echo"#),
            Some("cmd.exe")
        );
        assert_eq!(console_image("%COMSPEC% /k"), Some("cmd.exe"));
        assert_eq!(console_image(r"D:\v.cmd 05"), Some("cmd.exe"));
        assert_eq!(
            console_image(r#""D:\One Two\a.BAT" option"#),
            Some("cmd.exe")
        );
        for text in [
            "notepad cmd.exe",
            "cmd.ps1",
            "ms-settings:powersleep",
            "",
            "cmd.exe.bad",
            ".cmd",
            "https://example.test/task.cmd",
            "A.cmd.txt",
            "example:note.bat",
            "\"cmd.exe\".bad",
            "cmd/evil",
        ] {
            assert!(console_image(text).is_none());
        }
    }

    #[test]
    fn same_terminal_pid_and_thread_do_not_imply_same_console() {
        assert!(PAIR.fresh(&[FRAME, OLD]));
        assert!(!PAIR.fresh(&[FRAME, HOST]));
        assert!(!PAIR.fresh(&[FRAME, CLIENT]));
        assert!(!Pair { host: OLD, ..PAIR }.fresh(&[FRAME, OLD]));
        assert!(
            !Pair {
                client: HOST,
                ..PAIR
            }
            .fresh(&[FRAME, OLD])
        );
    }

    #[test]
    fn initial_transient_does_not_steal_or_cancel_console_input() {
        let step = |front, stable, ms| decide(
            FRAME, Some(front), [PAIR].into_iter(), stable, Duration::from_millis(ms)
        );
        assert_eq!(step(OLD, true, 38), Step::Wait);
        assert_eq!(step(FRAME, true, 99), Step::Wait);
        assert_eq!(step(FRAME, true, 140), Step::Activate(PAIR));
        assert_eq!(step(HOST, true, 38), Step::Done);
        assert_eq!(step(OLD, true, 140), Step::Cancel);
        assert_eq!(step(OLD, false, 38), Step::Cancel);
        assert_eq!(step(FRAME, false, 38), Step::Cancel);
    }

    #[test]
    fn only_the_new_host_can_replace_the_previous_frame() {
        let step = |front, unchanged| decide(FRAME, front, [PAIR].into_iter(), unchanged, NATIVE_HANDOFF);
        assert_eq!(step(Some(FRAME), true), Step::Activate(PAIR));
        assert_eq!(step(Some(HOST), true), Step::Done);
        assert_eq!(step(Some(OLD), true), Step::Cancel);
        assert_eq!(step(Some(FRAME), false), Step::Cancel);
        assert_eq!(step(None, true), Step::Wait);
        assert_eq!(
            decide(FRAME, Some(FRAME), std::iter::empty(), true, NATIVE_HANDOFF),
            Step::Wait
        );
        assert_eq!(
            decide(
                FRAME,
                Some(FRAME),
                [PAIR, Pair { host: OLD, ..PAIR }].into_iter(),
                true,
                NATIVE_HANDOFF,
            ),
            Step::Cancel
        );
    }
}
