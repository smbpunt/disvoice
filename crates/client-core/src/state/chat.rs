//! Known and unread messages of a channel (F32, F33, F35), `@nickname`
//! and `@all` mentions counted apart (F152), replies to my messages
//! too (F215, [`replies`]), as pure logic. The loaded messages form
//! a single window ([`MessageWindow`], F214).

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

/// Chat of a channel as the client knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ChannelChat {
    /// Loaded messages.
    window: MessageWindow,
    /// Unread messages announced by `welcome`, predating the session.
    unread_before_session: u64,
    /// Among them, those that mention the user by `@nickname` (F115).
    mentions_before_session: u64,
    /// Among them, those that carry `@all` (F116, F152).
    everyone_before_session: u64,
    /// Messages from others received during the session and not yet read.
    unread_ids: BTreeSet<MessageId>,
    /// Among them, those that mention the user by `@nickname`.
    mention_ids: BTreeSet<MessageId>,
    /// Among them, those that carry `@all`.
    everyone_ids: BTreeSet<MessageId>,
    /// The most recent of them that mentions us, kept whole:
    /// received while the window is detached, it is not in the window (F170).
    last_mentioned: Option<ChatMessage>,
    /// Reactions of the loaded messages (F206).
    reactions: Reactions,
    /// Unread messages that reply to one of my messages without mentioning me
    /// (F215).
    replies: UnreadReplies,
}

impl ChannelChat {
    /// Chat whose unread messages and mentions are announced by `welcome`.
    pub(crate) fn with_unread(unread: &UnreadCount) -> Self {
        Self {
            unread_before_session: unread.count,
            mentions_before_session: unread.mentions,
            everyone_before_session: unread.everyone_mentions,
            replies: UnreadReplies::before_session(unread.replies),
            ..Self::default()
        }
    }

    /// Loaded messages, from oldest to newest.
    pub(crate) fn messages(&self) -> impl Iterator<Item = &ChatMessage> {
        self.window.messages()
    }

    /// Window of the loaded messages.
    pub(crate) fn window(&self) -> &MessageWindow {
        &self.window
    }

    /// Nombre de non-lus.
    pub(crate) fn unread(&self) -> u64 {
        self.unread_before_session + self.unread_ids.len() as u64
    }

    /// Number of unread messages that mention the user, `@all` included
    /// (F115): the total of the badges.
    pub(crate) fn unread_mentions(&self) -> u64 {
        self.personal_mentions() + self.everyone_mentions()
    }

    /// Number of unread messages that mention the user by `@nickname` (F152).
    pub(crate) fn personal_mentions(&self) -> u64 {
        self.mentions_before_session + self.mention_ids.len() as u64
    }

    /// Number of unread messages that carry `@all` (F152).
    pub(crate) fn everyone_mentions(&self) -> u64 {
        self.everyone_before_session + self.everyone_ids.len() as u64
    }

    /// Last unread message received during the session that mentions the user,
    /// by `@nickname` or `@all` (F170); those from before the session are
    /// known only by their count.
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

    /// Number of unread messages that reply to one of my messages without
    /// mentioning me (F215).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn unread_replies(&self) -> u64 {
        self.replies.count()
    }

    /// Last unread reply to one of my messages received during the
    /// session (F170, F215).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn last_reply(&self) -> Option<&ChatMessage> {
        let (last, kept) = self.replies.last()?;
        kept.or_else(|| self.window.get(last))
    }

    /// New real-time message: unread if it comes from someone else, and
    /// counted apart if it mentions us (mentions resolved by the server).
    /// It enters the window only if the window is at the latest messages.
    pub(crate) fn created(&mut self, message: ChatMessage, me: UserId) {
        if message.author_id != me {
            self.unread_ids.insert(message.id);
            self.count_mention(&message, me);
        }
        self.window.created(message);
    }

    /// Files an unread message among the `@nickname` or `@all` mentions, otherwise among
    /// the replies to my messages, or nowhere (F215: a message counts
    /// only once, as for the server).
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

    /// Edited message: replaced if loaded; still unread, its
    /// mention follows its new mentions. The replies that quote it
    /// follow its text (F212).
    pub(crate) fn edited(&mut self, message: ChatMessage, me: UserId) {
        if self.unread_ids.contains(&message.id) {
            self.count_mention(&message, me);
        }
        self.window
            .each_mut(|loaded| replies::quote_edited(loaded, &message));
        self.window.edited(message);
    }

    /// Deleted message: removed, and from the unread ones if it was among them;
    /// the replies that quote it say "Message deleted" and no longer
    /// notify me (F213, F215).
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

    /// Message pinned or unpinned (F219): its mark follows, if it is
    /// loaded.
    pub(crate) fn pin_changed(&mut self, id: MessageId, pin: disvoice_protocol::PinState) {
        self.window.pin_changed(id, pin);
    }

    /// History page requested by the manager: the only one expected.
    pub(crate) fn requested(&mut self, anchor: HistoryAnchor) {
        self.window.requested(anchor);
    }

    /// History page received: taken if expected (F214);
    /// adds no unread message.
    pub(crate) fn page_received(&mut self, page: Page<'_>) {
        if self.window.received(page) {
            // Its reactions follow (`ServerState::page_reactions`).
            self.reactions
                .taken(page.messages.iter().map(|message| message.id));
        }
    }

    /// Reactions of the loaded messages (F206).
    #[cfg(any(feature = "share", test))]
    pub(crate) fn reactions(&self) -> &Reactions {
        &self.reactions
    }

    /// Reactions of the last page taken, now those of `history`,
    /// then forgetting those of the messages that left the window.
    pub(crate) fn page_reactions(&mut self, reactions: &[disvoice_protocol::MessageReaction]) {
        if self.reactions.page(reactions) {
            let window = &self.window;
            self.reactions.retain(|id| window.get(id).is_some());
        }
    }

    /// Reactions to change for this message, if it is loaded.
    pub(crate) fn loaded_reactions(&mut self, id: MessageId) -> Option<&mut Reactions> {
        self.window.get(id).is_some().then_some(&mut self.reactions)
    }

    /// The server removed many messages or files (`history_reset`): the
    /// loaded messages are dropped, to be requested again; the unread
    /// counts stay.
    pub(crate) fn reset_window(&mut self) {
        self.window = MessageWindow::default();
        self.reactions = Reactions::default();
    }

    /// Changes each message kept, loaded or kept whole (F280).
    pub(crate) fn each_message_mut(&mut self, mut change: impl FnMut(&mut ChatMessage)) {
        self.window.each_mut(&mut change);
        self.last_mentioned.iter_mut().for_each(&mut change);
        self.replies.last_mut().into_iter().for_each(change);
    }

    /// Older page requested outside the manager: adds no unread
    /// message.
    pub(crate) fn add_page(&mut self, messages: &[ChatMessage], older: HistoryState) {
        self.window.add_older(messages, older);
    }

    /// Read up to `up_to`: the unread messages from before the session, older than
    /// any message received since, are settled with it.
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

/// Loaded messages and window of a channel, as seen by the model (F32, F214).
impl super::ServerState {
    /// Last unread message of a channel that mentions the user,
    /// `@all` included, if it was received during the session (F170).
    pub fn last_unread_mention(&self, channel_id: ChannelId) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.last_mention()
    }

    /// Does this message from someone else reply to one of my messages, which it quotes and
    /// which I can read (F215)? Never a reply to oneself, nor a
    /// deleted or unreadable quoted message.
    #[cfg(feature = "share")]
    pub(crate) fn replies_to_me(&self, message: &ChatMessage) -> bool {
        replies::cited_mine(message, self.me).is_some()
    }

    /// Last unread reply of a channel to one of my messages, if it was
    /// received during the session (F170, F215).
    #[cfg(feature = "share")]
    pub(crate) fn last_unread_reply(&self, channel_id: ChannelId) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.last_reply()
    }

    /// Loaded messages of a channel, from oldest to newest.
    pub fn messages(&self, channel_id: ChannelId) -> Vec<&ChatMessage> {
        self.chats
            .get(&channel_id)
            .map(|chat| chat.messages().collect())
            .unwrap_or_default()
    }

    /// Oldest loaded message: the `before` of the next history page.
    pub fn oldest_loaded(&self, channel_id: ChannelId) -> Option<MessageId> {
        self.chats.get(&channel_id)?.window().oldest()
    }

    /// Newest loaded message: the `after` of the next page of a
    /// detached window (F214).
    #[cfg(feature = "share")]
    pub(crate) fn newest_loaded(&self, channel_id: ChannelId) -> Option<MessageId> {
        self.chats.get(&channel_id)?.window().newest()
    }

    /// Is this message loaded, in a window that received a page?
    /// Messages received live alone are not a history.
    #[cfg(feature = "share")]
    pub(crate) fn is_loaded(&self, channel_id: ChannelId, message_id: MessageId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().paged() && chat.window().get(message_id).is_some())
    }

    /// Has the channel's window received at least one page?
    #[cfg(feature = "share")]
    pub(crate) fn history_paged(&self, channel_id: ChannelId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().paged())
    }

    /// First message loaded after `message_id`: start of a newer
    /// page that has arrived (F214).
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

    /// Is the whole channel history loaded?
    pub fn history_complete(&self, channel_id: ChannelId) -> bool {
        self.chats
            .get(&channel_id)
            .is_some_and(|chat| chat.window().start_reached())
    }

    /// Window at the latest messages or detached (F214); a channel in which
    /// nothing is loaded is at the latest messages.
    #[cfg(feature = "share")]
    pub(crate) fn window_place(&self, channel_id: ChannelId) -> WindowPlace {
        self.chats
            .get(&channel_id)
            .map_or(WindowPlace::Latest, |chat| chat.window().place())
    }

    /// History page requested and not yet received. A refused request
    /// stays there until the next one: its page will never come.
    #[cfg(feature = "share")]
    pub(crate) fn awaited_history(&self, channel_id: ChannelId) -> Option<HistoryAnchor> {
        self.chats.get(&channel_id)?.window().awaited()
    }

    /// Loaded message of a channel.
    #[cfg(feature = "share")]
    pub(crate) fn loaded_message(
        &self,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Option<&ChatMessage> {
        self.chats.get(&channel_id)?.window().get(message_id)
    }

    /// Message pinned or unpinned (F219): its mark follows if it is
    /// loaded; an unknown channel is not created for that.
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

    /// History page requested from the server (F214): the only one the
    /// channel window now expects.
    pub(crate) fn history_requested(&mut self, channel_id: ChannelId, anchor: HistoryAnchor) {
        self.chat_mut(channel_id).requested(anchor);
    }
}

#[cfg(test)]
mod tests;
