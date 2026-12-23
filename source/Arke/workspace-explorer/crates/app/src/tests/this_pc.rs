//! GPUI tests for This PC's properties, Windows' classic System page: it opens from This PC's
//! heading in the sidebar and from Home, which stands for This PC, with the mouse and with
//! Alt+Enter. A card or a row of its own keeps its own menu and properties.

use gpui::{Modifiers, MouseButton, point, px};

use super::*;
use crate::properties::Properties;
use crate::settings::SettingsStore;
use crate::shell::{Place, PlaceKind};

fn drive(letter: char) -> Place {
    Place {
        label: format!("Local Disk ({letter}:)"),
        path: PathBuf::from(format!(r"{letter}:\")),
        kind: PlaceKind::Drive {
            remote: false,
            space: None,
        },
    }
}

fn refresh(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn key(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    refresh(cx);
}

/// A window on `C:\work` with the drives `C:` and `D:` and one favorite.
fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, Arc<FakeShell>, &mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\", vec![dir("music"), dir("work")]);
    fs.insert_dir(r"C:\music", Vec::new());
    fs.insert_dir(r"C:\work", vec![file("a.txt", 1)]);
    fs.insert_dir(r"D:\", Vec::new());
    let shell = Arc::new(FakeShell::default());
    shell.extra_places.lock().extend([drive('C'), drive('D')]);
    let (ws, cx) = setup_workspace_with(cx, fs, Arc::clone(&shell), r"C:\work");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", |v| {
        loaded(r"C:\work")(v) && v.places.len() > 2
    });
    cx.simulate_resize(gpui::size(px(1200.), px(900.)));
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |s, cx| {
            s.update(
                |st| {
                    st.favorites = Some(vec![PathBuf::from(r"C:\music")]);
                    // Listed on Home, among the drives.
                    st.recycle_pinned = false;
                },
                cx,
            );
        });
    });
    screen::connect(cx);
    refresh(cx);
    (ws, shell, cx)
}

/// Waits until the System page was asked for `times` times.
fn system_page(cx: &mut VisualTestContext, shell: &FakeShell, times: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        refresh(cx);
        let asked = shell.system_page.load(Ordering::Relaxed);
        assert!(asked <= times, "asked for {asked} times, not {times}");
        if asked == times {
            return;
        }
        assert!(Instant::now() < deadline, "the System page opens");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// How many of Arke's own Properties windows are open.
fn property_windows(cx: &VisualTestContext) -> usize {
    cx.windows()
        .into_iter()
        .filter(|w| w.downcast::<Properties>().is_some())
        .count()
}

/// Presses `button` on the page's empty end, below the cards.
fn press_beside(cx: &mut VisualTestContext, button: MouseButton) {
    let at = point(px(900.), px(850.));
    cx.simulate_mouse_down(at, button, Modifiers::none());
    cx.simulate_mouse_up(at, button, Modifiers::none());
    refresh(cx);
}

#[gpui::test]
fn the_sidebars_this_pc_opens_the_system_page(cx: &mut TestAppContext) {
    let (ws, shell, cx) = window(cx);
    let properties = t!("menu.properties").into_owned();
    side_menus::right_click(cx, "this-pc-header");
    let rows = side_menus::drawn(cx).expect("the heading's menu");
    assert_eq!(
        rows[..2],
        [format!("{properties} [Alt+Enter]"), "-".to_owned()]
    );
    side_menus::pick(cx, &properties);
    system_page(cx, &shell, 1);

    // No other section is This PC.
    side_menus::right_click(cx, "network-header");
    let rows = side_menus::labels(cx).expect("the heading's menu");
    assert!(!rows.contains(&properties), "{rows:?}");
    key(cx, "escape");

    // The keyboard on the heading, then on the drive under it, which has its own properties.
    key(cx, "f6");
    key(cx, "home");
    let go_to = |row: &str, cx: &mut VisualTestContext| {
        for _ in 0..40 {
            if ws
                .update(cx, |ws, cx| ws.sidebar().read(cx).cursor())
                .as_deref()
                == Some(row)
            {
                return;
            }
            key(cx, "down");
        }
        panic!("the keyboard never came to {row}");
    };
    go_to("section-this-pc-header", cx);
    key(cx, "alt-enter");
    system_page(cx, &shell, 2);
    assert_eq!(property_windows(cx), 0, "Windows' page only");
    go_to(r"tree-0-C:\", cx);
    key(cx, "alt-enter");
    assert_eq!(property_windows(cx), 1, "the drive's");
    system_page(cx, &shell, 2);
}

#[gpui::test]
fn home_has_this_pcs_menu_beside_its_cards(cx: &mut TestAppContext) {
    let (_ws, shell, cx) = window(cx);
    open_home(cx, false);
    refresh(cx);
    let properties = t!("menu.properties").into_owned();
    press_beside(cx, MouseButton::Right);
    assert_eq!(side_menus::labels(cx), Some(vec![properties.clone()]));
    // Once more at the very same point: the menu stays.
    press_beside(cx, MouseButton::Right);
    assert_eq!(side_menus::labels(cx), Some(vec![properties.clone()]));
    side_menus::pick(cx, &properties);
    system_page(cx, &shell, 1);

    // The cards have their own menus, the Recycle Bin's card none.
    side_menus::right_click(cx, "home-card Local Disk (D:)");
    let drive = side_menus::labels(cx).expect("the drive's menu");
    assert!(drive.len() > 1, "{drive:?}");
    key(cx, "escape");
    side_menus::right_click(cx, "home-favorite music");
    let favorite = side_menus::labels(cx).expect("the favorite's menu");
    assert!(favorite.len() > 1, "{favorite:?}");
    key(cx, "escape");
    side_menus::right_click(cx, &format!("home-card {}", t!("recycle.title")));
    assert_eq!(side_menus::labels(cx), None);
}

#[gpui::test]
fn alt_enter_on_home_is_for_this_pc_until_a_card_is_picked(cx: &mut TestAppContext) {
    let (_ws, shell, cx) = window(cx);
    open_home(cx, false);
    refresh(cx);
    key(cx, "alt-enter");
    system_page(cx, &shell, 1);
    assert_eq!(property_windows(cx), 0);

    // A picked drive: its own.
    let card = cx.debug_bounds("home-card Local Disk (D:)").expect("drawn");
    cx.simulate_click(card.center(), Modifiers::none());
    refresh(cx);
    key(cx, "alt-enter");
    assert_eq!(property_windows(cx), 1, "the drive's");
    system_page(cx, &shell, 1);

    // A click beside the cards picks nothing again.
    press_beside(cx, MouseButton::Left);
    key(cx, "alt-enter");
    system_page(cx, &shell, 2);
    assert_eq!(property_windows(cx), 1);
}

#[gpui::test]
fn a_system_page_that_does_not_open_is_reported(cx: &mut TestAppContext) {
    let (ws, shell, cx) = window(cx);
    shell.no_system_page.store(true, Ordering::Relaxed);
    side_menus::right_click(cx, "this-pc-header");
    side_menus::pick(cx, &t!("menu.properties"));
    system_page(cx, &shell, 1);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "the notice", |v| {
        v.notice
            .text
            .as_deref()
            .is_some_and(|text| text.contains("no Control Panel"))
    });
}
