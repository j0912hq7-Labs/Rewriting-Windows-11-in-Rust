//! Narrow, per-user fallback for a missing profile hive on new installations.
//! Only called by the installed desktop after the S2C COM class is live.
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Once, OnceLock};

use super::{Deployment, HANDLER, Profile, Report, Route, State, install_views};
use crate::s2c_shell::{desktop_actor, ffi, installation, is_safe_mode, is_shell_owner, session};
use ffi::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_SZ, wide,
};

const FILE_NOT_FOUND: i32 = 2;
const OPEN_LINK: u32 = 8;
const CREATED: u32 = 1;
const STANDARD_DELEGATE: &str = "{11dbb47c-a525-400b-9e80-a54615a090c0}";
const SHELL: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const CLASSES: &str = r"Software\Classes";

/// A redirected key's children must be opened and created in that same
/// view. Never concatenate a reserved redirection node into the path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum View {
    Native,
    Redirected,
}
impl View {
    fn access(self, rights: u32) -> u32 {
        use windows::Win32::System::Registry::{KEY_WOW64_32KEY, KEY_WOW64_64KEY};
        let flag = match self {
            Self::Native => KEY_WOW64_64KEY,
            Self::Redirected => KEY_WOW64_32KEY,
        };
        rights | flag.0
    }
}

struct Key(HKEY, View);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: every Key contains exactly one owned key returned on success.
        unsafe { ffi::RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(root: HKEY, name: &str, options: u32, view: View) -> Result<Option<Self>, ()> {
        let mut handle = null_mut();
        let path = wide(name);
        let name = path.as_ptr();
        let read = view.access(KEY_READ);
        // SAFETY: the root and the NUL-terminated path remain live for this call.
        let status = unsafe { ffi::RegOpenKeyExW(root, name, options, read, &mut handle) };
        match status {
            0 if !handle.is_null() => Ok(Some(Self(handle, view))),
            FILE_NOT_FOUND => Ok(None),
            _ => Err(()),
        }
    }

    /// Open one component at a time below the standard user's Classes root.
    /// Reject both symbolic links and any error while checking for them.
    fn child(&self, name: &str) -> Result<Option<Self>, ()> {
        if name.is_empty() || name.contains('\\') || name.contains('\0') {
            return Err(());
        }
        if let Some(child) = Self::open(self.0, name, OPEN_LINK, self.1)? {
            if !child.absent("SymbolicLinkValue") {
                return Err(());
            }
            return Ok(Some(child));
        }
        Ok(None)
    }

    fn lookup(&self, path: &str) -> Result<Option<Self>, ()> {
        let mut current = None;
        for name in path.split('\\') {
            let parent = current.as_ref().unwrap_or(self);
            current = parent.child(name)?;
            if current.is_none() {
                break;
            }
        }
        Ok(current)
    }

    fn absent(&self, name: &str) -> bool {
        let name = wide(name);
        // SAFETY: no value data is requested. Every other error preserves the key.
        let status = unsafe {
            ffi::RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        status == FILE_NOT_FOUND
    }

    /// Read raw, type-checked strings with a strict bound. Do not expand a profile's environment.
    fn text(&self, name: &str, kind: u32) -> Option<String> {
        let mut data = [0u16; 512];
        let mut bytes = u32::try_from(std::mem::size_of_val(&data)).ok()?;
        let mut actual = 0;
        let name = wide(name);
        // SAFETY: bytes is exactly the size of the live output buffer.
        let status = unsafe {
            ffi::RegQueryValueExW(
                self.0,
                name.as_ptr(),
                null_mut(),
                &mut actual,
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 || actual != kind || !bytes.is_multiple_of(2) {
            return None;
        }
        let units = data.get(..bytes as usize / 2)?.strip_suffix(&[0])?;
        if units.contains(&0) {
            return None;
        }
        String::from_utf16(units).ok()
    }

    /// No registry operation is allowed to change a value on an existing key.
    /// Only a key created by this call is returned with write access.
    fn create_new(&self, name: &str) -> Result<Option<Self>, ()> {
        if name.is_empty() || name.contains('\\') || name.contains('\0') {
            return Err(());
        }
        let mut handle = null_mut();
        let mut disposition = 0;
        let path = wide(name);
        // SAFETY: parent is live, path is a single component, options create a non-volatile key.
        let status = unsafe {
            ffi::RegCreateKeyExW(
                self.0,
                path.as_ptr(),
                0,
                null(),
                0,
                self.1.access(KEY_READ | KEY_WRITE),
                null(),
                &mut handle,
                &mut disposition,
            )
        };
        if status != 0 || handle.is_null() {
            return Err(());
        }
        let child = Self(handle, self.1);
        Ok((disposition == CREATED).then_some(child))
    }

    fn write_new(&self, name: &str, value: &str, kind: u32) -> Result<(), ()> {
        if !self.absent(name) {
            return Err(());
        }
        let key = wide(name);
        let data = wide(value);
        let bytes =
            u32::try_from(std::mem::size_of_val(data.as_slice())).map_err(|_overflow| ())?;
        // SAFETY: both buffers include the terminal NUL. Only a fresh command key is passed here.
        let status = unsafe {
            ffi::RegSetValueExW(self.0, key.as_ptr(), 0, kind, data.as_ptr().cast(), bytes)
        };
        if status == 0 { Ok(()) } else { Err(()) }
    }
}

struct UserClasses(Key);

impl UserClasses {
    fn inspect_verb(&self, route: &Route) -> Result<State, ()> {
        let parent = format!(r"{}\shell\{}", route.class, route.verb);
        let Some(verb) = self.0.lookup(&parent)? else {
            return Ok(State::Missing);
        };
        for value in [
            "",
            "ExplorerCommandHandler",
            "CommandStateHandler",
            "DelegateExecute",
            "SubCommands",
            "LegacyDisable",
        ] {
            if !verb.absent(value) {
                return Ok(State::UserChoice);
            }
        }
        for child in ["DropTarget", "ddeexec", "shell"] {
            if verb.child(child)?.is_some() {
                return Ok(State::UserChoice);
            }
        }
        let Some(command) = verb.child("command")? else {
            // Even an empty verb is somebody else's existing key.
            return Ok(State::UserChoice);
        };
        let ours = command.text("", REG_EXPAND_SZ).as_deref() == Some(route.command.as_str())
            && command
                .text("DelegateExecute", REG_SZ)
                .is_some_and(|id| id.eq_ignore_ascii_case(HANDLER))
            && command.absent("IsolatedCommand");
        Ok(if ours {
            State::Installed
        } else {
            State::UserChoice
        })
    }

    fn install_one(&self, route: &Route) -> Result<State, ()> {
        if !self.untouched_class(route.class) {
            return Ok(State::UserChoice);
        }
        if self.inspect_verb(route)? != State::Missing {
            return Ok(State::UserChoice);
        }
        let expected = format!(
            r"Software\Classes\{}\shell\{}\command",
            route.class, route.verb
        );
        if expected != route.key {
            return Err(());
        }
        let path = format!(r"{}\shell", route.class);
        let mut owned = None;
        for component in path.split('\\') {
            let parent = owned.as_ref().unwrap_or(&self.0);
            owned = Some(if let Some(key) = parent.child(component)? {
                key
            } else {
                parent.create_new(component)?.ok_or(())?
            });
        }
        let shell = owned.ok_or(())?;
        if !shell.absent("") {
            return Ok(State::UserChoice);
        }
        let Some(verb) = shell.create_new(route.verb)? else {
            return Ok(State::UserChoice);
        };
        let Some(command) = verb.create_new("command")? else {
            return Ok(State::UserChoice);
        };
        // The fallback command is useful on its own, even before COM activation is available.
        command.write_new("", &route.command, REG_EXPAND_SZ)?;
        command.write_new("DelegateExecute", HANDLER, REG_SZ)?;
        self.inspect_verb(route)
    }
}

impl Profile for UserClasses {
    fn untouched_class(&self, class: &str) -> bool {
        let key = match self.0.lookup(class) {
            Ok(Some(key)) => key,
            Ok(None) => return true,
            Err(()) => return false,
        };
        if !key.absent("")
            || !key.absent("ExplorerCommandHandler")
            || !key.absent("DelegateExecute")
        {
            return false;
        }
        for child in [
            "CurVer",
            "TreatAs",
            "AutoConvertTo",
            "DropTarget",
            "UserChoice",
            "InprocServer32",
            "LocalServer32",
        ] {
            if !matches!(key.child(child), Ok(None)) {
                return false;
            }
        }
        match key.child("shell") {
            Ok(Some(shell)) => {
                shell.absent("")
                    && shell.absent("DelegateExecute")
                    && shell.absent("ExplorerCommandHandler")
            }
            Ok(None) => true,
            Err(()) => false,
        }
    }

    fn inspect(&self, route: &Route) -> State {
        self.inspect_verb(route).unwrap_or(State::Unknown)
    }

    fn create_if_absent(&mut self, route: &Route) -> State {
        self.install_one(route).unwrap_or(State::Unknown)
    }
}

fn machine_registration(path: &str, name: &str, kind: u32, view: View) -> Option<String> {
    Key::open(HKEY_LOCAL_MACHINE, &format!(r"{CLASSES}\{path}"), 0, view)
        .ok()??
        .text(name, kind)
}

/// The routes of this user, or the name of what could not be read or verified.
fn plan_for_current_user() -> Result<(Report, Report), &'static str> {
    use View::{Native, Redirected};
    let system = session::system_directory().or(Err("system directory"))?;
    let image = std::env::current_exe().or(Err("image"))?;
    if !installation::local_file(&image) {
        return Err("image");
    }
    let shell = Key::open(HKEY_LOCAL_MACHINE, SHELL, 0, Native)
        .or(Err("Winlogon shell"))?
        .and_then(|key| key.text("Shell", REG_SZ))
        .ok_or("Winlogon shell")?;
    if let Some(key) =
        Key::open(HKEY_CURRENT_USER, SHELL, 0, Native).or(Err("shell of the user"))?
        && !key.absent("Shell")
    {
        return Err("shell of the user");
    }
    let class = format!(r"CLSID\{HANDLER}");
    let server = format!(r"{class}\LocalServer32");
    let app = format!(r"AppID\{HANDLER}");
    // A 32-bit program must reach the same class.
    let both_views = |path: &str, name, kind| {
        let native = machine_registration(path, name, kind, Native)?;
        machine_registration(path, name, kind, Redirected)?
            .eq_ignore_ascii_case(&native)
            .then_some(native)
    };
    let appid = both_views(&class, "AppID", REG_SZ).ok_or("AppID")?;
    let local_server = both_views(&server, "", REG_EXPAND_SZ).ok_or("LocalServer32")?;
    let run_as = both_views(&app, "RunAs", REG_SZ).ok_or("RunAs")?;
    let delegate = machine_registration(
        r"Folder\shell\open\command",
        "DelegateExecute",
        REG_SZ,
        Native,
    )
    .ok_or("standard folder handler")?;
    let classes = |view| {
        Key::open(HKEY_CURRENT_USER, CLASSES, 0, view)
            .ok()
            .flatten()
            .map(UserClasses)
            .ok_or("classes of the user")
    };
    let mut user = classes(Native)?;
    let mut other = classes(Redirected)?;
    for key in [&class, &app] {
        for profile in [&user, &other] {
            if !matches!(profile.0.lookup(key), Ok(None)) {
                return Err("empty user class");
            }
        }
    }
    let deployment = Deployment {
        build: env!("S2C_WINDOWS_BUILD"),
        image: &image,
        system: Path::new(&system),
        desktop_owner: is_shell_owner(),
        elevated: ffi::current_process_elevation().ok_or("token")?,
        owner_verified: desktop_actor::eligible(),
        safe_mode: is_safe_mode(),
        appid: &appid,
        local_server: &local_server,
        run_as: &run_as,
        winlogon_shell: &shell,
        user_class_absent: true,
        stock_folder_delegate: delegate.eq_ignore_ascii_case(STANDARD_DELEGATE),
        live_server: true,
    };
    install_views(&mut user, &mut other, &deployment)
}

/// Set when the shell thread has looked for the owner of its desktop, found or not.
static OWNER_KNOWN: OnceLock<()> = OnceLock::new();

pub(in crate::s2c_shell) fn owner_known() {
    let _ = OWNER_KNOWN.set(());
}

/// This callback is never reached for failed S2C registrations. Do not run
/// during standalone preview, on a worker or before the desktop won Winlogon.
/// Waits for [`owner_known`]: the COM class is served before the desktop exists.
pub(crate) fn after_registration() {
    if env!("S2C_WINDOWS_BUILD") != "29716"
        || !is_shell_owner()
        || is_safe_mode()
        || !installation::is_installed()
        || installation::coexisting()
    {
        return;
    }
    OWNER_KNOWN.wait();
    static ONCE: Once = Once::new();
    ONCE.call_once(|| match plan_for_current_user() {
        Ok((native, redirected)) => log::log!(
            native.level().min(redirected.level()),
            "folder COM: per-user routes native={native:?} redirected Home={redirected:?}"
        ),
        Err(name) => log::warn!("folder COM: per-user routes not checked, not verified: {name}"),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_native_and_redirected_access_uses_one_matching_view() {
        for base in [KEY_READ, KEY_READ | KEY_WRITE] {
            assert_eq!(View::Native.access(base), base | 0x0100);
            assert_eq!(View::Redirected.access(base), base | 0x0200);
            assert_eq!(View::Native.access(base) & 0x0300, 0x0100);
            assert_eq!(View::Redirected.access(base) & 0x0300, 0x0200);
        }
    }
}
