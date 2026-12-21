//! Short-lived isolated GPU / DirectComposition probe (`explorer.exe --s2c-gpu-probe [--warp]`)
//! and persisted `RenderBackend` (`Hardware -> Warp -> Win32`) downgrade state machine.
//!
//! Architectural guarantees:
//! 1. Tier-1 Desktop Shell NEVER loads `d3d11.dll`, `dxgi.dll`, or `dcomp.dll`. Adapter
//!    fingerprinting uses pure `user32!EnumDisplayDevicesW` + `HKLM` driver version registry reads.
//! 2. `--s2c-gpu-probe` runs in an isolated short-lived child process protected by
//!    `SetErrorMode(0x8003)`, `SetThreadErrorMode(0x8003)`, and `AddVectoredExceptionHandler`
//!    (catching `0xC0000005` AV / `0xC000001D` illegal instruction and calling `ExitProcess`
//!    directly with zero WER modal dialogs).
//! 3. Dynamically loads `d3d11.dll`, `dxgi.dll`, and `dcomp.dll` strictly via
//!    `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` (`DelayImportRVA == 0`), exercising real
//!    `D3D11CreateDevice` (`D3D_DRIVER_TYPE_HARDWARE` or `D3D_DRIVER_TYPE_WARP`), StructuredBuffer
//!    feature support, hidden offscreen popup HWND, DirectComposition / DXGI `IDXGISwapChain1`, and
//!    `Present(0, 0)`.
//! 4. Persists `RenderBackend` (`"Hardware"` | `"Warp"` | `"Win32"`) and `AdapterFingerprint` in
//!    `HKCU\Software\S2C\Explorer`, and steps down `Hardware -> Warp -> Win32` automatically on
//!    probe failure or a confirmed graphics failure from the file worker.

#![allow(non_snake_case, non_camel_case_types)]

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::{
    Direct3D::{
        D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
        D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    },
    Direct3D11::{
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_FLAG,
        D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS, D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS,
        D3D11_SDK_VERSION, ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView,
        ID3D11Texture2D,
    },
    DirectComposition::IDCompositionDevice,
    Dxgi::{
        Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
        DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
        DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter,
        IDXGIDevice, IDXGIFactory2,
    },
};
use windows::core::{GUID, HRESULT, Interface};

use super::ffi::{
    AddVectoredExceptionHandler, CreateWindowExW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
    DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DefWindowProcW, DestroyWindow,
    EXCEPTION_POINTERS, EnumDisplayDevicesW, ExitProcess, GetModuleHandleW, GetProcAddress,
    GetSystemMetrics, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HWND, LOAD_LIBRARY_SEARCH_SYSTEM32,
    LPARAM, LRESULT, LoadLibraryExW, RegisterClassExW, SM_CLEANBOOT, SetErrorMode,
    SetThreadErrorMode, WNDCLASSEXW, WPARAM, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    from_wide_nul, reg_read_string, reg_write_string, wide,
};

pub const S2C_EXPLORER_REG_KEY: &str = r"Software\S2C\Explorer";
pub const REG_VAL_RENDER_BACKEND: &str = "RenderBackend";
pub const REG_VAL_ADAPTER_FINGERPRINT: &str = "AdapterFingerprint";
pub const ENV_FORCE_RENDER_BACKEND: &str = "S2C_FORCE_RENDER_BACKEND";
const FILE_VIEW_MODE: &str = "FileViewMode";
const CONFIRMED_WIN32: &str = "ConfirmedWin32Adapter";

pub(super) fn manual_compatibility() -> bool {
    reg_read_string(HKEY_CURRENT_USER, S2C_EXPLORER_REG_KEY, FILE_VIEW_MODE)
        .as_deref() == Some("Compatible")
}

pub(super) fn select_compatibility(compatible: bool) -> bool {
    // Only invalidate our own cached fingerprint. The next supervised launch
    // must still pass the isolated GPU tests before running the regular view.
    if !compatible && !reg_write_string(
        HKEY_CURRENT_USER, S2C_EXPLORER_REG_KEY, REG_VAL_ADAPTER_FINGERPRINT, "",
    ) {
        return false;
    }
    reg_write_string(
        HKEY_CURRENT_USER, S2C_EXPLORER_REG_KEY, FILE_VIEW_MODE,
        if compatible { "Compatible" } else { "Auto" },
    )
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROBE_TIMEOUT: Duration = Duration::from_millis(4500);
const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderBackend {
    Hardware,
    Warp,
    Win32,
}

impl RenderBackend {
    pub const fn as_reg_str(self) -> &'static str {
        match self {
            Self::Hardware => "Hardware",
            Self::Warp => "Warp",
            Self::Win32 => "Win32",
        }
    }

    pub fn from_reg_str(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "hardware" => Some(Self::Hardware),
            "warp" => Some(Self::Warp),
            "win32" => Some(Self::Win32),
            _ => None,
        }
    }

    /// Steps down one fault-isolation level (`Hardware -> Warp -> Win32`).
    pub const fn downgrade(self) -> Option<Self> {
        match self {
            Self::Hardware => Some(Self::Warp),
            Self::Warp => Some(Self::Win32),
            Self::Win32 => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceDirective {
    ForceBackend(RenderBackend),
    SimulateDxFail,
    SimulateHwFail,
}

pub fn parse_force_directive(
    env_override: Option<&str>,
    simulate_dx_fail_flag: bool,
) -> Option<ForceDirective> {
    if let Some(raw) = env_override {
        match raw.trim().to_ascii_lowercase().as_str() {
            "win32" => return Some(ForceDirective::ForceBackend(RenderBackend::Win32)),
            "warp" => return Some(ForceDirective::ForceBackend(RenderBackend::Warp)),
            "hardware" if !simulate_dx_fail_flag => {
                return Some(ForceDirective::ForceBackend(RenderBackend::Hardware));
            }
            "fail_dx" => return Some(ForceDirective::SimulateDxFail),
            "fail_hw" => return Some(ForceDirective::SimulateHwFail),
            _ => {}
        }
    }
    if simulate_dx_fail_flag {
        return Some(ForceDirective::SimulateDxFail);
    }
    None
}

pub fn current_force_env() -> Option<String> {
    std::env::var(ENV_FORCE_RENDER_BACKEND)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Computes a deterministic display adapter + driver + SafeMode fingerprint using ONLY pure Win32
/// `user32!EnumDisplayDevicesW` and `HKLM` registry reads (strictly ZERO DXGI/D3D11/DComp imports
/// or DLL loads in Tier-1 Desktop Shell!).
pub fn compute_adapter_fingerprint() -> String {
    let cleanboot = unsafe { GetSystemMetrics(SM_CLEANBOOT) };
    if cleanboot != 0 {
        return format!("SafeMode:{cleanboot}");
    }

    let mut entries: Vec<String> = Vec::new();
    let mut idx = 0u32;
    while idx < 16 {
        let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(null(), idx, &mut dd, 0) } == 0 {
            break;
        }
        idx += 1;
        if (dd.state_flags & (DISPLAY_DEVICE_ATTACHED_TO_DESKTOP | DISPLAY_DEVICE_PRIMARY_DEVICE))
            == 0
        {
            continue;
        }
        let dev_id = from_wide_nul(&dd.device_id);
        let dev_str = from_wide_nul(&dd.device_string);
        let dev_key = from_wide_nul(&dd.device_key);
        let drv_ver = extract_driver_version_from_device_key(&dev_key).unwrap_or_default();
        let ident = if !dev_id.is_empty() {
            dev_id
        } else {
            dev_str
        };
        if !ident.is_empty() {
            entries.push(format!("{ident}@{}", drv_ver));
        }
    }

    if entries.is_empty() {
        const DISPLAY_CLASS_0: &str =
            r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000";
        let id = reg_read_string(HKEY_LOCAL_MACHINE, DISPLAY_CLASS_0, "MatchingDeviceId")
            .unwrap_or_else(|| "BasicDisplay".into());
        let ver = reg_read_string(HKEY_LOCAL_MACHINE, DISPLAY_CLASS_0, "DriverVersion")
            .unwrap_or_else(|| "0".into());
        return format!("{id}@{ver}");
    }

    entries.sort();
    entries.dedup();
    entries.join(";")
}

fn extract_driver_version_from_device_key(device_key: &str) -> Option<String> {
    let trimmed = device_key.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in [r"\registry\machine\", r"hklm\", r"hkey_local_machine\"] {
        if lower.starts_with(prefix) {
            let subkey = &trimmed[prefix.len()..];
            if let Some(ver) = reg_read_string(HKEY_LOCAL_MACHINE, subkey, "DriverVersion") {
                return Some(ver);
            }
        }
    }
    None
}

pub fn read_cached_backend() -> (Option<RenderBackend>, Option<String>) {
    let backend = reg_read_string(HKEY_CURRENT_USER, S2C_EXPLORER_REG_KEY, REG_VAL_RENDER_BACKEND)
        .and_then(|s| RenderBackend::from_reg_str(&s));
    let fp = reg_read_string(
        HKEY_CURRENT_USER,
        S2C_EXPLORER_REG_KEY,
        REG_VAL_ADAPTER_FINGERPRINT,
    )
    .filter(|s| !s.trim().is_empty());
    (backend, fp)
}

pub fn persist_render_backend(backend: RenderBackend, fingerprint: &str) -> bool {
    let ok1 = reg_write_string(
        HKEY_CURRENT_USER,
        S2C_EXPLORER_REG_KEY,
        REG_VAL_RENDER_BACKEND,
        backend.as_reg_str(),
    );
    let ok2 = reg_write_string(
        HKEY_CURRENT_USER,
        S2C_EXPLORER_REG_KEY,
        REG_VAL_ADAPTER_FINGERPRINT,
        fingerprint,
    );
    ok1 && ok2 && reg_write_string(
        HKEY_CURRENT_USER,
        S2C_EXPLORER_REG_KEY,
        CONFIRMED_WIN32,
        if backend == RenderBackend::Win32 { fingerprint } else { "" },
    )
}

/// Steps `current` down one level (`Hardware -> Warp -> Win32`), persists the downgraded backend
/// and current adapter fingerprint to `HKCU\Software\S2C\Explorer`, and returns the new backend.
pub fn persist_downgraded_backend(current: RenderBackend) -> RenderBackend {
    let next = current.downgrade().unwrap_or(RenderBackend::Win32);
    let fp = compute_adapter_fingerprint();
    let _ = persist_render_backend(next, &fp);
    log::warn!(
        "s2c-gpu-probe: downgraded RenderBackend {} -> {} (fp={fp})",
        current.as_reg_str(),
        next.as_reg_str()
    );
    next
}

/// Resolves the active `RenderBackend` for `--s2c-fm-worker`.
///
/// - Safe Mode (`SM_CLEANBOOT != 0`) -> always `Win32`.
/// - `S2C_FORCE_RENDER_BACKEND=win32|warp` -> immediate forced override.
/// - First launch or `AdapterFingerprint` change -> spawns isolated `--s2c-gpu-probe`, stepping
///   down to `--s2c-gpu-probe --warp` -> `Win32`, and persists to `HKCU\Software\S2C\Explorer`.
/// - When `fail_dx` / `--s2c-simulate-dx-fail` is active and a backend is already cached in HKCU,
///   returns the cached backend so the worker failure exercises live supervisor downgrade too.
pub fn resolve_render_backend(
    force_env_override: Option<&str>,
    simulate_dx_fail: bool,
) -> RenderBackend {
    if unsafe { GetSystemMetrics(SM_CLEANBOOT) } != 0 {
        return RenderBackend::Win32;
    }

    let local_env = current_force_env();
    let effective_env = force_env_override.or(local_env.as_deref());
    let directive = parse_force_directive(effective_env, simulate_dx_fail);
    if let Some(ForceDirective::ForceBackend(forced)) = directive {
        return forced;
    }

    if manual_compatibility() {
        return RenderBackend::Win32;
    }
    let fp = compute_adapter_fingerprint();
    let (cached_backend, cached_fp) = read_cached_backend();
    let verified = if cached_backend == Some(RenderBackend::Win32) {
        reg_read_string(HKEY_CURRENT_USER, S2C_EXPLORER_REG_KEY, CONFIRMED_WIN32)
    } else {
        None
    };
    if let Some(backend) = super::fm_recovery::cached(
        cached_backend, cached_fp.as_deref(), &fp, verified.as_deref(),
    ) {
        return backend;
    }

    let backend = if spawn_gpu_probe_child(false, effective_env, simulate_dx_fail) {
        RenderBackend::Hardware
    } else if spawn_gpu_probe_child(true, effective_env, simulate_dx_fail) {
        RenderBackend::Warp
    } else {
        RenderBackend::Win32
    };
    if directive.is_none() && !persist_render_backend(backend, &fp) {
        log::warn!("s2c-gpu-probe: could not save render selection");
    }
    log::info!(
        "s2c-gpu-probe: resolved RenderBackend={} (fp={fp})",
        backend.as_reg_str()
    );
    backend
}

fn spawn_gpu_probe_child(
    warp: bool,
    force_env: Option<&str>,
    simulate_dx_fail: bool,
) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("--s2c-gpu-probe");
    if warp {
        cmd.arg("--warp");
    }
    if simulate_dx_fail {
        cmd.arg("--s2c-simulate-dx-fail");
    }
    if let Some(val) = force_env {
        cmd.env(ENV_FORCE_RENDER_BACKEND, val);
    }
    cmd.creation_flags(CREATE_NO_WINDOW);
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    let deadline = Instant::now() + PROBE_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    log::warn!("s2c-gpu-probe: timed out (warp={warp})");
                    return false;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return false,
        }
    }
}

unsafe extern "system" fn probe_veh_handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    if info.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let rec = unsafe { (*info).exception_record };
    if rec.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let code = unsafe { (*rec).exception_code };
    // Fatal hardware / SEH exceptions have top two bits 0b11 (0xC000_0000..=0xFFFF_FFFF),
    // e.g. 0xC0000005 (AV), 0xC000001D (Illegal Instruction), 0xC0000096, 0xC00000FD, 0xC0000409.
    // Benign RPC / OutputDebugString / MSVC thread-naming exceptions (0x40010006, 0x406D1388, etc.)
    // continue normal dispatch.
    if (code & 0xC000_0000) == 0xC000_0000 {
        unsafe { ExitProcess(if code == 0 { 1 } else { code }) };
    }
    EXCEPTION_CONTINUE_SEARCH
}

unsafe extern "system" fn probe_wnd_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn create_hidden_probe_window() -> HWND {
    let cls = wide("S2C_GpuProbeHiddenWnd");
    let hinst = unsafe { GetModuleHandleW(null()) };
    let wc = WNDCLASSEXW {
        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfn_wnd_proc: Some(probe_wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: hinst,
        h_icon: null_mut(),
        h_cursor: null_mut(),
        hbr_background: null_mut(),
        lpsz_menu_name: null(),
        lpsz_class_name: cls.as_ptr(),
        h_icon_sm: null_mut(),
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            cls.as_ptr(),
            wide("").as_ptr(),
            WS_POPUP,
            -32000,
            -32000,
            16,
            16,
            null_mut(),
            null_mut(),
            hinst,
            null_mut(),
        )
    }
}

/// Entry point for `explorer.exe --s2c-gpu-probe [--warp] [--out <file>] [--s2c-simulate-dx-fail]`.
/// Never returns: calls `ExitProcess` directly so broken GPU driver `DllMain` / TLS destructors
/// cannot fault or display modal dialogs on teardown.
pub fn run_gpu_probe_cli(args: &[String]) -> ! {
    unsafe {
        let _ = SetErrorMode(0x8003);
        let _ = SetThreadErrorMode(0x8003, null_mut());
        let _ = AddVectoredExceptionHandler(1, Some(probe_veh_handler));
    }

    let warp = args.iter().any(|a| a.eq_ignore_ascii_case("--warp"));
    let simulate_dx_fail = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--s2c-simulate-dx-fail"));
    let mode = if warp { "warp" } else { "hardware" };
    let out_path = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let finish = |code: u32, report: String| -> ! {
        if let Some(ref p) = out_path {
            let _ = std::fs::write(p, &report);
        } else {
            let _ = std::io::Write::write_all(&mut std::io::stdout(), report.as_bytes());
        }
        unsafe { ExitProcess(code) }
    };

    if unsafe { GetSystemMetrics(SM_CLEANBOOT) } != 0 {
        finish(
            3,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason=safe_mode\n"),
        );
    }

    let env_val = current_force_env();
    match parse_force_directive(env_val.as_deref(), simulate_dx_fail) {
        Some(ForceDirective::SimulateDxFail) => finish(
            2,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason=simulated_dx_fail\n"),
        ),
        Some(ForceDirective::SimulateHwFail) if !warp => finish(
            2,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason=simulated_hw_fail\n"),
        ),
        Some(ForceDirective::ForceBackend(RenderBackend::Win32)) => finish(
            4,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason=forced_win32\n"),
        ),
        Some(ForceDirective::ForceBackend(RenderBackend::Warp)) if !warp => finish(
            5,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason=forced_warp\n"),
        ),
        _ => {}
    }

    match execute_d3d11_dcomp_probe(warp) {
        Ok((fl, used_dcomp)) => finish(
            0,
            format!(
                "S2C_GPU_PROBE mode={mode} ok=true feature_level=0x{:X} dcomp={used_dcomp}\n",
                fl.0
            ),
        ),
        Err(reason) => finish(
            1,
            format!("S2C_GPU_PROBE mode={mode} ok=false reason={reason}\n"),
        ),
    }
}

fn execute_d3d11_dcomp_probe(warp: bool) -> Result<(D3D_FEATURE_LEVEL, bool), String> {
    type PfnD3D11CreateDevice = unsafe extern "system" fn(
        p_adapter: *mut c_void,
        driver_type: D3D_DRIVER_TYPE,
        software: HMODULE,
        flags: D3D11_CREATE_DEVICE_FLAG,
        p_feature_levels: *const D3D_FEATURE_LEVEL,
        feature_levels: u32,
        sdk_version: u32,
        pp_device: *mut Option<ID3D11Device>,
        p_feature_level: *mut D3D_FEATURE_LEVEL,
        pp_immediate_context: *mut Option<ID3D11DeviceContext>,
    ) -> HRESULT;

    type PfnCreateDXGIFactory2 = unsafe extern "system" fn(
        flags: u32,
        riid: *const GUID,
        pp_factory: *mut *mut c_void,
    ) -> HRESULT;

    type PfnDCompositionCreateDevice = unsafe extern "system" fn(
        dxgi_device: *mut c_void,
        iid: *const GUID,
        dcomposition_device: *mut *mut c_void,
    ) -> HRESULT;

    let h_d3d11 = unsafe {
        LoadLibraryExW(
            wide("d3d11.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if h_d3d11.is_null() {
        return Err("load_d3d11_failed".into());
    }
    let h_dxgi = unsafe {
        LoadLibraryExW(
            wide("dxgi.dll").as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if h_dxgi.is_null() {
        return Err("load_dxgi_failed".into());
    }

    let p_create_dev = unsafe { GetProcAddress(h_d3d11, c"D3D11CreateDevice".as_ptr()) };
    if p_create_dev.is_null() {
        return Err("resolve_D3D11CreateDevice_failed".into());
    }
    let d3d11_create_device: PfnD3D11CreateDevice =
        unsafe { std::mem::transmute(p_create_dev) };

    let p_create_factory2 = unsafe { GetProcAddress(h_dxgi, c"CreateDXGIFactory2".as_ptr()) };

    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
    ];
    let driver_type = if warp {
        D3D_DRIVER_TYPE_WARP
    } else {
        D3D_DRIVER_TYPE_HARDWARE
    };
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut feature_level = D3D_FEATURE_LEVEL::default();
    let hr_dev = unsafe {
        d3d11_create_device(
            null_mut(),
            driver_type,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            levels.as_ptr(),
            levels.len() as u32,
            D3D11_SDK_VERSION,
            &mut device,
            &mut feature_level,
            &mut context,
        )
    };
    if hr_dev.is_err() {
        return Err(format!("D3D11CreateDevice_hr_0x{:08X}", hr_dev.0 as u32));
    }
    let Some(device) = device else {
        return Err("D3D11CreateDevice_null_device".into());
    };
    let Some(context) = context else {
        return Err("D3D11CreateDevice_null_context".into());
    };

    // GPUI shaders require StructuredBuffer support (`D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS`).
    let mut hw_opts = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
    let hr_feat = unsafe {
        device.CheckFeatureSupport(
            D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
            (&raw mut hw_opts).cast(),
            std::mem::size_of::<D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS>() as u32,
        )
    };
    if hr_feat.is_err()
        || !hw_opts
            .ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x
            .as_bool()
    {
        return Err("StructuredBuffer_unsupported".into());
    }

    let dxgi_device: IDXGIDevice = device
        .cast()
        .map_err(|e| format!("cast_IDXGIDevice_0x{:08X}", e.code().0 as u32))?;

    let factory: IDXGIFactory2 = if !p_create_factory2.is_null() {
        let create_factory2: PfnCreateDXGIFactory2 =
            unsafe { std::mem::transmute(p_create_factory2) };
        let mut raw_factory: *mut c_void = null_mut();
        let hr_f = unsafe { create_factory2(0, &IDXGIFactory2::IID, &mut raw_factory) };
        if hr_f.is_ok() && !raw_factory.is_null() {
            unsafe { IDXGIFactory2::from_raw(raw_factory) }
        } else {
            let adapter: IDXGIAdapter = unsafe { dxgi_device.GetAdapter() }
                .map_err(|e| format!("GetAdapter_0x{:08X}", e.code().0 as u32))?;
            unsafe { adapter.GetParent() }
                .map_err(|e| format!("GetParent_IDXGIFactory2_0x{:08X}", e.code().0 as u32))?
        }
    } else {
        let adapter: IDXGIAdapter = unsafe { dxgi_device.GetAdapter() }
            .map_err(|e| format!("GetAdapter_0x{:08X}", e.code().0 as u32))?;
        unsafe { adapter.GetParent() }
            .map_err(|e| format!("GetParent_IDXGIFactory2_0x{:08X}", e.code().0 as u32))?
    };

    let hwnd = create_hidden_probe_window();
    if hwnd.is_null() {
        return Err("create_hidden_window_failed".into());
    }
    struct WindowDrop(HWND);
    impl Drop for WindowDrop {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
    }
    let _wnd_guard = WindowDrop(hwnd);
    let w32_hwnd = windows::Win32::Foundation::HWND(hwnd);

    // Attempt 1: DirectComposition + CreateSwapChainForComposition + Present(0, 0).
    let dcomp_attempt = (|| -> Result<(), String> {
        let h_dcomp = unsafe {
            LoadLibraryExW(
                wide("dcomp.dll").as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if h_dcomp.is_null() {
            return Err("load_dcomp_failed".into());
        }
        let p_dcomp = unsafe { GetProcAddress(h_dcomp, c"DCompositionCreateDevice".as_ptr()) };
        if p_dcomp.is_null() {
            return Err("resolve_DCompositionCreateDevice_failed".into());
        }
        let dcomp_create: PfnDCompositionCreateDevice = unsafe { std::mem::transmute(p_dcomp) };
        let mut raw_comp: *mut c_void = null_mut();
        let hr_dc = unsafe {
            dcomp_create(
                dxgi_device.as_raw(),
                &IDCompositionDevice::IID,
                &mut raw_comp,
            )
        };
        if hr_dc.is_err() || raw_comp.is_null() {
            return Err(format!("DCompositionCreateDevice_0x{:08X}", hr_dc.0 as u32));
        }
        let comp_device = unsafe { IDCompositionDevice::from_raw(raw_comp) };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 16,
            Height: 16,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        let swap_chain = unsafe { factory.CreateSwapChainForComposition(&device, &desc, None) }
            .map_err(|e| format!("CreateSwapChainForComposition_0x{:08X}", e.code().0 as u32))?;
        let target = unsafe { comp_device.CreateTargetForHwnd(w32_hwnd, true) }
            .map_err(|e| format!("CreateTargetForHwnd_0x{:08X}", e.code().0 as u32))?;
        let visual = unsafe { comp_device.CreateVisual() }
            .map_err(|e| format!("CreateVisual_0x{:08X}", e.code().0 as u32))?;
        unsafe { visual.SetContent(&swap_chain) }
            .map_err(|e| format!("SetContent_0x{:08X}", e.code().0 as u32))?;
        unsafe { target.SetRoot(&visual) }
            .map_err(|e| format!("SetRoot_0x{:08X}", e.code().0 as u32))?;
        unsafe { comp_device.Commit() }
            .map_err(|e| format!("DCompCommit_0x{:08X}", e.code().0 as u32))?;

        let back_buf: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }
            .map_err(|e| format!("GetBuffer_0x{:08X}", e.code().0 as u32))?;
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        unsafe { device.CreateRenderTargetView(&back_buf, None, Some(&mut rtv)) }
            .map_err(|e| format!("CreateRTV_0x{:08X}", e.code().0 as u32))?;
        if let Some(ref rtv) = rtv {
            unsafe { context.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0]) };
        }
        let hr_present = unsafe { swap_chain.Present(0, DXGI_PRESENT(0)) };
        if hr_present.is_err() {
            return Err(format!("Present_0x{:08X}", hr_present.0 as u32));
        }
        Ok(())
    })();

    let used_dcomp = match dcomp_attempt {
        Ok(()) => true,
        Err(dcomp_err) => {
            // Fallback check matching DirectXRenderer::new: HWND flip swap chain + Present(0, 0).
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: 16,
                Height: 16,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: windows::Win32::Graphics::Dxgi::Common::DXGI_ALPHA_MODE_IGNORE,
                Flags: 0,
            };
            let swap_chain = unsafe {
                factory.CreateSwapChainForHwnd(&device, w32_hwnd, &desc, None, None)
            }
            .map_err(|e| {
                format!(
                    "{dcomp_err};CreateSwapChainForHwnd_0x{:08X}",
                    e.code().0 as u32
                )
            })?;
            let back_buf: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }
                .map_err(|e| format!("HwndGetBuffer_0x{:08X}", e.code().0 as u32))?;
            let mut rtv: Option<ID3D11RenderTargetView> = None;
            unsafe { device.CreateRenderTargetView(&back_buf, None, Some(&mut rtv)) }
                .map_err(|e| format!("HwndCreateRTV_0x{:08X}", e.code().0 as u32))?;
            if let Some(ref rtv) = rtv {
                unsafe { context.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 1.0]) };
            }
            let hr_present = unsafe { swap_chain.Present(0, DXGI_PRESENT(0)) };
            if hr_present.is_err() {
                return Err(format!("{dcomp_err};HwndPresent_0x{:08X}", hr_present.0 as u32));
            }
            false
        }
    };

    unsafe { device.GetDeviceRemovedReason() }
        .map_err(|e| format!("DeviceRemoved_0x{:08X}", e.code().0 as u32))?;

    Ok((feature_level, used_dcomp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_backend_roundtrips_and_downgrades_linearly() {
        for b in [
            RenderBackend::Hardware,
            RenderBackend::Warp,
            RenderBackend::Win32,
        ] {
            assert_eq!(RenderBackend::from_reg_str(b.as_reg_str()), Some(b));
            assert_eq!(
                RenderBackend::from_reg_str(&b.as_reg_str().to_ascii_lowercase()),
                Some(b)
            );
        }
        assert_eq!(RenderBackend::from_reg_str("unknown"), None);
        assert_eq!(
            RenderBackend::Hardware.downgrade(),
            Some(RenderBackend::Warp)
        );
        assert_eq!(RenderBackend::Warp.downgrade(), Some(RenderBackend::Win32));
        assert_eq!(RenderBackend::Win32.downgrade(), None);
    }

    #[test]
    fn parses_force_render_backend_directives_and_cli_flags() {
        assert_eq!(
            parse_force_directive(Some("warp"), false),
            Some(ForceDirective::ForceBackend(RenderBackend::Warp))
        );
        assert_eq!(
            parse_force_directive(Some(" WIN32 "), false),
            Some(ForceDirective::ForceBackend(RenderBackend::Win32))
        );
        assert_eq!(
            parse_force_directive(Some("fail_dx"), false),
            Some(ForceDirective::SimulateDxFail)
        );
        assert_eq!(
            parse_force_directive(None, true),
            Some(ForceDirective::SimulateDxFail)
        );
        assert_eq!(
            parse_force_directive(Some("fail_hw"), false),
            Some(ForceDirective::SimulateHwFail)
        );
        // Explicit `win32` override wins even if `--s2c-simulate-dx-fail` is set.
        assert_eq!(
            parse_force_directive(Some("win32"), true),
            Some(ForceDirective::ForceBackend(RenderBackend::Win32))
        );
        assert_eq!(parse_force_directive(None, false), None);
    }

    #[test]
    fn pure_win32_adapter_fingerprint_is_non_empty() {
        let fp = compute_adapter_fingerprint();
        assert!(!fp.trim().is_empty(), "fingerprint must not be empty");
    }
}
