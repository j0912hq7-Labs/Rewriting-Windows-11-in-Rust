//! The command line: the flags `arke.exe` reads, and the folder argument as the shell
//! passes it. `lib.rs` has the usage.

use std::path::PathBuf;

use crate::bench::BenchMode;
use crate::instance::{NEW_WINDOW_ARG, Page};
use crate::{platform, text_input, update};

/// What `--bench` asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BenchArg {
    /// Opens a window and measures it (`bench.rs`)
    Window(BenchMode),
    /// `--bench index`: headless index benchmark, no window (`bench_index.rs`)
    Index,
    /// `--bench list`: headless list-and-sort of 100,000 items (`bench_list.rs`)
    List,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "One bool per command line flag"
)]
pub(crate) struct Args {
    pub(crate) path: Option<PathBuf>,
    pub(crate) bench: Option<BenchArg>,
    pub(crate) bench_out: Option<PathBuf>,
    pub(crate) resident: bool,
    pub(crate) quit: bool,
    /// Stay in the background without opening a window (used for autostart at Windows sign-in)
    pub(crate) background: bool,
    /// Open a page instead of a folder (`--home`, or the folder handler got Home / the Recycle Bin)
    pub(crate) page: Option<Page>,
    /// Undo the folder handler registration, then exit
    pub(crate) restore_explorer: bool,
    /// A window of its own, not a tab in the window used last (`--new-window`)
    pub(crate) new_window: bool,
    /// Search the whole computer for this text in the window that opens (`--search <text>`)
    pub(crate) search: Option<String>,
    /// Started by COM for the folder verbs (`-Embedding`, `platform/windows/folder_com.rs`): like
    /// `--background`, and when another Arke is resident, pass the calls on to it
    pub(crate) embedding: bool,
    /// Started by the installer (`--from-setup`, or an update's `--after-update 0`): starts again
    /// through the desktop shell (#414)
    pub(crate) from_setup: bool,
    /// Item name to highlight inside `path` when invoked with standard `explorer.exe /select,<path>`.
    pub(crate) select: Option<String>,
    /// Tier-2 sandboxed file-manager worker child process (`explorer.exe --s2c-fm-worker`).
    pub(crate) fm_worker: bool,
    /// Forces GPUI in `--s2c-fm-worker` to initialize directly on `D3D_DRIVER_TYPE_WARP`.
    pub(crate) force_warp: bool,
    /// Fault-injection switch (`--s2c-simulate-dx-fail`) simulating DirectX failure.
    pub(crate) simulate_dx_fail: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LaunchPolicy {
    Standalone,
    ImageManaged,
}

/// The 29716 image and its detached diagnostic copies have no standalone
/// installer. This never grants a process shell ownership or privileges.
pub(crate) fn image_managed() -> bool {
    option_env!("S2C_WINDOWS_BUILD") == Some("29716")
}

/// Match an option token only. Values consumed by --search, /select or /root
/// are data and must not be reinterpreted as maintenance commands.
pub(crate) fn legacy_product_action(token: &str) -> bool {
    let name = token.split_once('=').map_or(token, |(flag, _)| flag);
    [
        platform::sys::FROM_SETUP_ARG,
        update::AFTER_UPDATE_ARG,
        "--check-for-updates",
        "--update",
        "--uninstall",
        "--restore-explorer",
    ]
    .iter()
    .any(|flag| name.eq_ignore_ascii_case(flag))
}

pub(crate) fn parse_args() -> Option<Args> {
    let mode = if image_managed() {
        LaunchPolicy::ImageManaged
    } else {
        LaunchPolicy::Standalone
    };
    parse_args_from(std::env::args_os().skip(1), mode)
}

/// The command line as text, for reading flags (`--indexd`, `--uninstall`, `--api`, the update
/// hand-off). `std::env::args` panics on an argument that isn't valid Unicode, such as a folder
/// whose name has a lone surrogate; here such an argument keeps U+FFFD in its place. The folder
/// argument itself is read as an `OsString` ([`parse_args`]).
pub(crate) fn text_args() -> Vec<String> {
    text_args_from(std::env::args_os())
}

fn text_args_from(it: impl Iterator<Item = std::ffi::OsString>) -> Vec<String> {
    it.map(|arg| arg.to_string_lossy().into_owned()).collect()
}

/// Consume native Explorer switches without splitting commas inside a path.
/// A typed or quoted drive root can end with a single escaped quote.
fn explorer_arg(
    args: &mut Args,
    token: &str,
    it: &mut impl Iterator<Item = std::ffi::OsString>,
) -> bool {
    let mut rest = token.trim();
    if !rest.starts_with('/') {
        return false;
    }
    let mut prefixed = false;
    let selecting = loop {
        let (flag, tail) = rest.split_once(',').unwrap_or((rest, ""));
        match flag.trim().to_ascii_lowercase().as_str() {
            "/e" | "/n" | "/separate" => {
                args.new_window |= flag.trim().eq_ignore_ascii_case("/n");
                rest = tail.trim();
                if rest.is_empty() {
                    return true;
                }
                prefixed = true;
            }
            "/select" => {
                rest = tail.trim();
                break true;
            }
            "/root" => {
                rest = tail.trim();
                break false;
            }
            _ if prefixed => break false,
            _ => return false,
        }
    };
    let target = if rest.is_empty() {
        let Some(next) = it.next().filter(|v| !v.is_empty()) else {
            return true;
        };
        path_arg(&next)
    } else {
        let path = rest
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(rest);
        path_arg(path.as_ref())
    };
    if selecting && let (Some(parent), Some(name)) = (target.parent(), target.file_name()) {
        args.path = Some(if parent.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            parent.to_path_buf()
        });
        args.select = Some(name.to_string_lossy().into_owned());
    } else if !target.as_os_str().is_empty() {
        args.path = Some(target);
        args.select = None;
    }
    true
}

fn parse_args_from(
    mut it: impl Iterator<Item = std::ffi::OsString>,
    mode: LaunchPolicy,
) -> Option<Args> {
    let mut args = Args {
        path: None,
        bench: None,
        bench_out: None,
        resident: true,
        quit: false,
        background: false,
        page: None,
        restore_explorer: false,
        new_window: false,
        search: None,
        embedding: false,
        from_setup: false,
        select: None,
        fm_worker: false,
        force_warp: false,
        simulate_dx_fail: false,
    };
    while let Some(arg) = it.next() {
        if mode == LaunchPolicy::ImageManaged && arg.to_str().is_some_and(legacy_product_action) {
            return None;
        }
        if arg
            .to_str()
            .is_some_and(|s| explorer_arg(&mut args, s, &mut it))
        {
            continue;
        }
        match arg.to_str() {
            Some("--bench") => {
                args.bench = Some(match it.next().as_ref().and_then(|s| s.to_str()) {
                    Some("index") => BenchArg::Index,
                    Some("list") => BenchArg::List,
                    Some("scroll") => BenchArg::Window(BenchMode::Scroll),
                    Some("scroll-grid") => BenchArg::Window(BenchMode::ScrollGrid),
                    _ => BenchArg::Window(BenchMode::Startup),
                });
            }
            Some("--bench-out") => args.bench_out = it.next().map(PathBuf::from),
            Some("--no-resident") => args.resident = false,
            Some("--quit") => args.quit = true,
            Some("--background") => args.background = true,
            // Win+E's registration (platform/windows/folder_handler.rs). It used to open Home; now
            // Win+E starts like Arke itself, last tabs included (#73). The name stays: it is in the
            // registry.
            Some("--home") => {}
            Some("--restore-explorer") => args.restore_explorer = true,
            Some(NEW_WINDOW_ARG) => args.new_window = true,
            // Text to search for; a missing or empty one is ignored.
            Some("--search") => {
                args.search = it
                    .next()
                    .and_then(|text| text.into_string().ok())
                    .map(|text| text.trim().to_owned())
                    .filter(|text| !text.is_empty());
            }
            // Started again without RedirectionGuard (`platform/src/windows/redirection_guard.rs`):
            // nothing to do.
            Some(platform::sys::RELAUNCHED_ARG) => {}
            Some(platform::sys::FROM_SETUP_ARG) => args.from_setup = true,
            // Just updated: the old process's pid follows (already waited for at the start of
            // app_main); 0 from the installer, which started this copy.
            Some(update::AFTER_UPDATE_ARG) => {
                if it.next().is_some_and(|pid| pid == "0") {
                    args.from_setup = true;
                }
                update::mark_just_updated();
            }
            Some(flag) if platform::takeover::is_server_start_arg(flag) => args.embedding = true,
            Some("--s2c-win32-fallback") => {}
            Some("--s2c-fm-worker") => args.fm_worker = true,
            Some("--s2c-force-warp") => args.force_warp = true,
            Some("--s2c-simulate-dx-fail") => args.simulate_dx_fail = true,
            Some("--s2c-this-pc") => args.page = Some(Page::Home),
            Some("--s2c-recycle-bin") => args.page = Some(Page::RecycleBin),
            // An empty argument (`arke.exe ""`, a shortcut with an empty %1) names no folder.
            _ if arg.is_empty() => {}
            _ => {
                args.path = Some(path_arg(&arg));
                args.select = None;
            }
        }
    }
    // Updated in the background with no window open: the next window opens where the settings
    // say, as after any background start; there were no tabs to bring back.
    if args.background {
        update::start_handled();
    }
    Some(args)
}

/// A folder argument as the shell passes it. The registered command is `"arke.exe" "%1"`, and for a
/// drive root `%1` ends in a backslash (`"C:\"`), which the command line rules read as an escaped
/// quote: the argument arrives as `C:"`. The quote is the leftover of that, so it goes and the
/// backslash comes back.
#[cfg(windows)]
fn path_arg(arg: &std::ffi::OsStr) -> PathBuf {
    let mut units: Vec<u16> = platform::sys::os_str_to_wide(arg);
    if units.last() == Some(&u16::from(b'"')) {
        units.pop();
        if units.last() != Some(&u16::from(b'\\')) {
            units.push(u16::from(b'\\'));
        }
    }
    PathBuf::from(platform::sys::os_string_from_wide(&units))
}

/// A folder argument: other systems pass arguments whole, with no quoting rules to undo, and its
/// bytes stay as they are.
#[cfg(not(windows))]
fn path_arg(arg: &std::ffi::OsStr) -> PathBuf {
    PathBuf::from(arg)
}

impl Args {
    /// The window benchmark to run, if any.
    pub(crate) const fn window_bench(&self) -> Option<BenchMode> {
        match self.bench {
            Some(BenchArg::Window(mode)) => Some(mode),
            _ => None,
        }
    }
}

/// The text input's edit menu in the words of Arke's own menus (`menu.*`).
pub(crate) fn edit_label(command: text_input::EditCommand) -> gpui::SharedString {
    use rust_i18n::t;
    use text_input::EditCommand;
    match command {
        EditCommand::Undo => t!("menu.undo"),
        EditCommand::Cut => t!("menu.cut"),
        EditCommand::Copy => t!("menu.copy"),
        EditCommand::Paste => t!("menu.paste"),
        EditCommand::Delete => t!("menu.delete"),
        EditCommand::SelectAll => t!("menu.select_all"),
    }
    .into_owned()
    .into()
}

#[cfg(test)]
mod arg_tests {
    use super::*;

    fn parse(args: &[&str]) -> Args {
        parse_args_from(
            args.iter().map(std::ffi::OsString::from),
            LaunchPolicy::Standalone,
        )
        .unwrap()
    }

    fn image(args: &[&str]) -> Option<Args> {
        parse_args_from(
            args.iter().map(std::ffi::OsString::from),
            LaunchPolicy::ImageManaged,
        )
    }

    #[test]
    fn image_refuses_installer_handoffs_even_after_worker_or_background_flags() {
        assert_eq!(
            image_managed(),
            option_env!("S2C_WINDOWS_BUILD") == Some("29716")
        );
        for args in [
            &["--after-update", "0"][..],
            &["--AFTER-UPDATE", "4242"],
            &["--from-setup"],
            &["--update"],
            &["--check-for-updates"],
            &["--s2c-fm-worker", "--after-update", "0"],
            &["--background", "--from-setup"],
            &["--relaunched", "--after-update=0"],
            &["--no-resident", "--uninstall"],
            &["--restore-explorer"],
        ] {
            assert!(image(args).is_none(), "{args:?}");
        }
    }

    #[test]
    fn image_preserves_user_search_text_folder_names_and_com_handoffs() {
        let search = image(&["--search", "--after-update"]).unwrap();
        assert_eq!(search.search.as_deref(), Some("--after-update"));
        assert!(!search.from_setup);
        let folder = image(&[r"C:\Work\--from-setup"]).unwrap();
        assert_eq!(folder.path, Some(PathBuf::from(r"C:\Work\--from-setup")));
        assert!(!folder.from_setup);
        let selection = image(&["/select,", "--update"]).unwrap();
        assert_eq!(selection.select.as_deref(), Some("--update"));
        assert!(image(&["-Embedding"]).unwrap().embedding);
        assert!(image(&["--s2c-fm-worker", "--home"]).unwrap().fm_worker);
    }

    /// A folder whose name has a lone surrogate (valid on NTFS, not valid Unicode) no longer
    /// panics at startup: the flags are still read, the folder keeps its exact name.
    #[cfg(windows)]
    #[test]
    fn a_folder_name_that_isnt_unicode_doesnt_stop_startup() {
        let mut wide: Vec<u16> = r"C:\a".encode_utf16().collect();
        wide.push(0xD800);
        let folder = crate::platform::sys::os_string_from_wide(&wide);
        let flags = text_args_from(["arke.exe".into(), "--api".into(), folder.clone()].into_iter());
        assert_eq!(flags[1], "--api");
        assert_eq!(flags[2], "C:\\a\u{FFFD}");
        let args = parse_args_from([folder].into_iter(), LaunchPolicy::ImageManaged).unwrap();
        let kept: Vec<u16> = crate::platform::sys::os_str_to_wide(args.path.unwrap().as_os_str());
        assert_eq!(kept, wide, "the folder argument is read as it is");
    }

    #[test]
    fn the_shells_drive_root_argument_gets_its_backslash_back() {
        // `"arke.exe" "C:\"` arrives as `C:"`.
        assert_eq!(parse(&["C:\""]).path, Some(PathBuf::from(r"C:\")));
        assert_eq!(
            parse(&[r#"D:\my docs""#]).path,
            Some(PathBuf::from(r"D:\my docs\"))
        );
        assert_eq!(
            parse(&[r"D:\my docs"]).path,
            Some(PathBuf::from(r"D:\my docs"))
        );
        assert_eq!(parse(&[r"C:\"]).path, Some(PathBuf::from(r"C:\")));
    }

    /// The copy started again without RedirectionGuard reads its arguments like the first one.
    #[test]
    fn the_relaunch_marker_is_not_a_path() {
        use crate::platform::sys::RELAUNCHED_ARG;
        let args = parse(&[RELAUNCHED_ARG]);
        assert!(args.path.is_none() && args.page.is_none() && !args.new_window);
        let args = parse(&[RELAUNCHED_ARG, r"D:\work", "--new-window"]);
        assert_eq!(args.path, Some(PathBuf::from(r"D:\work")));
        assert!(args.new_window);
    }

    /// #414: an Arke the installer started knows it, from `--from-setup` or an update's pid 0; one
    /// the old Arke started after updating itself (its pid) doesn't.
    #[test]
    fn a_start_by_the_installer_is_told() {
        use crate::platform::sys::FROM_SETUP_ARG;
        for setup in [
            &[FROM_SETUP_ARG][..],
            &["--after-update", "0"],
            &[FROM_SETUP_ARG, "--background"],
        ] {
            let args = parse(setup);
            assert!(args.from_setup && args.path.is_none(), "{setup:?}");
        }
        assert!(!parse(&["--after-update", "4242"]).from_setup);
        assert!(!parse(&["--background"]).from_setup);
        assert!(!parse(&[]).from_setup);
        update::start_handled();
    }

    #[cfg(windows)]
    #[test]
    fn select_preserves_commas_spaces_and_unicode_with_combined_prefixes() {
        for line in [
            &[r#"/select,"C:\文件夹 有空格\这是 29716, 文件.txt""#][..],
            &[r"/n,/E,/SeLeCt,C:\文件夹 有空格\这是 29716, 文件.txt"],
            &[
                "/separate,",
                "/select,",
                r"C:\文件夹 有空格\这是 29716, 文件.txt",
            ],
        ] {
            let args = parse(line);
            assert_eq!(args.path, Some(PathBuf::from(r"C:\文件夹 有空格")));
            assert_eq!(args.select.as_deref(), Some("这是 29716, 文件.txt"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn explorer_switches_keep_root_and_avoid_stale_selections() {
        assert_eq!(parse(&[r#"/root,C:""#]).path, Some(PathBuf::from(r"C:\")));
        assert_eq!(parse(&["/select,", r"C:\"]).select, None);
        assert_eq!(parse(&["/select,"]).path, None);
        let args = parse(&[r"/select,C:\a.txt", r"/n,/e,D:\path,b"]);
        assert_eq!(args.path, Some(PathBuf::from(r"D:\path,b")));
        assert!(args.new_window && args.select.is_none());
        let args = parse(&[r"/select,\\srv\share\dir\abc.txt"]);
        assert_eq!(args.path, Some(PathBuf::from(r"\\srv\share\dir")));
        assert_eq!(args.select.as_deref(), Some("abc.txt"));
    }

    #[test]
    fn home_and_restore_flags_are_not_paths() {
        let args = parse(&["--home"]);
        assert!(args.page.is_none() && args.path.is_none() && !args.restore_explorer);
        let args = parse(&["--restore-explorer"]);
        assert!(args.restore_explorer && args.path.is_none() && args.page.is_none());
    }

    #[test]
    fn search_takes_the_text_after_it() {
        assert_eq!(
            parse(&["--search", "tax return"]).search.as_deref(),
            Some("tax return")
        );
        let args = parse(&["--search", "  notes ", r"C:\work"]);
        assert_eq!(args.search.as_deref(), Some("notes"));
        assert_eq!(args.path, Some(PathBuf::from(r"C:\work")));
        assert_eq!(parse(&["--search"]).search, None);
        assert_eq!(parse(&["--search", " "]).search, None);
        assert_eq!(parse(&[r"C:\work"]).search, None);
    }

    #[test]
    fn new_window_is_a_flag_not_a_path() {
        let args = parse(&["--new-window", r"C:\work"]);
        assert!(args.new_window);
        assert_eq!(args.path, Some(PathBuf::from(r"C:\work")));
        assert!(!parse(&[r"C:\work"]).new_window);
    }

    #[test]
    fn an_empty_argument_names_no_folder() {
        assert_eq!(parse(&[""]).path, None);
        assert_eq!(
            parse(&["", r"C:\work"]).path,
            Some(PathBuf::from(r"C:\work"))
        );
    }

    #[test]
    fn bench_index_runs_without_a_window_bench() {
        let args = parse(&["--bench", "index", "--bench-out", r"C:\out.txt"]);
        assert_eq!(args.bench, Some(BenchArg::Index));
        assert_eq!(args.window_bench(), None);
        assert_eq!(args.bench_out, Some(PathBuf::from(r"C:\out.txt")));
        assert_eq!(args.path, None);
    }

    #[test]
    fn bench_list_takes_a_folder_and_no_window() {
        let args = parse(&[r"C:\big", "--bench", "list"]);
        assert_eq!(args.bench, Some(BenchArg::List));
        assert_eq!(args.window_bench(), None);
        assert_eq!(args.path, Some(PathBuf::from(r"C:\big")));
    }

    #[test]
    fn window_benches_still_parse() {
        let args = parse(&[r"C:\big", "--bench", "scroll"]);
        assert_eq!(args.window_bench(), Some(BenchMode::Scroll));
        assert_eq!(args.path, Some(PathBuf::from(r"C:\big")));
        assert_eq!(parse(&["--bench"]).window_bench(), Some(BenchMode::Startup));
    }

    #[test]
    fn s2c_two_tier_worker_flags_are_parsed_not_treated_as_paths() {
        let args = parse(&[
            "--s2c-fm-worker",
            "--s2c-force-warp",
            "--s2c-simulate-dx-fail",
            r"C:\Windows",
        ]);
        assert!(args.fm_worker);
        assert!(args.force_warp);
        assert!(args.simulate_dx_fail);
        assert_eq!(args.path, Some(PathBuf::from(r"C:\Windows")));

        let rb = parse(&["--s2c-fm-worker", "--s2c-recycle-bin"]);
        assert!(rb.fm_worker);
        assert_eq!(rb.page, Some(Page::RecycleBin));
        assert_eq!(rb.path, None);
    }
}
