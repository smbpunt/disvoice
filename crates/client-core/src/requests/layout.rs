//! Requêtes de gestion des catégories et canaux (F13, F26, F53, F73),
//! réservées aux admins. Le serveur diffuse ensuite `layout_changed` à
//! chacun, avec les canaux qu'il voit.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryName, ChannelAudience, ChannelId, ChannelName, ChannelType,
    ClientMessage, HistoryMode, Position, SharePolicy,
};

use crate::connection::{Connection, ConnectionError};

impl Connection {
    /// Crée une catégorie en dernière position.
    pub async fn create_category(&mut self, name: CategoryName) -> Result<(), ConnectionError> {
        self.request(ClientMessage::CreateCategory { name }).await
    }

    /// Renomme une catégorie.
    pub async fn rename_category(
        &mut self,
        category_id: CategoryId,
        name: CategoryName,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RenameCategory { category_id, name })
            .await
    }

    /// Déplace une catégorie ; les autres se décalent.
    pub async fn move_category(
        &mut self,
        category_id: CategoryId,
        position: Position,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MoveCategory {
            category_id,
            position,
        })
        .await
    }

    /// Supprime une catégorie ; ses canaux passent hors catégorie.
    pub async fn delete_category(
        &mut self,
        category_id: CategoryId,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteCategory { category_id })
            .await
    }

    /// Crée un canal vocal ou texte (F11) en dernière position de sa catégorie.
    pub async fn create_channel(
        &mut self,
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::CreateChannel {
            category_id,
            name,
            channel_type,
        })
        .await
    }

    /// Renomme un canal.
    pub async fn rename_channel(
        &mut self,
        channel_id: ChannelId,
        name: ChannelName,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::RenameChannel { channel_id, name })
            .await
    }

    /// Déplace un canal, éventuellement vers une autre catégorie.
    pub async fn move_channel(
        &mut self,
        channel_id: ChannelId,
        category_id: Option<CategoryId>,
        position: Position,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::MoveChannel {
            channel_id,
            category_id,
            position,
        })
        .await
    }

    /// Supprime un canal et son historique.
    pub async fn delete_channel(&mut self, channel_id: ChannelId) -> Result<(), ConnectionError> {
        self.request(ClientMessage::DeleteChannel { channel_id })
            .await
    }

    /// Règle le débit d'un canal vocal (F26).
    pub async fn set_channel_bitrate(
        &mut self,
        channel_id: ChannelId,
        bitrate: Bitrate,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelBitrate {
            channel_id,
            bitrate,
        })
        .await
    }

    /// Règle l'historique d'un canal : complet ou depuis l'arrivée (F53).
    pub async fn set_channel_history(
        &mut self,
        channel_id: ChannelId,
        history: HistoryMode,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelHistory {
            channel_id,
            history,
        })
        .await
    }

    /// Règle le droit de partager son écran d'un canal vocal (F119).
    pub async fn set_channel_share(
        &mut self,
        channel_id: ChannelId,
        share: SharePolicy,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelShare { channel_id, share })
            .await
    }

    /// Réserve un canal aux admins ou le rend à tous (F73).
    pub async fn set_channel_audience(
        &mut self,
        channel_id: ChannelId,
        audience: ChannelAudience,
    ) -> Result<(), ConnectionError> {
        self.request(ClientMessage::SetChannelAudience {
            channel_id,
            audience,
        })
        .await
    }
}
