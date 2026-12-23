//! S2C: Arke as a part of the Windows image (`crate::integrated_shell_product`), with the settings
//! the image starts with: no Get started, no What's new, nothing about updates, nothing in Settings
//! about taking folders over from File Explorer or removing Arke, and the classic context menu with
//! Windows' items in it. The other tests say when they are about the standalone Arke
//! ([`Standalone`]), and turn the image's menu off as they start.
//!
//! Built without the image's `S2C_WINDOWS_BUILD` there is nothing to check here.

use super::*;
use crate::build_info::Channel;
use crate::settings::{Settings, SettingsStore};
use crate::update::{Release, UpdateState};

fn in_the_image() -> bool {
    option_env!("S2C_WINDOWS_BUILD") == Some("29716")
}

fn change(cx: &mut VisualTestContext, f: impl FnOnce(&mut Settings)) {
    cx.update(|_, cx| SettingsStore::global(cx).update(cx, |s, cx| s.update(f, cx)));
    cx.run_until_parked();
}

fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", vec![file("a.txt", 1)]);
    setup_workspace(cx, fs, r"C:\o")
}

/// What Arke draws by itself about a first start, a new version of it, or an update.
const ANNOUNCEMENTS: [&str; 5] = [
    "welcome-page",
    "welcome-tip",
    "updated-notice",
    "update-notice",
    "update-badge-restart",
];

fn announced(cx: &mut VisualTestContext) -> Vec<&'static str> {
    ANNOUNCEMENTS
        .into_iter()
        .filter(|id| cx.debug_bounds(id).is_some())
        .collect()
}

/// The first start of an account, one after a new image, and an update found: Arke opens no page
/// and shows no notice of its own, whatever a profile of an older Arke has turned on.
#[gpui::test]
fn the_image_announces_nothing(cx: &mut TestAppContext) {
    if !in_the_image() {
        return;
    }
    super::whats_new::use_highlights();
    let (ws, cx) = window(cx);
    change(cx, |s| {
        s.onboarding_done = false;
        s.onboarding_offered = false;
        s.start_menu_offered = false;
        s.whats_new_auto = true;
        s.whats_new_seen = Some("0.2.0".into());
        s.update_auto = true;
    });
    for first_run in [true, false] {
        for version in ["0.3.1", "0.4.0"] {
            cx.update(|_, cx| {
                SettingsStore::global(cx).update(cx, |s, _| s.set_first_run_for_test(first_run));
                Workspace::pretend_build_for_test(version, Some(Channel::Stable), cx);
            });
            ws.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            let start = format!("{version}, first run: {first_run}");
            assert_eq!(announced(cx), [""; 0], "{start}");
            assert_eq!(tab_names(cx).len(), 1, "{start}: no tab of its own");
        }
    }

    let release = Release {
        version: "99.0.0".into(),
        exe_url: String::new(),
        exe_name: "arke-99.0.0.exe".into(),
        size: 1,
        sha_url: None,
        sig_url: String::new(),
        notes: String::new(),
        page: String::new(),
    };
    cx.update(|_, cx| UpdateState::set_for_test(cx, UpdateState::Available(release)));
    cx.run_until_parked();
    assert_eq!(announced(cx), [""; 0], "an update found");
}

/// "Open the setup guide" does nothing in the image, so the command palette, the shortcuts and
/// the integration API don't offer it.
#[gpui::test]
fn the_image_offers_no_setup_guide(cx: &mut TestAppContext) {
    if !in_the_image() {
        return;
    }
    let (_ws, cx) = window(cx);
    cx.dispatch_action(crate::workspace::OpenSetupGuide);
    cx.run_until_parked();
    assert_eq!(announced(cx), [""; 0]);
    assert_eq!(tab_names(cx).len(), 1);

    let guide = "open_setup_guide";
    let recent = [guide.to_owned(), "open_settings".to_owned()];
    let palette = crate::commands::palette_order(&recent);
    assert_eq!(palette[0].id, "open_settings");
    assert!(palette.iter().all(|c| c.id != guide));
    assert!(crate::commands::runnable().all(|c| c.id != guide));

    // The standalone Arke has it, first when it was run last.
    let _standalone = Standalone::new();
    assert_eq!(crate::commands::palette_order(&recent)[0].id, guide);
    assert!(crate::commands::runnable().any(|c| c.id == guide));
}

/// Settings has no row about updates, What's new, Get started, starting at sign-in, the tray icon,
/// taking folders over or removing Arke: not on a page, and its search finds none of them.
#[gpui::test]
fn the_images_settings_are_only_about_the_files(cx: &mut TestAppContext) {
    const LEFT_OUT: [&str; 12] = [
        "settings.autostart",
        "settings.tray",
        "settings.keep_running",
        "settings.takeover",
        "settings.win_e",
        "settings.start_menu",
        "update.title",
        "update.route",
        "whats_new.link",
        "whats_new.auto",
        "onboarding.settings_title",
        "uninstall.title",
    ];
    if !in_the_image() {
        return;
    }
    let (_ws, cx) = window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(3000.)));
    cx.dispatch_action(crate::workspace::OpenSettings);
    cx.run_until_parked();
    screen::connect(cx);
    let pages: Vec<String> = screen::Screen::read(cx)
        .with_role("TabList")
        .find(|n| n.label() == t!("settings.title"))
        .expect("the categories are a list of tabs")
        .descendants()
        .into_iter()
        .filter(|n| n.role() == "Tab")
        .map(|n| n.label().to_owned())
        .collect();
    assert_eq!(pages.last(), Some(&t!("settings.about_only").into_owned()));
    assert!(!pages.contains(&t!("settings.about").into_owned()));

    // What is read of each page, and of what the search finds for each row left out.
    let left_out = LEFT_OUT.map(|key| (key, t!(key).into_owned()));
    let shown = |cx: &mut VisualTestContext| -> Vec<&'static str> {
        let screen = screen::Screen::read(cx);
        left_out
            .iter()
            .filter(|(_, title)| {
                screen.nodes().any(|n| {
                    let name = n.label();
                    name == title || name.starts_with(&format!("{title}, "))
                })
            })
            .map(|(key, _)| *key)
            .collect()
    };
    for page in &pages {
        press_as(cx, "Tab", page);
        assert_eq!(shown(cx), [""; 0], "{page}");
    }
    for (key, title) in &left_out {
        cx.simulate_keystrokes("ctrl-f ctrl-a");
        cx.simulate_input(title);
        cx.run_until_parked();
        assert!(!shown(cx).contains(key), "the search finds {title:?}");
    }
}

/// A file's menu with the image's settings: one level, Windows' items below Arke's rows in the
/// place of "More options", nothing drawn as a row of icons, and the arrows reach them all.
#[gpui::test]
fn the_images_menu_is_the_classic_one(cx: &mut TestAppContext) {
    if !in_the_image() {
        return;
    }
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\x", vec![file("a.txt", 1)]);
    let (view, cx) = setup(cx, fs, Arc::default(), r"C:\x");
    wait_until(cx, &view, "load", loaded(r"C:\x"));
    let image = Settings::default();
    assert!(image.expand_more_options && image.menu_layout.is_empty());
    change(cx, move |s| {
        s.expand_more_options = image.expand_more_options;
        s.pin_hint_seen = image.pin_hint_seen;
    });
    right_click(&view, cx, Some(0));
    wait_until(cx, &view, "Windows' items are read", |v| {
        let menu = v.context_menu.open.as_ref();
        menu.is_some_and(|m| m.shell_state().1.is_some())
    });
    let labels = menu_labels(&view, cx).unwrap();
    let more = t!("menu.more_options");
    assert!(
        !labels
            .iter()
            .any(|l| l.starts_with('[') || l.starts_with(&*more)),
        "{labels:?}"
    );
    let at = |label: &str| {
        let at = labels.iter().position(|l| l == label);
        at.unwrap_or_else(|| panic!("{label:?} in {labels:?}"))
    };
    let order = [
        &*t!("menu.open"),
        &*t!("menu.cut"),
        &*t!("menu.copy"),
        &*t!("menu.rename"),
        &*t!("menu.delete"),
        &*t!("menu.properties"),
        "Compress with 7-Zip",
        "Send to ›",
    ]
    .map(at);
    assert!(order.is_sorted(), "{order:?} in {labels:?}");
    cx.simulate_keystrokes("end right");
    cx.run_until_parked();
    let last = view.update(cx, |v, _| {
        v.context_menu.open.as_ref().map(|m| m.labels_at(1))
    });
    assert_eq!(
        last,
        Some(vec!["Desktop".to_owned(), "Mail recipient".to_owned()]),
        "End is on the last of Windows' items, and Right opens it"
    );
}
