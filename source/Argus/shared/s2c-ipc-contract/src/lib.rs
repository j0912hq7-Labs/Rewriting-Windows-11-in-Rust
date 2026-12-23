//! Zero-conflict shared contract for S2C Scheme B / Route A+ shell & task manager:
//! - 1:1 Arke + Argus Dark/Light/Accent design language tokens
//! - Dual-pipe zero-LPE TaskmgrSvc binary wire protocol (Bootstrap + Privileged)
//! - S2C v3 16 blocked Shell Extension CLSIDs + registry loader

#![forbid(unsafe_op_in_unsafe_fn)]

pub const PIPE_TASKMGR_BOOTSTRAP: &str = r"\\.\pipe\TaskmgrBootstrap";
pub const PIPE_TASKMGR_PRIVILEGED: &str = r"\\.\pipe\TaskmgrPrivileged";

pub const WIRE_MAGIC: u32 = 0x5332_4354; // "S2CT"
pub const WIRE_VERSION: u16 = 1;

// Bootstrap flags (strictly whitelisted UI launch flags; LKMD is FORBIDDEN on Bootstrap!)
pub const BOOTSTRAP_FLAG_STARTUP: u32 = 1 << 0;
pub const BOOTSTRAP_FLAG_MINIMIZED: u32 = 1 << 1;
pub const BOOTSTRAP_FLAG_DISABLE_XAML: u32 = 1 << 2;
pub const BOOTSTRAP_FLAG_LOW_MEMORY: u32 = 1 << 3;
pub const BOOTSTRAP_FLAG_FORBIDDEN_LKMD: u32 = 1 << 15;
pub const BOOTSTRAP_ALLOWED_MASK: u32 = BOOTSTRAP_FLAG_STARTUP
    | BOOTSTRAP_FLAG_MINIMIZED
    | BOOTSTRAP_FLAG_DISABLE_XAML
    | BOOTSTRAP_FLAG_LOW_MEMORY;

#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootstrapOp {
    LaunchElevatedTaskmgr = 1,
    /// Strictly restricted to `%SystemRoot%\explorer.exe` with Admin LinkedToken:
    /// executes `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce` (respecting SafeBoot `*`).
    ExecuteHklmRunOnce = 2,
}

/// Strictly fixed-size 16-byte Bootstrap request (ZERO paths, ZERO commands, ZERO env vars).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootstrapRequest {
    pub op: BootstrapOp,
    pub tab_id: u8,
    pub flags: u32,
}

impl BootstrapRequest {
    pub const WIRE_LEN: usize = 16;

    pub fn encode(&self) -> Result<[u8; Self::WIRE_LEN], &'static str> {
        if self.tab_id > 7 {
            return Err("tab_id out of range 0..=7");
        }
        if (self.flags & BOOTSTRAP_FLAG_FORBIDDEN_LKMD) != 0
            || (self.flags & !BOOTSTRAP_ALLOWED_MASK) != 0
        {
            return Err("forbidden or unknown flag on Bootstrap pipe");
        }
        let mut buf = [0u8; Self::WIRE_LEN];
        buf[0..4].copy_from_slice(&WIRE_MAGIC.to_le_bytes());
        buf[4..6].copy_from_slice(&WIRE_VERSION.to_le_bytes());
        buf[6..8].copy_from_slice(&(self.op as u16).to_le_bytes());
        buf[8] = self.tab_id;
        buf[12..16].copy_from_slice(&self.flags.to_le_bytes());
        Ok(buf)
    }

    pub fn decode(buf: &[u8]) -> Result<Self, &'static str> {
        if buf.len() != Self::WIRE_LEN {
            return Err("invalid bootstrap frame length");
        }
        let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let ver = u16::from_le_bytes([buf[4], buf[5]]);
        let op_raw = u16::from_le_bytes([buf[6], buf[7]]);
        let tab_id = buf[8];
        let flags = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
        if magic != WIRE_MAGIC || ver != WIRE_VERSION {
            return Err("bad wire header");
        }
        let op = match op_raw {
            1 => BootstrapOp::LaunchElevatedTaskmgr,
            2 => BootstrapOp::ExecuteHklmRunOnce,
            _ => return Err("unknown bootstrap op"),
        };
        if tab_id > 7 {
            return Err("tab_id out of range");
        }
        if (flags & BOOTSTRAP_FLAG_FORBIDDEN_LKMD) != 0 || (flags & !BOOTSTRAP_ALLOWED_MASK) != 0 {
            return Err("forbidden bootstrap flag");
        }
        Ok(Self { op, tab_id, flags })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootstrapResponse {
    pub win32_error: u32,
    pub spawned_pid: u32,
}

impl BootstrapResponse {
    pub const WIRE_LEN: usize = 12;

    pub fn encode(&self) -> [u8; Self::WIRE_LEN] {
        let mut buf = [0u8; Self::WIRE_LEN];
        buf[0..4].copy_from_slice(&WIRE_MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&self.win32_error.to_le_bytes());
        buf[8..12].copy_from_slice(&self.spawned_pid.to_le_bytes());
        buf
    }

    pub fn decode(buf: &[u8]) -> Result<Self, &'static str> {
        if buf.len() != Self::WIRE_LEN {
            return Err("invalid bootstrap response length");
        }
        let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if magic != WIRE_MAGIC {
            return Err("bad response magic");
        }
        Ok(Self {
            win32_error: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
            spawned_pid: u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]),
        })
    }
}

/// Privileged pipe opcodes (ONLY accessible via High-IL `C:\Windows\System32\Taskmgr.exe`).
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivOp {
    Ping = 1,
    LiveKernelDump = 2,
    TerminateProcess = 3,
    DisconnectSession = 4,
    QueryVitals = 5,
}

// LKMD flags matching Windows Taskmgr.exe `-lkmd` sub-switches (-u/-h/-hf/-t/-a/-s/-b)
pub const LKMD_CAPTURE_USER_PAGES: u32 = 1 << 0; // -u
pub const LKMD_CAPTURE_HYPERVISOR: u32 = 1 << 1; // -h
pub const LKMD_CAPTURE_NONESSENTIAL_HV: u32 = 1 << 2; // -hf
pub const LKMD_USE_DUMP_STACK: u32 = 1 << 3; // -t
pub const LKMD_ABORT_IF_PRESSURE: u32 = 1 << 4; // -a
pub const LKMD_SECONDARY_DATA: u32 = 1 << 5; // -s
pub const LKMD_FULL_BIOS_MEM: u32 = 1 << 6; // -b

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrivRequest {
    pub op: PrivOp,
    pub arg1: u32,
    pub arg2: u32,
}

impl PrivRequest {
    pub const WIRE_LEN: usize = 16;

    pub fn encode(&self) -> [u8; Self::WIRE_LEN] {
        let mut buf = [0u8; Self::WIRE_LEN];
        buf[0..4].copy_from_slice(&WIRE_MAGIC.to_le_bytes());
        buf[4..6].copy_from_slice(&WIRE_VERSION.to_le_bytes());
        buf[6..8].copy_from_slice(&(self.op as u16).to_le_bytes());
        buf[8..12].copy_from_slice(&self.arg1.to_le_bytes());
        buf[12..16].copy_from_slice(&self.arg2.to_le_bytes());
        buf
    }

    pub fn decode(buf: &[u8]) -> Result<Self, &'static str> {
        if buf.len() != Self::WIRE_LEN {
            return Err("invalid priv frame len");
        }
        let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let ver = u16::from_le_bytes([buf[4], buf[5]]);
        let op_raw = u16::from_le_bytes([buf[6], buf[7]]);
        if magic != WIRE_MAGIC || ver != WIRE_VERSION {
            return Err("bad priv header");
        }
        let op = match op_raw {
            1 => PrivOp::Ping,
            2 => PrivOp::LiveKernelDump,
            3 => PrivOp::TerminateProcess,
            4 => PrivOp::DisconnectSession,
            5 => PrivOp::QueryVitals,
            _ => return Err("unknown priv op"),
        };
        Ok(Self {
            op,
            arg1: u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]),
            arg2: u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrivResponse {
    pub status: u32,
    pub val1: u32,
    pub val2: u32,
}

impl PrivResponse {
    pub const WIRE_LEN: usize = 16;

    pub fn encode(&self) -> [u8; Self::WIRE_LEN] {
        let mut buf = [0u8; Self::WIRE_LEN];
        buf[0..4].copy_from_slice(&WIRE_MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&self.status.to_le_bytes());
        buf[8..12].copy_from_slice(&self.val1.to_le_bytes());
        buf[12..16].copy_from_slice(&self.val2.to_le_bytes());
        buf
    }

    pub fn decode(buf: &[u8]) -> Result<Self, &'static str> {
        if buf.len() != Self::WIRE_LEN {
            return Err("invalid priv resp len");
        }
        let magic = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        if magic != WIRE_MAGIC {
            return Err("bad priv resp magic");
        }
        Ok(Self {
            status: u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
            val1: u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]),
            val2: u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]),
        })
    }
}

pub const IO_DARK: u32 = 0xF4B446;
pub const NET_DARK: u32 = 0x4FD18B;
pub const IO_LIGHT: u32 = 0xC27A00;
pub const NET_LIGHT: u32 = 0x1F9D55;

/// 1:1 Arke (`crates/ui/src/theme.rs`) + Argus (`resources/theme.json` & `replica.css`) design tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeTokens {
    pub is_dark: bool,
    pub ground: u32,      // 0xRRGGBB
    pub paper: u32,       // Left start column / content surface
    pub card: u32,        // Vitals card
    pub overlay: u32,     // Right start column / context menu (Argus flyout)
    pub taskbar: u32,     // 44px crisp taskbar
    pub ink: u32,         // Primary text
    pub ink2: u32,        // Secondary text
    pub ink3: u32,        // Muted text / shortcuts
    pub line: u32,        // Subtle 1px divider (Argus stroke)
    pub line_strong: u32, // Outer border (Argus stroke-strong)
    pub wash: u32,        // Hover fill
    pub wash_strong: u32, // Active/pressed/control fill
    pub accent: u32,      // Argus Blue or Arke Orange
    pub cpu: u32,
    pub mem: u32,
    pub io: u32,
    pub net: u32,
    pub danger: u32,
}

impl ThemeTokens {
    pub const IO_DARK: u32 = IO_DARK;
    pub const NET_DARK: u32 = NET_DARK;
    pub const IO_LIGHT: u32 = IO_LIGHT;
    pub const NET_LIGHT: u32 = NET_LIGHT;

    pub const DARK_ARGUS: Self = Self {
        is_dark: true,
        ground: 0x202020,
        paper: 0x202020,
        card: 0x282828,
        overlay: 0x282930,
        taskbar: 0x1E1F23,
        ink: 0xF1F2F6,
        ink2: 0xA9ADBB,
        ink3: 0x6F7384,
        line: 0x303030,
        line_strong: 0x3C3D42,
        wash: 0x2B2B2E,
        wash_strong: 0x2F2F33,
        accent: 0x4CC2FF,
        cpu: 0x46CFF4,
        mem: 0x9B8CFF,
        io: IO_DARK,
        net: NET_DARK,
        danger: 0xFF6A5C,
    };

    pub const LIGHT_ARGUS: Self = Self {
        is_dark: false,
        ground: 0xF3F3F3,
        paper: 0xF3F3F3,
        card: 0xF9F9FA,
        overlay: 0xFAFAFC,
        taskbar: 0xF3F3F3,
        ink: 0x1B1C22,
        ink2: 0x5B5F6D,
        ink3: 0x8E92A0,
        line: 0xE1E2E6,
        line_strong: 0xCFCFD6,
        wash: 0xEAEAEF,
        wash_strong: 0xE3E4EA,
        accent: 0x0067C0,
        cpu: 0x0A8BBD,
        mem: 0x6A52EC,
        io: IO_LIGHT,
        net: NET_LIGHT,
        danger: 0xC42B1C,
    };

    pub const fn for_mode(is_dark: bool, use_arke_orange: bool) -> Self {
        let mut t = if is_dark {
            Self::DARK_ARGUS
        } else {
            Self::LIGHT_ARGUS
        };
        if use_arke_orange {
            t.accent = if is_dark { 0xFB923C } else { 0xC2410C };
        }
        t
    }

    /// Converts 0xRRGGBB to Win32 GDI COLORREF (0x00BBGGRR).
    pub const fn to_colorref(rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        (b << 16) | (g << 8) | r
    }
}

/// Exact 16 S2C v3 `Shell Extensions\Blocked` CLSIDs (from `Apply-29716ClassicUiAndExtremeOpt.ps1`).
pub const S2C_BLOCKED_SHELL_EXT_CLSIDS: &[&str] = &[
    "{CB3B0003-8088-4EDE-8769-8B354AB2FF8C}", // Ask Copilot
    "{E2BF9676-5F8F-435C-97EB-11607A5BEDF7}", // ModernSharing
    "{F81E9010-6EA4-11CE-A7FF-00AA003CA9F6}", // Sharing / Grant Access
    "{40DD6E20-7C17-11CE-A804-00AA003CA9F6}", // ntshrui
    "{6311429E-2F1A-4777-880F-C7289FD10169}", // Inplace Share Engine
    "{99D353BC-C813-41EC-8F28-EAE61E702E57}", // Share With Verb
    "{9AD244DF-E071-4B65-B741-2A4C5F52BF32}", // Ribbon Modern Share Flyout Verb
    "{BBB9389D-CB46-4855-ADA6-4570E7342B3C}", // Ribbon Share With Verb
    "{596AB062-B4D2-4215-9F74-E9109B0A8153}", // Previous Versions
    "{FBEB8A05-BEEE-4442-804E-409D6C4515E9}", // Burn to CD
    "{D6791A63-E7E2-4FEE-BF52-5DED8E86E9B8}", // Portable Device
    "{59099400-57FF-11CE-BD94-0020AF85B590}", // Copy Disk
    "{09A47860-11B0-4DA5-AF54-2EBE81909338}", // Defender Scan EPP
    "{1D27F844-3A1F-4410-85AC-14651078412D}", // Compatibility Troubleshooter
    "{E61BF828-5E63-4287-BEF1-60B1A4FDE0E3}", // WorkFolders
    "{CB3D0F55-BC2C-4C1A-85ED-23ED75B5106B}", // OneDrive FileSyncEx
];

pub fn normalize_clsid(clsid: &str) -> String {
    let trimmed = clsid.trim().trim_matches('{').trim_matches('}');
    format!("{{{}}}", trimmed.to_ascii_uppercase())
}

pub fn is_builtin_blocked_clsid(clsid: &str) -> bool {
    let norm = normalize_clsid(clsid);
    S2C_BLOCKED_SHELL_EXT_CLSIDS.iter().any(|b| *b == norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_rejects_lkmd_and_unknown_flags() {
        let ok = BootstrapRequest {
            op: BootstrapOp::LaunchElevatedTaskmgr,
            tab_id: 7,
            flags: BOOTSTRAP_FLAG_STARTUP,
        };
        let wire = ok.encode().expect("valid bootstrap");
        assert_eq!(BootstrapRequest::decode(&wire).unwrap(), ok);

        let bad_lkmd = BootstrapRequest {
            op: BootstrapOp::LaunchElevatedTaskmgr,
            tab_id: 0,
            flags: BOOTSTRAP_FLAG_FORBIDDEN_LKMD,
        };
        assert!(bad_lkmd.encode().is_err());

        let bad_tab = BootstrapRequest {
            op: BootstrapOp::LaunchElevatedTaskmgr,
            tab_id: 9,
            flags: 0,
        };
        assert!(bad_tab.encode().is_err());

        // Wire tampering test: inject forbidden flag directly into raw bytes
        let mut tampered = wire;
        tampered[12..16].copy_from_slice(&BOOTSTRAP_FLAG_FORBIDDEN_LKMD.to_le_bytes());
        assert!(BootstrapRequest::decode(&tampered).is_err());
    }

    #[test]
    fn blocked_clsid_matching_is_case_and_brace_insensitive() {
        assert!(is_builtin_blocked_clsid("{cb3b0003-8088-4ede-8769-8b354ab2ff8c}"));
        assert!(is_builtin_blocked_clsid("09a47860-11b0-4da5-af54-2ebe81909338"));
        assert!(!is_builtin_blocked_clsid("{23170F69-40C1-278A-1000-000100020000}")); // 7-Zip allowed!
        assert!(!is_builtin_blocked_clsid("{a2a9545d-a0c2-42b4-9708-a0b2badd77c8}")); // Pin to Quick Access allowed!
    }

    #[test]
    fn theme_tokens_match_arke_argus_spec() {
        assert_eq!(ThemeTokens::DARK_ARGUS.ground, 0x202020);
        assert_eq!(ThemeTokens::DARK_ARGUS.paper, 0x202020);
        assert_eq!(ThemeTokens::DARK_ARGUS.card, 0x282828);
        assert_eq!(ThemeTokens::DARK_ARGUS.overlay, 0x282930);
        assert_eq!(ThemeTokens::DARK_ARGUS.taskbar, 0x1E1F23);
        assert_eq!(ThemeTokens::DARK_ARGUS.ink, 0xF1F2F6);
        assert_eq!(ThemeTokens::DARK_ARGUS.ink2, 0xA9ADBB);
        assert_eq!(ThemeTokens::DARK_ARGUS.ink3, 0x6F7384);
        assert_eq!(ThemeTokens::DARK_ARGUS.line, 0x303030);
        assert_eq!(ThemeTokens::DARK_ARGUS.line_strong, 0x3C3D42);
        assert_eq!(ThemeTokens::DARK_ARGUS.wash, 0x2B2B2E);
        assert_eq!(ThemeTokens::DARK_ARGUS.wash_strong, 0x2F2F33);
        assert_eq!(ThemeTokens::DARK_ARGUS.accent, 0x4CC2FF);
        assert_eq!(ThemeTokens::DARK_ARGUS.cpu, 0x46CFF4);
        assert_eq!(ThemeTokens::DARK_ARGUS.mem, 0x9B8CFF);
        assert_eq!(ThemeTokens::DARK_ARGUS.io, 0xF4B446);
        assert_eq!(ThemeTokens::DARK_ARGUS.net, 0x4FD18B);
        assert_eq!(ThemeTokens::DARK_ARGUS.danger, 0xFF6A5C);

        assert_eq!(ThemeTokens::LIGHT_ARGUS.ground, 0xF3F3F3);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.paper, 0xF3F3F3);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.card, 0xF9F9FA);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.overlay, 0xFAFAFC);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.taskbar, 0xF3F3F3);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.ink, 0x1B1C22);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.ink2, 0x5B5F6D);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.ink3, 0x8E92A0);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.line, 0xE1E2E6);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.line_strong, 0xCFCFD6);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.wash, 0xEAEAEF);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.wash_strong, 0xE3E4EA);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.accent, 0x0067C0);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.cpu, 0x0A8BBD);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.mem, 0x6A52EC);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.io, 0xC27A00);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.net, 0x1F9D55);
        assert_eq!(ThemeTokens::LIGHT_ARGUS.danger, 0xC42B1C);

        assert_eq!(ThemeTokens::to_colorref(0x4CC2FF), 0x00FFC24C);
    }
}
