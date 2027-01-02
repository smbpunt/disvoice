//! Known and unread messages of a channel (F32, F33, F35), `@nickname`
//! and `@all` mentions counted apart (F152), replies to my messages
//! too (F215, [`replies`]), as pure logic. The loaded messages form
//! a single window ([`MessageWindow`], F214).

mod loaded;
mod pins;
pub(crate) mod replies;

use std::collections::BTreeSet;

use disvoice_protocol::{
    ChatMessage, HistoryAnchor, HistoryState, MentionSet, MessageId, UnreadCount, UserId,
};

use super::reactions::Reactions;
#[cfg(test)]
use super::window::WindowPlace;
use super::window::{MessageWindow, Page};
use pins::KnownPins;
#[cfg(any(feature = "share", test))]
pub(crate) use pins::PlacePins;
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
    /// Pinned messages of the place that I can read, loaded or not (F218).
    pins: KnownPins,
    /// Messages up to this one are already in the unread announced by the
    /// server for a conversation that appears (F322): arriving live after
    /// it, they are not counted twice.
    counted_through: Option<MessageId>,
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

    /// Unread announced by the server for a conversation that enters my
    /// list (F322, F324), counted through its `last` message: they replace
    /// what was counted up to it, what came later stays (an answer read
    /// after a live message never takes it back). The last message, when
    /// unread, is counted by its identifier: deleted, it takes its unread
    /// with it, as in a channel.
    pub(crate) fn announced(
        &mut self,
        unread: &UnreadCount,
        last: Option<&ChatMessage>,
        me: UserId,
    ) {
        let through = last.map(|last| last.id);
        let keep = |id: &MessageId| through.is_none_or(|through| *id > through);
        self.unread_ids.retain(keep);
        self.mention_ids.retain(keep);
        self.everyone_ids.retain(keep);
        self.replies.announced(unread.replies, through);
        self.unread_before_session = unread.count;
        self.mentions_before_session = unread.mentions;
        self.everyone_before_session = unread.everyone_mentions;
        self.counted_through = self.counted_through.max(through);
        let Some(last) = last.filter(|last| unread.count > 0 && last.author_id != me) else {
            return;
        };
        self.unread_before_session -= 1;
        self.unread_ids.insert(last.id);
        self.count_mention(last, me);
        if self.mention_ids.contains(&last.id) {
            self.mentions_before_session = self.mentions_before_session.saturating_sub(1);
        }
        if self.everyone_ids.contains(&last.id) {
            self.everyone_before_session = self.everyone_before_session.saturating_sub(1);
        }
        self.replies.counted_apart(last.id);
    }

    /// Newest message of the place, if the window holds the latest ones.
    pub(crate) fn latest(&self) -> Option<&ChatMessage> {
        self.window.latest()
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
        let counted = self
            .counted_through
            .is_some_and(|through| message.id <= through);
        if message.author_id != me && !counted {
            self.unread_ids.insert(message.id);
            self.count_mention(&message, me);
        }
        self.window.created(message);
    }

    /// New real-time message that counts nowhere: that of a member I
    /// blocked, in a conversation (F337), or the note of a playback (F540).
    /// It is shown all the same.
    pub(crate) fn shown_only(&mut self, message: ChatMessage) {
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
            MentionSet::Unknown => false,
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
        self.pins.deleted(id);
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

    /// Preview of a message added or removed (F391): it follows, if the
    /// message is loaded.
    pub(crate) fn preview_changed(
        &mut self,
        id: MessageId,
        preview: Option<disvoice_protocol::LinkPreview>,
    ) {
        self.window.preview_changed(id, preview);
    }

    /// History page requested by the manager: the only one expected.
    pub(crate) fn requested(&mut self, anchor: HistoryAnchor) {
        self.window.requested(anchor);
        self.pins.requested();
    }

    /// History page received: taken if expected (F214);
    /// adds no unread message.
    pub(crate) fn page_received(&mut self, page: Page<'_>) {
        if !self.window.received(page) {
            return;
        }
        // Its reactions follow (`ServerState::page_reactions`).
        self.reactions
            .taken(page.messages.iter().map(|message| message.id));
        // The whole place is loaded and empty: what the server counted
        // before the session was deleted since; nothing is left to read.
        if self.window.whole() && self.window.newest().is_none() {
            self.unread_before_session = 0;
            self.mentions_before_session = 0;
            self.everyone_before_session = 0;
            self.replies.mark_all_read();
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

    /// The server removed many messages or files (`history_reset`), or what I
    /// can read changed (F55): the loaded messages and the known pinned ones
    /// are dropped, to be requested again; the unread counts stay.
    pub(crate) fn reset_window(&mut self) {
        self.window = MessageWindow::default();
        self.reactions = Reactions::default();
        self.pins = KnownPins::default();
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

#[cfg(test)]
mod tests;
