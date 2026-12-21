//! One low-cost worker for the owning shell. The UI thread never waits for a database lock.
mod index;
mod scope;
mod profile;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;

pub(super) struct Subscription(Arc<AtomicBool>);
impl Drop for Subscription {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
pub(super) fn start(allowed: fn() -> bool, log: fn(&str)) -> Option<Subscription> {
    if !allowed() {
        return None;
    }
    let quit = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&quit);
    let thread = thread::Builder::new()
        .name("s2c-settings-search".into())
        .spawn(move || {
            let mut failure = None;
            let result = profile::observe(
                || !signal.load(Ordering::Acquire) && allowed(),
                |status| match status {
                    Ok(info) => {
                        failure = None;
                        if info.changed {
                            log(&format!(
                                "reconciled totals={:?} targets={:?}",
                                info.total, info.targets
                            ));
                        }
                    }
                    Err(error) if failure != Some(error) => {
                        failure = Some(error);
                        log(&format!("index unavailable {error:?}"));
                    }
                    Err(_) => (),
                },
            );
            if let Err(error) = result {
                log(&format!("observer ended {error:?}"));
            }
        });
    if let Ok(worker) = thread {
        drop(worker);
        Some(Subscription(quit))
    } else {
        log("worker unavailable");
        None
    }
}
