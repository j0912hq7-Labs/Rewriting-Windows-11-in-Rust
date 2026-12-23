#![cfg(windows)]

use gpui_kit::gpui::{AppContext, Context, IntoElement, Render, Window, WindowOptions, div};
use gpui_windows as _;
use std::sync::{Arc, Mutex};
use windows::Win32::{
    Foundation::E_FAIL,
    System::{
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Memory::{PAGE_EXECUTE_READWRITE, PAGE_PROTECTION_FLAGS, VirtualProtect},
    },
};
use windows::core::{s, w};

struct View;

impl Render for View {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Lets no Direct3D 11 device be made in this process, not even the software
/// one: its own copy of `D3D11CreateDevice` returns a failure from now on.
fn break_graphics() {
    // mov eax, E_FAIL; ret
    let mut code = vec![0xB8];
    code.extend(E_FAIL.0.to_le_bytes());
    code.push(0xC3);
    unsafe {
        let library = LoadLibraryW(w!("d3d11.dll")).unwrap();
        let create = GetProcAddress(library, s!("D3D11CreateDevice")).unwrap() as *mut u8;
        let mut before = PAGE_PROTECTION_FLAGS::default();
        VirtualProtect(
            create.cast(),
            code.len(),
            PAGE_EXECUTE_READWRITE,
            &mut before,
        )
        .unwrap();
        std::ptr::copy_nonoverlapping(code.as_ptr(), create, code.len());
        VirtualProtect(create.cast(), code.len(), before, &mut before).unwrap();
    }
}

// A separate test binary: no other test of the process loses its graphics.
#[test]
fn a_start_without_any_graphics_device_fails_with_an_error() {
    break_graphics();
    let failure = Arc::new(Mutex::new(None));
    let seen = failure.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = gpui_kit::open_window(
            WindowOptions {
                show: false,
                focus: false,
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| View),
        );
        cx.spawn(async move |cx| {
            *seen.lock().unwrap() = Some(opened.await.is_err());
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    // The program gets here and shows its emergency window
    // (`s2c_shim::emergency_window`); a panic would have ended it.
    assert_eq!(*failure.lock().unwrap(), Some(true));
}
