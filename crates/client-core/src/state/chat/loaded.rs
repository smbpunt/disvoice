//! Loaded messages and window of each chat, as the model reads them
//! (F32, F170, F214, F215, F219).

use disvoice_protocol::{ChannelId, ChatMessage, HistoryAnchor, MessageId};

#[cfg(feature = "share")]
use super::super::window::WindowPlace;
#[cfg(feature = "share")]
use super::replies;

/// Loaded messages and window of a channel, as seen by the model (F32, F214).
impl super::super::ServerState {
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
