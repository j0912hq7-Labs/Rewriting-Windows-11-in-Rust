//! The programs the user chose in Arke's own "Open with" dialog, for types Windows can't be asked
//! about.
//!
//! Portions inherited and adapted from `gelenmedya/rustyfiles`
//! (`crates/rf-core/src/openrules.rs` and `crates/rf-win/src/openrules.rs`,
//! MIT License, Copyright (c) 2026 Özer Güzel).
//!
//! The first line is Windows itself: its picker (`open_with_dialog/native.rs`) writes a choice
//! that every program follows, with a hash only Windows can make. Arke's dialog stands in where
//! that picker is missing or blocked, and what it is told can't be written where Windows would
//! follow it over a choice made earlier. So it is kept here, in
//! `%LOCALAPPDATA%\Arke\open-rules.json`, and Arke's windows and desktop look here before they ask
//! Windows to open a file.
//!
//! A program chosen in Windows afterwards (its picker, Settings) beats an older rule
//! ([`association`]), so a double-click in Arke, `start` and Settings agree. A rule whose program
//! was uninstalled goes too.

pub(super) mod association;
pub(super) mod programs;
pub(super) mod registry;
mod store;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use arke_platform::windows::long_path;
use serde::{Deserialize, Serialize};

pub(super) use self::association::Association;
use self::association::windows_app_name;
use self::programs::Places;

/// One persisted per-extension user default association.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenRule {
    /// Lowercase extension without leading dot (e.g., `"jpg"`, `"png"`).
    pub ext: String,
    /// Human-readable application name (e.g., `"360看图"`).
    pub name: String,
    /// Normalized executable path (or DLL path for rundll32 PhotoViewer).
    pub program: String,
    /// Shell open command template containing `%1` (e.g., `"\"C:\\...\\360pic.exe\" \"%1\""`).
    pub command: String,
    /// Original Windows ProgId if known (e.g., `"360Pic.jpg"`), else `None`.
    pub progid: Option<String>,
    /// Unix timestamp (seconds) when the user selected this default.
    pub updated_unix: u64,
    /// What the user had chosen in Windows when the rule was made ([`Association::mark`]): a
    /// choice that differs was made later. `None` in rules written before SV09.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub windows_choice: Option<String>,
}

/// Now, in seconds since 1970.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Normalizes an extension string to lowercase without leading `*` or `.`.
/// Returns `None` for empty strings, paths, or invalid characters.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::clean_ext`).
#[must_use]
pub fn clean_ext(raw: &str) -> Option<String> {
    let e = raw.trim().trim_start_matches(['*', '.']).to_ascii_lowercase();
    let ok = !e.is_empty()
        && e.len() <= 32
        && !e.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '.' | '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | ','
                )
        });
    ok.then_some(e)
}

/// Extracts a normalized extension from `path`; returns `None` for extensionless names or dotfiles.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::ext_of`).
#[must_use]
pub fn ext_of(path: &Path) -> Option<String> {
    path.extension().and_then(|e| clean_ext(&e.to_string_lossy()))
}

/// Whether a file of this extension executes by itself (programs, scripts, shortcuts, installers).
/// Double-clicking these must always remain with Windows so user rules never break execution.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::runs_by_itself`).
#[must_use]
pub fn runs_by_itself(ext: &str) -> bool {
    matches!(
        ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str(),
        "exe"
            | "com"
            | "bat"
            | "cmd"
            | "msi"
            | "msp"
            | "msix"
            | "appx"
            | "scr"
            | "pif"
            | "lnk"
            | "url"
            | "ps1"
            | "vbs"
            | "js"
            | "wsf"
            | "appref-ms"
            | "cpl"
            | "msc"
    )
}

/// Cleans a pasted or registry program path by trimming whitespace and enclosing quotes.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::clean_program`).
#[must_use]
pub fn clean_program(raw: &str) -> Option<String> {
    let p = raw.trim().trim_matches('"').trim();
    (!p.is_empty()).then(|| p.to_owned())
}

/// Display label fallback for a program path: its file stem.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::program_label`).
#[must_use]
pub fn program_label(path: &str) -> String {
    let stem = Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if stem.is_empty() {
        path.to_owned()
    } else {
        stem
    }
}

/// Quotes a file path as an argument, doubling a trailing backslash so it does not escape `"`.
/// Inherited from `rustyfiles` (`crates/rf-core/src/openrules.rs::file_argument`).
#[must_use]
pub fn file_argument(file: &Path) -> String {
    let s = file.to_string_lossy();
    if s.ends_with('\\') {
        format!("\"{s}\\\"")
    } else {
        format!("\"{s}\"")
    }
}

/// Splits a command template into `(executable, arguments)`.
pub fn split_command(command: &str) -> (String, String) {
    let c = command.trim();
    if let Some(stripped) = c.strip_prefix('"') {
        if let Some(end) = stripped.find('"') {
            return (
                stripped[..end].to_owned(),
                stripped[end + 1..].trim_start().to_owned(),
            );
        }
        return (stripped.to_owned(), String::new());
    }
    let lower = c.to_ascii_lowercase();
    for ext in [".exe", ".com", ".bat", ".cmd"] {
        if let Some(at) = lower.find(ext) {
            let end = at + ext.len();
            if c[end..].is_empty() || c[end..].starts_with(' ') {
                return (c[..end].to_owned(), c[end..].trim_start().to_owned());
            }
        }
    }
    match c.split_once(' ') {
        Some((exe, rest)) => (exe.to_owned(), rest.trim_start().to_owned()),
        None => (c.to_owned(), String::new()),
    }
}

/// Expands `%1` / `%L` / `%V` placeholders inside `args` with `file`, quoting as needed.
/// Preserves unquoted `%1` for Windows Photo Viewer (`PhotoViewer.dll` / `ImageView_Fullscreen`),
/// whose rundll32 entry point treats enclosing quotes literally as part of the filename.
pub fn fill_arguments(args: &str, file: &str) -> String {
    let args_lower = args.to_ascii_lowercase();
    let keep_unquoted = args_lower.contains("imageview_fullscreen")
        || args_lower.contains("photoviewer.dll");
    let mut out = String::new();
    let mut found = false;
    let chars: Vec<char> = args.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '%' && i + 1 < chars.len() {
            let n = chars[i + 1];
            match n.to_ascii_lowercase() {
                '1' | 'l' | 'v' => {
                    found = true;
                    let quoted = out.ends_with('"');
                    if quoted || keep_unquoted {
                        out.push_str(file);
                    } else {
                        out.push('"');
                        out.push_str(file);
                        out.push('"');
                    }
                    i += 2;
                    continue;
                }
                '*' | 'i' | 'd' | 'w' | 'h' | 'u' | '2'..='9' => {
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(c);
        i += 1;
    }
    if !found {
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        if keep_unquoted {
            out.push_str(file);
        } else {
            out.push('"');
            out.push_str(file);
            out.push('"');
        }
    }
    out.trim().to_owned()
}

/// Storage file path (`%LOCALAPPDATA%\Arke\open-rules.json`, or `<exe_dir>\data\open-rules.json`
/// in portable mode), overridable via `S2C_OPEN_RULES_PATH` for deterministic isolated testing.
#[must_use]
pub fn rules_file_path() -> Option<PathBuf> {
    if let Some(override_path) = std::env::var_os("S2C_OPEN_RULES_PATH")
        && !override_path.is_empty()
    {
        return Some(PathBuf::from(override_path));
    }
    crate::paths::local_dir().map(|dir| dir.join("open-rules.json"))
}

/// Persists a user default-app rule for `ext` (with or without leading dot).
pub fn set_default_rule(
    ext: &str,
    name: &str,
    program: &str,
    command: &str,
    progid: Option<&str>,
) -> Result<(), String> {
    let path = rules_file_path().ok_or_else(|| "LOCALAPPDATA not set".to_owned())?;
    let mut rule = new_rule(ext, name, program, command, progid)?;
    rule.windows_choice = Some(Association::read(&rule.ext).mark());
    keep_rule(&path, rule)
}

fn new_rule(
    ext: &str,
    name: &str,
    program: &str,
    command: &str,
    progid: Option<&str>,
) -> Result<OpenRule, String> {
    let ext = clean_ext(ext).ok_or_else(|| format!("invalid extension: {ext:?}"))?;
    if runs_by_itself(&ext) {
        return Err(format!("refusing to override executable extension .{ext}"));
    }
    let clean_prog = clean_program(program).unwrap_or_default();
    let clean_cmd = command.trim().to_owned();
    if clean_cmd.is_empty() && clean_prog.is_empty() {
        return Err("empty program and command".to_owned());
    }
    let effective_cmd = if clean_cmd.is_empty() {
        format!("\"{clean_prog}\" \"%1\"")
    } else {
        clean_cmd
    };
    let display_name = if name.trim().is_empty() {
        program_label(&clean_prog)
    } else {
        name.trim().to_owned()
    };
    Ok(OpenRule {
        ext,
        name: display_name,
        program: clean_prog,
        command: effective_cmd,
        progid: progid
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()),
        updated_unix: unix_now(),
        windows_choice: None,
    })
}

fn keep_rule(store_path: &Path, rule: OpenRule) -> Result<(), String> {
    store::change(store_path, |rules| {
        rules.insert(rule.ext.clone(), rule);
        true
    })
}

/// Removes a persisted user rule for `ext`: Windows alone says what opens the type then.
pub fn remove_rule(ext: &str) -> Result<(), String> {
    remove_rule_in(rules_file_path().as_deref(), ext)
}

fn remove_rule_in(store_path: Option<&Path>, ext: &str) -> Result<(), String> {
    let (Some(ext), Some(path)) = (clean_ext(ext), store_path) else {
        return Ok(());
    };
    if !path.exists() {
        return Ok(());
    }
    store::change(path, |rules| rules.remove(&ext).is_some())
}

/// The user picked `app` for `ext`, an app from the Store: it has no command that a rule could
/// run, so only Windows can open files with it. An older rule goes, or it would hide the app
/// wherever Windows does. Whether Windows opens the type with it already.
pub(super) fn leave_to_windows(ext: &str, app: &str) -> Result<bool, String> {
    leave_to_windows_in(rules_file_path().as_deref(), ext, app, windows_app_name)
}

fn leave_to_windows_in(
    store_path: Option<&Path>,
    ext: &str,
    app: &str,
    windows: impl FnOnce(&str) -> Option<String>,
) -> Result<bool, String> {
    remove_rule_in(store_path, ext)?;
    Ok(windows(ext).as_deref() == Some(app))
}

/// Removes `rule`, unless another one has taken its place meanwhile.
fn drop_rule(store_path: &Path, rule: &OpenRule, why: &str) {
    log::info!(
        "open-rules: the rule for .{} ({}) goes: {why}",
        rule.ext,
        rule.program
    );
    let dropped = store::change(store_path, |rules| {
        rules.get(&rule.ext) == Some(rule) && rules.remove(&rule.ext).is_some()
    });
    if let Err(err) = dropped {
        log::warn!("open-rules: the rule for .{} stays: {err}", rule.ext);
    }
}

/// Resolves an executable path, including bare names like `notepad.exe` or `rundll32.exe`
/// searched across `%SystemRoot%\System32`, `%SystemRoot%`, `PATH`, and the `App Paths` that
/// installers register, 32-bit ones included.
fn resolve_executable(exe: &str) -> Option<PathBuf> {
    let trimmed = exe.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    if trimmed.contains(['\\', '/']) {
        return None;
    }
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    for candidate in [root.join("System32").join(trimmed), root.join(trimmed)] {
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(trimmed);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    Places::windows().app_path(trimmed)
}

/// Checks whether a rule's executable (and DLL target if PhotoViewer) still exists on disk.
fn rule_target_exists(rule: &OpenRule) -> bool {
    let expanded_cmd = expand_env(&rule.command);
    let (exe, _) = split_command(&expanded_cmd);
    if resolve_executable(&exe).is_none() {
        return false;
    }
    if !rule.program.is_empty() {
        let prog = expand_env(&rule.program);
        if prog.contains(['\\', '/']) && !Path::new(&prog).is_file() {
            return false;
        }
    }
    true
}

/// Whether the place a missing program was in is there without it: it was uninstalled. A stick or
/// share that isn't connected now may bring it back.
fn uninstalled(rule: &OpenRule) -> bool {
    let program = if rule.program.is_empty() {
        split_command(&expand_env(&rule.command)).0
    } else {
        expand_env(&rule.program)
    };
    Path::new(&program)
        .ancestors()
        .last()
        .filter(|root| root.has_root())
        .is_none_or(Path::exists)
}

fn expand_env(s: &str) -> String {
    super::ffi::expand_env_strings(s)
}

/// Looks up the active user default rule for `file`.
/// Returns `None` for folders, self-running executables, a type the user chose a program for in
/// Windows since, and missing targets. A rule that lost to Windows or whose program was
/// uninstalled is removed.
#[must_use]
pub fn resolve_default(file: &Path) -> Option<OpenRule> {
    resolve_default_in(&rules_file_path()?, file, Association::read)
}

fn resolve_default_in(
    store_path: &Path,
    file: &Path,
    windows: impl FnOnce(&str) -> Association,
) -> Option<OpenRule> {
    let ext = ext_of(file)?;
    if runs_by_itself(&ext) {
        return None;
    }
    let rule = store::rule(store_path, &ext)?;
    if file.is_dir() {
        return None;
    }
    let association = windows(&ext);
    if association.is_newer_than(&rule) {
        let chosen = association.chosen().unwrap_or_default();
        drop_rule(
            store_path,
            &rule,
            &format!("{chosen} was chosen in Windows since"),
        );
        return None;
    }
    if rule_target_exists(&rule) {
        return Some(rule);
    }
    if uninstalled(&rule) {
        drop_rule(store_path, &rule, "its program is gone");
    } else {
        log::info!(
            "open-rules: {} isn't there now, Windows opens the file",
            rule.program
        );
    }
    None
}

/// Friendly display name of the user's configured default app for `file`, if any.
#[must_use]
pub fn default_app_name(file: &Path) -> Option<String> {
    resolve_default(file).map(|r| r.name)
}

/// Whether the ProgId says how its files are opened.
pub(super) fn opens_files(progid: &str) -> bool {
    Places::windows().progid(progid).is_some()
}

/// Launches `file` with `rule.command`.
pub fn launch_rule(rule: &OpenRule, file: &Path) -> Result<(), String> {
    launch_command(&rule.command, file)
}

/// Opens `file` with a command as the registry has them (`"C:\a b\x.exe" "%1"`).
pub(super) fn launch_command(command: &str, file: &Path) -> Result<(), String> {
    // Most programs can't open a path past `MAX_PATH`, and none can start in such a folder.
    let shown = long_path::shell_form(file);
    let file = shown.as_ref();
    let expanded = expand_env(command);
    let (program, args_tpl) = split_command(&expanded);
    let resolved_exe = resolve_executable(&program)
        .ok_or_else(|| format!("program missing: {program}"))?;
    let args = fill_arguments(&args_tpl, &file.to_string_lossy());
    super::environment::before_launch();
    let mut cmd = std::process::Command::new(&resolved_exe);
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(&args);
    }
    if let Some(dir) = file
        .parent()
        .filter(|d| !arke_core::path::over_max_path(d) && d.is_dir())
    {
        cmd.current_dir(dir);
    }
    cmd.spawn()
        .map(drop)
        .map_err(|e| format!("{program}: {e}"))
}

/// Attempts to open `file` using a persisted user rule.
/// - `Ok(true)`: opened via the user's persisted default app.
/// - `Ok(false)`: no active user rule for this file (caller proceeds to Windows Shell).
/// - `Err(e)`: rule existed and target exists, but spawning failed (caller may fall back).
pub fn try_launch_default(file: &Path) -> Result<bool, String> {
    let Some(rule) = resolve_default(file) else {
        return Ok(false);
    };
    launch_rule(&rule, file)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_normalize_and_protect_executables() {
        assert_eq!(clean_ext(".JPG"), Some("jpg".to_owned()));
        assert_eq!(clean_ext("*.png"), Some("png".to_owned()));
        assert_eq!(clean_ext("  WebP "), Some("webp".to_owned()));
        assert_eq!(clean_ext(""), None);
        assert_eq!(clean_ext("a.b"), None);
        assert_eq!(clean_ext(r"c:\x"), None);
        assert!(runs_by_itself("EXE"));
        assert!(runs_by_itself(".lnk"));
        assert!(runs_by_itself("bat"));
        assert!(!runs_by_itself("jpg"));
        assert!(!runs_by_itself("png"));
    }

    #[test]
    fn file_argument_handles_spaces_and_trailing_backslash() {
        assert_eq!(
            file_argument(Path::new(r"C:\My Photos\cat 1.jpg")),
            r#""C:\My Photos\cat 1.jpg""#
        );
        assert_eq!(file_argument(Path::new(r"D:\")), r#""D:\\""#);
    }

    #[test]
    fn photoviewer_keeps_unquoted_path_and_bare_system_exe_resolves() {
        let filled = fill_arguments(
            r#""C:\Program Files\Windows Photo Viewer\PhotoViewer.dll", ImageView_Fullscreen %1"#,
            r"C:\My Photos\cat 1.jpg",
        );
        assert_eq!(
            filled,
            r#""C:\Program Files\Windows Photo Viewer\PhotoViewer.dll", ImageView_Fullscreen C:\My Photos\cat 1.jpg"#
        );
        #[cfg(windows)]
        assert!(resolve_executable("cmd.exe").is_some());
    }

    /// A store, a picture and a viewer that is there, in a folder with a space and Chinese in it.
    struct Case {
        dir: tempfile::TempDir,
    }

    impl Case {
        fn new() -> Self {
            let case = Self {
                dir: tempfile::tempdir().unwrap(),
            };
            std::fs::create_dir(case.at("")).unwrap();
            std::fs::write(case.viewer(), b"MZ").unwrap();
            std::fs::write(case.picture(), b"jpg").unwrap();
            case
        }

        fn at(&self, name: &str) -> PathBuf {
            self.dir.path().join("我的 图片").join(name)
        }

        fn store(&self) -> PathBuf {
            self.at("open-rules.json")
        }

        fn viewer(&self) -> PathBuf {
            self.at("360PhotoViewer.exe")
        }

        fn picture(&self) -> PathBuf {
            self.at("photo.JPG")
        }

        /// The rule the dialog makes for the viewer, when Windows had `then`.
        fn choose(&self, program: &Path, then: &Association) {
            let program = program.to_string_lossy();
            let mut rule = new_rule(
                ".jpg",
                "360看图",
                &program,
                &format!("\"{program}\" \"%1\""),
                Some("360Pic.jpg"),
            )
            .unwrap();
            rule.windows_choice = Some(then.mark());
            keep_rule(&self.store(), rule).unwrap();
        }

        /// What opens the picture when Windows has `now`.
        fn opens_with(&self, now: &Association) -> Option<String> {
            resolve_default_in(&self.store(), &self.picture(), |ext| {
                assert_eq!(ext, "jpg");
                now.clone()
            })
            .map(|rule| rule.name)
        }

        fn has_rule(&self) -> bool {
            store::rule(&self.store(), "jpg").is_some()
        }
    }

    #[test]
    fn a_rule_is_found_until_its_program_is_uninstalled() {
        let case = Case::new();
        let nothing = Association::default();
        assert_eq!(case.opens_with(&nothing), None);
        case.choose(&case.viewer(), &nothing);
        assert_eq!(case.opens_with(&nothing).as_deref(), Some("360看图"));
        let rule = store::rule(&case.store(), "jpg").unwrap();
        assert_eq!(rule.ext, "jpg");
        assert_eq!(rule.progid.as_deref(), Some("360Pic.jpg"));

        // A folder named like a picture is a folder.
        let album = case.at("album.jpg");
        std::fs::create_dir(&album).unwrap();
        assert!(resolve_default_in(&case.store(), &album, |_| Association::default()).is_none());

        std::fs::remove_file(case.viewer()).unwrap();
        assert_eq!(case.opens_with(&nothing), None);
        assert!(!case.has_rule(), "uninstalled");
    }

    #[test]
    fn what_runs_by_itself_never_gets_a_rule() {
        for ext in [".exe", "lnk", ".MSI", "bat"] {
            assert!(new_rule(ext, "Bad", "C:\\a.exe", "C:\\a.exe %1", None).is_err());
        }
    }

    /// A viewer on a stick that isn't in: Windows opens the file meanwhile, and the rule waits.
    #[test]
    fn a_program_whose_drive_is_away_keeps_its_rule() {
        let case = Case::new();
        let nothing = Association::default();
        let free = (b'D'..=b'Z')
            .rev()
            .map(|letter| PathBuf::from(format!("{}:\\", letter as char)))
            .find(|root| !root.exists())
            .expect("a drive letter that isn't used");
        case.choose(&free.join("Tools").join("viewer.exe"), &nothing);
        assert_eq!(case.opens_with(&nothing), None);
        assert!(case.has_rule());
    }

    /// SV08 kept opening a picture with the program of an old rule after another one was chosen
    /// in Windows: `start` and Settings had the new one, Arke the old one.
    #[test]
    fn a_program_chosen_in_windows_later_beats_a_rule() {
        let case = Case::new();
        let paint = Association::of("PBrush", "KqnWydCg77E=", 1_000);
        case.choose(&case.viewer(), &paint);
        assert_eq!(
            case.opens_with(&paint).as_deref(),
            Some("360看图"),
            "the rule was made over this choice"
        );
        let later = Association::of("S2C.OpenWith.FSViewer", "/GXfdjXJ8lQ=", 2_000);
        assert_eq!(case.opens_with(&later), None);
        assert!(!case.has_rule());
        // And it stays gone, whatever is chosen next.
        assert_eq!(case.opens_with(&paint), None);
    }

    #[test]
    fn picking_an_app_from_the_store_ends_the_rule() {
        let case = Case::new();
        let store = case.store();
        let pick = |opens: Option<&str>| {
            leave_to_windows_in(Some(&store), ".JPG", "照片", |ext| {
                assert_eq!(ext, ".JPG");
                opens.map(str::to_owned)
            })
        };
        for (opens, already) in [(Some("照片"), true), (Some("画图"), false), (None, false)] {
            case.choose(&case.viewer(), &Association::default());
            assert!(case.has_rule());
            assert_eq!(pick(opens), Ok(already));
            assert!(!case.has_rule(), "{opens:?}");
        }
        // With no rule there is nothing to do, and no file is made for that.
        std::fs::remove_file(&store).unwrap();
        assert_eq!(pick(Some("照片")), Ok(true));
        assert!(!store.exists());
    }

    #[test]
    fn keys_windows_does_not_follow_do_not_beat_a_rule() {
        let case = Case::new();
        let paint = Association::of("PBrush", "KqnWydCg77E=", 1_000);
        case.choose(&case.viewer(), &paint);
        let forged = Association::of("Evil.App", "none", 2_000).followed_by("PBrush");
        assert_eq!(case.opens_with(&forged).as_deref(), Some("360看图"));
    }

    /// Whether or not the file can be written: an older rule doesn't win for that.
    #[test]
    fn a_beaten_rule_is_not_used_even_if_it_cannot_be_removed() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let case = Case::new();
        let paint = Association::of("PBrush", "a=", 1_000);
        case.choose(&case.viewer(), &paint);
        // Others may read, and nobody may replace it.
        let held = std::fs::File::options()
            .read(true)
            .share_mode(1)
            .open(case.store())
            .unwrap();
        let later = Association::of("Photos", "b=", 2_000);
        assert_eq!(case.opens_with(&later), None);
        assert!(case.has_rule());
        drop(held);
        assert_eq!(case.opens_with(&later), None);
        assert!(!case.has_rule());
    }
}
