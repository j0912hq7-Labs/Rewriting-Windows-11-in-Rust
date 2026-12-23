//! S2C patch: the one answer to "does the software rasterizer draw on this
//! adapter?" (Argus issue 769).
//!
//! Windows lists `Microsoft Basic Render Driver` last on every machine, with
//! `DXGI_ADAPTER_FLAG_SOFTWARE` set. Where the display has no driver of its own
//! (a virtual machine, or a PC before its driver is installed) the same
//! rasterizer is also the first adapter: it then has outputs, and the flag is
//! clear. Reading the flag alone took that one for a graphics card: the log
//! said `software=false`, the settings offered it as a card, and the renderer
//! chose the paths meant for hardware, one of which ends the process inside
//! `d3d10warp.dll` (`begin_full_depth`).
use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_DESC1, DXGI_ADAPTER_FLAG_SOFTWARE};

const MICROSOFT: u32 = 0x1414;
const BASIC_RENDER_DRIVER: u32 = 0x008C;

pub(crate) fn is_software_adapter(desc: &DXGI_ADAPTER_DESC1) -> bool {
    desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
        || (desc.VendorId, desc.DeviceId) == (MICROSOFT, BASIC_RENDER_DRIVER)
}

/// The description of an adapter that does not exist, for tests.
#[cfg(test)]
pub(crate) fn described(vendor_id: u32, device_id: u32, flags: u32) -> DXGI_ADAPTER_DESC1 {
    DXGI_ADAPTER_DESC1 {
        VendorId: vendor_id,
        DeviceId: device_id,
        Flags: flags,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{described, is_software_adapter};
    use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE};

    #[test]
    fn the_basic_render_driver_is_software_with_and_without_the_flag() {
        let flag = DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32;
        assert!(is_software_adapter(&described(0x1414, 0x008C, flag)));
        assert!(is_software_adapter(&described(0x1414, 0x008C, 0)));
        // Another vendor's software adapter says so with the flag.
        assert!(is_software_adapter(&described(0x1AE0, 0xC0DE, flag)));
    }

    #[test]
    fn graphics_cards_and_other_microsoft_adapters_stay_hardware() {
        for (vendor, device) in [
            (0x10DE, 0x1234),
            (0x1002, 0x744C),
            (0x8086, 0xA7A0),
            // A card a virtual machine shares with its host.
            (0x1414, 0x008E),
            (0x1414, 0x008D),
            // The same device number from another vendor.
            (0x10DE, 0x008C),
        ] {
            assert!(!is_software_adapter(&described(vendor, device, 0)));
            assert!(!is_software_adapter(&described(
                vendor,
                device,
                DXGI_ADAPTER_FLAG_REMOTE.0 as u32,
            )));
        }
    }
}
