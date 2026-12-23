//! The reminder shown on return that Argus refreshed less often meanwhile
//! (Argus issue 754). What it reports, not its localized text, tells one
//! reminder from another.
use argus_core::i18n::{self, Locale};

/// Where the window was meanwhile. Each place has its own interval, reminder
/// and "don't remind me".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RateSource {
    Minimized,
    Tray,
}

impl RateSource {
    /// The preference that keeps its reminders away.
    pub fn quiet(self) -> &'static str {
        match self {
            Self::Minimized => "notice.minimizedRate",
            Self::Tray => "notice.trayRate",
        }
    }

    /// The settings section with its interval, and the interval's name there.
    pub fn setting(self) -> (&'static str, &'static str) {
        match self {
            Self::Minimized => ("data", "minimizedInterval"),
            Self::Tray => ("components", "trayInterval"),
        }
    }

    fn text_key(self) -> &'static str {
        match self {
            Self::Minimized => "shell.background.notice.minimized",
            Self::Tray => "shell.background.notice.tray",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RateNotice {
    pub source: RateSource,
    pub foreground_ms: u64,
    pub background_ms: u64,
}

impl RateNotice {
    /// Keep an existing reminder's actions, hover state and original deadline.
    pub fn should_show(self, away_ms: u64, mut live: impl Iterator<Item = Self>) -> bool {
        self.background_ms > self.foreground_ms
            && away_ms > self.foreground_ms
            && !live.any(|active| active == self)
    }

    /// Where the window was, and both intervals.
    pub fn text(self) -> String {
        self.text_in(i18n::locale())
    }

    fn text_in(self, locale: Locale) -> String {
        let seconds = |ms: u64| crate::regional::numeric((ms as f64 / 1000.).to_string());
        i18n::format_in(
            locale,
            self.source.text_key(),
            &[
                ("from", &seconds(self.foreground_ms)),
                ("to", &seconds(self.background_ms)),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{RateNotice, RateSource};
    use argus_core::i18n::{Locale, text_in};
    use std::collections::HashSet;

    const MINIMIZED: RateNotice = RateNotice {
        source: RateSource::Minimized,
        foreground_ms: 1000,
        background_ms: 5000,
    };
    const TRAY: RateNotice = RateNotice {
        source: RateSource::Tray,
        ..MINIMIZED
    };

    #[test]
    fn repeated_restore_checks_every_live_reminder() {
        assert!(MINIMIZED.should_show(1059, std::iter::empty()));
        assert!(!MINIMIZED.should_show(1061, [TRAY, MINIMIZED].into_iter()));
        assert!(MINIMIZED.should_show(1061, [TRAY].into_iter()));
    }

    #[test]
    fn changed_sampling_intervals_can_be_reported() {
        for rate in [
            RateNotice {
                foreground_ms: 500,
                ..MINIMIZED
            },
            RateNotice {
                background_ms: 7000,
                ..MINIMIZED
            },
        ] {
            assert!(rate.should_show(1061, [MINIMIZED].into_iter()));
        }
    }

    #[test]
    fn no_notice_without_a_slowdown_or_after_a_short_absence() {
        let same = RateNotice {
            background_ms: 1000,
            ..MINIMIZED
        };
        assert!(!same.should_show(2000, std::iter::empty()));
        assert!(!MINIMIZED.should_show(1000, std::iter::empty()));
    }

    /// Reminders that can be on screen together never read the same: each
    /// says where the window was and both intervals.
    #[test]
    fn every_reminder_reads_differently_in_every_language() {
        crate::catalog::register();
        for locale in Locale::ALL {
            let mut texts = HashSet::new();
            for source in [RateSource::Minimized, RateSource::Tray] {
                let raw = text_in(locale, source.text_key());
                assert_ne!(raw, source.text_key(), "{locale:?}");
                for (foreground_ms, background_ms) in [(500, 5000), (1000, 5000), (1000, 7000)] {
                    let text = RateNotice {
                        source,
                        foreground_ms,
                        background_ms,
                    }
                    .text_in(locale);
                    assert!(!text.contains(['{', '}']), "{locale:?}: {text}");
                    assert!(texts.insert(text), "{locale:?}");
                }
            }
            assert_eq!(texts.len(), 6);
        }
        assert_ne!(RateSource::Minimized.quiet(), RateSource::Tray.quiet());
        assert_ne!(RateSource::Minimized.setting(), RateSource::Tray.setting());
    }
}
