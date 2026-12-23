//! Which Wi-Fi network is which. A network's name (SSID) is up to 32 bytes of any kind, not text,
//! so networks are told apart by those bytes and by their kind of security, never by the text
//! shown for them (HuhDept/WinRust #1338: two names that are not UTF-8 became one row, and saving
//! one of them replaced the other's profile).

use std::fmt::Write as _;

use super::{ProfileAuth, WifiNet, profile_auth_for};

/// The kinds of security Windows keeps apart in its saved profiles. WPA, WPA2 and WPA3 with a
/// password are one kind: a router in transition mode offers them under one name, and the
/// connection may use another of them than the list says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Security {
    Open,
    Owe,
    Wep,
    Personal,
    /// 802.1X: signs in with an account or a certificate, never with a password for the network.
    Enterprise,
    /// An algorithm this panel does not know.
    Other(u32),
}

impl Security {
    fn of(net: &WifiNet) -> Self {
        match profile_auth_for(net.auth, net.cipher, net.secured) {
            Some(ProfileAuth::Open) => Self::Open,
            Some(ProfileAuth::Owe) => Self::Owe,
            Some(ProfileAuth::Wep) => Self::Wep,
            Some(ProfileAuth::WpaPsk | ProfileAuth::Wpa2Psk | ProfileAuth::Wpa3Sae) => {
                Self::Personal
            }
            // DOT11_AUTH_ALGO_WPA, _RSNA, _WPA3 (192 bit) and _WPA3_ENT.
            None if matches!(net.auth, 3 | 6 | 8 | 11) => Self::Enterprise,
            None => Self::Other(net.auth),
        }
    }
}

/// What names one network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NetKey {
    ssid: Vec<u8>,
    pub(super) security: Security,
}

impl WifiNet {
    pub(super) fn key(&self) -> NetKey {
        NetKey {
            ssid: self.ssid_bytes.clone(),
            security: Security::of(self),
        }
    }

    /// Which of two entries for one network to use: the running connection, then a saved profile,
    /// then the stronger signal (the rule of WinRust `radio.rs` for several adapters).
    fn rank(&self) -> (bool, bool, u32) {
        (self.connected, self.profile.is_some(), self.signal)
    }
}

/// One row per network: WLAN lists a network once per saved profile and once without, and once
/// more for every adapter. Adapter, profile and security settings of a row belong together: they
/// come from its best entry. Networks that send no name are left out. Sorted: connected, saved,
/// signal, name.
pub(super) fn sort_dedup(list: Vec<WifiNet>) -> Vec<WifiNet> {
    let mut out: Vec<(NetKey, WifiNet)> = Vec::with_capacity(list.len());
    for mut net in list {
        // Hidden networks have an empty name, or one of zero bytes.
        if net.ssid_bytes.iter().all(|b| *b == 0) {
            continue;
        }
        let key = net.key();
        let Some((_, best)) = out.iter_mut().find(|(k, _)| *k == key) else {
            out.push((key, net));
            continue;
        };
        if net.rank() > best.rank() {
            std::mem::swap(best, &mut net);
        }
        best.signal = best.signal.max(net.signal);
        if best.profile.is_none() && best.iface == net.iface {
            best.profile = net.profile;
        }
    }
    let mut out: Vec<WifiNet> = out.into_iter().map(|(_, net)| net).collect();
    out.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then(b.profile.is_some().cmp(&a.profile.is_some()))
            .then(b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.to_lowercase().cmp(&b.ssid.to_lowercase()))
            .then_with(|| a.ssid_bytes.cmp(&b.ssid_bytes))
    });
    out
}

/// The network's name as text. Bytes that are not UTF-8, and control characters, show as `\xNN`,
/// so names that differ only there differ on the screen too.
pub(super) fn label(ssid: &[u8]) -> String {
    let mut out = String::with_capacity(ssid.len());
    let hex = |out: &mut String, bytes: &[u8]| {
        for b in bytes {
            let _ = write!(out, "\\x{b:02X}");
        }
    };
    for chunk in ssid.utf8_chunks() {
        for c in chunk.valid().chars() {
            if c.is_control() {
                hex(&mut out, c.encode_utf8(&mut [0; 4]).as_bytes());
            } else {
                out.push(c);
            }
        }
        hex(&mut out, chunk.invalid());
    }
    out
}

const ERROR_ALREADY_EXISTS: u32 = 183;

/// Saves a new profile through `save` (which must not replace one) and returns the name it got. A
/// name in use belongs to another network, or to this one with other security settings: that
/// profile stays, and the new one gets a number, as Windows names them.
pub(super) fn save_new(
    label: &str,
    mut save: impl FnMut(&str) -> Result<(), (u32, u32)>,
) -> Result<String, (u32, u32)> {
    for n in 1..10 {
        let name = if n == 1 {
            label.to_owned()
        } else {
            format!("{label} {n}")
        };
        match save(&name) {
            Ok(()) => return Ok(name),
            Err((ERROR_ALREADY_EXISTS, _)) => {}
            Err(error) => return Err(error),
        }
    }
    Err((ERROR_ALREADY_EXISTS, 0))
}

#[cfg(test)]
mod tests {
    use super::super::build_profile_xml;
    use super::*;
    use windows::core::GUID;

    /// The network `41 <last>`: "A" and one byte that is not UTF-8.
    fn odd(last: u8, profile: Option<&str>) -> WifiNet {
        let ssid_bytes = vec![0x41, last];
        WifiNet {
            ssid: label(&ssid_bytes),
            ssid_bytes,
            signal: 50,
            secured: true,
            auth: 7,
            cipher: 4,
            connected: false,
            profile: profile.map(Into::into),
            iface: GUID::zeroed(),
        }
    }

    #[test]
    fn names_that_are_not_utf8_are_kept_apart_on_the_screen_and_in_the_profiles() {
        let rows = sort_dedup(vec![odd(0xFE, None), odd(0xFF, None), odd(0xFE, None)]);
        assert_eq!(rows.len(), 2);
        assert_eq!((&*rows[0].ssid, &*rows[1].ssid), ("A\\xFE", "A\\xFF"));

        for (row, hex) in rows.iter().zip(["41FE", "41FF"]) {
            let xml = build_profile_xml(
                &row.ssid_bytes,
                &row.ssid,
                ProfileAuth::Wpa2Psk,
                4,
                Some("12345678"),
            );
            assert!(
                xml.contains(&format!("<SSID><hex>{hex}</hex></SSID>")),
                "{xml}"
            );
            assert!(xml.contains(&format!("<name>{}</name>", row.ssid)), "{xml}");
            assert!(!xml.contains('\u{FFFD}'), "{xml}");
        }
    }

    #[test]
    fn a_name_shows_as_it_is_when_it_is_text() {
        assert_eq!(label("中文 5G 📶".as_bytes()), "中文 5G 📶");
        assert_eq!(label("Tom & Jerry's <5G>".as_bytes()), "Tom & Jerry's <5G>");
        // GBK, a truncated UTF-8 character, a line break: nothing is lost, nothing breaks the XML.
        assert_eq!(label(&[0xD6, 0xD0, 0x31]), "\\xD6\\xD01");
        assert_eq!(label(&[0x61, 0xE4, 0xB8]), "a\\xE4\\xB8");
        assert_eq!(label(b"a\nb"), "a\\x0Ab");
        assert_eq!(label("a\u{85}b".as_bytes()), "a\\xC2\\x85b");
    }

    #[test]
    fn a_name_in_use_is_never_replaced() {
        let mut saved = vec!["Home".to_owned(), "Home 2".to_owned()];
        let name = save_new("Home", |name| {
            if saved.iter().any(|s| s == name) {
                return Err((ERROR_ALREADY_EXISTS, 0));
            }
            saved.push(name.to_owned());
            Ok(())
        });
        assert_eq!(name.as_deref(), Ok("Home 3"));
        assert_eq!(saved, ["Home", "Home 2", "Home 3"]);

        // Another failure is the answer, and a name that is never free is one too.
        assert_eq!(save_new("Home", |_| Err((1206, 7))), Err((1206, 7)));
        let mut tried = 0;
        let full = save_new("Home", |_| {
            tried += 1;
            Err((ERROR_ALREADY_EXISTS, 0))
        });
        assert_eq!((full, tried), (Err((ERROR_ALREADY_EXISTS, 0)), 9));
    }

    #[test]
    fn one_name_with_two_kinds_of_security_is_two_networks() {
        let office = |auth: u32, signal: u32| WifiNet {
            ssid: "Office".into(),
            ssid_bytes: b"Office".to_vec(),
            signal,
            secured: true,
            auth,
            cipher: 4,
            connected: false,
            profile: None,
            iface: GUID::zeroed(),
        };
        // WPA2 and WPA3 with a password merge (transition mode); WPA3-Enterprise stays apart, so
        // the password box can't be shown for it, nor the personal network be lost.
        let rows = sort_dedup(vec![
            office(11, 90),
            office(7, 40),
            office(9, 60),
            office(6, 30),
        ]);
        let kinds: Vec<_> = rows.iter().map(|n| (n.key().security, n.signal)).collect();
        assert_eq!(
            kinds,
            [(Security::Enterprise, 90), (Security::Personal, 60)]
        );

        for (auth, kind) in [
            (3, Security::Enterprise),
            (8, Security::Enterprise),
            (10, Security::Owe),
            (5, Security::Other(5)),
            (12, Security::Other(12)),
        ] {
            assert_eq!(office(auth, 1).key().security, kind, "{auth}");
        }
    }

    #[test]
    fn the_adapter_and_the_profile_of_a_row_belong_together() {
        let adapter = |n: u32| GUID::from_values(n, 0, 0, [0; 8]);
        let entry = |iface: u32, signal: u32, connected: bool, profile: Option<&str>| WifiNet {
            ssid: "Home".into(),
            ssid_bytes: b"Home".to_vec(),
            signal,
            secured: true,
            auth: 7,
            cipher: 4,
            connected,
            profile: profile.map(Into::into),
            iface: adapter(iface),
        };
        let one = |list: Vec<WifiNet>| {
            let mut rows = sort_dedup(list);
            assert_eq!(rows.len(), 1);
            let row = rows.remove(0);
            (row.iface, row.profile, row.signal)
        };
        // The second adapter has the profile: a connection must use both of them.
        assert_eq!(
            one(vec![
                entry(1, 90, false, None),
                entry(2, 40, false, Some("Home"))
            ]),
            (adapter(2), Some("Home".into()), 90)
        );
        // Connected with the first one: "Disconnect" must reach that one.
        assert_eq!(
            one(vec![
                entry(2, 90, false, Some("Home")),
                entry(1, 40, true, None)
            ]),
            (adapter(1), None, 90)
        );
        // The list and the running connection of one adapter complete each other.
        assert_eq!(
            one(vec![
                entry(1, 40, true, None),
                entry(1, 50, false, Some("Home"))
            ]),
            (adapter(1), Some("Home".into()), 50)
        );
        // No profile anywhere: the stronger adapter.
        assert_eq!(
            one(vec![entry(1, 30, false, None), entry(2, 80, false, None)]),
            (adapter(2), None, 80)
        );
    }

    #[test]
    fn networks_that_send_no_name_are_left_out() {
        let mut hidden = odd(0, None);
        hidden.ssid_bytes = vec![0; 6];
        let mut empty = odd(0, None);
        empty.ssid_bytes = Vec::new();
        assert!(sort_dedup(vec![hidden, empty]).is_empty());
    }
}
