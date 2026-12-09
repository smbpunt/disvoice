//! Messages connus et non-lus d'un canal (F32, F33, F35), mentions
//! `@pseudo` et `@tous` comptées à part (F152), en logique pure.

use std::collections::{BTreeMap, BTreeSet};

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryState, MentionSet, MessageId, UnreadCount, UserId,
};

/// Chat d'un canal tel que le client le connaît.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelChat {
    /// Messages chargés, par identifiant croissant.
    messages: BTreeMap<MessageId, ChatMessage>,
    /// Non-lus annoncés par `welcome`, antérieurs à la session.
    unread_before_session: u64,
    /// Parmi eux, ceux qui mentionnent l'utilisateur par `@pseudo` (F115).
    mentions_before_session: u64,
    /// Parmi eux, ceux qui portent `@tous` (F116, F152).
    everyone_before_session: u64,
    /// Messages d'autres reçus pendant la session et pas encore lus.
    unread_ids: BTreeSet<MessageId>,
    /// Parmi eux, ceux qui mentionnent l'utilisateur par `@pseudo`.
    mention_ids: BTreeSet<MessageId>,
    /// Parmi eux, ceux qui portent `@tous`.
    everyone_ids: BTreeSet<MessageId>,
    /// Le début du canal a été atteint en remontant l'historique.
    complete: bool,
}

impl ChannelChat {
    /// Chat dont `welcome` annonce ces non-lus et ces mentions.
    pub(crate) fn with_unread(unread: &UnreadCount) -> Self {
        Self {
            unread_before_session: unread.count,
            mentions_before_session: unread.mentions,
            everyone_before_session: unread.everyone_mentions,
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

    /// Nombre de non-lus qui mentionnent l'utilisateur, `@tous` compris
    /// (F115) : le total des pastilles.
    pub(crate) fn unread_mentions(&self) -> u64 {
        self.personal_mentions() + self.everyone_mentions()
    }

    /// Nombre de non-lus qui mentionnent l'utilisateur par `@pseudo` (F152).
    pub(crate) fn personal_mentions(&self) -> u64 {
        self.mentions_before_session + self.mention_ids.len() as u64
    }

    /// Nombre de non-lus qui portent `@tous` (F152).
    pub(crate) fn everyone_mentions(&self) -> u64 {
        self.everyone_before_session + self.everyone_ids.len() as u64
    }

    /// Dernier non-lu reçu pendant la session qui mentionne l'utilisateur,
    /// par `@pseudo` ou `@tous` (F170) ; ceux d'avant la session ne sont
    /// connus que par leur nombre.
    pub(crate) fn last_mention(&self) -> Option<&ChatMessage> {
        let last = self
            .mention_ids
            .last()
            .into_iter()
            .chain(self.everyone_ids.last())
            .max()?;
        self.messages.get(last)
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
            self.count_mention(&message, me);
        }
        self.messages.insert(message.id, message);
    }

    /// Range un non-lu parmi les mentions `@pseudo` ou `@tous`, ou nulle
    /// part s'il ne nous mentionne plus.
    fn count_mention(&mut self, message: &ChatMessage, me: UserId) {
        self.mention_ids.remove(&message.id);
        self.everyone_ids.remove(&message.id);
        match &message.mentions {
            MentionSet::Users { users } if users.contains(me) => {
                self.mention_ids.insert(message.id);
            }
            MentionSet::Users { .. } => {}
            MentionSet::Everyone => {
                self.everyone_ids.insert(message.id);
            }
        }
    }

    /// Message modifié : remplacé s'il est chargé ; encore non lu, sa
    /// mention suit ses nouvelles mentions.
    pub(crate) fn edited(&mut self, message: ChatMessage, me: UserId) {
        if self.unread_ids.contains(&message.id) {
            self.count_mention(&message, me);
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
        self.everyone_ids.remove(&id);
    }

    /// Page d'historique plus ancienne : n'ajoute aucun non-lu.
    pub(crate) fn add_page(&mut self, messages: &[ChatMessage], older: HistoryState) {
        for message in messages {
            self.messages.insert(message.id, message.clone());
        }
        self.complete = older == HistoryState::Complete;
    }

    /// Lu jusqu'à `up_to` : les non-lus d'avant la session, plus anciens que
    /// tout message reçu depuis, sont soldés avec lui.
    pub(crate) fn mark_read(&mut self, up_to: MessageId) {
        self.unread_before_session = 0;
        self.mentions_before_session = 0;
        self.everyone_before_session = 0;
        self.unread_ids.retain(|id| *id > up_to);
        self.mention_ids.retain(|id| *id > up_to);
        self.everyone_ids.retain(|id| *id > up_to);
    }
}

impl super::ServerState {
    /// Dernier message non lu d'un canal qui mentionne l'utilisateur,
    /// `@tous` compris, s'il a été reçu pendant la session (F170).
    pub fn last_unread_mention(&self, channel_id: ChannelId) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.last_mention()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{MessageBody, Nickname, Timestamp};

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
            pin: disvoice_protocol::PinState::Unpinned,
            reply: None,
        }
    }

    fn me() -> UserId {
        UserId::new(1).unwrap()
    }

    #[test]
    fn messages_of_others_are_unread_until_marked() {
        let mut chat = ChannelChat::with_unread(&UnreadCount {
            channel_id: ChannelId::new(1).unwrap(),
            count: 2,
            mentions: 0,
            everyone_mentions: 0,
            replies: 0,
        });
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

    /// F170 : le texte d'une mention n'est connu que pour celles reçues
    /// pendant la session ; la plus récente, `@tous` compris, jusqu'à la
    /// lecture.
    #[test]
    fn the_last_mention_is_known_only_for_this_session() {
        let mut chat = ChannelChat::with_unread(&UnreadCount {
            channel_id: ChannelId::new(1).unwrap(),
            count: 3,
            mentions: 2,
            everyone_mentions: 1,
            replies: 0,
        });
        assert_eq!(
            chat.last_mention(),
            None,
            "compteurs seuls avant la session"
        );
        let mut personal = message(10, 2);
        personal.mentions = MentionSet::Users {
            users: disvoice_protocol::MentionedUsers::new(vec![me()]).unwrap(),
        };
        let mut everyone = message(11, 2);
        everyone.mentions = MentionSet::Everyone;
        chat.created(personal, me());
        chat.created(everyone, me());
        chat.created(message(12, 2), me());
        assert_eq!(chat.last_mention().map(|m| m.id.get()), Some(11));
        chat.mark_read(MessageId::new(11).unwrap());
        assert_eq!(chat.last_mention(), None);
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
