//! The icons of other programs beside the clock, and what programs ask about the taskbar.
//!
//! `shell32.dll` turns `Shell_NotifyIcon`, `Shell_NotifyIconGetRect` and `SHAppBarMessage` into
//! `WM_COPYDATA` for `Shell_TrayWnd`. `dwData` tells them apart, and the answer goes back to the
//! caller. Windows and icons travel as 32 bits. The layouts are those of build 29716.
//!
//! All of it is written by other programs: a field that lies outside the data was not given.
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABM_ACTIVATE, ABM_GETTASKBARPOS, ABM_WINDOWPOSCHANGED, NIF_GUID, NIF_ICON,
    NIF_INFO, NIF_MESSAGE, NIF_REALTIME, NIF_SHOWTIP, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT, NIS_HIDDEN, NOTIFY_ICON_DATA_FLAGS,
    NOTIFY_ICON_MESSAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDBLCLK,
};

use super::super::ffi::{
    self, COPYDATASTRUCT, HICON, HWND, LPARAM, LRESULT, POINT, RECT, WM_CONTEXTMENU,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WPARAM,
};
use super::picture::Picture;
use super::{BarHit, TASKBAR, TaskbarState, bubble};

/// `dwData` of the three functions.
const APP_BAR: usize = 0;
const NOTIFY_ICON: usize = 1;
const ICON_PLACE: usize = 3;
const SIGNATURE: u32 = 0x3475_3423;
/// More than any of them sends.
const LONGEST: u32 = 0x1_0000;
/// The newest behaviour a program can ask for (`NOTIFYICON_VERSION_4`), and the first one that
/// tells it about a click with `NIN_SELECT` and `WM_CONTEXTMENU`.
const NEWEST_VERSION: u32 = 4;
const SELECT_VERSION: u32 = 3;
/// `NIN_SELECT` with `NINF_KEY`.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

type Guid = [u8; 16];

struct Data<'a>(&'a [u8]);

impl Data<'_> {
    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..)?.first_chunk().copied()
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn u64(&self, at: usize) -> Option<u64> {
        self.bytes(at).map(u64::from_le_bytes)
    }

    fn handle(&self, at: usize) -> Option<HWND> {
        self.u32(at).map(|value| value as usize as HWND)
    }

    fn guid(&self, at: usize) -> Option<Guid> {
        self.bytes(at).filter(|guid| *guid != [0; 16])
    }

    fn text(&self, at: usize, units: usize) -> Option<String> {
        let bytes = self.0.get(at..at + units * 2)?;
        let text: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        Some(ffi::from_wide_nul(&text))
    }
}

/// A GUID names an icon for good. Without one it is the window and a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Who {
    owner: HWND,
    id: u32,
    guid: Option<Guid>,
}

/// `NIF_INFO`: a short message to the user. Without a text it takes the last one back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub(super) title: String,
    pub(super) text: String,
    /// `NIIF_*`.
    pub(super) kind: u32,
    /// Belongs to the sender and is good until the answer.
    pub(super) picture: HICON,
}

/// One call of `Shell_NotifyIcon`.
struct Notice {
    call: NOTIFY_ICON_MESSAGE,
    who: Who,
    flags: u32,
    message: u32,
    picture: HICON,
    tip: Option<String>,
    /// `NIS_HIDDEN`, when the call says something about it.
    hidden: Option<bool>,
    version: u32,
    note: Option<Note>,
}

const fn has(flags: u32, flag: NOTIFY_ICON_DATA_FLAGS) -> bool {
    flags & flag.0 != 0
}

impl Notice {
    /// The signature, the call and a `NOTIFYICONDATAW` with 32-bit handles from offset 8.
    fn read(bytes: &[u8]) -> Option<Self> {
        let data = Data(bytes);
        if data.u32(0)? != SIGNATURE {
            return None;
        }
        let flags = data.u32(20)?;
        let given = |flag| has(flags, flag);
        Some(Self {
            call: NOTIFY_ICON_MESSAGE(data.u32(4)?),
            who: Who {
                owner: data.handle(12)?,
                id: data.u32(16)?,
                guid: given(NIF_GUID).then(|| data.guid(944)).flatten(),
            },
            flags,
            message: data.u32(24)?,
            picture: data.handle(28)?,
            // The first version of the structure has 64 characters.
            tip: given(NIF_TIP)
                .then(|| data.text(32, 128).or_else(|| data.text(32, 64)))
                .flatten(),
            hidden: given(NIF_STATE)
                .then(|| data.u32(288).zip(data.u32(292)))
                .flatten()
                .filter(|(_, mask)| mask & NIS_HIDDEN.0 != 0)
                .map(|(state, _)| state & NIS_HIDDEN.0 != 0),
            version: data.u32(808).unwrap_or(0),
            note: given(NIF_INFO)
                .then(|| data.text(296, 256))
                .flatten()
                .map(|text| Note {
                    title: data.text(812, 64).unwrap_or_default(),
                    text,
                    kind: data.u32(940).unwrap_or(0),
                    picture: data.handle(960).unwrap_or(null_mut()),
                }),
        })
    }
}

/// Where the events of an icon go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) who: Who,
    message: u32,
    version: u32,
}

impl Target {
    fn parameters(self, event: u32, at: POINT) -> (WPARAM, LPARAM) {
        let pair = |low: i32, high: i32| usize::from(low as u16) | (usize::from(high as u16) << 16);
        if self.version >= NEWEST_VERSION {
            (
                pair(at.x, at.y),
                pair(event as i32, self.who.id as i32) as LPARAM,
            )
        } else {
            (self.who.id as WPARAM, event as LPARAM)
        }
    }

    pub(super) fn tell(self, event: u32, at: POINT) {
        if self.message != 0 {
            let (w, l) = self.parameters(event, at);
            // SAFETY: a message without pointers. The window may be gone.
            unsafe {
                ffi::PostMessageW(self.who.owner, self.message, w, l);
            }
        }
    }
}

impl Target {
    /// Its program may take the foreground until the next input of the user. It is not taken for
    /// it: many ask whether their window is in front to decide between showing and hiding it.
    pub(super) fn may_come_forward(self) {
        let mut pid = 0;
        // SAFETY: writes one local integer. The permission is refused for a window that is gone.
        unsafe {
            ffi::GetWindowThreadProcessId(self.who.owner, &raw mut pid);
            ffi::AllowSetForegroundWindow(pid);
        }
    }

    #[cfg(test)]
    pub(super) fn sample(id: u32) -> Self {
        Self {
            who: Who {
                owner: 1 as HWND,
                id,
                guid: None,
            },
            message: 0x8001,
            version: 4,
        }
    }
}

/// What a program hears after the mouse message itself.
fn follow_up(version: u32, event: u32) -> Option<u32> {
    match event {
        WM_LBUTTONUP if version >= SELECT_VERSION => Some(NIN_SELECT),
        WM_RBUTTONUP if version >= SELECT_VERSION => Some(WM_CONTEXTMENU),
        _ => None,
    }
}

pub(super) struct Icon {
    target: Target,
    picture: Option<Picture>,
    tip: String,
    /// `NIF_SHOWTIP`: a program with the newest behaviour wants the usual tip all the same.
    usual_tip: bool,
    pub(super) hidden: bool,
}

impl Icon {
    fn new(who: Who) -> Self {
        Self {
            target: Target {
                who,
                message: 0,
                version: 0,
            },
            picture: None,
            tip: String::new(),
            usual_tip: false,
            hidden: false,
        }
    }

    /// Null when the program gave none.
    pub(super) fn picture(&self) -> HICON {
        self.picture.as_ref().map_or(null_mut(), Picture::icon)
    }

    /// Takes over what the call gives. Returns whether the taskbar looks different.
    fn update(&mut self, notice: &Notice) -> bool {
        let mut looks = false;
        if has(notice.flags, NIF_MESSAGE) {
            self.target.message = notice.message;
        }
        if has(notice.flags, NIF_ICON)
            && let Some(picture) = Picture::copy(notice.picture)
        {
            self.picture = Some(picture);
            looks = true;
        }
        if let Some(tip) = &notice.tip {
            self.tip.clone_from(tip);
        }
        if has(notice.flags, NIF_TIP) || has(notice.flags, NIF_SHOWTIP) {
            self.usual_tip = has(notice.flags, NIF_SHOWTIP);
        }
        if let Some(hidden) = notice.hidden {
            looks |= hidden != self.hidden;
            self.hidden = hidden;
        }
        looks
    }
}

/// What appears when the pointer rests on an icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Hint {
    Text(String),
    /// The program shows something of its own.
    Own(Target),
}

struct Outcome {
    answer: bool,
    looks: bool,
}

#[derive(Default)]
pub(super) struct Icons(Vec<Icon>);

impl Icons {
    pub(super) fn iter(&self) -> impl Iterator<Item = &Icon> {
        self.0.iter()
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn target(&self, index: usize) -> Option<Target> {
        self.0.get(index).map(|icon| icon.target)
    }

    pub(super) fn hint(&self, index: usize) -> Option<Hint> {
        let icon = self.0.get(index)?;
        if icon.target.version >= NEWEST_VERSION && !icon.usual_tip {
            return Some(Hint::Own(icon.target));
        }
        (!icon.tip.trim().is_empty()).then(|| Hint::Text(icon.tip.clone()))
    }

    /// Icons go with their window. Returns whether one did.
    pub(super) fn keep_living(&mut self, alive: impl Fn(HWND) -> bool) -> bool {
        let before = self.0.len();
        self.0.retain(|icon| alive(icon.target.who.owner));
        before != self.0.len()
    }

    fn find(&self, who: &Who) -> Option<usize> {
        if who.guid.is_some() {
            return self
                .0
                .iter()
                .position(|icon| icon.target.who.guid == who.guid);
        }
        let same = |icon: &Icon| {
            let other = icon.target.who;
            other.owner == who.owner && other.id == who.id
        };
        self.0
            .iter()
            .position(|icon| icon.target.who.guid.is_none() && same(icon))
            // Not every program repeats the GUID in its later calls.
            .or_else(|| self.0.iter().position(same))
    }

    fn get(&self, who: &Who) -> Option<&Icon> {
        self.0.get(self.find(who)?)
    }

    /// Windows says no to a second icon with the same name, and to any other call for an icon that
    /// is not there. Programs add their icon again when they hear that.
    fn apply(&mut self, notice: &Notice, alive: impl Fn(HWND) -> bool) -> Outcome {
        let known = self.find(&notice.who);
        let no = Outcome {
            answer: false,
            looks: false,
        };
        match (notice.call, known) {
            (NIM_ADD, _) if !alive(notice.who.owner) => no,
            (NIM_ADD, _) => {
                self.keep_living(alive);
                let known = self.find(&notice.who).filter(|&at| {
                    self.0[at].target.who.guid.is_some() == notice.who.guid.is_some()
                });
                let at = known.unwrap_or_else(|| {
                    self.0.push(Icon::new(notice.who));
                    self.0.len() - 1
                });
                self.0[at].update(notice);
                Outcome {
                    answer: known.is_none(),
                    looks: true,
                }
            }
            (NIM_MODIFY, Some(at)) => Outcome {
                answer: true,
                looks: self.0[at].update(notice),
            },
            (NIM_DELETE, Some(at)) => {
                self.0.remove(at);
                Outcome {
                    answer: true,
                    looks: true,
                }
            }
            (NIM_SETVERSION, Some(at)) if notice.version <= NEWEST_VERSION => {
                self.0[at].target.version = notice.version;
                Outcome {
                    answer: true,
                    looks: false,
                }
            }
            (NIM_SETFOCUS, Some(_)) => Outcome {
                answer: true,
                looks: false,
            },
            _ => no,
        }
    }
}

fn with_state<T>(work: impl FnOnce(&mut TaskbarState) -> T) -> Option<T> {
    TASKBAR.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(work))
}

fn is_window(hwnd: HWND) -> bool {
    // SAFETY: only asks whether the handle names a window.
    unsafe { ffi::IsWindow(hwnd) != 0 }
}

/// The shell itself and the parts of Windows whose icons this taskbar has already.
fn has_no_icon_here(owner: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: writes one local integer.
    unsafe {
        ffi::GetWindowThreadProcessId(owner, &raw mut pid);
    }
    pid == std::process::id()
        || match ffi::query_process_image_basename_lower(pid).as_deref() {
            Some("shellappruntime.exe") => true,
            // Keep the icon of the other task manager on a side-by-side Windows client.
            Some("taskmgr.exe") => !super::super::installation::coexisting(),
            Some("argus.exe") => super::super::installation::coexisting(),
            _ => false,
        }
}

fn notify_icon(tray: HWND, data: &[u8]) -> bool {
    let Some(notice) = Notice::read(data) else {
        return false;
    };
    let known = with_state(|st| st.tray_icons.get(&notice.who).map(|icon| icon.target)).flatten();
    if known.is_none() && has_no_icon_here(notice.who.owner) {
        return true;
    }
    let Some((outcome, sender)) = with_state(|st| {
        let outcome = st.tray_icons.apply(&notice, is_window);
        let icon = notice
            .note
            .as_ref()
            .and_then(|_| st.tray_icons.get(&notice.who));
        (
            outcome,
            icon.map(|icon| (icon.target, Picture::copy(icon.picture()))),
        )
    }) else {
        return false;
    };
    if outcome.looks {
        // SAFETY: asks for a repaint of a window of this thread.
        unsafe {
            ffi::InvalidateRect(tray, null(), 0);
        }
    }
    if notice.tip.is_some() {
        bubble::text_changed(tray);
    }
    if let Some((from, picture)) = sender
        && let Some(note) = notice.note
    {
        bubble::message(tray, from, note, picture, has(notice.flags, NIF_REALTIME));
    }
    if notice.call == NIM_DELETE
        && let Some(gone) = known
    {
        bubble::withdraw(tray, gone);
    }
    outcome.answer
}

/// The corner and the size of a place on the screen, two 16-bit numbers each.
fn describe(question: u32, corner: POINT, width: i32, height: i32) -> Option<u32> {
    const CORNER: u32 = 1;
    const SIZE: u32 = 2;
    let pair = |low: i32, high: i32| u32::from(low as u16) | (u32::from(high as u16) << 16);
    match question {
        CORNER => Some(pair(corner.x, corner.y)),
        SIZE => Some(pair(width, height)),
        _ => None,
    }
}

/// `Shell_NotifyIconGetRect`.
fn icon_place(tray: HWND, bytes: &[u8]) -> Option<u32> {
    let data = Data(bytes);
    if data.u32(0)? != SIGNATURE {
        return None;
    }
    let question = data.u32(4)?;
    let who = Who {
        owner: data.handle(16)?,
        id: data.u32(20)?,
        guid: data.guid(24),
    };
    let mut corner = POINT::default();
    // SAFETY: our own window. An icon that has just come gets its place with the next paint.
    unsafe {
        ffi::UpdateWindow(tray);
        ffi::ClientToScreen(tray, &raw mut corner);
    }
    let place = with_state(|st| {
        let index = st.tray_icons.find(&who)?;
        let hit = |hit: &BarHit| matches!(hit, BarHit::ThirdPartyTray(at) if *at == index);
        st.hits
            .iter()
            .find(|(_, item)| hit(item))
            .map(|(rect, _)| *rect)
    })??;
    let corner = POINT {
        x: corner.x + place.left,
        y: corner.y + place.top,
    };
    describe(question, corner, place.width(), place.height())
}

/// The shared memory of `shlwapi.dll`, by name: the import library of shell32 for MinGW claims
/// these two names as well, and a program linked to that does not start.
fn write_shared(memory: u64, owner: u32, answer: &[u8]) -> bool {
    type Lock = unsafe extern "system" fn(*mut c_void, u32) -> *mut c_void;
    type Unlock = unsafe extern "system" fn(*const c_void) -> i32;
    let library = ffi::wide("shlwapi.dll");
    // SAFETY: the types are those of the documented functions. The sender made the memory with the
    // length of its question, and a mapping is never shorter than a page.
    unsafe {
        let library = ffi::LoadLibraryExW(
            library.as_ptr(),
            null_mut(),
            ffi::LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if library.is_null() {
            return false;
        }
        let lock = ffi::GetProcAddress(library, c"SHLockShared".as_ptr());
        let unlock = ffi::GetProcAddress(library, c"SHUnlockShared".as_ptr());
        if lock.is_null() || unlock.is_null() {
            return false;
        }
        let lock = std::mem::transmute::<*const c_void, Lock>(lock);
        let unlock = std::mem::transmute::<*const c_void, Unlock>(unlock);
        let place = lock(memory as usize as *mut c_void, owner);
        if place.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(answer.as_ptr(), place.cast(), answer.len());
        unlock(place);
    }
    true
}

/// `SHAppBarMessage`: an `APPBARDATA` with a 32-bit window, the question, and shared memory for
/// the answer. Bars of other programs are not docked here, which `ABM_NEW` says with 0.
fn app_bar(tray: HWND, bytes: &[u8]) -> Option<bool> {
    const LENGTH: usize = 0x28;
    let data = Data(bytes);
    match data.u32(LENGTH)? {
        ABM_GETTASKBARPOS => {
            let mut answer: [u8; LENGTH] = data.bytes(0)?;
            let (shared, owner) = (data.u64(0x30)?, data.u64(0x38)? as u32);
            // The memory was made for this process, or it is not from `shell32.dll`.
            if owner != std::process::id() {
                return None;
            }
            let mut bar = RECT::default();
            // SAFETY: our own window and a rectangle of our own.
            if unsafe { ffi::GetWindowRect(tray, &raw mut bar) } == 0 {
                return None;
            }
            let fields = [
                (4, tray as usize as u32),
                (12, ABE_BOTTOM),
                (16, bar.left as u32),
                (20, bar.top as u32),
                (24, bar.right as u32),
                (28, bar.bottom as u32),
            ];
            for (at, value) in fields {
                answer[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
            Some(write_shared(shared, owner, &answer))
        }
        ABM_ACTIVATE | ABM_WINDOWPOSCHANGED => Some(true),
        _ => Some(false),
    }
}

/// `WM_COPYDATA` for the taskbar.
pub(super) fn receive(tray: HWND, message: &COPYDATASTRUCT) -> LRESULT {
    if message.lp_data.is_null() || message.cb_data > LONGEST {
        return 0;
    }
    // SAFETY: USER32 keeps its copy of the data for the length of this message.
    let data = unsafe {
        std::slice::from_raw_parts(message.lp_data.cast::<u8>(), message.cb_data as usize)
    };
    match message.dw_data {
        APP_BAR => app_bar(tray, data).unwrap_or(false).into(),
        NOTIFY_ICON => notify_icon(tray, data).into(),
        ICON_PLACE => icon_place(tray, data).unwrap_or(0) as LRESULT,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Move,
    Press,
    Release,
}

const fn step(event: u32) -> Option<Step> {
    match event {
        WM_MOUSEMOVE => Some(Step::Move),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN
        | WM_MBUTTONDBLCLK => Some(Step::Press),
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => Some(Step::Release),
        _ => None,
    }
}

/// Who hears of a mouse message, and whether the taskbar itself has nothing to do with it.
/// `over` is the icon under the pointer and `pressed` the one that the last press was for.
fn route(
    step: Step,
    event: u32,
    over: Option<Target>,
    pressed: &mut Option<Who>,
) -> (Option<Target>, bool) {
    match step {
        Step::Move => (over, false),
        Step::Press => {
            *pressed = over.map(|icon| icon.who);
            (over, over.is_some())
        }
        Step::Release => {
            let began = pressed.take();
            // A menu that was open can have taken the press of the right button.
            let alone = began.is_none() && event == WM_RBUTTONUP;
            let icon = over.filter(|icon| alone || began == Some(icon.who));
            (icon, began.is_some() || icon.is_some())
        }
    }
}

/// What a program hears when somebody uses its icon with the keyboard. One that asked for no
/// newer behaviour only knows the mouse.
const fn key_events(version: u32, menu: bool) -> &'static [u32] {
    match (version >= SELECT_VERSION, menu) {
        (true, false) => &[NIN_KEYSELECT],
        (true, true) => &[WM_CONTEXTMENU],
        (false, false) => &[WM_LBUTTONDOWN, WM_LBUTTONUP],
        (false, true) => &[WM_RBUTTONDOWN, WM_RBUTTONUP],
    }
}

/// Enter or the menu key on an icon. `middle` is the place of the icon on the taskbar.
pub(super) fn by_key(tray: HWND, index: usize, middle: POINT, menu: bool) {
    let Some(icon) = with_state(|st| st.tray_icons.target(index)).flatten() else {
        return;
    };
    let mut at = middle;
    // SAFETY: our own window.
    unsafe {
        ffi::ClientToScreen(tray, &raw mut at);
    }
    icon.may_come_forward();
    for event in key_events(icon.version, menu) {
        icon.tell(*event, at);
    }
}

/// Hands a mouse message on the taskbar to the program of the icon under the pointer. True when
/// the taskbar has nothing else to do with it.
pub(super) fn mouse(tray: HWND, event: u32, l: LPARAM) -> bool {
    let Some(step) = step(event) else {
        return false;
    };
    let (x, y) = (i32::from(l as i16), i32::from((l >> 16) as i16));
    let Some((icon, taken)) = with_state(|st| {
        let over = st
            .hits
            .iter()
            .find(|(rect, _)| rect.contains(x, y))
            .and_then(|(_, hit)| match hit {
                BarHit::ThirdPartyTray(index) => st.tray_icons.target(*index),
                _ => None,
            });
        route(step, event, over, &mut st.tray_press)
    }) else {
        return false;
    };
    if step == Step::Press {
        bubble::moved(tray, false);
    }
    if let Some(icon) = icon {
        if step == Step::Press {
            super::start_menu::hide();
            super::flyouts::hide();
        }
        if step != Step::Move {
            icon.may_come_forward();
        }
        let mut at = POINT { x, y };
        // SAFETY: our own window.
        unsafe {
            ffi::ClientToScreen(tray, &raw mut at);
        }
        icon.tell(event, at);
        if let Some(next) = follow_up(icon.version, event) {
            icon.tell(next, at);
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTH: usize = 964;

    fn put(data: &mut [u8], at: usize, value: u32) {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_text(data: &mut [u8], at: usize, text: &str) {
        for (i, unit) in text.encode_utf16().enumerate() {
            data[at + i * 2..at + i * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
    }

    fn call(call: NOTIFY_ICON_MESSAGE, owner: u32, id: u32, flags: u32) -> Vec<u8> {
        let mut data = vec![0; LENGTH];
        for (at, value) in [
            (0, SIGNATURE),
            (4, call.0),
            (8, 956),
            (12, owner),
            (16, id),
            (20, flags),
        ] {
            put(&mut data, at, value);
        }
        data
    }

    fn apply(icons: &mut Icons, data: &[u8]) -> bool {
        icons.apply(&Notice::read(data).unwrap(), |_| true).answer
    }

    #[test]
    fn the_keyboard_is_a_key_for_new_programs_and_a_click_for_old_ones() {
        assert_eq!(key_events(4, false), [NIN_KEYSELECT]);
        assert_eq!(key_events(3, true), [WM_CONTEXTMENU]);
        assert_eq!(key_events(0, false), [WM_LBUTTONDOWN, WM_LBUTTONUP]);
        assert_eq!(key_events(0, true), [WM_RBUTTONDOWN, WM_RBUTTONUP]);
        assert_eq!(NIN_KEYSELECT, 0x401);
    }

    #[test]
    fn every_field_comes_from_its_place() {
        let mut data = call(NIM_ADD, 0x10_abcd, 7, 0xff);
        put(&mut data, 24, 0x8001);
        put(&mut data, 28, 0x55);
        put_text(&mut data, 32, "下载 40%\n剩余 2 分钟");
        put(&mut data, 288, 1);
        put(&mut data, 292, 1);
        put_text(&mut data, 296, "完成");
        put(&mut data, 808, 4);
        put_text(&mut data, 812, "下载");
        put(&mut data, 940, 2);
        data[944] = 9;
        put(&mut data, 960, 0x66);
        let notice = Notice::read(&data).unwrap();
        assert_eq!(notice.call, NIM_ADD);
        let mut guid = [0; 16];
        guid[0] = 9;
        let who = Who {
            owner: 0x10_abcd as HWND,
            id: 7,
            guid: Some(guid),
        };
        assert_eq!(notice.who, who);
        assert_eq!(
            (notice.message, notice.picture as usize, notice.version),
            (0x8001, 0x55, 4)
        );
        assert_eq!(notice.tip.as_deref(), Some("下载 40%\n剩余 2 分钟"));
        assert_eq!(notice.hidden, Some(true));
        let note = notice.note.unwrap();
        assert_eq!((note.title.as_str(), note.text.as_str()), ("下载", "完成"));
        assert_eq!((note.kind, note.picture as usize), (2, 0x66));
    }

    thread_local! {
        static HEARD: std::cell::RefCell<Vec<(usize, Vec<u8>)>> = const {
            std::cell::RefCell::new(Vec::new())
        };
    }

    // SAFETY: the procedure of the taskbar in the next test.
    unsafe extern "system" fn listen(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg != ffi::WM_COPYDATA {
            // SAFETY: passed on from USER32.
            return unsafe { ffi::DefWindowProcW(h, msg, w, l) };
        }
        // SAFETY: USER32 keeps the structure and its data for the length of this message.
        let (sent, data) = unsafe {
            let sent = &*(l as *const COPYDATASTRUCT);
            let data = std::slice::from_raw_parts(sent.lp_data.cast::<u8>(), sent.cb_data as usize);
            (sent, data)
        };
        HEARD.with_borrow_mut(|heard| heard.push((sent.dw_data, data.to_vec())));
        match sent.dw_data {
            APP_BAR => receive(h, sent),
            ICON_PLACE => {
                let corner = POINT { x: -40, y: 1041 };
                let question = Data(data).u32(4).unwrap();
                describe(question, corner, 26, 32).unwrap() as LRESULT
            }
            _ => 1,
        }
    }

    /// The data as the libraries of Windows write them, and their reading of the answers.
    #[test]
    fn shell32_and_this_module_understand_each_other() {
        use super::super::stage;
        use windows::Win32::Foundation::{HWND as WinHandle, RECT as WinRect};
        use windows::Win32::UI::Shell::{
            ABM_GETSTATE, ABM_NEW, APPBARDATA, NIIF_WARNING, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
            SHAppBarMessage, Shell_NotifyIconGetRect, Shell_NotifyIconW,
        };
        use windows::Win32::UI::WindowsAndMessaging::{IDI_WARNING, LoadIconW};
        use windows::core::GUID;

        fn put(target: &mut [u16], text: &str) {
            for (unit, place) in text.encode_utf16().zip(target) {
                *place = unit;
            }
        }
        let Some(tray) = stage::Tray::new(listen) else {
            return;
        };
        let owner = stage::window("s2c-tray-program");
        let guid = GUID::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
        // SAFETY: a shared icon of the system.
        let icon = unsafe { LoadIconW(None, IDI_WARNING) }.unwrap();
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: WinHandle(owner),
            uID: 0x1_0007,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_STATE | NIF_INFO | NIF_GUID,
            uCallbackMessage: 0x8005,
            hIcon: icon,
            dwState: NIS_HIDDEN,
            dwStateMask: NIS_HIDDEN,
            dwInfoFlags: NIIF_WARNING,
            guidItem: guid,
            hBalloonIcon: icon,
            ..Default::default()
        };
        put(&mut data.szTip, "提示 tip");
        put(&mut data.szInfo, "正文 text");
        put(&mut data.szInfoTitle, "标题 title");
        // SAFETY: complete structures of our own.
        assert!(unsafe { Shell_NotifyIconW(NIM_ADD, &raw const data) }.as_bool());
        let heard = HEARD.take();
        let (kind, bytes) = heard.last().unwrap();
        assert_eq!(*kind, NOTIFY_ICON);
        let notice = Notice::read(bytes).unwrap();
        assert_eq!(notice.call, NIM_ADD);
        // SAFETY: a GUID is 16 bytes without padding.
        let guid_bytes = unsafe { std::mem::transmute::<GUID, [u8; 16]>(guid) };
        assert_eq!(
            notice.who,
            Who {
                owner,
                id: 0x1_0007,
                guid: Some(guid_bytes)
            }
        );
        assert_eq!((notice.message, notice.hidden), (0x8005, Some(true)));
        assert!(Picture::copy(notice.picture).is_some());
        assert_eq!(notice.tip.as_deref(), Some("提示 tip"));
        let note = notice.note.unwrap();
        assert_eq!(
            (note.title.as_str(), note.text.as_str()),
            ("标题 title", "正文 text")
        );
        assert_eq!(note.kind, NIIF_WARNING.0);
        assert!(Picture::copy(note.picture).is_some());

        data.Anonymous.uVersion = NEWEST_VERSION;
        // SAFETY: as above.
        assert!(unsafe { Shell_NotifyIconW(NIM_SETVERSION, &raw const data) }.as_bool());
        let heard = HEARD.take();
        assert_eq!(
            Notice::read(&heard.last().unwrap().1).unwrap().version,
            NEWEST_VERSION
        );

        let who = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: WinHandle(owner),
            uID: 0x1_0007,
            guidItem: guid,
        };
        // SAFETY: as above.
        let place = unsafe { Shell_NotifyIconGetRect(&raw const who) }.unwrap();
        assert_eq!(
            place,
            WinRect {
                left: -40,
                top: 1041,
                right: -14,
                bottom: 1073
            }
        );
        for (_, bytes) in HEARD.take() {
            let data = Data(&bytes);
            assert_eq!(data.u32(0), Some(SIGNATURE));
            assert_eq!(
                (data.handle(16), data.u32(20)),
                (Some(owner), Some(0x1_0007))
            );
            assert_eq!(data.guid(24), Some(guid_bytes));
        }

        let mut bar = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..APPBARDATA::default()
        };
        // SAFETY: as above. The state is a plain number.
        unsafe {
            assert_eq!(SHAppBarMessage(ABM_GETTASKBARPOS, &raw mut bar), 1);
            assert_eq!((bar.hWnd.0, bar.uEdge), (tray.hwnd, ABE_BOTTOM));
            assert_eq!(
                bar.rc,
                WinRect {
                    left: 10,
                    top: 20,
                    right: 310,
                    bottom: 60
                }
            );
            assert_eq!(SHAppBarMessage(ABM_GETSTATE, &raw mut bar), 0);
            bar.hWnd = WinHandle(owner);
            assert_eq!(SHAppBarMessage(ABM_NEW, &raw mut bar), 0);
            ffi::DestroyWindow(owner);
        }
    }

    #[test]
    fn short_or_foreign_data_gives_nothing_instead_of_a_crash() {
        let mut data = call(NIM_ADD, 1, 1, 0xff);
        for length in 0..=LENGTH {
            let notice = Notice::read(&data[..length]);
            assert_eq!(notice.is_some(), length >= 32, "{length}");
            if let Some(notice) = notice {
                assert_eq!(notice.tip.is_some(), length >= 32 + 128);
                assert_eq!(notice.note.is_some(), length >= 296 + 512);
            }
        }
        for length in 0..0x40 {
            assert_eq!(
                app_bar(null_mut(), &data[..length]).is_some(),
                length >= 0x2c
            );
            assert_eq!(icon_place(null_mut(), &data[..length]), None);
        }
        put(&mut data, 0, SIGNATURE + 1);
        assert!(Notice::read(&data).is_none());
        // Every character set: no terminating zero needed.
        assert_eq!(Data(&[0x41, 0, 0x42, 0]).text(0, 2).as_deref(), Some("AB"));
    }

    #[test]
    fn windows_answers_no_for_an_icon_that_is_not_there_and_for_a_second_one() {
        let mut icons = Icons::default();
        for missing in [NIM_MODIFY, NIM_DELETE, NIM_SETVERSION, NIM_SETFOCUS] {
            assert!(!apply(&mut icons, &call(missing, 1, 1, 0)));
        }
        assert!(apply(&mut icons, &call(NIM_ADD, 1, 1, 1)));
        assert!(!apply(&mut icons, &call(NIM_ADD, 1, 1, 1)));
        assert!(apply(&mut icons, &call(NIM_ADD, 1, 2, 1)));
        assert!(apply(&mut icons, &call(NIM_ADD, 2, 1, 1)));
        assert_eq!(icons.len(), 3);
        for there in [NIM_MODIFY, NIM_SETVERSION, NIM_SETFOCUS, NIM_DELETE] {
            assert!(apply(&mut icons, &call(there, 1, 1, 0)));
        }
        assert!(!apply(&mut icons, &call(NIM_MODIFY, 1, 1, 0)));
        let mut newer = call(NIM_SETVERSION, 1, 2, 0);
        put(&mut newer, 808, 5);
        assert!(!apply(&mut icons, &newer));
        assert!(!apply(&mut icons, &call(NOTIFY_ICON_MESSAGE(9), 1, 2, 0)));
        // A window that is gone gets none, and takes its own along.
        let add = Notice::read(&call(NIM_ADD, 3, 1, 1)).unwrap();
        assert!(!icons.apply(&add, |_| false).answer);
        assert!(icons.apply(&add, |owner| owner as usize == 3).answer);
        assert_eq!(icons.len(), 1);
    }

    #[test]
    fn a_guid_is_the_name_of_an_icon() {
        let with = |kind, owner, byte: u8| {
            let mut data = call(kind, owner, 0, NIF_GUID.0 | NIF_TIP.0);
            data[950] = byte;
            put_text(&mut data, 32, &format!("tip {byte}"));
            data
        };
        let mut icons = Icons::default();
        assert!(apply(&mut icons, &with(NIM_ADD, 1, 5)));
        assert!(
            apply(&mut icons, &with(NIM_ADD, 1, 6)),
            "same window and number, another icon"
        );
        assert!(
            !apply(&mut icons, &with(NIM_ADD, 9, 6)),
            "the name is taken"
        );
        assert_eq!(icons.len(), 2);
        assert_eq!(icons.0[1].tip, "tip 6");
        // An icon without a name beside them, and a call that leaves the name out.
        assert!(apply(&mut icons, &call(NIM_ADD, 1, 0, 0)));
        assert_eq!(
            icons.find(&Who {
                owner: 1 as HWND,
                id: 0,
                guid: None
            }),
            Some(2)
        );
        assert!(apply(&mut icons, &call(NIM_DELETE, 1, 0, 0)));
        assert_eq!(
            icons.find(&Who {
                owner: 1 as HWND,
                id: 0,
                guid: None
            }),
            Some(0)
        );
        assert!(apply(&mut icons, &with(NIM_DELETE, 77, 5)));
        assert_eq!(icons.len(), 1);
        // The program ended without a word and starts again.
        let again = Notice::read(&with(NIM_ADD, 2, 6)).unwrap();
        assert!(icons.apply(&again, |owner| owner as usize == 2).answer);
        assert_eq!(icons.len(), 1);
    }

    #[test]
    fn a_change_leaves_the_rest_as_it_was() {
        let mut icons = Icons::default();
        let mut data = call(NIM_ADD, 1, 1, NIF_MESSAGE.0 | NIF_TIP.0 | NIF_STATE.0);
        put(&mut data, 24, 0x8001);
        put_text(&mut data, 32, "first");
        put(&mut data, 288, 1);
        put(&mut data, 292, 1);
        assert!(apply(&mut icons, &data));
        assert!(icons.0[0].hidden);
        // Another bit of the state says nothing about this one.
        let mut data = call(NIM_MODIFY, 1, 1, NIF_STATE.0);
        put(&mut data, 292, 2);
        assert!(apply(&mut icons, &data));
        assert!(icons.0[0].hidden);
        assert_eq!(
            (icons.0[0].tip.as_str(), icons.0[0].target.message),
            ("first", 0x8001)
        );
        put(&mut data, 292, 3);
        let shown = icons.apply(&Notice::read(&data).unwrap(), |_| true);
        assert!(shown.looks && !icons.0[0].hidden);
        let mut data = call(NIM_MODIFY, 1, 1, NIF_TIP.0);
        put_text(&mut data, 32, "second");
        let tip = icons.apply(&Notice::read(&data).unwrap(), |_| true);
        assert!(tip.answer && !tip.looks, "a tip alone needs no paint");
        assert_eq!(icons.hint(0), Some(Hint::Text("second".into())));
    }

    #[test]
    fn the_newest_behaviour_draws_its_own_tip_unless_it_asks_for_ours() {
        let mut icons = Icons::default();
        assert!(apply(&mut icons, &call(NIM_ADD, 1, 1, NIF_MESSAGE.0)));
        assert_eq!(icons.hint(0), None, "nothing to say");
        let mut data = call(NIM_MODIFY, 1, 1, NIF_TIP.0);
        put_text(&mut data, 32, "tip");
        assert!(apply(&mut icons, &data));
        for version in [3, 4] {
            let mut set = call(NIM_SETVERSION, 1, 1, 0);
            put(&mut set, 808, version);
            assert!(apply(&mut icons, &set));
            let own = matches!(icons.hint(0), Some(Hint::Own(_)));
            assert_eq!(own, version == 4);
        }
        put(&mut data, 20, NIF_TIP.0 | NIF_SHOWTIP.0);
        assert!(apply(&mut icons, &data));
        assert_eq!(icons.hint(0), Some(Hint::Text("tip".into())));
        assert_eq!(icons.hint(1), None);
    }

    fn icon(id: u32, version: u32) -> Target {
        Target {
            version,
            ..Target::sample(id)
        }
    }

    #[test]
    fn clicks_arrive_as_windows_sends_them() {
        for version in [0, 3, 4] {
            let new = version >= 3;
            assert_eq!(follow_up(version, WM_LBUTTONUP), new.then_some(NIN_SELECT));
            assert_eq!(
                follow_up(version, WM_RBUTTONUP),
                new.then_some(WM_CONTEXTMENU)
            );
            for quiet in [
                WM_LBUTTONDOWN,
                WM_LBUTTONDBLCLK,
                WM_RBUTTONDOWN,
                WM_MBUTTONUP,
            ] {
                assert_eq!(follow_up(version, quiet), None);
            }
        }
        let at = POINT { x: -3, y: 1070 };
        assert_eq!(
            icon(0x1_0007, 3).parameters(WM_LBUTTONUP, at),
            (0x1_0007, 0x202)
        );
        assert_eq!(
            icon(0x1_0007, 4).parameters(NIN_SELECT, at),
            (0x042e_fffd, 0x0007_0400)
        );
    }

    #[test]
    fn a_click_belongs_to_the_icon_where_it_began() {
        let (one, two) = (icon(1, 4), icon(2, 4));
        let mut pressed = None;
        let mut go = |event, over| route(step(event).unwrap(), event, over, &mut pressed);
        // Press, release, and the second click of a double click.
        for press in [WM_LBUTTONDOWN, WM_LBUTTONDBLCLK] {
            assert_eq!(go(press, Some(one)), (Some(one), true));
            assert_eq!(go(WM_LBUTTONUP, Some(one)), (Some(one), true));
        }
        assert_eq!(
            go(WM_LBUTTONUP, Some(one)),
            (None, false),
            "a drag from elsewhere"
        );
        assert_eq!(go(WM_LBUTTONDOWN, Some(one)), (Some(one), true));
        assert_eq!(go(WM_LBUTTONUP, Some(two)), (None, true));
        assert_eq!(go(WM_LBUTTONDOWN, Some(one)), (Some(one), true));
        assert_eq!(go(WM_LBUTTONUP, None), (None, true));
        // The buttons of the taskbar itself.
        assert_eq!(go(WM_LBUTTONDOWN, None), (None, false));
        assert_eq!(go(WM_LBUTTONUP, None), (None, false));
        assert_eq!(go(WM_RBUTTONUP, None), (None, false));
        // The press went to a menu that was open.
        assert_eq!(go(WM_RBUTTONUP, Some(two)), (Some(two), true));
        // Moving is news for both.
        assert_eq!(go(WM_MOUSEMOVE, Some(two)), (Some(two), false));
        assert_eq!(step(WM_CONTEXTMENU), None);
    }
}
