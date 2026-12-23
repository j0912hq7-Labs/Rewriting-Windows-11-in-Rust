//! R3 (Bug 10): Win7-style bottom-right Network / Wi-Fi list flyout.
//! OWNER: taskbar team. Internal to taskbar.rs / flyouts.rs.
//!
//! - `wlanapi.dll` / `iphlpapi.dll` are loaded dynamically (`LoadLibraryExW(SYSTEM32)`), never
//!   imported: the PE gate allows no new static DLLs and no delay imports.
//! - Every WLAN / IP Helper call runs on a worker thread; results are queued in [`PENDING`] and
//!   announced to the flyout window with [`WM_S2C_NET_UPDATE`]. Painting only reads UI state.
//! - A scan makes some adapters leave their connection for a moment: while one is connected only
//!   the user's [刷新] starts one ([`may_scan`]).
//! - Secured networks without a saved profile get an inline password dialog (masked edit +
//!   "显示字符"), then `WlanSetProfile` (WPA/WPA2/WPA3-Personal, WEP, open/OWE XML) + `WlanConnect`.

mod identity;
mod windows_panel;

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicUsize, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use s2c_ipc_contract::ThemeTokens;
use windows::core::GUID;

use super::ffi::{
    CreatePen, CreateSolidBrush, CreateWindowExW, DT_CENTER, DT_LEFT, DT_RIGHT, DeleteObject,
    DestroyWindow, Ellipse, FW_NORMAL, FW_SEMIBOLD, FillRect, FreeLibrary, GetModuleHandleW,
    GetProcAddress, GetWindowTextW, HDC, HFONT, HMODULE, HWND, InvalidateRect, IsWindow,
    LOAD_LIBRARY_SEARCH_SYSTEM32, LPARAM, LRESULT, LineTo, LoadLibraryExW, MoveToEx, PS_SOLID,
    PostMessageW, RECT, SelectObject, SendMessageW, SetFocus, SetTextColor, SetWindowLongPtrW,
    WM_APP, WPARAM, WS_CHILD, WS_TABSTOP, WS_VISIBLE, draw_text_line, draw_text_wrapped,
    fill_round_rect, make_font, make_icon_font, shell_launch, wide,
};
use super::flyouts::{self, FlyoutKind};
use super::l10n::tr;
use super::l10n_r3_taskbar::tr_ssid;
use identity::{NetKey, Security, sort_dedup};

/// Worker results are queued; the flyout drains them on this message.
pub const WM_S2C_NET_UPDATE: u32 = WM_APP + 0x270;
/// Password edit: Enter.
pub const WM_S2C_NET_PWD_SUBMIT: u32 = WM_APP + 0x271;
/// Password edit: Esc.
pub const WM_S2C_NET_PWD_CANCEL: u32 = WM_APP + 0x272;
/// Windows' own panel did not open: show the list here.
const WM_S2C_NET_FALLBACK: u32 = WM_APP + 0x273;

const WM_SETFONT: u32 = 0x0030;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const EM_LIMITTEXT: u32 = 0x00C5;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;
const ES_PASSWORD: u32 = 0x0020;
const ES_AUTOHSCROLL: u32 = 0x0080;
const GWLP_WNDPROC: i32 = -4;
const PASSWORD_CHAR: usize = 0x25CF; // ●

const FLYOUT_W_DIP: i32 = 332;
const FLYOUT_H_DIP: i32 = 400;
const HEADER_DIP: i32 = 64;
const FOOTER_DIP: i32 = 76;
const ROW_DIP: i32 = 46;
const ROW_SEL_DIP: i32 = 84;
const STATUS_DIP: i32 = 24;
const ERROR_RED: u32 = 0x0030_30D0; // COLORREF RGB(208, 48, 48)

#[link(name = "user32")]
unsafe extern "system" {
    fn CallWindowProcW(
        prev: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        hwnd: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> LRESULT;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetBkColor(hdc: HDC, color: u32) -> u32;
    fn Arc(hdc: HDC, l: i32, t: i32, r: i32, b: i32, x1: i32, y1: i32, x2: i32, y2: i32) -> i32;
}

fn s(dpi: i32, dip: i32) -> i32 {
    (dip * dpi + 48) / 96
}

// ───────────────────────────── Model ─────────────────────────────

/// One visible SSID (after [`sort_dedup`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WifiNet {
    pub ssid: String,
    pub ssid_bytes: Vec<u8>,
    /// `wlanSignalQuality` 0..=100.
    pub signal: u32,
    pub secured: bool,
    /// `DOT11_AUTH_ALGORITHM`.
    pub auth: u32,
    /// `DOT11_CIPHER_ALGORITHM`.
    pub cipher: u32,
    pub connected: bool,
    /// Saved profile name (`WLAN_AVAILABLE_NETWORK_HAS_PROFILE`).
    pub profile: Option<String>,
    /// Interface that reported the network.
    pub iface: GUID,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WlanState {
    /// Not probed yet.
    #[default]
    Unknown,
    /// `wlanapi.dll` missing or no WLAN interface.
    NoAdapter,
    /// `WlanOpenHandle` failed (WlanSvc stopped / disabled).
    ServiceOff,
    /// Windows 11 24H2/29716 Location Privacy refused `WlanGetAvailableNetworkList` (`ERROR_ACCESS_DENIED`).
    /// Adapted from `The-Rustceeans/WinRust` (`plugins/topbar/src/fly/radio.rs`, MIT / Apache-2.0,
    /// Copyright (c) 2026 Lemxy) and `gelenmedya/rustyfiles` (`crates/rf-win/src/sysstatus/wifi.rs`,
    /// MIT, Copyright (c) 2026 Özer Güzel).
    LocationDenied,
    Ready,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EthState {
    #[default]
    None,
    Unplugged,
    Connected,
}

#[derive(Clone, Debug, Default)]
pub struct NetSnapshot {
    pub wlan: WlanState,
    pub networks: Vec<WifiNet>,
    pub eth: EthState,
    /// A Wi-Fi interface is up (IP Helper view, independent of WlanSvc).
    pub wifi_up: bool,
    /// Wi-Fi generation label (e.g. `"Wi-Fi 6"`) for the active WLAN association when known.
    pub connected_phy_gen: Option<&'static str>,
    /// Every Wi-Fi radio is switched off.
    pub radio_off: bool,
    /// Neither Wi-Fi nor Ethernet, yet Windows is on a network: a phone, a modem.
    pub other_net: bool,
}

impl NetSnapshot {
    pub fn connected_wifi(&self) -> Option<&WifiNet> {
        self.networks.iter().find(|n| n.connected)
    }

    /// The running Wi-Fi connection as text, such as `"Home (Wi-Fi 6)"`.
    fn connected_name(&self) -> Option<String> {
        let net = self.connected_wifi()?;
        Some(match self.connected_phy_gen {
            Some(phy_gen) => format!("{} ({phy_gen})", net.ssid),
            None => net.ssid.clone(),
        })
    }

    /// What the network button shows for it. Location privacy can hide the connection's name and
    /// signal (WinRust #174): it is a connection all the same, not the red cross.
    fn glyph(&self) -> NetGlyph {
        if let Some(net) = self.connected_wifi() {
            NetGlyph::Wifi(match net.signal {
                0..=24 => 1,
                25..=49 => 2,
                50..=74 => 3,
                _ => 4,
            })
        } else if self.wifi_up {
            NetGlyph::Wifi(4)
        } else if self.eth == EthState::Connected || self.other_net {
            NetGlyph::Ethernet
        } else {
            NetGlyph::Offline(self.wlan != WlanState::NoAdapter)
        }
    }
}

/// 0..=5 bars for the list glyph.
pub fn signal_bars(quality: u32) -> u8 {
    match quality {
        0 => 0,
        1..=19 => 1,
        20..=39 => 2,
        40..=59 => 3,
        60..=79 => 4,
        _ => 5,
    }
}

// ───────────────────────────── Profiles ─────────────────────────────

/// WLAN profile flavours we can create without enterprise (802.1X) credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileAuth {
    Open,
    Owe,
    Wep,
    WpaPsk,
    Wpa2Psk,
    Wpa3Sae,
}

impl ProfileAuth {
    pub const fn needs_key(self) -> bool {
        !matches!(self, Self::Open | Self::Owe)
    }
}

/// Maps `DOT11_AUTH_ALGORITHM` / `DOT11_CIPHER_ALGORITHM` to a personal profile kind
/// (`None` = enterprise / unsupported). WPA3-Enterprise is 8 (192 bit) and 11, not personal: only
/// 4, 7 and 9 ask for a password, as in WinRust's answer to its #1339 (PR #1357, 94450a34).
pub fn profile_auth_for(auth: u32, cipher: u32, secured: bool) -> Option<ProfileAuth> {
    const WEP_CIPHERS: [u32; 3] = [1, 5, 0x101];
    match auth {
        1 if secured || WEP_CIPHERS.contains(&cipher) => Some(ProfileAuth::Wep),
        1 => Some(ProfileAuth::Open),
        2 => Some(ProfileAuth::Wep),
        4 => Some(ProfileAuth::WpaPsk),
        7 => Some(ProfileAuth::Wpa2Psk),
        9 => Some(ProfileAuth::Wpa3Sae),
        10 => Some(ProfileAuth::Owe),
        0 if !secured => Some(ProfileAuth::Open),
        _ => None,
    }
}

/// Escapes the five XML special characters.
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// Builds a `WLANProfile` v1 XML for `WlanSetProfile`.
pub fn build_profile_xml(ssid_bytes: &[u8], name: &str, kind: ProfileAuth, cipher: u32, key: Option<&str>) -> String {
    use std::fmt::Write as _;
    let hex = ssid_bytes.iter().fold(String::with_capacity(ssid_bytes.len() * 2), |mut acc, b| {
        let _ = write!(acc, "{b:02X}");
        acc
    });
    let name_x = xml_escape(name);
    let (auth, enc) = match kind {
        ProfileAuth::Open => ("open", "none"),
        ProfileAuth::Owe => ("OWE", "AES"),
        ProfileAuth::Wep => ("open", "WEP"),
        ProfileAuth::WpaPsk => ("WPAPSK", if cipher == 2 { "TKIP" } else { "AES" }),
        ProfileAuth::Wpa2Psk => ("WPA2PSK", if cipher == 2 { "TKIP" } else { "AES" }),
        ProfileAuth::Wpa3Sae => ("WPA3SAE", "AES"),
    };
    let shared = match (kind.needs_key(), key) {
        (true, Some(k)) => {
            // 64 hex digits are the key itself, not a passphrase; only WPA3 knows no such key.
            let raw = kind == ProfileAuth::Wep || (kind != ProfileAuth::Wpa3Sae && k.len() == 64);
            let key_type = if raw { "networkKey" } else { "passPhrase" };
            format!(
                "<sharedKey><keyType>{key_type}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
                xml_escape(k)
            )
        }
        _ => String::new(),
    };
    format!(
        "<?xml version=\"1.0\"?>\
<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
<name>{name_x}</name>\
<SSIDConfig><SSID><hex>{hex}</hex></SSID></SSIDConfig>\
<connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
<MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption>\
<useOneX>false</useOneX></authEncryption>{shared}</security></MSM>\
</WLANProfile>"
    )
}

/// Validates a key for `kind`; `Err` carries the l10n key of the message.
pub fn validate_key(kind: ProfileAuth, key: &str) -> Result<(), &'static str> {
    let hex = |k: &str| k.chars().all(|c| c.is_ascii_hexdigit());
    let printable = |k: &str| k.chars().all(|c| (' '..='~').contains(&c));
    if kind.needs_key() && key.is_empty() {
        return Err("r3t.net.key_empty");
    }
    match kind {
        ProfileAuth::Open | ProfileAuth::Owe => Ok(()),
        ProfileAuth::Wep => {
            let ok = (matches!(key.len(), 5 | 13) && printable(key)) || (matches!(key.len(), 10 | 26) && hex(key));
            if ok { Ok(()) } else { Err("r3t.net.key_invalid_wep") }
        }
        ProfileAuth::WpaPsk | ProfileAuth::Wpa2Psk => {
            let ok = ((8..=63).contains(&key.len()) && printable(key)) || (key.len() == 64 && hex(key));
            if ok { Ok(()) } else { Err("r3t.net.key_invalid_wpa") }
        }
        ProfileAuth::Wpa3Sae => {
            if (1..=128).contains(&key.chars().count()) { Ok(()) } else { Err("r3t.net.key_invalid_wpa") }
        }
    }
}

/// Overwrites a secret before it is freed.
fn wipe_string(s: String) {
    let mut v = s.into_bytes();
    v.fill(0);
    std::hint::black_box(&v);
}

fn wipe_wide(mut v: Vec<u16>) {
    v.fill(0);
    std::hint::black_box(&v);
}

// ───────────────────────────── Geometry ─────────────────────────────

/// Flyout rectangle: ~332×400 DIP, anchored bottom-right inside the work area (8 DIP margin),
/// clamped to the work area on tiny screens.
pub fn flyout_rect(work: RECT, dpi: i32) -> RECT {
    let margin = s(dpi, 8);
    let avail_w = (work.right - work.left - 2 * margin).max(1);
    let avail_h = (work.bottom - work.top - 2 * margin).max(1);
    let w = s(dpi, FLYOUT_W_DIP).min(avail_w);
    let h = s(dpi, FLYOUT_H_DIP).min(avail_h);
    let right = work.right - margin;
    let bottom = work.bottom - margin;
    RECT { left: (right - w).max(work.left), top: (bottom - h).max(work.top), right, bottom }
}

// ───────────────────────────── Dynamic WLAN API ─────────────────────────────

#[repr(C)]
#[derive(Clone, Copy)]
struct Dot11Ssid {
    len: u32,
    ssid: [u8; 32],
}

#[repr(C)]
struct WlanInterfaceInfo {
    guid: GUID,
    desc: [u16; 256],
    state: u32,
}

#[repr(C)]
struct WlanInterfaceInfoList {
    count: u32,
    index: u32,
    items: [WlanInterfaceInfo; 1],
}

#[repr(C)]
struct WlanAvailableNetwork {
    profile: [u16; 256],
    ssid: Dot11Ssid,
    bss_type: u32,
    n_bssids: u32,
    connectable: i32,
    not_connectable_reason: u32,
    n_phy: u32,
    phy: [u32; 8],
    more_phy: i32,
    signal: u32,
    security: i32,
    auth: u32,
    cipher: u32,
    flags: u32,
    reserved: u32,
}

#[repr(C)]
struct WlanAvailableNetworkList {
    count: u32,
    index: u32,
    items: [WlanAvailableNetwork; 1],
}

#[repr(C)]
struct WlanConnectionParameters {
    mode: u32,
    profile: *const u16,
    ssid: *const Dot11Ssid,
    bssid_list: *const c_void,
    bss_type: u32,
    flags: u32,
}

const WLAN_AVAILABLE_NETWORK_CONNECTED: u32 = 0x1;
const WLAN_AVAILABLE_NETWORK_HAS_PROFILE: u32 = 0x2;
const WLAN_INTERFACE_STATE_CONNECTED: u32 = 1;
const WLAN_INTF_OPCODE_RADIO_STATE: u32 = 4;
const WLAN_INTF_OPCODE_CURRENT_CONNECTION: u32 = 7;
const ERROR_ACCESS_DENIED: u32 = 5;

/// `WLAN_RADIO_STATE`: index, software and hardware switch of each PHY (1 on, 2 off).
#[repr(C)]
#[derive(Clone, Copy)]
struct WlanRadioState {
    count: u32,
    phys: [[u32; 3]; 64],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WlanAssociationAttributes {
    ssid: Dot11Ssid,
    bss_type: u32,
    bssid: [u8; 6],
    phy_type: u32,
    phy_index: u32,
    signal_quality: u32,
    rx_rate: u32,
    tx_rate: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WlanSecurityAttributes {
    security_enabled: i32,
    one_x_enabled: i32,
    auth: u32,
    cipher: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WlanConnectionAttributes {
    state: u32,
    mode: u32,
    profile_name: [u16; 256],
    assoc: WlanAssociationAttributes,
    security: WlanSecurityAttributes,
}

type OpenFn = unsafe extern "system" fn(u32, *mut c_void, *mut u32, *mut *mut c_void) -> u32;
type CloseFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> u32;
type EnumFn = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut WlanInterfaceInfoList) -> u32;
type ScanFn = unsafe extern "system" fn(*mut c_void, *const GUID, *const c_void, *const c_void, *mut c_void) -> u32;
type ListFn = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut *mut WlanAvailableNetworkList) -> u32;
type QueryIntfFn = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *mut c_void, *mut u32, *mut *mut c_void, *mut u32) -> u32;
type FreeFn = unsafe extern "system" fn(*mut c_void);
type ConnFn = unsafe extern "system" fn(*mut c_void, *const GUID, *const WlanConnectionParameters, *mut c_void) -> u32;
type DiscFn = unsafe extern "system" fn(*mut c_void, *const GUID, *mut c_void) -> u32;
type SetProfileFn = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const u16, *const u16, i32, *mut c_void, *mut u32) -> u32;
type DelProfileFn = unsafe extern "system" fn(*mut c_void, *const GUID, *const u16, *mut c_void) -> u32;

struct WlanApi {
    hmod: HMODULE,
    open: OpenFn,
    close: CloseFn,
    enum_if: EnumFn,
    scan: ScanFn,
    list: ListFn,
    query_intf: Option<QueryIntfFn>,
    free: FreeFn,
    connect: ConnFn,
    disconnect: DiscFn,
    set_profile: SetProfileFn,
    delete_profile: DelProfileFn,
}

impl Drop for WlanApi {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.hmod);
        }
    }
}

fn proc_addr(hmod: HMODULE, name: &std::ffi::CStr) -> Option<*const c_void> {
    let p = unsafe { GetProcAddress(hmod, name.as_ptr()) };
    (!p.is_null()).then_some(p)
}

impl WlanApi {
    fn load() -> Option<Self> {
        let dll = wide("wlanapi.dll");
        let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if hmod.is_null() {
            return None;
        }
        let get = || -> Option<Self> {
            // SAFETY: every `proc_addr` result is non-null, comes from the System32 `wlanapi.dll`
            // module kept alive by `self.hmod`, and matches the documented Windows WLAN API ABI.
            unsafe {
                Some(Self {
                    hmod,
                    open: std::mem::transmute::<*const c_void, OpenFn>(proc_addr(hmod, c"WlanOpenHandle")?),
                    close: std::mem::transmute::<*const c_void, CloseFn>(proc_addr(hmod, c"WlanCloseHandle")?),
                    enum_if: std::mem::transmute::<*const c_void, EnumFn>(proc_addr(hmod, c"WlanEnumInterfaces")?),
                    scan: std::mem::transmute::<*const c_void, ScanFn>(proc_addr(hmod, c"WlanScan")?),
                    list: std::mem::transmute::<*const c_void, ListFn>(proc_addr(hmod, c"WlanGetAvailableNetworkList")?),
                    query_intf: proc_addr(hmod, c"WlanQueryInterface")
                        .map(|p| std::mem::transmute::<*const c_void, QueryIntfFn>(p)),
                    free: std::mem::transmute::<*const c_void, FreeFn>(proc_addr(hmod, c"WlanFreeMemory")?),
                    connect: std::mem::transmute::<*const c_void, ConnFn>(proc_addr(hmod, c"WlanConnect")?),
                    disconnect: std::mem::transmute::<*const c_void, DiscFn>(proc_addr(hmod, c"WlanDisconnect")?),
                    set_profile: std::mem::transmute::<*const c_void, SetProfileFn>(proc_addr(hmod, c"WlanSetProfile")?),
                    delete_profile: std::mem::transmute::<*const c_void, DelProfileFn>(proc_addr(hmod, c"WlanDeleteProfile")?),
                })
            }
        };
        let api = get();
        if api.is_none() {
            unsafe {
                let _ = FreeLibrary(hmod);
            }
        }
        api
    }

    fn session(&self) -> Option<WlanSession<'_>> {
        let (mut ver, mut h) = (0u32, null_mut());
        // WLAN_API_VERSION_2_0
        let rc = unsafe { (self.open)(2, null_mut(), &mut ver, &mut h) };
        (rc == 0 && !h.is_null()).then_some(WlanSession { api: self, h })
    }
}

struct WlanSession<'a> {
    api: &'a WlanApi,
    h: *mut c_void,
}

impl Drop for WlanSession<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = (self.api.close)(self.h, null_mut());
        }
    }
}

fn utf16_z(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

impl WlanSession<'_> {
    /// `(guid, isState)` of every WLAN interface.
    fn interfaces(&self) -> Vec<(GUID, u32)> {
        let mut list: *mut WlanInterfaceInfoList = null_mut();
        if unsafe { (self.api.enum_if)(self.h, null_mut(), &mut list) } != 0 || list.is_null() {
            return Vec::new();
        }
        let count = unsafe { (*list).count } as usize;
        let base = unsafe { std::ptr::addr_of!((*list).items).cast::<WlanInterfaceInfo>() };
        let out = (0..count.min(16))
            .map(|i| unsafe {
                let it = &*base.add(i);
                (it.guid, it.state)
            })
            .collect();
        unsafe { (self.api.free)(list.cast()) };
        out
    }

    /// Whether a scan began.
    fn scan(&self, guid: &GUID) -> bool {
        unsafe { (self.api.scan)(self.h, guid, null(), null(), null_mut()) == 0 }
    }

    /// One fixed structure of `WlanQueryInterface`.
    fn query<T: Copy>(&self, guid: &GUID, opcode: u32) -> Option<T> {
        let query = self.api.query_intf?;
        let mut size = 0u32;
        let mut data: *mut c_void = null_mut();
        // SAFETY: dynamic WlanQueryInterface call on valid handle/guid; buffer freed with WlanFreeMemory below.
        let rc = unsafe {
            query(
                self.h,
                guid,
                opcode,
                null_mut(),
                &raw mut size,
                &raw mut data,
                null_mut(),
            )
        };
        if rc != 0 || data.is_null() {
            return None;
        }
        let value = (size as usize >= size_of::<T>()).then(|| {
            // SAFETY: the buffer holds at least a `T`, a plain C structure for this opcode.
            unsafe { data.cast::<T>().read_unaligned() }
        });
        // SAFETY: `data` was allocated by WlanQueryInterface and freed once here.
        unsafe { (self.api.free)(data) };
        value
    }

    /// Whether Wi-Fi is switched off on this adapter.
    fn radio_off(&self, guid: &GUID) -> bool {
        let state: Option<WlanRadioState> = self.query(guid, WLAN_INTF_OPCODE_RADIO_STATE);
        state.is_some_and(|state| {
            let phys = &state.phys[..(state.count as usize).min(64)];
            !phys.is_empty()
                && phys
                    .iter()
                    .all(|[_, software, hardware]| *software == 2 || *hardware == 2)
        })
    }

    /// Active Wi-Fi association via `WlanQueryInterface(wlan_intf_opcode_current_connection)`,
    /// avoiding `WlanScan` and succeeding even when the scan list omits the connected SSID.
    /// Adapted from `The-Rustceeans/WinRust` (`plugins/topbar/src/fly/radio.rs`, MIT / Apache-2.0,
    /// Copyright (c) 2026 Lemxy) and `gelenmedya/rustyfiles` (`crates/rf-win/src/sysstatus/wifi.rs`,
    /// MIT, Copyright (c) 2026 Özer Güzel).
    fn current_connection(&self, guid: &GUID) -> Option<(WifiNet, Option<&'static str>)> {
        let attrs: WlanConnectionAttributes =
            self.query(guid, WLAN_INTF_OPCODE_CURRENT_CONNECTION)?;
        let len = (attrs.assoc.ssid.len as usize).min(32);
        if attrs.state != WLAN_INTERFACE_STATE_CONNECTED || len == 0 {
            return None;
        }
        let bytes = attrs.assoc.ssid.ssid[..len].to_vec();
        let profile = utf16_z(&attrs.profile_name);
        Some((
            WifiNet {
                ssid: identity::label(&bytes),
                ssid_bytes: bytes,
                signal: attrs.assoc.signal_quality.min(100),
                secured: attrs.security.security_enabled != 0,
                auth: attrs.security.auth,
                cipher: attrs.security.cipher,
                connected: true,
                profile: (!profile.is_empty()).then_some(profile),
                iface: *guid,
            },
            generation_of_phy(attrs.assoc.phy_type),
        ))
    }

    /// Whether the adapter is on this network.
    fn is_on(&self, net: &WifiNet) -> bool {
        self.interfaces().contains(&(net.iface, WLAN_INTERFACE_STATE_CONNECTED))
            // Windows may refuse to tell the name; it was asked for this one.
            && self
                .current_connection(&net.iface)
                .is_none_or(|(now, _)| now.ssid_bytes == net.ssid_bytes)
    }

    fn networks(&self, guid: &GUID) -> Result<Vec<WifiNet>, u32> {
        let mut nl: *mut WlanAvailableNetworkList = null_mut();
        // SAFETY: dynamic WlanGetAvailableNetworkList call; buffer freed below on success.
        let rc = unsafe { (self.api.list)(self.h, guid, 0, null_mut(), &mut nl) };
        if rc != 0 || nl.is_null() {
            return Err(if rc != 0 { rc } else { 1 });
        }
        let count = unsafe { (*nl).count } as usize;
        let base = unsafe { std::ptr::addr_of!((*nl).items).cast::<WlanAvailableNetwork>() };
        let mut out = Vec::with_capacity(count.min(256));
        for i in 0..count.min(256) {
            let it = unsafe { &*base.add(i) };
            let len = (it.ssid.len as usize).min(32);
            let bytes = it.ssid.ssid[..len].to_vec();
            let has_profile = it.flags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0;
            out.push(WifiNet {
                ssid: identity::label(&bytes),
                ssid_bytes: bytes,
                signal: it.signal.min(100),
                secured: it.security != 0,
                auth: it.auth,
                cipher: it.cipher,
                connected: it.flags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                profile: has_profile.then(|| utf16_z(&it.profile)).filter(|p| !p.is_empty()),
                iface: *guid,
            });
        }
        unsafe { (self.api.free)(nl.cast()) };
        Ok(out)
    }

    fn connect(&self, guid: &GUID, profile: &str, ssid_bytes: &[u8]) -> u32 {
        let mut ssid = Dot11Ssid { len: ssid_bytes.len().min(32) as u32, ssid: [0; 32] };
        ssid.ssid[..ssid.len as usize].copy_from_slice(&ssid_bytes[..ssid.len as usize]);
        let pw = wide(profile);
        let params = WlanConnectionParameters {
            mode: 0, // wlan_connection_mode_profile
            profile: pw.as_ptr(),
            ssid: &raw const ssid,
            bssid_list: null(),
            bss_type: 1, // dot11_BSS_type_infrastructure
            flags: 0,
        };
        unsafe { (self.api.connect)(self.h, guid, &raw const params, null_mut()) }
    }

    fn disconnect(&self, guid: &GUID) -> u32 {
        unsafe { (self.api.disconnect)(self.h, guid, null_mut()) }
    }

    /// Saves a new profile and never replaces one. `Ok(())` or `Err((rc, reason))`.
    fn set_profile(&self, guid: &GUID, xml: &[u16]) -> Result<(), (u32, u32)> {
        let mut reason = 0u32;
        // Flags 0 = all-user profile; fall back to a per-user profile (WLAN_PROFILE_USER = 2).
        let mut rc = unsafe {
            (self.api.set_profile)(
                self.h,
                guid,
                0,
                xml.as_ptr(),
                null(),
                0,
                null_mut(),
                &mut reason,
            )
        };
        if rc == ERROR_ACCESS_DENIED {
            rc = unsafe {
                (self.api.set_profile)(
                    self.h,
                    guid,
                    2,
                    xml.as_ptr(),
                    null(),
                    0,
                    null_mut(),
                    &mut reason,
                )
            };
        }
        if rc == 0 { Ok(()) } else { Err((rc, reason)) }
    }

    fn delete_profile(&self, guid: &GUID, name: &str) {
        let w = wide(name);
        unsafe {
            let _ = (self.api.delete_profile)(self.h, guid, w.as_ptr(), null_mut());
        }
    }
}

// ───────────────────────────── IP Helper (Ethernet / link state) ─────────────────────────────

#[derive(Clone, Copy, Debug, Default)]
struct LinkProbe {
    eth: EthState,
    wifi_present: bool,
    wifi_up: bool,
}

/// Physical Ethernet / Wi-Fi link state via dynamic `iphlpapi!GetIfTable2`.
fn probe_links() -> LinkProbe {
    // x64 MIB_IF_ROW2 (1352 bytes): Type +1128, InterfaceAndOperStatusFlags +1152 (bit0 =
    // HardwareInterface), OperStatus +1156, MediaConnectState +1164; rows start at +8.
    const ROW: usize = 1352;
    const OFF_TYPE: usize = 1128;
    const OFF_FLAGS: usize = 1152;
    const OFF_OPER: usize = 1156;
    const OFF_MEDIA: usize = 1164;
    type GetIfTable2Fn = unsafe extern "system" fn(*mut *mut u8) -> u32;
    type FreeMibTableFn = unsafe extern "system" fn(*mut c_void);

    let mut out = LinkProbe::default();
    let dll = wide("iphlpapi.dll");
    let hmod = unsafe { LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if hmod.is_null() {
        return out;
    }
    if let (Some(p_get), Some(p_free)) = (proc_addr(hmod, c"GetIfTable2"), proc_addr(hmod, c"FreeMibTable")) {
        let get: GetIfTable2Fn = unsafe { std::mem::transmute::<*const c_void, GetIfTable2Fn>(p_get) };
        let free: FreeMibTableFn = unsafe { std::mem::transmute::<*const c_void, FreeMibTableFn>(p_free) };
        let mut table: *mut u8 = null_mut();
        if unsafe { get(&mut table) } == 0 && !table.is_null() {
            let n = unsafe { table.cast::<u32>().read_unaligned() } as usize;
            let mut any_eth = false;
            for i in 0..n.min(512) {
                let row = unsafe { table.add(8 + i * ROW) };
                let rd = |off: usize| unsafe { row.add(off).cast::<u32>().read_unaligned() };
                let hw = unsafe { row.add(OFF_FLAGS).read() } & 1 != 0;
                if !hw {
                    continue;
                }
                let up = rd(OFF_OPER) == 1 && rd(OFF_MEDIA) == 1;
                match rd(OFF_TYPE) {
                    6 => {
                        any_eth = true;
                        if up {
                            out.eth = EthState::Connected;
                        }
                    }
                    71 => {
                        out.wifi_present = true;
                        out.wifi_up |= up;
                    }
                    _ => {}
                }
            }
            if any_eth && out.eth != EthState::Connected {
                out.eth = EthState::Unplugged;
            }
            unsafe { free(table.cast()) };
        }
    }
    unsafe {
        let _ = FreeLibrary(hmod);
    }
    out
}

/// Whether Windows is on a network of another kind (a phone, a modem). One with no way out, such
/// as the switch of Hyper-V, doesn't count: the button would never show the red cross again.
fn on_other_network() -> bool {
    use windows::Win32::Networking::NetworkListManager::{
        INetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV4_LOCALNETWORK,
        NLM_CONNECTIVITY_IPV6_INTERNET, NLM_CONNECTIVITY_IPV6_LOCALNETWORK, NetworkListManager,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    let _com = super::taskbar_pins::ComGuard::init();
    // SAFETY: the interface is created, used and released in this thread's apartment.
    let reach = unsafe {
        CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)
            .and_then(|list| list.GetConnectivity())
    };
    reach.is_ok_and(|reach| {
        [
            NLM_CONNECTIVITY_IPV4_INTERNET,
            NLM_CONNECTIVITY_IPV4_LOCALNETWORK,
            NLM_CONNECTIVITY_IPV6_INTERNET,
            NLM_CONNECTIVITY_IPV6_LOCALNETWORK,
        ]
        .iter()
        .any(|way| reach.0 & way.0 != 0)
    })
}

/// What a look at the network is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    /// The connection, for the taskbar's button.
    Connection,
    /// The networks Windows already knows of too.
    List,
    /// A new list, unless a scan could disturb a connection.
    ScanWhenIdle,
    /// A new list: the user asked for it.
    Scan,
}

/// Whether to call `WlanScan`, from the `WLAN_INTERFACE_STATE` of every adapter. By itself the
/// panel leaves an adapter alone that is connected (1), an ad-hoc host (2) or about to be
/// connected (5 to 7): the scan interrupts some of them.
fn may_scan(ask: Ask, mut adapters: impl Iterator<Item = u32>) -> bool {
    match ask {
        Ask::Connection | Ask::List => false,
        Ask::ScanWhenIdle => !adapters.any(|state| matches!(state, 1 | 2 | 5..=7)),
        Ask::Scan => true,
    }
}

/// Looks at the network (blocking; worker threads only). `true`: a scan began, and its results
/// come with a later look.
fn query_snapshot(ask: Ask) -> (NetSnapshot, bool) {
    let links = probe_links();
    let mut snap = NetSnapshot { eth: links.eth, wifi_up: links.wifi_up, ..NetSnapshot::default() };
    let scanning = read_wlan(&mut snap, links, ask);
    snap.other_net = !snap.wifi_up && snap.eth != EthState::Connected && on_other_network();
    (snap, scanning)
}

fn read_wlan(snap: &mut NetSnapshot, links: LinkProbe, ask: Ask) -> bool {
    if ask == Ask::Connection && !links.wifi_up {
        // The button needs no more.
        snap.wlan = if links.wifi_present {
            WlanState::Ready
        } else {
            WlanState::NoAdapter
        };
        return false;
    }
    let Some(api) = WlanApi::load() else {
        snap.wlan = WlanState::NoAdapter;
        return false;
    };
    let Some(sess) = api.session() else {
        snap.wlan = if links.wifi_present { WlanState::ServiceOff } else { WlanState::NoAdapter };
        return false;
    };
    let ifaces = sess.interfaces();
    if ifaces.is_empty() {
        snap.wlan = WlanState::NoAdapter;
        return false;
    }
    let scan = may_scan(ask, ifaces.iter().map(|(_, state)| *state));
    let mut scanning = false;
    let mut all = Vec::new();
    let mut generations = Vec::new();
    let mut denied = false;
    let mut any_ok = false;
    for (g, state) in &ifaces {
        if scan {
            scanning |= sess.scan(g);
        }
        if ask != Ask::Connection {
            match sess.networks(g) {
                Ok(list) => {
                    any_ok = true;
                    all.extend(list);
                }
                Err(ERROR_ACCESS_DENIED) => denied = true,
                Err(_) => {}
            }
        }
        if *state == WLAN_INTERFACE_STATE_CONNECTED {
            snap.wifi_up = true;
            if let Some((conn, phy_gen)) = sess.current_connection(g) {
                generations.push((*g, phy_gen));
                all.push(conn);
            }
        }
    }
    snap.networks = sort_dedup(all);
    snap.connected_phy_gen = snap
        .connected_wifi()
        .and_then(|net| generations.iter().find(|(g, _)| *g == net.iface)?.1);
    snap.wlan = if denied && !any_ok {
        WlanState::LocationDenied
    } else {
        snap.radio_off = snap.networks.is_empty() && ifaces.iter().all(|(g, _)| sess.radio_off(g));
        WlanState::Ready
    };
    scanning && snap.wlan == WlanState::Ready
}

// ───────────────────────────── Worker plumbing ─────────────────────────────

enum WorkerMsg {
    Snapshot { snap: NetSnapshot, done_scanning: bool },
    Status(Option<String>),
    Failed(String),
}

static PENDING: Mutex<Vec<WorkerMsg>> = Mutex::new(Vec::new());
static FLYOUT_HWND: AtomicUsize = AtomicUsize::new(0);
static SCAN_BUSY: AtomicBool = AtomicBool::new(false);
static ACTION_BUSY: AtomicBool = AtomicBool::new(false);
static TRAY_PROBE_BUSY: AtomicBool = AtomicBool::new(false);
/// A [`NetGlyph::code`].
static TRAY_GLYPH: AtomicU8 = AtomicU8::new(0);
static EDIT_PREV_PROC: AtomicIsize = AtomicIsize::new(0);

fn post(msg: WorkerMsg) {
    PENDING.lock().push(msg);
    let hwnd = FLYOUT_HWND.load(Ordering::Acquire) as HWND;
    if !hwnd.is_null() {
        unsafe {
            let _ = PostMessageW(hwnd, WM_S2C_NET_UPDATE, 0, 0);
        }
    }
}

fn record_tray_state(snap: &NetSnapshot) {
    TRAY_GLYPH.store(snap.glyph().code(), Ordering::Release);
}

fn spawn_named(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(f)
        .inspect_err(|error| log::error!("net_flyout: no worker {name}: {error}"))
        .is_ok()
}

/// Lists networks now and, when a scan began, again after ~1.5 s / 4 s.
fn start_refresh(ask: Ask) {
    if SCAN_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ok = spawn_named("s2c-net-scan", move || {
        let (first, scanning) = query_snapshot(ask);
        record_tray_state(&first);
        post(WorkerMsg::Snapshot {
            snap: first,
            done_scanning: !scanning,
        });
        if scanning {
            for (i, wait_ms) in [1500u64, 2500].into_iter().enumerate() {
                std::thread::sleep(Duration::from_millis(wait_ms));
                post_list(i == 1);
            }
        }
        SCAN_BUSY.store(false, Ordering::Release);
    });
    if !ok {
        SCAN_BUSY.store(false, Ordering::Release);
    }
}

fn post_list(done_scanning: bool) {
    let (snap, _) = query_snapshot(Ask::List);
    record_tray_state(&snap);
    post(WorkerMsg::Snapshot {
        snap,
        done_scanning,
    });
}

/// Waits until the adapter is on `net`, or off it. 25 s, as WinRust's `radio.rs` does: signing in
/// to a network can take that long.
fn wait_for_connection(sess: &WlanSession<'_>, net: &WifiNet, want_connected: bool) -> bool {
    (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(500));
        sess.is_on(net) == want_connected
    })
}

fn spawn_connect(net: WifiNet, kind: Option<ProfileAuth>, key: Option<String>) {
    if ACTION_BUSY.swap(true, Ordering::AcqRel) {
        if let Some(k) = key {
            wipe_string(k);
        }
        return;
    }
    post(WorkerMsg::Status(Some(tr_ssid("r3t.net.connecting", &net.ssid))));
    let ok = spawn_named("s2c-net-connect", move || {
        let fail = || WorkerMsg::Failed(tr_ssid("r3t.net.connect_failed", &net.ssid));
        let result = (|| -> Result<(), WorkerMsg> {
            let api = WlanApi::load().ok_or_else(fail)?;
            let sess = api.session().ok_or_else(fail)?;
            let mut created_profile = None;
            let profile = if let Some(p) = net.profile.clone() {
                p
            } else {
                let kind = kind.ok_or_else(|| WorkerMsg::Failed(tr("r3t.net.enterprise").to_owned()))?;
                let name = identity::save_new(&net.ssid, |name| {
                    let xml =
                        build_profile_xml(&net.ssid_bytes, name, kind, net.cipher, key.as_deref());
                    let xml_w = wide(&xml);
                    wipe_string(xml);
                    let r = sess.set_profile(&net.iface, &xml_w);
                    wipe_wide(xml_w);
                    r
                })
                .map_err(|(rc, reason)| {
                    log::warn!("s2c-shell: WlanSetProfile failed rc={rc} reason={reason}");
                    WorkerMsg::Failed(format!("{} ({rc}/{reason})", tr("r3t.net.profile_failed")))
                })?;
                created_profile = Some(name.clone());
                name
            };
            let rc = sess.connect(&net.iface, &profile, &net.ssid_bytes);
            if rc != 0 {
                log::warn!("s2c-shell: WlanConnect failed rc={rc}");
                if let Some(p) = &created_profile {
                    sess.delete_profile(&net.iface, p);
                }
                return Err(fail());
            }
            if wait_for_connection(&sess, &net, true) {
                Ok(())
            } else {
                // A wrong key must prompt again next time: drop the profile we just created.
                if let Some(p) = &created_profile {
                    sess.delete_profile(&net.iface, p);
                }
                Err(fail())
            }
        })();
        if let Some(k) = key {
            wipe_string(k);
        }
        post(result.err().unwrap_or(WorkerMsg::Status(None)));
        ACTION_BUSY.store(false, Ordering::Release);
        post_list(true);
    });
    if !ok {
        ACTION_BUSY.store(false, Ordering::Release);
        post(WorkerMsg::Status(None));
    }
}

fn spawn_disconnect(net: WifiNet) {
    if ACTION_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    post(WorkerMsg::Status(Some(tr("r3t.net.disconnecting").to_owned())));
    let ok = spawn_named("s2c-net-disconnect", move || {
        let done = WlanApi::load().is_some_and(|api| {
            api.session().is_some_and(|sess| {
                let rc = sess.disconnect(&net.iface);
                if rc != 0 {
                    log::warn!("s2c-shell: WlanDisconnect failed rc={rc}");
                }
                rc == 0 && wait_for_connection(&sess, &net, false)
            })
        });
        post(if done {
            WorkerMsg::Status(None)
        } else {
            WorkerMsg::Failed(tr_ssid("r3t.net.disconnect_failed", &net.ssid))
        });
        ACTION_BUSY.store(false, Ordering::Release);
        post_list(true);
    });
    if !ok {
        ACTION_BUSY.store(false, Ordering::Release);
        post(WorkerMsg::Status(None));
    }
}

// ───────────────────────────── Tray glyph ─────────────────────────────

const GLYPH_UNKNOWN: u8 = 0;
const GLYPH_OFFLINE: u8 = 1;
const GLYPH_OFFLINE_WIFI: u8 = 2;
const GLYPH_ETH: u8 = 3;
/// Plus the number of arcs, 1..=4.
const GLYPH_WIFI: u8 = 4;

/// What the taskbar's network button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetGlyph {
    /// Connected over WLAN; 1..=4 arcs.
    Wifi(u8),
    Ethernet,
    /// Nothing connected; `true` when a Wi-Fi adapter exists (dim arcs + X instead of plug + X).
    Offline(bool),
}

impl NetGlyph {
    const fn code(self) -> u8 {
        match self {
            Self::Offline(false) => GLYPH_OFFLINE,
            Self::Offline(true) => GLYPH_OFFLINE_WIFI,
            Self::Ethernet => GLYPH_ETH,
            Self::Wifi(arcs) => GLYPH_WIFI + arcs,
        }
    }

    const fn from_code(code: u8) -> Self {
        match code {
            GLYPH_OFFLINE => Self::Offline(false),
            GLYPH_OFFLINE_WIFI => Self::Offline(true),
            GLYPH_UNKNOWN | GLYPH_ETH | GLYPH_WIFI => Self::Ethernet,
            arcs => Self::Wifi(arcs - GLYPH_WIFI),
        }
    }
}

pub fn tray_glyph() -> NetGlyph {
    NetGlyph::from_code(TRAY_GLYPH.load(Ordering::Acquire))
}

/// Re-probes the tray glyph on a worker thread (no-op while a probe is running).
pub fn request_tray_probe() {
    if TRAY_PROBE_BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let ok = spawn_named("s2c-net-probe", || {
        record_tray_state(&query_snapshot(Ask::Connection).0);
        TRAY_PROBE_BUSY.store(false, Ordering::Release);
    });
    if !ok {
        TRAY_PROBE_BUSY.store(false, Ordering::Release);
    }
}

fn with_pen(hdc: HDC, width: i32, color: u32, f: impl FnOnce()) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width.max(1), color);
        let old = SelectObject(hdc, pen);
        f();
        SelectObject(hdc, old);
        DeleteObject(pen);
    }
}

fn fill_rect(hdc: HDC, rc: RECT, color: u32) {
    unsafe {
        let br = CreateSolidBrush(color);
        FillRect(hdc, &rc, br);
        DeleteObject(br);
    }
}

/// Wi-Fi fan: dot + 3 arcs; the first `lit` elements (1..=4) in `ink`, the rest in `dim`.
fn draw_wifi_fan(hdc: HDC, cx: i32, base_y: i32, unit: i32, lit: u8, ink: u32, dim: u32) {
    let dot_r = (unit * 3 / 4).max(2);
    let dot_col = if lit >= 1 { ink } else { dim };
    unsafe {
        let br = CreateSolidBrush(dot_col);
        let old_b = SelectObject(hdc, br);
        with_pen(hdc, 1, dot_col, || {
            Ellipse(hdc, cx - dot_r, base_y - 2 * dot_r, cx + dot_r + 1, base_y + 1);
        });
        SelectObject(hdc, old_b);
        DeleteObject(br);
    }
    let cy = base_y - dot_r;
    for i in 1..=3u8 {
        let r = unit * (2 * i32::from(i) + 1);
        let col = if lit > i { ink } else { dim };
        with_pen(hdc, (unit * 3 / 4).max(1) + 1, col, || unsafe {
            Arc(hdc, cx - r, cy - r, cx + r, cy + r, cx + r, cy - r, cx - r, cy - r);
        });
    }
}

fn draw_x(hdc: HDC, cx: i32, cy: i32, half: i32, color: u32, width: i32) {
    with_pen(hdc, width, color, || unsafe {
        MoveToEx(hdc, cx - half, cy - half, null_mut());
        LineTo(hdc, cx + half + 1, cy + half + 1);
        MoveToEx(hdc, cx + half, cy - half, null_mut());
        LineTo(hdc, cx - half - 1, cy + half + 1);
    });
}

/// Draws the taskbar network glyph centred in `rc` (Wi-Fi arcs / Ethernet / X when offline).
pub fn draw_tray_glyph(hdc: HDC, rc: RECT, dpi: i32, glyph: NetGlyph, ink: u32, dim: u32, icon_font: HFONT) {
    let cx = rc.left + rc.width() / 2;
    let unit = s(dpi, 2).max(2);
    let base_y = rc.top + rc.height() / 2 + s(dpi, 6);
    match glyph {
        NetGlyph::Wifi(bars) => draw_wifi_fan(hdc, cx, base_y, unit, bars.clamp(1, 4), ink, dim),
        NetGlyph::Ethernet => draw_text_line(hdc, "\u{E839}", rc, ink, icon_font, DT_CENTER),
        NetGlyph::Offline(has_wifi) => {
            if has_wifi {
                draw_wifi_fan(hdc, cx, base_y, unit, 0, ink, dim);
            } else {
                draw_text_line(hdc, "\u{E839}", rc, dim, icon_font, DT_CENTER);
            }
            let half = s(dpi, 3);
            draw_x(hdc, cx + s(dpi, 7), base_y - s(dpi, 2), half, ERROR_RED, s(dpi, 2));
        }
    }
}

/// 5 ascending signal bars, `lit` (0..=5) of them in `ink`.
fn draw_signal_bars(hdc: HDC, right: i32, bottom: i32, dpi: i32, lit: u8, ink: u32, dim: u32) {
    let bw = s(dpi, 3).max(2);
    let gap = s(dpi, 1).max(1);
    let step = s(dpi, 3).max(2);
    let total = 5 * bw + 4 * gap;
    let x0 = right - total;
    for i in 0..5i32 {
        let h = step * (i + 1) + s(dpi, 2);
        let x = x0 + i * (bw + gap);
        let col = if (i as u8) < lit { ink } else { dim };
        fill_rect(hdc, RECT { left: x, top: bottom - h, right: x + bw, bottom }, col);
    }
}

// ───────────────────────────── UI state ─────────────────────────────

/// Clickable areas of the network flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetHit {
    Refresh,
    Row(usize),
    Action(usize),
    OpenNativeWlan,
    OpenLocationPrivacy,
    OpenSettings,
    OpenAdapters,
    PwdShowChars,
    PwdOk,
    PwdCancel,
}

struct PwdDialog {
    net: WifiNet,
    kind: ProfileAuth,
    edit: HWND,
    font: HFONT,
    show_chars: bool,
    error: Option<String>,
}

#[derive(Default)]
struct NetUi {
    snap: NetSnapshot,
    scanning: bool,
    native_wlan_ready: bool,
    selected: Option<NetKey>,
    /// The networks in the order they were painted, which a click is for: a newer list may have
    /// come since.
    painted: Vec<NetKey>,
    scroll: usize,
    max_scroll: usize,
    status: Option<String>,
    status_is_error: bool,
    pwd: Option<PwdDialog>,
}

impl NetUi {
    fn painted(&self, i: usize) -> Option<&WifiNet> {
        let key = self.painted.get(i)?;
        self.snap.networks.iter().find(|net| net.key() == *key)
    }
}

thread_local! {
    static NET_UI: RefCell<NetUi> = RefCell::new(NetUi::default());
}

/// Pure policy decision: whether left-clicking the taskbar network icon delegates to Windows'
/// native `ms-availablenetworks:` flyout instead of opening Arke's built-in Win7 flyout. Windows
/// has it where the address is registered; which program shows it differs between builds, and one
/// that doesn't come is noticed after the launch ([`windows_panel`]).
#[must_use]
pub fn decide_net_flyout_mode(
    env_override: Option<&str>,
    uses_rust_mgmt: bool,
    has_uri: bool,
) -> bool {
    if let Some(raw) = env_override {
        match raw.trim().to_ascii_lowercase().as_str() {
            "native" => return true,
            "builtin" => return false,
            _ => {}
        }
    }
    !uses_rust_mgmt && has_uri
}

fn hkcr_key_exists(subkey: &str) -> bool {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CLASSES_ROOT, KEY_READ, RegCloseKey, RegOpenKeyExW,
    };
    use windows::core::PCWSTR;

    let sub_w = wide(subkey);
    let mut key = HKEY::default();
    // SAFETY: read-only registry existence probe; sub_w outlives the call and handle is closed.
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CLASSES_ROOT,
            PCWSTR(sub_w.as_ptr()),
            None,
            KEY_READ,
            &raw mut key,
        )
    };
    if rc == ERROR_SUCCESS {
        // SAFETY: closes the handle just opened above.
        let _ = unsafe { RegCloseKey(key) };
        true
    } else {
        false
    }
}

/// Whether Windows' native `ms-availablenetworks:` WLAN flyout is registered and preferred on this
/// build: 29716, not 26100 ExtremeTrim (`uses_rust_management() == true`) or `S2C_NET_FLYOUT=builtin`.
#[must_use]
pub fn native_wlan_flyout_available() -> bool {
    decide_net_flyout_mode(
        std::env::var("S2C_NET_FLYOUT").ok().as_deref(),
        super::uses_rust_management(),
        hkcr_key_exists("ms-availablenetworks"),
    )
}

/// Maps `DOT11_PHY_TYPE` enum values to user-facing Wi-Fi generation labels.
/// Adapted from `gelenmedya/rustyfiles` (`crates/rf-win/src/sysstatus/wifi.rs::generation_of_phy`,
/// MIT License, Copyright (c) 2026 Özer Güzel).
#[must_use]
pub(crate) fn generation_of_phy(phy_type: u32) -> Option<&'static str> {
    match phy_type {
        7 => Some("Wi-Fi 4"),  // dot11_phy_type_ht (802.11n)
        8 => Some("Wi-Fi 5"),  // dot11_phy_type_vht (802.11ac)
        10 => Some("Wi-Fi 6"), // dot11_phy_type_he (802.11ax)
        11 => Some("Wi-Fi 7"), // dot11_phy_type_eht (802.11be)
        _ => None,
    }
}

/// Handles a taskbar network button left-click:
/// - On 29716 SV08 (native WLAN UI available): opens Windows' own panel with zero `WlanScan`
///   calls, or closes it. If it doesn't come, Arke's flyout does ([`windows_panel`]).
/// - Otherwise (e.g. 26100 ExtremeTrim or `S2C_NET_FLYOUT=builtin`): toggles the built-in flyout,
///   as when that one is open.
pub fn open_preferred_network_ui() {
    if flyouts::is_open(FlyoutKind::Network)
        || windows_panel::given_up()
        || !native_wlan_flyout_available()
    {
        flyouts::toggle(FlyoutKind::Network);
    } else {
        launch_network_target("native_wlan", "");
    }
}

/// Called by flyouts.rs right before the Network flyout is shown.
pub fn on_open(hwnd: HWND) {
    FLYOUT_HWND.store(hwnd as usize, Ordering::Release);
    // Drain results that arrived while hidden.
    drain_pending();
    // Probe native WLAN availability once off the WM_PAINT hot path.
    let native_ready = native_wlan_flyout_available();
    NET_UI.with(|c| {
        if let Ok(mut ui) = c.try_borrow_mut() {
            ui.native_wlan_ready = native_ready;
            ui.selected = None;
            ui.scroll = 0;
            if !ACTION_BUSY.load(Ordering::Acquire) {
                ui.status = None;
                ui.status_is_error = false;
            }
            // The worker knows better in a moment.
            ui.scanning = !matches!(tray_glyph(), NetGlyph::Wifi(_));
        }
    });
    start_refresh(Ask::ScanWhenIdle);
}

/// Called by flyouts.rs when the flyout hides (or switches kind): closes the password dialog.
pub fn on_hide() {
    close_pwd_dialog();
}

fn close_pwd_dialog() {
    let dlg = NET_UI.with(|c| c.try_borrow_mut().ok().and_then(|mut ui| ui.pwd.take()));
    if let Some(d) = dlg {
        destroy_pwd(d);
    }
}

fn destroy_pwd(d: PwdDialog) {
    unsafe {
        if !d.edit.is_null() && IsWindow(d.edit) != 0 {
            // Wipe the secret from the control before destroying it.
            let empty = [0u16; 1];
            let _ = SendMessageW(d.edit, 0x000C /* WM_SETTEXT */, 0, empty.as_ptr() as LPARAM);
            let _ = DestroyWindow(d.edit);
        }
        if !d.font.is_null() {
            let _ = DeleteObject(d.font);
        }
    }
}

fn drain_pending() -> bool {
    let msgs: Vec<WorkerMsg> = std::mem::take(&mut *PENDING.lock());
    if msgs.is_empty() {
        return false;
    }
    NET_UI.with(|c| {
        let Ok(mut ui) = c.try_borrow_mut() else {
            // Busy (re-entrancy): put them back for the next message.
            PENDING.lock().splice(0..0, msgs);
            return;
        };
        for m in msgs {
            match m {
                WorkerMsg::Snapshot { snap, done_scanning } => {
                    ui.snap = snap;
                    if done_scanning {
                        ui.scanning = false;
                    }
                }
                WorkerMsg::Status(s) => {
                    ui.status = s;
                    ui.status_is_error = false;
                }
                WorkerMsg::Failed(s) => {
                    ui.status = Some(s);
                    ui.status_is_error = true;
                }
            }
        }
        let n = ui.snap.networks.len();
        ui.scroll = ui.scroll.min(n.saturating_sub(1));
    });
    true
}

/// Private messages for the flyout window; returns `true` when handled.
pub fn on_message(hwnd: HWND, msg: u32) -> bool {
    match msg {
        WM_S2C_NET_UPDATE => {
            if drain_pending() {
                unsafe {
                    let _ = InvalidateRect(hwnd, null(), 0);
                }
            }
            true
        }
        WM_S2C_NET_PWD_SUBMIT => {
            on_click(hwnd, NetHit::PwdOk);
            true
        }
        WM_S2C_NET_PWD_CANCEL => {
            on_click(hwnd, NetHit::PwdCancel);
            true
        }
        WM_S2C_NET_FALLBACK => {
            if !flyouts::is_open(FlyoutKind::Network) {
                flyouts::toggle(FlyoutKind::Network);
            }
            NET_UI.with(|c| {
                if let Ok(mut ui) = c.try_borrow_mut() {
                    ui.status = Some(tr("r3t.net.native_failed").to_owned());
                    ui.status_is_error = false;
                }
            });
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
            true
        }
        _ => false,
    }
}

/// Mouse wheel over the list (`delta` > 0 = up).
pub fn on_wheel(hwnd: HWND, delta: i16) {
    let changed = NET_UI.with(|c| {
        let Ok(mut ui) = c.try_borrow_mut() else { return false };
        if ui.pwd.is_some() {
            return false;
        }
        let old = ui.scroll;
        ui.scroll = if delta < 0 { (ui.scroll + 1).min(ui.max_scroll) } else { ui.scroll.saturating_sub(1) };
        old != ui.scroll
    });
    if changed {
        unsafe {
            let _ = InvalidateRect(hwnd, null(), 0);
        }
    }
}

/// `WM_CTLCOLOREDIT` for the password edit: themed colours; returns the brush.
pub fn ctl_color_edit(hdc: HDC, tokens: &ThemeTokens) -> isize {
    thread_local! {
        static BRUSH: std::cell::Cell<(u32, usize)> = const { std::cell::Cell::new((u32::MAX, 0)) };
    }
    let bg = ThemeTokens::to_colorref(tokens.card);
    unsafe {
        SetTextColor(hdc, ThemeTokens::to_colorref(tokens.ink));
        SetBkColor(hdc, bg);
    }
    BRUSH.with(|b| {
        let (col, br) = b.get();
        if col == bg && br != 0 {
            return br as isize;
        }
        if br != 0 {
            unsafe {
                let _ = DeleteObject(br as *mut c_void);
            }
        }
        let nb = unsafe { CreateSolidBrush(bg) };
        b.set((bg, nb as usize));
        nb as isize
    })
}

unsafe extern "system" fn edit_subclass_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const VK_RETURN: usize = 0x0D;
    const VK_ESCAPE: usize = 0x1B;
    let parent_post = |m: u32| {
        let p = FLYOUT_HWND.load(Ordering::Acquire) as HWND;
        if !p.is_null() {
            unsafe {
                let _ = PostMessageW(p, m, 0, 0);
            }
        }
    };
    match msg {
        WM_KEYDOWN if w == VK_RETURN => {
            parent_post(WM_S2C_NET_PWD_SUBMIT);
            return 0;
        }
        WM_KEYDOWN if w == VK_ESCAPE => {
            parent_post(WM_S2C_NET_PWD_CANCEL);
            return 0;
        }
        WM_CHAR if w == VK_RETURN || w == VK_ESCAPE => return 0,
        _ => {}
    }
    let prev = EDIT_PREV_PROC.load(Ordering::Acquire);
    if prev == 0 {
        return unsafe { super::ffi::DefWindowProcW(hwnd, msg, w, l) };
    }
    let prev_fn: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
        unsafe { std::mem::transmute::<isize, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>(prev) };
    unsafe { CallWindowProcW(prev_fn, hwnd, msg, w, l) }
}

struct PwdLayout {
    card: RECT,
    title: RECT,
    label: RECT,
    edit_frame: RECT,
    edit: RECT,
    check: RECT,
    error: RECT,
    ok: RECT,
    cancel: RECT,
}

fn pwd_layout(w: i32, dpi: i32) -> PwdLayout {
    let top = s(dpi, HEADER_DIP) + s(dpi, 6);
    let card = RECT { left: s(dpi, 10), top, right: w - s(dpi, 10), bottom: top + s(dpi, 202) };
    let l = card.left + s(dpi, 14);
    let r = card.right - s(dpi, 14);
    let edit_frame = RECT { left: l, top: top + s(dpi, 62), right: r, bottom: top + s(dpi, 92) };
    PwdLayout {
        card,
        title: RECT { left: l, top: top + s(dpi, 10), right: r, bottom: top + s(dpi, 34) },
        label: RECT { left: l, top: top + s(dpi, 38), right: r, bottom: top + s(dpi, 58) },
        edit: RECT {
            left: edit_frame.left + s(dpi, 6),
            top: edit_frame.top + s(dpi, 6),
            right: edit_frame.right - s(dpi, 6),
            bottom: edit_frame.bottom - s(dpi, 5),
        },
        edit_frame,
        check: RECT { left: l, top: top + s(dpi, 100), right: r, bottom: top + s(dpi, 122) },
        error: RECT { left: l, top: top + s(dpi, 126), right: r, bottom: top + s(dpi, 150) },
        ok: RECT { left: r - s(dpi, 188), top: top + s(dpi, 160), right: r - s(dpi, 98), bottom: top + s(dpi, 190) },
        cancel: RECT { left: r - s(dpi, 90), top: top + s(dpi, 160), right: r, bottom: top + s(dpi, 190) },
    }
}

fn open_pwd_dialog(hwnd: HWND, net: WifiNet, kind: ProfileAuth, dpi: i32) {
    close_pwd_dialog();
    let mut crc = RECT::default();
    unsafe {
        let _ = super::ffi::GetClientRect(hwnd, &mut crc);
    }
    let lay = pwd_layout(crc.right, dpi);
    let cls = wide("EDIT");
    let empty = wide("");
    let edit = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_PASSWORD | ES_AUTOHSCROLL,
            lay.edit.left,
            lay.edit.top,
            lay.edit.width(),
            lay.edit.height(),
            hwnd,
            null_mut(),
            GetModuleHandleW(null()),
            null_mut(),
        )
    };
    let font = make_font(s(dpi, 13), FW_NORMAL);
    if !edit.is_null() {
        unsafe {
            let _ = SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
            let _ = SendMessageW(edit, EM_LIMITTEXT, 128, 0);
            let _ = SendMessageW(edit, EM_SETPASSWORDCHAR, PASSWORD_CHAR, 0);
            let prev = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_subclass_proc as *const () as isize);
            EDIT_PREV_PROC.store(prev, Ordering::Release);
        }
    }
    NET_UI.with(|c| {
        if let Ok(mut ui) = c.try_borrow_mut() {
            ui.status = None;
            ui.status_is_error = false;
            ui.pwd = Some(PwdDialog { net, kind, edit, font, show_chars: false, error: None });
        }
    });
    unsafe {
        if !edit.is_null() {
            let _ = SetFocus(edit);
        }
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Whether Windows' own Wi-Fi settings have to make this connection: without a saved profile it
/// needs more than a password for the network.
fn signs_in_elsewhere(net: &WifiNet) -> bool {
    !super::uses_rust_management()
        && net.profile.is_none()
        && profile_auth_for(net.auth, net.cipher, net.secured).is_none()
}

enum ClickEffect {
    None,
    Repaint,
    Refresh,
    Connect(WifiNet, Option<ProfileAuth>),
    AskPassword(WifiNet, ProfileAuth),
    Disconnect(WifiNet),
    Launch(&'static str, String),
    ToggleChars(HWND, bool),
    SubmitPwd,
    CancelPwd,
}

/// Click on a [`NetHit`] (no `RefCell` borrow is held across Win32 calls).
pub fn on_click(hwnd: HWND, hit: NetHit) {
    let dpi = super::security_cli::live_window_dpi(hwnd);
    let effect = NET_UI.with(|c| {
        let Ok(mut ui) = c.try_borrow_mut() else { return ClickEffect::None };
        match hit {
            // A scan now could spoil the connection that is being made.
            NetHit::Refresh if ACTION_BUSY.load(Ordering::Acquire) => ClickEffect::None,
            NetHit::Refresh => {
                ui.scanning = true;
                ui.status = None;
                ClickEffect::Refresh
            }
            NetHit::Row(i) => {
                let Some(key) = ui.painted.get(i).cloned() else {
                    return ClickEffect::None;
                };
                ui.selected = (ui.selected.as_ref() != Some(&key)).then_some(key);
                ClickEffect::Repaint
            }
            NetHit::Action(i) => {
                let Some(n) = ui.painted(i).cloned() else {
                    return ClickEffect::None;
                };
                if ACTION_BUSY.load(Ordering::Acquire) {
                    return ClickEffect::None;
                }
                if n.connected {
                    ClickEffect::Disconnect(n)
                } else if signs_in_elsewhere(&n) {
                    ClickEffect::Launch("settings", "ms-settings:network-wifi".to_owned())
                } else if n.profile.is_some() {
                    ClickEffect::Connect(n, None)
                } else {
                    match profile_auth_for(n.auth, n.cipher, n.secured) {
                        None => {
                            ui.status = Some(tr("r3t.net.enterprise").to_owned());
                            ui.status_is_error = true;
                            ClickEffect::Repaint
                        }
                        Some(k) if k.needs_key() => ClickEffect::AskPassword(n, k),
                        Some(k) => ClickEffect::Connect(n, Some(k)),
                    }
                }
            }
            NetHit::OpenNativeWlan => ClickEffect::Launch("native_wlan", String::new()),
            NetHit::OpenLocationPrivacy => ClickEffect::Launch("location_privacy", String::new()),
            NetHit::OpenSettings => {
                let wifi = matches!(ui.snap.wlan, WlanState::Ready | WlanState::LocationDenied) || ui.snap.wifi_up;
                let arg = if wifi { "ms-settings:network-wifi" } else { "ms-settings:network" };
                ClickEffect::Launch("settings", arg.to_owned())
            }
            NetHit::OpenAdapters => ClickEffect::Launch("ncpa", String::new()),
            NetHit::PwdShowChars => match ui.pwd.as_mut() {
                Some(d) => {
                    d.show_chars = !d.show_chars;
                    ClickEffect::ToggleChars(d.edit, d.show_chars)
                }
                None => ClickEffect::None,
            },
            NetHit::PwdOk => ClickEffect::SubmitPwd,
            NetHit::PwdCancel => ClickEffect::CancelPwd,
        }
    });
    match effect {
        ClickEffect::None => {}
        ClickEffect::Repaint => unsafe {
            let _ = InvalidateRect(hwnd, null(), 0);
        },
        ClickEffect::Refresh => {
            start_refresh(Ask::Scan);
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
        }
        ClickEffect::Connect(n, k) => spawn_connect(n, k, None),
        ClickEffect::AskPassword(n, k) => open_pwd_dialog(hwnd, n, k, dpi),
        ClickEffect::Disconnect(n) => spawn_disconnect(n),
        ClickEffect::Launch(which, arg) => {
            flyouts::hide();
            launch_network_target(which, &arg);
        }
        ClickEffect::ToggleChars(edit, show) => unsafe {
            if !edit.is_null() {
                let _ = SendMessageW(edit, EM_SETPASSWORDCHAR, if show { 0 } else { PASSWORD_CHAR }, 0);
                let _ = InvalidateRect(edit, null(), 1);
                let _ = SetFocus(edit);
            }
            let _ = InvalidateRect(hwnd, null(), 0);
        },
        ClickEffect::SubmitPwd => submit_pwd(hwnd),
        ClickEffect::CancelPwd => {
            close_pwd_dialog();
            unsafe {
                let _ = InvalidateRect(hwnd, null(), 0);
            }
        }
    }
}

fn read_edit_text(edit: HWND) -> String {
    if edit.is_null() {
        return String::new();
    }
    let mut buf = vec![0u16; 256];
    let n = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    let s = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    wipe_wide(buf);
    s
}

fn submit_pwd(hwnd: HWND) {
    let info = NET_UI.with(|c| c.try_borrow().ok().and_then(|ui| ui.pwd.as_ref().map(|d| (d.edit, d.kind))));
    let Some((edit, kind)) = info else { return };
    let key = read_edit_text(edit);
    if let Err(msg_key) = validate_key(kind, &key) {
        wipe_string(key);
        NET_UI.with(|c| {
            if let Ok(mut ui) = c.try_borrow_mut()
                && let Some(d) = ui.pwd.as_mut()
            {
                d.error = Some(tr(msg_key).to_owned());
            }
        });
        unsafe {
            let _ = InvalidateRect(hwnd, null(), 0);
            let _ = SetFocus(edit);
        }
        return;
    }
    let dlg = NET_UI.with(|c| c.try_borrow_mut().ok().and_then(|mut ui| ui.pwd.take()));
    if let Some(d) = dlg {
        let net = d.net.clone();
        destroy_pwd(d);
        spawn_connect(net, Some(kind), Some(key));
    } else {
        wipe_string(key);
    }
    unsafe {
        let _ = SetFocus(hwnd);
        let _ = InvalidateRect(hwnd, null(), 0);
    }
}

/// Footer / context-menu targets: `"native_wlan"`, `"location_privacy"`, `"settings"` (+ ms-settings URI), `"ncpa"`, `"troubleshoot"`.
pub fn launch_network_target(which: &str, arg: &str) {
    match which {
        "native_wlan" => {
            flyouts::hide();
            windows_panel::toggle(flyouts::window());
        }
        "location_privacy" => {
            if super::uses_rust_management() {
                super::control_route::Setting::Network.open();
            } else {
                super::taskbar_pins::launch_async(
                    "ms-settings:privacy-location".into(),
                    String::new(),
                );
            }
        }
        "settings" => {
            if super::uses_rust_management() {
                super::control_route::Setting::Network.open();
            } else {
                super::taskbar_pins::launch_async(if arg.is_empty() { "ms-settings:network" } else { arg }.into(), String::new());
            }
        }
        "ncpa" => flyouts::open_cpl("ncpa.cpl"),
        "troubleshoot" => {
            let sys32 = r"C:\Windows\System32";
            if std::path::Path::new(&format!(r"{sys32}\ndfapi.dll")).exists() {
                super::taskbar_pins::launch_async(
                    format!(r"{sys32}\rundll32.exe"),
                    "ndfapi.dll,NdfRunDllDiagnoseIncident".into(),
                );
            } else if super::uses_rust_management() {
                super::control_route::Setting::Network.open();
            } else {
                shell_launch("ms-settings:network-status", "");
            }
        }
        _ => {}
    }
}

// ───────────────────────────── Painting ─────────────────────────────

/// Everything [`paint`] needs from flyouts.rs.
pub struct PaintCtx {
    pub hdc: HDC,
    pub w: i32,
    pub h: i32,
    pub dpi: i32,
    pub tokens: ThemeTokens,
    pub hover: Option<NetHit>,
}

fn hline(hdc: HDC, x0: i32, x1: i32, y: i32, color: u32) {
    with_pen(hdc, 1, color, || unsafe {
        MoveToEx(hdc, x0, y, null_mut());
        LineTo(hdc, x1, y);
    });
}

/// Paints the Network flyout body and records its hit rectangles.
pub fn paint(ctx: &PaintCtx, hits: &mut Vec<(RECT, NetHit)>) {
    let (hdc, w, h, dpi) = (ctx.hdc, ctx.w, ctx.h, ctx.dpi);
    let t = ctx.tokens;
    let card = ThemeTokens::to_colorref(t.card);
    let hover = ThemeTokens::to_colorref(t.wash);
    let sel_bg = ThemeTokens::to_colorref(t.wash_strong);
    let line = ThemeTokens::to_colorref(t.line);
    let border = ThemeTokens::to_colorref(t.line_strong);
    let ink = ThemeTokens::to_colorref(t.ink);
    let ink2 = ThemeTokens::to_colorref(t.ink2);
    let accent = ThemeTokens::to_colorref(t.accent);
    let is_hover = |hh: NetHit| ctx.hover == Some(hh);

    let f_title = make_font(s(dpi, 13), FW_SEMIBOLD);
    let f_item = make_font(s(dpi, 12), FW_NORMAL);
    let f_item_b = make_font(s(dpi, 12), FW_SEMIBOLD);
    let f_sub = make_font(s(dpi, 11), FW_NORMAL);
    let f_ico = make_icon_font(s(dpi, 12));
    let f_ico_big = make_icon_font(s(dpi, 22));

    NET_UI.with(|cell| {
        let Ok(mut ui) = cell.try_borrow_mut() else { return };
        let snap = ui.snap.clone();

        // ── Header: current connection + [刷新]
        let glyph = if snap.wlan == WlanState::Unknown {
            tray_glyph()
        } else {
            snap.glyph()
        };
        let ico_rc = RECT {
            left: s(dpi, 10),
            top: s(dpi, 12),
            right: s(dpi, 50),
            bottom: s(dpi, 52),
        };
        draw_tray_glyph(hdc, ico_rc, dpi + dpi / 3, glyph, accent, line, f_ico_big);
        draw_text_line(
            hdc,
            tr("r3t.net.current"),
            RECT { left: s(dpi, 58), top: s(dpi, 10), right: w - s(dpi, 90), bottom: s(dpi, 28) },
            ink2,
            f_sub,
            DT_LEFT,
        );
        let mut primary = Vec::new();
        if let Some(name) = snap.connected_name() {
            primary.push(name);
        } else if snap.wifi_up {
            primary.push(tr("r3t.net.wifi_connected_generic").to_owned());
        }
        if snap.eth == EthState::Connected {
            primary.push(tr("r3t.net.ethernet").to_owned());
        }
        if snap.other_net {
            primary.push(tr("r3t.net.other").to_owned());
        }
        let primary = if primary.is_empty() { tr("r3t.net.none").to_owned() } else { primary.join("  ·  ") };
        draw_text_line(
            hdc,
            &primary,
            RECT { left: s(dpi, 58), top: s(dpi, 28), right: w - s(dpi, 90), bottom: s(dpi, 52) },
            ink,
            f_title,
            DT_LEFT,
        );
        let ref_r = RECT { left: w - s(dpi, 84), top: s(dpi, 20), right: w - s(dpi, 12), bottom: s(dpi, 46) };
        hits.push((ref_r, NetHit::Refresh));
        fill_round_rect(hdc, ref_r, s(dpi, 5), if is_hover(NetHit::Refresh) { hover } else { card }, Some(line));
        draw_text_line(hdc, tr("r3t.net.refresh"), ref_r, accent, f_sub, DT_CENTER);
        hline(hdc, s(dpi, 10), w - s(dpi, 10), s(dpi, HEADER_DIP), line);

        // ── Footer links
        let foot_top = h - s(dpi, FOOTER_DIP);
        hline(hdc, s(dpi, 10), w - s(dpi, 10), foot_top, line);
        let l1 = RECT { left: s(dpi, 8), top: foot_top + s(dpi, 6), right: w - s(dpi, 8), bottom: foot_top + s(dpi, 36) };
        let l2 = RECT { left: s(dpi, 8), top: foot_top + s(dpi, 38), right: w - s(dpi, 8), bottom: foot_top + s(dpi, 68) };
        for (r, hh, key) in [(l1, NetHit::OpenSettings, "r3t.net.settings"), (l2, NetHit::OpenAdapters, "r3t.net.adapters")] {
            hits.push((r, hh));
            if is_hover(hh) {
                fill_round_rect(hdc, r, s(dpi, 5), hover, None);
            }
            draw_text_line(hdc, tr(key), RECT { left: r.left + s(dpi, 10), ..r }, accent, f_item, DT_LEFT);
        }

        // ── Status line (scanning / connecting / error)
        let status_text = ui
            .status
            .clone()
            .or_else(|| ui.scanning.then(|| tr("r3t.net.scanning").to_owned()));
        let list_bottom = if status_text.is_some() { foot_top - s(dpi, STATUS_DIP) } else { foot_top - s(dpi, 4) };
        if let Some(st) = &status_text {
            draw_text_line(
                hdc,
                st,
                RECT { left: s(dpi, 16), top: list_bottom, right: w - s(dpi, 16), bottom: foot_top - s(dpi, 2) },
                if ui.status_is_error { ERROR_RED } else { ink2 },
                f_sub,
                DT_LEFT,
            );
        }

        let list_top = s(dpi, HEADER_DIP) + s(dpi, 6);
        match snap.wlan {
            WlanState::LocationDenied => {
                ui.max_scroll = 0;
                let buttons = [
                    (NetHit::OpenLocationPrivacy, tr("r3t.net.location_open")),
                    (NetHit::OpenNativeWlan, tr("r3t.net.native_panel")),
                ];
                let buttons = &buttons[..if ui.native_wlan_ready { 2 } else { 1 }];
                let card_r = RECT {
                    left: s(dpi, 10),
                    top: list_top,
                    right: w - s(dpi, 10),
                    bottom: list_top + s(dpi, 98 + 36 * buttons.len() as i32),
                };
                fill_round_rect(hdc, card_r, s(dpi, 6), card, Some(line));
                let title_text = if let Some(name) = snap.connected_name() {
                    format!("{name} — {}", tr("r3t.net.connected"))
                } else if snap.wifi_up {
                    tr("r3t.net.wifi_connected_generic").to_owned()
                } else {
                    tr("r3t.net.wifi").to_owned()
                };
                let line_r = |top: i32, bottom: i32| RECT {
                    left: card_r.left + s(dpi, 12),
                    top: card_r.top + s(dpi, top),
                    right: card_r.right - s(dpi, 12),
                    bottom: card_r.top + s(dpi, bottom),
                };
                draw_text_line(hdc, &title_text, line_r(10, 32), ink, f_item_b, DT_LEFT);
                draw_text_wrapped(
                    hdc,
                    tr("r3t.net.location_denied"),
                    line_r(36, 88),
                    ink2,
                    f_sub,
                    DT_LEFT,
                );
                for (i, (hit, label)) in (0..).zip(buttons) {
                    let btn = line_r(92 + 36 * i, 122 + 36 * i);
                    hits.push((btn, *hit));
                    let fill = if is_hover(*hit) { hover } else { card };
                    fill_round_rect(hdc, btn, s(dpi, 6), fill, Some(accent));
                    draw_text_line(hdc, label, btn, accent, f_item, DT_CENTER);
                }
            }
            WlanState::Ready => {
                if snap.networks.is_empty() {
                    let key = if snap.radio_off {
                        "r3t.net.radio_off"
                    } else if ui.scanning {
                        "r3t.net.scanning"
                    } else {
                        "r3t.net.no_networks"
                    };
                    draw_text_line(
                        hdc,
                        tr(key),
                        RECT { left: s(dpi, 16), top: list_top + s(dpi, 8), right: w - s(dpi, 16), bottom: list_top + s(dpi, 32) },
                        ink2,
                        f_item,
                        DT_LEFT,
                    );
                } else {
                    // Rows (scrollable)
                    ui.painted = snap.networks.iter().map(WifiNet::key).collect();
                    let mut y = list_top;
                    let mut last_visible = ui.scroll;
                    let start = ui.scroll.min(snap.networks.len().saturating_sub(1));
                    for (i, n) in snap.networks.iter().enumerate().skip(start) {
                        let security = ui.painted[i].security;
                        let is_sel = ui.selected.as_ref() == Some(&ui.painted[i]);
                        let rh = s(dpi, if is_sel { ROW_SEL_DIP } else { ROW_DIP });
                        if y + rh > list_bottom && i > start {
                            break;
                        }
                        last_visible = i;
                        let row = RECT { left: s(dpi, 8), top: y, right: w - s(dpi, 8), bottom: (y + rh).min(list_bottom) };
                        hits.push((RECT { bottom: y + s(dpi, ROW_DIP), ..row }, NetHit::Row(i)));
                        if is_sel {
                            fill_round_rect(hdc, row, s(dpi, 6), sel_bg, Some(line));
                        } else if is_hover(NetHit::Row(i)) {
                            fill_round_rect(hdc, row, s(dpi, 6), hover, None);
                        }
                        // Signal bars + lock
                        draw_signal_bars(hdc, row.right - s(dpi, 10), y + s(dpi, 30), dpi, signal_bars(n.signal), ink, line);
                        if n.secured {
                            draw_text_line(
                                hdc,
                                "\u{E72E}",
                                RECT { left: row.right - s(dpi, 50), top: y + s(dpi, 8), right: row.right - s(dpi, 30), bottom: y + s(dpi, 32) },
                                ink2,
                                f_ico,
                                DT_CENTER,
                            );
                        }
                        draw_text_line(
                            hdc,
                            &n.ssid,
                            RECT { left: row.left + s(dpi, 12), top: y + s(dpi, 5), right: row.right - s(dpi, 56), bottom: y + s(dpi, 25) },
                            ink,
                            if n.connected { f_item_b } else { f_item },
                            DT_LEFT,
                        );
                        let mut sub = Vec::new();
                        if n.connected {
                            sub.push(tr("r3t.net.connected"));
                        } else if n.profile.is_some() {
                            sub.push(tr("r3t.net.saved"));
                        }
                        sub.push(tr(match security {
                            Security::Enterprise => "r3t.net.secured_enterprise",
                            _ if n.secured => "r3t.net.secured",
                            _ => "r3t.net.open",
                        }));
                        draw_text_line(
                            hdc,
                            &sub.join(" · "),
                            RECT { left: row.left + s(dpi, 12), top: y + s(dpi, 25), right: row.right - s(dpi, 56), bottom: y + s(dpi, 42) },
                            if n.connected { accent } else { ink2 },
                            f_sub,
                            DT_LEFT,
                        );
                        if is_sel && row.bottom - y >= s(dpi, ROW_SEL_DIP) {
                            let (label, width) = if n.connected {
                                ("r3t.net.disconnect", 98)
                            } else if signs_in_elsewhere(n) {
                                ("r3t.net.connect_in_windows", 160)
                            } else {
                                ("r3t.net.connect", 98)
                            };
                            let btn = RECT {
                                left: row.right - s(dpi, 10 + width),
                                top: y + s(dpi, 48),
                                right: row.right - s(dpi, 10),
                                bottom: y + s(dpi, 76),
                            };
                            hits.push((btn, NetHit::Action(i)));
                            let busy = ACTION_BUSY.load(Ordering::Acquire);
                            let fill = if is_hover(NetHit::Action(i)) && !busy { hover } else { card };
                            fill_round_rect(hdc, btn, s(dpi, 6), fill, Some(border));
                            draw_text_line(
                                hdc,
                                tr(label),
                                btn,
                                if busy { ink2 } else { ink },
                                f_item,
                                DT_CENTER,
                            );
                        }
                        y += rh + s(dpi, 2);
                    }
                    // Scroll bookkeeping + thumb
                    let total = snap.networks.len();
                    let visible = last_visible + 1 - start;
                    ui.max_scroll = total.saturating_sub(visible.max(1));
                    if ui.max_scroll > 0 {
                        let track_h = (list_bottom - list_top).max(1);
                        let thumb_h = (track_h * visible as i32 / total.max(1) as i32).max(s(dpi, 18));
                        let thumb_y = list_top + (track_h - thumb_h) * start as i32 / ui.max_scroll.max(1) as i32;
                        fill_round_rect(
                            hdc,
                            RECT { left: w - s(dpi, 6), top: thumb_y, right: w - s(dpi, 3), bottom: thumb_y + thumb_h },
                            s(dpi, 2),
                            line,
                            None,
                        );
                    }
                }
            }
            state => {
                // Ethernet status card + "no wireless adapter"
                ui.max_scroll = 0;
                let card_r = RECT { left: s(dpi, 10), top: list_top, right: w - s(dpi, 10), bottom: list_top + s(dpi, 64) };
                fill_round_rect(hdc, card_r, s(dpi, 6), card, Some(line));
                draw_text_line(
                    hdc,
                    "\u{E839}",
                    RECT { left: card_r.left + s(dpi, 8), right: card_r.left + s(dpi, 44), ..card_r },
                    if snap.eth == EthState::Connected { accent } else { ink2 },
                    f_ico_big,
                    DT_CENTER,
                );
                let eth_key = match snap.eth {
                    EthState::Connected => "r3t.net.eth_connected",
                    EthState::Unplugged => "r3t.net.eth_unplugged",
                    EthState::None => "r3t.net.eth_none",
                };
                draw_text_line(
                    hdc,
                    tr(eth_key),
                    RECT { left: card_r.left + s(dpi, 52), top: card_r.top + s(dpi, 10), right: card_r.right - s(dpi, 8), bottom: card_r.top + s(dpi, 32) },
                    ink,
                    f_item_b,
                    DT_LEFT,
                );
                let wl_key = match state {
                    WlanState::ServiceOff => "r3t.net.wlan_off",
                    WlanState::Unknown => "r3t.net.scanning",
                    _ => "r3t.net.no_wifi",
                };
                draw_text_line(
                    hdc,
                    tr(wl_key),
                    RECT { left: card_r.left + s(dpi, 52), top: card_r.top + s(dpi, 32), right: card_r.right - s(dpi, 8), bottom: card_r.top + s(dpi, 54) },
                    ink2,
                    f_sub,
                    DT_LEFT,
                );
            }
        }

        // ── Password dialog overlay
        if let Some(d) = ui.pwd.as_ref() {
            let lay = pwd_layout(w, dpi);
            fill_round_rect(hdc, RECT { bottom: list_bottom.max(lay.card.bottom), ..lay.card }, s(dpi, 8), card, Some(border));
            // The overlay replaces the list: hide rows hit-testing underneath.
            hits.retain(|(_, hh)| !matches!(hh, NetHit::Row(_) | NetHit::Action(_)));
            draw_text_line(hdc, &tr_ssid("r3t.net.pwd_title", &d.net.ssid), lay.title, ink, f_title, DT_LEFT);
            draw_text_line(hdc, tr("r3t.net.pwd_label"), lay.label, ink2, f_sub, DT_LEFT);
            fill_round_rect(hdc, lay.edit_frame, s(dpi, 4), card, Some(accent));
            // Checkbox
            let box_sz = s(dpi, 14);
            let bx = RECT {
                left: lay.check.left,
                top: lay.check.top + (lay.check.height() - box_sz) / 2,
                right: lay.check.left + box_sz,
                bottom: lay.check.top + (lay.check.height() - box_sz) / 2 + box_sz,
            };
            hits.push((lay.check, NetHit::PwdShowChars));
            fill_round_rect(hdc, bx, s(dpi, 3), if d.show_chars { accent } else { card }, Some(border));
            if d.show_chars {
                with_pen(hdc, s(dpi, 2), card, || unsafe {
                    MoveToEx(hdc, bx.left + box_sz / 5, bx.top + box_sz / 2, null_mut());
                    LineTo(hdc, bx.left + box_sz * 2 / 5, bx.bottom - box_sz / 4);
                    LineTo(hdc, bx.right - box_sz / 5, bx.top + box_sz / 4);
                });
            }
            draw_text_line(hdc, tr("r3t.net.show_chars"), RECT { left: bx.right + s(dpi, 8), ..lay.check }, ink, f_item, DT_LEFT);
            if let Some(e) = &d.error {
                draw_text_line(hdc, e, lay.error, ERROR_RED, f_sub, DT_LEFT);
            }
            for (r, hh, key) in [(lay.ok, NetHit::PwdOk, "r3t.net.ok"), (lay.cancel, NetHit::PwdCancel, "r3t.net.cancel")] {
                hits.push((r, hh));
                let fill = if is_hover(hh) { hover } else { card };
                fill_round_rect(hdc, r, s(dpi, 6), fill, Some(if hh == NetHit::PwdOk { accent } else { border }));
                draw_text_line(hdc, tr(key), r, ink, f_item, DT_CENTER);
            }
        }
    });

    unsafe {
        DeleteObject(f_title);
        DeleteObject(f_item);
        DeleteObject(f_item_b);
        DeleteObject(f_sub);
        DeleteObject(f_ico);
        DeleteObject(f_ico_big);
    }
    let _ = DT_RIGHT;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ssid: &str, signal: u32, connected: bool, profile: Option<&str>) -> WifiNet {
        WifiNet {
            ssid: ssid.into(),
            ssid_bytes: ssid.as_bytes().to_vec(),
            signal,
            secured: true,
            auth: 7,
            cipher: 4,
            connected,
            profile: profile.map(Into::into),
            iface: GUID::zeroed(),
        }
    }

    #[test]
    fn ssid_sort_and_dedup_connected_saved_signal() {
        let list = vec![
            net("Cafe", 90, false, None),
            net("Home", 40, false, Some("Home")),
            net("Home", 55, false, None),
            net("", 99, false, None),
            net("Office", 30, true, Some("Office")),
            net("Office", 35, false, None),
            net("Airport", 90, false, None),
            net("Lab", 70, false, Some("Lab")),
        ];
        let out = sort_dedup(list);
        let names: Vec<&str> = out.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Office", "Lab", "Home", "Airport", "Cafe"]);
        assert!(out[0].connected);
        assert_eq!(out[0].signal, 35, "max signal kept");
        assert_eq!(out[2].profile.as_deref(), Some("Home"), "profile kept from duplicate");
        assert_eq!(out[2].signal, 55);
    }

    #[test]
    fn signal_bars_map_quality_to_five_levels() {
        assert_eq!(signal_bars(0), 0);
        assert_eq!(signal_bars(5), 1);
        assert_eq!(signal_bars(20), 2);
        assert_eq!(signal_bars(45), 3);
        assert_eq!(signal_bars(79), 4);
        assert_eq!(signal_bars(100), 5);
    }

    #[test]
    fn wpa2_profile_xml_escapes_name_and_key() {
        let ssid = "Tom & Jerry's <5G>";
        let xml = build_profile_xml(ssid.as_bytes(), ssid, ProfileAuth::Wpa2Psk, 4, Some("p&ss<w>rd\"'"));
        assert!(xml.contains("<name>Tom &amp; Jerry&apos;s &lt;5G&gt;</name>"));
        assert!(xml.contains("<keyMaterial>p&amp;ss&lt;w&gt;rd&quot;&apos;</keyMaterial>"));
        assert!(xml.contains("<authentication>WPA2PSK</authentication><encryption>AES</encryption>"));
        assert!(xml.contains("<keyType>passPhrase</keyType>"));
        assert!(xml.contains("<SSID><hex>546F6D2026204A657272792773203C35473E</hex></SSID>"));
        assert!(!xml.contains("Tom & Jerry"), "raw ampersand must never leak");

        let sae = build_profile_xml(b"x", "x", ProfileAuth::Wpa3Sae, 4, Some("k"));
        assert!(sae.contains("<authentication>WPA3SAE</authentication><encryption>AES</encryption>"));
        let open = build_profile_xml(b"x", "x", ProfileAuth::Open, 0, Some("ignored"));
        assert!(open.contains("<authentication>open</authentication><encryption>none</encryption>"));
        assert!(!open.contains("sharedKey"));
        let tkip = build_profile_xml(b"x", "x", ProfileAuth::WpaPsk, 2, Some("12345678"));
        assert!(tkip.contains("<encryption>TKIP</encryption>"));

        // 64 hex digits are the key itself, and no passphrase is that long; WPA3 knows no such key.
        let hex_key = "0a".repeat(32);
        for (kind, key_type) in [
            (ProfileAuth::Wpa2Psk, "networkKey"),
            (ProfileAuth::WpaPsk, "networkKey"),
            (ProfileAuth::Wpa3Sae, "passPhrase"),
        ] {
            let xml = build_profile_xml(b"x", "x", kind, 4, Some(&hex_key));
            assert!(
                xml.contains(&format!("<keyType>{key_type}</keyType>")),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn key_validation_and_auth_mapping() {
        assert!(validate_key(ProfileAuth::Wpa2Psk, "1234567").is_err());
        assert!(validate_key(ProfileAuth::Wpa2Psk, "12345678").is_ok());
        assert!(validate_key(ProfileAuth::Wpa2Psk, &"a".repeat(64)).is_ok());
        assert!(validate_key(ProfileAuth::Wpa2Psk, &"z".repeat(64)).is_err());
        assert!(validate_key(ProfileAuth::Wep, "abcde").is_ok());
        assert!(validate_key(ProfileAuth::Wep, "0123456789").is_ok());
        assert!(validate_key(ProfileAuth::Wep, "abcd").is_err());
        assert_eq!(validate_key(ProfileAuth::Wpa3Sae, ""), Err("r3t.net.key_empty"));
        assert!(validate_key(ProfileAuth::Open, "").is_ok());
        assert_eq!(profile_auth_for(7, 4, true), Some(ProfileAuth::Wpa2Psk));
        assert_eq!(profile_auth_for(9, 4, true), Some(ProfileAuth::Wpa3Sae));
        assert_eq!(profile_auth_for(1, 0, false), Some(ProfileAuth::Open));
        assert_eq!(profile_auth_for(1, 5, true), Some(ProfileAuth::Wep));
        assert_eq!(profile_auth_for(6, 4, true), None, "WPA2-Enterprise is not personal");
    }

    #[test]
    fn only_personal_networks_ask_for_a_password() {
        let asks = |auth| profile_auth_for(auth, 4, true).is_some_and(ProfileAuth::needs_key);
        assert_eq!(
            (3..=16).filter(|auth| asks(*auth)).collect::<Vec<_>>(),
            [4, 7, 9]
        );

        // The rest signs in with an account, in Windows' own settings, unless it is set up already.
        for auth in [3, 6, 8, 11] {
            let mut office = net("Office", 80, false, None);
            office.auth = auth;
            assert_eq!(
                signs_in_elsewhere(&office),
                !super::super::uses_rust_management(),
                "{auth}"
            );
            office.profile = Some("Office".into());
            assert!(!signs_in_elsewhere(&office), "{auth}");
        }
        assert!(!signs_in_elsewhere(&net("Home", 80, false, None)));
    }

    #[test]
    fn no_scan_starts_by_itself_while_an_adapter_is_connected() {
        let scans = |ask, adapters: &[u32]| may_scan(ask, adapters.iter().copied());
        assert!(scans(Ask::ScanWhenIdle, &[4]));
        assert!(scans(Ask::ScanWhenIdle, &[0, 3, 4]));
        // Connected, an ad-hoc host, associating, looking for the network, signing in.
        for state in [1, 2, 5, 6, 7] {
            assert!(!scans(Ask::ScanWhenIdle, &[state]), "{state}");
            assert!(
                !scans(Ask::ScanWhenIdle, &[4, state]),
                "{state} on the second adapter"
            );
            assert!(!scans(Ask::Connection, &[state]) && !scans(Ask::List, &[state]));
            assert!(scans(Ask::Scan, &[state]), "the user's refresh");
        }
        assert!(!scans(Ask::Connection, &[4]) && !scans(Ask::List, &[4]));
    }

    #[test]
    fn a_click_is_for_the_network_that_was_painted() {
        let mut ui = NetUi::default();
        ui.snap.networks = vec![net("Home", 80, false, None), net("Cafe", 40, false, None)];
        ui.painted = ui.snap.networks.iter().map(WifiNet::key).collect();
        // A newer list came before the repaint, in another order and without Home.
        ui.snap.networks = vec![net("Lab", 90, false, None), net("Cafe", 60, false, None)];
        assert_eq!(
            ui.painted(1).map(|n| (&*n.ssid, n.signal)),
            Some(("Cafe", 60))
        );
        assert_eq!(ui.painted(0), None);
        assert_eq!(ui.painted(2), None);
    }

    #[test]
    fn flyout_geometry_is_at_least_300x340_and_anchored_bottom_right_in_work_area() {
        for (work, dpi) in [
            (RECT { left: 0, top: 0, right: 1920, bottom: 1036 }, 96),
            (RECT { left: 0, top: 0, right: 2560, bottom: 1374 }, 144),
            (RECT { left: 0, top: 0, right: 1366, bottom: 724 }, 120),
            (RECT { left: -1920, top: 0, right: 0, bottom: 1040 }, 96),
            (RECT { left: 0, top: 0, right: 800, bottom: 534 }, 168),
        ] {
            let r = flyout_rect(work, dpi);
            assert!(r.width() >= 300 && r.height() >= 340, "{dpi}: {}x{}", r.width(), r.height());
            assert!(r.left >= work.left && r.top >= work.top, "inside work area");
            assert!(r.right <= work.right && r.bottom <= work.bottom, "inside work area");
            let margin = s(dpi, 8);
            assert_eq!(work.right - r.right, margin, "anchored right");
            assert_eq!(work.bottom - r.bottom, margin, "anchored bottom");
        }
        let r = flyout_rect(RECT { left: 0, top: 0, right: 1920, bottom: 1036 }, 96);
        assert_eq!((r.width(), r.height()), (332, 400));
    }

    #[test]
    fn native_wlan_policy_respects_override_and_29716_vs_26100() {
        // 29716 SV08 (uses_rust_mgmt=false) with its URI => native Windows WLAN panel, whichever
        // programs of older builds (NetworkUXBroker.exe, ShellExperienceHost.exe) are missing.
        assert!(decide_net_flyout_mode(None, false, true));
        assert!(decide_net_flyout_mode(Some("auto"), false, true));
        // 26100 ExtremeTrim (uses_rust_mgmt=true) => built-in flyout.
        assert!(!decide_net_flyout_mode(None, true, true));
        // Missing URI => safe fallback to built-in flyout.
        assert!(!decide_net_flyout_mode(None, false, false));
        // Explicit env overrides always win.
        assert!(decide_net_flyout_mode(Some("native"), true, false));
        assert!(!decide_net_flyout_mode(Some("builtin"), false, true));
    }

    #[test]
    fn location_denied_while_wifi_up_preserves_connected_tray_glyph_and_struct_size() {
        assert_eq!(std::mem::size_of::<WlanConnectionAttributes>(), 604);
        assert_eq!(std::mem::size_of::<WlanRadioState>(), 772);
        let snap = NetSnapshot {
            wlan: WlanState::LocationDenied,
            networks: Vec::new(),
            eth: EthState::None,
            wifi_up: true,
            ..NetSnapshot::default()
        };
        record_tray_state(&snap);
        assert_eq!(tray_glyph(), NetGlyph::Wifi(4));
        assert_eq!(generation_of_phy(7), Some("Wi-Fi 4"));
        assert_eq!(generation_of_phy(8), Some("Wi-Fi 5"));
        assert_eq!(generation_of_phy(10), Some("Wi-Fi 6"));
        assert_eq!(generation_of_phy(11), Some("Wi-Fi 7"));
        assert_eq!(generation_of_phy(0), None);
    }

    #[test]
    fn the_buttons_glyph_survives_its_encoding() {
        let shown = |snap: NetSnapshot| NetGlyph::from_code(snap.glyph().code());
        for (signal, arcs) in [(0, 1), (30, 2), (60, 3), (100, 4)] {
            let networks = vec![net("Home", signal, true, None)];
            let snap = NetSnapshot {
                networks,
                wifi_up: true,
                ..NetSnapshot::default()
            };
            assert_eq!(shown(snap), NetGlyph::Wifi(arcs));
        }
        let wlan = WlanState::NoAdapter;
        for (snap, glyph) in [
            (
                NetSnapshot {
                    wlan,
                    eth: EthState::Connected,
                    ..Default::default()
                },
                NetGlyph::Ethernet,
            ),
            // A phone or a modem: no red cross.
            (
                NetSnapshot {
                    wlan,
                    other_net: true,
                    ..Default::default()
                },
                NetGlyph::Ethernet,
            ),
            (
                NetSnapshot {
                    wlan,
                    eth: EthState::Unplugged,
                    ..Default::default()
                },
                NetGlyph::Offline(false),
            ),
            (
                NetSnapshot {
                    wlan: WlanState::ServiceOff,
                    ..Default::default()
                },
                NetGlyph::Offline(true),
            ),
            (
                NetSnapshot {
                    wlan: WlanState::Ready,
                    ..Default::default()
                },
                NetGlyph::Offline(true),
            ),
        ] {
            assert_eq!(shown(snap), glyph);
        }
    }
}
