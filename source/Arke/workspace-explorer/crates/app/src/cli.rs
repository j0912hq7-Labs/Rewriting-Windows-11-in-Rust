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

/// `arke --version`: prints the version (and commit) and exits, starting nothing else. What the
/// packaging tests run to see that the program starts on a system.
pub(crate) const VERSION_ARG: &str = "--version";

/// What [`VERSION_ARG`] does: `arke 0.12.2 (1a2b3c4d)`.
pub(crate) fn print_version() -> std::process::ExitCode {
    // A GUI program has no console of its own: write to the one it was started from.
    crate::bench_index::console::attach();
    crate::bench_index::console::stdout(&version_line(
        crate::build_info::VERSION,
        crate::build_info::COMMIT,
    ));
    std::process::ExitCode::SUCCESS
}

fn version_line(version: &str, commit: &str) -> String {
    if commit.is_empty() {
        format!("arke {version}\n")
    } else {
        format!("arke {version} ({commit})\n")
    }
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
        // The elevated run that registers a copy of Arke for the folders other programs open.
        "--register-elevated",
        "--unregister-elevated",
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
    if mode == LaunchPolicy::ImageManaged
        && let Some(args) = explorer_line(&platform::sys::raw_command_line())
    {
        return Some(args);
    }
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

/// A switch of File Explorer's own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ExplorerSwitch {
    /// `/e` and `/separate`: Arke's window is what they ask for anyway.
    Usual,
    NewWindow,
    Select,
    Root,
}

const COMMA: u16 = b',' as u16;
const QUOTE: u16 = b'"' as u16;

const fn is_blank(unit: u16) -> bool {
    unit == b' ' as u16 || unit == b'\t' as u16
}

fn without_blanks(mut text: &[u16]) -> &[u16] {
    while let [first, rest @ ..] = text
        && is_blank(*first)
    {
        text = rest;
    }
    while let [rest @ .., last] = text
        && is_blank(*last)
    {
        text = rest;
    }
    text
}

/// The switch `text` starts with, and what follows it and its separator: a comma or, as File
/// Explorer takes it too, an equals sign. A blank does as well.
fn explorer_switch(text: &[u16]) -> Option<(ExplorerSwitch, &[u16])> {
    let separates = |unit: u16| unit == COMMA || unit == u16::from(b'=');
    let end = text
        .iter()
        .position(|&unit| separates(unit) || is_blank(unit) || unit == QUOTE)
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let name = String::from_utf16(name).ok()?.to_ascii_lowercase();
    let switch = match name.as_str() {
        "/e" | "/separate" => ExplorerSwitch::Usual,
        "/n" => ExplorerSwitch::NewWindow,
        "/select" => ExplorerSwitch::Select,
        "/root" => ExplorerSwitch::Root,
        _ => return None,
    };
    let rest = match without_blanks(rest) {
        [separator, rest @ ..] if separates(*separator) => without_blanks(rest),
        rest => rest,
    };
    Some((switch, rest))
}

/// The folder or file `text` starts with, and what follows it. It stands in quotes, or it goes on
/// to the next switch: its name may hold blanks and commas.
fn explorer_target(text: &[u16]) -> (&[u16], &[u16]) {
    if let [QUOTE, quoted @ ..] = text {
        let end = quoted.iter().position(|&unit| unit == QUOTE);
        let (target, rest) = quoted.split_at(end.unwrap_or(quoted.len()));
        return (target, without_blanks(rest.get(1..).unwrap_or_default()));
    }
    let end = (0..text.len()).find(|&at| {
        text[at] == COMMA && explorer_switch(without_blanks(&text[at + 1..])).is_some()
    });
    let (target, rest) = text.split_at(end.unwrap_or(text.len()));
    (without_blanks(target), rest)
}

/// Opens `target`, or the folder it is in with `target` selected.
fn explorer_open(args: &mut Args, selecting: bool, target: PathBuf) {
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
}

/// Consume native Explorer switches without splitting commas inside a path.
/// A typed or quoted drive root can end with a single escaped quote.
fn explorer_arg(
    args: &mut Args,
    token: &std::ffi::OsStr,
    it: &mut impl Iterator<Item = std::ffi::OsString>,
) -> bool {
    let token = platform::sys::os_str_to_wide(token);
    let Some((mut switch, mut rest)) = explorer_switch(without_blanks(&token)) else {
        return false;
    };
    let selecting = loop {
        match switch {
            ExplorerSwitch::Select => break true,
            ExplorerSwitch::Root => break false,
            ExplorerSwitch::NewWindow => args.new_window = true,
            ExplorerSwitch::Usual => {}
        }
        if rest.is_empty() {
            return true;
        }
        match explorer_switch(rest) {
            Some(next) => (switch, rest) = next,
            None => break false,
        }
    };
    let target = if rest.is_empty() {
        let Some(next) = it.next().filter(|v| !v.is_empty()) else {
            return true;
        };
        path_arg(&next)
    } else {
        let ([QUOTE, path @ .., QUOTE] | path) = rest;
        path_arg(&platform::sys::os_string_from_wide(path))
    };
    explorer_open(args, selecting, target);
    true
}

/// Reads `line`, the whole command line, as File Explorer reads its own. It takes the text as it
/// stands: programs rely on `explorer.exe C:\My Folder` and `explorer.exe /select,C:\My Folder\a.txt`
/// without quotes, which are two and three arguments by the usual rules.
///
/// `None` for a line that is none of File Explorer's: one with a switch of Arke's own, a start by
/// COM, or a switch in quotes together with its path. The usual rules are right for those.
fn explorer_line(line: &str) -> Option<Args> {
    let line: Vec<u16> = line.encode_utf16().collect();
    let mut quoted = false;
    let mut outside = |unit: u16| {
        quoted ^= unit == QUOTE;
        !quoted && is_blank(unit)
    };
    // After the program's name.
    let start = line.iter().position(|&unit| outside(unit))?;
    let text = without_blanks(&line[start..]);
    let mut quoted = false;
    let ours = text
        .split(|&unit| {
            quoted ^= unit == QUOTE;
            !quoted && is_blank(unit)
        })
        .map(String::from_utf16_lossy)
        .any(|word| {
            word.starts_with("--")
                || word.starts_with("\"--")
                || word.starts_with("\"/")
                || platform::takeover::is_server_start_arg(&word)
        });
    if text.is_empty() || ours {
        return None;
    }
    let mut args = Args::new();
    let (mut selecting, mut rest) = (false, text);
    while !rest.is_empty() {
        if let Some((switch, after)) = explorer_switch(rest) {
            match switch {
                ExplorerSwitch::Select => selecting = true,
                ExplorerSwitch::Root => selecting = false,
                ExplorerSwitch::NewWindow => args.new_window = true,
                ExplorerSwitch::Usual => {}
            }
            rest = after;
            continue;
        }
        let (target, after) = explorer_target(rest);
        let target = platform::sys::os_string_from_wide(target);
        explorer_open(&mut args, selecting, PathBuf::from(target));
        rest = match after {
            [] => after,
            [COMMA, after @ ..] => without_blanks(after),
            // Several paths, each in quotes.
            _ => return None,
        };
    }
    Some(args)
}

fn parse_args_from(
    mut it: impl Iterator<Item = std::ffi::OsString>,
    mode: LaunchPolicy,
) -> Option<Args> {
    let mut args = Args::new();
    while let Some(arg) = it.next() {
        if mode == LaunchPolicy::ImageManaged && arg.to_str().is_some_and(legacy_product_action) {
            return None;
        }
        if explorer_arg(&mut args, &arg, &mut it) {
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
/// quote: the argument arrives as `C:"`, with whatever came after it on the line (PowerShell's
/// `Start-Process` leaves a space there). No path has a quote in it, so it goes with the rest, and
/// the backslash comes back.
#[cfg(windows)]
pub(crate) fn path_arg(arg: &std::ffi::OsStr) -> PathBuf {
    let mut units: Vec<u16> = platform::sys::os_str_to_wide(arg);
    if let Some(quote) = units.iter().position(|&u| u == u16::from(b'"')) {
        units.truncate(quote);
        if units.last() != Some(&u16::from(b'\\')) {
            units.push(u16::from(b'\\'));
        }
    }
    PathBuf::from(platform::sys::os_string_from_wide(&units))
}

/// A folder argument: other systems pass arguments whole, with no quoting rules to undo, and its
/// bytes stay as they are. On Linux a launcher may pass a `file://` URI (a desktop entry's `%U`,
/// as when Arke opens folders): its path.
#[cfg(not(windows))]
fn path_arg(arg: &std::ffi::OsStr) -> PathBuf {
    // The desktop entry's `%U` hands over `file://` URIs.
    #[cfg(target_os = "linux")]
    if let Some(path) = arg
        .to_str()
        .and_then(arke_platform::linux::uri::path_of_uri)
    {
        return path;
    }
    PathBuf::from(arg)
}

impl Args {
    /// What a start without arguments asks for.
    const fn new() -> Self {
        Self {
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
        }
    }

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
            &["--register-elevated", r"C:\Windows\explorer.exe"],
            &["--unregister-elevated", r"C:\Windows\explorer.exe"],
        ] {
            assert!(image(args).is_none(), "{args:?}");
        }
    }

    /// Arke's helper processes are this program with an argument of their own, and in the image
    /// this program is the desktop too. Such a start gets to `app_main`, whose first lines run the
    /// host and end: nothing before takes it for a command or for a folder someone else shows.
    #[cfg(windows)]
    #[test]
    fn the_helper_processes_reach_their_host() {
        use arke_core::takeover::{Route, Target, route_argument};
        for host in [
            crate::shell_host::HOST_ARG,
            crate::thumb_host::HOST_ARG,
            crate::video_host::HOST_ARG,
            crate::phone_host::HOST_ARG,
        ] {
            let line = ["explorer.exe".to_owned(), host.to_owned()];
            assert!(!legacy_product_action(host), "{host}");
            assert!(
                crate::s2c_shell::try_handle_early_cli(&line).is_none(),
                "{host}"
            );
            assert!(platform::sys::run_helper(&line).is_none(), "{host}");
            let args = image(&[host]).unwrap_or_else(|| panic!("{host} is refused"));
            assert_eq!(args.path, Some(PathBuf::from(host)));
            assert!(args.resident && !args.embedding && !args.quit && args.bench.is_none());
            assert_eq!(
                route_argument(host),
                Route::Arke(Target::Folder(PathBuf::from(host)))
            );
        }
        let source = include_str!("lib.rs");
        let main = source
            .split_once("fn app_main(mut args: Args) {")
            .unwrap()
            .1;
        assert!(
            main.trim_start().starts_with(
                "if run_shell_host() || run_thumb_host() || run_video_host() || run_phone_host() {"
            ),
            "the hosts come before the desktop and every window"
        );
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
    #[cfg_attr(not(windows), ignore = "Windows drive letters")]
    fn the_shells_drive_root_argument_gets_its_backslash_back() {
        // `"arke.exe" "C:\"` arrives as `C:"`.
        assert_eq!(parse(&["C:\""]).path, Some(PathBuf::from(r"C:\")));
        // From PowerShell's `Start-Process`, which ends the line with a space.
        assert_eq!(parse(&["C:\" "]).path, Some(PathBuf::from(r"C:\")));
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

    /// Programs start File Explorer with an unquoted path. By the usual rules that is several
    /// arguments, and the last word of the path was opened.
    #[cfg(windows)]
    #[test]
    fn a_line_for_file_explorer_is_read_as_it_stands() {
        const EXE: &str = r#""C:\Windows\explorer.exe" "#;
        let read = |line: &str| {
            let args = explorer_line(&format!("{EXE}{line}")).unwrap_or_else(|| panic!("{line}"));
            let path = args.path.map(|path| path.to_str().unwrap().to_owned());
            (path, args.select, args.new_window)
        };
        let folder = |path: &str| (Some(path.to_owned()), None, false);
        let file = |path: &str, name: &str| (Some(path.to_owned()), Some(name.to_owned()), false);

        assert_eq!(read(r"C:\My Folder"), folder(r"C:\My Folder"));
        assert_eq!(read(r"C:\Fotos, neu\a, b"), folder(r"C:\Fotos, neu\a, b"));
        assert_eq!(
            read(r"\\server\share\two words "),
            folder(r"\\server\share\two words")
        );
        assert_eq!(read(r#""C:\My Folder""#), folder(r"C:\My Folder"));
        assert_eq!(read(r#""C:\""#), folder(r"C:\"));
        assert_eq!(read(r"C:\"), folder(r"C:\"));
        assert_eq!(read(r#""""#), (None, None, false));
        assert_eq!(
            read("shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}"),
            folder("shell:::{26EE0668-A00A-44D7-9371-BEB064C98683}")
        );
        assert_eq!(
            read("search-ms:query=a b&crumb=location:C%3A,D%3A"),
            folder("search-ms:query=a b&crumb=location:C%3A,D%3A")
        );

        let app = file(r"C:\Program Files\App", "read me, 29716.txt");
        for line in [
            r"/select,C:\Program Files\App\read me, 29716.txt",
            r"/select, C:\Program Files\App\read me, 29716.txt",
            r"/select=C:\Program Files\App\read me, 29716.txt",
            r"/e /SELECT,C:\Program Files\App\read me, 29716.txt",
            r"/e,/select,C:\Program Files\App\read me, 29716.txt",
            r#"/select,"C:\Program Files\App\read me, 29716.txt""#,
            r#"/select, "C:\Program Files\App\read me, 29716.txt""#,
            r#"/root,C:\,/select,"C:\Program Files\App\read me, 29716.txt""#,
        ] {
            assert_eq!(read(line), app, "{line}");
        }
        for line in [
            r"/n,/e,C:\two words",
            r"/n, /e, C:\two words",
            r"/N /root,C:\two words",
            r"C:\two words,/n",
            r#""C:\two words",/n"#,
        ] {
            let (path, select, new_window) = read(line);
            assert_eq!(path.as_deref(), Some(r"C:\two words"), "{line}");
            assert!(select.is_none() && new_window, "{line}");
        }
        assert_eq!(read("/select,"), (None, None, false));
        assert_eq!(read(r"/select,C:\"), folder(r"C:\"));
        // A file whose name looks like a switch.
        assert_eq!(read(r"C:\a\e, b"), folder(r"C:\a\e, b"));
    }

    /// The usual rules stay for everything that is Arke's own, and for a switch in quotes with its
    /// path, as programs pass it that give the arguments one by one.
    #[cfg(windows)]
    #[test]
    fn other_lines_are_read_by_the_usual_rules() {
        for line in [
            "",
            "--s2c-fm-worker C:\\My Folder",
            r#"--s2c-fm-worker "/select,C:\My Folder\a.txt""#,
            r#"--new-window "C:\My Folder""#,
            r#""C:\My Folder" --new-window"#,
            "-Embedding",
            "/factory,{75DFF2B7-6936-4C06-A8BB-676A7B00B24B} -Embedding",
            r#""/select,C:\My Folder\a.txt""#,
            r#""C:\one" "C:\two""#,
        ] {
            for exe in [
                r#""C:\Windows\explorer.exe""#,
                r"C:\Windows\explorer.exe",
                "explorer",
            ] {
                let whole = format!("{exe} {line}");
                assert!(explorer_line(&whole).is_none(), "{whole}");
            }
        }
        assert!(explorer_line("").is_none());
        assert!(explorer_line(r#""C:\Program Files\explorer.exe""#).is_none());
        let args = parse(&[r"/select,C:\My Folder\a.txt"]);
        assert_eq!(args.path, Some(PathBuf::from(r"C:\My Folder")));
        assert_eq!(args.select.as_deref(), Some("a.txt"));
    }

    /// The shell starts the file manager with the very path it was given.
    #[cfg(windows)]
    #[test]
    fn a_selected_file_in_a_folder_that_isnt_unicode_is_found() {
        let mut units: Vec<u16> = r"C:\a".encode_utf16().collect();
        units.push(0xD800);
        let folder = PathBuf::from(platform::sys::os_string_from_wide(&units));
        let mut select = std::ffi::OsString::from("/select,");
        select.push(folder.join("b, c.txt"));
        let args = parse_args_from([select].into_iter(), LaunchPolicy::ImageManaged).unwrap();
        assert_eq!(args.path, Some(folder));
        assert_eq!(args.select.as_deref(), Some("b, c.txt"));
    }

    #[test]
    fn the_version_line_names_the_commit_when_known() {
        assert_eq!(
            version_line("0.12.2", "1a2b3c4d"),
            "arke 0.12.2 (1a2b3c4d)\n"
        );
        assert_eq!(version_line("0.13.0-rc.1", ""), "arke 0.13.0-rc.1\n");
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
