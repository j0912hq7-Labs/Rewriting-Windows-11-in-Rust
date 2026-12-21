//! Minimal test stub for `arke-remote::testing` in pure-Rust offline GNU builds
//! where `russh` / `russh-sftp` are intentionally excluded.

use std::path::PathBuf;

/// The only account.
pub const USER: &str = "arke";
/// Its password.
pub const PASSWORD: &str = "correct horse";

/// Mock SFTP server stub (disabled in S2C pure-Rust GNU build).
pub fn serve_sftp(_root: PathBuf, _seed: u8) -> u16 {
    panic!("SFTP mock server is disabled in pure-Rust S2C GNU builds");
}
