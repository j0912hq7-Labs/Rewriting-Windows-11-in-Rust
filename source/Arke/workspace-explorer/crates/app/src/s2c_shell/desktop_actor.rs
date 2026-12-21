//! Read-only checks for a full interactive administrator token supplied by Windows.
//! No token is requested from another security context. Only the installed
//! owner of this actual desktop can opt into the same-logon path.
mod policy;
use super::{desktop, ffi, foreground, installation, managed_shortcut::local_file,
    startup_gate, window_cycle::Window};
use policy::{Facts, Principal};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Win32::Foundation::{ERROR_NO_TOKEN,HANDLE};
use windows::Win32::Security::{
    GetTokenInformation, IsWellKnownSid, TokenElevation, TokenElevationType, TokenIntegrityLevel,
    TokenIsAppContainer, TokenIsRestricted, TokenOwner, TokenSessionId, TokenStatistics, TokenUIAccess,
    TokenUser, TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_MANDATORY_LABEL, TOKEN_OWNER, TOKEN_QUERY,
    TOKEN_STATISTICS, TOKEN_USER, WinBuiltinAdministratorsSid, WinHighLabelSid,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, OpenProcess, OpenProcessToken, OpenThreadToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::GetUserProfileDirectoryW;
use windows::core::{Owned,PWSTR};

struct Owner {
    principal: Principal,
    desktop: Window,
    profile: PathBuf,
}

static OWNER: OnceLock<Owner> = OnceLock::new();

fn direct_thread() -> bool {
    let mut handle = HANDLE::default();
    // SAFETY: TOKEN_QUERY only. Any impersonation or any failure except
    // ERROR_NO_TOKEN prevents privileged shell actions on this thread.
    match unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &raw mut handle) } {
        Ok(()) => {
            // SAFETY: only the successful call transferred a real handle.
            drop(unsafe { Owned::new(handle) });
            false
        }
        Err(e) => e.code() == ERROR_NO_TOKEN.to_hresult(),
    }
}

fn query(process: HANDLE) -> Option<Owned<HANDLE>> {
    let mut handle = HANDLE::default();
    // SAFETY: request query-only access to this live process token.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut handle) }.ok()?;
    // SAFETY: the successful call transferred an owned kernel handle.
    Some(unsafe { Owned::new(handle) })
}

fn principal(token: HANDLE) -> Option<Principal> {
    macro_rules! field {
        ($class:ident,$ty:ty) => {{
            let mut item = <$ty>::default();
            let mut used = 0;
            let bytes = size_of::<$ty>() as u32;
            // SAFETY: the SDK output type and exact buffer length match this class.
            unsafe {
                GetTokenInformation(token, $class, Some((&raw mut item).cast()), bytes, &raw mut used)
            }.ok()?;
            if used != bytes { return None; }
            item
        }};
    }
    macro_rules! sid {
        ($class:ident,$ty:ty,$field:expr,$read:expr) => {{
            let mut bytes = [0usize; 64];
            let mut used = 0;
            // SAFETY: the output is pointer-aligned and all SID use stays inside this block.
            unsafe {
                GetTokenInformation(token, $class, Some(bytes.as_mut_ptr().cast()),
                    size_of_val(&bytes) as u32, &raw mut used)
            }.ok()?;
            if (used as usize) < size_of::<$ty>() + 8 || used as usize > size_of_val(&bytes) {
                return None;
            }
            // SAFETY: the successful result contains the SDK header and inline SID.
            let data = unsafe { &*bytes.as_ptr().cast::<$ty>() };
            let value = ($field)(data);
            let offset = (value.0 as usize).checked_sub(bytes.as_ptr() as usize)?;
            if offset < size_of::<$ty>() || offset.checked_add(8)? > used as usize {
                return None;
            }
            // SAFETY: the SID header fits in the buffer above. The count limits its tail.
            let n = unsafe { *bytes.as_ptr().cast::<u8>().add(offset + 1) };
            if n > 15 || offset + 8 + 4 * usize::from(n) > used as usize { return None; }
            ($read)(value)
        }};
    }
    let high = sid!(TokenIntegrityLevel, TOKEN_MANDATORY_LABEL,
                    |l: &TOKEN_MANDATORY_LABEL| l.Label.Sid,
                    |p| {
                        // SAFETY: the aligned, bounded SID is valid for this call.
                        unsafe { IsWellKnownSid(p, WinHighLabelSid) }.as_bool()
                    });
    let stats = field!(TokenStatistics,TOKEN_STATISTICS);
    let fields = Facts {
        elevated: field!(TokenElevation, TOKEN_ELEVATION).TokenIsElevated,
        elevation_type: field!(TokenElevationType,TOKEN_ELEVATION_TYPE).0,
        high,
        primary: stats.TokenType.0 == 1,
        ui_access: field!(TokenUIAccess,u32),
        app_container: field!(TokenIsAppContainer,u32),
        restricted: field!(TokenIsRestricted,u32),
        session: field!(TokenSessionId,u32),
        auth: (u64::from(stats.AuthenticationId.HighPart as u32) << 32)
            | u64::from(stats.AuthenticationId.LowPart),
    };
    if !fields.complete() { return None; }
    let user = sid!(TokenUser, TOKEN_USER, |t: &TOKEN_USER| t.User.Sid,
                    |p| local_file::sid_text(p).ok())?;
    let owner = sid!(TokenOwner, TOKEN_OWNER, |t: &TOKEN_OWNER| t.Owner,
                     |p| local_file::sid_text(p).ok())?;
    Principal::new(fields,user,owner)
}

fn current_token() -> Option<Owned<HANDLE>> {
    if !direct_thread() { return None; }
    // SAFETY: the borrowed pseudo-handle is valid for this process.
    query(unsafe { GetCurrentProcess() })
}

fn desktop_identity() -> Option<Window> {
    if !installation::native_desktop() || !super::is_shell_owner() || super::is_quitting()
        || !startup_gate::desktop()
    {
        return None;
    }
    let window = foreground::window(desktop::desktop_hwnd())?;
    (window.pid == std::process::id()).then_some(window)
}

fn discover() -> Option<Owner> {
    let token = current_token()?;
    let principal = principal(*token)?;
    let desktop = desktop_identity()?;
    if !startup_gate::ready("administrator desktop")
        || !startup_gate::member(WinBuiltinAdministratorsSid)
    {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: query the system profile of this exact token, never USERPROFILE or HKCU.
    unsafe { GetUserProfileDirectoryW(*token, Some(PWSTR(path.as_mut_ptr())), &raw mut len) }.ok()?;
    if len <= 1 || len as usize > path.len() {
        return None;
    }
    let end = path.iter().position(|&c|c==0)?;
    if end == 0 || end > len as usize { return None; }
    let profile = PathBuf::from(String::from_utf16(&path[..end]).ok()?);
    if !policy::profile_root(&profile) { return None; }
    Some(Owner {principal, desktop, profile})
}

pub(super) fn initialize() {
    if ffi::current_process_elevation() == Some(true) {
        let bound = discover().is_some_and(|owner| OWNER.set(owner).is_ok());
        log::info!("s2c-shell: OS administrator interactive owner verified={bound}");
    }
}

fn verified() -> Option<&'static Owner> {
    let owner = OWNER.get()?;
    if desktop_identity()? != owner.desktop || principal(*current_token()?)? != owner.principal {
        return None;
    }
    Some(owner)
}

/// Check the existing standard path first. Unknown token state is never an approval.
pub(super) fn eligible() -> bool {
    match ffi::current_process_elevation() {
        Some(false) => true,
        Some(true) => verified().is_some(),
        None => false,
    }
}

pub(super) fn high_peer(window: Window) -> bool {
    let Some(owner) = verified() else { return false };
    let hwnd = window.hwnd as ffi::HWND;
    if foreground::window(hwnd) != Some(window) { return false; }
    if window.pid == std::process::id() { return true; }
    // SAFETY: the only process permission used is limited read-only query.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, window.pid) })
    else { return false };
    // SAFETY: OpenProcess returned an owned kernel handle.
    let process = unsafe { Owned::new(process) };
    let other = query(*process).and_then(|t| principal(*t));
    other.as_ref() == Some(&owner.principal) && foreground::window(hwnd) == Some(window)
}

pub(super) fn accepts(window: Window) -> bool {
    match ffi::current_process_elevation() {
        Some(false) => true,
        Some(true) => high_peer(window),
        None => false,
    }
}

pub(super) fn destination(hwnd: ffi::HWND) -> bool {
    match ffi::current_process_elevation() {
        Some(false) => true,
        Some(true) => foreground::window(hwnd).is_some_and(high_peer),
        None => false,
    }
}

/// Only an item in the OS-bound private desktop, held by the caller with
/// READ_CONTROL, no reparse traversal, no delete sharing and no replacement.
pub(super) fn private_item(parent: &Path, directory: &File, file: &File) -> bool {
    let Some(owner) = verified() else { return false };
    policy::private_desktop(&owner.profile, parent)
        && [directory, file].into_iter().all(|f| local_file::owner(f)
            .is_ok_and(|sid| owner.principal.owns(&sid)))
}

pub(super) fn local_folder() -> Option<PathBuf> {
    Some(verified()?.profile.join(r"AppData\Local"))
}

pub(super) fn profile_owner(file: &File) -> bool {
    verified().is_some_and(|owner|local_file::owner(file)
        .is_ok_and(|sid| owner.principal.owns(&sid)))
}
