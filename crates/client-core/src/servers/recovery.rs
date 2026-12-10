//! Restart of a stopped connection, at the user's request: after
//! a kick, with a new password, or after accepting the
//! server's new certificate (fingerprint alert, like SSH);
//! pinning of the certificate at the first connection.

use disvoice_protocol::ServerPassword;

use super::events::{RequestError, ServerId};
use super::link;
use super::policy::ConnectionStatus;
use super::{ServerManager, StopReason};
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;

impl ServerManager {
    /// Restarts a server's stopped connection (kick, replaced
    /// session...), with what had been typed.
    pub async fn reconnect(&mut self, id: ServerId) -> Result<(), RequestError> {
        self.restart(id, None).await
    }

    /// Restarts the connection with another password (the server had
    /// answered `wrong_password`). The password stays in memory, and it
    /// is kept as soon as the server accepts it (F131).
    pub async fn reconnect_with_password(
        &mut self,
        id: ServerId,
        password: ServerPassword,
    ) -> Result<(), RequestError> {
        self.restart(id, Some(password)).await
    }

    /// Trusts the new certificate of a server stopped for
    /// `CertificateChanged`: the presented fingerprint replaces the old one
    /// (saved), then the connection restarts. Refused if the server is
    /// not stopped for this precise fingerprint, so that a late click does not
    /// validate another certificate.
    pub async fn trust_certificate(
        &mut self,
        id: ServerId,
        presented: Fingerprint,
    ) -> Result<(), RequestError> {
        let entry = self.servers.get(&id).ok_or(RequestError::UnknownServer)?;
        let expected_stop = matches!(
            &entry.status,
            ConnectionStatus::Stopped(StopReason::CertificateChanged { presented: shown, .. })
                if *shown == presented
        );
        if !expected_stop {
            return Err(RequestError::StillRunning);
        }
        let address = entry.address.clone();
        self.known.trust(&address, presented);
        self.save_known(&address).await;
        self.restart(id, None).await
    }

    /// Replaces a server's stopped connection with a new one, with the
    /// current request and pinned fingerprint. Only a stopped connection
    /// can be restarted: its task is finished and will emit nothing more.
    /// `password` replaces the password kept in memory.
    async fn restart(
        &mut self,
        id: ServerId,
        password: Option<ServerPassword>,
    ) -> Result<(), RequestError> {
        let entry = self
            .servers
            .get_mut(&id)
            .ok_or(RequestError::UnknownServer)?;
        if !matches!(entry.status, ConnectionStatus::Stopped(_)) {
            return Err(RequestError::StillRunning);
        }
        if let Some(password) = password {
            entry.request.password = Some(password);
        }
        let pinned = self.known.pinned(&entry.address).or(entry.invite_pin);
        let fresh = link::spawn(id, entry.request.clone(), pinned, self.shared.clone());
        let previous = std::mem::replace(&mut entry.link, fresh);
        entry.status = ConnectionStatus::Connecting;
        previous.stop().await;
        self.voice.lost(id);
        self.publish_active();
        Ok(())
    }

    /// Pins a server's certificate at its first connection.
    pub(super) async fn pin(&mut self, address: &ServerAddress, fingerprint: Fingerprint) {
        if self.known.pinned(address).is_some() {
            return;
        }
        self.known.trust(address, fingerprint);
        self.save_known(address).await;
    }

    /// Saves the pinned fingerprints, outside the async task.
    pub(super) async fn save_known(&self, address: &ServerAddress) {
        let snapshot = self.known.clone();
        match tokio::task::spawn_blocking(move || snapshot.save()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("fingerprint of {address} not saved: {error}"),
            Err(error) => tracing::warn!("fingerprint of {address} not saved: {error}"),
        }
    }
}
