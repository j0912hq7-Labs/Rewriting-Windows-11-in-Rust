//! The sound flyout's volume, mute and output devices, from Core Audio.
//!
//! Core Audio answers through the Windows Audio service, which can take its time or not run at
//! all. Every call is therefore made on a worker that lives while the flyout is open; it leaves
//! its [`News`] and tells the window with [`WM_S2C_AUDIO`].
//!
//! The list of devices and the change of the default one are adapted from
//! `The-Rustceeans/WinRust` (`common/src/audio.rs`, 954697b6, MIT / Apache-2.0,
//! Copyright (c) 2026 Lemxy).

use std::ptr::null;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use parking_lot::Mutex;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    eCommunications, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::core::{GUID, HSTRING, PCWSTR, Result};

use super::super::ffi::{HWND, PostMessageW, WM_APP};

/// [`news`] has something.
pub(super) const WM_S2C_AUDIO: u32 = WM_APP + 0x274;

/// `PKEY_Device_FriendlyName`.
static FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c_254e_df1c_4efd_8020_67d1_46a8_50e0),
    pid: 14,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Output {
    pub(super) id: String,
    pub(super) name: String,
    /// Windows plays there now.
    pub(super) chosen: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Sound {
    /// Not read yet.
    #[default]
    Unknown,
    /// Nothing to set: no output device, or the Windows Audio service does not run.
    Silent { service: bool },
    Ready {
        /// 0..=100
        level: u32,
        muted: bool,
        outputs: Vec<Output>,
    },
}

impl Sound {
    pub(super) fn outputs(&self) -> &[Output] {
        match self {
            Self::Ready { outputs, .. } => outputs,
            _ => &[],
        }
    }
}

pub(super) struct News {
    pub(super) sound: Sound,
    /// The text for a change Windows refused.
    pub(super) failed: Option<&'static str>,
    /// The last [`ask`], or [`open`], this is the answer to.
    pub(super) answers: u64,
}

pub(super) enum Change {
    Level(u32),
    Mute(bool),
    /// An [`Output::id`].
    Output(String),
}

struct Desk {
    worker: Option<Sender<(u64, Change)>>,
    /// Counts [`open`] and [`ask`].
    asked: u64,
    news: Option<News>,
}

impl Desk {
    fn next(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// The worker of an earlier opening may still be busy. What it says then is old.
    fn tell(&mut self, news: News) {
        if self
            .news
            .as_ref()
            .is_none_or(|known| known.answers <= news.answers)
        {
            self.news = Some(news);
        }
    }
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    worker: None,
    asked: 0,
    news: None,
});

/// Starts to read the sound for the flyout window, until [`close`]. The number that comes back
/// tells which [`News`] are for this opening.
pub(super) fn open(flyout: HWND) -> u64 {
    let (worker, changes) = channel();
    let flyout = flyout as usize;
    let mut desk = DESK.lock();
    let number = desk.next();
    let started = std::thread::Builder::new()
        .name("s2c-sound".into())
        .spawn(move || run(flyout, &changes, number));
    match started {
        Ok(_) => desk.worker = Some(worker),
        Err(error) => {
            log::error!("s2c-shell: no worker for the sound flyout: {error}");
            desk.tell(News {
                sound: Sound::Unknown,
                failed: Some("flyout.vol_failed"),
                answers: number,
            });
            notify(flyout);
        }
    }
    drop(desk);
    number
}

/// The worker ends when it notices.
pub(super) fn close() {
    DESK.lock().worker = None;
}

/// Asks for a change. The number that comes back tells which [`News`] already know it.
pub(super) fn ask(change: Change) -> u64 {
    let mut desk = DESK.lock();
    let number = desk.next();
    if let Some(worker) = &desk.worker
        && worker.send((number, change)).is_err()
    {
        log::error!("s2c-shell: the sound flyout's worker is gone");
    }
    number
}

pub(super) fn news() -> Option<News> {
    DESK.lock().news.take()
}

fn notify(flyout: usize) {
    // SAFETY: a message without pointers to this program's window; it may be gone.
    let _ = unsafe { PostMessageW(flyout as HWND, WM_S2C_AUDIO, 0, 0) };
}

fn run(flyout: usize, changes: &Receiver<(u64, Change)>, opened: u64) {
    // SAFETY: balanced below. Core Audio works in any apartment, and this thread has no window.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut told = None;
    let mut answers = opened;
    let mut failed = None;
    loop {
        let sound = read();
        if told.as_ref() != Some(&(sound.clone(), answers)) {
            told = Some((sound.clone(), answers));
            DESK.lock().tell(News {
                sound,
                failed,
                answers,
            });
            notify(flyout);
        }
        // Meanwhile a volume key or a plugged headset can change it too.
        match changes.recv_timeout(Duration::from_millis(500)) {
            Ok(first) => {
                failed = None;
                let waiting: Vec<_> = std::iter::once(first).chain(changes.try_iter()).collect();
                for (number, change) in newest(waiting) {
                    answers = number;
                    let text = match change {
                        Change::Output(_) => "flyout.output_failed",
                        _ => "flyout.vol_failed",
                    };
                    if let Err(error) = apply(&change) {
                        log::warn!("s2c-shell: {text}: {error}");
                        failed = Some(text);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    if com.is_ok() {
        // SAFETY: balances the successful initialization; every interface is released.
        unsafe { CoUninitialize() };
    }
}

/// While the slider is dragged, levels come faster than the service takes them: of several in a
/// row only the last one counts.
fn newest(waiting: Vec<(u64, Change)>) -> Vec<(u64, Change)> {
    let mut out: Vec<(u64, Change)> = Vec::with_capacity(waiting.len());
    for next in waiting {
        if matches!(next.1, Change::Level(_))
            && let Some(last) = out.last_mut()
            && matches!(last.1, Change::Level(_))
        {
            *last = next;
        } else {
            out.push(next);
        }
    }
    out
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    // SAFETY: the caller's thread is in a COM apartment.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn default_volume(devices: &IMMDeviceEnumerator) -> Result<IAudioEndpointVolume> {
    // SAFETY: valid interfaces of this thread; the result owns its reference.
    unsafe {
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        device.Activate(CLSCTX_ALL, None)
    }
}

fn level_of(volume: &IAudioEndpointVolume) -> Result<(u32, bool)> {
    // SAFETY: a valid interface of this thread.
    let (level, muted) = unsafe { (volume.GetMasterVolumeLevelScalar()?, volume.GetMute()?) };
    Ok((
        (level.clamp(0.0, 1.0) * 100.0).round() as u32,
        muted.as_bool(),
    ))
}

/// Level and mute of the output Windows uses. `None` without one. Needs COM on this thread.
pub(super) fn master_volume() -> Option<(u32, bool)> {
    level_of(&default_volume(&enumerator().ok()?).ok()?).ok()
}

/// What a key of the keyboard does to the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::s2c_shell) enum Step {
    Down,
    Up,
    Mute,
}

impl Step {
    /// As with Windows' own keys: two points, and louder or quieter ends the mute.
    fn from(self, (level, muted): (u32, bool)) -> (u32, bool) {
        match self {
            Self::Down => (level.saturating_sub(1) / 2 * 2, false),
            Self::Up => (((level + 2) / 2 * 2).min(100), false),
            Self::Mute => (level, !muted),
        }
    }
}

/// Changes the output Windows uses and returns its level and mute. Needs COM on this thread.
pub(in crate::s2c_shell) fn step(step: Step) -> Result<(u32, bool)> {
    let volume = default_volume(&enumerator()?)?;
    let before = level_of(&volume)?;
    let after = step.from(before);
    // SAFETY: a valid interface of this thread; no event context.
    unsafe {
        if after.0 != before.0 {
            volume.SetMasterVolumeLevelScalar(after.0 as f32 / 100.0, null())?;
        }
        if after.1 != before.1 {
            volume.SetMute(after.1, null())?;
        }
    }
    Ok(after)
}

fn read() -> Sound {
    let sound = || -> Result<Sound> {
        let devices = enumerator()?;
        let (level, muted) = level_of(&default_volume(&devices)?)?;
        Ok(Sound::Ready {
            level,
            muted,
            // The volume can be set without a list to choose from.
            outputs: outputs(&devices).unwrap_or_default(),
        })
    };
    sound().unwrap_or_else(|_| Sound::Silent {
        service: super::service_runs("Audiosrv"),
    })
}

fn outputs(devices: &IMMDeviceEnumerator) -> Result<Vec<Output>> {
    // SAFETY: valid interfaces of this thread.
    unsafe {
        let chosen = id_in_role(devices, eMultimedia);
        let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        Ok((0..list.GetCount()?)
            .filter_map(|i| list.Item(i).ok())
            .filter_map(|device| {
                let id = device_id(&device)?;
                Some(Output {
                    name: device_name(&device).unwrap_or_else(|| id.clone()),
                    chosen: chosen.as_ref() == Some(&id),
                    id,
                })
            })
            .collect())
    }
}

fn id_in_role(devices: &IMMDeviceEnumerator, role: ERole) -> Option<String> {
    // SAFETY: a valid interface of this thread.
    device_id(&unsafe { devices.GetDefaultAudioEndpoint(eRender, role) }.ok()?)
}

fn device_id(device: &IMMDevice) -> Option<String> {
    // SAFETY: the string is copied before it is freed, once.
    unsafe {
        let id = device.GetId().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast()));
        text
    }
}

fn device_name(device: &IMMDevice) -> Option<String> {
    // SAFETY: a valid interface and key.
    let name = unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        store.GetValue(&raw const FRIENDLY_NAME).ok()?
    };
    Some(name.to_string()).filter(|name| !name.is_empty())
}

fn apply(change: &Change) -> Result<()> {
    let devices = enumerator()?;
    match change {
        Change::Level(level) => {
            let volume = default_volume(&devices)?;
            // SAFETY: a valid interface; no event context. Moving the slider ends the mute.
            unsafe {
                volume.SetMasterVolumeLevelScalar((*level).min(100) as f32 / 100.0, null())?;
                volume.SetMute(false, null())
            }
        }
        // SAFETY: as above.
        Change::Mute(mute) => unsafe { default_volume(&devices)?.SetMute(*mute, null()) },
        Change::Output(id) => choose(&devices, id),
    }
}

/// `CPolicyConfigClient`: Windows documents no way to choose the default device. Its own sound
/// panel and every switcher use this class.
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870a_f99c_171d_4f9e_af0d_e63d_f40c_2bc9);

#[allow(
    clippy::transmute_ptr_to_ptr,
    reason = "in the code that windows::core::interface writes"
)]
mod policy {
    use std::ffi::c_void;
    use windows::core::{HRESULT, PCWSTR};

    /// Only `SetDefaultEndpoint` is called. The others keep its place in the table.
    #[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    pub unsafe trait IPolicyConfig: windows::core::IUnknown {
        unsafe fn GetMixFormat(&self, device: PCWSTR, format: *mut *mut c_void) -> HRESULT;
        unsafe fn GetDeviceFormat(
            &self,
            device: PCWSTR,
            default: i32,
            format: *mut *mut c_void,
        ) -> HRESULT;
        unsafe fn ResetDeviceFormat(&self, device: PCWSTR) -> HRESULT;
        unsafe fn SetDeviceFormat(
            &self,
            device: PCWSTR,
            endpoint: *mut c_void,
            mix: *mut c_void,
        ) -> HRESULT;
        unsafe fn GetProcessingPeriod(
            &self,
            device: PCWSTR,
            default: i32,
            period: *mut i64,
            least: *mut i64,
        ) -> HRESULT;
        unsafe fn SetProcessingPeriod(&self, device: PCWSTR, period: *mut i64) -> HRESULT;
        unsafe fn GetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        unsafe fn SetShareMode(&self, device: PCWSTR, mode: *mut c_void) -> HRESULT;
        unsafe fn GetPropertyValue(
            &self,
            device: PCWSTR,
            fx: i32,
            key: *const c_void,
            value: *mut c_void,
        ) -> HRESULT;
        unsafe fn SetPropertyValue(
            &self,
            device: PCWSTR,
            fx: i32,
            key: *const c_void,
            value: *mut c_void,
        ) -> HRESULT;
        pub unsafe fn SetDefaultEndpoint(&self, device: PCWSTR, role: i32) -> HRESULT;
        unsafe fn SetEndpointVisibility(&self, device: PCWSTR, visible: i32) -> HRESULT;
    }
}

/// Plays on `id` from now on: programs and media, and calls too unless they have a device of
/// their own.
fn choose(devices: &IMMDeviceEnumerator, id: &str) -> Result<()> {
    let calls = id_in_role(devices, eCommunications) == id_in_role(devices, eConsole);
    let roles = [eConsole, eMultimedia, eCommunications];
    let id = HSTRING::from(id);
    // SAFETY: the class implements this interface; the string outlives the calls.
    unsafe {
        let config: policy::IPolicyConfig =
            CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        roles[..if calls { 3 } else { 2 }]
            .iter()
            .try_for_each(|role| config.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role.0).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_moves_the_volume_by_two_points_and_ends_the_mute() {
        assert_eq!(Step::Up.from((28, false)), (30, false));
        assert_eq!(Step::Up.from((29, true)), (30, false));
        assert_eq!(Step::Up.from((99, false)), (100, false));
        assert_eq!(Step::Up.from((100, false)), (100, false));
        assert_eq!(Step::Down.from((29, true)), (28, false));
        assert_eq!(Step::Down.from((28, false)), (26, false));
        assert_eq!(Step::Down.from((1, false)), (0, false));
        assert_eq!(Step::Down.from((0, false)), (0, false));
        assert_eq!(Step::Mute.from((28, false)), (28, true));
        assert_eq!(Step::Mute.from((28, true)), (28, false));
    }

    #[test]
    fn a_late_worker_does_not_replace_the_news_of_the_next_opening() {
        let news = |answers, level| News {
            sound: Sound::Ready {
                level,
                muted: false,
                outputs: Vec::new(),
            },
            failed: None,
            answers,
        };
        let mut desk = Desk {
            worker: None,
            asked: 6,
            news: None,
        };
        let opened = desk.next();
        assert!(opened > 6);
        desk.tell(news(opened, 40));
        desk.tell(news(6, 90));
        assert_eq!(desk.news.as_ref().unwrap().sound, news(opened, 40).sound);
        // Its own worker goes on: another program changed the volume.
        desk.tell(news(opened, 55));
        assert_eq!(desk.news.as_ref().unwrap().sound, news(opened, 55).sound);
    }

    #[test]
    fn of_the_levels_of_a_drag_only_the_last_one_counts() {
        let of = |list: Vec<(u64, Change)>| -> Vec<(u64, String)> {
            newest(list)
                .into_iter()
                .map(|(number, change)| {
                    let text = match change {
                        Change::Level(level) => format!("{level}%"),
                        Change::Mute(mute) => format!("mute {mute}"),
                        Change::Output(id) => id,
                    };
                    (number, text)
                })
                .collect()
        };
        assert_eq!(
            of(vec![
                (1, Change::Level(10)),
                (2, Change::Level(11)),
                (3, Change::Level(12))
            ]),
            [(3, "12%".to_owned())]
        );
        // What lies between keeps its place: the mute is for the old level and ends with the new.
        assert_eq!(
            of(vec![
                (4, Change::Level(10)),
                (5, Change::Mute(true)),
                (6, Change::Level(20)),
                (7, Change::Level(30)),
                (8, Change::Output("headset".into())),
            ]),
            [
                (4, "10%".to_owned()),
                (5, "mute true".to_owned()),
                (7, "30%".to_owned()),
                (8, "headset".to_owned()),
            ]
        );
    }
}
