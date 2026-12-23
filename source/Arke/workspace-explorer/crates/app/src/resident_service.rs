//! The resident Arke: a launch handing its request over to it, the requests it answers, and
//! quitting with the last window when it shouldn't stay.

use std::time::Instant;

use gpui::App;

use crate::explorer::Services;
use crate::instance::{Request, SendOutcome};
use crate::open_request::{
    handle_open, handle_search, note_handed_over, note_open_by, select_items,
};
#[cfg(not(windows))]
use crate::settings;
use crate::{api, instance, update_quiet};

/// Quits when the last window closes, unless this process is the native Windows Desktop Shell
/// (`C:\Windows\explorer.exe` holding `Local\ExplorerIsShellMutex`).
pub(crate) fn quit_with_last_window(resident: bool, cx: &mut App) {
    cx.on_window_closed(move |cx, _| {
        #[cfg(windows)]
        let keep = resident && crate::s2c_shell::is_shell_owner();
        #[cfg(not(windows))]
        let keep = resident
            && settings::SettingsStore::global(cx)
                .read(cx)
                .settings
                .keep_running;
        if !keep && cx.windows().is_empty() {
            log::info!("last window closed, not desktop shell: quitting cleanly");
            update_quiet::quit(update_quiet::QuitReason::User, cx);
        }
    })
    .detach();
}

pub(crate) enum HandOff {
    /// Resident process opened the window; this process can exit
    Done,
    /// No resident process; this one becomes resident
    BecomeResident(instance::Listener),
    /// Resident process unresponsive (or we lost the race and can't connect); open a window here
    /// without residency
    Standalone,
}

pub(crate) fn hand_off(request: &Request) -> HandOff {
    for _ in 0..2 {
        match instance::send(request, instance::OPEN_TIMEOUT) {
            SendOutcome::Delivered => return HandOff::Done,
            SendOutcome::Failed => {
                log::warn!("resident process did not respond in time, running standalone");
                return HandOff::Standalone;
            }
            SendOutcome::NoServer => {
                if matches!(request, Request::Quit) {
                    return HandOff::Standalone;
                }
                if let Some(listener) = instance::listen() {
                    return HandOff::BecomeResident(listener);
                }
                // Two Arkes launched together and the other became resident first: retry the
                // handoff once.
            }
        }
    }
    HandOff::Standalone
}

/// What the shell's own file windows open when no window of ours came of `request` (S2C).
#[cfg(windows)]
fn for_fallback(request: &Request) -> Option<Request> {
    match request {
        Request::Open(open) => Some(Request::Open(open.clone())),
        Request::Select { folder, items } => Some(Request::Select {
            folder: folder.clone(),
            items: items.clone(),
        }),
        Request::Search(text) => Some(Request::Search(text.clone())),
        Request::Quit
        | Request::Api(_)
        | Request::Properties(_)
        | Request::FolderOptions { .. } => None,
    }
}

pub(crate) fn start_resident_service(
    cx: &mut App,
    listener: instance::Listener,
    services: Services,
    api_queue: flume::Sender<api::Action>,
) {
    let (tx, rx) = flume::unbounded::<(Request, Instant, flume::Sender<instance::Reply>)>();
    instance::serve(listener, move |request| {
        // `arke.exe --api`: answered here, from the snapshot, without waiting for the UI thread.
        if let Request::Api(json) = &request {
            return instance::Reply::Data(api::serve(
                json.as_bytes(),
                api::Target::LastUsed,
                &api_queue,
            ));
        }
        #[cfg(windows)]
        if !matches!(request, Request::Quit) && crate::s2c_shell::should_use_fallback_explorer() {
            return instance::Reply::Status(crate::s2c_shell::fallback_explorer::open_request(
                &request,
            ));
        }
        let received = Instant::now();
        // Full speed from now, not once the window is half made: the UI thread wakes and makes
        // it at the efficiency clocks otherwise (#933).
        if !matches!(request, Request::Quit) {
            crate::resident::leave();
        }
        let (ack_tx, ack_rx) = flume::bounded(1);
        if tx.send((request, received, ack_tx)).is_err() {
            return instance::Reply::Status(false);
        }
        // If the UI thread doesn't handle it in time, reply failure so the sender opens its own
        // window.
        ack_rx
            .recv_timeout(instance::SERVER_ACK_TIMEOUT)
            .unwrap_or(instance::Reply::Status(false))
    });
    cx.spawn(async move |cx| {
        while let Ok((request, received, ack)) = rx.recv_async().await {
            // The sender was told no and opened its own window: not a second one now.
            if ack.is_disconnected() && !matches!(request, Request::Quit) {
                log::warn!(
                    "request given up after {} ms",
                    received.elapsed().as_millis()
                );
                cx.update(crate::resident::enter_without_window);
                continue;
            }
            let quitting = matches!(request, Request::Quit);
            #[cfg(windows)]
            let fallback_copy = for_fallback(&request);
            #[cfg(target_os = "linux")]
            cx.update(crate::platform::sys::apply_activation_token);
            let mut handled = cx.update(|cx| match request {
                Request::Quit => {
                    #[cfg(windows)]
                    if crate::s2c_shell::is_shell_owner() && !crate::s2c_shell::is_quitting() {
                        log::info!(
                            "s2c-shell: ignoring external --quit while owning desktop shell"
                        );
                        return false;
                    }
                    update_quiet::quit(update_quiet::QuitReason::Other, cx);
                    true
                }
                Request::Select { folder, items } => {
                    note_open_by(
                        "shell window (Show in folder)",
                        &folder.display().to_string(),
                    );
                    select_items(cx, &services, &folder, &items)
                }
                Request::Properties(items) => {
                    note_open_by("shell window (Properties)", &items.len().to_string());
                    crate::open_request::show_properties(cx, &services, items)
                }
                Request::Open(open) => {
                    note_handed_over(&open);
                    handle_open(cx, &services, open, received)
                }
                Request::Search(text) => {
                    note_open_by("second arke.exe", "--search");
                    handle_search(cx, &services, text, received)
                }
                #[cfg(windows)]
                Request::FolderOptions { mask, values } => {
                    crate::settings::SettingsStore::global(cx)
                        .update(cx, |store, cx| store.apply_folder_options(mask, values, cx))
                }
                // Answered on the pipe thread.
                Request::Api(_) => false,
            });
            #[cfg(windows)]
            if !handled
                && crate::s2c_shell::should_use_fallback_explorer()
                && let Some(req) = fallback_copy
            {
                handled = crate::s2c_shell::fallback_explorer::open_request(&req);
            }
            let finishing = quitting && cx.update(|cx| crate::finish_first::waiting(cx));
            let _ = ack.send(if finishing {
                instance::Reply::Data(vec![instance::QUITS_LATER])
            } else {
                handled.into()
            });
            // No window came of it: back to sleep.
            if !quitting {
                cx.update(crate::resident::enter_without_window);
            }
        }
    })
    .detach();
}
