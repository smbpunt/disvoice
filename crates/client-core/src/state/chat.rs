//! Messages connus et non-lus d'un canal (F32, F33, F35), mentions
//! `@pseudo` et `@tous` comptées à part (F152), réponses à mes messages
//! aussi (F215, [`replies`]), en logique pure. Les messages chargés forment
//! une seule fenêtre ([`MessageWindow`], F214).

pub(crate) mod replies;

use std::collections::BTreeSet;

use disvoice_protocol::{
    ChannelId, ChatMessage, HistoryAnchor, HistoryState, MentionSet, MessageId, UnreadCount, UserId,
};

use super::reactions::Reactions;
#[cfg(any(feature = "share", test))]
use super::window::WindowPlace;
use super::window::{MessageWindow, Page};
use replies::UnreadReplies;

/// Chat d'un canal tel que le client le connaît.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelChat {
    /// Messages chargés.
    window: MessageWindow,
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
    /// Le plus récent d'entre eux qui nous mentionne, gardé en entier :
    /// reçu fil détaché, il n'est pas dans la fenêtre (F170).
    last_mentioned: Option<ChatMessage>,
    /// Réactions des messages chargés (F206).
    reactions: Reactions,
    /// Non-lus qui répondent à un de mes messages sans me mentionner
    /// (F215).
    replies: UnreadReplies,
}

impl ChannelChat {
    /// Chat dont `welcome` annonce ces non-lus et ces mentions.
    pub(crate) fn with_unread(unread: &UnreadCount) -> Self {
        Self {
            unread_before_session: unread.count,
            mentions_before_session: unread.mentions,
            everyone_before_session: unread.everyone_mentions,
            replies: UnreadReplies::before_session(unread.replies),
            ..Self::default()
        }
    }

    /// Messages chargés, du plus ancien au plus récent.
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.window.messages()
    }

    /// Fenêtre des messages chargés.
    pub(crate) fn window(&self) -> &MessageWindow {
        &self.window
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
        let last = *self
            .mention_ids
            .last()
            .into_iter()
            .chain(self.everyone_ids.last())
            .max()?;
        self.last_mentioned
            .as_ref()
            .filter(|message| message.id == last)
            .or_else(|| self.window.get(last))
    }

    /// Nombre de non-lus qui répondent à un de mes messages sans me
    /// mentionner (F215).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn unread_replies(&self) -> u64 {
        self.replies.count()
    }

    /// Dernière réponse non lue à un de mes messages reçue pendant la
    /// session (F170, F215).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn last_reply(&self) -> Option<&ChatMessage> {
        let (last, kept) = self.replies.last()?;
        kept.or_else(|| self.window.get(last))
    }

    /// Nouveau message en temps réel : non lu s'il vient d'un autre, et
    /// compté à part s'il nous mentionne (mentions résolues par le serveur).
    /// Il n'entre dans la fenêtre que si elle est aux derniers messages.
    pub(crate) fn created(&mut self, message: ChatMessage, me: UserId) {
        if message.author_id != me {
            self.unread_ids.insert(message.id);
            self.count_mention(&message, me);
        }
        self.window.created(message);
    }

    /// Range un non-lu parmi les mentions `@pseudo` ou `@tous`, sinon parmi
    /// les réponses à mes messages, ou nulle part (F215 : un message ne
    /// compte qu'une fois, comme pour le serveur).
    fn count_mention(&mut self, message: &ChatMessage, me: UserId) {
        self.mention_ids.remove(&message.id);
        self.everyone_ids.remove(&message.id);
        let mentioned = match &message.mentions {
            MentionSet::Users { users } if users.contains(me) => {
                self.mention_ids.insert(message.id)
            }
            MentionSet::Users { .. } => false,
            MentionSet::Everyone => self.everyone_ids.insert(message.id),
        };
        let latest = self
            .last_mentioned
            .as_ref()
            .is_none_or(|last| last.id <= message.id);
        if mentioned && latest {
            self.last_mentioned = Some(message.clone());
        }
        self.replies.arrived(message, me, mentioned);
    }

    /// Message modifié : remplacé s'il est chargé ; encore non lu, sa
    /// mention suit ses nouvelles mentions. Les réponses qui le citent
    /// suivent son texte (F212).
    pub(crate) fn edited(&mut self, message: ChatMessage, me: UserId) {
        if self.unread_ids.contains(&message.id) {
            self.count_mention(&message, me);
        }
        self.window
            .each_mut(|loaded| replies::quote_edited(loaded, &message));
        self.window.edited(message);
    }

    /// Message supprimé : retiré, et des non-lus s'il en faisait partie ;
    /// les réponses qui le citent disent « Message supprimé » et ne me
    /// préviennent plus (F213, F215).
    pub(crate) fn deleted(&mut self, id: MessageId) {
        self.window.deleted(id);
        self.window
            .each_mut(|loaded| replies::quote_deleted(loaded, id));
        self.replies.deleted(id);
        self.reactions.forget(id);
        self.unread_ids.remove(&id);
        self.mention_ids.remove(&id);
        self.everyone_ids.remove(&id);
        if self
            .last_mentioned
            .as_ref()
            .is_some_and(|last| last.id == id)
        {
            self.last_mentioned = None;
        }
    }

    /// Message épinglé ou désépinglé (F219) : sa marque suit, s'il est
    /// chargé.
    pub(crate) fn pin_changed(&mut self, id: MessageId, pin: disvoice_protocol::PinState) {
        self.window.pin_changed(id, pin);
    }

    /// Page d'historique demandée par le gestionnaire : la seule attendue.
    pub(crate) fn requested(&mut self, anchor: HistoryAnchor) {
        self.window.requested(anchor);
    }

    /// Page d'historique reçue : prise si elle est attendue (F214) ;
    /// n'ajoute aucun non-lu.
    pub(crate) fn page_received(&mut self, page: Page<'_>) {
        if self.window.received(page) {
            // Ses réactions suivent (`ServerState::page_reactions`).
            self.reactions
                .taken(page.messages.iter().map(|message| message.id));
        }
    }

    /// Réactions des messages chargés (F206).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn reactions(&self) -> &Reactions {
        &self.reactions
    }

    /// Réactions de la dernière page prise, désormais celles de `history`,
    /// puis oubli de celles des messages sortis de la fenêtre.
    pub(crate) fn page_reactions(&mut self, reactions: &[disvoice_protocol::MessageReaction]) {
        if self.reactions.page(reactions) {
            let window = &self.window;
            self.reactions.retain(|id| window.get(id).is_some());
        }
    }

    /// Réactions à changer pour ce message, s'il est chargé.
    pub(crate) fn loaded_reactions(&mut self, id: MessageId) -> Option<&mut Reactions> {
        self.window.get(id).is_some().then_some(&mut self.reactions)
    }

    /// Page plus ancienne demandée hors du gestionnaire : n'ajoute aucun
    /// non-lu.
    pub(crate) fn add_page(&mut self, messages: &[ChatMessage], older: HistoryState) {
        self.window.add_older(messages, older);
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
        self.replies.mark_read(up_to);
        if self
            .last_mentioned
            .as_ref()
            .is_some_and(|last| last.id <= up_to)
        {
            self.last_mentioned = None;
        }
    }
}

/// Messages chargés et fenêtre d'un canal, vus du modèle (F32, F214).
impl super::ServerState {
    /// Dernier message non lu d'un canal qui mentionne l'utilisateur,
    /// `@tous` compris, s'il a été reçu pendant la session (F170).
    pub fn last_unread_mention(&self, channel_id: ChannelId) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.last_mention()
    }

    /// Ce message d'un autre répond-il à un de mes messages, qu'il cite et
    /// que je peux lire (F215) ? Jamais une réponse à soi-même, ni un
    /// message cité supprimé ou illisible.
    #[cfg(feature = "share")]
    pub(crate) fn replies_to_me(&self, message: &ChatMessage) -> bool {
        replies::cited_mine(message, self.me).is_some()
    }

    /// Dernière réponse non lue d'un canal à un de mes messages, si elle a
    /// été reçue pendant la session (F170, F215).
    #[cfg(feature = "share")]
    pub(crate) fn last_unread_reply(&self, channel_id: ChannelId) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.last_reply()
    }

    /// Messages chargés d'un canal, du plus ancien au plus récent.
    pub fn messages(&self, channel_id: ChannelId) -> Vec<&ChatMessage> {
        self.chats
            .get(&channel_id)
            .map(|chat| chat.messages().collect())
            .unwrap_or_default()
    }

    /// Plus ancien message chargé : le `before` de la page d'historique suivante.
    pub fn oldest_loaded(&self, channel_id: ChannelId) -> Option<MessageId> {
        self.chats.get(&channel_id)?.window().oldest()
    }

    /// Plus récent message chargé : l'`after` de la page suivante d'une
    /// fenêtre détachée (F214).
    #[cfg(feature = "share")]
    pub(crate) fn newest_loaded(&self, channel_id: ChannelId) -> Option<MessageId> {
        self.chats.get(&channel_id)?.window().newest()
    }

    /// Ce message est-il chargé, dans une fenêtre qui a reçu une page ?
    /// Des messages reçus en direct seuls ne sont pas un historique.
    #[cfg(feature = "share")]
    pub(crate) fn is_loaded(&self, channel_id: ChannelId, message_id: MessageId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().paged() && chat.window().get(message_id).is_some())
    }

    /// La fenêtre du canal a-t-elle reçu au moins une page ?
    #[cfg(feature = "share")]
    pub(crate) fn history_paged(&self, channel_id: ChannelId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().paged())
    }

    /// Premier message chargé après `message_id` : début d'une page plus
    /// récente arrivée (F214).
    #[cfg(feature = "share")]
    pub(crate) fn first_loaded_after(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Option<MessageId> {
        self.chats
            .get(&channel_id)?
            .window()
            .first_after(message_id)
    }

    /// Tout l'historique du canal est-il chargé ?
    pub fn history_complete(&self, channel_id: ChannelId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().start_reached())
    }

    /// Fenêtre aux derniers messages ou détachée (F214) ; un canal dont
    /// rien n'est chargé est aux derniers messages.
    #[cfg(feature = "share")]
    pub(crate) fn window_place(&self, channel_id: ChannelId) -> WindowPlace {
        self.chats
            .get(&channel_id)
            .map_or(WindowPlace::Latest, |chat| chat.window().place())
    }

    /// Page d'historique demandée et pas encore reçue. Une demande refusée
    /// reste là jusqu'à la suivante : sa page ne viendra jamais.
    #[cfg(feature = "share")]
    pub(crate) fn awaited_history(&self, channel_id: ChannelId) -> Option<HistoryAnchor> {
        self.chats.get(&channel_id)?.window().awaited()
    }

    /// Message chargé d'un canal.
    #[cfg(feature = "share")]
    pub(crate) fn loaded_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.window().get(message_id)
    }

    /// Message épinglé ou désépinglé (F219) : sa marque suit s'il est
    /// chargé ; un canal inconnu n'est pas créé pour autant.
    pub(crate) fn pin_changed(
        &mut self,
        channel_id: ChannelId,
        message_id: MessageId,
        pin: disvoice_protocol::PinState,
    ) {
        if let Some(chat) = self.chats.get_mut(&channel_id) {
            chat.pin_changed(message_id, pin);
        }
    }

    /// Page d'historique demandée au serveur (F214) : la seule que la
    /// fenêtre du canal attend désormais.
    pub(crate) fn history_requested(&mut self, channel_id: ChannelId, anchor: HistoryAnchor) {
        self.chat_mut(channel_id).requested(anchor);
    }
}

#[cfg(test)]
mod tests;
