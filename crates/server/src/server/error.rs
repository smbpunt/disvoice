//! Startup error.

use crate::auth::password::PasswordError;
use crate::net::tls::TlsError;
use crate::provisioning::ProvisioningError;
use crate::random::RandomError;
use crate::storage::StoreError;

/// Startup error.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// Data folder or network listening.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// TLS certificate.
    #[error(transparent)]
    Tls(#[from] TlsError),
    /// Database.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Random generator.
    #[error(transparent)]
    Random(#[from] RandomError),
    /// Password hashing.
    #[error("{0}")]
    Password(String),
    /// Configuration refused (invalid file, old format on an empty
    /// database…), with the reason.
    #[error("{0}")]
    Config(String),
    /// Preparation task interrupted.
    #[error("preparation interrupted: {0}")]
    Join(#[from] tokio::task::JoinError),
}

impl From<PasswordError> for StartError {
    fn from(error: PasswordError) -> Self {
        StartError::Password(error.to_string())
    }
}

impl From<ProvisioningError> for StartError {
    fn from(error: ProvisioningError) -> Self {
        StartError::Config(error.to_string())
    }
}
