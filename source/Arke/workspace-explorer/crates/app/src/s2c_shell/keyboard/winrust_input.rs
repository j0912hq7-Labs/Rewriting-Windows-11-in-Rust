//! Foreground keyboard label, adapted from WinRust 0.8.3 topbar/lang.rs.
//! Copyright (c) 2026 Lemxy. MIT license in LICENSE-WinRust-MIT.txt.
//! This worker only reads mode bits. It never reads composition, text or keys.
//! The limit for failed reads follows commit d10472b of the same file (#1358, issue #1340).
use super::{Target, ffi, read};
use std::cell::Cell;
use std::sync::mpsc;

const IME_CMODE_NATIVE: usize = 1;
const WM_IME_CONTROL: u32 = 0x0283;
const SMTO_ERRORONEXIT: u32 = 0x0020;
/// Failed reads in a row after which a mode counts as unknown. One failure keeps the last
/// value. An application that does not answer must not leave a wrong one on the taskbar.
const MISS_LIMIT: u32 = 4;
const UNKNOWN: &str = "—";
const LOCALE_SISO639LANGNAME: u32 = 0x59;

#[link(name = "imm32.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn ImmGetDefaultIMEWnd(hwnd: ffi::HWND) -> ffi::HWND;
}

#[link(name = "Kernel32")]
unsafe extern "system" {
    fn GetLocaleInfoW(lcid: u32, code: u32, out: *mut u16, size: i32) -> i32;
}

/// How an HKL points at a KLID: a direct 16-bit id (`%08X`), or a `Layout Id` to look up under Keyboard Layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KlidHint {
    Direct(u16),
    LayoutId(u16),
}

/// The KLID lookup key for an HKL's low 32 bits (no registry, no activation).
fn klid_hint(hkl: u32) -> KlidHint {
    let device = ((hkl >> 16) & 0xffff) as u16;
    let lang = (hkl & 0xffff) as u16;
    if device & 0xf000 == 0xf000 {
        KlidHint::LayoutId(device & 0x0fff)
    } else if device != 0 {
        KlidHint::Direct(device)
    } else {
        KlidHint::Direct(lang)
    }
}

const IMC_GETCONVERSIONMODE: usize = 1;
const IMC_GETOPENSTATUS: usize = 5;

fn chinese_mode(query: impl Fn(usize) -> Option<usize>) -> Option<&'static str> {
    if query(IMC_GETOPENSTATUS)? == 0 {
        return Some("英");
    }
    let conversion = query(IMC_GETCONVERSIONMODE)?;
    Some(if conversion & IME_CMODE_NATIVE != 0 {
        "中"
    } else {
        "英"
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Source {
    field: Target,
    hkl: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Mode(&'static str),
    /// The application gave no answer in time.
    Silent,
    /// There is nobody to ask: no input method, or a window of another account.
    Closed,
}

#[derive(Clone, Copy)]
struct Sample {
    source: Source,
    reading: Reading,
}

/// What is known about one field with one layout.
#[derive(Clone, Copy)]
struct Known {
    source: Source,
    mode: Option<&'static str>,
    misses: u32,
}

impl Known {
    fn new(source: Source) -> Self {
        Self {
            source,
            mode: None,
            misses: 0,
        }
    }

    /// An answer for another field or layout says nothing about this one.
    fn learn(&mut self, sample: Sample) {
        if sample.source != self.source {
            return;
        }
        (self.mode, self.misses) = match sample.reading {
            Reading::Mode(mode) => (Some(mode), 0),
            Reading::Silent => (self.mode, self.misses.saturating_add(1)),
            Reading::Closed => (None, 0),
        };
    }

    /// Nothing while the first answer is due or none can come. The caller names the language then.
    fn text(self) -> Option<&'static str> {
        if self.misses < MISS_LIMIT {
            self.mode
        } else {
            Some(UNKNOWN)
        }
    }
}

struct Indicator {
    send: mpsc::SyncSender<Source>,
    receive: mpsc::Receiver<Sample>,
    known: Cell<Option<Known>>,
}
thread_local! { static INDICATOR: Option<Indicator> = worker(); }

fn poll(source: Source) -> Reading {
    let current = || read(source.field) == Some(source.hkl);
    if !current() {
        return Reading::Closed;
    }
    // SAFETY: the HWND belongs to the thread just checked. Null means unavailable.
    let ime = unsafe { ImmGetDefaultIMEWnd(source.field.hwnd as ffi::HWND) };
    if ime.is_null() || !super::super::desktop_actor::destination(ime) {
        return Reading::Closed;
    }
    let mode = chinese_mode(|command| {
        if !super::super::desktop_actor::destination(ime) {
            return None;
        }
        let mut reply = 0;
        // SAFETY: two read-only IMM queries with scalar arguments only. The
        // reply is local to this call. A timeout or closed window gives no data.
        let status = unsafe {
            ffi::SendMessageTimeoutW(
                ime,
                WM_IME_CONTROL,
                command,
                0,
                ffi::SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                40,
                &raw mut reply,
            )
        };
        (status != 0).then_some(reply)
    });
    match mode {
        Some(mode) if current() => Reading::Mode(mode),
        _ => Reading::Silent,
    }
}

fn worker() -> Option<Indicator> {
    let (tx, rx) = mpsc::sync_channel(1);
    let (result, receive) = mpsc::sync_channel(1);
    let _worker = std::thread::Builder::new()
        .name("S2C input indicator".to_owned())
        .spawn(move || {
            while let Ok(source) = rx.recv() {
                let reading = poll(source);
                let _ = result.try_send(Sample { source, reading });
            }
        })
        .ok()?;
    Some(Indicator {
        send: tx,
        receive,
        known: Cell::new(None),
    })
}

fn short_language(lang: u16) -> Option<String> {
    if lang == 0 {
        return None;
    }
    let mut name = [0u16; 16];
    // SAFETY: the local buffer holds the stated number of UTF-16 code units.
    let n = unsafe {
        GetLocaleInfoW(
            u32::from(lang),
            LOCALE_SISO639LANGNAME,
            name.as_mut_ptr(),
            16,
        )
    };
    if n != 3 || name[2] != 0 {
        return None;
    }
    let mut s = String::from_utf16(&name[..2]).ok()?;
    if !s.bytes().all(|v| v.is_ascii_alphabetic()) {
        return None;
    }
    s.make_ascii_uppercase();
    Some(s)
}

fn layout_text(hkl: u32) -> Option<String> {
    let lang = hkl as u16;
    // A variant or an IME handle is not itself a locale. Keep the input
    // language in that case, including when TSF substitutes a layout.
    let klid = klid_hint(hkl);
    match (lang & 0x03ff, klid) {
        (0x09, KlidHint::Direct(0x0809)) => Some("UK".to_owned()),
        (0x09, KlidHint::Direct(0x0c09)) => Some("AU".to_owned()),
        (0x09, KlidHint::Direct(0x1009)) => Some("CA".to_owned()),
        (0x11 | 0x12 | 0x04 | 0x09 | 0x0c | 0x07 | 0x19 | 0x0a, _) => None,
        _ => short_language(lang),
    }
}

pub(super) fn label(hwnd: ffi::HWND, tid: u32, hkl: usize) -> Option<String> {
    if hkl & 0x03ff != 0x04 {
        return layout_text(hkl as u32);
    }
    if hwnd.is_null() || tid == 0 {
        return None;
    }
    let source = Source {
        field: Target {
            hwnd: hwnd as usize,
            tid,
        },
        hkl,
    };
    INDICATOR.with(|probe| {
        let Some(probe) = probe else {
            return Some(UNKNOWN.to_owned());
        };
        let mut known = probe
            .known
            .get()
            .filter(|known| known.source == source)
            .unwrap_or_else(|| Known::new(source));
        match probe.receive.try_recv() {
            Ok(sample) => known.learn(sample),
            Err(mpsc::TryRecvError::Empty) => {}
            // A worker that is gone answers nothing any more.
            Err(mpsc::TryRecvError::Disconnected) => known.learn(Sample {
                source,
                reading: Reading::Silent,
            }),
        }
        probe.known.set(Some(known));
        // The UI never waits for an application. A full queue coalesces refreshes.
        let _ = probe.send.try_send(source);
        known.text().map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_winrust_mode_matrix() {
        let mode = |open, conversion| {
            chinese_mode(|q| match q {
                IMC_GETOPENSTATUS => open,
                IMC_GETCONVERSIONMODE => conversion,
                _ => None,
            })
        };
        assert_eq!(mode(Some(1), Some(0x401)), Some("中"));
        assert_eq!(mode(Some(1), Some(0x400)), Some("英"));
        assert_eq!(mode(Some(1), Some(0)), Some("英"));
        assert_eq!(mode(Some(0), None), Some("英"));
        assert_eq!(mode(Some(1), None), None);
        assert_eq!(mode(None, Some(1)), None);
    }
    const FIELD: Source = Source {
        field: Target { hwnd: 1, tid: 2 },
        hkl: 0x08040804,
    };

    fn answer(source: Source, reading: Reading) -> Sample {
        Sample { source, reading }
    }

    /// Issue #1340. The indicator showed 中 again when an application in 英 mode stopped answering.
    #[test]
    fn an_unanswered_mode_expires_to_the_neutral_sign_and_comes_back() {
        let mut known = Known::new(FIELD);
        assert_eq!(known.text(), None, "the first answer is due");
        known.learn(answer(FIELD, Reading::Mode("英")));
        for _ in 1..MISS_LIMIT {
            known.learn(answer(FIELD, Reading::Silent));
            assert_eq!(
                known.text(),
                Some("英"),
                "a busy application keeps its value"
            );
        }
        for _ in 0..2 {
            known.learn(answer(FIELD, Reading::Silent));
            assert_eq!(known.text(), Some(UNKNOWN));
        }
        known.learn(answer(FIELD, Reading::Mode("中")));
        known.learn(answer(FIELD, Reading::Silent));
        assert_eq!(known.text(), Some("中"), "an answer starts the count again");
    }

    #[test]
    fn silence_is_unknown_but_a_closed_window_shows_its_language() {
        for (reading, text) in [(Reading::Silent, Some(UNKNOWN)), (Reading::Closed, None)] {
            let mut known = Known::new(FIELD);
            for _ in 0..MISS_LIMIT {
                known.learn(answer(FIELD, reading));
            }
            assert_eq!(known.text(), text);
        }
    }

    #[test]
    fn mode_cannot_leak_across_fields_or_layouts() {
        let s = FIELD;
        for other in [
            Source {
                field: Target { hwnd: 2, ..s.field },
                ..s
            },
            Source {
                field: Target { tid: 1, ..s.field },
                ..s
            },
            Source {
                hkl: 0x04110411,
                ..s
            },
        ] {
            let mut known = Known::new(s);
            known.learn(answer(other, Reading::Mode("英")));
            assert_eq!(known.text(), None);
            known.learn(answer(s, Reading::Mode("中")));
            for _ in 0..MISS_LIMIT {
                known.learn(answer(other, Reading::Silent));
            }
            assert_eq!(known.text(), Some("中"));
        }
    }
    #[test]
    fn input_variants_and_short_labels() {
        assert_eq!(klid_hint(0xf001_0409), KlidHint::LayoutId(1));
        assert_eq!(klid_hint(0x0418_0410), KlidHint::Direct(0x0418));
        assert_eq!(klid_hint(0x0410), KlidHint::Direct(0x0410));
        for (id, text) in [
            (0x08090809, "UK"),
            (0x0c090c09, "AU"),
            (0x10091009, "CA"),
            (0x04100410, "IT"),
            (0x04160416, "PT"),
        ] {
            assert_eq!(layout_text(id).as_deref(), Some(text));
        }
        for id in [
            0, 0x40804, 0x04110411, 0x04120412, 0x04090409, 0xf0010409, 0xe0010411,
        ] {
            assert_eq!(layout_text(id), None);
        }
    }
    #[test]
    fn invalid_windows_never_query_input_or_show_another_mode() {
        assert_eq!(label(std::ptr::null_mut(), 1, 0x08040804), None);
        assert_eq!(
            poll(Source {
                field: Target { hwnd: 0, tid: 1 },
                hkl: 0x08040804
            }),
            Reading::Closed
        );
    }
}
