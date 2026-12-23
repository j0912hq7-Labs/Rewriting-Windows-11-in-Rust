//! Per-profile fallback for 29716. Machine registrations are read-only.
//! Existing, unknown or racing associations always take priority.
use std::path::Path;
mod registry;
pub(crate) use registry::after_registration;
pub(super) use registry::owner_known;

const IMAGE: &str = r"%SystemRoot%\explorer.exe";
const SERVER: &str = r#""%SystemRoot%\explorer.exe" -Embedding"#;

pub(super) const HANDLER: &str = "{7E4B9A10-3C2D-4F58-9B1A-2D8E6F0C4A91}";
const HOME: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// All strings come from exact, type-checked registry reads; read errors deny
/// the entire operation. The installed path is obtained from GetSystemDirectoryW.
pub(super) struct Deployment<'a> {
    pub build: &'a str,
    pub system: &'a Path,
    pub image: &'a Path,
    pub desktop_owner: bool,
    pub elevated: bool,
    /// The user of this token is the verified owner of the desktop. Elevation alone tells
    /// nothing: with `EnableLUA=0` Windows has no other tokens.
    pub owner_verified: bool,
    pub safe_mode: bool,
    pub appid: &'a str,
    pub run_as: &'a str,
    pub local_server: &'a str,
    pub winlogon_shell: &'a str,
    pub user_class_absent: bool,
    pub stock_folder_delegate: bool,
    pub live_server: bool,
}

impl Deployment<'_> {
    /// The program of the user's routes, or the first condition that is not met.
    fn image_for_user(&self) -> Result<&'static str, &'static str> {
        let exe = self.image.to_str().ok_or("image")?;
        let root = self.system.parent().ok_or("system directory")?;
        let conditions = [
            ("Windows build", self.build == "29716"),
            ("desktop", self.desktop_owner),
            (
                "owner of the desktop",
                !self.elevated || self.owner_verified,
            ),
            ("normal mode", !self.safe_mode),
            ("COM server", self.live_server),
            ("standard folder handler", self.stock_folder_delegate),
            ("empty user class", self.user_class_absent),
            (
                "system directory",
                self.system.is_absolute()
                    && self
                        .system
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("System32")),
            ),
            (
                "image",
                root.join("explorer.exe")
                    .as_os_str()
                    .eq_ignore_ascii_case(self.image.as_os_str()),
            ),
            ("AppID", self.appid.eq_ignore_ascii_case(HANDLER)),
            (
                "RunAs",
                self.run_as.eq_ignore_ascii_case("Interactive User"),
            ),
            (
                "LocalServer32",
                self.local_server.eq_ignore_ascii_case(SERVER),
            ),
            (
                "Winlogon shell",
                ["explorer.exe", exe, IMAGE, &format!("\"{exe}\"")]
                    .iter()
                    .any(|e| self.winlogon_shell.eq_ignore_ascii_case(e)),
            ),
        ];
        match conditions.into_iter().find(|&(_, met)| !met) {
            Some((name, _)) => Err(name),
            None => Ok(IMAGE),
        }
    }
}

/// Inspect the whole verb, not just its default command. Empty registry
/// values still count as present. Unknown types, inaccessible keys, an
/// ExplorerCommandHandler, DropTarget or DDE handler are never writable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Missing,
    Installed,
    UserChoice,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Route {
    pub class: &'static str,
    pub verb: &'static str,
    pub key: String,
    pub command: String,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) struct Report {
    pub installed: usize,
    pub added: usize,
    pub preserved: usize,
    pub unavailable: usize,
}

impl Report {
    /// A profile that needs nothing is the normal case and stays out of the log.
    fn level(&self) -> log::Level {
        match (self.unavailable, self.added) {
            (0, 0) => log::Level::Debug,
            (0, _) => log::Level::Info,
            _ => log::Level::Warn,
        }
    }
}

pub(super) trait Profile {
    /// Reads default shell choice and shell class redirects.
    fn untouched_class(&self, class: &str) -> bool;
    /// Reads the requested verb and its command. Must not open HKCR.
    fn inspect(&self, route: &Route) -> State;
    /// Succeeds only for an entirely new HKCU command key. A competing
    /// writer's key must return UserChoice without modifying it.
    fn create_if_absent(&mut self, route: &Route) -> State;
}

pub(super) fn install_missing(
    profile: &mut impl Profile,
    installed: &Deployment<'_>,
) -> Result<Report, &'static str> {
    install_classes(profile, installed, |_| true)
}

const HOME_VERBS: [&str; 2] = ["open", "OpenNewWindow"];

fn route_for(class: &'static str, verb: &'static str, exe: &str) -> Route {
    Route {
        class,
        verb,
        key: format!(r"Software\Classes\{class}\shell\{verb}\command"),
        command: if class == HOME {
            format!("\"{exe}\" --home")
        } else {
            format!("\"{exe}\" \"%1\"")
        },
    }
}

/// Folder, Directory and Drive share one per-user Classes view. The Home
/// CLSID does not. Preserve custom Home choices in either view and verify
/// both native commands again before supplying a missing redirected action.
fn install_views(
    native: &mut impl Profile,
    redirected: &mut impl Profile,
    installed: &Deployment<'_>,
) -> Result<(Report, Report), &'static str> {
    let exe = installed.image_for_user()?;
    let home = HOME_VERBS.map(|verb| route_for(HOME, verb, exe));
    let retained = || Report {
        preserved: home.len(),
        ..Report::default()
    };
    if !redirected.untouched_class(HOME)
        || home
            .iter()
            .any(|r| !matches!(redirected.inspect(r), State::Missing | State::Installed))
    {
        let mut shared = install_classes(native, installed, |class| class != HOME)?;
        shared.preserved += home.len();
        return Ok((shared, retained()));
    }
    let primary = install_missing(native, installed)?;
    if !native.untouched_class(HOME) || !home.iter().all(|r| native.inspect(r) == State::Installed)
    {
        return Ok((primary, retained()));
    }
    let other = install_classes(redirected, installed, |class| class == HOME)?;
    Ok((primary, other))
}

fn install_classes(
    profile: &mut impl Profile,
    installed: &Deployment<'_>,
    selected: impl Fn(&str) -> bool,
) -> Result<Report, &'static str> {
    let exe = installed.image_for_user()?;
    let mut report = Report::default();
    let verbs = [
        "open",
        "explore",
        "opennewwindow",
        "opennewtab",
        "opennewprocess",
    ];
    for (class, options) in [
        ("Folder", &verbs[..]),
        ("Directory", &verbs[..4]),
        ("Drive", &verbs[..2]),
        (HOME, &HOME_VERBS[..]),
    ] {
        if !selected(class) {
            continue;
        }
        let current: Vec<_> = options
            .iter()
            .map(|&verb| route_for(class, verb, exe))
            .collect();
        if !profile.untouched_class(class) {
            report.preserved += current.len();
            continue;
        }
        let state: Vec<_> = current.iter().map(|r| profile.inspect(r)).collect();
        if state.contains(&State::Unknown) {
            report.unavailable += current.len();
            continue;
        }
        // A custom open command is a per-class user choice. Do not add
        // sibling actions to such a class either, even if one key is absent.
        if state.contains(&State::UserChoice) {
            report.preserved += current.len();
            continue;
        }
        for (index, (route, state)) in current.iter().zip(state).enumerate() {
            if state == State::Installed {
                report.installed += 1;
                continue;
            }
            match profile.create_if_absent(route) {
                State::Installed => report.added += 1,
                State::UserChoice => {
                    report.preserved += current.len() - index;
                    break;
                }
                _ => {
                    report.unavailable += current.len() - index;
                    break;
                }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};
    struct Registry {
        current: HashMap<String, State>,
        custom: HashSet<&'static str>,
        race: Option<&'static str>,
        writes: Vec<Route>,
    }
    impl Registry {
        fn empty() -> Self {
            Self {
                current: HashMap::new(),
                custom: HashSet::new(),
                race: None,
                writes: Vec::new(),
            }
        }
    }
    impl Profile for Registry {
        fn untouched_class(&self, class: &str) -> bool {
            !self.custom.contains(class)
        }
        fn inspect(&self, route: &Route) -> State {
            self.current
                .get(&route.key)
                .copied()
                .unwrap_or(State::Missing)
        }
        fn create_if_absent(&mut self, route: &Route) -> State {
            assert!(route.key.starts_with(r"Software\Classes\"));
            assert_eq!(self.inspect(route), State::Missing);
            if self.race == Some(route.class) {
                return State::UserChoice;
            }
            self.writes.push(route.clone());
            self.current.insert(route.key.clone(), State::Installed);
            State::Installed
        }
    }
    fn native() -> Deployment<'static> {
        Deployment {
            build: "29716",
            system: Path::new(r"D:\Windows\System32"),
            image: Path::new(r"D:\Windows\explorer.exe"),
            desktop_owner: true,
            elevated: false,
            owner_verified: true,
            safe_mode: false,
            appid: HANDLER,
            run_as: "Interactive User",
            local_server: SERVER,
            winlogon_shell: "explorer.exe",
            user_class_absent: true,
            stock_folder_delegate: true,
            live_server: true,
        }
    }
    #[test]
    fn rejects_workers_untrusted_paths_incomplete_installations_and_other_images() {
        let mut p = Registry::empty();
        for item in [
            Deployment {
                build: "other",
                ..native()
            },
            Deployment {
                image: Path::new(r"D:\Windows\Arke.exe"),
                ..native()
            },
            Deployment {
                image: Path::new(r"C:\Windows\explorer.exe"),
                ..native()
            },
            Deployment {
                image: Path::new(r"D:\Temp\explorer.exe"),
                ..native()
            },
            Deployment {
                image: Path::new("explorer.exe"),
                ..native()
            },
            Deployment {
                desktop_owner: false,
                ..native()
            },
            Deployment {
                elevated: true,
                owner_verified: false,
                ..native()
            },
            Deployment {
                safe_mode: true,
                ..native()
            },
            Deployment {
                appid: "unknown",
                ..native()
            },
            Deployment {
                run_as: "other",
                ..native()
            },
            Deployment {
                local_server: "explorer.exe -Embedding",
                ..native()
            },
            Deployment {
                local_server: r#""%USERPROFILE%\explorer.exe" -Embedding"#,
                ..native()
            },
            Deployment {
                winlogon_shell: "Other.exe",
                ..native()
            },
            Deployment {
                user_class_absent: false,
                ..native()
            },
            Deployment {
                stock_folder_delegate: false,
                ..native()
            },
            Deployment {
                live_server: false,
                ..native()
            },
        ] {
            assert!(install_missing(&mut p, &item).is_err());
        }
        assert!(p.writes.is_empty());
    }

    /// With `EnableLUA=0` every token is elevated, the one of the desktop's owner too.
    #[test]
    fn the_elevated_owner_of_the_desktop_gets_the_routes_and_a_stranger_does_not() {
        let elevated = |owner_verified| Deployment {
            elevated: true,
            owner_verified,
            ..native()
        };
        let mut p = Registry::empty();
        assert_eq!(
            install_missing(&mut p, &elevated(false)),
            Err("owner of the desktop")
        );
        assert!(p.writes.is_empty());
        assert_eq!(install_missing(&mut p, &elevated(true)).unwrap().added, 13);
    }

    #[test]
    fn only_a_change_or_a_failure_is_worth_a_line_in_the_log() {
        let mut p = Registry::empty();
        let first = install_missing(&mut p, &native()).unwrap();
        assert_eq!(first.level(), log::Level::Info);
        let next = install_missing(&mut p, &native()).unwrap();
        assert_eq!(next.level(), log::Level::Debug);
        p.current
            .insert(route_for("Drive", "open", IMAGE).key, State::Unknown);
        let unreadable = install_missing(&mut p, &native()).unwrap();
        assert_eq!(unreadable.level(), log::Level::Warn);
    }

    #[test]
    fn redirected_home_fills_only_the_missing_per_user_clsid() {
        let mut primary = Registry::empty();
        let mut other = Registry::empty();
        assert_eq!(install_missing(&mut primary, &native()).unwrap().added, 13);
        let (a, b) = install_views(&mut primary, &mut other, &native()).unwrap();
        assert_eq!((a.installed, a.added, b.added), (13, 0, 2));
        assert_eq!(other.writes.len(), 2);
        assert!(
            other
                .writes
                .iter()
                .all(|r| r.class == HOME && r.command == r#""%SystemRoot%\explorer.exe" --home"#)
        );
        let (a, b) = install_views(&mut primary, &mut other, &native()).unwrap();
        assert_eq!((a.installed, b.installed, a.added, b.added), (13, 2, 0, 0));
    }

    #[test]
    fn a_custom_or_unreadable_home_view_never_schedules_the_other_view() {
        let key = route_for(HOME, "open", IMAGE).key;
        for state in [State::Unknown, State::UserChoice] {
            for custom_in_redirected in [true, false] {
                let mut primary = Registry::empty();
                let mut other = Registry::empty();
                let custom = if custom_in_redirected {
                    &mut other
                } else {
                    &mut primary
                };
                custom.current.insert(key.clone(), state);
                let (a, b) = install_views(&mut primary, &mut other, &native()).unwrap();
                assert_eq!((a.added, b.preserved), (11, 2));
                assert!(primary.writes.iter().all(|r| r.class != HOME));
                assert!(other.writes.is_empty());
            }
        }
    }

    #[test]
    fn home_race_in_either_view_preserves_existing_or_competing_keys() {
        for race_in_redirected in [true, false] {
            let mut primary = Registry::empty();
            let mut other = Registry::empty();
            if race_in_redirected {
                other.race = Some(HOME);
            } else {
                primary.race = Some(HOME);
            }
            let (a, b) = install_views(&mut primary, &mut other, &native()).unwrap();
            assert_eq!(a.added, if race_in_redirected { 13 } else { 11 });
            assert_eq!(b.preserved, 2);
            assert!(other.writes.is_empty());
        }
    }

    #[test]
    fn an_unverified_deployment_cannot_touch_either_view() {
        let mut primary = Registry::empty();
        let mut other = Registry::empty();
        let bad = Deployment {
            live_server: false,
            ..native()
        };
        assert_eq!(
            install_views(&mut primary, &mut other, &bad),
            Err("COM server")
        );
        assert!(primary.writes.is_empty() && other.writes.is_empty());
    }

    #[test]
    fn missing_profile_routes_once_and_never_changes_machine_registration() {
        let mut p = Registry::empty();
        assert_eq!(install_missing(&mut p, &native()).unwrap().added, 13);
        assert_eq!(p.current.len(), 13);
        assert_eq!(
            p.writes
                .iter()
                .filter(|r| r.class == HOME && r.command == "\"%SystemRoot%\\explorer.exe\" --home")
                .count(),
            2
        );
        assert_eq!(
            p.writes
                .iter()
                .filter(|r| r.class != HOME && r.command == "\"%SystemRoot%\\explorer.exe\" \"%1\"")
                .count(),
            11
        );
        assert_eq!(install_missing(&mut p, &native()).unwrap().installed, 13);
        assert_eq!(p.writes.len(), 13);
    }
    #[test]
    fn preserve_custom_unknown_and_competing_user_registrations() {
        let mut p = Registry::empty();
        p.custom.insert("Drive");
        p.current.insert(
            r"Software\Classes\Folder\shell\open\command".into(),
            State::UserChoice,
        );
        p.current.insert(
            r"Software\Classes\Directory\shell\opennewtab\command".into(),
            State::Unknown,
        );
        p.race = Some(HOME);
        let report = install_missing(&mut p, &native()).unwrap();
        assert_eq!(
            report,
            Report {
                added: 0,
                installed: 0,
                preserved: 9,
                unavailable: 4
            }
        );
        assert!(p.writes.is_empty());
    }
    #[test]
    fn fill_only_missing_peers_when_existing_entries_are_exactly_ours() {
        let mut p = Registry::empty();
        p.current.insert(
            r"Software\Classes\Folder\shell\open\command".into(),
            State::Installed,
        );
        let result = install_missing(&mut p, &native()).unwrap();
        assert_eq!(
            (result.added, result.installed, p.writes.len()),
            (12, 1, 12)
        );
        assert!(
            !p.writes
                .iter()
                .any(|r| r.class == "Folder" && r.verb == "open")
        );
    }
}
