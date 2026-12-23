//! GPUI tests for the place that lists the phones and other portable devices (S2C): the address
//! `mtp://`, which names none of them. It is a page of its own with what is connected, or how to
//! have something shown, and never a folder of that name on the disk. The same for the other
//! addresses that name no server.

use super::screen::{self, Screen};
use super::*;
use crate::explorer::{CopyFiles, ErrorAction, GoUp, Refresh};
use arke_remote::testing_mtp::{FakeDevices, Node, Trip};

const HOME: &str = r"C:\home";
const LIST: &str = "mtp://";
const PIXEL: &str = "pixel-7-3fa2c1";

/// A download folder for the connections, and the guard that deletes it when dropped.
fn cache_dir() -> (PathBuf, tempfile::TempDir) {
    let guard = tempfile::Builder::new()
        .prefix("arke-app-devices-")
        .tempdir()
        .unwrap();
    (guard.path().to_path_buf(), guard)
}

/// A window on [`HOME`] with `devices` connected, read by a screen reader.
fn window<'a>(
    cx: &'a mut TestAppContext,
    devices: &Arc<FakeDevices>,
    cache: &Path,
) -> (Entity<Explorer>, &'a mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_dir(HOME, vec![file("a.txt", 1)]);
    let remotes = crate::remote_shell::test_remotes_with(
        Arc::clone(devices) as Arc<dyn arke_remote::mtp::Portable>,
        cache.to_path_buf(),
    );
    let services = Services {
        fs: Arc::new(arke_remote::RoutingFs::new(fs, Arc::clone(&remotes))),
        shell: Arc::new(crate::remote_shell::RemoteShell::new(
            Arc::new(FakeShell::default()),
            Arc::clone(&remotes),
        )),
        remotes,
    };
    let (ws, cx) = setup_workspace_services(cx, services, PathBuf::from(HOME));
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(HOME));
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    screen::connect(cx);
    (view, cx)
}

fn plug_pixel(devices: &FakeDevices) {
    devices.plug(
        PIXEL,
        "Pixel 7",
        Node::folder([("Internal", Node::folder([("DCIM", Node::folder([]))]))]),
    );
}

/// A Pixel 7 with one picture in `Internal/DCIM`, whose path this is.
fn plug_pixel_with_a_picture(devices: &FakeDevices) -> String {
    let dcim = Node::folder([("a.jpg", Node::file(b"jpeg bytes"))]);
    devices.plug(
        PIXEL,
        "Pixel 7",
        Node::folder([("Internal", Node::folder([("DCIM", dcim)]))]),
    );
    format!("{LIST}{PIXEL}/Internal/DCIM")
}

/// Has the phones read again, once: Windows gave notice of one.
fn read_phones(view: &Entity<Explorer>, cx: &mut VisualTestContext) {
    let remotes = view.read_with(cx, |v, _| Arc::clone(&v.services.remotes));
    cx.update(|_, cx| crate::remote_shell::refresh_phones(remotes, cx));
    cx.run_until_parked();
}

/// Why the folder of the page shown can't be shown; `None` with anything else on screen.
fn page_says(v: &Explorer) -> Option<String> {
    v.failed.as_ref().map(|failed| failed.reason.clone())
}

/// Types `text` in the address bar and presses Enter.
fn type_address(cx: &mut VisualTestContext, text: &str) {
    cx.dispatch_action(FocusPathBar);
    cx.simulate_input(text);
    cx.simulate_keystrokes("enter");
}

/// What a screen reader reads out where there are no files of a phone to show; empty elsewhere.
fn no_files(cx: &mut VisualTestContext) -> String {
    let screen = Screen::read(cx);
    let titles = [t!("list.no_devices"), t!("list.no_storages")];
    screen
        .with_role("Status")
        .find(|n| titles.iter().any(|title| n.label().contains(&**title)))
        .map_or_default(|n| n.label().to_owned())
}

/// The items listed, as shown.
fn shown(v: &Explorer) -> Vec<String> {
    v.view().map_or_default(|view| {
        view.iter()
            .map(|entry| entry.shown_name().to_owned())
            .collect()
    })
}

/// However it is spelled, the address of no device opens the list of them, and with none
/// connected that says so and has a button to look again: it finds the phone connected since.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn an_address_without_a_device_opens_the_list_of_them(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let (view, cx) = window(cx, &devices, &cache);
    for typed in [
        "mtp:",
        "mtp:/",
        "mtp://",
        "MTP://",
        "  Mtp:\\\\ ",
        "\"mtp://\"",
    ] {
        view.update(cx, |v, cx| {
            v.navigate(PathBuf::from(HOME), NavKind::New, cx);
        });
        wait_until(cx, &view, "back home", loaded(HOME));
        type_address(cx, typed);
        wait_until(cx, &view, typed, loaded(LIST));
        view.read_with(cx, |v, _| {
            assert!(v.error.is_none() && v.failed.is_none(), "{typed}");
        });
        let page = no_files(cx);
        for said in ["list.no_devices", "list.no_devices_hint"] {
            assert!(page.contains(&*t!(said)), "{typed}: {page:?}");
        }
    }
    assert_eq!(path_bar::crumbs(cx), [t!("list.devices")]);
    cx.dispatch_action(GoUp);
    cx.run_until_parked();
    view.read_with(cx, |v, _| assert!(loaded(LIST)(v), "nothing is above it"));

    plug_pixel(&devices);
    look_again(cx);
    wait_until(cx, &view, "the phone", |v| shown(v) == ["Pixel 7"]);
    assert_eq!(no_files(cx), "", "the note is gone");
}

/// Presses the page's own button.
fn look_again(cx: &mut VisualTestContext) {
    let at = cx
        .debug_bounds("phones-refresh")
        .expect("a button to look again");
    cx.simulate_click(at.center(), gpui::Modifiers::none());
    cx.run_until_parked();
}

/// A phone is listed by its name with a phone's icon, and opens; Up goes back to the list with
/// it selected.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn a_listed_device_opens_and_up_goes_back_to_it(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    devices.plug("13-0a1b2c", "小米 13", Node::folder([]));
    plug_pixel(&devices);
    let (view, cx) = window(cx, &devices, &cache);
    type_address(cx, "mtp:");
    wait_until(cx, &view, "the phones", |v| {
        loaded(LIST)(v) && shown(v) == ["Pixel 7", "小米 13"]
    });
    crate::explorer::drawn::take();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let drawn = crate::explorer::drawn::take();
    for (key, name) in [(PIXEL, "Pixel 7"), ("13-0a1b2c", "小米 13")] {
        let marks = &drawn[key];
        for mark in ["icon: device".to_owned(), format!("name: {name}")] {
            assert!(marks.contains(&mark), "{mark}: {marks:?}");
        }
    }

    let row = cx
        .debug_bounds("name:pixel-7-3fa2c1")
        .expect("the phone's row");
    cx.simulate_click(row.center(), gpui::Modifiers::none());
    cx.simulate_keystrokes("enter");
    let top = format!("{LIST}{PIXEL}");
    wait_until(cx, &view, "the phone's storages", loaded(&top));
    view.read_with(cx, |v, _| assert_eq!(names(v), ["Internal"]));

    cx.dispatch_action(GoUp);
    wait_until(cx, &view, "the list again", loaded(LIST));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(selected_name(v).as_deref(), Some(PIXEL));
    });
}

/// Windows' notice of a phone coming or going fills and empties the list on its own.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn the_list_follows_what_is_plugged_in(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let (view, cx) = window(cx, &devices, &cache);
    type_address(cx, LIST);
    wait_until(cx, &view, "the empty list", loaded(LIST));
    let remotes = view.read_with(cx, |v, _| Arc::clone(&v.services.remotes));
    let notice = |cx: &mut VisualTestContext| {
        let remotes = Arc::clone(&remotes);
        cx.update(|_, cx| crate::remote_shell::phones_changed(remotes, cx));
    };

    plug_pixel(&devices);
    notice(cx);
    wait_until(cx, &view, "plugged in", |v| shown(v) == ["Pixel 7"]);
    // Now that it is known, its name will do in the address bar; one of no phone won't.
    type_address(cx, "mtp://pixel 7/Internal");
    let internal = format!("{LIST}{PIXEL}/Internal");
    wait_until(cx, &view, "opened by its name", loaded(&internal));
    type_address(cx, LIST);
    wait_until(cx, &view, "the list again", loaded(LIST));

    devices.unplug(PIXEL);
    notice(cx);
    wait_until(cx, &view, "pulled out", |v| {
        loaded(LIST)(v) && shown(v).is_empty()
    });
}

/// A phone that is locked, or only charges, shares no storage: its page says what to do on the
/// phone, not that files can be dropped there. It fills when the button is pressed, and by itself
/// when Windows tells of the phone again.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn a_phone_that_shares_nothing_says_what_to_do_on_it(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let (view, cx) = window(cx, &devices, &cache);
    let remotes = view.read_with(cx, |v, _| Arc::clone(&v.services.remotes));
    let top = format!("{LIST}{PIXEL}");
    for by_itself in [false, true] {
        devices.unplug(PIXEL);
        devices.plug(PIXEL, "Pixel 7", Node::folder([]));
        type_address(cx, LIST);
        wait_until(cx, &view, "the phone", |v| {
            loaded(LIST)(v) && shown(v) == ["Pixel 7"]
        });
        type_address(cx, &top);
        wait_until(cx, &view, "the phone's top", loaded(&top));
        let page = no_files(cx);
        for said in ["list.no_storages", "list.no_storages_hint"] {
            assert!(page.contains(&*t!(said)), "{page:?}");
        }

        devices.unplug(PIXEL);
        plug_pixel(&devices);
        if by_itself {
            let remotes = Arc::clone(&remotes);
            cx.update(|_, cx| crate::remote_shell::phones_changed(remotes, cx));
        } else {
            look_again(cx);
        }
        wait_until(cx, &view, "its storage", |v| shown(v) == ["Internal"]);
        assert_eq!(no_files(cx), "", "{by_itself}: the note is gone");
    }
}

/// Nothing can be put in the list of devices or in a device's list of storages, taken from it, or
/// given another name there: no key and no menu does it, nobody is asked about it first, and the
/// device isn't told to.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn nothing_is_changed_above_a_storages_folders(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    plug_pixel(&devices);
    let (view, cx) = window(cx, &devices, &cache);
    // Something to paste.
    let row = cx.debug_bounds("name:a.txt").expect("the file's row");
    cx.simulate_click(row.center(), gpui::Modifiers::none());
    cx.dispatch_action(CopyFiles);
    cx.run_until_parked();

    let refused = arke_remote::RemoteError::ReadOnly.to_string();
    let taken = ["menu.cut", "menu.rename", "menu.delete"];
    let put = ["menu.paste", "menu.new", "menu.new_folder"];
    let top = format!("{LIST}{PIXEL}");
    for (place, item, row) in [
        (LIST, "Pixel 7", "name:pixel-7-3fa2c1"),
        (&top, "Internal", "name:Internal"),
    ] {
        type_address(cx, place);
        wait_until(cx, &view, place, |v| loaded(place)(v) && shown(v) == [item]);
        for at in [Some(0), None] {
            right_click(&view, cx, at);
            let labels = menu_labels(&view, cx).expect("a menu");
            let offers = |key: &&str| {
                let command = t!(*key);
                labels.iter().any(|label| label.starts_with(&*command))
            };
            // A storage does take new folders: its own menu has them.
            let in_storage = at.is_some() && place != LIST;
            let puts = put.iter().any(offers);
            assert_eq!(puts, in_storage, "{place}, {at:?}: {labels:?}");
            assert!(!taken.iter().any(offers), "{place}, {at:?}: {labels:?}");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }

        let row = cx.debug_bounds(row).expect("the item's row");
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        for keys in [
            "f2",
            "ctrl-shift-n",
            "ctrl-v",
            "delete",
            "shift-delete",
            "ctrl-x",
        ] {
            view.update(cx, |v, _| v.error = None);
            cx.simulate_keystrokes(keys);
            wait_until(cx, &view, keys, |v| v.error.is_some());
            view.read_with(cx, |v, _| {
                let error = v.error.clone().unwrap();
                assert!(error.contains(&refused), "{place}, {keys}: {error}");
                assert!(v.renaming.is_none(), "{place}, {keys}");
                assert!(v.confirm_title().is_none(), "{place}, {keys}");
            });
        }
        assert!(devices.journal().is_empty(), "{:?}", devices.journal());
        // What was refused isn't marked as cut either, and what was copied is still there to paste.
        let shell = view.read_with(cx, |v, _| Arc::clone(&v.services.shell));
        let read = std::thread::spawn(move || shell.clipboard_files().unwrap());
        let (files, _) = read.join().unwrap().expect("the copied file");
        assert_eq!(files.paths, [PathBuf::from(format!(r"{HOME}\a.txt"))]);
        assert!(!files.cut);
    }
}

/// An address with nothing in it that Arke could go to says so on its page, which leads nowhere
/// but back to the address: no folder of that name is looked for on the disk (`C:\home\ftp:`).
/// A phone that isn't there is said to be gone.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn an_address_that_leads_nowhere_says_why(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let (view, cx) = window(cx, &devices, &cache);
    let bad = |scheme: &str| arke_remote::RemoteError::BadAddress(scheme.to_owned()).to_string();
    let gone = arke_remote::RemoteError::DeviceGone.to_string();
    for (typed, said) in [
        ("ftp://", bad("ftp")),
        ("FTP:/", bad("ftp")),
        ("ftp://nas:99999/a", bad("ftp")),
        ("dav://", bad("dav")),
        ("sftp://", arke_remote::RemoteError::NoSftp.to_string()),
        ("mtp://nokia-3310", gone.clone()),
        ("mtp://nokia-3310/Internal", gone),
    ] {
        view.update(cx, |v, _| {
            v.error = None;
            v.failed = None;
        });
        type_address(cx, typed);
        wait_until(cx, &view, typed, |v| {
            v.error.is_some() || v.failed.is_some()
        });
        let text = view.read_with(cx, |v, _| {
            let failed = v.failed.as_ref().map(|failed| failed.reason.clone());
            v.error.clone().or(failed).unwrap()
        });
        assert!(text.contains(&said), "{typed}: {text}");
        assert!(!text.contains(HOME), "{typed}: {text}");
    }
}

/// 6.11.4: the cable is pulled while something is copied into the folder shown. The message is
/// about the copy and stays; that the phone is gone is said in the folder's place. It was "can't
/// open …: cancelled" in the message's place, over files that weren't there any more. The folder
/// comes back with the phone, whatever its page's first button or Refresh would have done.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn a_phone_pulled_out_takes_its_folder_along(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let dcim = plug_pixel_with_a_picture(&devices);
    let (view, cx) = window(cx, &devices, &cache);
    type_address(cx, &dcim);
    wait_until(cx, &view, "the pictures", loaded(&dcim));

    let film = cache.join("film.mp4");
    std::fs::write(&film, [7; 64]).unwrap();
    devices.trip(PIXEL, 16, Trip::Unplug);
    let op = FileOp::Copy {
        sources: vec![film],
        dest: PathBuf::from(&dcim),
    };
    let follow = crate::explorer::ops::OpFollowUp::default();
    view.update(cx, |v, cx| v.run_op(op, follow, cx));
    let gone = arke_remote::RemoteError::DeviceGone.to_string();
    wait_until(cx, &view, "the phone is gone", |v| v.failed.is_some());
    let told = view.read_with(cx, |v, _| {
        assert_eq!(page_says(v).as_deref(), Some(&*gone));
        assert_eq!(
            v.display_path(),
            Some(Path::new(&dcim)),
            "still that folder"
        );
        assert!(shown(v).is_empty(), "nothing of it is left on screen");
        v.error.clone().expect("the copy's own message")
    });
    assert!(told.contains("film.mp4"), "{told}");

    // Windows tells of it as well, and once more when the phone is back.
    read_phones(&view, cx);
    view.read_with(cx, |v, _| {
        assert_eq!(page_says(v).as_deref(), Some(&*gone));
        assert_eq!(v.error.as_ref(), Some(&told));
    });
    devices.replug(PIXEL);
    read_phones(&view, cx);
    wait_until(cx, &view, "the pictures again", loaded(&dcim));
    view.read_with(cx, |v, _| {
        assert!(shown(v).contains(&"a.jpg".to_owned()), "{:?}", shown(v));
        assert!(v.failed.is_none());
        assert_eq!(v.error.as_ref(), Some(&told), "nobody closed the message");
        assert_eq!(
            v.history.back_target(),
            Some(&arke_core::Location::Folder(HOME.into())),
            "no step in the history"
        );
    });
}

/// Without a copy under way there is no message at all. The page is left by its first button and
/// by Refresh too; a message about something else, shown at the same time, keeps its own button.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn the_page_of_a_phone_that_is_gone_opens_its_folder_again(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let dcim = plug_pixel_with_a_picture(&devices);
    let (view, cx) = window(cx, &devices, &cache);
    type_address(cx, &dcim);
    wait_until(cx, &view, "the pictures", loaded(&dcim));
    let failed_copy = FileOp::Copy {
        sources: vec![PathBuf::from(format!(r"{HOME}\a.txt"))],
        dest: PathBuf::from(&dcim),
    };
    for by_button in [false, true] {
        devices.unplug(PIXEL);
        read_phones(&view, cx);
        wait_until(cx, &view, "the phone is gone", |v| v.failed.is_some());
        view.read_with(cx, |v, _| assert_eq!(v.error, None, "no message"));
        view.update(cx, |v, cx| {
            v.error = Some("not copied".to_owned());
            v.error_action = Some(ErrorAction::RetryOp(Box::new(failed_copy.clone())));
            cx.notify();
        });
        cx.run_until_parked();

        devices.replug(PIXEL);
        if by_button {
            let button = t!("toast.retry");
            // The page's is drawn before the message's.
            let retry = Screen::read(cx)
                .with_role("Button")
                .find(|n| n.label() == button)
                .expect("a button to open it again")
                .id();
            cx.simulate_a11y_action(retry, gpui::AccessibleAction::Click);
        } else {
            cx.dispatch_action(Refresh);
        }
        wait_until(cx, &view, "the pictures again", loaded(&dcim));
        view.read_with(cx, |v, _| {
            assert_eq!(shown(v), ["a.jpg"], "{by_button}: the copy isn't run again");
        });
        view.update(cx, |v, _| {
            v.error = None;
            v.error_action = None;
        });
    }
    assert!(devices.journal().is_empty(), "{:?}", devices.journal());
}

/// 6.11.6: a phone tells nobody that it was unlocked. The page that asks the user to do so finds
/// out by itself, and asks no longer than it is on screen.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn an_unlocked_phone_shows_its_storage_by_itself(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    devices.plug(PIXEL, "Pixel 7", Node::folder([]));
    let (view, cx) = window(cx, &devices, &cache);
    let top = format!("{LIST}{PIXEL}");
    type_address(cx, &top);
    wait_until(cx, &view, "the phone's top", loaded(&top));
    assert!(no_files(cx).contains(&*t!("list.no_storages")));

    devices.unplug(PIXEL);
    plug_pixel(&devices);
    wait_until_ticking(cx, &view, "its storage", |v| shown(v) == ["Internal"]);
    assert_eq!(no_files(cx), "");

    // Nothing is asked any more: not here, and not once such a page was left.
    let quiet = |cx: &mut VisualTestContext, what: &str| {
        let before = devices.listings();
        for _ in 0..10 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(devices.listings(), before, "{what}");
    };
    quiet(cx, "with its storage on screen");
    devices.unplug(PIXEL);
    devices.plug(PIXEL, "Pixel 7", Node::folder([]));
    cx.dispatch_action(Refresh);
    wait_until(cx, &view, "empty again", |v| {
        loaded(&top)(v) && shown(v).is_empty()
    });
    cx.run_until_parked();
    type_address(cx, HOME);
    wait_until(cx, &view, "elsewhere", loaded(HOME));
    quiet(cx, "elsewhere");
}

/// A phone plugged in again is locked at first: the folder that was open says so and comes back
/// once the phone is unlocked.
#[gpui::test]
#[cfg_attr(not(windows), ignore = "written with Windows paths")]
fn a_phone_plugged_in_again_is_waited_for_while_it_is_locked(cx: &mut TestAppContext) {
    let (cache, _guard) = cache_dir();
    let devices = Arc::new(FakeDevices::default());
    let dcim = plug_pixel_with_a_picture(&devices);
    let (view, cx) = window(cx, &devices, &cache);
    type_address(cx, &dcim);
    wait_until(cx, &view, "the pictures", loaded(&dcim));
    devices.unplug(PIXEL);
    read_phones(&view, cx);
    wait_until(cx, &view, "the phone is gone", |v| v.failed.is_some());

    devices.replug(PIXEL);
    devices.set_locked(PIXEL, true);
    read_phones(&view, cx);
    let locked = arke_remote::RemoteError::Locked.to_string();
    wait_until(cx, &view, "it is locked", |v| {
        page_says(v).as_deref() == Some(&*locked)
    });
    view.read_with(cx, |v, _| assert_eq!(v.error, None));
    devices.set_locked(PIXEL, false);
    wait_until_ticking(cx, &view, "the pictures again", loaded(&dcim));
}
