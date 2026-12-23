//! Adapters and paired devices for the Bluetooth flyout, through a dynamically loaded
//! `BluetoothApis.dll`. The driver may take a while to answer, so a worker asks; it leaves what
//! it [`found`] and tells the window with [`WM_S2C_BLUETOOTH`].

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;

use super::super::ffi::{
    self, FreeLibrary, GetProcAddress, HWND, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    PostMessageW, SYSTEMTIME, WM_APP, wide,
};

/// [`found`] has something.
pub(super) const WM_S2C_BLUETOOTH: u32 = WM_APP + 0x275;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Device {
    address: u64,
    pub(super) name: String,
    pub(super) connected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Bluetooth {
    /// Adapters that are there and switched on.
    pub(super) radios: u32,
    /// The Bluetooth support service (`bthserv`) runs.
    pub(super) service: bool,
    pub(super) devices: Vec<Device>,
}

static FOUND: Mutex<Option<Bluetooth>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub(super) fn found() -> Option<Bluetooth> {
    FOUND.lock().take()
}

/// Asks for adapters and devices, for the flyout window.
pub(super) fn refresh(flyout: HWND) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let flyout = flyout as usize;
    let started = std::thread::Builder::new()
        .name("s2c-bluetooth".into())
        .spawn(move || {
            *FOUND.lock() = Some(query());
            BUSY.store(false, Ordering::Release);
            // SAFETY: a message without pointers to this program's window; it may be gone.
            let _ = unsafe { PostMessageW(flyout as HWND, WM_S2C_BLUETOOTH, 0, 0) };
        });
    if let Err(error) = started {
        BUSY.store(false, Ordering::Release);
        log::error!("s2c-shell: no worker for the Bluetooth flyout: {error}");
    }
}

/// One row per device: with two adapters Windows lists a device that is paired with both twice.
/// Connected ones first.
fn sorted(list: Vec<Device>) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::with_capacity(list.len());
    for device in list {
        match out.iter_mut().find(|other| other.address == device.address) {
            Some(other) => other.connected |= device.connected,
            None => out.push(device),
        }
    }
    out.sort_by_cached_key(|device| (!device.connected, device.name.to_lowercase()));
    out
}

fn query() -> Bluetooth {
    #[repr(C)]
    struct BtFindRadioParams {
        dw_size: u32,
    }
    #[repr(C)]
    struct BtDeviceSearchParams {
        dw_size: u32,
        f_return_authenticated: i32,
        f_return_remembered: i32,
        f_return_unknown: i32,
        f_return_connected: i32,
        f_issue_inquiry: i32,
        c_timeout_multiplier: u8,
        h_radio: *mut c_void,
    }
    #[repr(C)]
    struct BtDeviceInfo {
        dw_size: u32,
        address: u64,
        ul_class_of_device: u32,
        f_connected: i32,
        f_remembered: i32,
        f_authenticated: i32,
        st_last_seen: SYSTEMTIME,
        st_last_used: SYSTEMTIME,
        sz_name: [u16; 248],
    }

    let dll = wide("BluetoothApis.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let service = super::service_runs("bthserv");
    if hmod.is_null() {
        return Bluetooth {
            service,
            ..Bluetooth::default()
        };
    }
    let mut radios = 0u32;
    let mut devices = Vec::new();
    unsafe {
        type FindFirstRadioFn =
            unsafe extern "system" fn(*const BtFindRadioParams, *mut *mut c_void) -> *mut c_void;
        type FindNextRadioFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
        type FindCloseFn = unsafe extern "system" fn(*mut c_void) -> i32;
        type FindFirstDevFn = unsafe extern "system" fn(
            *const BtDeviceSearchParams,
            *mut BtDeviceInfo,
        ) -> *mut c_void;
        type FindNextDevFn = unsafe extern "system" fn(*mut c_void, *mut BtDeviceInfo) -> i32;

        let p_fr = GetProcAddress(hmod, c"BluetoothFindFirstRadio".as_ptr());
        let p_nr = GetProcAddress(hmod, c"BluetoothFindNextRadio".as_ptr());
        let p_cr = GetProcAddress(hmod, c"BluetoothFindRadioClose".as_ptr());
        let p_fd = GetProcAddress(hmod, c"BluetoothFindFirstDevice".as_ptr());
        let p_nd = GetProcAddress(hmod, c"BluetoothFindNextDevice".as_ptr());
        let p_cd = GetProcAddress(hmod, c"BluetoothFindDeviceClose".as_ptr());

        if !p_fr.is_null() && !p_nr.is_null() && !p_cr.is_null() {
            let find_first_r: FindFirstRadioFn = std::mem::transmute(p_fr);
            let find_next_r: FindNextRadioFn = std::mem::transmute(p_nr);
            let close_r: FindCloseFn = std::mem::transmute(p_cr);
            let params = BtFindRadioParams {
                dw_size: size_of::<BtFindRadioParams>() as u32,
            };
            let mut hradio: *mut c_void = null_mut();
            let hfind = find_first_r(&params, &mut hradio);
            if !hfind.is_null() {
                loop {
                    radios += 1;
                    if !hradio.is_null() {
                        let _ = ffi::CloseHandle(hradio);
                    }
                    hradio = null_mut();
                    if find_next_r(hfind, &mut hradio) == 0 {
                        break;
                    }
                }
                let _ = close_r(hfind);
            }
        }
        if !p_fd.is_null() && !p_nd.is_null() && !p_cd.is_null() {
            let find_first_d: FindFirstDevFn = std::mem::transmute(p_fd);
            let find_next_d: FindNextDevFn = std::mem::transmute(p_nd);
            let close_d: FindCloseFn = std::mem::transmute(p_cd);
            let sp = BtDeviceSearchParams {
                dw_size: size_of::<BtDeviceSearchParams>() as u32,
                f_return_authenticated: 1,
                f_return_remembered: 1,
                f_return_unknown: 0,
                f_return_connected: 1,
                f_issue_inquiry: 0,
                c_timeout_multiplier: 1,
                h_radio: null_mut(),
            };
            let mut info: BtDeviceInfo = std::mem::zeroed();
            info.dw_size = size_of::<BtDeviceInfo>() as u32;
            let hfind = find_first_d(&sp, &mut info);
            if !hfind.is_null() {
                loop {
                    let name = ffi::from_wide_nul(&info.sz_name);
                    if !name.is_empty() {
                        devices.push(Device {
                            address: info.address,
                            name,
                            connected: info.f_connected != 0,
                        });
                    }
                    if devices.len() >= 64 || find_next_d(hfind, &mut info) == 0 {
                        break;
                    }
                }
                let _ = close_d(hfind);
            }
        }
        let _ = FreeLibrary(hmod);
    }
    Bluetooth {
        radios,
        service,
        devices: sorted(devices),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_paired_with_two_adapters_is_one_row_and_connected_ones_come_first() {
        let device = |address: u64, name: &str, connected: bool| Device {
            address,
            name: name.into(),
            connected,
        };
        let rows = sorted(vec![
            device(1, "mouse", false),
            device(2, "Headset", false),
            device(3, "Keyboard", true),
            device(2, "Headset", true),
            // Another one of the same name is a device of its own.
            device(4, "Mouse", false),
        ]);
        let rows: Vec<_> = rows.iter().map(|d| (d.address, d.connected)).collect();
        assert_eq!(rows, [(2, true), (3, true), (1, false), (4, false)]);
    }
}
