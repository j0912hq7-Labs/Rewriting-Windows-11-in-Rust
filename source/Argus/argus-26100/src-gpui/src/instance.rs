//! Single-instance ownership is a held mutex, never the existence of its name.
//! Keep the old window/message names so older installed builds can be activated.
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::native_runtime::Host;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_DATA, ERROR_INVALID_PARAMETER, ERROR_INVALID_WINDOW_HANDLE,
    ERROR_TIMEOUT, GetLastError, HANDLE, HWND, LPARAM, LRESULT, SetLastError, WAIT_ABANDONED,
    WAIT_OBJECT_0, WAIT_TIMEOUT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexExW, GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW,
    DestroyWindow, FindWindowW, GWLP_USERDATA, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsHungAppWindow, MSGFLT_ALLOW, RegisterClassW, SMTO_ABORTIFHUNG, SMTO_BLOCK, SMTO_ERRORONEXIT,
    SMTO_NORMAL, SendMessageTimeoutW, SetWindowLongPtrW, WM_CLOSE, WM_COPYDATA, WM_NCDESTROY,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result};

const MESSAGE: usize = 1542;
const MAX_MESSAGE: usize = 64 * 1024;
const RETIRING: LRESULT = LRESULT(2);

/// How long a start waits for the instance that runs: for its window, for its
/// answer or for its end. One that was asked to quit has made room before
/// that (`leaving::PATIENCE`).
const PATIENCE: Duration = Duration::from_secs(12);
/// How long one message waits for its answer.
const ANSWER: Duration = Duration::from_secs(1);
/// How long an instance that Windows counts as hung (it took no message for
/// five seconds) gets to come back.
const HUNG_PATIENCE: Duration = Duration::from_secs(3);
/// The pause between two attempts.
const RETRY: Duration = Duration::from_millis(20);

/// What became of the message to the running instance.
#[derive(Debug, PartialEq, Eq)]
enum Delivery {
    /// It shows its window, or makes room for this start.
    Taken,
    /// It is leaving and took nothing, or its window went before the message
    /// arrived.
    Refused,
    /// Its interface thread is busy. Windows takes a message back when its
    /// time is up before the thread got to it, so it is sent again. One that
    /// the thread was already working on is then sent a second time, which
    /// does no harm: showing a window twice shows it once.
    Unanswered,
    /// It does not know this message, or may not be sent one.
    Failed(WIN32_ERROR),
}

fn delivery(answered: bool, reply: usize, error: WIN32_ERROR) -> Delivery {
    match error {
        _ if answered && reply == 1 => Delivery::Taken,
        _ if answered && reply == RETIRING.0 as usize => Delivery::Refused,
        _ if answered => Delivery::Failed(ERROR_INVALID_DATA),
        ERROR_INVALID_WINDOW_HANDLE => Delivery::Refused,
        // No error is set when the time is up, on some versions of Windows.
        ERROR_TIMEOUT | WIN32_ERROR(0) => Delivery::Unanswered,
        error => Delivery::Failed(error),
    }
}

#[cfg(test)]
mod integrity_tests;
mod stuck;
pub(crate) use stuck::ask;

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Ownership stays on the main thread until the event loop has exited.
pub(crate) struct Owner {
    handle: Handle,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.handle.0);
        }
    }
}

#[derive(Debug)]
pub(crate) struct Failure {
    operation: &'static str,
    error: Error,
    sender_integrity: Option<u32>,
    receiver_integrity: Option<u32>,
    waited_ms: u64,
}

impl Failure {
    pub fn code(&self) -> windows::core::HRESULT {
        self.error.code()
    }
    pub fn report(&self) {
        argus_service::taskmgr::ready::handover_failed(
            self.operation,
            self.error.code().0,
            self.sender_integrity,
            self.receiver_integrity,
            self.waited_ms,
        );
    }
}

fn integrity(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let token = Handle(token);
    let mut data = [0u64; 16];
    let mut size = 0;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            Some(data.as_mut_ptr().cast()),
            size_of_val(&data) as u32,
            &mut size,
        )
    }
    .ok()?;
    let sid = unsafe { (*data.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid };
    let count = unsafe { *GetSidSubAuthorityCount(sid) };
    (count != 0).then(|| unsafe { *GetSidSubAuthority(sid, u32::from(count) - 1) })
}

/// The integrity level of the process behind `window`.
fn window_integrity(window: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
    }
    let process =
        Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    integrity(process.0)
}

fn failure(id: &str, operation: &'static str, error: Error, started: Instant) -> Failure {
    Failure {
        operation,
        error,
        receiver_integrity: receiving_window(id).and_then(window_integrity),
        sender_integrity: integrity(unsafe { GetCurrentProcess() }),
        waited_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
    }
}

/// The single-instance mutex, not owned yet.
struct Place(Handle);

impl Place {
    fn open(id: &str) -> Result<Self> {
        let name = wide(&format!("{id}-sim"));
        // Waiting and releasing ownership need only SYNCHRONIZE. ALL_ACCESS
        // would deny a standard process opening an elevated instance's mutex.
        let handle = unsafe {
            CreateMutexExW(
                None,
                PCWSTR(name.as_ptr()),
                Default::default(),
                SYNCHRONIZATION_SYNCHRONIZE.0,
            )
        }?;
        Ok(Self(Handle(handle)))
    }

    /// Whether it is free, or was within `wait`: this thread owns it then.
    fn take(&self, wait: Duration) -> Result<bool> {
        match unsafe { WaitForSingleObject(self.0.0, wait.as_millis() as u32) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(Error::from_thread()),
        }
    }

    /// The ownership `take` has got.
    fn owner(self) -> Owner {
        Owner {
            handle: self.0,
            _thread: PhantomData,
        }
    }
}

/// The window that receives the requests of later starts, wherever it is.
fn receiving_window(id: &str) -> Option<HWND> {
    let class = wide(&format!("{id}-sic"));
    let title = wide(&format!("{id}-siw"));
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr())) }.ok()
}

/// The message that hands `args` to the running instance.
fn request(args: &[String]) -> String {
    let cwd = std::env::current_dir().unwrap_or_default();
    format!("{}|{}\0", cwd.to_string_lossy(), args.join("|"))
}

fn send(window: HWND, payload: &str, wait: Duration) -> Delivery {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        // It comes to the front in the place of this start.
        if pid != 0 {
            let _ = AllowSetForegroundWindow(pid);
        }
    }
    let packet = COPYDATASTRUCT {
        dwData: MESSAGE,
        cbData: payload.len() as u32,
        lpData: payload.as_ptr().cast_mut().cast(),
    };
    let mut reply = 0usize;
    let answered = unsafe {
        SetLastError(WIN32_ERROR(0));
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM((&raw const packet) as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            wait.as_millis().max(1) as u32,
            Some(&mut reply),
        )
    };
    let error = unsafe { GetLastError() };
    delivery(answered.0 != 0, reply, error)
}

/// Shows the window of the instance that runs, if there is one and it answers:
/// for a start that has only the emergency window to offer.
pub(crate) fn show_running(id: &str, args: &[String]) -> bool {
    show_running_within(HUNG_PATIENCE, id, args)
}

fn show_running_within(patience: Duration, id: &str, args: &[String]) -> bool {
    let show = request(args);
    let started = Instant::now();
    while show.len() <= MAX_MESSAGE
        && started.elapsed() < patience
        && let Some(window) = receiving_window(id)
    {
        match send(window, &show, ANSWER) {
            Delivery::Taken => return true,
            Delivery::Refused | Delivery::Unanswered => std::thread::sleep(RETRY),
            Delivery::Failed(_) => return false,
        }
    }
    false
}

/// Becomes the instance that runs, or hands `args` to the one that does
/// (None). An instance that does not answer is ended if `ask` says so; without
/// `ask` it stays, and this start fails.
pub(crate) fn acquire(
    id: &str,
    args: &[String],
    ask: Option<&dyn Fn() -> bool>,
) -> std::result::Result<Option<Owner>, Failure> {
    acquire_within(PATIENCE, id, args, ask)
}

fn acquire_within(
    patience: Duration,
    id: &str,
    args: &[String],
    ask: Option<&dyn Fn() -> bool>,
) -> std::result::Result<Option<Owner>, Failure> {
    let started = Instant::now();
    let failed = |operation, error| failure(id, operation, error, started);
    let timed_out = || Error::from_hresult(ERROR_TIMEOUT.to_hresult());
    let place = Place::open(id).map_err(|error| failed("CreateMutexExW", error))?;
    let show = request(args);
    if show.len() > MAX_MESSAGE {
        return Err(failed(
            "activation payload size",
            Error::from_hresult(ERROR_INVALID_PARAMETER.to_hresult()),
        ));
    }
    let free = |wait| {
        place
            .take(wait)
            .map_err(|error| failed("WaitForSingleObject", error))
    };
    let operation = loop {
        if free(Duration::ZERO)? {
            return Ok(Some(place.owner()));
        }
        let mut stuck = None;
        let window = receiving_window(id);
        if let Some(window) = window {
            let switching = argus_core::privilege::is_elevated()
                && std::env::current_exe().is_ok_and(|p| argus_service::admin::is_copy(&p, id))
                && window_integrity(window).is_some_and(|level| level < 0x3000);
            let left = patience.saturating_sub(started.elapsed());
            let delivered = if switching {
                let handoff = request(&argus_service::admin::handoff_args());
                send(window, &handoff, left.min(ANSWER))
            } else {
                send(window, &show, left.min(ANSWER))
            };
            match delivered {
                Delivery::Taken if !switching => return Ok(None),
                Delivery::Taken => {
                    // The old host accepted a verified bootstrap. It must fully
                    // exit before this process takes over its history and settings.
                    if free(patience)? {
                        return Ok(Some(place.owner()));
                    }
                    return Err(failed("administrator handoff exit", timed_out()));
                }
                Delivery::Refused => {}
                Delivery::Unanswered => {
                    if started.elapsed() >= HUNG_PATIENCE
                        && unsafe { IsHungAppWindow(window) }.as_bool()
                    {
                        stuck = Some("SendMessageTimeoutW");
                    }
                }
                Delivery::Failed(error) => {
                    if free(Duration::ZERO)? {
                        return Ok(Some(place.owner()));
                    }
                    return Err(failed(
                        "SendMessageTimeoutW",
                        Error::from_hresult(error.to_hresult()),
                    ));
                }
            }
        }
        if started.elapsed() >= patience {
            stuck = Some(match window {
                Some(_) => "SendMessageTimeoutW",
                None => "receiving window discovery",
            });
        }
        if let Some(operation) = stuck {
            break operation;
        }
        std::thread::sleep(RETRY);
    };
    // The place is taken and nobody answers: neither this start nor any later
    // one would show a window.
    let Some(ask) = ask else {
        return Err(failed(operation, timed_out()));
    };
    let copy = match receiving_window(id) {
        Some(window) => stuck::Copy::behind(window),
        None => stuck::Copy::without_receiver(),
    };
    let Some(copy) = copy else {
        return Err(failed(operation, timed_out()));
    };
    if stuck::once(id, ask) != Some(true) {
        // It stays, or another start is asking already.
        return Ok(None);
    }
    // It may have come back while the question was open.
    if let Some(window) = receiving_window(id)
        && send(window, &show, ANSWER) == Delivery::Taken
    {
        return Ok(None);
    }
    copy.end()
        .map_err(|error| failed("end the instance that does not answer", error))?;
    acquire_within(patience, id, args, None)
}

fn decode(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.is_empty() || bytes.len() > MAX_MESSAGE || bytes.last() != Some(&0) {
        return None;
    }
    let text = std::str::from_utf8(&bytes[..bytes.len() - 1]).ok()?;
    if text.contains('\0') {
        return None;
    }
    let (_, args) = text.split_once('|')?;
    let args: Vec<_> = args.split('|').take(129).map(str::to_owned).collect();
    (args.len() <= 128).then_some(args)
}

/// Takes the request of a later start; false while it can no longer be served.
type Callback = Box<dyn Fn(Vec<String>) -> bool>;

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let data = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut Callback;
    if message == WM_COPYDATA && !data.is_null() && lparam.0 != 0 {
        let packet = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if packet.dwData != MESSAGE
            || packet.lpData.is_null()
            || packet.cbData as usize > MAX_MESSAGE
        {
            return LRESULT(0);
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(packet.lpData.cast(), packet.cbData as usize) };
        if let Some(args) = decode(bytes) {
            // One that is leaving takes nothing: the start waits for its end
            // and opens a window of its own.
            if crate::task_manager_start::exiting() || !unsafe { (*data)(args) } {
                return RETIRING;
            }
            return LRESULT(1);
        }
        return LRESULT(0);
    }
    if message == WM_CLOSE {
        unsafe {
            let _ = DestroyWindow(window);
        }
        return LRESULT(0);
    }
    if message == WM_NCDESTROY && !data.is_null() {
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(data));
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn receiver(id: &str, callback: Callback) -> Result<isize> {
    let class = wide(&format!("{id}-sic"));
    let title = wide(&format!("{id}-siw"));
    let module = unsafe { GetModuleHandleW(None) }?;
    let definition = WNDCLASSW {
        lpfnWndProc: Some(receive),
        hInstance: module.into(),
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&definition);
    }
    let window = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        )
    }?;
    unsafe {
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            Box::into_raw(Box::new(callback)) as isize,
        );
    }
    // Only this bounded activation protocol crosses UIPI, not other messages
    // or the main window. Task-manager requests still authenticate the launcher.
    if let Err(error) =
        unsafe { ChangeWindowMessageFilterEx(window, WM_COPYDATA, MSGFLT_ALLOW, None) }
    {
        unsafe {
            let _ = DestroyWindow(window);
        }
        return Err(error);
    }
    Ok(window.0 as isize)
}

pub(crate) fn install(
    app: &Host,
    callback: impl Fn(&Host, Vec<String>) + Send + Sync + 'static,
) -> windows::core::Result<()> {
    let handle = app.clone();
    let window = receiver(
        &app.config().identifier,
        Box::new(move |args| {
            // The window is about to go, whatever is still saved meanwhile.
            let stays = handle.exit_code().is_none();
            if stays {
                callback(&handle, args);
            }
            stays
        }),
    )?;
    app.set_instance_hwnd(window);
    Ok(())
}

/// Takes the receiving window away. The first thing a program that leaves
/// does: a start from here on waits for its end instead of asking it.
pub(crate) fn shutdown(app: &Host) {
    if let Some(hwnd) = app.take_instance_hwnd() {
        let creator = unsafe { GetWindowThreadProcessId(hwnd, None) };
        if creator == unsafe { GetCurrentThreadId() } {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        } else {
            unsafe {
                let _ = SendMessageTimeoutW(
                    hwnd,
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_NORMAL,
                    1000,
                    None,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows::Win32::System::Threading::CreateMutexW;
    /// An identity of its own: tests that run beside each other can ask for
    /// one within the same tick of the clock.
    fn name() -> String {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("argus-instance-test-{}-{next}", std::process::id())
    }
    #[test]
    fn abandoned_owner_is_recovered_even_while_an_old_handle_keeps_the_name_alive() {
        let id = name();
        let named = wide(&format!("{id}-sim"));
        let retained =
            Handle(unsafe { CreateMutexW(None, false, PCWSTR(named.as_ptr())) }.unwrap());
        let worker_id = id.clone();
        std::thread::spawn(move || {
            let named = wide(&format!("{worker_id}-sim"));
            let handle =
                Handle(unsafe { CreateMutexW(None, false, PCWSTR(named.as_ptr())) }.unwrap());
            assert_eq!(unsafe { WaitForSingleObject(handle.0, 0) }, WAIT_OBJECT_0);
            // Closing this handle does not release ownership; thread exit abandons it.
        })
        .join()
        .unwrap();
        let owner = acquire_within(Duration::from_millis(100), &id, &[], None)
            .unwrap()
            .unwrap();
        let worker_id = id.clone();
        assert!(
            std::thread::spawn(move || acquire_within(
                Duration::from_millis(50),
                &worker_id,
                &[],
                None
            )
            .is_err())
            .join()
            .unwrap()
        );
        drop(owner);
        drop(retained);
        assert!(
            acquire_within(Duration::from_millis(50), &id, &[], None)
                .unwrap()
                .is_some()
        );
    }
    #[test]
    fn a_message_nobody_took_is_sent_again() {
        let retiring = RETIRING.0 as usize;
        assert_eq!(delivery(true, 1, WIN32_ERROR(0)), Delivery::Taken);
        // The last error of a call that went well says nothing.
        assert_eq!(delivery(true, 1, ERROR_TIMEOUT), Delivery::Taken);
        assert_eq!(delivery(true, retiring, WIN32_ERROR(0)), Delivery::Refused);
        assert_eq!(
            delivery(false, 0, ERROR_INVALID_WINDOW_HANDLE),
            Delivery::Refused
        );
        assert_eq!(delivery(false, 0, ERROR_TIMEOUT), Delivery::Unanswered);
        assert_eq!(delivery(false, 0, WIN32_ERROR(0)), Delivery::Unanswered);
        assert_eq!(
            delivery(true, 0, WIN32_ERROR(0)),
            Delivery::Failed(ERROR_INVALID_DATA)
        );
        assert_eq!(
            delivery(false, 0, ERROR_ACCESS_DENIED),
            Delivery::Failed(ERROR_ACCESS_DENIED)
        );
    }

    #[test]
    fn activation_payload_is_bounded_and_compatible_with_older_windows_clients() {
        assert_eq!(
            decode(b"C:\\work|argus.exe|--hidden\0").unwrap(),
            vec!["argus.exe", "--hidden"]
        );
        for payload in [
            b"missing terminator".as_slice(),
            b"cwd|a\0b\0",
            b"no separator\0",
        ] {
            assert!(decode(payload).is_none());
        }
        assert!(decode(&vec![0; MAX_MESSAGE + 1]).is_none());
    }
    #[test]
    fn concurrent_launches_wait_for_the_receiving_window_and_forward_once() {
        let id = name();
        let primary_id = id.clone();
        let (ready, wait_ready) = std::sync::mpsc::channel();
        let (activated, messages) = std::sync::mpsc::channel();
        let primary = std::thread::spawn(move || {
            let _owner = acquire(&primary_id, &[], None).unwrap().unwrap();
            ready.send(()).unwrap();
            // The ownership gate intentionally precedes the window/event loop.
            std::thread::sleep(Duration::from_millis(100));
            let window = receiver(
                &primary_id,
                Box::new(move |args| {
                    activated.send(args).unwrap();
                    true
                }),
            )
            .unwrap();
            pump(Duration::from_millis(800));
            unsafe {
                DestroyWindow(HWND(window as *mut _)).unwrap();
            }
        });
        wait_ready.recv().unwrap();
        let launches: Vec<_> = (0..4)
            .map(|i| {
                let id = id.clone();
                std::thread::spawn(move || {
                    acquire(&id, &[format!("argus-{i}")], None)
                        .unwrap()
                        .is_none()
                })
            })
            .collect();
        for launch in launches {
            assert!(launch.join().unwrap());
        }
        primary.join().unwrap();
        let mut received: Vec<_> = messages.try_iter().map(|a| a[0].clone()).collect();
        received.sort();
        assert_eq!(received, ["argus-0", "argus-1", "argus-2", "argus-3"]);
        assert!(acquire(&id, &[], None).unwrap().is_some());
    }

    /// Runs the messages of this thread's windows for `time`.
    fn pump(time: Duration) {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        };
        let start = Instant::now();
        while start.elapsed() < time {
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_start_after_the_exit_was_requested_waits_and_runs_itself() {
        let id = name();
        let root = std::env::temp_dir().join(&id);
        let host = Host::for_test(id.clone(), &root);
        let owner = acquire(&id, &[], None).unwrap().unwrap();
        let (taken, requests) = std::sync::mpsc::channel();
        let taken = std::sync::Mutex::new(taken);
        install(&host, move |_, args| {
            taken.lock().unwrap().send(args).unwrap();
        })
        .unwrap();
        // The window is still open: another start only shows it.
        let start = |id: &str| {
            let id = id.to_owned();
            std::thread::spawn(move || {
                let owner = acquire(&id, &["argus.exe".into()], None).unwrap();
                (owner.is_some(), Instant::now())
            })
        };
        let second = start(&id);
        pump(Duration::from_millis(200));
        assert!(!second.join().unwrap().0);
        assert_eq!(requests.try_iter().count(), 1);
        // It is closing, and still handles messages while it saves.
        host.exit(0);
        let third = start(&id);
        pump(Duration::from_millis(300));
        assert!(
            !third.is_finished(),
            "a request that would be lost was sent"
        );
        shutdown(&host);
        assert!(receiving_window(&id).is_none());
        // What it still does without messages is waited for as well.
        std::thread::sleep(Duration::from_millis(100));
        let left = Instant::now();
        drop(owner);
        let (runs, at) = third.join().unwrap();
        assert!(runs, "the new start shows no window");
        assert!(at >= left);
        assert_eq!(requests.try_iter().count(), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Argus issue 767: the page on the command line is for this opening,
    /// also when the window is open already.
    #[test]
    fn a_later_start_names_the_page_of_the_running_window() {
        use crate::native_runtime::HostEvent;
        use argus_view_logic::page::Page;
        let id = name();
        let root = std::env::temp_dir().join(&id);
        let host = Host::for_test(id.clone(), &root);
        let _owner = acquire(&id, &[], None).unwrap().unwrap();
        install(&host, |app, args| {
            crate::platform::started_again(app, &args, true)
        })
        .unwrap();
        for (args, page) in [
            (&["/7", "/startup"][..], Some(Page::Startup)),
            (&["/1"], Some(Page::Settings)),
            // Without one the window stays where it is.
            (&["/2"], None),
            (&[], None),
        ] {
            let start = std::thread::spawn({
                let id = id.clone();
                let args: Vec<String> = [r"C:\Windows\System32\Taskmgr.exe"]
                    .iter()
                    .chain(args)
                    .map(|arg| (*arg).to_owned())
                    .collect();
                move || acquire(&id, &args, None).unwrap().is_none()
            });
            pump(Duration::from_millis(200));
            assert!(start.join().unwrap(), "{args:?}");
            let asked: Vec<_> = host
                .drain()
                .into_iter()
                .filter_map(|event| match event {
                    HostEvent::TaskManagerPage(page) => Some(page),
                    _ => None,
                })
                .collect();
            assert_eq!(asked, Vec::from_iter(page), "{args:?}");
        }
        shutdown(&host);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_busy_instance_gets_the_request_once_when_it_is_back() {
        let id = name();
        let owner = acquire(&id, &[], None).unwrap().unwrap();
        let (taken, requests) = std::sync::mpsc::channel();
        let window = receiver(
            &id,
            Box::new(move |args| {
                taken.send(args).unwrap();
                true
            }),
        )
        .unwrap();
        let start = std::thread::spawn({
            let id = id.clone();
            move || acquire(&id, &["argus.exe".into()], None).unwrap().is_none()
        });
        // Longer than one message waits: the first one is given up and must
        // not arrive after all beside the one sent again.
        std::thread::sleep(ANSWER + Duration::from_millis(400));
        assert_eq!(requests.try_iter().count(), 0);
        pump(Duration::from_millis(400));
        assert!(start.join().unwrap());
        assert_eq!(requests.try_iter().count(), 1);
        unsafe { DestroyWindow(HWND(window as *mut _)) }.unwrap();
        drop(owner);
    }

    #[test]
    fn a_start_in_emergency_mode_shows_the_running_window_if_it_answers() {
        let id = name();
        let args = ["argus.exe".to_owned(), "-d".to_owned()];
        // None runs: the emergency window opens at once.
        let started = Instant::now();
        assert!(!show_running(&id, &args));
        assert!(started.elapsed() < Duration::from_secs(1));
        let (taken, requests) = std::sync::mpsc::channel();
        let window = receiver(
            &id,
            Box::new(move |args| {
                taken.send(args).unwrap();
                true
            }),
        )
        .unwrap();
        let start = |patience| {
            let (id, args) = (id.clone(), args.clone());
            std::thread::spawn(move || show_running_within(patience, &id, &args))
        };
        let shown = start(HUNG_PATIENCE);
        pump(Duration::from_millis(300));
        assert!(shown.join().unwrap());
        assert_eq!(requests.try_iter().collect::<Vec<_>>(), [args.to_vec()]);
        // It does not answer: better the emergency window than none.
        assert!(!start(Duration::from_millis(300)).join().unwrap());
        unsafe { DestroyWindow(HWND(window as *mut _)) }.unwrap();
    }

    const STUCK_ID: &str = "ARGUS_INSTANCE_TEST_STUCK";
    const STUCK_EARLY: &str = "ARGUS_INSTANCE_TEST_STUCK_EARLY";

    #[test]
    #[ignore = "the subprocess that does not answer in the_person_decides_about_an_instance_that_does_not_answer"]
    fn stuck_instance() {
        let id = std::env::var(STUCK_ID).unwrap();
        let _owner = acquire(&id, &[], None).unwrap().unwrap();
        if std::env::var_os(STUCK_EARLY).is_some() {
            crate::s2c_shim::spawn_classic_class_proxy();
        } else {
            receiver(&id, Box::new(|_| true)).unwrap();
        }
        println!("ready");
        std::thread::sleep(Duration::from_secs(60));
    }

    /// Ends the subprocess whatever becomes of the test.
    struct Stuck(std::process::Child);

    impl Stuck {
        fn start(id: &str, early: bool) -> Self {
            use std::io::BufRead;
            use std::os::windows::process::CommandExt;
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", "instance::tests::stuck_instance", "--ignored"])
                .arg("--nocapture")
                .env(STUCK_ID, id)
                .stdout(std::process::Stdio::piped())
                .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            if early {
                command.env(STUCK_EARLY, "1");
            }
            let mut child = Self(command.spawn().unwrap());
            let lines = std::io::BufReader::new(child.0.stdout.take().unwrap()).lines();
            assert!(
                lines
                    .map_while(|line| line.ok())
                    .any(|line| line.contains("ready")),
                "the subprocess did not start"
            );
            child
        }

        fn runs(&mut self) -> bool {
            self.0.try_wait().unwrap().is_none()
        }
    }

    impl Drop for Stuck {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn the_person_decides_about_an_instance_that_does_not_answer() {
        let patience = Duration::from_millis(1500);
        for early in [false, true] {
            let id = name();
            let mut stuck = Stuck::start(&id, early);
            if early {
                // The class proxy is up a moment after its thread started.
                std::thread::sleep(Duration::from_millis(300));
            }
            // Nobody to ask: the start fails, as in a test instance.
            assert!(acquire_within(patience, &id, &[], None).is_err());
            // It stays: this start leaves quietly.
            let asked = std::cell::Cell::new(0);
            let ask = |answer: bool| {
                asked.set(asked.get() + 1);
                answer
            };
            let kept = acquire_within(patience, &id, &[], Some(&|| ask(false))).unwrap();
            assert!(kept.is_none() && stuck.runs());
            // It is ended, and this start takes its place.
            let owner = acquire_within(patience, &id, &[], Some(&|| ask(true))).unwrap();
            assert!(owner.is_some() && !stuck.runs(), "early: {early}");
            assert_eq!(asked.get(), 2);
        }
    }
}
