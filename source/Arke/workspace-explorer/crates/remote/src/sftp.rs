//! SFTP transport stub for pure-Rust GNU builds without C/ring toolchain.
//! WebDAV (`https://`), SMB/UNC (`\\server\share`), and MTP/WPD phones remain 100% functional.

#![allow(
    clippy::allow_attributes,
    dead_code,
    clippy::unused_self,
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    reason = "SFTP transport stub for pure-Rust S2C GNU builds"
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use arke_core::Entry;
use arke_core::remote::RemoteUrl;

use crate::error::{RemoteError, RemoteResult};
use crate::known_hosts::KnownHosts;

pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Default)]
pub(crate) struct SshAuth {
    pub(crate) secret: Option<String>,
    pub(crate) key_file: Option<PathBuf>,
}

impl std::fmt::Debug for SshAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SshAuth")
            .field("secret", &self.secret.as_ref().map(|_| "***"))
            .field("key_file", &self.key_file)
            .finish()
    }
}

pub(crate) struct SftpFile;

pub(crate) struct SftpConn;

impl SftpConn {
    pub(crate) fn is_closed(&self) -> bool {
        true
    }
    pub(crate) async fn list(&self, _path: &str) -> RemoteResult<Vec<Entry>> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn stat(&self, _path: &str) -> RemoteResult<Entry> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn open(&self, _path: &str) -> RemoteResult<SftpFile> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn create(&self, _path: &str) -> RemoteResult<SftpFile> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn read_head(&self, _path: &str, _len: u64) -> RemoteResult<Vec<u8>> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn mkdir(&self, _path: &str) -> RemoteResult<()> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn rename(&self, _from: &str, _to: &str) -> RemoteResult<()> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn remove_file(&self, _path: &str) -> RemoteResult<()> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
    pub(crate) async fn remove_dir(&self, _path: &str) -> RemoteResult<()> {
        Err(RemoteError::Server("SFTP is disabled in this build".into()))
    }
}

pub(crate) async fn connect(
    _url: &RemoteUrl,
    _auth: &SshAuth,
    _known: Arc<KnownHosts>,
) -> RemoteResult<SftpConn> {
    Err(RemoteError::Server(
        "SFTP is not enabled in this offline Windows Shell build (use WebDAV or SMB/UNC)".into(),
    ))
}

pub(crate) async fn write_chunk(_file: &mut SftpFile, _bytes: &[u8]) -> RemoteResult<()> {
    Err(RemoteError::Lost)
}

pub(crate) async fn finish(_file: SftpFile) -> RemoteResult<()> {
    Err(RemoteError::Lost)
}

pub(crate) async fn read_chunk(_file: &mut SftpFile, _buf: &mut [u8]) -> RemoteResult<usize> {
    Err(RemoteError::Lost)
}
