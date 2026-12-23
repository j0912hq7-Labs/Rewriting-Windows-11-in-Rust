//! Looks at the wallpaper's settings and file on a thread of its own. The picture may lie on a
//! server, and one that is switched off keeps every question about the file waiting for 20 seconds
//! and more: asked by the shell's thread once a second, desktop, taskbar and Start stood still.

use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use parking_lot::Mutex;

use super::WallpaperSpec;

/// Posted to the desktop: [`seen`] has something.
pub(super) const SEEN: u32 = super::WM_APP + 0x267;

#[derive(Default)]
struct Watch {
    ask: Option<SyncSender<()>>,
    /// Rebuild the picture even when nothing changed: the screen did.
    force: bool,
    seen: Option<WallpaperSpec>,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch {
    ask: None,
    force: false,
    seen: None,
});

/// Asks for a look and returns at once. The desktop gets [`SEEN`] when it is done.
pub(super) fn look(force: bool) {
    let mut watch = WATCH.lock();
    watch.force |= force;
    if watch.ask.is_none() {
        let (ask, asked) = sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("s2c-wallpaper".into())
            .spawn(move || run(&asked));
        if let Err(err) = spawned {
            log::warn!("s2c-desktop: nobody can look after the wallpaper: {err}");
            return;
        }
        watch.ask = Some(ask);
    }
    // One look can wait behind the one that is running, which may have begun before the change.
    // More than one would see nothing else.
    let _ = watch.ask.as_ref().map(|ask| ask.try_send(()));
}

fn run(asked: &Receiver<()>) {
    while asked.recv().is_ok() {
        let spec = super::wallpaper_spec(true);
        WATCH.lock().seen = Some(spec);
        super::post_self(SEEN, 0, 0);
    }
}

/// What the last look saw, once, and whether the picture must be made anew in any case.
pub(super) fn seen() -> Option<(WallpaperSpec, bool)> {
    let mut watch = WATCH.lock();
    let spec = watch.seen.take()?;
    Some((spec, std::mem::take(&mut watch.force)))
}

/// Lets the thread end, whenever it comes back from its look.
pub(super) fn stop() {
    *WATCH.lock() = Watch::default();
}

/// The file to show for the setting `value`. One on a server is only asked for when this thread
/// `waits`; until then, and while the server is away, Windows' own local copy stands in, as it
/// does in Windows. "" is no picture. Pure but for `exists`.
pub(super) fn picture(
    value: Option<&str>,
    waits: bool,
    remote: impl Fn(&Path) -> bool,
    exists: impl Fn(&Path) -> bool,
    copy: Option<&Path>,
) -> String {
    let there = |path: &Path| (waits || !remote(path)) && exists(path);
    let found = super::wallpaper_from_value(value, there, super::DEFAULT_WALLPAPER);
    if !found.is_empty() {
        return found;
    }
    let asked = value.unwrap_or_default().trim().trim_matches('"');
    copy.filter(|copy| !asked.is_empty() && remote(Path::new(asked)) && exists(copy))
        .map(|copy| copy.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const SERVER: &str = r"\\nas\pictures\sea.jpg";
    const COPY: &str = r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Themes\TranscodedWallpaper";

    fn remote(path: &Path) -> bool {
        path.to_string_lossy().starts_with(r"\\")
    }

    /// The desktop comes up on the shell's thread: it must not ask the server at all.
    #[test]
    fn a_picture_on_a_server_is_not_asked_for_by_a_thread_that_cannot_wait() {
        let asked = RefCell::new(Vec::new());
        let exists = |path: &Path| {
            asked.borrow_mut().push(path.to_path_buf());
            true
        };
        let shown = picture(Some(SERVER), false, remote, exists, Some(Path::new(COPY)));
        assert_eq!(shown, COPY);
        assert_eq!(asked.into_inner(), [Path::new(COPY)]);
        // A picture on this computer is shown from its own file, as ever.
        let shown = picture(
            Some(r"D:\sea.jpg"),
            false,
            remote,
            |_| true,
            Some(Path::new(COPY)),
        );
        assert_eq!(shown, r"D:\sea.jpg");
    }

    #[test]
    fn while_the_server_is_away_the_copy_stays_and_then_the_picture_comes_back() {
        let copy = Some(Path::new(COPY));
        let away = |path: &Path| !remote(path);
        assert_eq!(picture(Some(SERVER), true, remote, away, copy), COPY);
        assert_eq!(picture(Some(SERVER), true, remote, |_| true, copy), SERVER);
        // Without a copy there is nothing to show.
        assert_eq!(picture(Some(SERVER), true, remote, |_| false, copy), "");
        assert_eq!(picture(Some(SERVER), true, remote, away, None), "");
    }

    /// A file deleted here, and plain colour, stay what they were: the copy is no wallpaper then.
    #[test]
    fn the_copy_never_stands_in_for_plain_colour_or_a_deleted_file() {
        let copy = Some(Path::new(COPY));
        let only_copy = |path: &Path| path == Path::new(COPY);
        assert_eq!(
            picture(Some(r"D:\gone.jpg"), true, remote, only_copy, copy),
            ""
        );
        assert_eq!(picture(Some(""), true, remote, only_copy, copy), "");
        assert_eq!(picture(None, true, remote, only_copy, copy), "");
    }

    /// Nobody waits for a look: neither for the thread nor for the server behind it.
    #[test]
    fn asking_for_a_look_never_waits() {
        let (ask, asked) = sync_channel(1);
        *WATCH.lock() = Watch {
            ask: Some(ask),
            ..Watch::default()
        };
        // The thread is stuck in a look of its own and takes nothing.
        for force in [false, true, false, false] {
            look(force);
        }
        assert!(asked.try_recv().is_ok(), "one look waits");
        assert!(asked.try_recv().is_err(), "and no second one");
        assert!(seen().is_none());
        let spec = WallpaperSpec {
            path: COPY.to_owned(),
            mtime: None,
            style: super::super::WpStyle::Fill,
            bg: 0,
        };
        WATCH.lock().seen = Some(spec.clone());
        assert_eq!(seen(), Some((spec, true)));
        assert!(seen().is_none());
        stop();
    }
}
