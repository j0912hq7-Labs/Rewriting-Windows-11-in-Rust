//! Non-activating HKL chooser for the installed 29716 desktop only.
//! Keep USER32 and the application authoritative. Never install a layout,
//! switch the system UI, move focus, synthesize input or load another shell.
//! Input methods that share an HKL are entries of their own (`methods`).
mod methods;
mod model;
mod panel;

use super::super::{
    desktop_actor, ffi, foreground, installation, is_quitting, is_shell_owner, start_keys::hook,
    taskbar, window_cycle::Window,
};
use super::{BeforeSwitch, REQUEST, Request, Target, read, target};
use ffi::HWND;
use methods::{Choice, Method};
use model::{Action, Selection, View, identity, unique};
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;

pub(crate) const TIMER: usize = 0x4716;
const TICK: u32 = 32;
/// How long the program in front before the click may take to come back.
const RETURN_MS: u64 = 600;

#[link(name = "Kernel32")]
unsafe extern "system" {
    fn GetLocaleInfoW(lcid: u32, code: u32, out: *mut u16, size: i32) -> i32;
    fn GetLocaleInfoEx(name: *const u16, code: u32, out: *mut u16, size: i32) -> i32;
}
#[link(name = "imm32.dll", kind = "raw-dylib", modifiers = "+verbatim")]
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

/// LOCALE_SLOCALIZEDDISPLAYNAME, in the user's existing display language.
fn language(id: usize, tag: Option<&str>) -> Option<String> {
    let mut text = [0u16; 256];
    // SAFETY: fixed-size local UTF-16 buffers with the stated lengths.
    let got = if let Some(name) = tag {
        unsafe { GetLocaleInfoEx(ffi::wide(name).as_ptr(), 2, text.as_mut_ptr(), 256) }
    } else {
        unsafe { GetLocaleInfoW(u32::from(id as u16), 2, text.as_mut_ptr(), 256) }
    };
    (2..=256)
        .contains(&got)
        .then(|| String::from_utf16_lossy(&text[..(got - 1) as usize]))
}

fn description(id: usize) -> String {
    let mut text = [0u16; 256];
    let tag = transient_tag(id);
    let name = language(id, tag.as_deref());
    let named = name.is_some();
    let lang = name.unwrap_or_else(|| format!("键盘 {:08X}", identity(id)));
    // For classic input methods the IME's own name is more useful than an
    // opaque handle. Do not derive a TSF profile name from an HKL.
    let n = unsafe { ImmGetDescriptionW(id, text.as_mut_ptr(), 256) } as usize;
    if (1..text.len()).contains(&n) {
        let ime = String::from_utf16_lossy(&text[..n]);
        if !ime.trim().is_empty() && !lang.contains(&ime) {
            return format!("{lang} · {ime}");
        }
    }
    let title = if let Some(tag) = tag {
        if named {
            format!("{lang} ({tag})")
        } else {
            tag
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

fn label(choice: Choice) -> String {
    let Some(method) = choice.method.and_then(Method::name) else {
        return description(choice.layout);
    };
    match language(choice.layout, None) {
        Some(lang) if !method.contains(&lang) => format!("{lang} · {method}"),
        _ => method,
    }
}

fn names(choices: &[Choice]) -> Rc<[String]> {
    let mut labels = choices.iter().map(|v| label(*v)).collect::<Vec<_>>();
    let mut counts = std::collections::HashMap::new();
    for label in &labels {
        *counts.entry(label.clone()).or_insert(0usize) += 1;
    }
    for (choice, label) in choices.iter().zip(&mut labels) {
        if counts.get(label).copied().unwrap_or(0) > 1 {
            *label = format!("{:08X} · {label}", identity(choice.layout));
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
/// Down now or since the last look: a key can be faster than the timer.
fn pressed(key: u32) -> bool {
    unsafe { ffi::GetAsyncKeyState(key as i32) != 0 }
}
fn win() -> bool {
    down(ffi::VK_LWIN) || down(ffi::VK_RWIN)
}
/// Escape since the last look. The hook keeps it from the program while the list of a click is
/// open. Everywhere else, and without the hook, the key state tells.
fn escaped() -> bool {
    let kept = hook::take_list_escape();
    pressed(ffi::VK_ESCAPE as u32) || kept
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
    choices: Vec<Choice>,
    labels: Rc<[String]>,
    state: Selection,
    menu_buttons_up: bool,
}

impl Session {
    fn start(tray: HWND, before: BeforeSwitch, menu: bool) -> Option<Self> {
        let top = foreground::window(foreground::current())?;
        let field = foreground::window(before.target.hwnd as HWND)?;
        let ids = loaded()?;
        let active = methods::active(before.hkl as u16);
        let choices = methods::listed(&ids, before.hkl, active, methods::enabled);
        let origin = methods::in_use(&choices, before.hkl, |_| active)?;
        let state = Selection::new(choices.len(), origin, before.at, menu)?;
        let fresh = Self {
            tray,
            top,
            field,
            recipient: before.target,
            labels: names(&choices),
            ids,
            choices,
            state,
            menu_buttons_up: false,
        };
        fresh.actual()?;
        // One from before the list doesn't count.
        escaped();
        Some(fresh)
    }

    /// The layout of the field, as long as nothing else has changed.
    fn layout(&self) -> Option<usize> {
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
        read(self.recipient)
    }

    fn entry(&self, layout: usize) -> Option<usize> {
        methods::in_use(&self.choices, layout, methods::active)
    }

    fn actual(&self) -> Option<usize> {
        let layout = self.layout()?;
        let now = self.entry(layout);
        if self.state.pending() {
            let state = &self.state;
            return methods::under_way(&self.choices, state.origin, state.selected, layout, now);
        }
        now
    }

    fn post(&self, index: usize) -> bool {
        let Some(&choice) = self.choices.get(index) else {
            return false;
        };
        let requested = choice.layout;
        // Not `actual`: here a change by somebody else counts as one.
        let current = || self.entry(self.layout()?);
        let Some(actual) = current() else {
            return false;
        };
        let h = self.recipient.hwnd as HWND;
        // Single asynchronous request, with explicit HKL (neither direction flag).
        // The foreground and desktop-actor guards remain in force up to the post.
        if actual != self.state.origin
            || self.choices[actual] == choice
            || loaded().as_ref() != Some(&self.ids)
            || native_visible()
            || !desktop_actor::destination(h)
            || current() != Some(actual)
        {
            return false;
        }
        if let Some(method) = choice.method {
            if let Err(error) = method.activate() {
                log::warn!("s2c-input: no switch to {method:?}: {error}");
                return false;
            }
            log::info!(
                "s2c-input: picker asked for {method:?} tid={}",
                self.recipient.tid
            );
            if identity(self.choices[actual].layout) == identity(requested) {
                return true;
            }
            // From another language, the field is asked for this one like for any other.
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
        if native_visible() || escaped() || [0x10, 0x11, 0x12].into_iter().any(down) {
            return false;
        }
        if self.state.menu() {
            if !down(1) && !down(2) {
                self.menu_buttons_up = true;
            } else if self.menu_buttons_up && !panel::inside() {
                return false;
            }
        }
        let now = now();
        if self.state.late(now) {
            log::info!("s2c-input: switch dropped, the desktop thread was busy");
        }
        let waiting = self.state.pending();
        let action = self.state.poll(now, win(), actual, false);
        if waiting && let Action::Show(result) = action {
            log::info!(
                "s2c-input: picker result={result:?} entry={} of {}",
                self.state.selected + 1,
                self.choices.len()
            );
        }
        self.apply(action)
    }
}

/// The taskbar can take the keyboard for the Start button. Because of that, a click anywhere on it
/// takes the program in front out of the foreground, even where the window procedure refuses the
/// activation. Windows Terminal then sometimes came back without its input method. So the taskbar
/// is a window that can't be activated while the pointer is over the input sign.
pub(crate) fn hover(tray: HWND, over: bool) {
    if !enabled() {
        return;
    }
    let bit = ffi::WS_EX_NOACTIVATE as isize;
    // SAFETY: a style bit of the taskbar window, which belongs to this thread.
    unsafe {
        let style = ffi::GetWindowLongPtrW(tray, ffi::GWL_EXSTYLE);
        let wanted = if over { style | bit } else { style & !bit };
        if wanted != style {
            ffi::SetWindowLongPtrW(tray, ffi::GWL_EXSTYLE, wanted);
        }
    }
}

/// The program that a click on the taskbar has just taken out of the foreground without putting
/// anybody there: a touch, or a click that came before the pointer was seen over the sign.
fn displaced(tray: HWND, prior: HWND) -> Option<Window> {
    let front = foreground::current();
    if front.is_null() || front == tray {
        foreground::window(prior)
    } else {
        None
    }
}

/// A displaced program gets its place back first, and the list opens when it has it.
#[derive(Clone, Copy)]
struct Returning {
    tray: HWND,
    program: Window,
    until: u64,
}

fn give_back(program: Window) {
    // SAFETY: a plain request. The click was the last input and came to this process, so Windows
    // grants it.
    unsafe { ffi::SetForegroundWindow(program.hwnd as HWND) };
}

impl Returning {
    fn start(tray: HWND, program: Window) -> Self {
        give_back(program);
        Self {
            tray,
            program,
            until: now().saturating_add(RETURN_MS),
        }
    }

    fn step(self, front: Option<Window>, now: u64) -> Option<Stage> {
        if front == Some(self.program) {
            return listed(self.tray, self.program.hwnd as HWND);
        }
        if now < self.until {
            return Some(Stage::Returning(self));
        }
        log::info!(
            "s2c-input: no list, hwnd={:#x} didn't come back to the front",
            self.program.hwnd
        );
        None
    }
}

enum Stage {
    Returning(Returning),
    Open(Session),
}

impl Stage {
    fn session(self) -> Option<Session> {
        match self {
            Self::Returning(_) => None,
            Self::Open(session) => Some(session),
        }
    }

    /// The list that a click opens. It stays until it is closed.
    fn is_list(&self) -> bool {
        matches!(self, Self::Open(session) if session.state.menu())
    }
}

thread_local! {
    // Never keep a RefCell borrow across USER32 calls; the window procedure
    // can receive synchronous notifications while creating or painting a window.
    static SESSION: RefCell<Option<Stage>> = const { RefCell::new(None) };
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn run(tray: HWND, event: impl FnOnce(Option<Stage>) -> Option<Stage>) {
    let seq = GENERATION.get().wrapping_add(1);
    GENERATION.set(seq);
    let prev = SESSION.take();
    let next = event(prev);
    if GENERATION.get() != seq {
        return;
    }
    hook::set_list(next.as_ref().is_some_and(Stage::is_list));
    if let Some(next) = next
        && unsafe { ffi::SetTimer(tray, TIMER, TICK, null()) } != 0
    {
        SESSION.set(Some(next));
        return;
    }
    hook::set_list(false);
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
        let old = old.and_then(Stage::session);
        let mut s = if let Some(mut prev) = old.filter(|v| v.state.hold() || v.state.pending()) {
            if before.target != prev.recipient {
                return None;
            }
            let actual = prev.actual()?;
            if prev.state.pending() {
                if actual != prev.state.selected {
                    return Some(Stage::Open(prev));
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
        s.step().then_some(Stage::Open(s))
    });
}

/// The list for the program in front.
fn listed(tray: HWND, prior: HWND) -> Option<Stage> {
    let t = target(tray, prior)?;
    let before = BeforeSwitch {
        target: t,
        hkl: read(t)?,
        at: now(),
    };
    let mut s = Session::start(tray, before, true)?;
    s.step().then_some(Stage::Open(s))
}

/// A left click on the indicator. `prior` was in front before it.
pub(crate) fn click(tray: HWND, prior: HWND) {
    run(tray, |old| {
        let again = old.is_some_and(|stage| {
            stage
                .session()
                .is_none_or(|s| s.state.menu() || s.state.pending())
        });
        let program = displaced(tray, prior);
        if again {
            if let Some(program) = program {
                give_back(program);
            }
            return None;
        }
        if native_visible() {
            return None;
        }
        if let Some(program) = program {
            return Some(Stage::Returning(Returning::start(tray, program)));
        }
        listed(tray, prior)
    });
}

fn choose(tray: HWND, index: usize) {
    run(tray, |old| {
        let mut s = old?.session()?;
        if s.tray != tray || !s.state.menu() || native_visible() {
            return None;
        }
        let actual = s.actual()?;
        let action = s.state.choose(index, now(), actual);
        s.apply(action).then_some(Stage::Open(s))
    });
}

pub(crate) fn timer(tray: HWND) {
    run(tray, |old| match old? {
        Stage::Returning(waiting) if waiting.tray == tray => {
            waiting.step(foreground::window(foreground::current()), now())
        }
        Stage::Open(mut s) => (s.tray == tray && s.step()).then_some(Stage::Open(s)),
        Stage::Returning(_) => None,
    });
}
pub(crate) fn close(tray: HWND) {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    SESSION.set(None);
    hook::set_list(false);
    unsafe {
        ffi::KillTimer(tray, TIMER);
    }
    panel::hide();
}
pub(crate) fn shutdown(tray: HWND) {
    close(tray);
    panel::destroy();
}
