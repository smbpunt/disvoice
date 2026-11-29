//! Messages connus et non-lus d'un canal (F32, F33, F35), en logique pure.

use std::collections::{BTreeMap, BTreeSet};

use disvoice_protocol::{ChatMessage, HistoryState, MessageId, UserId};

/// Chat d'un canal tel que le client le connaît.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelChat {
    /// Messages chargés, par identifiant croissant.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// Non-lus annoncés par `welcome`, antérieurs à la session.
    unread_before_session: u64,
    /// Parmi eux, ceux qui mentionnent l'utilisateur (F115).
    mentions_before_session: u64,
    /// Messages d'autres reçus pendant la session et pas encore lus.
    unread_ids: BTreeSet<MessageId>,
    /// Parmi eux, ceux qui mentionnent l'utilisateur.
    mention_ids: BTreeSet<MessageId>,
    /// Le début du canal a été atteint en remontant l'historique.
    complete: bool,
}

impl ChannelChat {
    /// Chat dont `welcome` annonce `unread` non-lus, dont `mentions` qui
    /// mentionnent l'utilisateur.
    pub(crate) fn with_unread(unread: u64, mentions: u64) -> Self {
        Self {
            unread_before_session: unread,
            mentions_before_session: mentions,
            ..Self::default()
        }
    }

    /// Messages chargés, du plus ancien au plus récent.
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.messages.values()
    }

    /// Nombre de non-lus.
    pub(crate) fn unread(&self) -> u64 {
        self.unread_before_session + self.unread_ids.len() as u64
    }

    /// Nombre de non-lus qui mentionnent l'utilisateur (F115).
    pub(crate) fn unread_mentions(&self) -> u64 {
        self.mentions_before_session + self.mention_ids.len() as u64
    }

    /// Plus ancien message chargé : le `before` de la page suivante.
    pub(crate) fn oldest(&self) -> Option<MessageId> {
        self.messages.keys().next().copied()
    }

    /// Tout l'historique a-t-il été chargé ?
    pub(crate) fn is_complete(&self) -> bool {
        self.complete
    }

    /// Nouveau message en temps réel : non lu s'il vient d'un autre, et
    /// compté à part s'il nous mentionne (mentions résolues par le serveur).
    pub(crate) fn created(&mut self, message: ChatMessage, me: UserId) {
        if message.author_id != me {
            self.unread_ids.insert(message.id);
            if message.mentions.mentions(me) {
                self.mention_ids.insert(message.id);
            }
        }
        self.messages.insert(message.id, message);
    }

    /// Message modifié : remplacé s'il est chargé ; encore non lu, sa
    /// mention suit ses nouvelles mentions.
    pub(crate) fn edited(&mut self, message: ChatMessage, me: UserId) {
        if self.unread_ids.contains(&message.id) {
            if message.mentions.mentions(me) {
                self.mention_ids.insert(message.id);
            } else {
                self.mention_ids.remove(&message.id);
            }
        }
        if let Some(known) = self.messages.get_mut(&message.id) {
            *known = message;
        }
    }

    /// Message supprimé : retiré, et des non-lus s'il en faisait partie.
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.messages.remove(&id);
        self.unread_ids.remove(&id);
        self.mention_ids.remove(&id);
    }

    /// Page d'historique plus ancienne : n'ajoute aucun non-lu.
    pub(crate) fn add_page(&mut self, messages: &[ChatMessage], state: HistoryState) {
        for message in messages {
            self.messages.insert(message.id, message.clone());
        }
        self.complete = state == HistoryState::Complete;
    }

    /// Lu jusqu'à `up_to` : les non-lus d'avant la session, plus anciens que
    /// tout message reçu depuis, sont soldés avec lui.
    pub(crate) fn mark_read(&mut self, up_to: MessageId) {
        self.unread_before_session = 0;
        self.mentions_before_session = 0;
        self.unread_ids.retain(|id| *id > up_to);
        self.mention_ids.retain(|id| *id > up_to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{ChannelId, MessageBody, Nickname, Timestamp};

    fn message(id: u64, author: u64) -> ChatMessage {
        ChatMessage {
            id: MessageId::new(id).unwrap(),
            channel_id: ChannelId::new(1).unwrap(),
            author_id: UserId::new(author).unwrap(),
            author_nickname: Nickname::new("auteur").unwrap(),
            body: MessageBody::new("texte").unwrap(),
            created_at: Timestamp(0),
            edited_at: None,
            mentions: disvoice_protocol::MentionSet::none(),
        }
    }

    fn me() -> UserId {
        UserId::new(1).unwrap()
    }

    #[test]
    fn messages_of_others_are_unread_until_marked() {
        let mut chat = ChannelChat::with_unread(2, 0);
        chat.created(message(10, 2), me());
        chat.created(message(11, 1), me());
        chat.created(message(12, 3), me());
        assert_eq!(chat.unread(), 4);
        chat.deleted(MessageId::new(12).unwrap());
        assert_eq!(chat.unread(), 3);
        chat.mark_read(MessageId::new(10).unwrap());
        assert_eq!(chat.unread(), 0);
        chat.created(message(13, 2), me());
        assert_eq!(chat.unread(), 1);
    }

    #[test]
    fn history_pages_fill_in_without_unread() {
        let mut chat = ChannelChat::default();
        chat.created(message(50, 2), me());
        let page = [message(49, 2), message(48, 2)];
        chat.add_page(&page, HistoryState::More);
        assert_eq!(chat.oldest(), MessageId::new(48).ok());
        assert!(!chat.is_complete());
        let ids: Vec<u64> = chat.messages().map(|m| m.id.get()).collect();
        assert_eq!(ids, [48, 49, 50]);
        assert_eq!(chat.unread(), 1);
        chat.add_page(&[], HistoryState::Complete);
        assert!(chat.is_complete());
    }

    #[test]
    fn edits_replace_known_messages_only() {
        let mut chat = ChannelChat::default();
        chat.created(message(5, 2), me());
        let mut edited = message(5, 2);
        edited.edited_at = Some(Timestamp(9));
        chat.edited(edited.clone(), me());
        chat.edited(message(6, 2), me());
        assert_eq!(chat.messages().collect::<Vec<_>>(), [&edited]);
    }
}
