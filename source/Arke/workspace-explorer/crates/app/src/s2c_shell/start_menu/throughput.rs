//! S2C 29716: the UI thread never opens physical drives or reads adapter tables.
//! One ordinary worker samples only on demand. A capacity of one coalesces
//! timer bursts and the publishing lock never covers any device access.
use super::super::ffi::{query_disk_bytes_total, query_net_bytes_total};
use parking_lot::Mutex;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

const MAX_AGE: Duration = Duration::from_millis(3500);
const MIN_GAP: Duration = Duration::from_millis(200);

#[derive(Default, Clone, Copy)]
pub(super) struct Rates {
    pub(super) disk: Option<f64>,
    pub(super) net: Option<f64>,
}

#[derive(Clone, Copy)]
struct Counters {
    at: Instant,
    disk: Option<u64>,
    net: Option<u64>,
}

impl Counters {
    fn sample() -> Self {
        let disk = query_disk_bytes_total();
        let net = query_net_bytes_total();
        Self {
            at: Instant::now(),
            disk,
            net,
        }
    }

    fn rates(self, previous: Self) -> Option<Rates> {
        let dt = self.at.checked_duration_since(previous.at)?;
        if !(MIN_GAP..=MAX_AGE).contains(&dt) {
            return None;
        }
        let rate =
            |a: Option<u64>, b: Option<u64>| Some(a?.checked_sub(b?)? as f64 / dt.as_secs_f64());
        Some(Rates {
            disk: rate(self.disk, previous.disk),
            net: rate(self.net, previous.net),
        })
    }
}

static LATEST: Mutex<Option<(Instant, Rates)>> = Mutex::new(None);
static WAKE: OnceLock<Option<mpsc::SyncSender<()>>> = OnceLock::new();

fn launch() -> Option<mpsc::SyncSender<()>> {
    let (tx, rx) = mpsc::sync_channel(1);
    let result = std::thread::Builder::new()
        .name("start-vitals".into())
        .spawn(move || {
            let mut previous = None;
            while rx.recv().is_ok() {
                let mut next = Counters::sample();
                let mut rates = previous.and_then(|last| next.rates(last));
                if rates.is_none() {
                    let first = next;
                    std::thread::sleep(MIN_GAP);
                    next = Counters::sample();
                    rates = next.rates(first);
                }
                previous = Some(next);
                *LATEST.lock() = rates.map(|r| (next.at, r));
            }
        });
    match result {
        Ok(_) => Some(tx),
        Err(err) => {
            log::warn!("s2c-start: device counters unavailable: {err}");
            None
        }
    }
}

pub(super) fn request() {
    if let Some(sender) = WAKE.get_or_init(launch) {
        let _ = sender.try_send(());
    }
}

pub(super) fn recent() -> Rates {
    LATEST
        .try_lock()
        .and_then(|slot| *slot)
        .filter(|(when, _)| when.elapsed() <= MAX_AGE)
        .map(|(_, rates)| rates)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actual_timing_drives_the_rates_and_counter_resets_do_not_wrap() {
        let a = Counters {
            at: Instant::now(),
            disk: Some(1200),
            net: Some(2400),
        };
        let b = Counters {
            at: a.at + Duration::from_millis(500),
            disk: Some(1300),
            net: Some(2399),
        };
        let rates = b.rates(a).unwrap();
        assert_eq!(rates.disk.map(f64::to_bits), Some(200.0_f64.to_bits()));
        assert!(rates.net.is_none());
        let next = Counters {
            disk: None,
            net: Some(2400),
            ..b
        }
        .rates(a)
        .unwrap();
        assert!(next.disk.is_none());
        assert_eq!(next.net.map(f64::to_bits), Some(0));
    }

    #[test]
    fn never_report_stale_reversed_or_near_simultaneous_samples() {
        let a = Counters {
            at: Instant::now(),
            disk: Some(2100),
            net: None,
        };
        for elapsed in [
            Duration::ZERO,
            MIN_GAP.saturating_sub(Duration::from_nanos(1)),
            MAX_AGE + Duration::from_nanos(1),
        ] {
            let b = Counters {
                at: a.at + elapsed,
                ..a
            };
            assert!(b.rates(a).is_none());
            assert!(a.rates(b).is_none());
        }
        assert!(
            (Counters {
                at: a.at + MIN_GAP,
                ..a
            })
            .rates(a)
            .is_some()
        );
    }
}
