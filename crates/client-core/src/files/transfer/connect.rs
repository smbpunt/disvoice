//! Connections of the transfers: TCP and TLS pinned to the certificate of
//! the session, then HTTP/1.1, driven by a task of their own.

use std::sync::Arc;
use std::time::Duration;

use hyper::body::Body;
use hyper::client::conn::http1::{self, SendRequest};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;

use super::TransferError;
use crate::servers::FileAccess;
use crate::tls::client_config;

/// Delay to open the connection (TCP and TLS).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// An open connection, closed at once when dropped.
pub(super) struct Line<B> {
    pub(super) sender: SendRequest<B>,
    task: JoinHandle<()>,
}

impl<B> Drop for Line<B> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// New connection, pinned to the certificate of the session.
pub(super) async fn open<B>(access: &FileAccess) -> Result<Line<B>, TransferError>
where
    B: Body + Send + 'static,
    B::Data: Send,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    let (config, _) = client_config(Some(access.fingerprint)).map_err(TransferError::network)?;
    let host = access.address.host().to_owned();
    let name = ServerName::try_from(host.clone()).map_err(TransferError::network)?;
    let connecting = async {
        let tcp = crate::tcp::connect(&host, access.address.port()).await?;
        TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
    };
    let tls = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| TransferError::Network("connection timed out".to_owned()))?
        .map_err(TransferError::network)?;
    let (sender, connection) = http1::handshake(TokioIo::new(tls))
        .await
        .map_err(TransferError::network)?;
    let task = tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::debug!("file connection closed: {error}");
        }
    });
    Ok(Line { sender, task })
}
