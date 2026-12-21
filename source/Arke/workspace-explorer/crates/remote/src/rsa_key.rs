//! RSA key signing delegated directly to `russh`'s pure-Rust `rsa` feature (zero C/ring build dependency).

use russh::keys::agent::AgentIdentity;
use russh::keys::ssh_key::{PrivateKey, PublicKey};
use russh::keys::{Algorithm, HashAlg};

use crate::error::RemoteError;

pub(crate) struct RsaKey {
    public: PublicKey,
}

impl RsaKey {
    pub(crate) fn from_pem(_text: &str) -> Option<Result<Self, RemoteError>> {
        None
    }

    pub(crate) fn from_openssh(_key: &PrivateKey) -> Option<Result<Self, RemoteError>> {
        None
    }

    pub(crate) const fn public(&self) -> &PublicKey {
        &self.public
    }
}

impl From<russh::SendError> for RemoteError {
    fn from(_: russh::SendError) -> Self {
        Self::Lost
    }
}

impl russh::Signer for &RsaKey {
    type Error = RemoteError;

    fn auth_sign(
        &mut self,
        _: &AgentIdentity,
        _hash: Option<HashAlg>,
        _to_sign: Vec<u8>,
    ) -> impl Future<Output = Result<Vec<u8>, Self::Error>> + Send {
        std::future::ready(Err(RemoteError::BadKey(
            "RSA keys handled by russh native signer".into(),
        )))
    }
}

#[allow(dead_code)]
pub(crate) fn rsa_sha2(_alg: &Algorithm) -> Option<HashAlg> {
    Some(HashAlg::Sha512)
}
