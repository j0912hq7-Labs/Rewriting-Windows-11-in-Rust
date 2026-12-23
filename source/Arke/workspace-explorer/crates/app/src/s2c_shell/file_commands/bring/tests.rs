//! Files brought into folders for real. Nothing here has a question to ask, so no window opens.

use arke_platform::windows::virtual_drop::tests::{FakeItem, FakeSource, scratch};

use super::super::super::desktop::expected_in;
use super::*;

const AT: (i32, i32) = (40, 60);

fn file(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    std::fs::write(&path, name).unwrap();
    path
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn what_is_let_go_shows_up_where_it_was_let_go() {
    let (from, _from) = scratch("bring-from");
    let (to, _to) = scratch("bring-to");
    let (a, b) = (file(&from, "a.txt"), file(&from, "B.txt"));

    let copy = Bring::Copy(vec![a.clone(), b.clone()]);
    copy.run(None, to.clone(), Some(AT)).unwrap();
    assert_eq!(names(&to), ["B.txt", "a.txt"]);
    let places = expected_in(&to);
    assert_eq!(places.len(), 1, "both at once, before they are there");
    assert_eq!(places[0].1, AT);
    assert_eq!(places[0].0.len(), 2);

    // Beside itself it gets a name that only Windows knows.
    let again = Bring::Copy(vec![to.join("a.txt")]);
    again.run(None, to.clone(), Some(AT)).unwrap();
    assert_eq!(names(&to).len(), 3);
    let places = expected_in(&to);
    let [(new, _)] = places.as_slice() else {
        panic!("{places:?}");
    };
    assert!(new[0].exists() && new[0] != to.join("a.txt"));

    let (third, _third) = scratch("bring-third");
    let away = Bring::Move(vec![to.join("B.txt")]);
    away.run(None, third.clone(), None).unwrap();
    assert_eq!(names(&third), ["B.txt"]);
    assert!(expected_in(&third).is_empty(), "no place without a desktop");

    let links = Bring::Links(vec![a, b]);
    links.run(None, third.clone(), Some(AT)).unwrap();
    assert_eq!(names(&third).len(), 3);
    assert_eq!(names(&from).len(), 2, "a shortcut leaves the file alone");
    assert_eq!(expected_in(&third).len(), 1);
}

#[test]
fn files_from_nowhere_are_whole_when_they_show_up() {
    let _com = ComThread::init();
    let (to, _to) = scratch("bring-virtual");
    let source = FakeSource::new(vec![
        FakeItem::folder("相册"),
        FakeItem::memory(r"相册\1.txt", b"one"),
        FakeItem::stream("big.bin", 3_000_000),
    ]);
    let seen = source.seen();
    let files = VirtualDrop::take(&source.data()).unwrap();
    let what = Bring::Virtual(Box::new(files));
    what.run(None, to.clone(), Some(AT)).unwrap();
    assert_eq!(names(&to), ["big.bin", "相册"]);
    assert_eq!(std::fs::read(to.join(r"相册\1.txt")).unwrap(), b"one");
    assert_eq!(to.join("big.bin").metadata().unwrap().len(), 3_000_000);
    let places = expected_in(&to);
    assert_eq!(places.len(), 1, "{places:?}");
    assert_eq!(places[0].0.len(), 2);
    assert!(
        !seen.told.lock().is_empty(),
        "the source hears how it ended"
    );
}

#[test]
fn files_held_for_a_drop_go_with_their_folder() {
    let held = || {
        let folder = new_drop_folder().unwrap();
        (file(&folder, "a.txt"), folder)
    };
    let (dropped, folder) = held();
    discard(std::slice::from_ref(&dropped));
    assert!(!folder.exists());

    let (to, _to) = scratch("bring-held");
    let (dropped, folder) = held();
    let what = Bring::Held(vec![dropped]);
    what.run(None, to.clone(), Some(AT)).unwrap();
    assert_eq!(names(&to), ["a.txt"]);
    assert!(!folder.exists());
    assert_eq!(expected_in(&to).len(), 1);

    let theirs = file(&to, "b.txt");
    discard(std::slice::from_ref(&theirs));
    assert!(theirs.exists(), "only Arke's own folders are cleared");
}
