//! Where a drag over the desktop goes, and real drops as Windows makes them.

use arke_platform::windows::virtual_drop::tests::{FakeItem, FakeSource};
use windows::Win32::Foundation::POINTL;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget,
};
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_LBUTTON, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS,
};

use super::super::desktop_layout::{LayoutFile, file_key};
use super::super::tests::{SHOWN, entry, state};
use super::super::{DESKTOP, desktop_shortcut};
use super::target::drop_target;
use super::*;

const NONE: Keys = Keys {
    ctrl: false,
    shift: false,
    alt: false,
};
const CTRL: Keys = Keys { ctrl: true, ..NONE };
const SHIFT: Keys = Keys {
    shift: true,
    ..NONE
};
const ALT: Keys = Keys { alt: true, ..NONE };
const CTRL_SHIFT: Keys = Keys {
    shift: true,
    ..CTRL
};

/// Everything the source of a drag can allow.
const ALL: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
/// The keys as the button is let go.
const UP: MODIFIERKEYS_FLAGS = MODIFIERKEYS_FLAGS(0);

/// Icons of a test's desktop are this far apart.
const STEP: i32 = 200;
/// Where there is no icon.
const SPACE: (i32, i32) = (900, 500);

fn over_icon(index: i32) -> (i32, i32) {
    (index * STEP + 20, 20)
}

/// What the desktop expects in `folder`: other tests run beside this one.
pub(in crate::s2c_shell) fn expected_in(folder: &Path) -> Vec<Expected> {
    let within = |path: &PathBuf| path.parent() == Some(folder);
    EXPECTED
        .lock()
        .extract_if(.., |(paths, _)| paths.iter().all(within))
        .collect()
}

/// A folder on the disk with a desktop in it. Not in the temp folder, where a program's files are
/// taken over instead of moved.
struct Disk {
    root: tempfile::TempDir,
    desktop: PathBuf,
}

impl Disk {
    fn new() -> Self {
        let beside = std::env::current_exe().unwrap();
        let root = tempfile::Builder::new()
            .prefix("s2c-drag-test-")
            .tempdir_in(beside.parent().unwrap())
            .unwrap();
        let desktop = root.path().join("desktop");
        std::fs::create_dir(&desktop).unwrap();
        SHOWN.set(Some(desktop.clone()));
        Self { root, desktop }
    }

    fn file(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, name).unwrap();
        path
    }

    fn folder(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    }
}

/// A desktop with these icons in a row.
fn show(icons: Vec<DesktopTarget>) {
    let entries: Vec<_> = icons
        .into_iter()
        .map(|target| entry(&target.fs_path().map(file_key).unwrap_or_default(), target))
        .collect();
    let mut st = state(entries, LayoutFile::default(), true);
    st.positions = (0..)
        .step_by(STEP as usize)
        .map(|x| (x, 0))
        .take(st.entries.len())
        .collect();
    st.selected = vec![false; st.entries.len()];
    DESKTOP.set(Some(st));
}

/// The drag of another program.
struct Drag {
    target: IDropTarget,
    data: IDataObject,
}

impl Drag {
    fn of(source: FakeSource) -> Self {
        Self {
            target: drop_target(),
            data: source.data(),
        }
    }

    fn of_file(file: &Path) -> Self {
        let mut source = FakeSource::new(Vec::new());
        source.on_disk = Some(file.to_path_buf());
        Self::of(source)
    }

    fn enter(&self, at: (i32, i32), keys: MODIFIERKEYS_FLAGS) -> DROPEFFECT {
        let mut effect = ALL;
        let at = POINTL { x: at.0, y: at.1 };
        // SAFETY: valid interfaces and pointers.
        unsafe {
            self.target
                .DragEnter(&self.data, keys, at, &raw mut effect)
                .unwrap();
        }
        effect
    }

    fn over(&self, at: (i32, i32), keys: MODIFIERKEYS_FLAGS) -> DROPEFFECT {
        let mut effect = ALL;
        let at = POINTL { x: at.0, y: at.1 };
        // SAFETY: a valid interface and pointer.
        unsafe { self.target.DragOver(keys, at, &raw mut effect).unwrap() };
        effect
    }

    fn let_go(&self, at: (i32, i32), keys: MODIFIERKEYS_FLAGS) -> DROPEFFECT {
        let mut effect = ALL;
        let at = POINTL { x: at.0, y: at.1 };
        // SAFETY: valid interfaces and pointers.
        unsafe {
            self.target
                .Drop(&self.data, keys, at, &raw mut effect)
                .unwrap();
        }
        effect
    }
}

/// Waits for what a drop does on another thread.
fn wait_until(what: &str, done: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn marked() -> Option<usize> {
    super::super::with_state(|st| st.drop_on).flatten()
}

#[test]
fn what_an_icon_takes() {
    let desktop = Path::new(r"C:\Users\me\Desktop");
    let file = |name: &str| DesktopTarget::File(desktop.join(name));
    let place = |icon: &DesktopTarget| Place::of(Some(icon), desktop, |_| None);
    let here = Place::Folder(desktop.into());

    assert_eq!(Place::of(None, desktop, |_| None), here);
    assert_eq!(place(&file("a.txt")), here, "behind a file is the desktop");
    let work = desktop.join("work");
    assert_eq!(
        place(&DesktopTarget::Dir(work.clone())),
        Place::Folder(work)
    );
    assert_eq!(
        place(&DesktopTarget::UserFolder(r"C:\Users\me".to_owned())),
        Place::Folder(r"C:\Users\me".into())
    );
    assert_eq!(place(&DesktopTarget::RecycleBin), Place::Bin);
    for icon in [
        DesktopTarget::ThisPc,
        DesktopTarget::Network,
        DesktopTarget::ControlPanel,
        file("a.ZIP"),
    ] {
        assert_eq!(place(&icon), Place::Nothing, "{icon:?}");
    }
    for name in ["run.EXE", "run.cmd"] {
        assert_eq!(place(&file(name)), Place::Program(desktop.join(name)));
    }

    let link = desktop.join("to.lnk");
    let leads = [
        (None, Place::Unread(link.clone())),
        (
            Some(Lead::Folder(r"D:\work".into())),
            Place::Folder(r"D:\work".into()),
        ),
        (Some(Lead::Elsewhere), Place::Program(link.clone())),
        (Some(Lead::Gone), Place::Broken),
    ];
    for (lead, place) in leads {
        let read = |path: &Path| {
            assert_eq!(path, link);
            lead
        };
        assert_eq!(Place::of(Some(&file("to.lnk")), desktop, read), place);
    }
}

#[test]
fn drives_and_keys_choose_as_in_a_folder_window() {
    let desktop = Place::Folder(r"C:\Users\me\Desktop".into());
    let program = Place::Program(r"C:\Users\me\Desktop\edit.exe".into());
    let given = |path: &str| Load::given(Some(vec![path.into()]), false, Allowed::ALL).unwrap();
    let op = |load: &Load, place: &Place, keys| load.decide(place, keys, Button::Left).op;
    let transfer = |load: &Load, keys| match op(load, &desktop, keys) {
        Op::Transfer(how) => Some(how),
        _ => None,
    };

    let near = given(r"C:\data\a.txt");
    assert_eq!(near.source, Source::External);
    assert_eq!(transfer(&near, NONE), Some(Transfer::Move));
    assert_eq!(transfer(&near, CTRL), Some(Transfer::Copy));
    assert_eq!(transfer(&near, CTRL_SHIFT), Some(Transfer::Link));
    let far = given(r"D:\a.txt");
    assert_eq!(transfer(&far, NONE), Some(Transfer::Copy));
    assert_eq!(transfer(&far, SHIFT), Some(Transfer::Move));
    for (keys, button) in [(ALT, Button::Left), (NONE, Button::Right)] {
        let decision = near.decide(&desktop, keys, button);
        let Op::Ask {
            default: Choice::Transfer(Transfer::Move),
            offers: Offers::Transfers(offers),
        } = decision.op
        else {
            panic!("{decision:?}");
        };
        assert_eq!(offers, Allowed::ALL);
    }
    assert_eq!(op(&near, &program, NONE), Op::OpenWith);
    assert_eq!(op(&near, &Place::Bin, NONE), Op::Recycle);
    assert_eq!(op(&near, &Place::Bin, SHIFT), Op::DeletePermanently);
    assert_eq!(op(&near, &Place::Broken, NONE), Op::Nothing);
    assert_eq!(op(&near, &Place::Nothing, CTRL), Op::Nothing);

    // Icons of the desktop stay on it, and Ctrl makes a copy beside them.
    let own = Load::own(vec![r"C:\Users\me\Desktop\a.txt".into()]);
    assert_eq!(op(&own, &desktop, NONE), Op::Nothing);
    assert_eq!(transfer(&own, CTRL), Some(Transfer::Copy));
    // A folder isn't let go on itself.
    let work = r"C:\Users\me\Desktop\work";
    let itself = Load::own(vec![work.into()]);
    assert_eq!(op(&itself, &Place::Folder(work.into()), CTRL), Op::Nothing);
}

#[test]
fn files_without_a_name_can_only_be_brought_in() {
    let desktop = Place::Folder(r"C:\Users\me\Desktop".into());
    let program = Place::Program(r"C:\Users\me\Desktop\edit.exe".into());
    let op = |load: &Load, place: &Place, keys| load.decide(place, keys, Button::Left).op;

    assert!(Load::given(None, false, Allowed::ALL).is_none(), "a text");
    assert!(Load::given(Some(Vec::new()), false, Allowed::ALL).is_none());
    // A chat program names its files once the button is let go.
    let promised = Load::given(None, true, Allowed::ALL).unwrap();
    let marker = vec![gpui_windows::VIRTUAL_DROP_ROOT.into()];
    let attachment = Load::given(Some(marker), false, Allowed::ALL).unwrap();
    for load in [promised, attachment] {
        assert_eq!(load.source, Source::Virtual);
        for keys in [NONE, SHIFT] {
            assert_eq!(op(&load, &desktop, keys), Op::Transfer(Transfer::Copy));
        }
        assert_eq!(op(&load, &program, NONE), Op::Nothing);
        assert_eq!(op(&load, &Place::Bin, NONE), Op::Nothing);
    }

    let deleted = vec![r"C:\$Recycle.Bin\S-1-5-21-1-2-3-500\$RABCDEF.txt".into()];
    let deleted = Load::given(Some(deleted), false, Allowed::ALL).unwrap();
    assert_eq!(deleted.source, Source::Recycled);
    for keys in [NONE, CTRL, CTRL_SHIFT] {
        assert_eq!(op(&deleted, &desktop, keys), Op::Transfer(Transfer::Move));
    }
    assert_eq!(op(&deleted, &Place::Bin, NONE), Op::Nothing);

    // Another program's files in the temp folder are gone soon.
    let temp = std::env::temp_dir().join("unpacked").join("a.txt");
    let temp = Load::given(Some(vec![temp]), false, Allowed::ALL).unwrap();
    assert!(temp.in_temp);
    assert_eq!(op(&temp, &desktop, NONE), Op::Transfer(Transfer::Copy));
    assert_eq!(op(&temp, &Place::Bin, NONE), Op::Nothing);
}

#[test]
fn a_menu_begins_with_what_happens_without_one() {
    let lines = menu_lines(Path::new(r"D:\R&D"), Transfer::Copy, Allowed::ALL);
    let order: Vec<Transfer> = lines.iter().map(|(how, _)| *how).collect();
    assert_eq!(order, [Transfer::Copy, Transfer::Move, Transfer::Link]);
    for (how, text) in &lines[..2] {
        assert!(text.contains("R&&D"), "{how:?}: {text}");
    }
    assert!(!lines[2].1.is_empty());
    let copy_only = Allowed {
        moves: false,
        links: false,
        ..Allowed::ALL
    };
    let lines = menu_lines(Path::new(r"D:\a"), Transfer::Copy, copy_only);
    assert_eq!(lines.len(), 1);
}

#[test]
fn new_icons_find_a_place_where_they_were_let_go() {
    // 10 columns of 5.
    let grid = Grid::new((0, 0, 1000, 500), (0, 0), (100, 100), (0, 0), 0);
    let at = (350, 325);
    assert_eq!(
        spots(&grid, at, 3, true, &[(300, 400)]),
        [(300, 300), (400, 0), (400, 100)],
        "one after the other, not on the icon that is there"
    );
    assert_eq!(
        spots(&grid, (950, 425), 2, true, &[(0, 0)]),
        [(900, 400), (0, 100)],
        "after the last cell comes the first"
    );
    let full: Vec<_> = (0..50).map(|n| grid.cell_pos(grid.seq_cell(n))).collect();
    assert_eq!(spots(&grid, at, 1, true, &full), [(300, 300)]);

    assert_eq!(spots(&grid, at, 1, false, &[]), [(300, 300)]);
    assert_eq!(
        spots(&grid, (350, 425), 2, false, &[]),
        [(300, 400), (400, 400)],
        "the next column"
    );
    for place in spots(&grid, (990, 490), 60, false, &[]) {
        assert!(
            (0..=900).contains(&place.0) && (0..=400).contains(&place.1),
            "{place:?}"
        );
    }
}

#[test]
fn a_new_file_gets_the_place_that_was_kept_for_it() {
    let desktop = Path::new(r"C:\Users\me\Desktop");
    let old = DesktopTarget::File(desktop.join("old.txt"));
    let new = desktop.join("new.txt");
    show(vec![old.clone()]);
    let placed = super::super::with_state_mut(|st| {
        st.layout.snap_to_grid = true;
        st.relayout(Record::NewOnly);
        let wanted = st.grid.cell_pos(st.grid.seq_cell(8));
        st.reserve(std::slice::from_ref(&new), (wanted.0 + 40, wanted.1 + 30));
        let new = entry(&file_key(&new), DesktopTarget::File(new));
        // The scan that finds it.
        st.entries = vec![new, entry(&file_key(&desktop.join("old.txt")), old)];
        st.relayout(Record::NewOnly);
        (st.positions[0], wanted)
    });
    let (place, wanted) = placed.unwrap();
    assert_eq!(place, wanted);
}

#[test]
fn a_file_let_go_on_a_folder_goes_into_it() {
    let _ole = ComThread::ole();
    let disk = Disk::new();
    let (file, to) = (disk.file(r"from\a.txt"), disk.folder(r"desktop\to"));
    show(vec![DesktopTarget::ThisPc, DesktopTarget::Dir(to.clone())]);
    let drag = Drag::of_file(&file);

    assert_eq!(drag.enter(over_icon(0), MK_LBUTTON), DROPEFFECT_NONE);
    assert_eq!(marked(), None);
    assert_eq!(drag.over(over_icon(1), MK_LBUTTON), DROPEFFECT_MOVE);
    assert_eq!(marked(), Some(1), "the folder shows that it takes it");
    let ctrl = MK_LBUTTON | MK_CONTROL;
    assert_eq!(drag.over(over_icon(1), ctrl), DROPEFFECT_COPY);
    assert_eq!(drag.over(over_icon(1), ctrl | MK_SHIFT), DROPEFFECT_LINK);

    // It is told of a copy: a program that hears of a move deletes the file itself.
    assert_eq!(drag.let_go(over_icon(1), UP), DROPEFFECT_COPY);
    assert_eq!(marked(), None);
    wait_until("the file is moved", || {
        to.join("a.txt").exists() && !file.exists()
    });
    assert!(expected_in(&to).is_empty(), "not on the desktop itself");
}

#[test]
fn a_file_let_go_on_the_desktop_shows_up_there() {
    let _ole = ComThread::ole();
    let disk = Disk::new();
    let file = disk.file(r"from\a.txt");
    show(vec![DesktopTarget::RecycleBin]);
    let drag = Drag::of_file(&file);
    let ctrl = MK_LBUTTON | MK_CONTROL;
    assert_eq!(drag.enter(SPACE, ctrl), DROPEFFECT_COPY);
    assert_eq!(marked(), None, "the desktop itself isn't marked");
    assert_eq!(drag.let_go(SPACE, MK_CONTROL), DROPEFFECT_COPY);
    let copy = disk.desktop.join("a.txt");
    wait_until("the file is copied", || copy.exists());
    assert!(file.exists());
    assert_eq!(expected_in(&disk.desktop), [(vec![copy], SPACE)]);
}

#[test]
fn an_attachment_let_go_on_the_desktop_is_written_there() {
    let _ole = ComThread::ole();
    let disk = Disk::new();
    show(Vec::new());
    let drag = Drag::of(FakeSource::new(vec![FakeItem::memory("信.txt", b"hello")]));
    assert_eq!(drag.enter(SPACE, MK_LBUTTON), DROPEFFECT_COPY);
    assert_eq!(drag.let_go(SPACE, UP), DROPEFFECT_COPY);
    let letter = disk.desktop.join("信.txt");
    wait_until("the letter is there", || {
        std::fs::read(&letter).is_ok_and(|bytes| bytes == b"hello")
    });
    assert_eq!(expected_in(&disk.desktop), [(vec![letter], SPACE)]);
}

#[test]
fn a_drop_waits_for_a_shortcut_that_was_not_read_yet() {
    let _ole = ComThread::ole();
    let disk = Disk::new();
    let (file, to) = (disk.file(r"from\a.txt"), disk.folder("elsewhere"));
    let made = desktop_shortcut::create_shortcuts_in(&disk.desktop, std::slice::from_ref(&to), "");
    let link = made.into_iter().next().unwrap().unwrap();
    show(vec![DesktopTarget::File(link)]);
    let drag = Drag::of_file(&file);
    // The drag shows a copy, which promises the least, until the shortcut is read.
    let first = drag.enter(over_icon(0), MK_LBUTTON);
    assert!(first == DROPEFFECT_COPY || first == DROPEFFECT_MOVE);
    forget();
    assert_eq!(drag.let_go(over_icon(0), UP), DROPEFFECT_COPY);
    wait_until("the file is where the shortcut leads", || {
        to.join("a.txt").exists() && !file.exists()
    });
}

#[test]
fn a_right_drag_asks_after_the_drop() {
    let _ole = ComThread::ole();
    let disk = Disk::new();
    let file = disk.file(r"from\a.txt");
    show(Vec::new());
    let drag = Drag::of_file(&file);
    assert_eq!(drag.enter(SPACE, MK_RBUTTON), DROPEFFECT_MOVE);
    assert_eq!(drag.let_go(SPACE, UP), DROPEFFECT_COPY);
    assert!(file.exists(), "nothing happens before the answer");
    let asked = QUESTIONS.take();
    let [question] = asked.as_slice() else {
        panic!("{} questions", asked.len());
    };
    assert_eq!(question.dest, disk.desktop);
    assert_eq!(question.default, Transfer::Move);
    assert_eq!(question.offers, Allowed::ALL);
    assert_eq!(question.at, Some(SPACE));
}

#[test]
fn icons_of_the_desktop_go_where_they_are_let_go() {
    let disk = Disk::new();
    let (note, to) = (disk.file(r"desktop\a.txt"), disk.folder(r"desktop\to"));
    show(vec![
        DesktopTarget::Dir(to.clone()),
        DesktopTarget::File(note.clone()),
        DesktopTarget::ThisPc,
    ]);
    let notes = || vec![note.clone()];
    assert!(!let_go(SPACE, &[1], notes(), NONE), "only a new place");
    assert!(!let_go(over_icon(2), &[1], notes(), NONE));
    assert!(
        !let_go(over_icon(0), &[1, 2], notes(), NONE),
        "This PC can't be put into a folder"
    );
    assert!(let_go(SPACE, &[1], notes(), CTRL), "a copy beside it");
    wait_until("the copy is there and has its place", || {
        std::fs::read_dir(&disk.desktop).unwrap().count() == 3
            && !expected_in(&disk.desktop).is_empty()
    });
    assert!(let_go(over_icon(0), &[1], notes(), NONE));
    wait_until("the note is in the folder", || {
        to.join("a.txt").exists() && !note.exists()
    });
}
