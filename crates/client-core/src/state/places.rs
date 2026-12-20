//! Places of chat: the one function that tells what a `ChannelId` is to
//! the client, a channel of my layout or one of my conversations (F323),
//! and the events of protocol 9 that change my conversations (F318 to
//! F325, F328).

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChannelInfo, ChatMessage, Conversation, DirectEvent, FilePolicy,
    MentionSet, MessageId, Role,
};

use super::ServerState;
use super::chat::ChannelChat;
use super::conversations::{Conversations, Entered, ListedConversation};

/// What a place of chat is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceInfo<'a> {
    /// A channel of my layout.
    Channel(&'a ChannelInfo),
    /// One of my conversations, direct message or group.
    Conversation(&'a ListedConversation),
}

impl PlaceInfo<'_> {
    /// Formatting of its messages: always on in a conversation (F316).
    pub(crate) fn formatting(self) -> ChannelFormatting {
        match self {
            PlaceInfo::Channel(info) => info.formatting,
            PlaceInfo::Conversation(_) => ChannelFormatting::Enabled,
        }
    }

    /// Who may send files there: every participant of a conversation,
    /// whatever the channels say (F317).
    pub(crate) fn files(self) -> FilePolicy {
        match self {
            PlaceInfo::Channel(info) => info.files,
            PlaceInfo::Conversation(_) => FilePolicy::Everyone,
        }
    }
}

/// What I may do to the messages of others in a place (F33, F34, F210,
/// F217; F316, F326 in a conversation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Authority {
    /// A member in a channel: nothing.
    Member,
    /// An admin in a channel: pins, deletes their messages, removes their
    /// reactions.
    Admin,
    /// A participant of a conversation, admin or not: pins only.
    Participant,
}

impl Authority {
    /// The authority of `role` in `place`.
    pub(crate) fn of(role: Role, place: Option<PlaceInfo<'_>>) -> Self {
        match (place, role) {
            (Some(PlaceInfo::Conversation(_)), Role::Admin | Role::Member) => Self::Participant,
            (Some(PlaceInfo::Channel(_)) | None, Role::Admin) => Self::Admin,
            (Some(PlaceInfo::Channel(_)) | None, Role::Member) => Self::Member,
        }
    }

    /// Pins and unpins any message.
    pub(crate) fn pins(self) -> bool {
        match self {
            Self::Admin | Self::Participant => true,
            Self::Member => false,
        }
    }

    /// Deletes the messages of others and removes their reactions.
    pub(crate) fn moderates(self) -> bool {
        match self {
            Self::Admin => true,
            Self::Member | Self::Participant => false,
        }
    }
}

impl ServerState {
    /// What I may do to the messages of others in `place`.
    pub(crate) fn authority(&self, place: ChannelId) -> Authority {
        Authority::of(self.role(), self.place(place))
    }

    /// The place of chat `id`, if I see it: a channel of my layout, or a
    /// listed conversation.
    pub(crate) fn place(&self, id: ChannelId) -> Option<PlaceInfo<'_>> {
        self.channel(id)
            .map(PlaceInfo::Channel)
            .or_else(|| self.conversations.get(id).map(PlaceInfo::Conversation))
    }

    /// `@all` exists only in the channels (F316): a message of any other
    /// place that carries it is read without it, neither shown nor
    /// counted, whatever the server says.
    pub(super) fn admit(&self, message: &mut ChatMessage) {
        if self.channel(message.channel_id).is_none() && message.mentions == MentionSet::Everyone {
            message.mentions = MentionSet::none();
        }
    }

    /// Is this place of chat one I see?
    pub(crate) fn has_place(&self, id: ChannelId) -> bool {
        self.place(id).is_some()
    }

    /// My conversations on this server.
    pub(crate) fn conversations(&self) -> &Conversations {
        &self.conversations
    }

    /// An event of protocol 9. "Typing" is followed by the model, which
    /// has the clock (F327); the list of my blocked members and the
    /// member search by the model too; the picture of the server is left
    /// to T132. A conversation of a kind the server no longer serves,
    /// read in an answer older than that change, does not come back
    /// (F340).
    pub(super) fn direct_event(&mut self, event: &DirectEvent) {
        match event {
            DirectEvent::Conversation { conversation, .. }
            | DirectEvent::ConversationOpened { conversation } => {
                if self.serves(conversation.parts().kind) {
                    self.conversations
                        .given_whole(conversation.parts().channel_id);
                    self.conversation_entered(conversation);
                }
            }
            DirectEvent::Conversations {
                conversations,
                state,
                ..
            } => {
                let page = conversations.as_slice();
                for conversation in page {
                    let served = self.serves(conversation.parts().kind);
                    if served && self.conversations.page_brings(conversation) {
                        self.conversation_entered(conversation);
                    }
                }
                self.conversations.paged(*state, page);
            }
            DirectEvent::ServerFeaturesChanged { features } => self.features_changed(*features),
            DirectEvent::ConversationClosed { channel_id } => {
                self.conversations.closed(*channel_id);
                // Nothing of a hidden conversation is broadcast: what was
                // loaded would grow stale (F325).
                self.chats.remove(channel_id);
            }
            DirectEvent::ConversationUpdated(update) => self.conversations.updated(update),
            DirectEvent::ReadReceipt {
                channel_id,
                user_id,
                message_id,
            } => self
                .conversations
                .read_receipt(*channel_id, *user_id, *message_id),
            DirectEvent::ServerPhotoChanged { photo } => self.photo = photo.clone(),
            DirectEvent::Typing { .. }
            | DirectEvent::BlockedUsers { .. }
            | DirectEvent::Members { .. } => {}
        }
    }

    /// A conversation enters or stays in the list. A new one takes its
    /// unread from the server, its last message included: the
    /// `message_created` that follows `conversation_opened` is not
    /// counted twice.
    fn conversation_entered(&mut self, conversation: &Conversation) {
        if let Entered::New(id) = self.conversations.entered(conversation) {
            let parts = conversation.parts();
            let me = self.me;
            let mut last = parts.last_message.clone();
            if let Some(last) = &mut last {
                self.admit(last);
            }
            let chat = self.chat_mut(id);
            chat.announced(&parts.unread, last.as_ref(), me);
            // A live message read before this answer stays the last one.
            if let Some(latest) = chat.latest().cloned() {
                self.conversations.message_created(&latest);
            }
        }
    }

    /// The last loaded message of a place, after a deletion.
    /// The excerpt changes only when the message before is known: the
    /// latest messages are loaded, or the whole place. Otherwise the old
    /// excerpt stays until the next message or page of conversations,
    /// never an empty one while older messages remain.
    pub(super) fn conversation_deleted(&mut self, place: ChannelId, id: MessageId) {
        let Some(chat) = self.chats.get(&place) else {
            return;
        };
        if chat.latest().is_none() && !chat.window().whole() {
            return;
        }
        let before = chat.latest().cloned();
        self.conversations
            .message_deleted(place, id, before.as_ref());
    }

    /// Does this chat survive a new layout? Those of the channels still
    /// there, and those of my conversations.
    pub(super) fn keeps_chat(&self, id: ChannelId, channels: &[ChannelInfo]) -> bool {
        channels.iter().any(|channel| channel.id == id) || self.conversations.holds(id)
    }
}

/// Chats announced by `welcome` (F324): those of the layout and of my
/// conversations, and the conversations among them.
pub(super) fn announced_chats(
    server: &disvoice_protocol::ServerSnapshot,
) -> (
    std::collections::HashMap<ChannelId, ChannelChat>,
    Conversations,
) {
    let chats = server
        .unread
        .iter()
        .map(|unread| (unread.channel_id, ChannelChat::with_unread(unread)))
        .collect();
    let conversations = Conversations::announced(
        server
            .unread
            .iter()
            .map(|unread| unread.channel_id)
            .filter(|id| !server.channels.iter().any(|channel| channel.id == *id)),
    );
    (chats, conversations)
}
