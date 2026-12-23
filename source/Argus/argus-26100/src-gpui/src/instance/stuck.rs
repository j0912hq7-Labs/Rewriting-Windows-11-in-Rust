//! A running instance that does not answer: it holds the place of the next
//! one, so whoever starts Argus again decides whether it is ended.

use super::{Handle, wide};
use std::path::Path;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HWND, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, ReleaseMutex,
    TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IDYES, IsWindowVisible, MB_ICONWARNING,
    MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
};
use windows::core::{Error, PCWSTR, PWSTR, Result, w};

/// How long an ended process may take to be gone.
const END_WAIT: Duration = Duration::from_secs(5);

/// Another process running this same program file.
pub(super) struct Copy(Handle);

impl Copy {
    /// The process behind `window`, unless it is this one or another program.
    pub(super) fn behind(window: HWND) -> Option<Self> {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        let process = Handle(unsafe { OpenProcess(rights, false, pid) }.ok()?);
        let own = std::env::current_exe().ok()?;
        same_file(&image(&process)?, &own).then_some(Self(process))
    }

    /// The instance that has no receiving window: its main thread is stuck
    /// before it made one. The hidden `TaskManagerWindow` (`s2c_shim`) belongs
    /// to a thread of its own and names it all the same.
    pub(super) fn without_receiver() -> Option<Self> {
        let mut after = None;
        // Bounded: windows that change places meanwhile can come up twice.
        for _ in 0..64 {
            let window =
                unsafe { FindWindowExW(None, after, w!("TaskManagerWindow"), PCWSTR::null()) }
                    .ok()?;
            // A visible one is an emergency window, which holds no place.
            if !unsafe { IsWindowVisible(window) }.as_bool()
                && let Some(copy) = Self::behind(window)
            {
                return Some(copy);
            }
            after = Some(window);
        }
        None
    }

    /// Ends it and waits until it is gone.
    pub(super) fn end(self) -> Result<()> {
        // Gone by itself meanwhile: nothing to end.
        if self.gone(Duration::ZERO) {
            return Ok(());
        }
        unsafe { TerminateProcess(self.0.0, 1) }?;
        if self.gone(END_WAIT) {
            Ok(())
        } else {
            Err(Error::from_hresult(
                windows::Win32::Foundation::ERROR_TIMEOUT.to_hresult(),
            ))
        }
    }

    fn gone(&self, wait: Duration) -> bool {
        let ended = unsafe { WaitForSingleObject(self.0.0, wait.as_millis() as u32) };
        ended != WAIT_TIMEOUT
    }
}

fn image(process: &Handle) -> Option<String> {
    let mut buffer = vec![0u16; 32768];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

/// Both names come from Windows, which keeps the case a program was started
/// with; `current_exe` can also carry the `\\?\` prefix.
fn same_file(image: &str, own: &Path) -> bool {
    let own = own.to_string_lossy();
    let plain = |path: &str| path.strip_prefix(r"\\?\").unwrap_or(path).to_lowercase();
    plain(image) == plain(&own)
}

/// Runs `question`, unless another start of `id` is asking already.
pub(super) fn once<R>(id: &str, question: impl FnOnce() -> R) -> Option<R> {
    let name = wide(&format!("{id}-sia"));
    let Ok(turn) = (unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }) else {
        return Some(question());
    };
    if !matches!(
        unsafe { WaitForSingleObject(turn, 0) },
        WAIT_OBJECT_0 | WAIT_ABANDONED
    ) {
        let _ = unsafe { CloseHandle(turn) };
        return None;
    }
    let answer = question();
    unsafe {
        let _ = ReleaseMutex(turn);
        let _ = CloseHandle(turn);
    }
    Some(answer)
}

/// Asks whether to end the instance that does not answer. The person who has
/// just started the program is waiting for it: the question comes in front.
pub(crate) fn ask() -> bool {
    let name = crate::shell::app_title();
    let text = wide(&argus_core::tr!("shell.notResponding", name = name));
    let title = wide(&name);
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        ) == IDYES
    }
}

#[cfg(test)]
mod tests {
    use super::{once, same_file};
    use std::path::Path;
    use std::sync::mpsc;

    #[test]
    fn only_the_same_program_file_counts_as_a_copy() {
        let own = Path::new(r"C:\Windows\System32\Taskmgr.exe");
        assert!(same_file(r"c:\windows\system32\TASKMGR.EXE", own));
        assert!(same_file(r"\\?\C:\Windows\System32\Taskmgr.exe", own));
        assert!(!same_file(r"C:\Tools\Taskmgr.exe", own));
        assert!(!same_file("", own));
    }

    #[test]
    fn several_starts_ask_one_question() {
        let id = format!("argus-stuck-test-{}", std::process::id());
        let (asked, wait_asked) = mpsc::channel();
        let (answer, wait_answer) = mpsc::channel();
        let first = std::thread::spawn({
            let id = id.clone();
            move || {
                once(&id, || {
                    asked.send(()).unwrap();
                    wait_answer.recv().unwrap()
                })
            }
        });
        wait_asked.recv().unwrap();
        assert_eq!(once(&id, || unreachable!("asked twice")), None::<bool>);
        answer.send(true).unwrap();
        assert_eq!(first.join().unwrap(), Some(true));
        // The next time it does not answer, the question comes again.
        assert_eq!(once(&id, || false), Some(false));
    }
}
