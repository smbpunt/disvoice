//! What the sessions are told of the theme of the server: the announcement of
//! a change and the answer to a request, both read from the storage in the
//! turn of the announcements (`announcements`). Of two changes in a row, the
//! last one heard is the last one written, and an answer is never older than
//! the last announcement heard before it.

use disvoice_protocol::{ErrorCode, RequestId, ServerMessage, ThemeEvent, ThemeId, UserId};

use super::store::{ServerThemeReader, StoredTheme};
use crate::announcements::Announcements;
use crate::hub::{HubHandle, Scope};
use crate::net::{Context, internal};
use crate::storage::Database;

/// Where the theme is read, and who hears of it.
pub(super) struct Teller<'a> {
    database: &'a Database,
    hub: &'a HubHandle,
    turn: &'a Announcements,
}

impl<'a> Teller<'a> {
    /// The one of the server.
    pub(super) fn of(context: &'a Context) -> Self {
        Self {
            database: &context.database,
            hub: &context.hub,
            turn: &context.announcements,
        }
    }

    /// `server_theme_changed` to everyone, with the theme stored now. If it
    /// cannot be read again, `written`, the one just stored, is told rather
    /// than nothing.
    pub(super) async fn publish(&self, written: Option<ThemeId>) -> Result<(), ErrorCode> {
        let read = async {
            let stored = self.database.call(|db| db.server_theme_id()).await;
            let stored = stored.and_then(|read| read);
            Ok(stored.unwrap_or_else(|error| {
                tracing::warn!("theme of the server not read again: {error}");
                written
            }))
        };
        let send = async |theme| {
            let message = ServerMessage::Theme(ThemeEvent::ServerThemeChanged { theme });
            let sent = self.hub.broadcast(Scope::Everyone, message);
            sent.await.map_err(internal)
        };
        self.turn.in_turn(read, send).await
    }

    /// `server_theme` to `user_id`, in answer to `request_id`.
    pub(super) async fn answer(
        &self,
        user_id: UserId,
        request_id: RequestId,
    ) -> Result<(), ErrorCode> {
        let read = async {
            let read = self.database.call(|db| db.server_theme());
            read.await.map_err(internal)?.map_err(internal)
        };
        let send = async |stored: Option<StoredTheme>| {
            let theme = stored.map(StoredTheme::into_public);
            let answer = ServerMessage::Theme(ThemeEvent::ServerTheme { request_id, theme });
            let sent = self.hub.send_to(user_id, answer);
            sent.await.map_err(internal)
        };
        self.turn.in_turn(read, send).await
    }
}

#[cfg(test)]
mod tests;
