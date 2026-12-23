//! The keys of a keyboard for the sound, for media and for programs (calculator, mail, home
//! page). Windows gives them to the program in front, and what that one leaves alone comes to the
//! taskbar as `HSHELL_APPCOMMAND`.
//!
//! The audio service and the media sessions can take their time, so nothing here is done on the
//! thread of the taskbar.
use std::collections::VecDeque;

use parking_lot::Mutex;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as MediaSessions;
use windows::Win32::UI::Shell::{ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE};
use windows::core::Result;

use super::super::ffi::{self, HWND, LPARAM, WM_APP};
use super::super::flyouts::{self, VolumeStep};
use super::super::launch::{self, Order};
use super::super::open_rules::association;
use super::taskbar_pins;

/// The volume is another one: its level (0..=100) and whether it is muted (0 or 1).
pub(super) const WM_S2C_VOLUME: u32 = WM_APP + 0x278;
/// `APPCOMMAND_…` of the Windows headers.
mod number {
    pub(super) const BROWSER_SEARCH: u32 = 5;
    pub(super) const BROWSER_HOME: u32 = 7;
    pub(super) const VOLUME_MUTE: u32 = 8;
    pub(super) const VOLUME_DOWN: u32 = 9;
    pub(super) const VOLUME_UP: u32 = 10;
    pub(super) const MEDIA_NEXTTRACK: u32 = 11;
    pub(super) const MEDIA_PREVIOUSTRACK: u32 = 12;
    pub(super) const MEDIA_STOP: u32 = 13;
    pub(super) const MEDIA_PLAY_PAUSE: u32 = 14;
    pub(super) const LAUNCH_MAIL: u32 = 15;
    pub(super) const LAUNCH_MEDIA_SELECT: u32 = 16;
    pub(super) const LAUNCH_APP1: u32 = 17;
    pub(super) const LAUNCH_APP2: u32 = 18;
    pub(super) const MEDIA_PLAY: u32 = 46;
    pub(super) const MEDIA_PAUSE: u32 = 47;
}

/// A service that hangs must not collect what a held key says.
const MOST_WAITING: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Media {
    Next,
    Previous,
    Stop,
    PlayPause,
    Play,
    Pause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Sound(VolumeStep),
    Media(Media),
    /// Of the key `AppKey\<number>`.
    Program(u32),
    Search,
}

/// The command in the `lParam` of `HSHELL_APPCOMMAND`, if it is one for the shell.
pub(super) fn command(l: LPARAM) -> Option<Command> {
    /// These bits say where it comes from: a key, a mouse button.
    const FROM: u32 = 0xF000;
    let number = u32::from((l >> 16) as u16) & !FROM;
    Some(match number {
        number::VOLUME_DOWN => Command::Sound(VolumeStep::Down),
        number::VOLUME_UP => Command::Sound(VolumeStep::Up),
        number::VOLUME_MUTE => Command::Sound(VolumeStep::Mute),
        number::MEDIA_NEXTTRACK => Command::Media(Media::Next),
        number::MEDIA_PREVIOUSTRACK => Command::Media(Media::Previous),
        number::MEDIA_STOP => Command::Media(Media::Stop),
        number::MEDIA_PLAY_PAUSE => Command::Media(Media::PlayPause),
        number::MEDIA_PLAY => Command::Media(Media::Play),
        number::MEDIA_PAUSE => Command::Media(Media::Pause),
        number::BROWSER_SEARCH => Command::Search,
        number::BROWSER_HOME
        | number::LAUNCH_MAIL
        | number::LAUNCH_MEDIA_SELECT
        | number::LAUNCH_APP1
        | number::LAUNCH_APP2 => Command::Program(number),
        _ => return None,
    })
}

/// Work of one kind, done in the order it came by a thread that ends with the last of it.
struct Line<T> {
    waiting: VecDeque<T>,
    working: bool,
}

impl<T: Copy + Send + 'static> Line<T> {
    const fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            working: false,
        }
    }

    fn put(line: &'static Mutex<Self>, item: T, work: impl Fn(T) + Send + 'static) {
        {
            let mut line = line.lock();
            if line.waiting.len() < MOST_WAITING {
                line.waiting.push_back(item);
            }
            if std::mem::replace(&mut line.working, true) {
                return;
            }
        }
        taskbar_pins::spawn_com_task("s2c-keys", move || {
            while let Some(item) = Self::next(line) {
                work(item);
            }
        });
    }

    fn next(line: &Mutex<Self>) -> Option<T> {
        let mut line = line.lock();
        let next = line.waiting.pop_front();
        line.working = next.is_some();
        next
    }
}

static SOUND: Mutex<Line<VolumeStep>> = Mutex::new(Line::new());
static MEDIA: Mutex<Line<Media>> = Mutex::new(Line::new());

/// Does what the key says and returns at once. [`WM_S2C_VOLUME`] follows a change of the volume.
pub(super) fn run(tray: HWND, command: Command) {
    match command {
        Command::Sound(step) => {
            let tray = tray as usize;
            Line::put(&SOUND, step, move |step| match flyouts::step_volume(step) {
                Ok((level, muted)) => {
                    // SAFETY: a message without pointers to this program's window.
                    unsafe {
                        ffi::PostMessageW(
                            tray as HWND,
                            WM_S2C_VOLUME,
                            level as usize,
                            LPARAM::from(muted),
                        );
                    }
                }
                Err(error) => log::info!("s2c-keys: {step:?}: {error}"),
            });
        }
        Command::Media(key) => Line::put(&MEDIA, key, |key| match tell(key) {
            Ok(done) => log::info!("s2c-keys: {key:?} done={done}"),
            // Nothing plays, or the service is off.
            Err(error) => log::info!("s2c-keys: {key:?}, no session: {error}"),
        }),
        Command::Program(number) => {
            taskbar_pins::spawn_com_task("s2c-keys", move || open(&program(number)));
        }
        // It is the taskbar that opens Start.
        Command::Search => {}
    }
}

/// Tells the program that plays, or played last.
fn tell(key: Media) -> Result<bool> {
    let session = MediaSessions::RequestAsync()?.join()?.GetCurrentSession()?;
    match key {
        Media::Next => session.TrySkipNextAsync(),
        Media::Previous => session.TrySkipPreviousAsync(),
        Media::Stop => session.TryStopAsync(),
        Media::PlayPause => session.TryTogglePlayPauseAsync(),
        Media::Play => session.TryPlayAsync(),
        Media::Pause => session.TryPauseAsync(),
    }?
    .join()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Program {
    File(String),
    /// The one Windows has for files of a type (`.mp3`) or addresses of a protocol (`mailto`).
    Of(String),
}

/// The user's or the machine's entry for the key, or else what Windows does without one.
fn program(number: u32) -> Program {
    let entry = |name: &str| {
        let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\AppKey\{number}");
        [ffi::HKEY_CURRENT_USER, ffi::HKEY_LOCAL_MACHINE]
            .into_iter()
            .find_map(|root| ffi::reg_read_string(root, &key, name))
            .filter(|value| !value.trim().is_empty())
    };
    program_of(number, entry)
}

fn program_of(number: u32, entry: impl Fn(&str) -> Option<String>) -> Program {
    if let Some(file) = entry("ShellExecute") {
        return Program::File(file);
    }
    if let Some(kind) = entry("Association") {
        return Program::Of(kind);
    }
    match number {
        number::BROWSER_HOME => Program::Of("http".into()),
        number::LAUNCH_MAIL => Program::Of("mailto".into()),
        number::LAUNCH_MEDIA_SELECT => Program::Of(".mp3".into()),
        number::LAUNCH_APP1 => Program::File("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}".into()),
        _ => Program::File("calc.exe".into()),
    }
}

fn open(program: &Program) {
    log::info!("s2c-keys: {program:?}");
    let kind = match program {
        Program::File(file) => {
            super::super::activation::launch(file, "");
            return;
        }
        Program::Of(kind) => kind,
    };
    // An app of the Store has a name, any other program a file.
    if let Some(app) = association::asked(kind, ASSOCSTR_APPID).filter(|app| app.contains('!')) {
        super::super::activation::launch(&format!(r"shell:AppsFolder\{app}"), "");
    } else if let Some(file) = association::asked(kind, ASSOCSTR_EXECUTABLE)
        .filter(|file| !file.to_ascii_lowercase().ends_with("openwith.exe"))
    {
        launch::run(&Order::new(file, ""));
    } else if !kind.starts_with('.') {
        // Windows says that there is no program for it, and offers to look for one.
        launch::run(&Order::new(format!("{kind}:"), ""));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_key(number: u32) -> LPARAM {
        // The low word has the keys that are down.
        LPARAM::try_from(number << 16 | 8).unwrap()
    }

    #[test]
    fn the_keys_of_a_keyboard_have_their_commands() {
        let sound = |number| command(from_key(number));
        assert_eq!(sound(8), Some(Command::Sound(VolumeStep::Mute)));
        assert_eq!(sound(9), Some(Command::Sound(VolumeStep::Down)));
        assert_eq!(sound(10), Some(Command::Sound(VolumeStep::Up)));
        assert_eq!(sound(14), Some(Command::Media(Media::PlayPause)));
        assert_eq!(sound(18), Some(Command::Program(18)));
        // By a button of the mouse, by the system.
        let (mouse, system) = (
            0x8000 | number::VOLUME_DOWN,
            0x1000 | number::MEDIA_NEXTTRACK,
        );
        assert_eq!(sound(mouse), Some(Command::Sound(VolumeStep::Down)));
        assert_eq!(sound(system), Some(Command::Media(Media::Next)));
        // Back and forward are for the program in front.
        assert_eq!(sound(1), None);
        assert_eq!(sound(2), None);
        assert_eq!(sound(0), None);
    }

    #[test]
    fn an_entry_of_the_registry_counts_before_what_windows_does_by_itself() {
        let none = |_: &str| None;
        assert_eq!(program_of(7, none), Program::Of("http".into()));
        assert_eq!(program_of(15, none), Program::Of("mailto".into()));
        assert_eq!(program_of(18, none), Program::File("calc.exe".into()));
        assert!(matches!(program_of(17, none), Program::File(file) if file.starts_with("::{")));
        let only = |wanted: &'static str| move |name: &str| (name == wanted).then(|| "x".into());
        assert_eq!(
            program_of(18, only("ShellExecute")),
            Program::File("x".into())
        );
        assert_eq!(program_of(18, only("Association")), Program::Of("x".into()));
        assert_eq!(
            program_of(18, |_| Some("both".into())),
            Program::File("both".into())
        );
    }

    #[test]
    fn work_is_done_in_order_and_the_thread_starts_again_after_a_pause() {
        static LINE: Mutex<Line<u32>> = Mutex::new(Line::new());
        let (done, seen) = std::sync::mpsc::channel();
        let wait = std::time::Duration::from_secs(20);
        for round in 0..3u32 {
            for item in 0..10 {
                let done = done.clone();
                Line::put(&LINE, round * 10 + item, move |item| {
                    done.send(item).unwrap();
                });
            }
            for item in 0..10 {
                assert_eq!(seen.recv_timeout(wait), Ok(round * 10 + item));
            }
            while LINE.lock().working {
                std::thread::yield_now();
            }
        }
    }
}
