//! Mots de passe gardés (F130 à F133), côté gestionnaire : joints à
//! chaque connexion, suivis d'après les événements des connexions
//! (accepté, refusé, serveur devenu public, changé par ce client) et
//! enregistrés par une tâche d'écriture à part.

// Seule l'application graphique (feature `share`) garde les mots de passe.
#![cfg_attr(not(feature = "share"), allow(dead_code))]

use disvoice_protocol::{ErrorCode, ServerMessage, ServerPassword};

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::ServerManager;
use super::events::ServerId;
use super::link::LinkEvent;
use super::policy::{ConnectionStatus, StopReason};
use crate::address::ServerAddress;
use crate::passwords::{PasswordEvent, SavedPasswords, next_sent};

/// Ce qu'un événement d'une connexion dit de son mot de passe ; `sent` est
/// celui que la connexion envoie.
fn password_event<'a>(
    event: &'a LinkEvent,
    sent: Option<&'a ServerPassword>,
) -> Option<PasswordEvent<'a>> {
    match event {
        LinkEvent::Welcome { welcome, .. } => Some(PasswordEvent::Welcomed {
            access: welcome.server.access,
            sent,
        }),
        LinkEvent::Status(status) => matches!(
            status,
            ConnectionStatus::Stopped(StopReason::Refused(
                ErrorCode::WrongPassword | ErrorCode::PasswordRequired
            ))
        )
        .then_some(PasswordEvent::Refused),
        LinkEvent::Message(message) => {
            if let ServerMessage::ServerAccessChanged { access } = message {
                Some(PasswordEvent::AccessChanged(*access))
            } else {
                None
            }
        }
        LinkEvent::PasswordSet(password) => Some(PasswordEvent::Changed(password.as_ref())),
        LinkEvent::Voice(_) => None,
    }
}

/// Mots de passe gardés et tâche qui écrit leur fichier : chaque
/// changement lui envoie une image du fichier, la dernière gagne, et les
/// écritures se font dans l'ordre, hors des tâches Tokio. Ainsi, aucune
/// attente d'écriture n'interrompt la lecture des événements.
pub(super) struct PasswordStore {
    saved: SavedPasswords,
    images: watch::Sender<SavedPasswords>,
    writer: JoinHandle<()>,
}

impl PasswordStore {
    fn new(saved: SavedPasswords) -> Self {
        let (images, receiver) = watch::channel(saved.clone());
        Self {
            saved,
            images,
            writer: tokio::spawn(write_images(receiver)),
        }
    }

    fn get(&self, address: &ServerAddress) -> Option<&ServerPassword> {
        self.saved.get(address)
    }

    /// Applique l'événement ; s'il change le fichier, la tâche d'écriture
    /// en reçoit l'image.
    pub(super) fn apply(&mut self, address: &ServerAddress, event: PasswordEvent<'_>) {
        if self.saved.apply(address, event) {
            self.images.send_replace(self.saved.clone());
        }
    }

    /// Attend que la dernière image soit écrite.
    pub(super) async fn close(self) {
        drop(self.images);
        if let Err(error) = self.writer.await {
            tracing::warn!("écriture des mots de passe gardés : {error}");
        }
    }
}

/// Écrit chaque nouvelle image, jusqu'à la fermeture du canal (la dernière
/// image envoyée est écrite avant).
async fn write_images(mut images: watch::Receiver<SavedPasswords>) {
    while images.changed().await.is_ok() {
        let image = images.borrow_and_update().clone();
        let saved = match tokio::task::spawn_blocking(move || image.save()).await {
            Ok(result) => result.map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = saved {
            tracing::warn!("mots de passe gardés non enregistrés : {error}");
        }
    }
}

impl ServerManager {
    /// Garde les mots de passe acceptés dans ce fichier et les joint aux
    /// connexions (F130). Sans cet appel, aucun mot de passe n'est gardé.
    /// À appeler dans un runtime Tokio.
    pub(crate) fn keep_passwords(&mut self, passwords: SavedPasswords) {
        self.passwords = Some(PasswordStore::new(passwords));
    }

    /// Mot de passe gardé pour ce serveur.
    pub(super) fn kept_password(&self, address: &ServerAddress) -> Option<ServerPassword> {
        self.passwords.as_ref()?.get(address).cloned()
    }

    /// Suit le mot de passe d'un serveur d'après un événement de sa
    /// connexion : celui du fichier, et celui gardé en mémoire pour
    /// relancer la connexion. Sans attente : la lecture des événements
    /// peut être abandonnée à tout moment.
    pub(super) fn track_password(&mut self, server: ServerId, event: &LinkEvent) {
        let Some(entry) = self.servers.get_mut(&server) else {
            return;
        };
        let Some(change) = password_event(event, entry.request.password.as_ref()) else {
            return;
        };
        if let Some(store) = self.passwords.as_mut() {
            store.apply(&entry.address, change);
        }
        if let Some(sent) = next_sent(change) {
            entry.request.password = sent;
        }
    }
}

#[cfg(test)]
mod tests;
