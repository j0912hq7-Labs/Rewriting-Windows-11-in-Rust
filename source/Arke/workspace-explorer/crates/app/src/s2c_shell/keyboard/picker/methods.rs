//! Input methods that share one keyboard layout. Pinyin, Wubi and any other Chinese one are all
//! layout `08040804`, so a list of layouts shows them as one entry, and Win+Space could not leave
//! it. The Text Services Framework tells them apart.
//!
//! The calls and the rule that keeps an unknown method from being hidden are from WinRust,
//! `plugins/topbar/src/lang/profile.rs` and `choices` in `plugins/topbar/src/lang.rs`, commit
//! dc72e3a2fbf6b2e2dfae642b37e2c54d0cddded5 (#965). A layout with a single method stays as it was.
use super::model::identity;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfInputProcessorProfileMgr,
    ITfInputProcessorProfiles, TF_INPUTPROCESSORPROFILE, TF_IPP_FLAG_ENABLED,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORSESSION, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::core::{GUID, Interface};

/// One input method of a language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Method {
    lang: u16,
    class: GUID,
    profile: GUID,
}

/// One entry of the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) layout: usize,
    /// Set when several input methods share the layout.
    pub(super) method: Option<Method>,
}

impl Choice {
    fn is_of(self, layout: usize) -> bool {
        identity(self.layout) == identity(layout)
    }
}

/// The languages whose input methods share a layout: Chinese, Japanese and Korean.
fn has_methods(lang: u16) -> bool {
    matches!(lang & 0x3ff, 0x04 | 0x11 | 0x12)
}

/// The layout that stands for the input methods of its language and is no keyboard by itself.
fn stands_for_methods(layout: usize) -> bool {
    let id = identity(layout);
    id >> 16 == id & 0xffff && has_methods(id as u16)
}

/// The entries for the loaded layouts. A layout that several methods share becomes one entry for
/// each. If it is in use with a method that is not among them, it stays a single entry.
pub(super) fn listed(
    layouts: &[usize],
    current: usize,
    active: Option<Method>,
    enabled: impl Fn(u16) -> Vec<Method>,
) -> Vec<Choice> {
    let mut all = Vec::new();
    for &layout in layouts {
        let methods = if stands_for_methods(layout) {
            enabled(layout as u16)
        } else {
            Vec::new()
        };
        let known = identity(layout) != identity(current)
            || active.is_some_and(|method| methods.contains(&method));
        if methods.len() > 1 && known {
            all.extend(methods.into_iter().map(|method| Choice {
                layout,
                method: Some(method),
            }));
        } else {
            all.push(Choice {
                layout,
                method: None,
            });
        }
    }
    all
}

/// The entry for the layout and the method in use.
pub(super) fn in_use(
    choices: &[Choice],
    layout: usize,
    active: impl FnOnce(u16) -> Option<Method>,
) -> Option<usize> {
    let first = choices.iter().position(|choice| choice.is_of(layout))?;
    if choices[first].method.is_none() {
        return Some(first);
    }
    let method = active(layout as u16)?;
    choices
        .iter()
        .position(|choice| choice.is_of(layout) && choice.method == Some(method))
}

/// The entry in use while a switch to `asked` is under way. The field and the session learn of a new
/// method one after the other. For a moment the asked layout may have another or an unknown method,
/// and the old one an unknown method. Both mean "not yet".
pub(super) fn under_way(
    choices: &[Choice],
    origin: usize,
    asked: usize,
    layout: usize,
    now: Option<usize>,
) -> Option<usize> {
    let from = choices.get(origin)?;
    let to = choices.get(asked)?;
    let arriving = to.method.is_some() && to.is_of(layout) && now != Some(asked);
    let leaving = from.is_of(layout) && now.is_none();
    if arriving || leaving {
        Some(origin)
    } else {
        now
    }
}

thread_local! {
    /// Made when first needed and never released: the thread's COM is gone before its variables.
    static MANAGER: ManuallyDrop<Option<ITfInputProcessorProfileMgr>> = ManuallyDrop::new(
        manager()
            .inspect_err(|error| log::warn!("s2c-input: no list of input methods: {error}"))
            .ok(),
    );
}

fn manager() -> windows::core::Result<ITfInputProcessorProfileMgr> {
    // SAFETY: an in-box class of this process, for a thread that is an apartment of its own.
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
}

fn with<R>(read: impl FnOnce(&ITfInputProcessorProfileMgr) -> Option<R>) -> Option<R> {
    MANAGER.with(|manager| manager.as_ref().and_then(read))
}

impl Method {
    fn of(found: &TF_INPUTPROCESSORPROFILE, lang: u16) -> Option<Self> {
        (found.langid == lang
            && found.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR
            && found.catid == GUID_TFCAT_TIP_KEYBOARD)
            .then_some(Self {
                lang,
                class: found.clsid,
                profile: found.guidProfile,
            })
    }

    /// Its own name, in the user's display language.
    pub(super) fn name(self) -> Option<String> {
        with(|manager| {
            let profiles = manager.cast::<ITfInputProcessorProfiles>().ok()?;
            // SAFETY: borrows the identifiers of this value for the call.
            let name = unsafe {
                profiles.GetLanguageProfileDescription(&self.class, self.lang, &self.profile)
            }
            .ok()?
            .to_string();
            (!name.trim().is_empty()).then_some(name)
        })
    }

    /// Makes it the method of the session. When the field has another language, it is the one with
    /// which this language then starts.
    pub(super) fn activate(self) -> windows::core::Result<()> {
        MANAGER.with(|manager| {
            let Some(manager) = manager.as_ref() else {
                return Err(windows::Win32::Foundation::E_NOINTERFACE.into());
            };
            // SAFETY: borrows the identifiers of this value for the call. A method has no layout.
            unsafe {
                manager.ActivateProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR,
                    self.lang,
                    &self.class,
                    &self.profile,
                    HKL::default(),
                    TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
                )
            }
        })
    }
}

/// The method in use in the session.
///
/// Every thread keeps an answer of its own. A change made with `activate` reaches all of them, but
/// one made with Windows' own Ctrl+Shift does not: neither messages nor an activated Text Services
/// Framework nor a new object gave an old thread another answer (29716). A thread that asks for the
/// first time gets the right one, so each question has its own. That takes a millisecond or two.
pub(super) fn active(lang: u16) -> Option<Method> {
    /// The desktop thread doesn't wait longer than this for a part of Windows that is stuck.
    const PATIENCE: Duration = Duration::from_millis(500);
    /// The last question has no answer yet. Nobody asks again before.
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !has_methods(lang) || ASKED.swap(true, Ordering::AcqRel) {
        return None;
    }
    let (sender, answer) = mpsc::sync_channel(1);
    let thread = std::thread::Builder::new()
        .name("s2c-input-method".into())
        .spawn(move || {
            let method = first_answer(lang);
            ASKED.store(false, Ordering::Release);
            // Fails when it took too long.
            let _ = sender.send(method);
        });
    if let Err(error) = thread {
        ASKED.store(false, Ordering::Release);
        log::warn!("s2c-input: method in use unknown: {error}");
        return None;
    }
    answer
        .recv_timeout(PATIENCE)
        .inspect_err(|_| log::warn!("s2c-input: no answer about the method in use"))
        .ok()?
}

/// Only for a new thread.
fn first_answer(lang: u16) -> Option<Method> {
    // SAFETY: the thread is new and has no apartment yet.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .ok()?;
    let answer = manager().ok().and_then(|manager| {
        let mut found = TF_INPUTPROCESSORPROFILE::default();
        // SAFETY: writes only the local result.
        unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &raw mut found) }.ok()?;
        Method::of(&found, lang)
    });
    // SAFETY: pairs with the call above. The object is gone.
    unsafe { CoUninitialize() };
    answer
}

/// The methods that the user has added for a language.
pub(super) fn enabled(lang: u16) -> Vec<Method> {
    with(|manager| {
        // SAFETY: a query without pointers. The list is this thread's own.
        let list = unsafe { manager.EnumProfiles(lang) }.ok()?;
        let mut all = Vec::new();
        for _ in 0..256 {
            let mut next = [TF_INPUTPROCESSORPROFILE::default()];
            let mut count = 0;
            // SAFETY: writes one local entry and its count.
            if unsafe { list.Next(&mut next, &raw mut count) }.is_err() || count != 1 {
                break;
            }
            if next[0].dwFlags & TF_IPP_FLAG_ENABLED != 0
                && let Some(method) = Method::of(&next[0], lang)
            {
                all.push(method);
            }
        }
        Some(all)
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHINESE: usize = 0x0804_0804;
    const CHINESE_US: usize = 0x0409_0804;
    const US: usize = 0x0409_0409;

    fn method(lang: u16, id: u128) -> Method {
        Method {
            lang,
            class: GUID::from_u128(id),
            profile: GUID::from_u128(id),
        }
    }

    fn pinyin() -> Method {
        method(0x0804, 1)
    }

    fn wubi() -> Method {
        method(0x0804, 2)
    }

    fn of(layout: usize, method: Method) -> Choice {
        Choice {
            layout,
            method: Some(method),
        }
    }

    fn plain(layout: usize) -> Choice {
        Choice {
            layout,
            method: None,
        }
    }

    /// Both Chinese methods. No other language may be asked.
    fn two(lang: u16) -> Vec<Method> {
        assert_eq!(lang, 0x0804);
        vec![pinyin(), wubi()]
    }

    #[test]
    fn methods_that_share_a_layout_are_entries_of_their_own() {
        assert_eq!(
            listed(&[CHINESE], CHINESE, Some(wubi()), two),
            [of(CHINESE, pinyin()), of(CHINESE, wubi())]
        );
        // A keyboard of the same language, and other languages, stay what they are.
        assert_eq!(
            listed(&[US, CHINESE, CHINESE_US], US, None, two),
            [
                plain(US),
                of(CHINESE, pinyin()),
                of(CHINESE, wubi()),
                plain(CHINESE_US)
            ]
        );
        // The same layout, as a 64-bit handle.
        let handle = 0xffff_ffff_0804_0804_usize;
        assert_eq!(
            listed(&[handle], CHINESE, Some(pinyin()), two),
            [of(handle, pinyin()), of(handle, wubi())]
        );
    }

    #[test]
    fn a_layout_with_one_method_or_an_unknown_one_stays_one_entry() {
        let one = |_| vec![pinyin()];
        assert_eq!(
            listed(&[CHINESE], CHINESE, Some(pinyin()), one),
            [plain(CHINESE)]
        );
        assert_eq!(
            listed(&[CHINESE], CHINESE, None, |_| Vec::new()),
            [plain(CHINESE)]
        );
        // In use, but with none of the listed methods: the picker must still open.
        for active in [None, Some(method(0x0804, 3))] {
            assert_eq!(listed(&[CHINESE], CHINESE, active, two), [plain(CHINESE)]);
        }
    }

    #[test]
    fn the_entry_in_use_follows_the_layout_and_the_method() {
        let choices = [of(CHINESE, pinyin()), of(CHINESE, wubi()), plain(US)];
        assert_eq!(in_use(&choices, CHINESE, |_| Some(wubi())), Some(1));
        assert_eq!(in_use(&choices, CHINESE, |_| Some(method(0x0804, 3))), None);
        assert_eq!(in_use(&choices, CHINESE, |_| None), None);
        assert_eq!(in_use(&choices, CHINESE_US, |_| Some(pinyin())), None);
        // Without shared layouts nothing asks for a method.
        let never = |_| panic!("asked for a method");
        assert_eq!(in_use(&choices, US, never), Some(2));
        assert_eq!(
            in_use(&[plain(US), plain(CHINESE)], CHINESE, never),
            Some(1)
        );
    }

    #[test]
    fn a_switch_is_not_there_before_its_method_is() {
        let choices = [of(CHINESE, pinyin()), of(CHINESE, wubi()), plain(US)];
        // From one method to the other.
        assert_eq!(under_way(&choices, 0, 1, CHINESE, Some(0)), Some(0));
        assert_eq!(under_way(&choices, 0, 1, CHINESE, Some(1)), Some(1));
        // From English: the language is there first, then its last method, then the asked one.
        assert_eq!(under_way(&choices, 2, 1, US, Some(2)), Some(2));
        assert_eq!(under_way(&choices, 2, 1, CHINESE, None), Some(2));
        assert_eq!(under_way(&choices, 2, 1, CHINESE, Some(0)), Some(2));
        assert_eq!(under_way(&choices, 2, 1, CHINESE, Some(1)), Some(1));
        // To English: the session may have left the method before the field left the layout.
        assert_eq!(under_way(&choices, 0, 2, CHINESE, None), Some(0));
        assert_eq!(under_way(&choices, 0, 2, US, Some(2)), Some(2));
        // What somebody else chose meanwhile is taken as it is.
        assert_eq!(under_way(&choices, 0, 2, CHINESE, Some(1)), Some(1));
        assert_eq!(under_way(&choices, 0, 1, CHINESE_US, None), None);
    }

    #[test]
    fn only_a_keyboard_method_of_the_language_counts() {
        let mut found = TF_INPUTPROCESSORPROFILE {
            langid: 0x0804,
            dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
            catid: GUID_TFCAT_TIP_KEYBOARD,
            clsid: GUID::from_u128(1),
            guidProfile: GUID::from_u128(1),
            ..Default::default()
        };
        assert_eq!(Method::of(&found, 0x0804), Some(pinyin()));
        assert_eq!(Method::of(&found, 0x0404), None);
        // One program with two methods.
        found.guidProfile = GUID::from_u128(2);
        assert_ne!(Method::of(&found, 0x0804), Some(pinyin()));
        found.catid = GUID::from_u128(9);
        assert_eq!(Method::of(&found, 0x0804), None);
        found.catid = GUID_TFCAT_TIP_KEYBOARD;
        found.dwProfileType = 2;
        assert_eq!(Method::of(&found, 0x0804), None);
    }

    /// Only reads. Compare the list with the languages in Settings.
    #[test]
    #[ignore = "reads the input methods of this PC: run by hand"]
    #[expect(clippy::print_stderr, reason = "the list is what this is for")]
    fn the_methods_of_this_pc() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: the thread of this test ends with it.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
        for lang in [0x0804_u16, 0x0404, 0x0411, 0x0412, 0x0409] {
            let methods = enabled(lang);
            let names: Vec<_> = methods.iter().map(|method| method.name()).collect();
            let now = active(lang);
            eprintln!(
                "{lang:04x}: {names:?}, in use {:?}",
                now.and_then(Method::name)
            );
            assert!(names.iter().all(Option::is_some));
            assert!(now.is_none_or(|now| methods.contains(&now)));
        }
    }
}
