//! Réponses (F211 à F215) : message visé par une réponse, et ce qu'une
//! réponse non lue compte pour son lecteur.
//!
//! Ce que chaque lecteur voit du message cité est décidé par
//! `rights::quote_for` ; le stockage rend le message cité tel qu'il est
//! (`available`, ou `unavailable` s'il est supprimé), et chaque envoi à un
//! lecteur passe par `rights::message_for`.

use disvoice_protocol::{ChannelId, MessageId};

use super::store::{ChannelLookup, ChatError, MessageReader, require_readable};
use crate::rights::Viewer;

/// Vérifie que `viewer` peut répondre au message `target` depuis `channel` :
/// il doit exister, être dans ce canal et lisible par l'auteur de la
/// réponse (F55, F74). Sinon `NotFound` (autre canal, supprimé, sous son
/// plancher). Répondre à son propre message est permis.
pub(crate) fn require_target<S>(
    store: &S,
    viewer: Viewer,
    channel: ChannelId,
    target: MessageId,
) -> Result<(), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let quoted = require_readable(store, viewer, target)?;
    if quoted.channel_id == channel {
        Ok(())
    } else {
        Err(ChatError::NotFound)
    }
}

/// Ce qu'un message non lu compte pour son lecteur, en plus de `count`
/// (F152, F215) : un seul compteur, dans cet ordre de priorité.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notice {
    /// Il mentionne le lecteur par `@pseudo`.
    Mention,
    /// Il porte `@tous`.
    Everyone,
    /// Il répond à un message existant du lecteur, sans le mentionner.
    Reply,
    /// Rien de plus qu'un non-lu.
    Nothing,
}

/// Compteur d'un message non lu pour `reader`. `quoted_author` : auteur du
/// message cité s'il existe encore (`None` : pas une réponse, ou message
/// cité supprimé, qui ne prévient plus personne). SQLite applique la même
/// règle dans sa requête de comptage ; les deux stockages passent les
/// mêmes scénarios.
#[cfg(test)]
pub(crate) fn notice(
    mentions: &disvoice_protocol::MentionSet,
    reader: disvoice_protocol::UserId,
    quoted_author: Option<disvoice_protocol::UserId>,
) -> Notice {
    use disvoice_protocol::MentionSet;
    match mentions {
        MentionSet::Everyone => Notice::Everyone,
        MentionSet::Users { users } if users.contains(reader) => Notice::Mention,
        MentionSet::Users { .. } if quoted_author == Some(reader) => Notice::Reply,
        MentionSet::Users { .. } => Notice::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{MentionSet, MentionedUsers, UserId};

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// F215 : une réponse compte une seule fois, après les mentions ; pas
    /// une fois le message cité supprimé, ni pour un autre que son auteur.
    #[test]
    fn a_reply_counts_once_and_after_mentions() {
        let (me, other) = (user(1), user(2));
        let none = MentionSet::none();
        let me_named = MentionSet::Users {
            users: MentionedUsers::new(vec![me]).unwrap(),
        };
        assert_eq!(notice(&none, me, Some(me)), Notice::Reply);
        assert_eq!(notice(&me_named, me, Some(me)), Notice::Mention);
        assert_eq!(
            notice(&MentionSet::Everyone, me, Some(me)),
            Notice::Everyone
        );
        assert_eq!(notice(&none, me, Some(other)), Notice::Nothing);
        assert_eq!(notice(&none, me, None), Notice::Nothing);
    }
}
