//! SFTP is not part of this build: upstream's SSH library needs `ring`, whose C and assembly
//! sources the pure-Rust GNU build has no compiler for. The hub's SFTP calls stay as upstream
//! wrote them; here connecting always fails with [`RemoteError::NoSftp`], so a connection or an
//! open file can't exist and their types have no value. Network shares, WebDAV, FTP and phones
//! don't go through this file.

use std::future::{Ready, ready};
use std::path::PathBuf;
use std::sync::Arc;

use arke_core::Entry;
use arke_core::remote::RemoteUrl;

use crate::error::{RemoteError, RemoteResult};
use crate::known_hosts::KnownHosts;

/// How to sign in.
#[derive(Clone, Default)]
pub(crate) struct SshAuth {
    /// Password, or the key file's passphrase when `key_file` is set.
    pub(crate) secret: Option<String>,
    /// Private key in OpenSSH or PEM format.
    pub(crate) key_file: Option<PathBuf>,
}

// The secret never appears in logs.
impl std::fmt::Debug for SshAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshAuth")
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .field("key_file", &self.key_file)
            .finish()
    }
}

/// An open SFTP session: none is ever opened.
pub(crate) enum SftpConn {}

/// A file open on the server: none is ever opened.
pub(crate) enum SftpFile {}

/// Always refused, before anything goes over the network.
pub(crate) fn connect(
    _url: &RemoteUrl,
    _auth: &SshAuth,
    _known: Arc<KnownHosts>,
) -> Ready<RemoteResult<SftpConn>> {
    ready(Err(RemoteError::NoSftp))
}

impl SftpConn {
    pub(crate) const fn is_closed(&self) -> bool {
        match *self {}
    }

    pub(crate) const fn list(&self, _path: &str) -> Ready<RemoteResult<Vec<Entry>>> {
        match *self {}
    }

    pub(crate) const fn stat(&self, _path: &str) -> Ready<RemoteResult<Entry>> {
        match *self {}
    }

    pub(crate) const fn open(&self, _path: &str) -> Ready<RemoteResult<SftpFile>> {
        match *self {}
    }

    pub(crate) const fn create(&self, _path: &str) -> Ready<RemoteResult<SftpFile>> {
        match *self {}
    }

    pub(crate) const fn read_head(&self, _path: &str, _len: u64) -> Ready<RemoteResult<Vec<u8>>> {
        match *self {}
    }

    pub(crate) const fn mkdir(&self, _path: &str) -> Ready<RemoteResult<()>> {
        match *self {}
    }

    pub(crate) const fn rename(&self, _from: &str, _to: &str) -> Ready<RemoteResult<()>> {
        match *self {}
    }

    pub(crate) const fn remove_file(&self, _path: &str) -> Ready<RemoteResult<()>> {
        match *self {}
    }

    pub(crate) const fn remove_dir(&self, _path: &str) -> Ready<RemoteResult<()>> {
        match *self {}
    }
}

pub(crate) const fn read_chunk(file: &mut SftpFile, _buf: &mut [u8]) -> Ready<RemoteResult<usize>> {
    match *file {}
}

pub(crate) const fn write_chunk(file: &mut SftpFile, _bytes: &[u8]) -> Ready<RemoteResult<()>> {
    match *file {}
}

pub(crate) const fn finish(file: SftpFile) -> Ready<RemoteResult<()>> {
    match file {}
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The refusal says what to use instead, offers no button that can't help, and tells nobody
    /// the password.
    #[test]
    fn sftp_is_refused_with_a_way_out() {
        let url = RemoteUrl::from_path(Path::new("sftp://u@127.0.0.1:1/")).unwrap();
        let auth = SshAuth {
            secret: Some("hunter2".into()),
            key_file: None,
        };
        let known = Arc::new(KnownHosts::new(None));
        let Err(err) = connect(&url, &auth, known).into_inner();
        assert_eq!(err.fail_kind(), arke_core::net::FailKind::Other);
        let text = err.to_string();
        assert!(
            ["SFTP", "WebDAV", "FTP"]
                .iter()
                .all(|word| text.contains(word)),
            "{text}"
        );
        assert!(!format!("{auth:?}").contains("hunter2"));
    }
}
