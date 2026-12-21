//! A restore reminder refers to the sampling change, independent of localized text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RateSource {
    Minimized,
    Tray,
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
}

#[cfg(test)]
mod tests {
    use super::{RateNotice, RateSource};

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
}
