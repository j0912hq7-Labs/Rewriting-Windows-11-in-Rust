use anyhow::{Context, Result, anyhow};
use gpui_util::ResultExt;
use parking_lot::Mutex;
use windows::Win32::{
    Foundation::{HMODULE, LUID},
    Graphics::{
        Direct3D::{
            D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
            D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
        },
        Direct3D11::{
            D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_DEBUG,
            D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS, D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS,
            D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
        },
        // Arke: `IDXGIDevice3` for `release_idle_memory`.
        Dxgi::{
            CreateDXGIFactory2, DXGI_CREATE_FACTORY_DEBUG, DXGI_CREATE_FACTORY_FLAGS,
            IDXGIAdapter1, IDXGIDevice, IDXGIDevice3, IDXGIFactory6,
        },
    },
};
use windows::core::Interface;

// Arke: for `PendingDevices` and the per-device `ShaderCache`.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use crate::ShaderCache;

/// Progressive backoff (~12s total including driver settle) for surviving live bare-metal GPU
/// driver installations and TDR resets without crashing `explorer.exe`.
pub(crate) const DEVICE_RECOVERY_BACKOFF_MS: &[u64] = &[
    0, 150, 250, 400, 600, 800, 1000, 1200, 1500, 2000, 2500,
];

/// Tracks whether a usable Direct3D 11 / WARP device is currently available for GPUI windows.
/// Starts `true` until GPU/WARP attachment or device-lost recovery fails, and returns to `true`
/// whenever attachment or recovery succeeds.
static GPU_AVAILABLE: AtomicBool = AtomicBool::new(true);

/// Returns `true` when GPUI currently has (or expects to attach) a working Direct3D 11 / WARP
/// device, or `false` when DirectX initialization or device-lost recovery has failed.
pub fn is_gpu_available() -> bool {
    GPU_AVAILABLE.load(Ordering::Acquire)
}

pub(crate) fn set_gpu_available(available: bool) {
    GPU_AVAILABLE.store(available, Ordering::Release);
}

/// Process-wide override forcing `DirectXDevices` to initialize directly on `D3D_DRIVER_TYPE_WARP`
/// without probing or loading hardware GPU drivers.
static FORCE_WARP: AtomicBool = AtomicBool::new(false);

/// Process-wide fault-injection flag simulating DirectX device initialization failure so the
/// S2C two-tier supervisor / probe exercises `Hardware -> Warp -> Win32` automatic downgrade.
static SIMULATE_DX_FAIL: AtomicBool = AtomicBool::new(false);

fn env_force_render_backend_matches(expected: &str) -> bool {
    std::env::var("S2C_FORCE_RENDER_BACKEND")
        .ok()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case(expected))
}

/// Forces all subsequent Direct3D 11 device creations in this process to use `D3D_DRIVER_TYPE_WARP`.
pub fn set_force_warp(force: bool) {
    FORCE_WARP.store(force, Ordering::Release);
}

/// Returns `true` when `D3D_DRIVER_TYPE_WARP` is forced via [`set_force_warp`] or
/// `S2C_FORCE_RENDER_BACKEND=warp`.
pub fn is_warp_forced() -> bool {
    FORCE_WARP.load(Ordering::Acquire) || env_force_render_backend_matches("warp")
}

/// Enables or clears process-wide simulated DirectX failure (`--s2c-simulate-dx-fail`).
pub fn set_simulate_dx_fail(simulate: bool) {
    SIMULATE_DX_FAIL.store(simulate, Ordering::Release);
}

/// Returns `true` when DirectX device initialization failure is simulated via
/// [`set_simulate_dx_fail`] or `S2C_FORCE_RENDER_BACKEND=fail_dx`.
pub fn is_dx_fail_simulated() -> bool {
    SIMULATE_DX_FAIL.load(Ordering::Acquire) || env_force_render_backend_matches("fail_dx")
}

/// Session-wide list of broken hardware adapter LUIDs (e.g. render-only discrete GPUs on hybrid
/// Optimus / AMD+NVIDIA laptops that fail swapchain creation or lose their device). Software /
/// WARP adapters are never excluded.
pub(crate) static EXCLUDED_ADAPTERS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

#[inline]
pub(crate) fn adapter_luid_key(luid: LUID) -> u64 {
    (u64::from(luid.HighPart as u32) << 32) | u64::from(luid.LowPart)
}

pub(crate) fn excluded_adapters() -> Vec<u64> {
    EXCLUDED_ADAPTERS.lock().clone()
}

pub(crate) fn try_exclude_adapter_desc(
    excluded: &mut Vec<u64>,
    luid: u64,
    vendor_id: u32,
    device_id: u32,
    flags: u32,
) -> bool {
    if luid == 0 || crate::is_software_adapter_desc(vendor_id, device_id, flags) {
        return false;
    }
    if excluded.contains(&luid) {
        return false;
    }
    excluded.push(luid);
    true
}

/// Excludes a non-software adapter's LUID for the remainder of the session so subsequent device
/// creation and recovery step down to iGPU -> WARP. Returns `false` if the adapter is software
/// (WARP / Microsoft Basic Render Driver), already excluded, or unreadable.
pub(crate) fn exclude_adapter(adapter: &IDXGIAdapter1) -> bool {
    let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
        return false;
    };
    let luid = adapter_luid_key(desc.AdapterLuid);
    let added = {
        let mut excluded = EXCLUDED_ADAPTERS.lock();
        try_exclude_adapter_desc(
            &mut excluded,
            luid,
            desc.VendorId,
            desc.DeviceId,
            desc.Flags,
        )
    };
    if added {
        log::warn!(
            "Excluded broken DirectX hardware adapter for session (vendor=0x{:04X}, device=0x{:04X}, luid=0x{luid:016X})",
            desc.VendorId,
            desc.DeviceId,
        );
    }
    added
}

/// Sleeps for `duration` in short slices, returning `false` promptly when `stop` is signaled.
pub(crate) fn sleep_interruptible(duration: Duration, stop: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    loop {
        if stop.load(Ordering::Acquire) {
            return false;
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return true;
        };
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

pub(crate) fn try_to_recover_from_device_lost_until<T>(
    stop: &AtomicBool,
    mut f: impl FnMut() -> Result<T>,
) -> Result<T> {
    let mut last_err = None;
    for &delay_ms in DEVICE_RECOVERY_BACKOFF_MS {
        if delay_ms > 0 && !sleep_interruptible(Duration::from_millis(delay_ms), stop) {
            return Err(anyhow!("DirectX device recovery interrupted by shutdown"));
        }
        if stop.load(Ordering::Acquire) {
            return Err(anyhow!("DirectX device recovery interrupted by shutdown"));
        }
        match f() {
            Ok(value) => return Ok(value),
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow!("DirectX device recovery made zero attempts")))
        .context("DirectXRenderer failed to recover from lost device after progressive backoff")
}

pub(crate) fn try_to_recover_from_device_lost<T>(f: impl FnMut() -> Result<T>) -> Result<T> {
    static NEVER_STOP: AtomicBool = AtomicBool::new(false);
    try_to_recover_from_device_lost_until(&NEVER_STOP, f)
}

/// Arke: the LUID of the adapter the devices were last made on (0 until then), high part over
/// low part.
static ADAPTER_LUID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Arke: the LUID of the graphics adapter windows render with (`LUID::HighPart` in the upper 32
/// bits), so another process can make textures this one can open (see `gpui::SharedTexture`);
/// `None` before the devices are made. It changes when they are made again after a device lost.
pub fn adapter_luid() -> Option<u64> {
    let luid = ADAPTER_LUID.load(std::sync::atomic::Ordering::Relaxed);
    (luid != 0).then_some(luid)
}

#[derive(Clone)]
pub(crate) struct DirectXDevices {
    pub(crate) adapter: IDXGIAdapter1,
    pub(crate) dxgi_factory: IDXGIFactory6,
    pub(crate) device: ID3D11Device,
    pub(crate) device_context: ID3D11DeviceContext,
    /// Arke: the renderer's shaders for `device`, shared by every window (see [`ShaderCache`]).
    pub(crate) shaders: Arc<ShaderCache>,
}

#[cfg(test)]
thread_local! {
    static TEST_FORCE_DEVICE_INIT_FAIL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct TestForceDeviceInitFailGuard(bool);

#[cfg(test)]
impl TestForceDeviceInitFailGuard {
    pub(crate) fn enable() -> Self {
        let prev = TEST_FORCE_DEVICE_INIT_FAIL.with(|f| f.replace(true));
        Self(prev)
    }
}

#[cfg(test)]
impl Drop for TestForceDeviceInitFailGuard {
    fn drop(&mut self) {
        TEST_FORCE_DEVICE_INIT_FAIL.with(|f| f.set(self.0));
    }
}

impl DirectXDevices {
    pub(crate) fn new() -> Result<Self> {
        Self::new_avoiding(&excluded_adapters())
    }

    pub(crate) fn new_avoiding(excluded: &[u64]) -> Result<Self> {
        #[cfg(test)]
        if TEST_FORCE_DEVICE_INIT_FAIL.with(std::cell::Cell::get) {
            return Err(anyhow!("simulated zero-D3D / Safe Mode DirectX failure"));
        }
        if is_dx_fail_simulated() {
            set_gpu_available(false);
            return Err(anyhow!(
                "S2C simulated DirectX failure (S2C_FORCE_RENDER_BACKEND=fail_dx / --s2c-simulate-dx-fail)"
            ));
        }
        if !is_warp_forced() && env_force_render_backend_matches("fail_hw") {
            set_gpu_available(false);
            return Err(anyhow!(
                "S2C simulated Hardware DirectX failure (S2C_FORCE_RENDER_BACKEND=fail_hw)"
            ));
        }
        let debug_layer_available = check_debug_layer_available();
        let dxgi_factory =
            get_dxgi_factory(debug_layer_available).context("Creating DXGI factory")?;
        let (adapter, device, device_context, feature_level) =
            get_adapter(&dxgi_factory, debug_layer_available, excluded)
                .context("Getting DXGI adapter")?;
        match feature_level {
            D3D_FEATURE_LEVEL_11_1 => {
                log::info!("Created device with Direct3D 11.1 feature level.");
            }
            D3D_FEATURE_LEVEL_11_0 => {
                log::info!("Created device with Direct3D 11.0 feature level.");
            }
            D3D_FEATURE_LEVEL_10_1 => {
                log::info!("Created device with Direct3D 10.1 feature level.");
            }
            other => {
                log::info!(
                    "Created device with Direct3D feature level 0x{:X}.",
                    other.0
                );
            }
        }
        // Arke: which adapter renders, for processes that share textures with this one.
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            ADAPTER_LUID.store(
                adapter_luid_key(desc.AdapterLuid),
                std::sync::atomic::Ordering::Relaxed,
            );
        }

        Ok(Self {
            adapter,
            dxgi_factory,
            device,
            device_context,
            shaders: Arc::new(ShaderCache::default()),
        })
    }

    /// Arke: gives back the memory the driver still holds for windows that are gone, keeping the
    /// device. Only for when no window is open: it unbinds everything from the immediate context,
    /// and a window's renderer binds what it draws with again (its rasterizer state when it is
    /// made, the rest every frame).
    ///
    /// Direct3D 11 destroys released objects (a closed window's swap chain buffers, atlas textures
    /// and instance buffers) only once the context is flushed, and with no window nothing draws or
    /// flushes; `ClearState` also lets go of what the last frame left bound. `Trim` then frees the
    /// buffers the driver keeps to speed up later work (Microsoft asks apps to call it when they
    /// go idle). The next frame makes those again as it needs them.
    pub(crate) fn release_idle_memory(&self) {
        unsafe {
            self.device_context.ClearState();
            self.device_context.Flush();
        }
        match self.device.cast::<IDXGIDevice3>() {
            Ok(dxgi_device) => unsafe { dxgi_device.Trim() },
            Err(error) => log::debug!("can't trim the DirectX device: {error}"),
        }
    }
}

/// Arke: DirectX devices being made on a thread of their own.
///
/// Making the devices loads the graphics driver, and with the renderer's shaders that took about
/// 220 ms of a 370 ms cold start on the UI thread, before the app could do anything else. The
/// platform starts this as soon as it knows it will likely be windowed, so the work overlaps the
/// text system, the platform window and the app's own startup. The thread hands the devices over
/// as soon as they exist and then makes the shaders while holding the device's [`ShaderCache`],
/// so the first window waits only for whichever of the two it still lacks.
///
/// The devices are made exactly as [`DirectXDevices::new`] makes them on the UI thread (the same
/// adapter, the same flags), and device loss is handled as before once they are in use.
pub(crate) struct PendingDevices {
    receiver: mpsc::Receiver<Result<DirectXDevices>>,
    started: Instant,
}

impl PendingDevices {
    pub(crate) fn start() -> Self {
        let started = Instant::now();
        let (sender, receiver) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("DirectXDevices".to_owned())
            .spawn(move || {
                let devices = match DirectXDevices::new() {
                    Ok(devices) => devices,
                    Err(error) => {
                        sender.send(Err(error)).ok();
                        return;
                    }
                };
                log::info!(
                    "DirectX devices made in {:.1} ms on another thread",
                    started.elapsed().as_secs_f64() * 1000.0
                );
                let shaders = devices.shaders.clone();
                let device = devices.device.clone();
                // Taken before the devices are handed over, so a window made meanwhile waits for
                // these shaders instead of making its own.
                let mut cached = shaders.lock();
                if sender.send(Ok(devices)).is_err() {
                    // Not needed after all (the platform started headless).
                    return;
                }
                let shaders_started = Instant::now();
                if ShaderCache::fill(&mut cached, &device)
                    .context("Making the renderer's shaders ahead")
                    .log_err()
                    .is_some()
                {
                    log::info!(
                        "renderer shaders made in {:.1} ms on another thread",
                        shaders_started.elapsed().as_secs_f64() * 1000.0
                    );
                }
            });
        if let Err(error) = spawned {
            // The sender is gone with the closure, so `wait` makes the devices itself.
            log::warn!("can't make the DirectX devices on another thread: {error}");
        }
        Self { receiver, started }
    }

    /// Waits for the devices. If the thread couldn't start, or ended without sending them (it
    /// panicked), they are made here instead, as without this thread.
    pub(crate) fn wait(self) -> Result<DirectXDevices> {
        let waiting = Instant::now();
        let result = match self.receiver.recv() {
            Ok(result) => result,
            Err(mpsc::RecvError) => return DirectXDevices::new(),
        };
        log::info!(
            "waited {:.1} ms for the DirectX devices, {:.1} ms after they were started",
            waiting.elapsed().as_secs_f64() * 1000.0,
            self.started.elapsed().as_secs_f64() * 1000.0
        );
        result
    }
}

#[inline]
fn check_debug_layer_available() -> bool {
    #[cfg(debug_assertions)]
    {
        use windows::Win32::Graphics::Dxgi::{DXGIGetDebugInterface1, IDXGIInfoQueue};

        unsafe { DXGIGetDebugInterface1::<IDXGIInfoQueue>(0) }
            .log_err()
            .is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

#[inline]
fn get_dxgi_factory(debug_layer_available: bool) -> Result<IDXGIFactory6> {
    let factory_flag = if debug_layer_available {
        DXGI_CREATE_FACTORY_DEBUG
    } else {
        #[cfg(debug_assertions)]
        log::warn!(
            "Failed to get DXGI debug interface. DirectX debugging features will be disabled."
        );
        DXGI_CREATE_FACTORY_FLAGS::default()
    };
    match unsafe { CreateDXGIFactory2(factory_flag) } {
        Ok(factory) => Ok(factory),
        Err(_) if debug_layer_available => {
            unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS::default()) }
                .map_err(Into::into)
        }
        Err(err) => Err(err.into()),
    }
}

#[inline]
fn try_create_device_on_adapter(
    adapter: &IDXGIAdapter1,
    debug_layer_available: bool,
) -> Result<(ID3D11Device, ID3D11DeviceContext, D3D_FEATURE_LEVEL)> {
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut feature_level = D3D_FEATURE_LEVEL::default();
    match get_device(
        adapter,
        Some(&mut context),
        Some(&mut feature_level),
        debug_layer_available,
    ) {
        Ok(device) => {
            let context = context.context("D3D11CreateDevice returned no immediate context")?;
            Ok((device, context, feature_level))
        }
        Err(_) if debug_layer_available => {
            context = None;
            feature_level = D3D_FEATURE_LEVEL::default();
            let device = get_device(adapter, Some(&mut context), Some(&mut feature_level), false)?;
            let context = context.context("D3D11CreateDevice returned no immediate context")?;
            Ok((device, context, feature_level))
        }
        Err(err) => Err(err),
    }
}

#[inline]
fn try_create_warp_driver_device(
    dxgi_factory: &IDXGIFactory6,
    debug_layer_available: bool,
) -> Result<(
    IDXGIAdapter1,
    ID3D11Device,
    ID3D11DeviceContext,
    D3D_FEATURE_LEVEL,
)> {
    let create_once = |with_debug: bool| -> Result<(
        ID3D11Device,
        ID3D11DeviceContext,
        D3D_FEATURE_LEVEL,
    )> {
        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let mut feature_level = D3D_FEATURE_LEVEL::default();
        let device_flags = if with_debug {
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_DEBUG
        } else {
            D3D11_CREATE_DEVICE_BGRA_SUPPORT
        };
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                device_flags,
                Some(&[
                    D3D_FEATURE_LEVEL_11_1,
                    D3D_FEATURE_LEVEL_11_0,
                    D3D_FEATURE_LEVEL_10_1,
                ]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut feature_level),
                Some(&mut context),
            )?;
        }
        let device = device.context("D3D11CreateDevice(D3D_DRIVER_TYPE_WARP) returned no device")?;
        let context =
            context.context("D3D11CreateDevice(D3D_DRIVER_TYPE_WARP) returned no context")?;
        let mut data = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
        unsafe {
            device
                .CheckFeatureSupport(
                    D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
                    &mut data as *mut _ as _,
                    std::mem::size_of::<D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS>() as u32,
                )
                .context("Checking WARP StructuredBuffer feature support")?;
        }
        if !data
            .ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x
            .as_bool()
        {
            return Err(anyhow!(
                "WARP device does not report StructuredBuffer support"
            ));
        }
        Ok((device, context, feature_level))
    };

    let (device, context, feature_level) = match create_once(debug_layer_available) {
        Ok(triple) => triple,
        Err(_) if debug_layer_available => create_once(false)?,
        Err(err) => return Err(err),
    };
    let adapter = match device
        .cast::<IDXGIDevice>()
        .and_then(|dxgi_dev| unsafe { dxgi_dev.GetAdapter() })
        .and_then(|a| a.cast::<IDXGIAdapter1>())
    {
        Ok(adapter) => adapter,
        Err(_) => unsafe { dxgi_factory.EnumWarpAdapter::<IDXGIAdapter1>() }
            .context("Querying IDXGIAdapter1 for D3D_DRIVER_TYPE_WARP device")?,
    };
    Ok((adapter, device, context, feature_level))
}

#[inline]
fn get_adapter(
    dxgi_factory: &IDXGIFactory6,
    debug_layer_available: bool,
    excluded: &[u64],
) -> Result<(
    IDXGIAdapter1,
    ID3D11Device,
    ID3D11DeviceContext,
    D3D_FEATURE_LEVEL,
)> {
    if is_warp_forced() {
        let triple = try_create_warp_driver_device(dxgi_factory, debug_layer_available)
            .context("Creating forced D3D_DRIVER_TYPE_WARP device")?;
        log::info!("S2C forced WARP active: created D3D11 device via D3D_DRIVER_TYPE_WARP.");
        return Ok(triple);
    }
    for adapter_index in 0.. {
        let Ok(adapter) = (unsafe { dxgi_factory.EnumAdapters1(adapter_index) }) else {
            break;
        };
        if let Ok(desc) = unsafe { adapter.GetDesc1() } {
            let luid = adapter_luid_key(desc.AdapterLuid);
            let is_software =
                crate::is_software_adapter_desc(desc.VendorId, desc.DeviceId, desc.Flags);
            if !is_software && excluded.contains(&luid) {
                log::warn!(
                    "Skipping excluded DXGI adapter {adapter_index} (vendor=0x{:04X}, device=0x{:04X}, luid=0x{luid:016X})",
                    desc.VendorId,
                    desc.DeviceId,
                );
                continue;
            }
            let gpu_name = String::from_utf16_lossy(&desc.Description)
                .trim_matches(char::from(0))
                .to_string();
            log::info!(
                "Trying GPU adapter {adapter_index}: {} (vendor=0x{:04X}, device=0x{:04X}, software={is_software})",
                gpu_name,
                desc.VendorId,
                desc.DeviceId,
            );
        }
        if let Some((device, context, feature_level)) =
            try_create_device_on_adapter(&adapter, debug_layer_available).log_err()
        {
            return Ok((adapter, device, context, feature_level));
        }
    }

    // Explicit WARP fallback when no hardware adapter is present, all enumerated adapters failed,
    // or broken discrete adapters were excluded.
    match unsafe { dxgi_factory.EnumWarpAdapter::<IDXGIAdapter1>() } {
        Ok(warp_adapter) => match try_create_device_on_adapter(&warp_adapter, debug_layer_available)
        {
            Ok((device, context, feature_level)) => {
                log::warn!("Falling back to DXGI EnumWarpAdapter software rasterizer.");
                return Ok((warp_adapter, device, context, feature_level));
            }
            Err(err) => {
                log::error!("DXGI EnumWarpAdapter D3D11 device creation failed: {err:#}");
            }
        },
        Err(err) => {
            log::error!("DXGI EnumWarpAdapter failed: {err:#}");
        }
    }

    Err(anyhow!(
        "no compatible Direct3D 11 or WARP adapter found"
    ))
}

#[inline]
fn get_device(
    adapter: &IDXGIAdapter1,
    context: Option<*mut Option<ID3D11DeviceContext>>,
    feature_level: Option<*mut D3D_FEATURE_LEVEL>,
    debug_layer_available: bool,
) -> Result<ID3D11Device> {
    let mut device: Option<ID3D11Device> = None;
    let device_flags = if debug_layer_available {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_DEBUG
    } else {
        D3D11_CREATE_DEVICE_BGRA_SUPPORT
    };
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            device_flags,
            // 4x MSAA is required for Direct3D Feature Level 10.1 or better
            Some(&[
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_1,
            ]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            feature_level,
            context,
        )?;
    }
    let device = device.context("D3D11CreateDevice returned no device")?;
    let mut data = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
    unsafe {
        device
            .CheckFeatureSupport(
                D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
                &mut data as *mut _ as _,
                std::mem::size_of::<D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS>() as u32,
            )
            .context("Checking GPU device feature support")?;
    }
    if data
        .ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x
        .as_bool()
    {
        Ok(device)
    } else {
        Err(anyhow!(
            "Required feature StructuredBuffer is not supported by GPU/driver"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_FLAG_SOFTWARE;

    #[test]
    fn devices_made_ahead_bring_their_shaders() -> Result<()> {
        let devices = PendingDevices::start().wait()?;
        // The thread holds the cache from before it hands the devices over until the shaders
        // are made, so once the lock is free they are there.
        assert!(devices.shaders.lock().is_some());
        // Clones (every window's copy) share them.
        let window_copy = devices.clone();
        assert!(Arc::ptr_eq(&devices.shaders, &window_copy.shaders));
        Ok(())
    }

    /// Arke: what the last window left behind is given back, and the device goes on working for
    /// the next window.
    #[test]
    fn releasing_idle_memory_keeps_the_device() -> Result<()> {
        use gpui::{AtlasKey, DevicePixels, ImageId, PlatformAtlas, RenderImageParams, Size};
        use std::borrow::Cow;

        let devices = DirectXDevices::new()?;
        let key = AtlasKey::Image(RenderImageParams {
            image_id: ImageId(1),
            frame_index: 0,
        });
        let size = Size {
            width: DevicePixels(64),
            height: DevicePixels(64),
        };
        let mut pixels = || -> Result<Option<(Size<DevicePixels>, Cow<'static, [u8]>)>> {
            Ok(Some((size, Cow::Owned(vec![0u8; 64 * 64 * 4]))))
        };
        // A closed window's atlas.
        let atlas = crate::DirectXAtlas::new(&devices.device, &devices.device_context);
        atlas
            .get_or_insert_with(key.clone(), &mut pixels)?
            .context("no tile")?;
        drop(atlas);

        devices.release_idle_memory();
        // Again, with nothing left to give back.
        devices.release_idle_memory();
        unsafe { devices.device.GetDeviceRemovedReason() }?;

        // The next window's atlas on the same device.
        let atlas = crate::DirectXAtlas::new(&devices.device, &devices.device_context);
        atlas
            .get_or_insert_with(key, &mut pixels)?
            .context("no tile after the release")?;
        Ok(())
    }

    #[test]
    fn exclude_adapter_skips_hardware_and_ignores_software() {
        let mut excluded = Vec::new();
        // Zero LUID is ignored.
        assert!(!try_exclude_adapter_desc(
            &mut excluded,
            0,
            0x10DE,
            0x2504,
            0
        ));
        // Software flag set -> never excluded.
        assert!(!try_exclude_adapter_desc(
            &mut excluded,
            0x1001,
            0x10DE,
            0x2504,
            DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32,
        ));
        // Microsoft Basic Render Driver (0x1414:0x008C) promoted to Adapter 0 with Flags == 0 -> never excluded.
        assert!(!try_exclude_adapter_desc(
            &mut excluded,
            0x1002,
            0x1414,
            0x008C,
            0,
        ));
        assert!(excluded.is_empty());

        // Hardware dGPU is excluded once, duplicates return false.
        assert!(try_exclude_adapter_desc(
            &mut excluded,
            0xABCD_0001,
            0x10DE,
            0x2504,
            0,
        ));
        assert!(!try_exclude_adapter_desc(
            &mut excluded,
            0xABCD_0001,
            0x10DE,
            0x2504,
            0,
        ));
        assert_eq!(excluded, vec![0xABCD_0001]);
    }

    #[test]
    fn excluding_primary_hardware_adapter_steps_down_to_next_or_warp() -> Result<()> {
        let primary = DirectXDevices::new_avoiding(&[])?;
        let desc = unsafe { primary.adapter.GetDesc1() }?;
        let primary_luid = adapter_luid_key(desc.AdapterLuid);
        let primary_is_software =
            crate::is_software_adapter_desc(desc.VendorId, desc.DeviceId, desc.Flags);

        if primary_is_software {
            // `exclude_adapter` must refuse to exclude a software / WARP adapter.
            assert!(!exclude_adapter(&primary.adapter));
        }

        // Even when the primary LUID is passed to `new_avoiding`, we must still obtain a working
        // device (either next hardware adapter or WARP software adapter).
        let fallback = DirectXDevices::new_avoiding(&[primary_luid])?;
        let fallback_desc = unsafe { fallback.adapter.GetDesc1() }?;
        if !primary_is_software {
            assert_ne!(adapter_luid_key(fallback_desc.AdapterLuid), primary_luid);
        }

        // Also verify `EnumWarpAdapter` explicitly produces a software D3D11 device.
        let warp_adapter = unsafe { primary.dxgi_factory.EnumWarpAdapter::<IDXGIAdapter1>() }?;
        assert!(!exclude_adapter(&warp_adapter));
        let (warp_device, _ctx, _fl) = try_create_device_on_adapter(&warp_adapter, false)?;
        unsafe { warp_device.GetDeviceRemovedReason() }?;

        // Verify direct `D3D_DRIVER_TYPE_WARP` device creation (`S2C_FORCE_RENDER_BACKEND=warp`).
        let (_drv_warp_adapter, drv_warp_device, _drv_ctx, _drv_fl) =
            try_create_warp_driver_device(&primary.dxgi_factory, false)?;
        unsafe { drv_warp_device.GetDeviceRemovedReason() }?;
        Ok(())
    }

    #[test]
    fn progressive_recovery_backoff_schedule_and_interruptible_stop() {
        let total_ms: u64 = DEVICE_RECOVERY_BACKOFF_MS.iter().sum();
        assert_eq!(
            DEVICE_RECOVERY_BACKOFF_MS,
            &[0, 150, 250, 400, 600, 800, 1000, 1200, 1500, 2000, 2500]
        );
        assert_eq!(total_ms, 10_400);

        // Succeeds immediately on attempt 2 without panicking.
        let stop = AtomicBool::new(false);
        let mut attempts = 0usize;
        let recovered = try_to_recover_from_device_lost_until(&stop, || {
            attempts += 1;
            if attempts < 2 {
                Err(anyhow!("transient TDR"))
            } else {
                Ok(42)
            }
        })
        .unwrap();
        assert_eq!(recovered, 42);
        assert_eq!(attempts, 2);

        // Interrupts promptly without waiting 10.4s when `stop` is signaled.
        stop.store(true, Ordering::Release);
        let started = Instant::now();
        let err = try_to_recover_from_device_lost_until(&stop, || -> Result<()> {
            Err(anyhow!("still lost"))
        })
        .unwrap_err();
        assert!(started.elapsed() < Duration::from_millis(200));
        assert!(format!("{err:#}").contains("interrupted by shutdown"));
    }
}
