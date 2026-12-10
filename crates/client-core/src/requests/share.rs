//! Announced screen share (F117 to F124): signalling without media. The
//! share chain (the "screen" session) comes with T27.

use disvoice_protocol::{ClientMessage, ShareAudio, ShareSource, UserId};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Announces a share in its voice channel; `share_limit_reached` if
    /// the channel already carries 3, `forbidden` if its right does not allow it.
    pub async fn start_share(
        &mut self,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::StartShare { source, audio })
            .await
    }

    /// Stops one's own share, or another's for an admin.
    pub async fn stop_share(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::StopShare { user_id }).await
    }

    /// Watches this share, in place of the one that was watched.
    pub async fn watch_share(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::WatchShare { user_id }).await
    }

    /// Stops watching any share.
    pub async fn unwatch_share(&mut self) -> Result<(), ConnectionError> {
        self.request(ClientMessage::UnwatchShare).await
    }
}
