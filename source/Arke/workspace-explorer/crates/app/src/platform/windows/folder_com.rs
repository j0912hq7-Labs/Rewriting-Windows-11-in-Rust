//! Arke's folder-open COM class (#340): the folder verbs' `DelegateExecute` once it was checked to
//! work (`arke_core::folder_handler::ARKE_CLSID`).
//!
//! With an empty `DelegateExecute` the shell starts `"arke.exe" "%1"` from the calling program's
//! process. Programs that block their own child processes (an "Open file location" command in
//! some office suites) then fail. With Arke's class id the shell asks COM for the class instead:
//! the resident Arke has registered it ([`serve`]), so the call reaches it over RPC and no process
//! is started; with no Arke running, COM starts `arke.exe -Embedding`, which becomes the resident
//! Arke.
//!
//! `Execute` runs on an MTA thread of COM's and only queues the folders; a worker thread routes
//! them the way `lib.rs` routes a folder argument and hands them to the resident Arke through
//! its pipe, so the caller never waits for Arke's UI.
//!
//! Whether COM accepts the class is checked before the verbs rely on it ([`works`]). On some
//! per-machine installs (the exe under Program Files, a per-user `HKCU` class) DCOM was seen to
//! refuse it: the server starts and registers, but callers wait about a minute and get
//! `CO_E_SERVER_EXEC_FAILURE`. That is why the check exists; it does not happen on every such
//! install (a test machine passed the check in about 0.1 s, and started `-Embedding` cold, for an
//! exe both in a user's folder and in a Program Files folder owned by Administrators). When the
//! check fails the verbs keep running the command (`folder_handler::verbs_without_com` decides
//! what they get instead). Only the class goes in before the check; the verbs are written after
//! it, straight in the mode it found (#540).
#![expect(
    clippy::inline_always,
    clippy::ref_as_ptr,
    reason = "The code `windows::core::implement` generates trips these pedantic lints"
)]

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, POINT};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoRegisterClassObject, CoTaskMemFree, IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Shell::{
    IExecuteCommand, IExecuteCommand_Impl, IInitializeCommand, IInitializeCommand_Impl,
    IObjectWithSelection, IObjectWithSelection_Impl, IShellItemArray, SIGDN_DESKTOPABSOLUTEPARSING,
};
use windows::core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, implement};

use arke_core::takeover::{Repeat, Route, Target};

use crate::instance::{self, OpenRequest, Page, Request, SendOutcome};
use crate::platform::windows::to_explorer::ItemId;

/// `arke.exe --com-check`: asks COM for Arke's class and exits 0 when it got it ([`works`]).
pub(crate) const CHECK_ARG: &str = "--com-check";

/// The class id; the same as `arke_core::folder_handler::ARKE_CLSID`.
const CLSID: GUID = GUID::from_u128(0x8F3B_6C21_4E7A_4D2B_9C5E_A1D0_4F7E_3340);

/// S2C Scheme B native machine-wide COM DelegateExecute class id (`{7E4B9A10-3C2D-4F58-9B1A-2D8E6F0C4A91}`).
pub(crate) const S2C_CLSID: GUID = GUID::from_u128(0x7E4B_9A10_3C2D_4F58_9B1A_2D8E_6F0C_4A91);

/// Whether the offline S2C machine-wide COM class (`HKLM\Software\Classes\CLSID\{7E4B9A10-...}`) is registered.
/// When true, Arke operates as the zero-hook native File Explorer replacement without installing
/// `WH_KEYBOARD_LL` keyboard hooks, `SetWinEventHook` watchers, or per-user HKCU mutations.
pub(crate) fn s2c_machine_class_registered() -> bool {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let subkey: Vec<u16> =
        r"Software\Classes\CLSID\{7E4B9A10-3C2D-4F58-9B1A-2D8E6F0C4A91}\LocalServer32"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
    // SAFETY: NUL-terminated static key name; probing presence only.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}

/// How long [`works`] waits for the check: a working class answers in milliseconds; a refused one
/// makes the caller wait about a minute.
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a forwarding server ([`forward_until_idle`]) stays after its last call.
const IDLE_EXIT: Duration = Duration::from_secs(10);

/// How long a folder waits for the resident Arke's pipe (COM started Arke a moment ago).
const PIPE_WAIT: Duration = Duration::from_secs(15);

/// When COM last created or called an object here, in ms since [`START`].
static LAST_CALL_MS: AtomicU64 = AtomicU64::new(0);
static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

fn touch() {
    let ms = u64::try_from(START.elapsed().as_millis()).unwrap_or(u64::MAX);
    LAST_CALL_MS.store(ms, Ordering::Relaxed);
}

/// A folder `Execute` was called for.
struct Asked {
    /// Its desktop parsing name: the path of a file-system folder, `::{CLSID}` for This PC, the
    /// Recycle Bin and other virtual folders; what the shell passes as `%1`. Some virtual folders
    /// have none, or one the shell itself can't read back.
    name: String,
    /// The folder itself, as the caller has it: to hand to File Explorer, and what "Show in
    /// folder" looks its window up by.
    id: Option<ItemId>,
    /// By File Explorer's "Open in new window": it gets a window of its own (#1528).
    new_window: bool,
}

/// The worker that routes queued folders; initialized lazily on first [`serve`] or [`FolderOpen::Execute`]
/// so `Execute()` can never fail with `E_FAIL` due to an uninitialized queue.
static QUEUE: std::sync::OnceLock<flume::Sender<Vec<Asked>>> = std::sync::OnceLock::new();

fn ensure_queue() -> &'static flume::Sender<Vec<Asked>> {
    QUEUE.get_or_init(|| {
        let (queue, folders) = flume::unbounded::<Vec<Asked>>();
        crate::platform::spawn_thread("folder-com-open", move || {
            while let Ok(folders) = folders.recv() {
                for folder in folders {
                    open(folder);
                }
            }
        });
        queue
    })
}

#[implement(IExecuteCommand, IObjectWithSelection, IInitializeCommand)]
struct FolderOpen {
    selection: Mutex<Option<IShellItemArray>>,
    /// The verb is `NEW_WINDOW_VERB`; every folder verb has this one class.
    new_window: AtomicBool,
}

impl IInitializeCommand_Impl for FolderOpen_Impl {
    /// Which verb the object is for; called before `Execute`.
    fn Initialize(&self, verb: &PCWSTR, _: Ref<IPropertyBag>) -> windows::core::Result<()> {
        if !verb.is_null() {
            // SAFETY: a NUL-terminated string that lives for the call.
            let verb = unsafe { verb.to_string() }.unwrap_or_default();
            let new_window = verb.eq_ignore_ascii_case(arke_core::folder_handler::NEW_WINDOW_VERB);
            self.new_window.store(new_window, Ordering::Relaxed);
        }
        Ok(())
    }
}

impl IExecuteCommand_Impl for FolderOpen_Impl {
    fn SetKeyState(&self, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetParameters(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetPosition(&self, _: &POINT) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetShowWindow(&self, _: i32) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetNoShowUI(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn SetDirectory(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn Execute(&self) -> windows::core::Result<()> {
        touch();
        let Some(items) = self.selection.lock().clone() else {
            return Err(E_FAIL.into());
        };
        let new_window = self.new_window.load(Ordering::Relaxed);
        let folders = asked(&items, new_window);
        log::info!(
            "folder COM: execute for {} items{}",
            folders.len(),
            if new_window { ", in new windows" } else { "" }
        );
        if folders.is_empty() {
            return Err(E_FAIL.into());
        }
        if ensure_queue().send(folders).is_ok() {
            Ok(())
        } else {
            Err(E_FAIL.into())
        }
    }
}

impl IObjectWithSelection_Impl for FolderOpen_Impl {
    fn SetSelection(&self, items: Ref<IShellItemArray>) -> windows::core::Result<()> {
        *self.selection.lock() = items.cloned();
        Ok(())
    }
    fn GetSelection(
        &self,
        riid: *const GUID,
        ppv: *mut *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        let items = self.selection.lock().clone();
        match items {
            // SAFETY: riid and ppv come from the caller as QueryInterface takes them.
            Some(items) => unsafe { items.query(riid, ppv) }.ok(),
            None => Err(E_FAIL.into()),
        }
    }
}

/// The folders in the selection, each for a window of its own when `new_window`.
fn asked(items: &IShellItemArray, new_window: bool) -> Vec<Asked> {
    let mut out = Vec::new();
    // SAFETY: a plain call on a live item array.
    let count = unsafe { items.GetCount() }.unwrap_or(0);
    for i in 0..count {
        // SAFETY: a plain call on a live item array; `i` is below its count.
        let Ok(item) = (unsafe { items.GetItemAt(i) }) else {
            continue;
        };
        // SAFETY: a plain call on a live item.
        let Ok(name) = (unsafe { item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }) else {
            // `shell:::{BD84B380-...}` (Fonts) has no name at all.
            let id = ItemId::of(&item);
            out.extend(id.map(|id| Asked {
                name: String::new(),
                id: Some(id),
                new_window,
            }));
            continue;
        };
        // SAFETY: a NUL-terminated string the call allocated.
        if let Ok(name) = unsafe { name.to_string() } {
            out.push(Asked {
                name,
                id: ItemId::of(&item),
                new_window,
            });
        }
        // SAFETY: the name was allocated with CoTaskMemAlloc for this caller and is not used
        // after this.
        unsafe { CoTaskMemFree(Some(name.0.cast_const().cast())) };
    }
    out
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        touch();
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = FolderOpen {
            selection: Mutex::new(None),
            new_window: AtomicBool::new(false),
        }
        .into();
        // SAFETY: riid and object come from COM as QueryInterface takes them.
        unsafe { unknown.query(riid, object) }.ok()
    }
    fn LockServer(&self, _: BOOL) -> windows::core::Result<()> {
        touch();
        Ok(())
    }
}

/// Registers the class for this process's life, from a thread of COM's multithreaded apartment
/// that stays for that long. Doesn't wait: the receiver says whether it worked.
pub(crate) fn serve() -> flume::Receiver<bool> {
    let (done_tx, done) = flume::bounded::<bool>(1);
    let _ = ensure_queue();
    if !crate::s2c_shell::try_claim_com_mta_server() {
        let _ = done_tx.send(true);
        return done;
    }
    crate::platform::spawn_thread("folder-com", move || {
        // SAFETY: first COM call on this thread, which stays in the MTA until the process ends.
        let joined = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if let Err(err) = joined.ok() {
            log::warn!("folder COM: cannot join the MTA: {err}");
            let _ = done_tx.send(false);
            return;
        }
        let factory: IClassFactory = Factory.into();
        // SAFETY: the factory lives as long as the registration (until the process ends).
        let registered = unsafe {
            CoRegisterClassObject(&CLSID, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
        };
        // Also register S2C Scheme B native DelegateExecute CLSID on the same factory.
        // SAFETY: the factory lives as long as the registration (until the process ends).
        let s2c_registered = unsafe {
            CoRegisterClassObject(
                &S2C_CLSID,
                &factory,
                CLSCTX_LOCAL_SERVER,
                REGCLS_MULTIPLEUSE,
            )
        };
        if let Err(ref err) = s2c_registered {
            log::warn!("folder COM: cannot register S2C native class: {err}");
        }
        if let Err(ref err) = registered {
            log::warn!("folder COM: cannot register Arke class: {err}");
        }
        if registered.is_ok() || s2c_registered.is_ok() {
            log::info!(
                "folder COM: class registered (arke={}, s2c={})",
                registered.is_ok(),
                s2c_registered.is_ok()
            );
            let _ = done_tx.send(true);
            if s2c_registered.is_ok() {
                crate::s2c_shell::user_folders::after_registration();
            }
            // Keeps the apartment, and with it the registration, alive.
            loop {
                std::thread::park();
            }
        }
        let _ = done_tx.send(false);
    });
    done
}

/// COM started this Arke (`-Embedding`) though another one is resident (it had not registered the
/// class yet, or an older Arke is running): passes each call on to it, then returns once nothing
/// called for a while.
pub(crate) fn forward_until_idle() {
    if !serve().recv().unwrap_or(false) {
        return;
    }
    touch();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let last = Duration::from_millis(LAST_CALL_MS.load(Ordering::Relaxed));
        if START.elapsed().saturating_sub(last) >= IDLE_EXIT {
            log::info!("folder COM: idle, the forwarding Arke exits");
            return;
        }
    }
}

/// Hands the folder `id` to File Explorer (by its name `target` if that can't be), unless it keeps
/// coming back to Arke through the folder verb (`open_request::hand_back`, #913): then it is left
/// alone, and that is logged once.
fn hand_to_explorer(target: &str, id: Option<ItemId>) {
    match crate::open_request::hand_back(target) {
        Repeat::Go => {
            if !id.is_some_and(ItemId::open) {
                log::info!("folder COM: handing {target} to File Explorer by name");
                crate::platform::windows::open_in_explorer(target);
            }
        }
        Repeat::Stop { first } => {
            if first {
                log::warn!("folder COM: {}", crate::open_request::stopped_text(target));
            }
        }
    }
}

/// Returns `true` for Control Panel / `ExplorerFrame.dll` `/factory` namespaces that must be
/// handed via PIDL to `HKLM\Software\Classes\Folder` (`CLSID_ExecuteFolder`), excluding legacy
/// Devices & Printers (`2227a280-...` / `a8a91a66-...`) which routes to `ms-settings:bluetooth`.
fn is_control_panel_explorer_target(target: &str) -> bool {
    let lower = target.trim().trim_matches('"').to_ascii_lowercase();
    if lower.contains("2227a280-3aea-1069-a2de-08002b30309d")
        || lower.contains("a8a91a66-3a7d-4424-8d24-04e180695c7a")
        || lower.contains("printersfolder")
    {
        return false;
    }
    lower.contains("26ee0668-a00a-44d7-9371-beb064c98683")
        || lower.contains("21ec2020-3aea-1069-a2dd-08002b30309d")
        || lower.contains("5399e694-6ce5-4d6c-8fce-1d8870fdcba0")
        || lower.contains("025a5937-a6be-4686-a844-36fe4bec8b6d")
        || lower.contains("5ea4f148-308c-46d7-98a9-49041b1dd468")
        || lower.contains("7007acc7-3202-11d1-aad2-00805fc1270e")
        || lower.contains("bd84b380-6554-11d0-a611-00aa0058a668")
        || lower.contains("f02c1a0d-be21-4350-88b0-7367fc96ef3c")
        || lower == "shell:controlpanelfolder"
        || lower == "shell:connectionsfolder"
        || lower == "shell:fonts"
}

/// Routes one folder from `Execute` like a folder argument (`lib.rs`) and hands it to the
/// resident Arke.
fn open(
    Asked {
        name,
        id,
        new_window,
    }: Asked,
) {
    let name = name.trim();
    let (path, page) = if name.is_empty() {
        // Empty target name from COM DelegateExecute (e.g. This PC / root folder verb):
        // open Arke's "此电脑" Home page directly and NEVER delegate to CLSID_ExecuteFolder!
        (None, Some(Page::Home))
    } else {
        match arke_core::takeover::route_argument(name) {
            Route::Explorer(target) if is_control_panel_explorer_target(&target) => {
                hand_to_explorer(&target, id);
                return;
            }
            Route::Explorer(target) => match crate::s2c_shell::resolve_virtual_target(&target) {
                crate::s2c_shell::VirtualRoute::Folder(dir) => (Some(dir), None),
                crate::s2c_shell::VirtualRoute::Handled => return,
                crate::s2c_shell::VirtualRoute::Failed => {
                    crate::s2c_shell::say_nothing_opens(&target);
                    return;
                }
            },
            Route::Arke(Target::Home)
                if !crate::settings::home_opens_arke()
                    && !crate::is_native_shell_exe()
                    && !s2c_machine_class_registered() =>
            {
                hand_to_explorer(name, None);
                return;
            }
            Route::Arke(Target::Home) => (None, Some(Page::Home)),
            Route::Arke(Target::RecycleBin) => (None, Some(Page::RecycleBin)),
            // A drive Arke handed to File Explorer (a blank disc it burns, #470) stays there only
            // when third-party File Explorer exists; in native S2C shell mode open cleanly in Arke.
            Route::Arke(Target::Folder(path))
                if !crate::is_native_shell_exe()
                    && !s2c_machine_class_registered()
                    && crate::platform::windows::takeover::handed_to_explorer(&path) =>
            {
                log::info!("folder COM: {name} is on a drive handed to Explorer, opening it there");
                crate::platform::windows::open_in_explorer(name);
                return;
            }
            Route::Arke(Target::Folder(path)) => (Some(path), None),
        }
    };
    // "Show in folder" looks the folder's window up next: the stand-in collects what it selects.
    // Nobody selects anything after "Open in new window".
    if let Some(folder) = path.clone().filter(|p| p.is_absolute() && !new_window) {
        let _ = crate::platform::windows::openinfolder::start_for(folder, id, |folder, items| {
            let count = items.len();
            let req = Request::Select {
                folder: folder.clone(),
                items: items.clone(),
            };
            let outcome = instance::send(&req, instance::OPEN_TIMEOUT);
            if outcome != SendOutcome::Delivered {
                crate::s2c_shell::dispatch_folder_com_select(folder, items);
            }
            log::info!("shell window: {count} selected items forwarded: {outcome:?}");
        });
    }
    if crate::s2c_shell::is_shell_owner() {
        crate::s2c_shell::dispatch_folder_com_open(path, page, new_window);
        return;
    }
    let request = Request::Open(OpenRequest {
        path: path.clone(),
        bench: None,
        bench_out: None,
        launched_unix_ms: crate::open_request::unix_ms_now(),
        page,
        new_window,
        from_handler: true,
    });
    match instance::send(&request, instance::OPEN_TIMEOUT) {
        SendOutcome::Delivered => {
            log::info!("folder COM: open handed over to live worker");
            return;
        }
        SendOutcome::NoServer => {
            crate::s2c_shell::dispatch_folder_com_open(path, page, new_window);
            return;
        }
        SendOutcome::Failed => {}
    }
    let deadline = Instant::now() + PIPE_WAIT;
    loop {
        touch();
        match instance::send(&request, instance::OPEN_TIMEOUT) {
            SendOutcome::NoServer if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            outcome => {
                if outcome != SendOutcome::Delivered {
                    crate::s2c_shell::dispatch_folder_com_open(path, page, new_window);
                }
                log::info!("folder COM: open handed over: {outcome:?}");
                return;
            }
        }
    }
}

/// Whether the shell would reach Arke through COM: runs `arke.exe --com-check` and waits for it
/// for a few seconds at most. Blocking; call from a background thread.
pub(crate) fn works() -> bool {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let started = Instant::now();
    let mut child = match std::process::Command::new(exe)
        .arg(CHECK_ARG)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            log::warn!("folder COM: cannot start the check: {err}");
            return false;
        }
    };
    let passed = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if started.elapsed() < CHECK_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                log::info!("folder COM: the check timed out (COM does not accept the class here)");
                break false;
            }
            Err(err) => {
                log::warn!("folder COM: cannot wait for the check: {err}");
                break false;
            }
        }
    };
    log::info!(
        "folder COM: check {} in {} ms",
        if passed { "passed" } else { "failed" },
        started.elapsed().as_millis()
    );
    passed
}

/// `arke.exe --com-check`: what the shell does, short of calling `Execute`.
pub(crate) fn check_cli() -> std::process::ExitCode {
    // Ignored: without COM the activation below fails, and the check says so.
    // SAFETY: first COM call of this short-lived process.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: plain activation; the object is released when dropped.
    let made: windows::core::Result<IExecuteCommand> =
        unsafe { CoCreateInstance(&CLSID, None, CLSCTX_LOCAL_SERVER) };
    let s2c_made: windows::core::Result<IExecuteCommand> = if made.is_ok() {
        made
    } else {
        // SAFETY: plain COM activation of S2C machine-wide DelegateExecute CLSID; released on drop.
        unsafe { CoCreateInstance(&S2C_CLSID, None, CLSCTX_LOCAL_SERVER) }
    };
    if s2c_made.is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

/// `-Embedding`: how COM starts a local server.
pub(crate) const fn is_embedding_arg(arg: &str) -> bool {
    arg.eq_ignore_ascii_case("-Embedding") || arg.eq_ignore_ascii_case("/Embedding")
}

/// [`CLSID`] as the registry spells it.
#[cfg(test)]
fn clsid_text() -> String {
    format!("{{{CLSID:?}}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_class_id_is_the_one_the_folder_verbs_name() {
        assert!(
            clsid_text().eq_ignore_ascii_case(arke_core::folder_handler::ARKE_CLSID),
            "{} vs {}",
            clsid_text(),
            arke_core::folder_handler::ARKE_CLSID
        );
    }

    /// The shell names the verb before `Execute`: only "Open in new window" asks for a window of
    /// its own (#1528).
    #[test]
    fn the_verb_says_whether_a_new_window_is_wanted() {
        use windows::core::{ComObject, w};
        let command = ComObject::new(FolderOpen {
            selection: Mutex::new(None),
            new_window: AtomicBool::new(false),
        });
        let shell: IInitializeCommand = command.to_interface();
        for (verb, want) in [
            (w!("opennewwindow"), true),
            (w!("open"), false),
            (w!("OpenNewWindow"), true),
            (w!("explore"), false),
        ] {
            // SAFETY: a NUL-terminated literal, and an object of this test's own.
            unsafe { shell.Initialize(verb, None) }.unwrap();
            assert_eq!(command.new_window.load(Ordering::Relaxed), want);
        }
    }

    #[test]
    fn com_starts_a_server_with_either_embedding_flag() {
        assert!(is_embedding_arg("-Embedding"));
        assert!(is_embedding_arg("/Embedding"));
        assert!(is_embedding_arg("-embedding"));
        assert!(!is_embedding_arg("--embedding"));
    }

    #[test]
    fn ensure_queue_is_always_live_before_serve() {
        let q = ensure_queue();
        assert!(!q.is_disconnected());
        assert!(QUEUE.get().is_some());
    }
}
