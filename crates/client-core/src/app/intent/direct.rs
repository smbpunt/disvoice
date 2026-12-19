//! Actions of the "Direct messages" section of the displayed server
//! (F323, F325). A click on a row is [`super::Intent::SelectChannel`], as
//! for a channel: a conversation is a place of chat.

use disvoice_protocol::ChannelId;

/// Action on the direct messages of the displayed server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DirectIntent {
    /// "See more": the next 50 conversations (F323).
    More,
    /// "Hide": the conversation leaves my list, nothing erased (F325).
    Hide(ChannelId),
}
