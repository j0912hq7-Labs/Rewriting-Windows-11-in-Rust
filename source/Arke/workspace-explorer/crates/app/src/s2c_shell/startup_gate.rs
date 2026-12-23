//! User startup is independent of signalling ShellReady. A desktop can be
//! created during deployment for the OOBE account. In that case never claim
//! the user startup marker, run autoruns, display consent, or consume RunOnce.
use super::ffi::{self, HKEY_LOCAL_MACHINE, reg_read_dword, reg_read_string};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Security::{
    CheckTokenMembership, CreateWellKnownSid, PSID, SECURITY_MAX_SID_SIZE, WinInteractiveSid,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::core::BOOL;

const SETUP: &str = r"SYSTEM\Setup";
const IMAGE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Setup\State";
const RESEAL: [&str; 4] = [
    "IMAGE_STATE_GENERALIZE_RESEAL_TO_AUDIT",
    "IMAGE_STATE_GENERALIZE_RESEAL_TO_OOBE",
    "IMAGE_STATE_SPECIALIZE_RESEAL_TO_AUDIT",
    "IMAGE_STATE_SPECIALIZE_RESEAL_TO_OOBE",
];

#[derive(Default, Debug)]
struct Status {
    session: u32,
    interactive: bool,
    default_desktop: bool,
    setup_user: bool,
    oobe: Option<u32>,
    setup: Option<u32>,
    audit: Option<u32>,
    setup_type: Option<u32>,
    phase: Option<u32>,
    complete: Option<bool>,
    image: Option<String>,
}

impl Status {
    fn defer_reason(&self) -> Option<&'static str> {
        if self.session == 0 || !self.interactive || !self.default_desktop {
            return Some("not an interactive user desktop");
        }
        if self.oobe.is_some_and(|v| v != 0) {
            return Some("OOBEInProgress");
        }
        if self.setup.is_some_and(|v| v != 0) {
            return Some("SystemSetupInProgress");
        }
        if self.audit.is_some_and(|v| v != 0) {
            return Some("AuditInProgress");
        }
        if self.complete == Some(false) {
            return Some("OOBEComplete reports pending");
        }
        let image = self.image.as_deref().unwrap_or_default().trim();
        let ready = image.eq_ignore_ascii_case("IMAGE_STATE_COMPLETE");
        let resealed = RESEAL.iter().any(|state| image.eq_ignore_ascii_case(state));
        // OOBE can finish recording its image state before the temporary
        // defaultuser0 shell has been replaced by the real user's session.
        if self.setup_user {
            return Some("temporary setup account");
        }
        // ImageState can describe a future pass. Do not suppress a normal
        // user after servicing solely because that value is stale or absent.
        if self.complete == Some(true) || ready {
            return None;
        }
        if resealed {
            return Some("image awaiting OOBE or audit");
        }
        if self.setup_type.is_some_and(|v| v != 0) && self.phase.is_some_and(|v| v != 0) {
            return Some("setup phase active without an OOBE result");
        }
        if self.oobe != Some(0) && self.setup != Some(0) {
            return Some("setup readiness unknown");
        }
        None
    }

    /// Start must not open over the pages of setup. Audit mode counts as setup for user
    /// programs, but its administrator works on the desktop and gets the menu.
    fn blocks_start(&self) -> Option<&'static str> {
        let desktop = self.session != 0 && self.interactive && self.default_desktop;
        let audit = self.audit.is_some_and(|v| v != 0);
        if desktop && audit && !self.setup_user {
            return None;
        }
        self.defer_reason()
    }
}

#[link(name = "user32")]
// SAFETY: these signatures match the Windows user-object APIs. Borrowed
// thread desktops are never closed, an opened one is.
unsafe extern "system" {
    fn GetThreadDesktop(tid: u32) -> *mut c_void;
    fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> *mut c_void;
    fn CloseDesktop(desktop: *mut c_void) -> i32;
    fn GetUserObjectInformationW(
        object: *mut c_void,
        index: i32,
        buffer: *mut c_void,
        size: u32,
        needed: *mut u32,
    ) -> i32;
}

fn named_default(window: *mut c_void) -> bool {
    const UOI_NAME: i32 = 2;
    let mut name = [0u16; 64];
    let mut needed = 0;
    // SAFETY: this is a live desktop handle or null, and the byte count
    // describes the complete writable UTF-16 buffer.
    unsafe {
        !window.is_null()
            && GetUserObjectInformationW(
                window,
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
                &raw mut needed,
            ) != 0
            && ffi::from_wide_nul(&name).eq_ignore_ascii_case("Default")
    }
}

pub(super) fn desktop() -> bool {
    // SAFETY: read our thread's borrowed handle. Never switch desktops.
    named_default(unsafe { GetThreadDesktop(ffi::GetCurrentThreadId()) })
}

/// Whether the user looks at the ordinary desktop. The lock screen and a screen saver have one of
/// their own, which may not be opened at all.
pub(super) fn in_use() -> bool {
    const DESKTOP_READOBJECTS: u32 = 1;
    // SAFETY: a handle for the name only, closed below.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        let ordinary = named_default(desktop);
        if !desktop.is_null() {
            CloseDesktop(desktop);
        }
        ordinary
    }
}

fn interactive() -> bool {
    member(WinInteractiveSid)
}

pub(super) fn member(kind: windows::Win32::Security::WELL_KNOWN_SID_TYPE) -> bool {
    let mut storage = [0_u32; (SECURITY_MAX_SID_SIZE as usize).div_ceil(4)];
    let mut bytes = size_of_val(&storage) as u32;
    let sid = PSID(storage.as_mut_ptr().cast());
    let mut member = BOOL::default();
    // SAFETY: storage is DWORD-aligned and large enough for a well-known SID.
    // Use the current effective token only. Remote interactive users also
    // receive INTERACTIVE, whereas service, batch, and network tokens do not.
    unsafe {
        CreateWellKnownSid(kind, None, Some(sid), &raw mut bytes).is_ok()
            && CheckTokenMembership(None, sid, &raw mut member).is_ok()
            && member.as_bool()
    }
}

fn completed() -> Option<bool> {
    type OobeComplete = unsafe extern "system" fn(*mut i32) -> i32;
    // SAFETY: kernel32 is already loaded for the lifetime of the process. A
    // missing API in a reduced image is different from OOBE still running.
    unsafe {
        let library = ffi::GetModuleHandleW(ffi::wide("kernel32.dll").as_ptr());
        if library.is_null() {
            return None;
        }
        let export = ffi::GetProcAddress(library, c"OOBEComplete".as_ptr());
        if export.is_null() {
            return None;
        }
        let query: OobeComplete = std::mem::transmute(export);
        let mut answer = 0;
        (query(&raw mut answer) != 0).then_some(answer != 0)
    }
}

fn current() -> Status {
    let mut session = 0;
    // SAFETY: read only our own numeric session ID into a valid stack buffer.
    if unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session) }.is_err() {
        session = 0;
    }
    let flag = |name| reg_read_dword(HKEY_LOCAL_MACHINE, SETUP, name);
    Status {
        session,
        interactive: interactive(),
        default_desktop: desktop(),
        setup_user: ffi::current_username().eq_ignore_ascii_case("defaultuser0"),
        oobe: flag("OOBEInProgress"),
        setup: flag("SystemSetupInProgress"),
        audit: flag("AuditInProgress"),
        setup_type: flag("SetupType"),
        phase: flag("SetupPhase"),
        complete: completed(),
        image: reg_read_string(HKEY_LOCAL_MACHINE, IMAGE, "ImageState"),
    }
}

/// A native shell can start just before OOBEComplete changes to true.
/// Observe that transition only. This never establishes an identity itself.
pub(super) struct PendingOwner {
    since: std::time::Instant,
    next: std::time::Duration,
}

impl PendingOwner {
    pub(super) fn before_check() -> Option<Self> {
        (ffi::current_process_elevation() == Some(true) && completed() == Some(false)).then(|| Self {
            since: std::time::Instant::now(),
            next: std::time::Duration::from_secs(2),
        })
    }

    pub(super) fn take_ready(slot: &mut Option<Self>) -> bool {
        let Some(wait) = slot else { return false };
        let age = wait.since.elapsed();
        if age >= std::time::Duration::from_secs(180) {
            *slot = None;
            log::info!("s2c-shell: OOBE owner check expired");
            return false;
        }
        if age < wait.next {
            return false;
        }
        wait.next = age + std::time::Duration::from_secs(2);
        if completed() != Some(true) {
            return false;
        }
        *slot = None;
        true
    }
}

pub(super) fn ready(stage: &str) -> bool {
    let state = current();
    if let Some(reason) = state.defer_reason() {
        log::info!("s2c-startup: deferred {stage}, reason={reason}, {state:?}");
        return false;
    }
    if stage == "logon" {
        log::info!("s2c-startup: user desktop ready, {state:?}");
    }
    true
}

/// Whether the Windows key may open Start. Setup never comes back in a running shell, so the
/// first yes is final and later presses cost nothing.
pub(super) fn start_allowed() -> bool {
    static ALLOWED: AtomicBool = AtomicBool::new(false);
    if ALLOWED.load(Ordering::Relaxed) {
        return true;
    }
    let state = current();
    if let Some(reason) = state.blocks_start() {
        log::info!("s2c-start: closed during setup, reason={reason}, {state:?}");
        return false;
    }
    ALLOWED.store(true, Ordering::Relaxed);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> Status {
        Status {
            session: 2,
            interactive: true,
            default_desktop: true,
            oobe: Some(0),
            setup: Some(0),
            complete: Some(true),
            image: Some("IMAGE_STATE_COMPLETE".into()),
            ..Status::default()
        }
    }

    #[test]
    fn setup_and_non_interactive_desktops_never_dispatch_autoruns() {
        for blocked in [
            Status {
                setup_user: true,
                ..user()
            },
            Status {
                oobe: Some(1),
                ..user()
            },
            Status {
                setup: Some(1),
                ..user()
            },
            Status {
                audit: Some(1),
                ..user()
            },
            Status {
                complete: Some(false),
                ..user()
            },
            Status {
                session: 0,
                ..user()
            },
            Status {
                interactive: false,
                ..user()
            },
            Status {
                default_desktop: false,
                ..user()
            },
            Status {
                complete: None,
                image: None,
                setup_user: true,
                ..user()
            },
            Status {
                complete: None,
                image: None,
                phase: Some(4),
                setup_type: Some(2),
                ..user()
            },
            Status {
                complete: None,
                image: None,
                oobe: None,
                setup: None,
                ..user()
            },
        ] {
            assert!(blocked.defer_reason().is_some(), "{blocked:?}");
        }
        for state in RESEAL {
            let pending = Status {
                complete: None,
                image: Some(state.into()),
                ..user()
            };
            assert!(pending.defer_reason().is_some());
        }
    }

    #[test]
    fn the_windows_key_waits_for_setup_but_not_for_audit_mode() {
        let audit = || Status {
            audit: Some(1),
            complete: Some(false),
            image: Some(RESEAL[0].into()),
            ..user()
        };
        for open in [user(), audit()] {
            assert_eq!(open.blocks_start(), None, "{open:?}");
        }
        for blocked in [
            Status {
                setup_user: true,
                ..audit()
            },
            Status {
                default_desktop: false,
                ..audit()
            },
            Status {
                session: 0,
                ..audit()
            },
            Status {
                interactive: false,
                ..audit()
            },
            Status {
                setup_user: true,
                ..user()
            },
            Status {
                oobe: Some(1),
                complete: Some(false),
                ..user()
            },
            Status {
                setup: Some(1),
                ..user()
            },
        ] {
            assert!(blocked.blocks_start().is_some(), "{blocked:?}");
        }
    }

    #[test]
    fn existing_users_and_update_restarts_are_not_blocked_by_image_state_alone() {
        for state in [
            user(),
            Status {
                session: 9,
                phase: Some(4),
                image: None,
                ..user()
            },
            Status {
                image: Some("IMAGE_STATE_UNDEPLOYABLE".into()),
                ..user()
            },
            Status {
                complete: None,
                image: None,
                ..user()
            },
            Status {
                complete: None,
                setup_type: Some(2),
                ..user()
            },
            Status {
                complete: None,
                image: Some("IMAGE_STATE_UNDEPLOYABLE".into()),
                ..user()
            },
        ] {
            assert_eq!(state.defer_reason(), None, "{state:?}");
        }
    }

    #[test]
    fn read_only_session_probe() {
        let status = current();
        println!(
            "read only token, desktop and deployment facts {status:?}, reason={:?}",
            status.defer_reason()
        );
        if status.defer_reason().is_none() {
            assert_ne!(status.session, 0);
            assert!(status.default_desktop && status.interactive);
            assert_ne!(status.complete, Some(false));
        }
    }
}
