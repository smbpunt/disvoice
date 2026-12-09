//! Types du chat ajoutés par la version 5 : réponses, réactions, épingles,
//! historique ancré et recherche (F206 à F224).

use serde::{Deserialize, Serialize};

use crate::types::emoji::Emoji;
use crate::types::ids::{ChannelId, MessageId, UserId};
use crate::types::text::{MessageBody, Nickname};

/// Message cité par une réponse, tel que le voit son destinataire (F211 à
/// F213). En JSON : `{"state":"available",…}` ou `{"state":"unavailable"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Reply {
    /// Le destinataire peut lire le message cité.
    Available {
        /// Message cité.
        message_id: MessageId,
        /// Son auteur.
        author_id: UserId,
        /// Pseudo courant de son auteur.
        author_nickname: Nickname,
        /// Son texte entier : le client en tire l'extrait.
        body: MessageBody,
    },
    /// Message cité supprimé, ou illisible pour le destinataire (F55).
    Unavailable,
}

/// Le message est-il épinglé (F219) ? En JSON : `"pinned"` ou `"unpinned"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinState {
    /// Épinglé par un admin.
    Pinned,
    /// Pas épinglé ; valeur par défaut.
    #[default]
    Unpinned,
}

/// Le demandeur a-t-il mis cet emoji (F206) ? En JSON : `"reacted"` ou
/// `"none"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnReaction {
    /// Le demandeur a réagi avec cet emoji.
    Reacted,
    /// Il ne l'a pas mis.
    None,
}

/// Réaction ajoutée ou retirée. En JSON : `"added"` ou `"removed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionChange {
    /// Ajoutée.
    Added,
    /// Retirée.
    Removed,
}

/// Nombre de personnes sous un emoji. 0 ne se voit que dans
/// `reaction_changed` (la pastille disparaît) et dans `reactors.total`.
/// En JSON : un entier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReactionCount(pub u32);

/// Réactions d'un emoji sous un message, vues par le demandeur : n'existe
/// que dans `history` (F206).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageReaction {
    /// Message.
    pub message_id: MessageId,
    /// Emoji.
    pub emoji: Emoji,
    /// Nombre de personnes, au moins 1.
    pub count: ReactionCount,
    /// Le demandeur l'a-t-il mis ?
    pub own: OwnReaction,
}

/// Personne qui a réagi (F208).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reactor {
    /// Utilisateur.
    pub user_id: UserId,
    /// Son pseudo courant.
    pub nickname: Nickname,
}

/// Où commence une page d'historique (F32, F214).
///
/// En JSON : `{"kind":"latest"}`, `{"kind":"before","message_id":7}`,
/// `{"kind":"after","message_id":7}` ou `{"kind":"around","message_id":7}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HistoryAnchor {
    /// Les messages les plus récents.
    Latest,
    /// Ceux qui précèdent immédiatement ce message, qui peut ne plus
    /// exister : ce n'est qu'une borne.
    Before {
        /// Borne.
        message_id: MessageId,
    },
    /// Ceux qui suivent immédiatement ce message, qui peut ne plus
    /// exister : ce n'est qu'une borne.
    After {
        /// Borne.
        message_id: MessageId,
    },
    /// Ce message, les 25 d'avant et les 24 d'après au plus ; il doit
    /// exister et être lisible.
    Around {
        /// Message visé.
        message_id: MessageId,
    },
}

impl HistoryAnchor {
    /// Page qui précède `before`, ou les plus récents sans borne : la
    /// pagination vers le haut, seule forme du protocole 4.
    pub fn older_than(before: Option<MessageId>) -> Self {
        match before {
            Some(message_id) => Self::Before { message_id },
            None => Self::Latest,
        }
    }
}

/// Où chercher (F220). En JSON : `{"kind":"channel","channel_id":2}` ou
/// `{"kind":"server"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SearchScope {
    /// Un seul canal.
    Channel {
        /// Canal.
        channel_id: ChannelId,
    },
    /// Tout ce que la session peut lire sur le serveur.
    Server,
}
