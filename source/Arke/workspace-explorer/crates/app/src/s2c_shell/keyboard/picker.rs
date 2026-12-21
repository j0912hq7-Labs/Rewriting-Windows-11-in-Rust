//! Non-activating HKL chooser for the installed 29716 desktop only.
//! Keep USER32 and the application authoritative. Never install a layout,
//! switch the system UI, move focus, synthesize input or load another shell.
mod model;
mod panel;

use super::super::{
    desktop_actor, ffi, foreground, installation, is_quitting, is_shell_owner, taskbar,
    window_cycle::Window,
};
use super::{BeforeSwitch, REQUEST, Request, Target, read, target};
use ffi::HWND;
use model::{Action, Selection, View, identity, place, unique};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;

pub(crate) const TIMER: usize = 0x4716;
const TICK: u32 = 32;

#[link(name = "Kernel32")]
unsafe extern "system" {
    fn GetLocaleInfoW(lcid: u32, code: u32, out: *mut u16, size: i32) -> i32;
    fn GetLocaleInfoEx(name: *const u16, code: u32, out: *mut u16, size: i32) -> i32;
}
#[link(name = "Imm32")]
unsafe extern "system" {
    fn ImmGetDescriptionW(hkl: usize, text: *mut u16, size: u32) -> u32;
}

// An NLS transient language ID is not a fixed language tag. Use a locally
// configured, unambiguous language/TIP pair as an optional display hint.
// Never synthesize a selectable HKL from this metadata.
fn transient_tag(id: usize) -> Option<String> {
    let lang = id as u16;
    let device = (id >> 16) as u16;
    if !matches!(lang, 0x2000 | 0x2400 | 0x2800 | 0x2c00) || !(1..0xe000).contains(&device) {
        return None;
    }
    let root = r"Control Panel\International\User Profile";
    let mut key = null_mut();
    let mut data = [0u16; 4096];
    let mut ty = 0u32;
    let mut cb = size_of_val(&data) as u32;
    // SAFETY: read only the language-tag list and the exact matching TIP
    // from the current user's keyboard settings. A missing value is normal.
    let rc = unsafe {
        if ffi::RegOpenKeyExW(
            ffi::HKEY_CURRENT_USER,
            ffi::wide(root).as_ptr(),
            0,
            ffi::KEY_READ,
            &raw mut key,
        ) != 0
        {
            return None;
        }
        let rc = ffi::RegQueryValueExW(
            key,
            ffi::wide("Languages").as_ptr(),
            null_mut(),
            &raw mut ty,
            data.as_mut_ptr().cast(),
            &raw mut cb,
        );
        ffi::RegCloseKey(key);
        rc
    };
    if rc != 0
        || ty != ffi::REG_MULTI_SZ
        || cb < 4
        || !cb.is_multiple_of(2)
        || cb as usize > size_of_val(&data)
    {
        return None;
    }
    let tip = format!("{lang:04X}:{device:08X}");
    let mut found = None;
    for part in data[..(cb as usize / 2)].split(|u| *u == 0).take(96) {
        if part.is_empty() {
            break;
        }
        let tag = String::from_utf16(part).ok()?;
        if tag.len() > 85 || !tag.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            continue;
        }
        let sub = format!(r"{root}\{tag}");
        if ffi::reg_read_dword(ffi::HKEY_CURRENT_USER, &sub, &tip).is_some() {
            if found.is_some() {
                return None;
            }
            found = Some(tag);
        }
    }
    found
}

fn description(id: usize) -> String {
    let mut text = [0u16; 256];
    // LOCALE_SLOCALIZEDDISPLAYNAME, in the user's existing display language.
    // SAFETY: fixed-size local UTF-16 buffers with the stated lengths.
    let tag = transient_tag(id);
    let got = if let Some(name) = &tag {
        unsafe { GetLocaleInfoEx(ffi::wide(name).as_ptr(), 2, text.as_mut_ptr(), 256) }
    } else {
        unsafe { GetLocaleInfoW(u32::from(id as u16), 2, text.as_mut_ptr(), 256) }
    };
    let lang = if (2..=256).contains(&got) {
        String::from_utf16_lossy(&text[..(got - 1) as usize])
    } else {
        format!("键盘 {:08X}", identity(id))
    };
    // For classic input methods the IME's own name is more useful than an
    // opaque handle. Do not derive a TSF profile name from an HKL.
    let n = unsafe { ImmGetDescriptionW(id, text.as_mut_ptr(), 256) } as usize;
    if (1..text.len()).contains(&n) {
        let ime = String::from_utf16_lossy(&text[..n]);
        if !ime.trim().is_empty() && !lang.contains(&ime) {
            return format!("{lang} · {ime}");
        }
    }
    let title = if let Some(name) = tag {
        if got < 2 {
            name
        } else {
            format!("{lang} ({name})")
        }
    } else {
        lang
    };
    if (id >> 16) as u16 == 0x0409 && (id as u16) != 0x0409 {
        format!("{title} · 美式键盘")
    } else {
        title
    }
}

fn names(ids: &[usize]) -> Rc<[String]> {
    let mut labels = ids.iter().map(|v| description(*v)).collect::<Vec<_>>();
    let mut counts = std::collections::HashMap::new();
    for label in &labels {
        *counts.entry(label.clone()).or_insert(0usize) += 1;
    }
    for (id, label) in ids.iter().zip(&mut labels) {
        if counts.get(label).copied().unwrap_or(0) > 1 {
            *label = format!("{:08X} · {label}", identity(*id));
        }
    }
    Rc::from(labels)
}

fn loaded() -> Option<Vec<usize>> {
    // SAFETY: use a bounded caller-owned array, reject a changed snapshot.
    let n = unsafe { ffi::GetKeyboardLayoutList(0, null_mut()) };
    if !(1..=4096).contains(&n) {
        return None;
    }
    let mut list = vec![0; n as usize];
    if unsafe { ffi::GetKeyboardLayoutList(n, list.as_mut_ptr()) } != n
        || unsafe { ffi::GetKeyboardLayoutList(0, null_mut()) } != n
    {
        return None;
    }
    Some(unique(&list))
}

fn native_visible() -> bool {
    // BB's taskbar already recognizes this native top-level class. This
    // check does not send a message to the native picker, even if hidden.
    let class = ffi::wide("Shell_InputSwitchTopLevelWindow");
    let mut after = null_mut();
    for _ in 0..32 {
        // SAFETY: only top-level handles and a local zero-terminated class.
        let h = unsafe { ffi::FindWindowExW(null_mut(), after, class.as_ptr(), null()) };
        if h.is_null() {
            return false;
        }
        if unsafe { ffi::IsWindowVisible(h) != 0 } && !ffi::is_window_cloaked(h) {
            return true;
        }
        after = h;
    }
    true
}

fn now() -> u64 {
    unsafe { ffi::GetTickCount64() }
}
fn down(key: u32) -> bool {
    unsafe { ffi::GetAsyncKeyState(key as i32) < 0 }
}
fn win() -> bool {
    down(ffi::VK_LWIN) || down(ffi::VK_RWIN)
}

pub(crate) fn enabled() -> bool {
    installation::native_desktop() && is_shell_owner() && !is_quitting()
}

struct Session {
    tray: HWND,
    top: Window,
    field: Window,
    recipient: Target,
    ids: Vec<usize>,
    labels: Rc<[String]>,
    state: Selection,
    menu_buttons_up: bool,
}

impl Session {
    fn start(tray: HWND, before: BeforeSwitch, menu: bool) -> Option<Self> {
        let top = foreground::window(foreground::current())?;
        let field = foreground::window(before.target.hwnd as HWND)?;
        let ids = loaded()?;
        let origin = place(&ids, before.hkl)?;
        let state = Selection::new(ids.len(), origin, now(), menu)?;
        let fresh = Self {
            tray,
            top,
            field,
            recipient: before.target,
            labels: names(&ids),
            ids,
            state,
            menu_buttons_up: false,
        };
        fresh.actual()?;
        Some(fresh)
    }

    fn actual(&self) -> Option<usize> {
        let h = self.recipient.hwnd as HWND;
        if !enabled()
            || !taskbar::owns_primary_tray(self.tray)
            || foreground::window(foreground::current()) != Some(self.top)
            || foreground::window(h) != Some(self.field)
            || target(self.tray, null_mut()) != Some(self.recipient)
            || ffi::is_window_cloaked(self.top.hwnd as HWND)
            || unsafe { ffi::IsIconic(self.top.hwnd as HWND) } != 0
        {
            return None;
        }
        place(&self.ids, read(self.recipient)?)
    }

    fn post(&self, index: usize) -> bool {
        let Some(&requested) = self.ids.get(index) else {
            return false;
        };
        let Some(actual) = self.actual() else {
            return false;
        };
        let h = self.recipient.hwnd as HWND;
        // Single asynchronous request, with explicit HKL (neither direction flag).
        // The foreground and desktop-actor guards remain in force up to the post.
        if actual != self.state.origin
            || self.ids[actual] == requested
            || loaded().as_ref() != Some(&self.ids)
            || native_visible()
            || !desktop_actor::destination(h)
            || self.actual() != Some(actual)
        {
            return false;
        }
        let ok = unsafe {
            ffi::PostMessageW(
                h,
                ffi::WM_INPUTLANGCHANGEREQUEST,
                0,
                requested.cast_signed(),
            )
        };
        if ok == 0 {
            return false;
        }
        REQUEST.with(|slot| {
            slot.set(Some(Request {
                target: self.recipient,
                expected: requested,
                at: now(),
            }));
        });
        log::info!(
            "s2c-input: picker posted tid={} requested={requested:#x}",
            self.recipient.tid
        );
        true
    }

    fn apply(&self, action: Action) -> bool {
        match action {
            Action::Hide => false,
            Action::Wait => true,
            Action::Post(index) => {
                panel::hide();
                self.post(index)
            }
            Action::Show(view) => panel::show(self.tray, &self.labels, self.state.selected, view),
        }
    }

    fn step(&mut self) -> bool {
        let Some(actual) = self.actual() else {
            return false;
        };
        if native_visible()
            || down(ffi::VK_ESCAPE as u32)
            || [0x10, 0x11, 0x12].into_iter().any(down)
        {
            return false;
        }
        if self.state.menu() {
            if !down(1) && !down(2) {
                self.menu_buttons_up = true;
            } else if self.menu_buttons_up && !panel::inside() {
                return false;
            }
        }
        let action = self.state.poll(now(), win(), actual, false);
        self.apply(action)
    }
}

thread_local! {
    // Never keep a RefCell borrow across USER32 calls; the window procedure
    // can receive synchronous notifications while creating or painting a window.
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn run(tray: HWND, event: impl FnOnce(Option<Session>) -> Option<Session>) {
    let seq = GENERATION.get().wrapping_add(1);
    GENERATION.set(seq);
    let prev = SESSION.take();
    let next = event(prev);
    if GENERATION.get() != seq {
        return;
    }
    if let Some(next) = next
        && unsafe { ffi::SetTimer(tray, TIMER, TICK, null()) } != 0
    {
        SESSION.set(Some(next));
        return;
    }
    unsafe {
        ffi::KillTimer(tray, TIMER);
    }
    panel::hide();
}

pub(crate) fn space(tray: HWND, before: Option<BeforeSwitch>) {
    run(tray, |old| {
        if native_visible() {
            return None;
        }
        let before = before?;
        let mut s = if let Some(mut prev) = old.filter(|v| v.state.hold() || v.state.pending()) {
            if before.target != prev.recipient {
                return None;
            }
            let actual = prev.actual()?;
            if prev.state.pending() {
                if actual != prev.state.selected {
                    return Some(prev);
                }
                Session::start(tray, before, false)?
            } else {
                prev.state.advance(actual);
                prev
            }
        } else {
            panel::hide();
            Session::start(tray, before, false)?
        };
        s.step().then_some(s)
    });
}

pub(crate) fn click(tray: HWND, prior: HWND) {
    run(tray, |old| {
        if old.is_some_and(|s| s.state.menu() || s.state.pending()) || native_visible() {
            return None;
        }
        let t = target(tray, prior)?;
        let before = BeforeSwitch {
            target: t,
            hkl: read(t)?,
        };
        let mut s = Session::start(tray, before, true)?;
        s.step().then_some(s)
    });
}

fn choose(tray: HWND, index: usize) {
    run(tray, |old| {
        let mut s = old?;
        if s.tray != tray || !s.state.menu() || native_visible() {
            return None;
        }
        let actual = s.actual()?;
        let action = s.state.choose(index, now(), actual);
        s.apply(action).then_some(s)
    });
}

pub(crate) fn timer(tray: HWND) {
    run(tray, |old| {
        let mut s = old?;
        (s.tray == tray && s.step()).then_some(s)
    });
}
pub(crate) fn close(tray: HWND) {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    SESSION.set(None);
    unsafe {
        ffi::KillTimer(tray, TIMER);
    }
    panel::hide();
}
pub(crate) fn shutdown(tray: HWND) {
    close(tray);
    panel::destroy();
}
