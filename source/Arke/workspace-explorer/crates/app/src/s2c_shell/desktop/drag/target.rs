//! The desktop as Windows sees it in a drag: its drop target.

use std::cell::OnceCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::{POINT, POINTL, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{
    MK_CONTROL, MK_RBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS,
};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};
use windows::core::{Ref, implement};

use super::super::super::ffi::{self, HWND};
use super::{Allowed, DropDecision, HOVER, Hover, Keys, Load, OUT, Out, QUESTIONS};
use crate::platform::DropEffect;

/// `winuser.h`, not with the others: Alt is held.
const MK_ALT: u32 = 0x20;

/// Lets programs drop files on the desktop. On its thread, with OLE.
pub(in super::super) fn listen(desktop: HWND) {
    let desktop = windows::Win32::Foundation::HWND(desktop);
    // SAFETY: a window of this thread. Windows keeps the target until it is taken back.
    if let Err(e) = unsafe { RegisterDragDrop(desktop, &drop_target()) } {
        log::warn!("s2c-desktop: nothing can be dropped on the desktop: {e}");
    }
}

pub(super) fn drop_target() -> IDropTarget {
    Desktop::default().into()
}

pub(in super::super) fn stop(desktop: HWND) {
    let desktop = windows::Win32::Foundation::HWND(desktop);
    // SAFETY: a window of this thread. One without a target is refused, which is no harm.
    let _ = unsafe { RevokeDragDrop(desktop) };
    HOVER.take();
    QUESTIONS.take();
    super::forget();
}

fn keys(state: MODIFIERKEYS_FLAGS) -> Keys {
    Keys {
        ctrl: state.contains(MK_CONTROL),
        shift: state.contains(MK_SHIFT),
        alt: state.0 & MK_ALT != 0,
    }
}

fn allowed(offered: DROPEFFECT) -> Allowed {
    Allowed {
        copy: offered.contains(DROPEFFECT_COPY),
        moves: offered.contains(DROPEFFECT_MOVE),
        links: offered.contains(DROPEFFECT_LINK),
    }
}

fn shown(decision: Option<DropDecision>) -> DROPEFFECT {
    match decision.and_then(|decision| decision.ole_effect) {
        Some(DropEffect::Copy) => DROPEFFECT_COPY,
        Some(DropEffect::Move) => DROPEFFECT_MOVE,
        Some(DropEffect::Link) => DROPEFFECT_LINK,
        None => DROPEFFECT_NONE,
    }
}

/// `at` on the screen, on the desktop.
fn on_desktop(at: POINTL) -> (i32, i32) {
    let at = ffi::POINT { x: at.x, y: at.y };
    super::on_desktop(super::super::desktop_hwnd(), at)
}

/// Whether the program says that it has files. Some don't name them before the button is let go.
fn has_files(data: &IDataObject) -> bool {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0.cast_unsigned(),
    };
    // SAFETY: a valid format for the call.
    unsafe { data.QueryGetData(&raw const format) == S_OK }
}

/// What a method of the target answers. A panic must not get out into Windows: it would end the
/// taskbar and Start along with the desktop.
fn answer(effect: *mut DROPEFFECT, ask: impl FnOnce(DROPEFFECT) -> DROPEFFECT) {
    // SAFETY: Windows hands in what the program allows, and reads the answer from there.
    let offered = unsafe { effect.as_ref() }.copied().unwrap_or_default();
    let answered = catch_unwind(AssertUnwindSafe(|| ask(offered))).unwrap_or_else(|_| {
        log::error!("s2c-desktop: panic in a drag over the desktop; recovered");
        DROPEFFECT_NONE
    });
    // SAFETY: as above.
    if let Some(effect) = unsafe { effect.as_mut() } {
        *effect = answered;
    }
}

#[derive(Default)]
#[implement(IDropTarget)]
struct Desktop {
    /// Shows the picture of what is dragged while it is over the desktop, as over any folder.
    picture: OnceCell<Option<IDropTargetHelper>>,
}

impl Desktop {
    fn picture(&self, show: impl FnOnce(&IDropTargetHelper) -> windows::core::Result<()>) {
        let helper = self.picture.get_or_init(|| {
            // SAFETY: COM is up on the desktop's thread.
            unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }
                .inspect_err(|e| log::warn!("s2c-desktop: drags have no picture: {e}"))
                .ok()
        });
        if let Some(helper) = helper {
            let _ = show(helper);
        }
    }
}

impl IDropTarget_Impl for Desktop_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let data = data.ok()?;
        answer(effect, |offered| {
            let effect = if OUT.get() != Out::No {
                // The desktop's own icons. Letting go here moves them about.
                DROPEFFECT_MOVE
            } else {
                let listed = gpui_windows::drop_paths(data);
                let promised = listed.is_none() && has_files(data);
                let load = Load::given(listed, promised, allowed(offered));
                HOVER.set(load.map(|load| Hover {
                    load,
                    right: state.contains(MK_RBUTTON),
                }));
                shown(super::hover(on_desktop(*at), keys(state)))
            };
            let pointer = POINT { x: at.x, y: at.y };
            let window = windows::Win32::Foundation::HWND(super::super::desktop_hwnd());
            // SAFETY: valid pointers and interfaces for the call.
            self.picture(|picture| unsafe {
                picture.DragEnter(window, data, &raw const pointer, effect)
            });
            effect
        });
        Ok(())
    }

    fn DragOver(
        &self,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        answer(effect, |_| {
            let effect = if OUT.get() != Out::No {
                DROPEFFECT_MOVE
            } else {
                shown(super::hover(on_desktop(*at), keys(state)))
            };
            let pointer = POINT { x: at.x, y: at.y };
            // SAFETY: a valid pointer for the call.
            self.picture(|picture| unsafe { picture.DragOver(&raw const pointer, effect) });
            effect
        });
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        let mut effect = DROPEFFECT_NONE;
        answer(&raw mut effect, |_| {
            HOVER.take();
            super::mark(None);
            super::forget();
            // SAFETY: a plain call.
            self.picture(|picture| unsafe { picture.DragLeave() });
            DROPEFFECT_NONE
        });
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let data = data.ok()?;
        answer(effect, |offered| {
            let pointer = POINT { x: at.x, y: at.y };
            // First, or the picture stays on the screen while the files are made.
            // SAFETY: valid pointers and interfaces for the call.
            self.picture(|picture| unsafe {
                picture.Drop(data, &raw const pointer, DROPEFFECT_COPY)
            });
            if OUT.get() != Out::No {
                OUT.set(Out::LetGo(on_desktop(*at)));
                return DROPEFFECT_NONE;
            }
            if super::dropped(data, on_desktop(*at), keys(state), allowed(offered)) {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            }
        });
        Ok(())
    }
}
