//! What is let go on the desktop, and its own icons dragged to other windows.
//!
//! The desktop takes what a folder window takes, by the same rules (`explorer/drop_policy.rs`), and
//! brings it in the same way ([`Bring`]). Its own icons move about on it as before. Let go on
//! another icon they go there, and over a window of another program the drag goes on in Windows.
//!
//! This is the thread of the taskbar and of Start as well. Nothing here waits for a disk or for
//! another program without serving their windows meanwhile ([`shell_loop::wait_for`]). A program
//! names what it drags as the pointer comes in, which is quick. It is asked again once the button
//! is let go, because some make their files only then.
//!
//! What another program drags is always reported to it as copied, whatever was done: the files are
//! moved from here, and a program told that they were moved may delete them.

mod target;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(in crate::s2c_shell) use tests::expected_in;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::Duration;

use arke_platform::types::DragOffers;
use arke_platform::windows::fileops::{self, DragOutcome};
use arke_platform::windows::virtual_drop::{ComThread, VirtualDrop};
use arke_platform::windows::{dragimage, icons, program_drop, shell_drop};
use parking_lot::Mutex;
use windows::Win32::System::Com::IDataObject;
use windows::core::AgileReference;

use super::super::desktop_layout::{self, Grid};
use super::super::ffi::{self, HWND, POINT};
use super::super::file_commands::{self, Bring};
use super::super::{l10n, launch, shell_loop};
use super::{DesktopState, DesktopTarget, MouseMode, Record};
use crate::explorer::drop_policy::{
    Allowed, Button, Choice, Dest, DestKind, DragDefault, DropDecision, DropInput, Folders, Keys,
    Offers, Op, Payload, Role, Source, Target, Transfer, Zone, decide,
};
use crate::explorer::{
    Lead, already_in, common_volume, dest_kind, find_shortcut_target, hold_temp_drop,
    in_temp_folder, is_shortcut, runs_dropped_files, useful_drop, volume,
};
pub(super) use target::{listen, stop};

/// A drop asks with a menu, which opens once the drop is over.
pub(super) const ASK: u32 = ffi::WM_APP + 0x26a;
/// New items of the desktop have their places ([`expect`]).
pub(super) const LANDED: u32 = ffi::WM_APP + 0x26b;

/// How long a drop waits to learn where the shortcut leads that it was let go on.
const READING: Duration = Duration::from_secs(10);
/// The count on the picture of several dragged icons: the blue of a selection.
const BADGE: [u8; 3] = [0x00, 0x78, 0xd7];

/// What is under the pointer of a drag.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    /// Goes into this folder.
    Folder(PathBuf),
    /// Is opened with this program.
    Program(PathBuf),
    /// A shortcut that has not been read yet.
    Unread(PathBuf),
    /// A shortcut to a folder that is gone.
    Broken,
    Bin,
    /// An icon that takes nothing.
    Nothing,
}

impl Place {
    /// `icon` for a drag, or the empty desktop, which shows the folder `desktop`. `lead` tells where
    /// a shortcut leads, as soon as that is known.
    fn of(
        icon: Option<&DesktopTarget>,
        desktop: &Path,
        lead: impl FnOnce(&Path) -> Option<Lead>,
    ) -> Self {
        match icon {
            None => Self::Folder(desktop.to_path_buf()),
            Some(DesktopTarget::UserFolder(folder)) => Self::Folder(PathBuf::from(folder)),
            Some(DesktopTarget::Dir(folder)) => Self::Folder(folder.clone()),
            Some(DesktopTarget::RecycleBin) => Self::Bin,
            Some(DesktopTarget::ThisPc | DesktopTarget::Network | DesktopTarget::ControlPanel) => {
                Self::Nothing
            }
            Some(DesktopTarget::File(file)) if is_shortcut(file) => {
                Self::led(file.clone(), lead(file))
            }
            Some(DesktopTarget::File(file)) => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                if runs_dropped_files(&name) {
                    Self::Program(file.clone())
                } else if file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                {
                    // A folder window puts it into the archive. Beside it would be a surprise.
                    Self::Nothing
                } else {
                    // Behind any other file is the desktop.
                    Self::Folder(desktop.to_path_buf())
                }
            }
        }
    }

    /// The shortcut `link`, which leads to `lead`.
    fn led(link: PathBuf, lead: Option<Lead>) -> Self {
        match lead {
            None => Self::Unread(link),
            Some(Lead::Folder(folder)) => Self::Folder(folder),
            Some(Lead::Elsewhere) => Self::Program(link),
            Some(Lead::Gone) => Self::Broken,
        }
    }

    fn is_folder(&self, folder: &Path) -> bool {
        matches!(self, Self::Folder(this) if this == folder)
    }
}

/// What is dragged.
#[derive(Clone, Debug)]
struct Load {
    source: Source,
    paths: Vec<PathBuf>,
    /// The drive all of it is on.
    volume: Option<String>,
    in_temp: bool,
    allowed: Allowed,
}

impl Load {
    /// Icons of the desktop.
    fn own(paths: Vec<PathBuf>) -> Self {
        Self {
            source: Source::Files,
            volume: common_volume(&paths),
            in_temp: false,
            allowed: Allowed::ALL,
            paths,
        }
    }

    /// What another program drags and `allowed` to be done with it. `listed` is how it names it;
    /// `promised`, that it will name files, but only once the button is let go (a chat program).
    /// `None` for what is no file.
    fn given(listed: Option<Vec<PathBuf>>, promised: bool, allowed: Allowed) -> Option<Self> {
        let paths = listed.unwrap_or_default();
        let source = if paths.is_empty() {
            if !promised {
                return None;
            }
            Source::Virtual
        } else if gpui_windows::is_virtual_drop(&paths) {
            Source::Virtual
        } else if gpui_windows::is_shell_drop(&paths) {
            Source::Shell
        } else if paths.iter().all(|path| fileops::in_recycle_bin(path)) {
            Source::Recycled
        } else {
            Source::External
        };
        let named = source == Source::External;
        Some(Self {
            source,
            volume: named.then(|| common_volume(&paths)).flatten(),
            in_temp: named && in_temp_folder(&paths),
            allowed,
            paths,
        })
    }

    /// What letting it go on `place` does.
    fn decide(&self, place: &Place, keys: Keys, button: Button) -> DropDecision {
        let (target, at) = match place {
            Place::Folder(folder) => (Target::Folder(Role::ListRow), Some(folder)),
            Place::Program(program) => (Target::Program, Some(program)),
            Place::Unread(_) => (Target::UnreadShortcut, None),
            Place::Broken => (Target::BrokenShortcut, None),
            Place::Bin => (Target::RecycleBin, None),
            Place::Nothing => (Target::Nothing, None),
        };
        // Files that nobody has a name for yet are in no folder.
        let nameless =
            matches!(self.source, Source::Virtual | Source::Shell) && target != Target::Program;
        let there = at.and_then(|path| volume(path));
        let dest = at.map(|path| Dest {
            kind: dest_kind(path),
            volume: there.as_deref(),
            useful: nameless || useful_drop(&self.paths, path),
            here: !nameless && already_in(&self.paths, path),
        });
        decide(&DropInput {
            source: self.source,
            payload: Payload {
                folders: Folders::Unknown,
                in_temp: self.in_temp,
                volume: self.volume.as_deref(),
            },
            allowed: self.allowed,
            target,
            zone: Zone::Middle,
            dest,
            keys,
            button,
            drag_default: DragDefault::Explorer,
        })
    }
}

/// The drag of another program over the desktop.
struct Hover {
    load: Load,
    /// With the right button, which is up again when the drop comes.
    right: bool,
}

impl Hover {
    fn button(&self) -> Button {
        if self.right {
            Button::Right
        } else {
            Button::Left
        }
    }
}

/// Where the shortcuts lead that the drag in progress came over. Each drag has its own, so an
/// answer that comes late is nobody's.
type Leads = Arc<Mutex<HashMap<PathBuf, Option<Lead>>>>;

/// Files let go with a menu to come.
struct Question {
    goods: Goods,
    dest: PathBuf,
    default: Transfer,
    offers: Allowed,
    at: Option<(i32, i32)>,
}

/// Where the desktop's own icons are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Out {
    /// On it.
    No,
    /// Windows drags them.
    Dragged,
    /// They were let go on the desktop: at the edge of the screen, where the drag doesn't come
    /// back to it by itself.
    LetGo((i32, i32)),
}

thread_local! {
    static HOVER: RefCell<Option<Hover>> = const { RefCell::new(None) };
    static LEADS: RefCell<Leads> = RefCell::default();
    static OUT: Cell<Out> = const { Cell::new(Out::No) };
    static QUESTIONS: RefCell<Vec<Question>> = const { RefCell::new(Vec::new()) };
}

/// Where the shortcut at `link` leads. `None` until it is read, on a thread of its own.
fn lead_of(link: &Path) -> Option<Lead> {
    let leads = LEADS.with_borrow(Arc::clone);
    let mut known = leads.lock();
    if let Some(lead) = known.get(link) {
        return lead.clone();
    }
    known.insert(link.to_path_buf(), None);
    drop(known);
    let link = link.to_path_buf();
    crate::platform::spawn_thread("s2c-shortcut", move || {
        read_shortcut(&link, |lead| {
            leads.lock().insert(link.clone(), Some(lead));
        });
    });
    None
}

fn read_shortcut(link: &Path, tell: impl Fn(Lead)) {
    find_shortcut_target(
        &crate::platform::SystemShell,
        &arke_core::fs::RealFs,
        link,
        tell,
    );
}

/// The first answer to where `link` leads, which is good enough to go on with. Not on the thread
/// of the desktop: a server may be asked.
fn first_lead(link: PathBuf) -> Option<Lead> {
    let (tell, told) = channel();
    crate::platform::spawn_thread("s2c-shortcut", move || {
        read_shortcut(&link, |lead| {
            let _ = tell.send(lead);
        });
    });
    told.recv_timeout(READING).ok()
}

/// The drag is over: what it learned about shortcuts may be different at the next one.
pub(super) fn forget() {
    LEADS.take();
}

/// What is at the client point `at`, if `load` is let go there: the icon, unless the desktop is
/// what takes it, and the place. `moving` are icons that are dragged themselves.
fn under(at: (i32, i32), moving: &[usize], load: &Load) -> Option<(Option<usize>, Place)> {
    let icon = super::with_state(|st| {
        let index = st.icon_under(at, moving)?;
        Some((index, st.entries.get(index)?.target.clone()))
    })?;
    let desktop = super::user_desktop_dir();
    let place = Place::of(icon.as_ref().map(|(_, target)| target), &desktop, |link| {
        // One of the dragged shortcuts takes nothing, wherever it leads.
        if load.paths.iter().any(|path| path == link) {
            Some(Lead::Elsewhere)
        } else {
            lead_of(link)
        }
    });
    let index = icon.map(|(index, _)| index);
    Some((index.filter(|_| !place.is_folder(&desktop)), place))
}

/// Marks the icon the drag would go to.
fn mark(icon: Option<usize>) {
    let changed = super::with_state_mut(|st| std::mem::replace(&mut st.drop_on, icon) != icon);
    if changed == Some(true) {
        super::invalidate();
    }
}

/// A drag of another program is at `at`, with `keys`. Returns what letting go there does.
fn hover(at: (i32, i32), keys: Keys) -> Option<DropDecision> {
    HOVER.with_borrow(|hover| {
        let hover = hover.as_ref()?;
        let (icon, place) = under(at, &[], &hover.load)?;
        let decision = hover.load.decide(&place, keys, hover.button());
        mark(icon.filter(|_| decision.accepts));
        Some(decision)
    })
}

/// What is let go, as something that outlives the drop.
enum Goods {
    Paths(Vec<PathBuf>),
    /// Taken over from the temp folder. Its program deletes there once the drop is over.
    Held(Vec<PathBuf>),
    Virtual(Box<VirtualDrop>),
}

impl Goods {
    /// Takes over what `load` stands for. In the drop, on its thread.
    fn take(load: Load, data: &IDataObject) -> Result<Self, String> {
        if load.source == Source::Virtual {
            return VirtualDrop::take(data)
                .map(|files| Self::Virtual(Box::new(files)))
                .map_err(|e| e.to_string());
        }
        let (paths, held) = hold_temp_drop(load.paths);
        Ok(if held {
            Self::Held(paths)
        } else {
            Self::Paths(paths)
        })
    }

    fn paths(self) -> Vec<PathBuf> {
        match self {
            Self::Paths(paths) | Self::Held(paths) => paths,
            Self::Virtual(_) => Vec::new(),
        }
    }

    fn bring(self, how: Transfer) -> Bring {
        match (self, how) {
            (Self::Paths(paths), Transfer::Copy) => Bring::Copy(paths),
            (Self::Paths(paths), Transfer::Move) => Bring::Move(paths),
            (Self::Paths(paths), Transfer::Link) => Bring::Links(paths),
            // They are nobody else's any more, whatever was chosen.
            (Self::Held(paths), _) => Bring::Held(paths),
            (Self::Virtual(files), _) => Bring::Virtual(files),
        }
    }
}

/// Where on the desktop what goes to `dest` is to show up: nowhere when that is another folder.
fn spot(dest: &Path, at: (i32, i32)) -> Option<(i32, i32)> {
    (dest == super::user_desktop_dir()).then_some(at)
}

/// Does `op` with `goods` let go on `place`, `at` on the desktop. Returns at once: what takes long
/// has a thread of its own. False when there was nothing to do.
fn put(goods: Goods, place: &Place, op: Op, at: (i32, i32)) -> bool {
    let desktop = super::desktop_hwnd();
    // The bin's own menu has two lines, of which the first is what happens without it.
    let op = match op {
        Op::Ask {
            default: Choice::Recycle,
            ..
        } => Op::Recycle,
        Op::Ask {
            default: Choice::DeletePermanently,
            ..
        } => Op::DeletePermanently,
        op => op,
    };
    match (op, place) {
        (Op::Transfer(how), Place::Folder(dest)) => {
            file_commands::bring(desktop, goods.bring(how), dest.clone(), spot(dest, at));
        }
        (
            Op::Ask {
                default: Choice::Transfer(default),
                offers: Offers::Transfers(offers),
            },
            Place::Folder(dest),
        ) => {
            let question = Question {
                goods,
                dest: dest.clone(),
                default,
                offers,
                at: spot(dest, at),
            };
            QUESTIONS.with_borrow_mut(|open| open.push(question));
            super::post_self(ASK, 0, 0);
        }
        (Op::Recycle | Op::DeletePermanently, _) => {
            let id = if op == Op::Recycle {
                file_commands::RECYCLE
            } else {
                file_commands::DELETE_PERMANENT
            };
            file_commands::dispatch(desktop, id, goods.paths(), None, POINT::default());
        }
        (Op::OpenWith, Place::Program(program)) => {
            let files = goods.paths();
            launch::act(program.clone(), move |program| {
                program_drop::run_with_files(program, &files).map_err(|e| e.to_string())
            });
        }
        _ => return false,
    }
    true
}

/// `data` was let go at `at` by another program. True when something comes of it.
fn dropped(data: &IDataObject, at: (i32, i32), keys: Keys, allowed: Allowed) -> bool {
    let hover = HOVER.take();
    mark(None);
    let done = hover.is_some_and(|hover| let_in(&hover, data, at, keys, allowed));
    forget();
    done
}

fn let_in(hover: &Hover, data: &IDataObject, at: (i32, i32), keys: Keys, allowed: Allowed) -> bool {
    // Where it was let go counts, not what is there once the files are made.
    let Some((_, mut place)) = under(at, &[], &hover.load) else {
        return false;
    };
    let link = match &place {
        Place::Unread(link) => Some(link.clone()),
        _ => None,
    };
    let (listed, lead) = ask_again(data, link);
    if let Place::Unread(link) = place {
        place = Place::led(link, lead);
    }
    let Some(load) = Load::given(listed, false, allowed) else {
        log::info!("s2c-desktop: a drop without files");
        return false;
    };
    let op = load.decide(&place, keys, hover.button()).op;
    log::info!(
        "s2c-desktop: drop {:?} items={} does {op:?}",
        load.source,
        load.paths.len()
    );
    if op == Op::Nothing || op == Op::WaitForShortcut {
        return false;
    }
    let desktop = super::desktop_hwnd();
    if let Place::Folder(dest) = &place
        && let Some(done) = at_once(&load, data, dest, op, at)
    {
        file_commands::changed(desktop as usize);
        return done
            .map_err(|why| file_commands::complain(desktop, why))
            .is_ok();
    }
    match Goods::take(load, data) {
        Ok(goods) => put(goods, &place, op, at),
        Err(why) => {
            file_commands::complain(desktop, why);
            false
        }
    }
}

/// What the program of `data` names now that the button is let go, and where the shortcut `link`
/// leads that it was let go on. An archive manager extracts the files before it answers.
fn ask_again(data: &IDataObject, link: Option<PathBuf>) -> (Option<Vec<PathBuf>>, Option<Lead>) {
    let asked = AgileReference::new(data).ok().and_then(|data| {
        shell_loop::wait_for("s2c-drop", move || {
            // Not single-threaded: nothing on this thread would take calls while it waits.
            let _com = ComThread::init();
            // Taken over here, to be let go of before COM is.
            let theirs = data;
            let listed = theirs.resolve().ok();
            let listed = listed.and_then(|data| gpui_windows::drop_paths(&data));
            (listed, link.and_then(first_lead))
        })
    });
    match asked {
        Some((None, lead)) => (gpui_windows::drop_paths(data), lead),
        Some(answer) => answer,
        None => (gpui_windows::drop_paths(data), None),
    }
}

/// What has to be over before the drop is, because its program looks at the outcome then. `None`
/// for anything else.
fn at_once(
    load: &Load,
    data: &IDataObject,
    dest: &Path,
    op: Op,
    at: (i32, i32),
) -> Option<Result<(), String>> {
    match (load.source, op) {
        (Source::Recycled, Op::Transfer(_)) => Some(restore(data, dest, at)),
        (
            Source::Shell,
            Op::Shell(how)
            | Op::Ask {
                default: Choice::Transfer(how),
                ..
            },
        ) => Some(hand_to_shell(data, dest, how, load.allowed)),
        (Source::External, Op::Transfer(_) | Op::Ask { .. })
            if !load.allowed.links
                && matches!(dest_kind(dest), DestKind::Local | DestKind::Unc) =>
        {
            copy_for_program(&load.paths, dest)
        }
        _ => None,
    }
}

/// Moves items of the Recycle Bin out of it. The page they come from lists the bin again after the
/// drop.
fn restore(data: &IDataObject, dest: &Path, at: (i32, i32)) -> Result<(), String> {
    let items = AgileReference::new(data).map_err(|e| e.to_string())?;
    let (desktop, dest, at) = (
        super::desktop_hwnd() as usize,
        dest.to_path_buf(),
        spot(dest, at),
    );
    shell_loop::wait_for("s2c-recycled", move || {
        file_commands::bring_now(desktop, Bring::Recycled(items), dest, at)
    })
    .unwrap_or(Ok(()))
}

/// Lets the shell's own drop target of `dest` do it: for a program whose files have no names.
fn hand_to_shell(
    data: &IDataObject,
    dest: &Path,
    how: Transfer,
    allowed: Allowed,
) -> Result<(), String> {
    let bytes = shell_drop::marshal(data).map_err(|e| e.to_string())?;
    // The keys that ask for this.
    let keys = shell_drop::held_keys(how != Transfer::Move, how != Transfer::Copy, false);
    let allowed = shell_drop::allowed_effects(allowed.copy, allowed.moves, allowed.links);
    let dest = dest.to_path_buf();
    shell_loop::wait_for("s2c-shell-drop", move || {
        crate::shell_host::drop_on_folder(&dest, bytes, keys, allowed).map_err(|e| e.to_string())
    })
    .unwrap_or(Ok(()))
}

/// A program that downloads (WinSCP) drags an empty folder and looks where Windows copies it to.
/// `None` when these are no such folders.
fn copy_for_program(paths: &[PathBuf], dest: &Path) -> Option<Result<(), String>> {
    let (paths, dest) = (paths.to_vec(), dest.to_path_buf());
    let copied = shell_loop::wait_for("s2c-placeholders", move || {
        crate::platform::sys::copy_placeholders(&paths, &dest)
    });
    copied.flatten().map(|done| done.map_err(|e| e.to_string()))
}

/// Opens the menu of what was let go with the right button or Alt.
pub(super) fn asked(desktop: HWND) {
    let next = QUESTIONS.with_borrow_mut(|open| (!open.is_empty()).then(|| open.remove(0)));
    let Some(question) = next else {
        return;
    };
    let lines = menu_lines(&question.dest, question.default, question.offers);
    if let Some(how) = choose(desktop, &lines) {
        let what = question.goods.bring(how);
        file_commands::bring(desktop, what, question.dest, question.at);
    } else if let Goods::Held(paths) = question.goods {
        file_commands::discard(&paths);
    }
}

/// The menu for the folder `dest`: what happens without a menu first, then what else `offers` has.
fn menu_lines(dest: &Path, default: Transfer, offers: Allowed) -> Vec<(Transfer, String)> {
    let name = if dest == super::user_desktop_dir() {
        l10n::tr("fb.desktop").to_owned()
    } else {
        let name = dest.file_name().unwrap_or(dest.as_os_str());
        name.to_string_lossy().into_owned()
    };
    let line = |how| match how {
        Transfer::Move => rust_i18n::t!("dnd.menu_move", dest = name),
        Transfer::Copy => rust_i18n::t!("dnd.menu_copy", dest = name),
        Transfer::Link => rust_i18n::t!("dnd.menu_shortcut"),
    };
    let all = [
        (Transfer::Move, offers.moves),
        (Transfer::Copy, offers.copy),
        (Transfer::Link, offers.links),
    ];
    let rest = all
        .into_iter()
        .filter(|(how, offered)| *offered && *how != default)
        .map(|(how, _)| how);
    std::iter::once(default)
        .chain(rest)
        // A folder's name has no menu key in it.
        .map(|how| (how, line(how).replace('&', "&&")))
        .collect()
}

fn choose(desktop: HWND, lines: &[(Transfer, String)]) -> Option<Transfer> {
    use windows::Win32::UI::WindowsAndMessaging::{HMENU, SetMenuDefaultItem};
    let cancel = ffi::wide(&rust_i18n::t!("dnd.menu_cancel"));
    let mut at = POINT::default();
    // SAFETY: the menu is made, shown and destroyed here, and copies its texts.
    let chosen = unsafe {
        let menu = ffi::CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (id, (_, text)) in (1..).zip(lines) {
            let text = ffi::wide(text);
            let _ = ffi::AppendMenuW(menu, ffi::MF_STRING, id, text.as_ptr());
        }
        let _ = ffi::AppendMenuW(menu, ffi::MF_SEPARATOR, 0, null());
        let _ = ffi::AppendMenuW(menu, ffi::MF_STRING, lines.len() + 1, cancel.as_ptr());
        let _ = SetMenuDefaultItem(HMENU(menu), 0, 1);
        let _ = ffi::GetCursorPos(&raw mut at);
        let _ = ffi::SetForegroundWindow(desktop);
        let flags = ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON;
        let chosen = shell_loop::track_menu(menu, flags, at, desktop);
        let _ = ffi::DestroyMenu(menu);
        chosen
    };
    let index = usize::try_from(chosen).ok()?.checked_sub(1)?;
    lines.get(index).map(|(how, _)| *how)
}

/// What letting go icons of the desktop does.
struct Own {
    /// The icon they go to. `None`: the desktop itself.
    icon: Option<usize>,
    load: Load,
    place: Place,
    op: Op,
}

/// What letting the icons `moving` with these `paths` go at `at` does. `None`: they only find a new
/// place there.
fn own(at: (i32, i32), moving: &[usize], paths: Vec<PathBuf>, keys: Keys) -> Option<Own> {
    if paths.is_empty() {
        return None;
    }
    let load = Load::own(paths);
    let (icon, place) = under(at, moving, &load)?;
    if icon.is_none() && !keys.ctrl && !keys.alt {
        return None;
    }
    // This PC and its like can't be put anywhere. With them, only the bin takes the others.
    if load.paths.len() != moving.len() && place != Place::Bin {
        return None;
    }
    let decision = load.decide(&place, keys, Button::Left);
    decision.accepts.then_some(Own {
        icon,
        load,
        place,
        op: decision.op,
    })
}

/// The icons `moving` with these `paths` were let go at `at`. False when they only find a new place
/// there.
pub(super) fn let_go(at: (i32, i32), moving: &[usize], paths: Vec<PathBuf>, keys: Keys) -> bool {
    let decided = own(at, moving, paths, keys);
    forget();
    let Some(Own {
        load,
        mut place,
        mut op,
        ..
    }) = decided
    else {
        return false;
    };
    if op == Op::WaitForShortcut
        && let Place::Unread(link) = place
    {
        let read = link.clone();
        let lead = shell_loop::wait_for("s2c-shortcut", move || first_lead(read)).flatten();
        place = Place::led(link, lead);
        op = load.decide(&place, keys, Button::Left).op;
    }
    log::info!("s2c-desktop: {} icons let go: {op:?}", load.paths.len());
    put(Goods::Paths(load.paths), &place, op, at);
    true
}

/// The icons of the desktop are dragged and the pointer moved.
pub(super) fn moved(desktop: HWND, keys: Keys) {
    let dragged = super::with_state(|st| match &st.mouse {
        MouseMode::DragIcons { cur, items, .. } => Some((*cur, items.clone(), st.paths_of(items))),
        _ => None,
    });
    let Some((at, moving, paths)) = dragged.flatten() else {
        return;
    };
    if paths.is_empty() {
        return;
    }
    if over_another_program() {
        mark(None);
        carry_off(desktop, &paths);
        return;
    }
    mark(own(at, &moving, paths, keys).and_then(|own| own.icon));
}

fn over_another_program() -> bool {
    fileops::window_at_cursor()
        .is_some_and(|(window, _)| !file_commands::owns_window(window as usize))
}

fn primary_button_is_down() -> bool {
    const VK_LBUTTON: i32 = 1;
    const VK_RBUTTON: i32 = 2;
    const SM_SWAPBUTTON: i32 = 23;
    // SAFETY: plain queries.
    unsafe {
        let swapped = ffi::GetSystemMetrics(SM_SWAPBUTTON) != 0;
        ffi::GetAsyncKeyState(if swapped { VK_RBUTTON } else { VK_LBUTTON }) < 0
    }
}

/// `at` on the screen, in the client area of the desktop.
fn on_desktop(desktop: HWND, mut at: POINT) -> (i32, i32) {
    // SAFETY: a valid in and out pointer.
    let _ = unsafe { ffi::ScreenToClient(desktop, &raw mut at) };
    (at.x, at.y)
}

/// The pointer is over a window of another program: the drag of the icons with these `paths` goes
/// on in Windows, until it is over or comes back to the desktop.
fn carry_off(desktop: HWND, paths: &[PathBuf]) {
    let picture = super::with_state_mut(|st| {
        let MouseMode::DragIcons { start, items, .. } = &st.mouse else {
            return None;
        };
        let (start, items) = (*start, items.clone());
        // The one that was grabbed.
        let icon = items
            .iter()
            .copied()
            .find(|i| st.rect_of(*i).contains(start.0, start.1))
            .or_else(|| items.first().copied());
        let entry = icon.and_then(|i| st.entries.get(i));
        let icon = entry.map(|entry| icons::icon_handle_pixels(entry.icon as isize));
        st.mouse = MouseMode::DragOut { start, items };
        icon.flatten()
    });
    super::invalidate();
    let image = paths.first().and_then(|path| {
        dragimage::compose(picture.flatten(), path, false, false, paths.len(), BADGE)
    });
    OUT.set(Out::Dragged);
    let ended =
        shell_loop::modal(|| fileops::drag_out(paths, DragOffers::ALL, image.as_ref(), false));
    let let_go_here = match OUT.replace(Out::No) {
        Out::LetGo(at) => Some(at),
        Out::No | Out::Dragged => None,
    };
    if let Err(e) = &ended {
        log::warn!("s2c-desktop: the icons can't be dragged out: {e}");
    }
    let back = matches!(ended, Ok(Some(DragOutcome::Returned)));
    let at = if back {
        let mut pointer = POINT::default();
        // SAFETY: a valid out pointer.
        let _ = unsafe { ffi::GetCursorPos(&raw mut pointer) };
        Some(on_desktop(desktop, pointer))
    } else {
        let_go_here
    };
    super::with_state_mut(
        |st| match std::mem::replace(&mut st.mouse, MouseMode::Idle) {
            MouseMode::DragOut { start, items } => {
                if let Some(cur) = at {
                    st.mouse = MouseMode::DragIcons { start, cur, items };
                }
            }
            other => st.mouse = other,
        },
    );
    super::invalidate();
    match at {
        // The desktop has the mouse again and sees the button go up.
        Some(_) if back && primary_button_is_down() => {}
        Some(at) => super::let_go(desktop, at, super::keys_down()),
        None => {
            forget();
            super::release_capture_if_needed(true);
            // The files may be gone, and nothing was looked at meanwhile.
            super::post_self(super::WM_S2C_DEFERRED_REFRESH, 0, 0);
        }
    }
}

/// New items of the desktop, and where the pointer was as they were let go.
type Expected = (Vec<PathBuf>, (i32, i32));
/// From any thread.
static EXPECTED: Mutex<Vec<Expected>> = Mutex::new(Vec::new());

/// Gives the new items at `paths` their places at `at`, where they were let go.
pub(in crate::s2c_shell) fn expect(paths: Vec<PathBuf>, at: (i32, i32)) {
    if !paths.is_empty() {
        EXPECTED.lock().push((paths, at));
        super::post_self(LANDED, 0, 0);
    }
}

pub(super) fn landed() {
    let expected = std::mem::take(&mut *EXPECTED.lock());
    let changed = super::with_state_mut(|st| {
        if st.layout.auto_arrange {
            return None;
        }
        for (paths, at) in expected {
            st.reserve(&paths, at);
        }
        if st.mouse.is_idle() {
            st.relayout(Record::NewOnly);
        } else {
            st.refresh_after_drag = true;
        }
        Some((st.layout.clone(), super::live_snapshot_json(st)))
    });
    if let Some((layout, live)) = changed.flatten() {
        super::commit(Some(layout), Some(live));
        super::invalidate();
    }
}

impl DesktopState {
    /// The topmost icon at the client point `at` that is none of `moving`.
    fn icon_under(&self, at: (i32, i32), moving: &[usize]) -> Option<usize> {
        (0..self.entries.len().min(self.positions.len()))
            .rev()
            .filter(|i| !moving.contains(i))
            .find(|i| self.rect_of(*i).contains(at.0, at.1))
    }

    /// The files and folders among `items`. The icons of the system are neither.
    pub(super) fn paths_of(&self, items: &[usize]) -> Vec<PathBuf> {
        let entries = items.iter().filter_map(|i| self.entries.get(*i));
        entries
            .filter_map(|entry| entry.target.fs_path().map(Path::to_path_buf))
            .collect()
    }

    /// Keeps places for the new items at `paths`, let go with the pointer at `at`.
    fn reserve(&mut self, paths: &[PathBuf], at: (i32, i32)) {
        let keys: Vec<String> = paths.iter().map(|p| desktop_layout::file_key(p)).collect();
        let taken: Vec<(i32, i32)> = (self.entries.iter().zip(&self.positions))
            .filter(|(entry, _)| !keys.contains(&entry.key))
            .map(|(_, position)| *position)
            .collect();
        let snap = self.layout.snap_to_grid;
        let spots = spots(&self.grid, at, keys.len(), snap, &taken);
        for (key, spot) in keys.into_iter().zip(spots) {
            let place = self.grid.px_to_dip(spot, self.dpi);
            self.layout.positions.insert(key, place);
        }
    }
}

/// Places for `count` new icons, the first with its picture at the pointer `at`, the others below
/// it and in the columns after. With `snap` they are cells of the grid that none of `taken` is on.
fn spots(
    grid: &Grid,
    at: (i32, i32),
    count: usize,
    snap: bool,
    taken: &[(i32, i32)],
) -> Vec<(i32, i32)> {
    let first = (at.0 - grid.cell_w / 2, at.1 - grid.cell_h / 4);
    if !snap {
        let rows = ((grid.area_bottom - first.1) / grid.pitch_y).max(1);
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        return (0..count)
            .map(|n| {
                let (column, row) = (n / rows, n % rows);
                let across = column.saturating_mul(grid.pitch_x);
                grid.clamp_free((first.0.saturating_add(across), first.1 + row * grid.pitch_y))
            })
            .collect();
    }
    let nearest = grid.nearest_cell(first);
    let start = usize::try_from(grid.seq_index(nearest)).unwrap_or(0);
    let cells = usize::try_from(grid.capacity()).unwrap_or(0);
    let mut placed = taken.to_vec();
    (0..count)
        .map(|_| {
            let mut from_here_on = (start..cells).chain(0..start).map(|n| grid.seq_cell(n));
            let cell = from_here_on.find(|cell| grid.cell_free(*cell, &placed));
            // A full desktop has no better place.
            let spot = grid.cell_pos(cell.unwrap_or(nearest));
            placed.push(spot);
            spot
        })
        .collect()
}
