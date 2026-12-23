//! When a portable device was last plugged in, as Windows' device manager knows it (S2C): what was
//! opened on a device before is of no use once it was away, and it can be back, under the same
//! name, before anything here noticed.

use arke_core::wide;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_Interface_PropertyW, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_InstanceId, DEVPKEY_Device_LastArrivalDate, DEVPROP_TYPE_FILETIME, DEVPROPTYPE,
};
use windows::core::PCWSTR;

/// The most characters an instance id has (`MAX_DEVICE_ID_LEN`).
const MAX_ID: usize = 200;

/// When the device behind the interface `pnp_id` was last plugged in (a `FILETIME`); `None` while it
/// isn't there, or where Windows doesn't say. Asks Windows, not the device.
pub(super) fn last_arrival(pnp_id: &str) -> Option<u64> {
    let interface = wide(pnp_id);
    let (instance, arrival) = (DEVPKEY_Device_InstanceId, DEVPKEY_Device_LastArrivalDate);
    let mut kind = DEVPROPTYPE::default();
    let mut id = [0u16; MAX_ID + 1];
    let mut size = u32::try_from(size_of::<[u16; MAX_ID]>()).ok()?;
    // SAFETY: interface is NUL-terminated and outlives the call; id has room for `size` bytes, and
    // the character after them stays 0.
    let found = unsafe {
        CM_Get_Device_Interface_PropertyW(
            PCWSTR(interface.as_ptr()),
            &raw const instance,
            &raw mut kind,
            Some(id.as_mut_ptr().cast()),
            &raw mut size,
            0,
        )
    };
    if found != CR_SUCCESS {
        return None;
    }
    let mut node = 0u32;
    // SAFETY: id is NUL-terminated and outlives the call; node is a valid out pointer.
    let found =
        unsafe { CM_Locate_DevNodeW(&raw mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) };
    if found != CR_SUCCESS {
        return None;
    }
    let mut at = 0u64;
    let mut size = u32::try_from(size_of_val(&at)).ok()?;
    // SAFETY: the out pointers are valid, and `at` has the size it is said to have.
    let found = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &raw const arrival,
            &raw mut kind,
            Some((&raw mut at).cast()),
            &raw mut size,
            0,
        )
    };
    (found == CR_SUCCESS && kind == DEVPROP_TYPE_FILETIME).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
        CM_Get_Device_Interface_ListW,
    };
    use windows::core::GUID;

    /// `GUID_DEVINTERFACE_VOLUME`: every PC has some.
    const VOLUME: GUID = GUID::from_u128(0x53f5_630d_b6bf_11d0_94f2_00a0_c91e_fb8b);

    /// The interfaces of the volumes there are now.
    fn volumes() -> Vec<String> {
        let mut len = 0u32;
        let class = VOLUME;
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        // SAFETY: valid pointers that outlive the call; no device is named.
        let sized = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &raw mut len,
                &raw const class,
                PCWSTR::null(),
                present,
            )
        };
        assert_eq!(sized, CR_SUCCESS);
        let mut list = vec![0u16; len as usize];
        // SAFETY: as above; the call is told how long the list is.
        let listed = unsafe {
            CM_Get_Device_Interface_ListW(&raw const class, PCWSTR::null(), &mut list, present)
        };
        assert_eq!(listed, CR_SUCCESS);
        list.split(|&c| c == 0)
            .filter(|id| !id.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }

    #[test]
    fn windows_knows_when_a_device_arrived() {
        let volumes = volumes();
        let said: Vec<_> = volumes.iter().map(|id| last_arrival(id)).collect();
        // The year 2000 as a FILETIME: a plausible time, not some other number.
        let plausible = |at: &Option<u64>| at.is_some_and(|at| at > 125_911_584_000_000_000);
        assert!(said.iter().any(plausible), "{volumes:?}: {said:?}");
        // Nothing was plugged in since.
        let again: Vec<_> = volumes.iter().map(|id| last_arrival(id)).collect();
        assert_eq!(said, again);
    }

    #[test]
    fn a_device_that_is_not_there_never_arrived() {
        let phone = r"\\?\usb#vid_18d1&pid_4ee1#nobody#{6ac27878-a6fa-4155-ba85-f98f491d4f33}";
        assert_eq!(last_arrival(phone), None);
        assert_eq!(last_arrival(""), None);
    }
}
