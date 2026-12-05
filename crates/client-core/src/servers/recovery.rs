//! Relance d'une connexion arrêtée, à la demande de l'utilisateur : après
//! une expulsion, avec un nouveau mot de passe, ou après avoir accepté le
//! nouveau certificat d'un serveur (alerte d'empreinte, comme SSH) ;
//! épinglage du certificat à la première connexion.

use disvoice_protocol::ServerPassword;

use super::events::{RequestError, ServerId};
use super::link;
use super::policy::ConnectionStatus;
use super::{ServerManager, StopReason};
use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;

impl ServerManager {
    /// Relance la connexion arrêtée d'un serveur (expulsion, session
    /// remplacée…), avec ce qui avait été saisi.
    pub async fn reconnect(&mut self, id: ServerId) -> Result<(), RequestError> {
        self.restart(id, None).await
    }

    /// Relance la connexion avec un autre mot de passe (le serveur avait
    /// répondu `wrong_password`). Le mot de passe reste en mémoire, et il
    /// est gardé dès que le serveur l'accepte (F131).
    pub async fn reconnect_with_password(
        &mut self,
        id: ServerId,
        password: ServerPassword,
    ) -> Result<(), RequestError> {
        self.restart(id, Some(password)).await
    }

    /// Fait confiance au nouveau certificat d'un serveur arrêté pour
    /// `CertificateChanged` : l'empreinte présentée remplace l'ancienne
    /// (enregistrée), puis la connexion repart. Refusé si le serveur n'est
    /// pas arrêté pour cette empreinte précise, pour qu'un clic tardif ne
    /// valide pas un autre certificat.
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

    /// Remplace la connexion arrêtée d'un serveur par une nouvelle, avec la
    /// requête et l'empreinte épinglée actuelles. Seule une connexion
    /// arrêtée se relance : sa tâche est finie et n'émettra plus rien.
    /// `password` remplace le mot de passe gardé en mémoire.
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

    /// Épingle le certificat d'un serveur à sa première connexion.
    pub(super) async fn pin(&mut self, address: &ServerAddress, fingerprint: Fingerprint) {
        if self.known.pinned(address).is_some() {
            return;
        }
        self.known.trust(address, fingerprint);
        self.save_known(address).await;
    }

    /// Enregistre les empreintes épinglées, hors de la tâche asynchrone.
    pub(super) async fn save_known(&self, address: &ServerAddress) {
        let snapshot = self.known.clone();
        match tokio::task::spawn_blocking(move || snapshot.save()).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::warn!("empreinte de {address} non enregistrée : {error}"),
            Err(error) => tracing::warn!("empreinte de {address} non enregistrée : {error}"),
        }
    }
}
