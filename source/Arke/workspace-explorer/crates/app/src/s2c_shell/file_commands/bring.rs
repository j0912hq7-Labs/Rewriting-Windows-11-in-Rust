//! What a drop on the desktop brings, and what a paste brings that isn't on the disk yet (an
//! attachment of a mail, a file on a phone, one in an archive another program shows).
//!
//! Everything here runs on a thread of its own and may ask: Windows' own window shows the progress
//! of a copy and asks about a name that is taken, as in File Explorer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use arke_platform::types::{FileOp, OpOutcome, OpProgress, WindowRef};
use arke_platform::windows::fileops;
use arke_platform::windows::virtual_drop::{
    CancelsCalls, ComThread, VirtualDrop, clipboard_virtual_files,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::UI::Shell::{
    CLSID_ProgressDialog, IProgressDialog, PROGDLG_AUTOTIME, PROGDLG_NORMAL,
};
use windows::core::{AgileReference, PCWSTR};

use super::super::{desktop, desktop_shortcut, ffi::wide, l10n};
use crate::explorer::{in_drop_folder, new_drop_folder, settle};

/// What was let go, and what is to become of it.
pub(in crate::s2c_shell) enum Bring {
    Copy(Vec<PathBuf>),
    Move(Vec<PathBuf>),
    /// Arke's own copies of what a program made for the drop alone.
    Held(Vec<PathBuf>),
    /// Shortcuts to them.
    Links(Vec<PathBuf>),
    /// Files that are nowhere on the disk yet.
    Virtual(Box<VirtualDrop>),
    /// Items dragged out of the Recycle Bin. Only the shell knows them by their names.
    Recycled(AgileReference<IDataObject>),
}

impl Bring {
    /// Brings it into `dest`. What is new there gets its place at `at`, where it was let go on the
    /// desktop: at once where its name is known beforehand, so that it doesn't show up elsewhere
    /// while it is still being copied.
    pub(super) fn run(
        self,
        owner: Option<WindowRef>,
        dest: PathBuf,
        at: Option<(i32, i32)>,
    ) -> Result<(), String> {
        let Some(at) = at else {
            return self.carry_out(owner, &dest, None);
        };
        let mut landing = Landing {
            at,
            known: names_in(&dest),
        };
        landing.expect(&dest, self.names());
        let result = self.carry_out(owner, &dest, Some(&mut landing));
        // Named by Windows on the way ("a - Copy.txt").
        landing.expect(&dest, names_in(&dest).into_iter().collect());
        result
    }

    /// The names it will have where it goes, as far as they are known.
    fn names(&self) -> Vec<String> {
        match self {
            Self::Copy(sources) | Self::Move(sources) | Self::Held(sources) => sources
                .iter()
                .filter_map(|source| name_of(source))
                .collect(),
            Self::Links(_) | Self::Virtual(_) | Self::Recycled(_) => Vec::new(),
        }
    }

    fn carry_out(
        self,
        owner: Option<WindowRef>,
        dest: &Path,
        landing: Option<&mut Landing>,
    ) -> Result<(), String> {
        let dest = dest.to_path_buf();
        match self {
            Self::Copy(sources) => asking(&FileOp::Copy { sources, dest }, owner).map(drop),
            Self::Move(sources) => asking(&FileOp::Move { sources, dest }, owner).map(drop),
            Self::Held(sources) => {
                let progress = Arc::new(OpProgress::default());
                // Its program may still be writing them. The spare copy goes with `settled`.
                let Some(settled) = with_progress(&progress, || settle(&sources, &progress)) else {
                    return Ok(());
                };
                let op = FileOp::Move { sources, dest };
                asking(&op, owner)?;
                drop(settled);
                let FileOp::Move { sources, .. } = op else {
                    return Ok(());
                };
                discard(&sources);
                Ok(())
            }
            Self::Links(sources) => {
                let suffix = l10n::tr("r3d.shortcut_suffix");
                let failed: Vec<String> =
                    desktop_shortcut::create_shortcuts_in(&dest, &sources, suffix)
                        .into_iter()
                        .filter_map(Result::err)
                        .collect();
                if failed.is_empty() {
                    Ok(())
                } else {
                    Err(failed.join("\n"))
                }
            }
            Self::Virtual(files) => {
                // Not single-threaded: another program's data is read on this thread.
                let _com = ComThread::init();
                let progress = Arc::new(OpProgress::default());
                write_out(*files, dest, landing, owner, &progress)
            }
            Self::Recycled(data) => {
                let _ole = ComThread::ole();
                // Taken over here, to be let go of before OLE is.
                let theirs = data;
                let data = theirs.resolve().map_err(|e| e.to_string())?;
                fileops::move_shell_items(&data, &dest, owner)
                    .map(drop)
                    .map_err(|e| e.to_string())
            }
        }
    }
}

/// Where on the desktop the new items go.
struct Landing {
    at: (i32, i32),
    /// The names that have their places there already.
    known: BTreeSet<String>,
}

impl Landing {
    /// Gives those of `names` that are new a place each.
    fn expect(&mut self, dest: &Path, names: Vec<String>) {
        let mut new = Vec::new();
        for name in names {
            if !self.known.contains(&name) {
                new.push(dest.join(&name));
                self.known.insert(name);
            }
        }
        desktop::expect(new, self.at);
    }
}

/// Pastes the files another program put on the clipboard without them being on the disk.
pub(super) fn paste(owner: Option<WindowRef>, dest: PathBuf) -> Result<(), String> {
    // The clipboard's data lives in that program, reached over this thread until all is written.
    let _ole = ComThread::ole();
    let progress = Arc::new(OpProgress::default());
    let read = {
        let _calls = CancelsCalls::on(&progress);
        clipboard_virtual_files()
    };
    match read.map_err(|e| e.to_string())? {
        Some(files) => write_out(files, dest, None, owner, &progress),
        // Gone again since the caller looked.
        None => Ok(()),
    }
}

/// The name of the item at `path`, as Windows compares names: regardless of case.
fn name_of(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_string_lossy().to_lowercase())
}

/// The names in the folder `dir`; none when it can't be read.
fn names_in(dir: &Path) -> BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return BTreeSet::new();
    };
    let paths = entries.flatten().map(|entry| entry.path());
    paths.filter_map(|path| name_of(&path)).collect()
}

fn asking(op: &FileOp, owner: Option<WindowRef>) -> Result<OpOutcome, String> {
    fileops::perform_asking(op, owner).map_err(|e| e.to_string())
}

/// Lets go of files held for a drop that nobody wants any more, with the folder they are held in.
pub(in crate::s2c_shell) fn discard(held: &[PathBuf]) {
    for folder in held.iter().filter_map(|path| path.parent()) {
        // The folder of all held drops stays, and nothing outside it is touched.
        if folder.parent().is_some_and(in_drop_folder)
            && let Err(e) = std::fs::remove_dir_all(folder)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::info!("s2c-shell: {} stays: {e}", folder.display());
        }
    }
}

/// Writes virtual files into a folder of Arke's own and moves what was written into `dest`, so
/// nothing half written ever shows up there.
fn write_out(
    mut files: VirtualDrop,
    dest: PathBuf,
    landing: Option<&mut Landing>,
    owner: Option<WindowRef>,
    progress: &Arc<OpProgress>,
) -> Result<(), String> {
    // Told once the files are where they were going, as File Explorer tells it.
    let feedback = files.feedback();
    log::info!("s2c-shell: virtual files: {}", files.summary());
    let stage = new_drop_folder().map_err(|e| e.to_string())?;
    // Another drop meanwhile clears the folders that are still empty, and a phone is slow to begin.
    let in_use = open_folder(&stage).map_err(|e| e.to_string())?;
    let written = with_progress(progress, || files.extract(&stage, progress));
    let moved = if written.cancelled || written.top.is_empty() {
        Ok(OpOutcome::Cancelled)
    } else {
        if let Some(landing) = landing {
            let names = written.top.iter().filter_map(|path| name_of(path));
            landing.expect(&dest, names.collect());
        }
        let op = FileOp::Move {
            sources: written.top,
            dest,
        };
        // The copy engine wants a single-threaded thread, and this one may be the other kind.
        fileops::run_on_sta(|| asking(&op, owner)).unwrap_or_else(|e| Err(e.to_string()))
    };
    drop(in_use);
    // What the move left goes too: skipped at a question, or cancelled.
    if let Err(e) = std::fs::remove_dir_all(&stage) {
        log::info!("s2c-shell: {} stays: {e}", stage.display());
    }
    let moved = moved?;
    if let Some(failed) = written.failed {
        return Err(failed.to_string());
    }
    if moved == OpOutcome::Done
        && let Some(feedback) = feedback
    {
        feedback.copied();
    }
    Ok(())
}

/// Holds the folder `dir`: until the handle is closed, nobody can remove or rename it.
fn open_folder(dir: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    std::fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(dir)
}

/// How long `work` may take before a window shows how far it is.
const PATIENCE: Duration = Duration::from_millis(1000);
const TICK: Duration = Duration::from_millis(200);

/// Does `work`, and shows Windows' progress window when it takes longer than a moment. Its Cancel
/// asks `progress` to stop.
fn with_progress<T>(progress: &Arc<OpProgress>, work: impl FnOnce() -> T) -> T {
    let (working, over) = channel::<()>();
    let shown = {
        let progress = Arc::clone(progress);
        std::thread::Builder::new()
            .name("s2c-progress".into())
            .spawn(move || show_progress(&progress, &over))
    };
    let result = work();
    drop(working);
    match shown {
        Ok(shown) => {
            let _ = shown.join();
        }
        Err(e) => log::warn!("s2c-shell: no progress window: {e}"),
    }
    result
}

fn show_progress(progress: &OpProgress, over: &Receiver<()>) {
    if over.recv_timeout(PATIENCE) != Err(RecvTimeoutError::Timeout) {
        return;
    }
    let _ole = ComThread::ole();
    // SAFETY: COM is up on this thread.
    let made = unsafe {
        CoCreateInstance::<_, IProgressDialog>(&CLSID_ProgressDialog, None, CLSCTX_INPROC_SERVER)
    };
    let dialog = match made {
        Ok(dialog) => dialog,
        Err(e) => {
            log::warn!("s2c-shell: no progress window: {e}");
            return;
        }
    };
    let title = wide(&rust_i18n::t!("op.copy"));
    // SAFETY: the title outlives the calls; the window belongs to nobody, so it can be reached
    // from the taskbar and blocks no other.
    let started = unsafe {
        let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));
        dialog.StartProgressDialog(None, None, PROGDLG_NORMAL | PROGDLG_AUTOTIME, None)
    };
    if let Err(e) = started {
        log::warn!("s2c-shell: no progress window: {e}");
        return;
    }
    while over.recv_timeout(TICK) == Err(RecvTimeoutError::Timeout) {
        let work = progress.work();
        // SAFETY: plain calls on a live window.
        unsafe {
            let _ = dialog.SetProgress64(work.done, work.total.max(1));
            if dialog.HasUserCancelled().as_bool() {
                progress.request_cancel();
            }
        }
    }
    // SAFETY: ends the window started above.
    let _ = unsafe { dialog.StopProgressDialog() };
}

#[cfg(test)]
mod tests;
