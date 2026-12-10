//! Réponses à mes messages parmi les non-lus d'un canal (F215), comptées à
//! part des mentions comme le fait le serveur (`UnreadCount.replies`) : un
//! message qui me mentionne, par `@pseudo` ou `@tous`, est une mention et
//! jamais aussi une réponse. Que ces réponses me préviennent ou non (F216)
//! est décidé par le modèle, qui lit ces compteurs.
//!
//! Ligne du message cité (F212, F213) : elle suit une modification de ce
//! message, et dit « Message supprimé » une fois qu'il l'est.

use std::collections::BTreeMap;

use disvoice_protocol::{ChatMessage, MessageId, Reply, UserId};

/// Message cité, s'il est à moi, par ce message d'un autre que je peux
/// lire en entier ; `None` sinon. Une réponse à soi-même ne me prévient
/// pas (F215), un message cité illisible ou supprimé non plus.
pub(crate) fn cited_mine(message: &ChatMessage, me: UserId) -> Option<MessageId> {
    match &message.reply {
        Some(Reply::Available {
            message_id,
            author_id,
            ..
        }) if *author_id == me && message.author_id != me => Some(*message_id),
        Some(Reply::Available { .. } | Reply::Unavailable) | None => None,
    }
}

/// Le message `cited` a été modifié : la ligne de `message`, s'il le cite,
/// suit son nouveau texte et le pseudo courant de son auteur (F212).
pub(crate) fn quote_edited(message: &mut ChatMessage, cited: &ChatMessage) {
    if let Some(Reply::Available {
        message_id,
        author_nickname,
        body,
        ..
    }) = &mut message.reply
        && *message_id == cited.id
    {
        body.clone_from(&cited.body);
        author_nickname.clone_from(&cited.author_nickname);
    }
}

/// Le message `cited` a été supprimé : la ligne de `message`, s'il le cite,
/// dit « Message supprimé » (F213), comme le serveur au rechargement.
pub(crate) fn quote_deleted(message: &mut ChatMessage, cited: MessageId) {
    if matches!(
        &message.reply,
        Some(Reply::Available { message_id, .. }) if *message_id == cited
    ) {
        message.reply = Some(Reply::Unavailable);
    }
}

/// Non-lus qui répondent à un de mes messages sans me mentionner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct UnreadReplies {
    /// Annoncés par `welcome`, antérieurs à la session.
    before_session: u64,
    /// Reçus pendant la session, avec le message qu'ils citent : une
    /// réponse à un message supprimé ne prévient plus (F215).
    ids: BTreeMap<MessageId, MessageId>,
    /// Le plus récent d'entre eux, gardé en entier : reçu fil détaché, il
    /// n'est pas dans la fenêtre (F170).
    last: Option<ChatMessage>,
}

impl UnreadReplies {
    /// Réponses non lues annoncées par `welcome`.
    pub(crate) fn before_session(count: u64) -> Self {
        Self {
            before_session: count,
            ..Self::default()
        }
    }

    /// Nombre de réponses non lues.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn count(&self) -> u64 {
        self.before_session + self.ids.len() as u64
    }

    /// Plus récente réponse non lue reçue pendant la session, et le
    /// message entier s'il est gardé.
    #[cfg(any(feature = "share", test))]
    pub(crate) fn last(&self) -> Option<(MessageId, Option<&ChatMessage>)> {
        let last = *self.ids.keys().next_back()?;
        let kept = self.last.as_ref().filter(|message| message.id == last);
        Some((last, kept))
    }

    /// Range un non-lu d'un autre (nouveau ou modifié) : réponse à un de
    /// mes messages s'il ne me mentionne pas déjà (`mentioned`), rien
    /// sinon.
    pub(crate) fn arrived(&mut self, message: &ChatMessage, me: UserId, mentioned: bool) {
        self.ids.remove(&message.id);
        let Some(cited) = cited_mine(message, me).filter(|_| !mentioned) else {
            return;
        };
        self.ids.insert(message.id, cited);
        if self.last.as_ref().is_none_or(|last| last.id <= message.id) {
            self.last = Some(message.clone());
        }
    }

    /// Message supprimé : retiré s'il était une réponse, et les réponses
    /// qui le citaient ne comptent plus.
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.ids.retain(|reply, cited| *reply != id && *cited != id);
        let ids = &self.ids;
        if self
            .last
            .as_ref()
            .is_some_and(|last| !ids.contains_key(&last.id))
        {
            self.last = None;
        }
    }

    /// Lu jusqu'à `up_to`, réponses d'avant la session comprises.
    pub(crate) fn mark_read(&mut self, up_to: MessageId) {
        self.before_session = 0;
        self.ids.retain(|id, _| *id > up_to);
        if self.last.as_ref().is_some_and(|last| last.id <= up_to) {
            self.last = None;
        }
    }
}

#[cfg(test)]
mod tests;
