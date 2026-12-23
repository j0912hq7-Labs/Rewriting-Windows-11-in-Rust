//! Native targets owned by the 29716 desktop. Keep external URIs untouched.
use super::{session, start_menu::StartMenuCapabilities};
use std::io;
use std::path::{Component, Path, Prefix};

const BUILD: &str = env!("S2C_WINDOWS_BUILD");

pub(super) fn applies() -> bool {
    BUILD == "29716"
}

/// Windows' own "Windows Features" dialog in the System32 folder `directory`.
fn features_at(directory: &str) -> io::Result<String> {
    let system = Path::new(directory);
    let local = matches!(
        system.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_))
    );
    if !local
        || !system.is_absolute()
        || directory.contains('\0')
        || system.components().any(|c| c == Component::ParentDir)
        || !system
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("System32"))
    {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    system
        .join("OptionalFeatures.exe")
        .into_os_string()
        .into_string()
        .map_err(|path| io::Error::new(io::ErrorKind::InvalidData, path.display().to_string()))
}

fn features_in(directory: &str) -> io::Result<String> {
    let file = features_at(directory)?;
    if Path::new(&file).is_file() {
        Ok(file)
    } else {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
}

// File checks run in the existing capability probe, outside menu painting.
pub(super) fn features_present() -> bool {
    session::system_directory()
        .and_then(|system| features_in(&system))
        .is_ok()
}

fn choose_features(
    build: &str,
    caps: &StartMenuCapabilities,
    directory: impl FnOnce() -> io::Result<String>,
) -> io::Result<Option<String>> {
    if build == "29716" {
        return if caps.optional_features {
            features_at(&directory()?).map(Some)
        } else {
            Ok(None)
        };
    }
    let legacy = if caps.s2c_featctl {
        r"C:\Windows\System32\s2c-featctl.exe"
    } else {
        r"C:\Windows\System32\OptionalFeatures.exe"
    };
    Ok(Some(legacy.to_owned()))
}

pub(super) fn features(caps: &StartMenuCapabilities) -> Option<String> {
    match choose_features(BUILD, caps, session::system_directory) {
        Ok(file) => file,
        Err(error) => {
            log::error!("s2c-shell: cannot resolve Windows Features: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feature_selection_ignores_stray_tool_on_native_desktops() {
        let mut caps = StartMenuCapabilities::full();
        for old in [true, false] {
            caps.s2c_featctl = old;
            for system in [r"C:\Windows\System32", r"E:\系统 目录\SYSTEM32"] {
                let chosen = choose_features("29716", &caps, || Ok(system.to_owned())).unwrap();
                assert_eq!(chosen, Some(format!(r"{system}\OptionalFeatures.exe")));
            }
        }
    }

    #[test]
    fn native_targets_never_fall_back_to_working_directory_or_legacy_tools() {
        let full = StartMenuCapabilities::full();
        let absent = StartMenuCapabilities::trimmed_no_bluetooth();
        assert_eq!(
            choose_features("29716", &absent, || unreachable!()).unwrap(),
            None
        );
        let failed = || Err(io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(
            choose_features("29716", &full, failed).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        for bad in [
            "",
            "System32",
            r"\Windows\System32",
            r"C:Windows\System32",
            r"D:\Windows\..\System32",
            r"\\server\share\System32",
            r"C:\Windows\Temp",
            "C:\\Bad\0dir\\System32",
        ] {
            assert!(choose_features("29716", &full, || Ok(bad.into())).is_err());
        }
    }

    #[test]
    fn absent_or_directory_shaped_targets_cannot_launch() {
        let tmp = tempfile::tempdir().unwrap();
        let system = tmp.path().join("System32");
        std::fs::create_dir(&system).unwrap();
        let path = system.to_str().unwrap();
        assert!(features_in(path).is_err());
        let file = system.join("OptionalFeatures.exe");
        std::fs::create_dir(&file).unwrap();
        assert!(features_in(path).is_err());
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, b"inert test fixture").unwrap();
        assert_eq!(features_in(path).unwrap(), file.to_str().unwrap());
    }

    #[test]
    fn legacy_feature_choice_does_not_depend_on_the_29716_resolver() {
        let mut caps = StartMenuCapabilities::full();
        for (legacy, expected) in [
            (true, r"C:\Windows\System32\s2c-featctl.exe"),
            (false, r"C:\Windows\System32\OptionalFeatures.exe"),
        ] {
            caps.s2c_featctl = legacy;
            assert_eq!(
                choose_features("26100", &caps, || unreachable!())
                    .unwrap()
                    .as_deref(),
                Some(expected)
            );
        }
    }
}
