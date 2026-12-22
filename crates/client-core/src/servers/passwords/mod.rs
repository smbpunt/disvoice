//! Kept passwords (F130 to F133), manager side: attached to
//! each connection, tracked from the connections' events
//! (accepted, refused, server became public, changed by this client) and
//! saved by a separate writer task.

// Only the graphical application (`share` feature) keeps the passwords.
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

/// What a connection event says about its password; `sent` is
/// the one the connection sends.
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
            if let ServerMessage::ServerAccessChanged { access } = &**message {
                Some(PasswordEvent::AccessChanged(*access))
            } else {
                None
            }
        }
        LinkEvent::PasswordSet(password) => Some(PasswordEvent::Changed(password.as_ref())),
        LinkEvent::Voice(_) | LinkEvent::Settled(_) => None,
    }
}

/// Kept passwords and the task that writes their file: each
/// change sends it an image of the file, the last one wins, and the
/// writes happen in order, outside Tokio tasks. So no
/// write wait interrupts the reading of events.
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

    /// Applies the event; if it changes the file, the writer task
    /// receives its image.
    pub(super) fn apply(&mut self, address: &ServerAddress, event: PasswordEvent<'_>) {
        if self.saved.apply(address, event) {
            self.images.send_replace(self.saved.clone());
        }
    }

    /// Waits for the last image to be written.
    pub(super) async fn close(self) {
        drop(self.images);
        if let Err(error) = self.writer.await {
            tracing::warn!("writing kept passwords: {error}");
        }
    }
}

/// Writes each new image, until the channel closes (the last
/// image sent is written first).
async fn write_images(mut images: watch::Receiver<SavedPasswords>) {
    while images.changed().await.is_ok() {
        let image = images.borrow_and_update().clone();
        let saved = match tokio::task::spawn_blocking(move || image.save()).await {
            Ok(result) => result.map_err(|error| error.to_string()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = saved {
            tracing::warn!("kept passwords not saved: {error}");
        }
    }
}

impl ServerManager {
    /// Keeps the accepted passwords in this file and attaches them to
    /// connections (F130). Without this call, no password is kept.
    /// To call within a Tokio runtime.
    pub(crate) fn keep_passwords(&mut self, passwords: SavedPasswords) {
        self.passwords = Some(PasswordStore::new(passwords));
    }

    /// Password kept for this server.
    pub(super) fn kept_password(&self, address: &ServerAddress) -> Option<ServerPassword> {
        self.passwords.as_ref()?.get(address).cloned()
    }

    /// Tracks a server's password from an event of its
    /// connection: the one in the file, and the one kept in memory to
    /// restart the connection. Without waiting: reading events
    /// can be abandoned at any moment.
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
