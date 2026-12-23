//! Waiting for a client on a named pipe: for the service, and for Arke's own pipe
//! (`app/src/platform/windows/pipe.rs`).

use windows::Win32::Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::System::Pipes::{ConnectNamedPipe, DisconnectNamedPipe};

/// Waits until a client is on this instance of a pipe in synchronous mode. False when one came
/// and left before it was waited for.
///
/// Windows says so with `ERROR_NO_DATA`, and says it again each time until the instance is
/// disconnected. A server that only tries again never hears of anybody else.
pub fn wait_for_client(pipe: HANDLE) -> windows::core::Result<bool> {
    // SAFETY: synchronous mode needs no OVERLAPPED; a handle that is no pipe is refused.
    let Err(err) = (unsafe { ConnectNamedPipe(pipe, None) }) else {
        return Ok(true);
    };
    if err.code() == ERROR_PIPE_CONNECTED.to_hresult() {
        return Ok(true);
    }
    if err.code() != ERROR_NO_DATA.to_hresult() {
        return Err(err);
    }
    // SAFETY: as above.
    unsafe { DisconnectNamedPipe(pipe) }?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::time::{Duration, Instant};

    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_WAIT};
    use windows::core::PCWSTR;

    use super::*;
    use crate::sec::OwnedHandle;

    #[test]
    fn a_client_that_left_is_passed_over_and_the_next_one_is_heard() {
        // One that only looks, and one that asks for something and doesn't wait for the answer.
        for (n, says) in ["", "a word"].into_iter().enumerate() {
            let name = format!(r"\\.\pipe\arke-pipe-test.left{n}.{}", std::process::id());
            let wide = arke_core::wide(&name);
            // SAFETY: the name ends with a NUL and outlives the call; default security.
            let pipe = OwnedHandle(unsafe {
                CreateNamedPipeW(
                    PCWSTR(wide.as_ptr()),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_WAIT,
                    1,
                    64,
                    64,
                    0,
                    None,
                )
            });
            let client = || OpenOptions::new().read(true).write(true).open(&name);
            let mut gone = client().unwrap();
            gone.write_all(says.as_bytes()).unwrap();
            drop(gone);

            let (heard, answers) = flume::unbounded();
            std::thread::spawn(move || {
                let pipe = pipe;
                loop {
                    let answer = wait_for_client(pipe.0).map_err(|err| err.to_string());
                    let done = answer != Ok(false);
                    let _ = heard.send(answer);
                    if done {
                        return;
                    }
                }
            });
            let next = || answers.recv_timeout(Duration::from_secs(10)).unwrap();
            assert_eq!(next(), Ok(false), "{says:?}");
            // It gets in as soon as the server waits again.
            let deadline = Instant::now() + Duration::from_secs(10);
            let stays = loop {
                match client() {
                    Ok(stays) => break stays,
                    Err(err) => assert!(Instant::now() < deadline, "{says:?}: {err}"),
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!(next(), Ok(true), "{says:?}");
            drop(stays);
        }
    }

    #[test]
    fn a_handle_that_is_no_pipe_is_an_error() {
        assert!(wait_for_client(HANDLE::default()).is_err());
    }
}
