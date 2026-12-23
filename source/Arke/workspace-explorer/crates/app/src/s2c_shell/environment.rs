//! A running shell launches many unrelated children. Refresh the environment
//! of *this* installed shell only, and never of one that has more rights than
//! the user's other programs ([`above_the_user`]). The Windows profile service
//! owns expansion, volatile entries and the machine/user PATH merge.
//!
//! WM_SETTINGCHANGE may carry a sender-owned pointer. Never queue or read it:
//! schedule a fresh snapshot instead. Check again at launch so an already
//! open Run dialog, a file-manager worker or a missed broadcast cannot
//! propagate yesterday's values. Children already running are unaffected.

use parking_lot::Mutex;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::mpsc::{SyncSender, sync_channel};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Globalization::{
    CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringOrdinal,
};
use windows::Win32::Security::{
    GetTokenInformation, TOKEN_DUPLICATE, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TokenElevationType,
    TokenElevationTypeFull,
};
use windows::Win32::System::Environment::{
    CreateEnvironmentBlock, DestroyEnvironmentBlock, SetEnvironmentVariableW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PCWSTR;

/// NUL-terminated original UTF-16, including possible unpaired surrogates.
#[derive(Clone)]
struct Name(Vec<u16>);

impl Ord for Name {
    fn cmp(&self, other: &Self) -> Ordering {
        // SAFETY: both names are Windows environment strings, within i32 lengths.
        match unsafe { CompareStringOrdinal(&self.0, &other.0, true) } {
            CSTR_EQUAL => Ordering::Equal,
            CSTR_LESS_THAN => Ordering::Less,
            CSTR_GREATER_THAN => Ordering::Greater,
            _ => self.0.cmp(&other.0),
        }
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Name {}

type Snapshot = BTreeMap<Name, Vec<u16>>;
static PROFILE: OnceLock<Mutex<Snapshot>> = OnceLock::new();
static OBSERVER: OnceLock<Option<SyncSender<()>>> = OnceLock::new();

struct Block(*mut c_void);

impl Drop for Block {
    fn drop(&mut self) {
        // SAFETY: this block came from one successful CreateEnvironmentBlock.
        let _ = unsafe { DestroyEnvironmentBlock(self.0) };
    }
}

fn terminated(units: &[u16]) -> Vec<u16> {
    units.iter().copied().chain([0]).collect()
}

fn insert_row(map: &mut Snapshot, row: &[u16]) -> Option<()> {
    // Current directories for individual drives (=C:=...) are process state.
    if row.first() == Some(&u16::from(b'=')) {
        return Some(());
    }
    let eq = row.iter().position(|&x| x == u16::from(b'='))?;
    let key = Name(terminated(&row[..eq]));
    let value = terminated(&row[eq + 1..]);
    // Do not interpret a malformed or ambiguous block as deletions.
    map.insert(key, value).is_none().then_some(())
}

fn profile() -> Option<Snapshot> {
    let mut token = HANDLE::default();
    // SAFETY: local pseudo-handle for this process, with a writable output.
    let current = unsafe { GetCurrentProcess() };
    // SAFETY: userenv requires QUERY and DUPLICATE on a primary token.
    unsafe { OpenProcessToken(current, TOKEN_QUERY | TOKEN_DUPLICATE, &raw mut token) }.ok()?;
    let mut block = std::ptr::null_mut();
    // SAFETY: valid primary token and output. Inheritance must be false,
    // otherwise a removed variable reappears from the stale shell environment.
    let created = unsafe { CreateEnvironmentBlock(&raw mut block, Some(token), false) };
    // SAFETY: OpenProcessToken succeeded, this function owns exactly one handle.
    let _ = unsafe { CloseHandle(token) };
    created.ok()?;
    if block.is_null() {
        return None;
    }
    let owner = Block(block);
    let mut cursor = owner.0.cast::<u16>();
    let mut map = Snapshot::new();
    loop {
        let pointer = PCWSTR(cursor);
        // SAFETY: userenv returns a double-NUL-terminated sequence of UTF-16 strings.
        // The owner stays live and the first empty string terminates the walk.
        let row = unsafe { pointer.as_wide() };
        if row.is_empty() {
            break;
        }
        insert_row(&mut map, row)?;
        // SAFETY: a non-empty row is followed by its terminator and at least one NUL.
        cursor = unsafe { cursor.add(row.len() + 1) };
    }
    if map.contains_key(&Name("SystemRoot".encode_utf16().chain([0]).collect()))
        && map.contains_key(&Name("USERPROFILE".encode_utf16().chain([0]).collect()))
    {
        Some(map)
    } else {
        None
    }
}

#[derive(Default, PartialEq, Eq, Debug)]
struct Update {
    changed: usize,
    failed: usize,
}

fn reconcile(
    managed: &mut Snapshot,
    desired: Snapshot,
    mut update: impl FnMut(&Name, Option<&[u16]>) -> bool,
) -> Update {
    let mut result = Update::default();
    // An entry absent from both snapshots is never touched. This preserves
    // runtime-only settings, command extensions and per-drive directories.
    managed.retain(|name, _| {
        if desired.contains_key(name) {
            true
        } else if update(name, None) {
            result.changed += 1;
            false
        } else {
            result.failed += 1;
            true
        }
    });
    for (name, value) in desired {
        if managed.get(&name) == Some(&value) {
            continue;
        }
        if update(&name, Some(&value)) {
            result.changed += 1;
            managed.insert(name, value);
        } else {
            // Leave the previous snapshot entry in place for a later retry.
            result.failed += 1;
        }
    }
    result
}

fn update_process(name: &Name, value: Option<&[u16]>) -> bool {
    let pointer = value.map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    // SAFETY: key and optional value are owned, NUL-terminated UTF-16 buffers.
    // NULL removes a key while a one-unit zero buffer assigns an empty value.
    unsafe { SetEnvironmentVariableW(PCWSTR(name.0.as_ptr()), pointer) }.is_ok()
}

/// Which of the tokens User Account Control gives an account this process has.
fn elevation_type() -> Option<TOKEN_ELEVATION_TYPE> {
    let mut token = HANDLE::default();
    // SAFETY: local pseudo-handle for this process, with a writable output.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.ok()?;
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let size = size_of::<TOKEN_ELEVATION_TYPE>() as u32;
    let mut written = 0;
    // SAFETY: the class writes one TOKEN_ELEVATION_TYPE, for which `kind` has the room given.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            size,
            &raw mut written,
        )
    };
    // SAFETY: OpenProcessToken succeeded, this function owns exactly one handle.
    let _ = unsafe { CloseHandle(token) };
    (read.is_ok() && written == size).then_some(kind)
}

/// Whether the user's other programs run with fewer rights than a process with this token. Such a
/// program can write the user's variables, so they stay out of a process that was given more.
/// Being elevated alone doesn't say it: with `EnableLUA=0`, as in the image, every token of an
/// administrator is, and there is no other. A token that can't be read counts as one with more.
fn above_the_user(kind: Option<TOKEN_ELEVATION_TYPE>) -> bool {
    kind.is_none_or(|kind| kind == TokenElevationTypeFull)
}

pub(super) fn initialize() {
    if !super::installation::is_installed() || above_the_user(elevation_type()) {
        return;
    }
    // Login sets the baseline. Existing in-process overrides survive unless
    // the corresponding user/machine value really changes later.
    PROFILE.get_or_init(|| {
        let initial = profile().unwrap_or_else(|| {
            log::warn!("s2c-shell: login environment unavailable, retry on launch");
            Snapshot::new()
        });
        Mutex::new(initial)
    });
}

pub(crate) fn before_launch() {
    if let Some(state) = PROFILE.get() {
        refresh(state);
    }
}

fn refresh(state: &Mutex<Snapshot>) {
    // Serialize reads as well as writes, so an older worker cannot restore stale
    // values after a newer launch. No UI calls or logging while holding the guard.
    let result = {
        let mut previous = state.lock();
        profile().map(|desired| reconcile(&mut previous, desired, update_process))
    };
    match result {
        Some(Update {
            failed: 0,
            changed: 0,
        }) => {}
        Some(Update { failed, changed }) => {
            log::info!("s2c-shell: environment refresh changed={changed} failed={failed}");
        }
        None => {
            log::warn!("s2c-shell: environment refresh unavailable, preserving last snapshot");
        }
    }
}

pub(super) fn settings_changed() {
    let Some(state) = PROFILE.get() else { return };
    let observer = OBSERVER.get_or_init(|| {
        // Do not delay a sender broadcasting synchronously. One queued refresh
        // is sufficient even during a burst of unrelated setting changes.
        let (tx, rx) = sync_channel(1);
        std::thread::Builder::new()
            .name("profile-notify".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    refresh(state);
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(sender) = observer {
        let _ = sender.try_send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The image runs with `EnableLUA=0`: the shell has the one token there is, and refreshes.
    #[test]
    fn only_a_token_with_more_rights_than_the_users_programs_is_left_out() {
        use windows::Win32::Security::{TokenElevationTypeDefault, TokenElevationTypeLimited};
        assert!(!above_the_user(Some(TokenElevationTypeDefault)));
        assert!(!above_the_user(Some(TokenElevationTypeLimited)));
        assert!(above_the_user(Some(TokenElevationTypeFull)));
        assert!(above_the_user(None));
        assert!(elevation_type().is_some(), "this process's own is readable");
    }

    fn snapshot(rows: &[&str]) -> Option<Snapshot> {
        let mut map = Snapshot::new();
        for line in rows {
            insert_row(&mut map, &line.encode_utf16().collect::<Vec<_>>())?;
        }
        Some(map)
    }

    fn key(name: &str) -> Name {
        Name(name.encode_utf16().chain([0]).collect())
    }

    fn apply(managed: &mut Snapshot, desired: &[&str], child: &mut Snapshot) -> Option<Update> {
        Some(reconcile(managed, snapshot(desired)?, |name, value| {
            match value {
                Some(units) => {
                    child.insert(name.clone(), units.to_vec());
                }
                None => {
                    child.remove(name);
                }
            }
            true
        }))
    }

    #[test]
    fn new_process_observes_add_modify_remove_but_prior_children_keep_their_values() {
        let mut managed = Snapshot::new();
        let mut child = snapshot(&["private=value"]).unwrap_or_default();
        for (i, rows) in [&["temporary=first"][..], &["TEMPORARY=second"][..], &[][..]]
            .into_iter()
            .enumerate()
        {
            let before = child.clone();
            let result = apply(&mut managed, rows, &mut child);
            assert_eq!(
                result,
                Some(Update {
                    changed: 1,
                    failed: 0
                })
            );
            assert!(child.contains_key(&key("private")));
            let name = key("Temporary");
            assert_ne!(child.get(&name), before.get(&name));
            assert_eq!(before.contains_key(&name), i != 0);
            assert_eq!(child.contains_key(&name), i != 2);
        }
    }

    #[test]
    fn user_removed_value_falls_back_to_machine_and_path_is_not_appended_twice() {
        let mut managed =
            snapshot(&["Path=C:\\Windows;C:\\User", "Shared=user"]).unwrap_or_default();
        let mut child = managed.clone();
        let rows = ["PATH=C:\\Windows", "SHARED=machine"];
        assert_eq!(
            apply(&mut managed, &rows, &mut child),
            Some(Update {
                changed: 2,
                failed: 0
            })
        );
        assert_eq!(
            apply(&mut managed, &rows, &mut child),
            Some(Update::default())
        );
        assert_eq!(child.get(&key("path")), Some(&key("C:\\Windows").0));
        assert_eq!(child.get(&key("shared")), Some(&key("machine").0));
    }

    #[test]
    fn empty_value_more_equals_non_ascii_and_drive_records_are_preserved() {
        let mut managed = Snapshot::new();
        let mut child = managed.clone();
        assert_eq!(
            apply(
                &mut managed,
                &["变量=一=二", "ß=", "=C:=C:\\dir"],
                &mut child
            ),
            Some(Update {
                changed: 2,
                failed: 0
            })
        );
        assert_eq!(child.get(&key("变量")), Some(&key("一=二").0));
        assert_eq!(child.get(&key("ß")), Some(&vec![0]));
        assert_eq!(child.len(), 2);
    }

    #[test]
    fn invalid_snapshot_does_not_erase_or_rewrite_prior_variables() {
        let mut managed = snapshot(&["Temp=ok"]).unwrap_or_default();
        let mut child = managed.clone();
        for rows in [
            &["different=x", "broken"][..],
            &["TEMP=one", "temp=two"][..],
        ] {
            assert_eq!(apply(&mut managed, rows, &mut child), None);
            assert_eq!(child.get(&key("temp")), Some(&key("ok").0));
            assert_eq!(managed.len(), 1);
        }
    }

    #[test]
    fn failed_writes_and_failed_removals_are_retried_individually() {
        let mut managed = snapshot(&["old=x", "shared=before"]).unwrap_or_default();
        let desired = snapshot(&["shared=after", "new=y"]).unwrap_or_default();
        let result = reconcile(&mut managed, desired.clone(), |name, _| *name == key("new"));
        assert_eq!(
            result,
            Update {
                changed: 1,
                failed: 2
            }
        );
        assert_eq!(managed.len(), 3);
        assert_eq!(managed.get(&key("shared")), Some(&key("before").0));
        assert_eq!(
            reconcile(&mut managed, desired, |_, _| true),
            Update {
                changed: 2,
                failed: 0
            }
        );
        assert_eq!(managed.len(), 2);
        assert_eq!(managed.get(&key("shared")), Some(&key("after").0));
    }
}
