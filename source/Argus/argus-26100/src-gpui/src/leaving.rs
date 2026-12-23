//! How long the program may still take once it was asked to quit.
//!
//! It keeps the single-instance mutex until its own work is done, and a new
//! start waits for that (`instance::PATIENCE`). A disk that takes nothing, or a
//! driver that does not answer, must not keep the task manager from opening
//! again. What happens while Windows ends the process comes after that and
//! holds no start up: NVIDIA's driver writes its shader cache then.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// Longer than an ordinary quit, which waits for the changes in flight, the
/// preferences, the settings and the last history records; shorter than a new
/// start waits for it.
pub(crate) const PATIENCE: Duration = Duration::from_secs(9);

/// How long the last words of a program that is ended here may take.
const LAST_WORDS: Duration = Duration::from_secs(1);

static DEADLINE: Deadline = Deadline::new();

struct Deadline(AtomicBool);

impl Deadline {
    const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// Runs `end` after `patience`, unless `call_off` comes first. Another
    /// `begin` meanwhile changes nothing: the first request counts.
    fn begin(&'static self, patience: Duration, end: impl FnOnce() + Send + 'static) {
        if self.0.swap(true, Ordering::AcqRel) {
            return;
        }
        let waiting = std::thread::Builder::new()
            .name("argus-leaving".into())
            .spawn(move || {
                std::thread::sleep(patience);
                if self.0.load(Ordering::Acquire) {
                    end();
                }
            });
        if let Err(error) = waiting {
            self.call_off();
            argus_core::diagnostics::warn(
                "quit deadline thread",
                argus_core::diagnostics::io(&error),
            );
        }
    }

    fn call_off(&self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The program was asked to quit with `code`: if its own work is not done
/// after `PATIENCE`, it is ended, whatever still holds it.
pub(crate) fn begin(code: i32) {
    DEADLINE.begin(PATIENCE, move || end(code));
}

/// The program stays after all: another window takes over.
pub(crate) fn call_off() {
    DEADLINE.call_off();
}

fn end(code: i32) {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // On a thread of its own: the log or the trace service can be the very
    // thing that does not answer.
    let (said, wait) = mpsc::channel();
    std::thread::spawn(move || {
        log::error!(
            "the program did not end within {} s after it was asked to quit",
            PATIENCE.as_secs()
        );
        crate::stop_network_session();
        log::logger().flush();
        let _ = said.send(());
    });
    let _ = wait.recv_timeout(LAST_WORDS);
    // `std::process::exit` would wait for the locks a stuck thread holds.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
}

#[cfg(test)]
mod tests {
    use super::Deadline;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Duration;

    const SOON: Duration = Duration::from_millis(40);

    #[test]
    fn a_program_that_does_not_quit_is_ended_once() {
        static DEADLINE: Deadline = Deadline::new();
        let (ended, wait) = mpsc::channel();
        for request in 0..3 {
            let ended = ended.clone();
            DEADLINE.begin(SOON, move || ended.send(request).unwrap());
        }
        assert_eq!(wait.recv_timeout(Duration::from_secs(10)), Ok(0));
        assert_eq!(wait.recv_timeout(SOON * 3), Err(RecvTimeoutError::Timeout));
    }

    #[test]
    fn a_program_that_stays_is_not_ended() {
        static DEADLINE: Deadline = Deadline::new();
        let (ended, wait) = mpsc::channel::<()>();
        DEADLINE.begin(SOON, move || ended.send(()).unwrap());
        DEADLINE.call_off();
        // The thread went without running the end: its sender is gone.
        assert_eq!(
            wait.recv_timeout(Duration::from_secs(10)),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
