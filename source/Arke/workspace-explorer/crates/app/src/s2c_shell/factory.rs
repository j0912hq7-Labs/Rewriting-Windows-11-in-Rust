//! Native `/factory,{CLSID}` COM host for Control Panel (`control.exe`),
//! Network Connections (`ncpa.cpl`), Fonts, Printers, and `ExplorerFrame.dll` virtual folders.
//!
//! Matches the exact reverse-engineered 3-call sequence from `explorer.exe` `0xe1008..0xe1059`:
//! 1. `CoCreateInstance(CLSID_ExplorerHostCreator {ab0b37ec-...}, NULL, CLSCTX_INPROC_SERVER, IID_IExplorerHostCreator {c4de032a-...}, &creator)`
//! 2. `creator->CreateHost(&factory_clsid)` (vtable slot 3, offset +0x18)
//! 3. `creator->RunMessageLoop()`           (vtable slot 4, offset +0x20)

#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::c_void;
use std::ops::Range;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
    CoUninitialize,
};
use windows::core::{GUID, HRESULT};

/// `CLSID_ExplorerHostCreator` (`ExplorerFrame.dll`)
const CLSID_EXPLORER_HOST_CREATOR: GUID = GUID::from_u128(0xab0b_37ec_56f6_4a0e_a8fd_7a8b_f7c2_da96);

/// `IID_IExplorerHostCreator` (`ExplorerFrame.dll`, verified from `explorer.exe` `0xe1012`)
const IID_IEXPLORER_HOST_CREATOR: GUID = GUID::from_u128(0xc4de_032a_d902_450a_bc43_d9df_6d0f_d48c);

/// `CLSID_ControlPanelProcessExplorerHost` (`{5BD95610-9434-43C2-886C-57852CC8A120}`)
const CLSID_CONTROL_PANEL_HOST: GUID = GUID::from_u128(0x5bd9_5610_9434_43c2_886c_5785_2cc8_a120);

/// Sets Windows' internal Explorer server mode (`Windows.Storage.dll!SetExplorerServerMode` /
/// `shell32.dll` ordinal 899):
/// - `3` = Desktop Shell (`EXPLORER_MODE_SHELL`)
/// - `4` = Generic `/factory,{CLSID}` host (`EXPLORER_MODE_FACTORY`)
/// - `6` = Control Panel `/factory,{5BD95610-...}` host (`EXPLORER_MODE_CONTROLPANEL`)
/// Without this call, `ExplorerFrame.dll` refuses to create `CabinetWClass` windows!
pub fn set_explorer_server_mode(mode: u32) {
    type SetModeFn = unsafe extern "system" fn(u32) -> i32;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0800;
    let ws = super::ffi::wide("Windows.Storage.dll");
    let h_ws = unsafe { super::ffi::LoadLibraryExW(ws.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if !h_ws.is_null() {
        let p = unsafe { super::ffi::GetProcAddress(h_ws, c"SetExplorerServerMode".as_ptr()) };
        if !p.is_null() {
            let f: SetModeFn = unsafe { std::mem::transmute(p) };
            let _ = unsafe { f(mode) };
            return;
        }
    }
    let sh = super::ffi::wide("shell32.dll");
    let h_sh = unsafe { super::ffi::LoadLibraryExW(sh.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if !h_sh.is_null() {
        let p = unsafe { super::ffi::GetProcAddress(h_sh, 899usize as *const i8) };
        if !p.is_null() {
            let f: SetModeFn = unsafe { std::mem::transmute(p) };
            let _ = unsafe { f(mode) };
        }
    }
}

#[repr(C)]
struct IExplorerHostCreatorVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    create_host: unsafe extern "system" fn(*mut c_void, *const GUID) -> HRESULT,
    run_message_loop: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

#[repr(C)]
struct IExplorerHostCreator {
    vtbl: *const IExplorerHostCreatorVtbl,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoCreateInstance(
        rclsid: *const GUID,
        outer: *mut c_void,
        ctx: u32,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT;
}

/// Parses `/factory,{CLSID}` (case-insensitive) from process arguments.
pub fn parse_factory_clsid(args: &[String]) -> Option<GUID> {
    for (i, arg) in args.iter().enumerate().skip(1) {
        let low = arg.to_ascii_lowercase();
        if let Some(rest) = low.strip_prefix("/factory,") {
            return parse_guid_str(rest.trim());
        }
        if low == "/factory"
            && let Some(next) = args.get(i + 1)
        {
            return parse_guid_str(next.trim().trim_start_matches(','));
        }
    }
    None
}

pub fn parse_guid_str(s: &str) -> Option<GUID> {
    let clean = s.trim().trim_start_matches('{').trim_end_matches('}');
    let parts: Vec<&str> = clean.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let d1 = u32::from_str_radix(parts[0], 16).ok()?;
    let d2 = u16::from_str_radix(parts[1], 16).ok()?;
    let d3 = u16::from_str_radix(parts[2], 16).ok()?;
    if parts[3].len() != 4 || parts[4].len() != 12 {
        return None;
    }
    let mut d4 = [0u8; 8];
    d4[0] = u8::from_str_radix(&parts[3][0..2], 16).ok()?;
    d4[1] = u8::from_str_radix(&parts[3][2..4], 16).ok()?;
    for j in 0..6 {
        d4[2 + j] = u8::from_str_radix(&parts[4][j * 2..j * 2 + 2], 16).ok()?;
    }
    Some(GUID::from_values(d1, d2, d3, d4))
}

#[link(name = "user32")]
unsafe extern "system" {
    fn PostThreadMessageW(id_thread: u32, msg: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

const WM_QUIT: u32 = 0x0012;
const FACTORY_IDLE_POLL_MS: u64 = 250;
const FACTORY_EMPTY_TICKS_BEFORE_EXIT: u32 = 8; // 8 * 250ms = 2.0s after last visible window closes
const FACTORY_STARTUP_NO_WINDOW_TICKS: u32 = 60; // 60 * 250ms = 15.0s orphan COM timeout if no window ever opens

#[derive(Default)]
struct FactoryExitTracker {
    seen_visible_window: bool,
    empty_ticks: u32,
    startup_no_window_ticks: u32,
}

impl FactoryExitTracker {
    /// Advances one poll tick with the number of currently visible non-empty top-level windows
    /// owned by this `/factory` process. Returns `true` when the host should shut down cleanly.
    fn observe(&mut self, visible_windows: usize) -> bool {
        if visible_windows > 0 {
            self.seen_visible_window = true;
            self.empty_ticks = 0;
            self.startup_no_window_ticks = 0;
            false
        } else if self.seen_visible_window {
            self.empty_ticks = self.empty_ticks.saturating_add(1);
            self.empty_ticks >= FACTORY_EMPTY_TICKS_BEFORE_EXIT
        } else {
            self.startup_no_window_ticks = self.startup_no_window_ticks.saturating_add(1);
            self.startup_no_window_ticks >= FACTORY_STARTUP_NO_WINDOW_TICKS
        }
    }
}

fn count_visible_top_windows_for_pid(target_pid: u32) -> usize {
    struct Ctx {
        target_pid: u32,
        count: usize,
    }
    unsafe extern "system" fn cb(hwnd: super::ffi::HWND, lparam: super::ffi::LPARAM) -> i32 {
        let ctx = unsafe { &mut *(lparam as *mut Ctx) };
        let mut pid = 0u32;
        unsafe { super::ffi::GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == ctx.target_pid && unsafe { super::ffi::IsWindowVisible(hwnd) } != 0 {
            let mut rc = super::ffi::RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if unsafe { super::ffi::GetWindowRect(hwnd, &mut rc) } != 0
                && rc.right > rc.left
                && rc.bottom > rc.top
            {
                ctx.count += 1;
            }
        }
        1
    }
    let mut ctx = Ctx { target_pid, count: 0 };
    unsafe { super::ffi::EnumWindows(cb, (&mut ctx as *mut Ctx) as super::ffi::LPARAM) };
    ctx.count
}

fn spawn_factory_idle_reaper(main_tid: u32, my_pid: u32, loop_exited: Arc<AtomicBool>) {
    let _ = std::thread::Builder::new()
        .name("s2c-factory-reaper".to_owned())
        .spawn(move || {
            let mut tracker = FactoryExitTracker::default();
            while !loop_exited.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(FACTORY_IDLE_POLL_MS));
                if loop_exited.load(Ordering::Acquire) {
                    return;
                }
                let visible = count_visible_top_windows_for_pid(my_pid);
                if tracker.observe(visible) {
                    // Request graceful COM/message-loop exit first so CoUninitialize runs.
                    unsafe {
                        let _ = PostThreadMessageW(main_tid, WM_QUIT, 0, 0);
                    }
                    // Give ExplorerFrame.dll up to 1.5s to tear down cleanly.
                    for _ in 0..15 {
                        std::thread::sleep(Duration::from_millis(100));
                        if loop_exited.load(Ordering::Acquire) {
                            return;
                        }
                    }
                    // Re-check before terminating in case the user reopened Control Panel during teardown.
                    if count_visible_top_windows_for_pid(my_pid) == 0
                        && !loop_exited.load(Ordering::Acquire)
                    {
                        std::process::exit(0);
                    }
                    tracker.empty_ticks = 0;
                }
            }
        });
}

/// Resource ID `217` (`0xD9`) in `appwiz.cpl`: `"查看已安装的更新"` / `"View installed updates"`.
/// Verified by disassembly of Windows 11 `appwiz.cpl` (`0x1800162cc`): referenced exclusively when
/// building the Programs and Features left-pane link (`AddTaskLink`), whereas `188` (`0xBC`) is
/// `"启用或关闭 Windows 功能"` (`OptionalFeatures.exe`).
const APPWIZ_INSTALLED_UPDATES_STR_ID: u32 = 217;

static APPWIZ_HMODULE: AtomicUsize = AtomicUsize::new(0);
static ORIG_LOAD_STRING_W: AtomicUsize = AtomicUsize::new(0);

type LoadStringWFn = unsafe extern "system" fn(*mut c_void, u32, *mut u16, i32) -> i32;

/// Pure decision predicate for our in-process `appwiz.cpl` `LoadStringW` filter.
/// Suppresses ONLY string ID `217` (`"查看已安装的更新"` / `"View installed updates"`)
/// when loaded from `appwiz.cpl`, keeping `"启用或关闭 Windows 功能"` (`188`) and all
/// other strings 100% untouched across every UI language.
pub(crate) fn should_suppress_appwiz_string(
    hinst: usize,
    uid: u32,
    appwiz_hinst: usize,
) -> bool {
    appwiz_hinst != 0 && hinst == appwiz_hinst && uid == APPWIZ_INSTALLED_UPDATES_STR_ID
}

unsafe extern "system" fn appwiz_load_string_w_filter(
    hinst: *mut c_void,
    uid: u32,
    buf: *mut u16,
    cch: i32,
) -> i32 {
    if should_suppress_appwiz_string(
        hinst as usize,
        uid,
        APPWIZ_HMODULE.load(Ordering::Acquire),
    ) {
        return 0;
    }
    let orig = ORIG_LOAD_STRING_W.load(Ordering::Acquire);
    if orig != 0 {
        let f: LoadStringWFn = unsafe { std::mem::transmute(orig) };
        unsafe { f(hinst, uid, buf, cch) }
    } else {
        0
    }
}

/// Checks whether Windows policy requests hiding Installed Updates (`NoInstalledUpdates != 0`
/// under HKLM or HKCU `Policies\Programs`).
fn is_installed_updates_hidden_by_policy() -> bool {
    const SUB: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Programs";
    super::ffi::reg_read_dword(super::ffi::HKEY_LOCAL_MACHINE, SUB, "NoInstalledUpdates")
        .unwrap_or(0)
        != 0
        || super::ffi::reg_read_dword(super::ffi::HKEY_CURRENT_USER, SUB, "NoInstalledUpdates")
            .unwrap_or(0)
            != 0
}

/// Locates the RVA of the IAT slot for `target_func` inside a mapped 64-bit PE image slice
/// (standard PE Import Directory walk; zero hardcoded module RVAs or binary offsets).
fn find_pe64_iat_slot_rva(image: &[u8], target_func: &[u8]) -> Option<usize> {
    let rd_u16 = |off: usize| -> Option<u16> {
        Some(u16::from_le_bytes(image.get(off..off + 2)?.try_into().ok()?))
    };
    let rd_u32 = |off: usize| -> Option<u32> {
        Some(u32::from_le_bytes(image.get(off..off + 4)?.try_into().ok()?))
    };
    let rd_u64 = |off: usize| -> Option<u64> {
        Some(u64::from_le_bytes(image.get(off..off + 8)?.try_into().ok()?))
    };

    if rd_u16(0)? != 0x5A4D {
        return None;
    }
    let pe_off = rd_u32(0x3C)? as usize;
    if rd_u32(pe_off)? != 0x0000_4550 {
        return None;
    }
    let opt_off = pe_off + 24;
    if rd_u16(opt_off)? != 0x020B {
        return None; // PE32+ (x64) only
    }
    // Import Directory entry is DataDirectory[1] at optional_header + 112 + 8 = +120
    let import_rva = rd_u32(opt_off + 120)? as usize;
    if import_rva == 0 {
        return None;
    }

    let mut desc_off = import_rva;
    for _ in 0..256 {
        let orig_first_thunk = rd_u32(desc_off)? as usize;
        let name_rva = rd_u32(desc_off + 12)? as usize;
        let first_thunk = rd_u32(desc_off + 16)? as usize;
        if orig_first_thunk == 0 && name_rva == 0 && first_thunk == 0 {
            break;
        }
        let lookup_rva = if orig_first_thunk != 0 {
            orig_first_thunk
        } else {
            first_thunk
        };
        if lookup_rva != 0 && first_thunk != 0 {
            let mut idx = 0usize;
            while idx < 2048 {
                let entry = rd_u64(lookup_rva + idx * 8)?;
                if entry == 0 {
                    break;
                }
                if (entry & (1u64 << 63)) == 0 {
                    let name_start = (entry as usize) + 2;
                    let tail = image.get(name_start..)?;
                    let nul = tail.iter().position(|&b| b == 0)?;
                    if &tail[..nul] == target_func {
                        let slot = first_thunk + idx * 8;
                        return image.get(slot..slot + 8).map(|_| slot);
                    }
                }
                idx += 1;
            }
        }
        desc_off += 20;
    }
    None
}

/// The whole image of a loaded module, or `None` when `module_base` isn't one.
///
/// # Safety
/// `module_base` is null or the start of a module that the loader has mapped and that stays
/// loaded while the slice is in use.
unsafe fn mapped_image<'a>(module_base: *mut c_void) -> Option<&'a [u8]> {
    if module_base.is_null() {
        return None;
    }
    let base = module_base as *const u8;
    // SAFETY: here and below: a mapped module starts with its headers, which hold these fields,
    // and the loader has mapped `SizeOfImage` bytes.
    let dos_magic = unsafe { u16::from_le_bytes([*base, *base.add(1)]) };
    if dos_magic != 0x5A4D {
        return None;
    }
    let pe_off = unsafe { *(base.add(0x3C).cast::<u32>()) } as usize;
    if pe_off == 0 || pe_off > 0x1000 {
        return None;
    }
    let size_of_image = unsafe { *(base.add(pe_off + 24 + 56).cast::<u32>()) } as usize;
    if !(0x1000..=64 * 1024 * 1024).contains(&size_of_image) {
        return None;
    }
    Some(unsafe { std::slice::from_raw_parts(base, size_of_image) })
}

/// Points a loaded module's import `import` at `hook`, in this process only (zero disk patching,
/// zero global hooks). The address it held goes into `original` before the slot changes, because
/// another thread may call the import at any moment. The import table is read-only memory: its
/// page is writable for the write alone. The modules this is used on call the import through the
/// slot (`call [slot]`), where Control Flow Guard checks nothing. Allocates nothing, so it can run
/// under the loader lock. `false` when the module doesn't import it or the page stays read-only.
///
/// # Safety
/// `module_base` is null or a loaded module that stays loaded, and `hook` is a function with the
/// signature of that import which stays valid for as long.
unsafe fn redirect_import(
    module_base: *mut c_void,
    import: &[u8],
    hook: usize,
    original: &AtomicUsize,
) -> bool {
    let Some(slot_rva) =
        (unsafe { mapped_image(module_base) }).and_then(|img| find_pe64_iat_slot_rva(img, import))
    else {
        return false;
    };
    // SAFETY: the slot lies inside the image, as `find_pe64_iat_slot_rva` checked, and import
    // tables are aligned. Its page is writable while it is written, and gets its protection back.
    let slot_ptr = unsafe { module_base.cast::<u8>().add(slot_rva).cast::<usize>() };
    let cur = unsafe { *slot_ptr };
    if cur == 0 || cur == hook {
        return cur == hook;
    }
    const PAGE_READWRITE: u32 = 0x04;
    let mut old_prot = 0u32;
    if unsafe {
        super::ffi::VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            PAGE_READWRITE,
            &mut old_prot,
        )
    } == 0
    {
        return false;
    }
    original.store(cur, Ordering::Release);
    unsafe {
        std::ptr::write_volatile(slot_ptr, hook);
        let mut dummy = 0u32;
        let _ = super::ffi::VirtualProtect(
            slot_ptr.cast(),
            std::mem::size_of::<usize>(),
            old_prot,
            &mut dummy,
        );
    }
    true
}

/// Applies our in-process `LoadStringW` IAT filter to the loaded `appwiz.cpl` module inside
/// this `/factory,{5BD95610-...}` Control Panel host process (zero disk patching, zero global hooks).
unsafe fn patch_appwiz_load_string_iat(module_base: *mut c_void) {
    if module_base.is_null() {
        return;
    }
    APPWIZ_HMODULE.store(module_base as usize, Ordering::Release);
    let hook = appwiz_load_string_w_filter as *const () as usize;
    let _ = unsafe { redirect_import(module_base, b"LoadStringW", hook, &ORIG_LOAD_STRING_W) };
}

/// The classic System page ("View basic information about your computer"), as `ExplorerFrame.dll`
/// writes its name for the comparison below.
const SYSTEM_PAGE: &[u8] = b"::{BB06C0E4-D293-4F75-8A90-CB05B6477EEE}";

/// Where `ExplorerFrame.dll` is loaded, its size, and the `CompareStringOrdinal` it imports.
static EXPLORER_FRAME: AtomicUsize = AtomicUsize::new(0);
static EXPLORER_FRAME_SIZE: AtomicUsize = AtomicUsize::new(0);
static ORIG_COMPARE_STRING_ORDINAL: AtomicUsize = AtomicUsize::new(0);

type CompareStringOrdinalFn =
    unsafe extern "system" fn(*const u16, i32, *const u16, i32, i32) -> i32;

/// Whether `text` is the System page's name where `ExplorerFrame.dll` itself (mapped at `frame`)
/// holds it. Only its own redirects compare with that one: a name from an address bar, a shortcut
/// or another program is never inside the module.
///
/// # Safety
/// `text` is readable for `len` characters, or up to its NUL when `len` is -1.
unsafe fn is_frames_system_page(text: *const u16, len: i32, frame: &Range<usize>) -> bool {
    if !frame.contains(&(text as usize))
        || (len != -1 && usize::try_from(len) != Ok(SYSTEM_PAGE.len()))
    {
        return false;
    }
    // Stops at the first difference, which a NUL is too: nothing past the string is read.
    let same = SYSTEM_PAGE.iter().enumerate().all(|(ix, wanted)| {
        u8::try_from(unsafe { *text.add(ix) }).is_ok_and(|unit| unit.eq_ignore_ascii_case(wanted))
    });
    same && (len != -1 || unsafe { *text.add(SYSTEM_PAGE.len()) } == 0)
}

/// `CompareStringOrdinal` as `ExplorerFrame.dll` sees it: the system's answer, except that no
/// folder equals the module's own name of the System page.
///
/// # Safety
/// As for `CompareStringOrdinal`, which gets the same arguments.
unsafe extern "system" fn explorer_frame_compare_filter(
    left: *const u16,
    left_len: i32,
    right: *const u16,
    right_len: i32,
    ignore_case: i32,
) -> i32 {
    const CSTR_EQUAL: i32 = 2;
    const CSTR_GREATER_THAN: i32 = 3;
    let orig = ORIG_COMPARE_STRING_ORDINAL.load(Ordering::Acquire);
    if orig == 0 {
        return 0;
    }
    // SAFETY: what the import table held is the address of this very function.
    let compare: CompareStringOrdinalFn = unsafe { std::mem::transmute(orig) };
    let result = unsafe { compare(left, left_len, right, right_len, ignore_case) };
    let base = EXPLORER_FRAME.load(Ordering::Acquire);
    let frame = base..base + EXPLORER_FRAME_SIZE.load(Ordering::Acquire);
    // "Equal" means the system has read both strings, as far as their lengths go.
    if result == CSTR_EQUAL && unsafe { is_frames_system_page(right, right_len, &frame) } {
        CSTR_GREATER_THAN
    } else {
        result
    }
}

/// Lets the classic System page open in this Control Panel host. `ExplorerFrame.dll` compares the
/// folder of every navigation with a short list of names and sends those to the Settings app; the
/// System page (`::{BB06C0E4-...}`) goes to `ms-settings:about` that way, although the page itself
/// (`systemcpl.dll`) is complete. Its two comparisons (29716: `0x18010f770` in the open window,
/// `0x1801ba1ba` for a new one) are the only uses of the name, so with those answered "different"
/// the navigation goes on as for any other page. The other names on the list and Settings' own
/// About page are untouched.
///
/// Called before the host creator exists. It loads `ExplorerFrame.dll` itself and never frees it,
/// so it doesn't matter when COM would load the module, and nothing has navigated yet.
fn keep_system_page_in_control_panel() -> Result<(), &'static str> {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0800;
    let name = super::ffi::wide("ExplorerFrame.dll");
    // SAFETY: a NUL-terminated name. The module is never freed, so its image and the import
    // redirected below stay valid; the filter has the signature of that import.
    let module = unsafe {
        super::ffi::LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)
    };
    let size = unsafe { mapped_image(module) }
        .ok_or("ExplorerFrame.dll could not be loaded")?
        .len();
    EXPLORER_FRAME_SIZE.store(size, Ordering::Release);
    EXPLORER_FRAME.store(module as usize, Ordering::Release);
    let hook = explorer_frame_compare_filter as *const () as usize;
    let redirected = unsafe {
        redirect_import(
            module,
            b"CompareStringOrdinal",
            hook,
            &ORIG_COMPARE_STRING_ORDINAL,
        )
    };
    redirected
        .then_some(())
        .ok_or("ExplorerFrame.dll doesn't import CompareStringOrdinal as expected")
}

#[repr(C)]
struct UNICODE_STRING {
    length: u16,
    maximum_length: u16,
    buffer: *const u16,
}

#[repr(C)]
struct LDR_DLL_LOADED_NOTIFICATION_DATA {
    flags: u32,
    full_dll_name: *const UNICODE_STRING,
    base_dll_name: *const UNICODE_STRING,
    dll_base: *mut c_void,
    size_of_image: u32,
}

/// Zero-allocation UTF-16 ASCII case-insensitive equality check (safe under the OS Loader Lock).
pub(crate) fn utf16_eq_ascii_ignore_case(slice: &[u16], expected: &[u8]) -> bool {
    if slice.len() != expected.len() {
        return false;
    }
    slice.iter().zip(expected.iter()).all(|(&w, &b)| {
        w <= 0x7F && (w as u8).eq_ignore_ascii_case(&b)
    })
}

unsafe extern "system" fn appwiz_dll_notify_cb(
    reason: u32,
    data: *const LDR_DLL_LOADED_NOTIFICATION_DATA,
    _ctx: *mut c_void,
) {
    const LDR_DLL_NOTIFICATION_REASON_LOADED: u32 = 1;
    if reason != LDR_DLL_NOTIFICATION_REASON_LOADED || data.is_null() {
        return;
    }
    let d = unsafe { &*data };
    if d.base_dll_name.is_null() || d.dll_base.is_null() {
        return;
    }
    let us = unsafe { &*d.base_dll_name };
    if us.buffer.is_null() || us.length == 0 {
        return;
    }
    let name_slice = unsafe { std::slice::from_raw_parts(us.buffer, (us.length / 2) as usize) };
    if utf16_eq_ascii_ignore_case(name_slice, b"appwiz.cpl") {
        unsafe { patch_appwiz_load_string_iat(d.dll_base) };
    }
}

/// Registers an in-process `LdrRegisterDllNotification` listener so when `appwiz.cpl` loads
/// into our `/factory` Control Panel host and `NoInstalledUpdates=1`, the hardcoded
/// `"查看已安装的更新"` task link is cleanly omitted while `"启用或关闭 Windows 功能"` stays intact.
fn install_control_panel_appwiz_update_hider() {
    if !is_installed_updates_hidden_by_policy() {
        return;
    }
    type LdrRegisterFn = unsafe extern "system" fn(
        u32,
        unsafe extern "system" fn(u32, *const LDR_DLL_LOADED_NOTIFICATION_DATA, *mut c_void),
        *mut c_void,
        *mut *mut c_void,
    ) -> i32;
    let ntdll = super::ffi::wide("ntdll.dll");
    let h_nt = unsafe { super::ffi::GetModuleHandleW(ntdll.as_ptr()) };
    if !h_nt.is_null() {
        let p = unsafe { super::ffi::GetProcAddress(h_nt, c"LdrRegisterDllNotification".as_ptr()) };
        if !p.is_null() {
            let f: LdrRegisterFn = unsafe { std::mem::transmute(p) };
            let mut cookie: *mut c_void = null_mut();
            let _ = unsafe { f(0, appwiz_dll_notify_cb, null_mut(), &mut cookie) };
        }
    }
    let aw = super::ffi::wide("appwiz.cpl");
    let h_aw = unsafe { super::ffi::GetModuleHandleW(aw.as_ptr()) };
    if !h_aw.is_null() {
        unsafe { patch_appwiz_load_string_iat(h_aw) };
    }
}

/// Hosts an `ExplorerFrame.dll` ExplorerHost factory (Control Panel, `ncpa.cpl`, Fonts, Printers).
pub fn run_factory_host(clsid: &GUID) -> std::process::ExitCode {
    let is_cp = *clsid == CLSID_CONTROL_PANEL_HOST;
    let mode = if is_cp { 6 } else { 4 };
    set_explorer_server_mode(mode);
    // Guard every /factory ExplorerHost (Control Panel or secondary host) against appwiz.cpl
    // showing the "View installed updates" link when NoInstalledUpdates=1.
    install_control_panel_appwiz_update_hider();
    // The product without Windows' own Control Panel pages keeps Windows' redirect.
    if !super::uses_rust_management()
        && let Err(why) = keep_system_page_in_control_panel()
    {
        // This host writes no log otherwise.
        crate::crashlog::init();
        log::warn!("s2c-shell: the classic System page opens in Settings: {why}");
        crate::crashlog::flush(Duration::from_millis(200));
    }
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let mut raw: *mut c_void = null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_EXPLORER_HOST_CREATOR,
            null_mut(),
            CLSCTX_INPROC_SERVER.0,
            &IID_IEXPLORER_HOST_CREATOR,
            &mut raw,
        )
    };
    let ok = if hr.is_ok() && !raw.is_null() {
        let obj = raw.cast::<IExplorerHostCreator>();
        let vtbl = unsafe { &*(*obj).vtbl };
        let hr_create = unsafe { (vtbl.create_host)(raw, clsid) };
        let hr_run = if hr_create.is_ok() {
            let loop_exited = Arc::new(AtomicBool::new(false));
            let main_tid = unsafe { GetCurrentThreadId() };
            let my_pid = unsafe { super::ffi::GetCurrentProcessId() };
            spawn_factory_idle_reaper(main_tid, my_pid, Arc::clone(&loop_exited));
            let r = unsafe { (vtbl.run_message_loop)(raw) };
            loop_exited.store(true, Ordering::Release);
            r
        } else {
            hr_create
        };
        unsafe {
            let _ = (vtbl.release)(raw);
        }
        hr_run.is_ok()
    } else {
        false
    };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    if ok {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_control_panel_factory_clsid() {
        let args = vec![
            "explorer.exe".to_owned(),
            "/factory,{5BD95610-9434-43C2-886C-57852CC8A120}".to_owned(),
            "-Embedding".to_owned(),
        ];
        let g = parse_factory_clsid(&args).expect("should parse CLSID");
        assert_eq!(g, GUID::from_u128(0x5BD9_5610_9434_43C2_886C_5785_2CC8_A120));
    }

    #[test]
    fn tracker_waits_startup_grace_then_reaps_orphan_factory() {
        let mut t = FactoryExitTracker::default();
        for _ in 0..(FACTORY_STARTUP_NO_WINDOW_TICKS - 1) {
            assert!(!t.observe(0));
        }
        assert!(t.observe(0), "orphan factory host must exit cleanly after startup grace");
    }

    #[test]
    fn tracker_resets_when_window_reopens_and_exits_after_idle_grace() {
        let mut t = FactoryExitTracker::default();
        assert!(!t.observe(1));
        for _ in 0..(FACTORY_EMPTY_TICKS_BEFORE_EXIT - 1) {
            assert!(!t.observe(0));
        }
        // Reopening before grace expires resets idle timer
        assert!(!t.observe(1));
        for _ in 0..(FACTORY_EMPTY_TICKS_BEFORE_EXIT - 1) {
            assert!(!t.observe(0));
        }
        // Reaching grace threshold triggers clean shutdown
        assert!(t.observe(0));
    }

    #[test]
    fn appwiz_load_string_filter_suppresses_only_installed_updates_link_217() {
        let appwiz_base = 0x1800_0000usize;
        let other_base = 0x7FF0_0000usize;
        assert!(
            should_suppress_appwiz_string(appwiz_base, 217, appwiz_base),
            "StrID 217 ('View installed updates') in appwiz.cpl must be suppressed"
        );
        assert!(
            !should_suppress_appwiz_string(appwiz_base, 188, appwiz_base),
            "StrID 188 ('Turn Windows features on or off') must remain visible"
        );
        assert!(
            !should_suppress_appwiz_string(appwiz_base, 158, appwiz_base),
            "StrID 158 ('Uninstall a program') must remain visible"
        );
        assert!(
            !should_suppress_appwiz_string(other_base, 217, appwiz_base),
            "StrID 217 in any other module must not be suppressed"
        );
        assert!(!should_suppress_appwiz_string(appwiz_base, 217, 0));
    }

    #[test]
    fn pe64_iat_locator_finds_loadstringw_in_system_appwiz_cpl() {
        let path = super::super::ffi::wide(r"C:\Windows\System32\appwiz.cpl");
        // DONT_RESOLVE_DLL_REFERENCES (0x01) maps virtual image sections without running DllMain.
        let hmod = unsafe { super::super::ffi::LoadLibraryExW(path.as_ptr(), null_mut(), 0x0000_0001) };
        assert!(!hmod.is_null(), "system appwiz.cpl should load as data image");
        let base = hmod as *const u8;
        let pe_off = unsafe { *(base.add(0x3C).cast::<u32>()) } as usize;
        let size_of_image = unsafe { *(base.add(pe_off + 24 + 56).cast::<u32>()) } as usize;
        let img = unsafe { std::slice::from_raw_parts(base, size_of_image) };
        let rva = find_pe64_iat_slot_rva(img, b"LoadStringW");
        let missing = find_pe64_iat_slot_rva(img, b"NonExistentSymbolXYZ");
        unsafe {
            let _ = super::super::ffi::FreeLibrary(hmod);
        }
        assert!(
            rva.is_some_and(|v| v > 0x1000 && v < size_of_image),
            "must find LoadStringW IAT slot in real Windows appwiz.cpl, got {rva:?}"
        );
        assert_eq!(missing, None);
    }

    #[test]
    fn loader_lock_utf16_dll_name_match_is_case_insensitive_and_exact() {
        let upper: Vec<u16> = "APPWIZ.CPL".encode_utf16().collect();
        let mixed: Vec<u16> = "AppWiz.cpl".encode_utf16().collect();
        let other: Vec<u16> = "shell32.dll".encode_utf16().collect();
        let non_ascii: Vec<u16> = "appwiz.cp\u{4E2D}".encode_utf16().collect();
        assert!(utf16_eq_ascii_ignore_case(&upper, b"appwiz.cpl"));
        assert!(utf16_eq_ascii_ignore_case(&mixed, b"appwiz.cpl"));
        assert!(!utf16_eq_ascii_ignore_case(&other, b"appwiz.cpl"));
        assert!(!utf16_eq_ascii_ignore_case(&non_ascii, b"appwiz.cpl"));
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CompareStringOrdinal(
            left: *const u16,
            left_len: i32,
            right: *const u16,
            right_len: i32,
            ignore_case: i32,
        ) -> i32;
    }

    const FONTS_PAGE: &str = "::{BD84B380-8CA2-1069-AB1D-08000948F534}";

    #[test]
    fn a_navigation_to_the_system_page_matches_no_redirect() {
        const LESS: i32 = 1;
        const EQUAL: i32 = 2;
        let wide = super::super::ffi::wide;
        let system = std::str::from_utf8(SYSTEM_PAGE).expect("ASCII");
        // Stands in for the module: its own names of the System page and the Fonts page.
        let mut frame = wide(system);
        let fonts_at = frame.len();
        frame.extend(wide(FONTS_PAGE));
        // Only this test uses the filter's own state.
        EXPLORER_FRAME.store(frame.as_ptr() as usize, Ordering::Release);
        EXPLORER_FRAME_SIZE.store(size_of_val(frame.as_slice()), Ordering::Release);
        ORIG_COMPARE_STRING_ORDINAL.store(
            CompareStringOrdinal as *const () as usize,
            Ordering::Release,
        );
        let compare = |left: &str, right: *const u16, right_len: i32| {
            let left = wide(left);
            unsafe { explorer_frame_compare_filter(left.as_ptr(), -1, right, right_len, 1) }
        };
        let own_system = frame.as_ptr();
        let own_fonts = frame[fonts_at..].as_ptr();

        let different = compare(system, own_system, -1);
        assert!(
            different != EQUAL && different != 0,
            "a success, and not equal"
        );
        assert_ne!(compare(&system.to_lowercase(), own_system, -1), EQUAL);
        let len = i32::try_from(SYSTEM_PAGE.len()).expect("short");
        assert_ne!(compare(system, own_system, len), EQUAL);

        // Everything else is the system's own answer.
        assert_eq!(
            compare(FONTS_PAGE, own_fonts, -1),
            EQUAL,
            "Fonts still goes to Settings"
        );
        assert_eq!(compare("::{00000000}", own_system, -1), LESS);
        assert_eq!(
            compare("::{BB", own_system, 5),
            EQUAL,
            "only the start of the name"
        );
        let elsewhere = wide(system);
        assert_eq!(
            compare(system, elsewhere.as_ptr(), -1),
            EQUAL,
            "two names from outside the module"
        );
        assert_eq!(
            compare(system, std::ptr::null(), -1),
            0,
            "an error stays one"
        );
    }

    /// The file whose redirect the filter is for: this Windows' own, or another build's named in
    /// `S2C_QA_EXPLORER_FRAME`. A copy, because this process may use the system's.
    #[test]
    fn explorer_frame_reaches_the_comparison_through_its_import_table() {
        use windows::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
        let source = std::env::var_os("S2C_QA_EXPLORER_FRAME").map_or_else(
            || {
                let system = super::super::session::system_directory().expect("System32");
                std::path::Path::new(&system).join("ExplorerFrame.dll")
            },
            std::path::PathBuf::from,
        );
        let dir = tempfile::tempdir().expect("a scratch folder");
        let copy = dir.path().join("frame-copy.dll");
        std::fs::copy(&source, &copy).expect("a copy of ExplorerFrame.dll");
        let path = super::super::ffi::wide(&copy.to_string_lossy());
        // DONT_RESOLVE_DLL_REFERENCES (0x01): mapped as it would run, but nothing in it does.
        let module = unsafe { super::super::ffi::LoadLibraryExW(path.as_ptr(), null_mut(), 1) };
        let before = unsafe { mapped_image(module) }.expect("a module").to_vec();

        let name: Vec<u8> =
            super::super::ffi::wide(std::str::from_utf8(SYSTEM_PAGE).expect("ASCII"))
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect();
        let named = before
            .windows(name.len())
            .filter(|part| *part == name)
            .count();
        assert_eq!(named, 1, "one string, which both redirects compare with");

        let slot = find_pe64_iat_slot_rva(&before, b"CompareStringOrdinal").expect("an import");
        let protection = || {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            let at = unsafe { module.cast::<u8>().add(slot) };
            let read = unsafe {
                VirtualQuery(
                    Some(at.cast()),
                    &raw mut info,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            assert_ne!(read, 0);
            info.Protect
        };
        let protected = protection();
        let original = AtomicUsize::new(0);
        let hook = explorer_frame_compare_filter as *const () as usize;
        let redirect =
            || unsafe { redirect_import(module, b"CompareStringOrdinal", hook, &original) };
        assert!(redirect());
        let held = usize::from_le_bytes(before[slot..slot + 8].try_into().expect("8 bytes"));
        assert_eq!(original.load(Ordering::Acquire), held);
        assert!(redirect(), "already done");
        assert_eq!(
            original.load(Ordering::Acquire),
            held,
            "and not taken for the original"
        );
        assert_eq!(protection(), protected, "read-only again");
        assert!(!unsafe { redirect_import(module, b"NoSuchImport", hook, &original) });

        let mut expected = before;
        expected[slot..slot + 8].copy_from_slice(&hook.to_le_bytes());
        let after = unsafe { mapped_image(module) }.expect("a module").to_vec();
        unsafe { super::super::ffi::FreeLibrary(module) };
        assert!(after == expected, "nothing but that one slot changed");
    }
}
