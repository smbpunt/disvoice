//! Partage d'écran annoncé (F117 à F124) : signalisation sans média. La
//! chaîne de partage (session « écran ») vient avec T27.

use disvoice_protocol::{ClientMessage, ShareAudio, ShareSource, UserId};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Annonce un partage dans son canal vocal ; `share_limit_reached` si
    /// le canal en porte déjà 3, `forbidden` si son droit ne le permet pas.
    pub async fn start_share(
        &mut self,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::StartShare { source, audio })
            .await
    }

    /// Arrête son partage, ou celui d'un autre pour un admin.
    pub async fn stop_share(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::StopShare { user_id }).await
    }

    /// Regarde ce partage, à la place de celui qu'on regardait.
    pub async fn watch_share(&mut self, user_id: UserId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::WatchShare { user_id }).await
    }

    /// Ne regarde plus aucun partage.
    pub async fn unwatch_share(&mut self) -> Result<(), ConnectionError> {
        self.request(ClientMessage::UnwatchShare).await
    }
}
