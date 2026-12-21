//! The system owns notifications. This tray registers a single ordinary
//! shortcut if it is free. The K image binds ms-actioncenter to
//! Microsoft.Windows.ShellExperienceHost. No notification content is read.
use super::super::{ffi, installation, is_quitting, is_shell_owner, taskbar_pins};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const COMMAND: usize = 0x53d5;
const LETTER: u32 = b'N' as u32;
const FLAGS: u32 = ffi::MOD_WIN | ffi::MOD_NOREPEAT;
const URI: &str = "ms-actioncenter:";
const INBOX_APP: &str = "Microsoft.Windows.ShellExperienceHost_cw5n1h2txyewy!App";

#[derive(Clone, Copy, Default)]
struct Registration(Option<usize>);

impl Registration {
    fn acquire(&mut self, hwnd: usize, register: impl FnOnce(i32, u32, u32) -> bool) {
        if self.0.is_none() && hwnd != 0 && register(COMMAND as i32, FLAGS, LETTER) {
            self.0 = Some(hwnd);
        }
    }

    fn release(&mut self, hwnd: usize, unregister: impl FnOnce(i32)) {
        if self.0 == Some(hwnd) {
            self.0 = None;
            unregister(COMMAND as i32);
        }
    }

    fn matches(self, hwnd: usize, id: usize, code: isize) -> bool {
        self.0 == Some(hwnd)
            && id == COMMAND
            && u32::try_from(code).is_ok_and(|v| {
                v >> 16 == LETTER && (v & (0xffff & !ffi::MOD_NOREPEAT)) == ffi::MOD_WIN
            })
    }
}

thread_local! {
    static LIVE: Cell<Registration> = Cell::default();
}

pub(super) fn register(hwnd: ffi::HWND) {
    if !installation::native_desktop()
        || !is_shell_owner()
        || is_quitting()
        || !super::owns_primary_tray(hwnd)
        || !super::super::desktop_actor::eligible()
    {
        return;
    }
    let mut binding = LIVE.get();
    binding.acquire(hwnd as usize, |id, flags, letter| {
        // SAFETY: fixed ID on this thread's own primary tray. Respect refusal.
        let ok = unsafe { ffi::RegisterHotKey(hwnd, id, flags, letter) } != 0;
        let error = if ok {
            Some(0)
        } else {
            std::io::Error::last_os_error().raw_os_error()
        };
        log::info!("s2c-notifications: Win+N registered={ok} error={error:?}");
        ok
    });
    LIVE.set(binding);
}

pub(super) fn release(hwnd: ffi::HWND) {
    let mut binding = LIVE.take();
    binding.release(hwnd as usize, |id| {
        // SAFETY: the binding belongs to this tray and its owning thread.
        if unsafe { ffi::UnregisterHotKey(hwnd, id) } == 0 {
            let error = std::io::Error::last_os_error();
            log::warn!("s2c-notifications: release failed {error}");
        }
    });
    LIVE.set(binding);
}

pub(super) fn accepts(hwnd: ffi::HWND, id: usize, code: isize) -> bool {
    LIVE.get().matches(hwnd as usize, id, code)
        && !is_quitting()
        && super::owns_primary_tray(hwnd)
        // SAFETY: a null or foreign foreground never authorizes the high path.
        && super::super::desktop_actor::destination(unsafe { ffi::GetForegroundWindow() })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Ordinary,
    InboxOnly,
}

fn route(elevation: Option<bool>, eligible: bool) -> Option<Route> {
    match (elevation, eligible) {
        (Some(false), true) => Some(Route::Ordinary),
        (Some(true), true) => Some(Route::InboxOnly),
        _ => None,
    }
}

/// Request the specific inbox protocol server through Windows. A per-user
/// protocol association must never select a program on the full-token path.
fn open_inbox() -> windows::core::Result<u32> {
    use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{
        ApplicationActivationManager, IApplicationActivationManager, IShellItem, IShellItemArray,
        SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
    };
    use windows::core::PCWSTR;

    let app = ffi::wide(INBOX_APP);
    let uri = ffi::wide(URI);
    // SAFETY: this STA owns every COM reference. Only the fixed URI is parsed.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(uri.as_ptr()), None) }?;
    // SAFETY: item stays valid through construction of its owning array.
    let list: IShellItemArray = unsafe { SHCreateShellItemArrayFromShellItem(&item) }?;
    // SAFETY: use the system activation broker, with no aggregation.
    let broker: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) }?;
    // SAFETY: the fixed package application and live array carry no user input.
    unsafe { broker.ActivateForProtocol(PCWSTR(app.as_ptr()), &list) }
}

static PENDING: AtomicBool = AtomicBool::new(false);

struct Active;

impl Drop for Active {
    fn drop(&mut self) {
        PENDING.store(false, Ordering::Release);
    }
}

/// Run the fixed protocol on a separate STA. A successful return means only
/// that Windows accepted the request, not that its UI was displayed.
pub(super) fn open() {
    if PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    let active = Active;
    let worker = std::thread::Builder::new()
        .name("s2c-notifications".into())
        .spawn(move || {
            let _active = active;
            let _com = taskbar_pins::ComGuard::init();
            let mode = route(ffi::current_process_elevation(), super::super::desktop_actor::eligible());
            if is_quitting() || !is_shell_owner() {
                return;
            }
            match mode {
                Some(Route::InboxOnly) => {
                    match open_inbox() {
                        Ok(_) => log::info!("s2c-notifications: inbox accepted"),
                        Err(e) => log::warn!("s2c-notifications: inbox refused {:?}", e.code()),
                    }
                    return;
                }
                Some(Route::Ordinary) => {}
                None => return,
            }
            let open = ffi::wide("open");
            let uri = ffi::wide(URI);
            // SAFETY: fixed null-terminated strings, no application, path,
            // arguments, data or user-controlled input supplied by this shell.
            let status = unsafe {
                ffi::ShellExecuteW(
                    null_mut(),
                    open.as_ptr(),
                    uri.as_ptr(),
                    null(),
                    null(),
                    ffi::SW_SHOWNORMAL,
                )
            } as isize;
            if status > 32 {
                log::info!("s2c-notifications: protocol accepted");
            } else {
                log::warn!("s2c-notifications: protocol failed status={status}");
            }
        });
    if let Err(error) = worker {
        log::warn!("s2c-notifications: worker unavailable {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_tokens_must_not_fall_back_to_user_protocols() {
        assert_eq!(route(Some(false), true), Some(Route::Ordinary));
        assert_eq!(route(Some(true), true), Some(Route::InboxOnly));
        assert_eq!(route(None, true), None);
        for token in [None, Some(false), Some(true)] {
            assert_eq!(route(token, false), None);
        }
    }

    fn message(key: u8, modifiers: u32) -> isize {
        ((u32::from(key) << 16) | modifiers) as isize
    }

    #[test]
    fn refusal_and_wrong_owner_never_intercept_the_ordinary_letter() {
        let mut binding = Registration::default();
        binding.acquire(0, |_, _, _| unreachable!());
        binding.acquire(21, |_, _, _| false);
        let code = message(b'N', ffi::MOD_WIN);
        assert!(!binding.matches(21, COMMAND, code));
        binding.release(21, |_| unreachable!());
        binding.acquire(21, |command, modifiers, vk| {
            (command as usize, modifiers, vk)
                == (COMMAND, ffi::MOD_WIN | ffi::MOD_NOREPEAT, u32::from(b'N'))
        });
        binding.acquire(21, |_, _, _| unreachable!());
        binding.release(22, |_| unreachable!());
        assert!(binding.matches(21, COMMAND, code));
        assert!(!binding.matches(22, COMMAND, code));
        binding.release(21, |value| assert_eq!(value as usize, COMMAND));
        binding.release(21, |_| unreachable!());
        assert!(!binding.matches(21, COMMAND, code));
    }

    #[test]
    fn exact_win_n_only() {
        let reg = Registration(Some(21));
        for id in [COMMAND, COMMAND - 1, COMMAND + 1] {
            for key in [b'N', b'S', b'Q', b'E', b'D', b'R', b'A', b'X', b'I', 27, 32] {
                for flags in 0..=15 {
                    for extra in [0, ffi::MOD_NOREPEAT] {
                        let code = message(key, flags | extra);
                        assert_eq!(
                            reg.matches(21, id, code),
                            key == b'N' && id == COMMAND && flags == ffi::MOD_WIN
                        );
                    }
                }
            }
        }
        assert!(!reg.matches(21, COMMAND, -1));
        #[cfg(target_pointer_width = "64")]
        assert!(!reg.matches(21, COMMAND, (1 << 32) | message(b'N', FLAGS)));
    }
}
