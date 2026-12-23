//! The file the rules are kept in, `open-rules.json`.
//!
//! Arke's processes share it (the shell, its windows, the "Open with" dialog). A change holds a
//! lock from reading to writing, so none undoes another's, and the file is always the old one or
//! the whole new one. A file that can't be made out (a power cut, an edit by hand) is moved aside
//! instead of being written over, and Arke goes on without rules.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{OpenRule, clean_ext, unix_now};

/// By extension, lowercase without its dot.
pub(super) type Rules = BTreeMap<String, OpenRule>;

/// The file as it is written.
#[derive(Serialize)]
struct Written<'a> {
    version: u32,
    rules: &'a Rules,
}

/// The file as it is read. Each rule by itself: one that makes no sense doesn't take the others
/// with it.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Stored {
    rules: BTreeMap<String, serde_json::Value>,
}

struct Cached {
    store: PathBuf,
    stamp: Option<(SystemTime, u64)>,
    rules: Rules,
}

static CACHE: Mutex<Option<Cached>> = Mutex::new(None);

/// The rule for `ext`, read again only when the file changed.
pub(super) fn rule(store: &Path, ext: &str) -> Option<OpenRule> {
    // Taken before reading: a change meanwhile makes the next call read again.
    let stamp = stamp(store);
    if let Some(cached) = CACHE.lock().as_ref()
        && cached.store == store
        && cached.stamp == stamp
    {
        return cached.rules.get(ext).cloned();
    }
    match load(store) {
        Ok(rules) => {
            let rule = rules.get(ext).cloned();
            *CACHE.lock() = Some(Cached {
                store: store.to_path_buf(),
                stamp,
                rules,
            });
            rule
        }
        // Not kept: whatever holds the file now (a scanner at logon) lets go of it.
        Err(err) => {
            log::warn!("open-rules: {err}");
            None
        }
    }
}

/// Changes the rules. `change` says whether it changed anything; nothing is written otherwise.
pub(super) fn change(store: &Path, change: impl FnOnce(&mut Rules) -> bool) -> Result<(), String> {
    let _held = hold(store)?;
    let mut rules = load_held(store)?;
    if change(&mut rules) {
        save(store, &rules)?;
        *CACHE.lock() = None;
    }
    Ok(())
}

fn stamp(store: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(store).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Waits until no other of Arke's processes is changing the rules; let go when dropped.
fn hold(store: &Path) -> Result<File, String> {
    if let Some(folder) = store.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|err| format!("create {}: {err}", folder.display()))?;
    }
    let path = store.with_extension("lock");
    let open = || {
        let file = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)?;
        file.lock()?;
        Ok(file)
    };
    open().map_err(|err: std::io::Error| format!("lock {}: {err}", path.display()))
}

fn load(store: &Path) -> Result<Rules, String> {
    if let Some(rules) = read(store)? {
        return Ok(rules);
    }
    // Read again with the lock: a writer may have put a good file there meanwhile.
    let _held = hold(store)?;
    load_held(store)
}

/// [`load`] for who holds the lock.
fn load_held(store: &Path) -> Result<Rules, String> {
    match read(store)? {
        Some(rules) => Ok(rules),
        None => set_aside(store).map(|()| Rules::new()),
    }
}

/// What the file has; `None` for one that can't be made out. A missing one has no rules.
fn read(store: &Path) -> Result<Option<Rules>, String> {
    let bytes = match std::fs::read(store) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Some(Rules::new())),
        Err(err) => return Err(format!("read {}: {err}", store.display())),
    };
    Ok(parse(&bytes)
        .inspect_err(|err| log::warn!("open-rules: {}: {err}", store.display()))
        .ok())
}

fn parse(bytes: &[u8]) -> Result<Rules, serde_json::Error> {
    // Notepad and PowerShell put a mark before UTF-8, which isn't JSON.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let stored: Stored = serde_json::from_slice(bytes)?;
    Ok(stored
        .rules
        .into_iter()
        .filter_map(|(key, value)| {
            let mut rule: OpenRule = serde_json::from_value(value)
                .inspect_err(|err| log::warn!("open-rules: rule for {key:?} left out: {err}"))
                .ok()?;
            let ext = clean_ext(&key).or_else(|| clean_ext(&rule.ext))?;
            if rule.command.trim().is_empty() && rule.program.trim().is_empty() {
                return None;
            }
            rule.ext.clone_from(&ext);
            Some((ext, rule))
        })
        .collect())
}

/// Moves a file that can't be made out to `open-rules.json.unreadable-<unix seconds>` beside it,
/// as `settings.json` is kept.
fn set_aside(store: &Path) -> Result<(), String> {
    let mut name = store.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".unreadable-{}", unix_now()));
    let aside = store.with_file_name(name);
    std::fs::rename(store, &aside)
        .map_err(|err| format!("move {} aside: {err}", store.display()))?;
    log::error!(
        "open-rules: {} can't be made out, its rules are not used any more; moved to {}",
        store.display(),
        aside.display()
    );
    Ok(())
}

/// Writes the file; who calls holds the lock.
fn save(store: &Path, rules: &Rules) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(&Written { version: 1, rules })
        .map_err(|err| format!("write rules: {err}"))?;
    let tmp = store.with_extension("json.tmp");
    // A scanner or an editor may have the file open for a moment.
    let mut tries = 0;
    loop {
        match arke_core::fs::replace_file(store, &tmp, &json) {
            Ok(()) => return Ok(()),
            Err(_) if tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(err) => {
                if let Err(stays) = std::fs::remove_file(&tmp)
                    && stays.kind() != std::io::ErrorKind::NotFound
                {
                    // The next save writes over it.
                    log::debug!("open-rules: {} stays: {stays}", tmp.display());
                }
                return Err(format!("save {}: {err}", store.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opens_with(program: &str) -> OpenRule {
        OpenRule {
            name: program.to_owned(),
            program: format!(r"C:\{program}.exe"),
            command: format!(r#""C:\{program}.exe" "%1""#),
            ..OpenRule::default()
        }
    }

    fn put(store: &Path, ext: &str, program: &str) {
        change(store, |rules| {
            rules.insert(
                ext.to_owned(),
                OpenRule {
                    ext: ext.to_owned(),
                    ..opens_with(program)
                },
            );
            true
        })
        .unwrap();
    }

    fn name(store: &Path, ext: &str) -> Option<String> {
        rule(store, ext).map(|rule| rule.name)
    }

    /// The files beside the store that a damaged one was moved to.
    fn aside(store: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(store.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.to_string_lossy().contains(".unreadable-"))
            .collect()
    }

    #[test]
    fn rules_are_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        // The folder isn't there on the first start.
        let store = dir.path().join("Arke 数据").join("open-rules.json");
        assert_eq!(name(&store, "jpg"), None);
        put(&store, "jpg", "看图");
        assert_eq!(name(&store, "jpg").as_deref(), Some("看图"));
        // Another process knows nothing but the file.
        *CACHE.lock() = None;
        assert_eq!(name(&store, "jpg").as_deref(), Some("看图"));
        assert!(!store.with_extension("json.tmp").exists());
        assert!(aside(&store).is_empty());
    }

    #[test]
    fn a_change_by_another_process_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        put(&store, "jpg", "one");
        assert_eq!(name(&store, "jpg").as_deref(), Some("one"));
        std::fs::write(
            &store,
            r#"{"rules":{"jpg":{"name":"another","command":"x.exe"}}}"#,
        )
        .unwrap();
        assert_eq!(name(&store, "jpg").as_deref(), Some("another"));
    }

    /// An empty file, zeros after a power cut, half a file, UTF-16 and JSON of another shape: all
    /// go aside with what they had, and rules can be made again.
    #[test]
    fn a_damaged_file_goes_aside_and_new_rules_are_kept() {
        let half = br#"{"version":1,"rules":{"jpg":{"name":"a""#;
        let utf16: Vec<u8> = "\u{feff}{}"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        for damaged in [&b""[..], &[0; 300], half, &utf16, br#"{"rules":7}"#] {
            let dir = tempfile::tempdir().unwrap();
            let store = dir.path().join("open-rules.json");
            std::fs::write(&store, damaged).unwrap();
            assert_eq!(name(&store, "jpg"), None);
            let kept = aside(&store);
            assert_eq!(kept.len(), 1, "{damaged:?}");
            assert_eq!(std::fs::read(&kept[0]).unwrap(), damaged);
            assert!(!store.exists());

            put(&store, "png", "看图");
            assert_eq!(name(&store, "png").as_deref(), Some("看图"));
            assert_eq!(aside(&store), kept);
        }
    }

    #[test]
    fn writing_over_a_damaged_file_keeps_it_aside_too() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        std::fs::write(&store, b"{ broken").unwrap();
        put(&store, "jpg", "看图");
        assert_eq!(name(&store, "jpg").as_deref(), Some("看图"));
        assert_eq!(std::fs::read(&aside(&store)[0]).unwrap(), b"{ broken");
    }

    #[test]
    fn one_bad_rule_does_not_take_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        // With the mark Notepad puts first.
        std::fs::write(
            &store,
            concat!(
                "\u{feff}",
                r#"{"version":1,"rules":{
                    "jpg":{"name":"good","command":"\"C:\\a.exe\" \"%1\"","updated_unix":5},
                    "png":{"name":["not","a","name"]},
                    "bmp":{"name":"nothing to run"},
                    ".GIF":{"name":"cleaned","program":"C:\\a.exe"}}}"#
            ),
        )
        .unwrap();
        assert_eq!(name(&store, "jpg").as_deref(), Some("good"));
        assert_eq!(name(&store, "png"), None);
        assert_eq!(name(&store, "bmp"), None);
        assert_eq!(name(&store, "gif").as_deref(), Some("cleaned"));
        assert!(aside(&store).is_empty());
    }

    /// A file that is only in use isn't a file without rules.
    #[test]
    fn a_file_in_use_is_read_once_it_is_free() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        put(&store, "jpg", "看图");
        let scanner = File::options()
            .read(true)
            .share_mode(0)
            .open(&store)
            .unwrap();
        assert_eq!(name(&store, "jpg"), None);
        assert!(change(&store, |rules| rules.remove("jpg").is_some()).is_err());
        drop(scanner);
        assert_eq!(name(&store, "jpg").as_deref(), Some("看图"));
        assert!(aside(&store).is_empty());
    }

    #[test]
    fn changes_at_the_same_time_are_all_kept() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let store = &store;
                scope.spawn(move || {
                    for n in 0..5 {
                        put(store, &format!("t{thread}n{n}"), "x");
                    }
                });
            }
        });
        for thread in 0..4 {
            for n in 0..5 {
                assert!(rule(&store, &format!("t{thread}n{n}")).is_some());
            }
        }
    }

    #[test]
    fn nothing_changed_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("open-rules.json");
        change(&store, |rules| rules.remove("jpg").is_some()).unwrap();
        assert!(!store.exists());
    }
}
