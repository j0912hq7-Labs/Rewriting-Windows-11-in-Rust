//! What a pane shows of a phone or another portable device that has nothing to show (S2C): it was
//! pulled out, or it is locked and shares no storage. That takes the folder's place in the pane,
//! and the folder comes back by itself once the device has it again.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use arke_core::selection::Selection;
use gpui::{Context, Task};

use super::{Explorer, FailedNav, NavKind, spawn_thread};
use crate::remote_shell::{is_connected, on_one_device, pulled_out};

/// How often a phone that shares nothing is asked again. Unlocked, it tells Windows what it shares
/// now, which Windows tells no program of; asked, it answers from what it knows.
const AGAIN: Duration = Duration::from_secs(2);

/// A page that waits for its phone to share files, and the task that asks it.
pub(super) struct PhoneWatch {
    /// The folder the page is about.
    page: PathBuf,
    /// The page was drawn since the phone was asked last. One that nobody sees asks nothing.
    drawn: bool,
    _task: Task<()>,
}

impl Explorer {
    /// `path` can't be listed: its device was disconnected (`reason`). When the folder shown is on
    /// that device, it is gone as well, and a page in its place says so. A message would do that
    /// in front of the one about a copy the pulled cable cut off, and in its place.
    ///
    /// Returns whether that is all there is to say. It isn't where the folder shown is elsewhere,
    /// or lies under a page such as Home and `path` was asked for (not `refresh`).
    pub(super) fn device_gone(
        &mut self,
        path: &Path,
        refresh: bool,
        reason: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let here = self.current_path().filter(|here| on_one_device(here, path));
        let Some(here) = here.map(Path::to_path_buf) else {
            return false;
        };
        if self.page.is_some() {
            return refresh;
        }
        self.model = None;
        self.selection = Selection::default();
        self.cursor = None;
        self.renaming = None;
        self.compare = None;
        self.tree_clear();
        self.reset_filter(cx);
        self.filter.result = None;
        self.close_quick_look(cx);
        self.failed = Some(FailedNav {
            path: here,
            reason: reason.to_owned(),
            waits: false,
        });
        cx.notify();
        true
    }

    /// The phones were read again. A folder on one that is gone by now is listed again, which says
    /// so; one that couldn't be listed is opened again when its phone is there. Returns whether
    /// this pane is one of them.
    pub(super) fn follow_phones(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if let Some(here) = self.current_path() {
            let gone = pulled_out(here);
            if gone {
                self.reload(cx);
            }
            return gone;
        }
        let failed = self.failed.as_ref().filter(|f| is_connected(&f.path));
        let Some(back) = failed.map(|f| f.path.clone()) else {
            return false;
        };
        self.open_again(back, cx);
        true
    }

    /// Opens the folder `path` in the place of its page. A message shown meanwhile stays: nobody
    /// left it behind by going somewhere, and it may be about that copy.
    fn open_again(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let told = self
            .error
            .take()
            .map(|told| (told, self.error_action.take()));
        self.navigate(path, NavKind::New, cx);
        if let Some((told, action)) = told {
            self.error = Some(told);
            self.error_action = action;
        }
    }

    /// Refresh on the page of a folder that couldn't be opened: opens it again, as its first
    /// button does. Returns whether there is such a page.
    pub(super) fn refresh_failed_page(&mut self, cx: &mut Context<Self>) -> bool {
        let page = self.failed.as_ref().filter(|_| self.pending.is_none());
        let Some(path) = page.map(|failed| failed.path.clone()) else {
            return false;
        };
        self.open_again(path, cx);
        true
    }

    /// What the page shown waits for a phone to share: the top of one that shares no storage, or a
    /// folder on one that is locked. `None` with anything else on screen.
    fn waits_for_files(&self) -> Option<&Path> {
        if let Some(failed) = &self.failed {
            return failed.waits.then_some(failed.path.as_path());
        }
        let model = self.model.as_ref().filter(|m| m.complete)?;
        let top = model.entries.is_empty() && arke_core::site::lists_storages(&model.path);
        top.then_some(model.path.as_path())
    }

    /// Each frame: while the page drawn waits for a phone to share files, the phone is asked every
    /// [`AGAIN`] whether it does; no longer than that.
    pub(super) fn sync_phone_watch(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.waits_for_files().map(Path::to_path_buf) else {
            self.phone_watch = None;
            return;
        };
        if let Some(watch) = self.phone_watch.as_mut().filter(|w| w.page == page) {
            watch.drawn = true;
            return;
        }
        self.phone_watch = Some(PhoneWatch {
            _task: self.watch_phone(page.clone(), cx),
            page,
            drawn: true,
        });
    }

    fn watch_phone(&self, page: PathBuf, cx: &Context<Self>) -> Task<()> {
        let fs = Arc::clone(&self.services.fs);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(AGAIN).await;
                let drawn = this.update(cx, |this, cx| {
                    // Drawn again by this, a page still on screen says so.
                    cx.notify();
                    let watch = this.phone_watch.as_mut();
                    watch.is_some_and(|watch| std::mem::take(&mut watch.drawn))
                });
                match drawn {
                    Ok(true) => {}
                    Ok(false) => continue,
                    // The pane was closed.
                    Err(_) => return,
                }
                let (fs, path) = (Arc::clone(&fs), page.clone());
                let (tx, rx) = flume::bounded(1);
                spawn_thread("phone-again", move || {
                    let top = arke_core::site::lists_storages(&path);
                    let shares = fs
                        .read_dir(&path)
                        .is_ok_and(|mut items| !top || items.next().is_some());
                    let _ = tx.send(shares);
                });
                if !rx.recv_async().await.unwrap_or(false) {
                    continue;
                }
                let _ = this.update(cx, |this, cx| {
                    // Not when the pane shows something else by now, or opens it.
                    if this.pending.is_some() || this.waits_for_files() != Some(page.as_path()) {
                        return;
                    }
                    if this.failed.is_some() {
                        this.open_again(page.clone(), cx);
                    } else {
                        this.reload(cx);
                    }
                });
            }
        })
    }
}
