//! Restrict custom Start handling to verified foregrounds in this logon
//! session. Fail open to Windows on uncertainty. Never hold process or
//! token handles across messages, and never inspect application input.
use super::super::{ffi, foreground, window_cycle::Window};
use std::mem::size_of;
use windows::Win32::Foundation::{HANDLE, LUID};
use windows::Win32::Security::{
    GetTokenInformation, IsWellKnownSid, TOKEN_ELEVATION, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    TOKEN_STATISTICS, TokenElevation, TokenIntegrityLevel, TokenIsAppContainer, TokenSessionId,
    TokenStatistics, TokenUIAccess, TokenUser, TOKEN_USER, WinHighLabelSid, WinLowLabelSid,
    WinMediumLabelSid,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, SPI_GETFILTERKEYS, SPI_GETSCREENREADER,
    SPI_GETSTICKYKEYS,
};
use windows::core::Owned;

#[derive(PartialEq)]
struct Logon {
    user: Option<String>,
    session: u32,
    id: LUID,
}

fn is_standard(session: u32, elevated: u32, ui_access: u32, medium: bool) -> bool {
    session != 0 && elevated == 0 && ui_access == 0 && medium
}
fn ordinary(process: HANDLE) -> Option<Logon> {
    identity(process, InputOwner::Ordinary)
}

#[derive(Clone, Copy, PartialEq)]
enum InputOwner {
    Ordinary,
    VerifiedDesktop,
    AdministratorSearch,
    CloakedSearch,
}

fn identity(process: HANDLE, expected: InputOwner) -> Option<Logon> {
    let mut handle = HANDLE::default();
    // SAFETY: read-only attributes of a live process. No token duplication,
    // impersonation or privilege changes.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut handle) }.ok()?;
    // SAFETY: a successful OpenProcessToken transferred a handle to us.
    let token = unsafe { Owned::new(handle) };
    // Only use the fixed-size SDK structures that match these classes.
    macro_rules! field {
        ($class:ident,$ty:ty) => {{
            let mut item = <$ty>::default();
            let mut used = 0;
            let len = size_of::<$ty>() as u32;
            // SAFETY: the buffer is aligned and sized for the named class.
            unsafe {
                GetTokenInformation(
                    *token,
                    $class,
                    Some((&raw mut item).cast()),
                    len,
                    &raw mut used,
                )
            }
            .ok()?;
            if used != len {
                return None;
            }
            item
        }};
    }
    let elevated = field!(TokenElevation, TOKEN_ELEVATION).TokenIsElevated;
    let ui_access = field!(TokenUIAccess, u32);
    let session = field!(TokenSessionId, u32);
    // Keep the mandatory-label SID inside the original, aligned output
    // buffer until after IsWellKnownSid. Do not retain the SID.
    #[repr(C)]
    struct Label {
        header: TOKEN_MANDATORY_LABEL,
        sid: [u8; 68],
    }
    let mut data = Label {
        header: TOKEN_MANDATORY_LABEL::default(),
        sid: [0; 68],
    };
    let mut used = 0;
    // SAFETY: the struct provides the label and SECURITY_MAX_SID_SIZE bytes.
    unsafe {
        GetTokenInformation(
            *token,
            TokenIntegrityLevel,
            Some((&raw mut data).cast()),
            size_of::<Label>() as u32,
            &raw mut used,
        )
    }
    .ok()?;
    let sid = data.header.Label.Sid;
    if (used as usize) < size_of::<TOKEN_MANDATORY_LABEL>() + 12 || sid.0.is_null() {
        return None;
    }
    let level = match expected {
        InputOwner::Ordinary => WinMediumLabelSid,
        InputOwner::VerifiedDesktop => WinHighLabelSid,
        InputOwner::CloakedSearch | InputOwner::AdministratorSearch => {
            if field!(TokenIsAppContainer, u32) != 1 {
                return None;
            }
            WinLowLabelSid
        }
    };
    // SAFETY: the successful read supplied a SID into the still-live data.
    let correct_level = unsafe { IsWellKnownSid(sid, level) }.as_bool();
    if matches!(expected, InputOwner::Ordinary | InputOwner::CloakedSearch) {
        if !is_standard(session, elevated, ui_access, correct_level) {
            return None;
        }
        return Some(Logon {
            user: None,
            session,
            id: field!(TokenStatistics, TOKEN_STATISTICS).AuthenticationId,
        });
    }
    let stats = field!(TokenStatistics, TOKEN_STATISTICS);
    let id = stats.AuthenticationId;
    let permitted = if expected == InputOwner::VerifiedDesktop {
        // SAFETY: compare the borrowed pseudo-handle, never an arbitrary high peer.
        let this_process = unsafe { GetCurrentProcess() };
        process == this_process
            && elevated == 1
            && correct_level
            && ui_access == 0
            && session != 0
            && field!(TokenIsAppContainer, u32) == 0
            && super::super::desktop_actor::eligible()
    } else {
        // The measured unsplit Administrator session reports elevation on
        // both primary tokens. The packaged target still has Low integrity.
        expected == InputOwner::AdministratorSearch
            && elevated == 1
            && correct_level
            && ui_access == 0
            && session != 0
    };
    if !permitted || stats.TokenType.0 != 1 || (id.HighPart == 0 && id.LowPart == 0) {
        return None;
    }

    // Compare the actual user SID as well as the logon and session. Never
    // compare the default owner, which can be the Administrators group.
    let mut storage = [0usize; 64];
    // SAFETY: storage is pointer aligned, lives until conversion, and the
    // byte length passed to Windows is the actual size of this buffer.
    unsafe {
        GetTokenInformation(
            *token, TokenUser, Some(storage.as_mut_ptr().cast()),
            size_of_val(&storage) as u32, &raw mut used,
        )
    }.ok()?;
    let used = used as usize;
    if used < size_of::<TOKEN_USER>() + 8 || used > size_of_val(&storage) {
        return None;
    }
    // SAFETY: the aligned and complete TOKEN_USER is inside storage.
    let sid = unsafe { (*storage.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let offset = (sid.0 as usize).checked_sub(storage.as_ptr() as usize)?;
    if offset < size_of::<TOKEN_USER>() || offset.checked_add(8)? > used {
        return None;
    }
    // SAFETY: the eight-byte SID header has been bounds checked.
    let count = unsafe { *storage.as_ptr().cast::<u8>().add(offset + 1) };
    if count > 15 || offset + 8 + 4 * usize::from(count) > used {
        return None;
    }
    let user = super::super::managed_shortcut::local_file::sid_text(sid).ok()?;
    Some(Logon { user: Some(user), session, id })
}

pub(super) fn standard_input() -> bool {
    let mut reader = 0i32;
    // SAFETY: SPI_GETSCREENREADER returns a BOOL and ignores uiParam.
    if unsafe { ffi::SystemParametersInfoW(SPI_GETSCREENREADER.0, 0, (&raw mut reader).cast(), 0) }
        == 0
        || reader != 0
    {
        return false;
    }
    fn enabled<const N: usize>(setting: u32) -> Option<bool> {
        // STICKYKEYS and FILTERKEYS are arrays of two and six DWORDs.
        // Their first members are cbSize and dwFlags. Bit 0 is the ON bit.
        let mut data = [0u32; N];
        data[0] = size_of::<[u32; N]>() as u32;
        // SAFETY: each caller supplies the exact DWORD count for its SPI query.
        (unsafe { ffi::SystemParametersInfoW(setting, data[0], data.as_mut_ptr().cast(), 0) } != 0)
            .then_some(data[1] & 1 != 0)
    }
    enabled::<2>(SPI_GETSTICKYKEYS.0) == Some(false)
        && enabled::<6>(SPI_GETFILTERKEYS.0) == Some(false)
}

pub(super) fn physical(flags: u32) -> bool {
    flags & (LLKHF_INJECTED.0 | LLKHF_LOWER_IL_INJECTED.0) == 0
}

pub(super) fn current() -> Option<Window> {
    let window = foreground::window(foreground::current())?;
    ordinary_window(window)?;
    (foreground::window(foreground::current()) == Some(window)).then_some(window)
}

pub(super) fn ordinary_window(window: Window) -> Option<Window> {
    if !standard_input() {
        return None;
    }
    // Keep the existing medium-integrity path unchanged. A full Windows
    // desktop may only hand off from another verified high-integrity peer.
    if ffi::current_process_elevation()? {
        return super::super::desktop_actor::high_peer(window).then_some(window);
    }
    // SAFETY: the pseudo-handle is borrowed and valid for this application.
    let owner = ordinary(unsafe { GetCurrentProcess() })?;
    if window.pid != std::process::id() {
        // SAFETY: limited query only. Access denial retains the system path.
        let handle = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, window.pid)
        }.ok()?;
        // SAFETY: OpenProcess returned ownership on success.
        let process = unsafe { Owned::new(handle) };
        if ordinary(*process) != Some(owner) {
            return None;
        }
    }
    (foreground::window(window.hwnd as ffi::HWND) == Some(window)).then_some(window)
}

#[link(name = "kernel32")]
// SAFETY: the process handle, in/out UTF-16 length, buffer and LONG result
// match the Windows package identity query.
unsafe extern "system" {
    fn GetPackageFamilyName(process: ffi::HANDLE, length: *mut u32, family: *mut u16) -> i32;
}

fn inbox_family(process: HANDLE) -> bool {
    let mut family = [0u16; 128];
    let mut len = family.len() as u32;
    // SAFETY: live query-only process handle, length is in writable UTF-16 units.
    let rc = unsafe { GetPackageFamilyName(process.0, &raw mut len, family.as_mut_ptr()) };
    rc == 0 && len > 1 && (len as usize) <= family.len()
        && ffi::from_wide_nul(&family) == "MicrosoftWindows.Client.CBS_cw5n1h2txyewy"
}

/// Only observe a cloaked inbox Search surface. Never activate or message it.
pub(super) fn cloaked_search(window: Window) -> Option<Window> {
    let hwnd = window.hwnd as ffi::HWND;
    if !standard_input()
        || !ffi::is_window_cloaked(hwnd)
        || !foreground::class(hwnd, "Windows.UI.Core.CoreWindow")
    {
        return None;
    }
    let elevated = ffi::current_process_elevation()?;
    let owner = if elevated {
        if foreground::window(foreground::current()) != Some(window)
            || !super::super::startup_gate::search_desktop(window.tid)
        {
            return None;
        }
        InputOwner::VerifiedDesktop
    } else {
        InputOwner::Ordinary
    };
    // SAFETY: borrowed current-process handle, used only for a token query.
    let caller = identity(unsafe { GetCurrentProcess() }, owner)?;
    // SAFETY: only the limited process query right is requested.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, window.pid) }.ok()?;
    // SAFETY: OpenProcess transferred a valid handle on success.
    let process = unsafe { Owned::new(raw) };
    let broker = if elevated {
        InputOwner::AdministratorSearch
    } else {
        InputOwner::CloakedSearch
    };
    if identity(*process, broker)? != caller || (elevated && !inbox_family(*process)) {
        return None;
    }
    let mut path = [0u16; 512];
    let mut length = path.len() as u32;
    // SAFETY: path is writable for length characters. The handle remains owned.
    if unsafe { ffi::QueryFullProcessImageNameW(process.0, 0, path.as_mut_ptr(), &mut length) } == 0
    {
        return None;
    }
    let actual = String::from_utf16(path.get(..length as usize)?).ok()?;
    let root = super::super::installation::installed_shell().ok()?;
    let expected = root
        .parent()?
        .join(r"SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe");
    (expected
        .as_os_str()
        .eq_ignore_ascii_case(std::ffi::OsStr::new(&actual))
        && foreground::window(hwnd) == Some(window)
        && ffi::is_window_cloaked(hwnd)
        && (!elevated
            || (super::super::startup_gate::search_desktop(window.tid)
                && foreground::class(hwnd, "Windows.UI.Core.CoreWindow")
                && foreground::window(foreground::current()) == Some(window))))
    .then_some(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defer_on_noninteractive_elevated_or_accessibility_processes() {
        for mask in 0..16u32 {
            assert_eq!(
                is_standard(mask & 1, mask & 2, mask & 4, mask & 8 == 8),
                mask == 9
            );
        }
    }
    #[test]
    fn search_handoff_requires_the_same_actual_user_session_and_authentication_id() {
        let logon = |user: &str, session: u32, auth: u32| Logon {
            user: Some(user.to_owned()),
            session,
            id: LUID { LowPart: auth, HighPart: 0 },
        };
        let shell = logon("S-1-5-21-1-2-3-500", 2, 77);
        assert!(shell == logon("S-1-5-21-1-2-3-500", 2, 77));
        assert!(shell != logon("S-1-5-21-1-2-3-501", 2, 77));
        assert!(shell != logon("S-1-5-21-1-2-3-500", 3, 77));
        assert!(shell != logon("S-1-5-21-1-2-3-500", 2, 78));
    }
    #[test]
    fn synthesized_and_accessibility_input_remains_with_windows() {
        for flags in [0, 1, 0x80, 0x81] {
            assert!(physical(flags));
            for mask in [2, 16, 18] {
                assert!(!physical(flags | mask));
            }
        }
    }
}
