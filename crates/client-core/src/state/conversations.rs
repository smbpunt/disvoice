//! My conversations on a server, as the client knows them (F315, F322 to
//! F325), as pure logic: the direct messages listed, newest activity
//! first, with their participants and their last message. Their messages,
//! their unread and their window live in the `ChannelChat` of their
//! `ChannelId`, like a channel's.
//!
//! Groups are only remembered by their identifier: the client neither
//! lists nor counts them until they are shown (T127).

use std::collections::BTreeSet;

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, Conversation, ConversationCursor, ConversationKind,
    HistoryState, MessageId, Nickname, Participant, Timestamp, UserId,
};

/// A direct message between two members, as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DirectConversation {
    id: ChannelId,
    /// The two participants, nicknames and pictures of the moment (F333).
    participants: Vec<Participant>,
    /// Last message sent, or creation: never moves back.
    activity_at: Timestamp,
    /// Last message I can read; `None`: none.
    last_message: Option<ChatMessage>,
}

impl DirectConversation {
    /// Place of chat of the conversation.
    pub(crate) fn id(&self) -> ChannelId {
        self.id
    }

    /// The participants, me included.
    pub(crate) fn participants(&self) -> &[Participant] {
        &self.participants
    }

    /// The other participant, as `me` sees them; `None` only for a
    /// malformed conversation, which the protocol refuses.
    pub(crate) fn other(&self, me: UserId) -> Option<&Participant> {
        self.participants
            .iter()
            .find(|participant| participant.user_id != me)
    }

    /// Last message I can read.
    pub(crate) fn last_message(&self) -> Option<&ChatMessage> {
        self.last_message.as_ref()
    }

    /// Position in the list: newest activity first, then the newest place
    /// on a tie, as the server pages them.
    fn rank(&self) -> (Timestamp, ChannelId) {
        (self.activity_at, self.id)
    }
}

/// What a conversation received from the server is for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entered {
    /// A direct message the list did not have: its unread are taken from
    /// the server.
    New(ChannelId),
    /// Already listed: its fields are updated, its unread stay the live
    /// ones.
    Known,
    /// A group, left aside (T127).
    Group,
}

/// My conversations on a server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Conversations {
    /// Direct messages not hidden, newest activity first.
    list: Vec<DirectConversation>,
    /// Groups met, neither listed nor counted (T127).
    groups: BTreeSet<ChannelId>,
    /// Conversations whose unread `welcome` announced and that no page
    /// has brought yet (F324).
    announced: BTreeSet<ChannelId>,
    /// What the last page said of the older conversations; `None` before
    /// the first page.
    pages: Option<HistoryState>,
    /// The oldest conversation received in the pages, groups included:
    /// the server pages both together (F323).
    oldest: Option<ConversationCursor>,
    /// Conversations that left my list since: a page answered before
    /// their departure and read after it does not bring them back.
    closed: BTreeSet<ChannelId>,
}

impl Conversations {
    /// Conversations whose unread `welcome` announced: places of chat
    /// that are not in the layout.
    pub(crate) fn announced(places: impl IntoIterator<Item = ChannelId>) -> Self {
        Self {
            announced: places.into_iter().collect(),
            ..Self::default()
        }
    }

    /// The direct messages listed, newest activity first.
    pub(crate) fn list(&self) -> &[DirectConversation] {
        &self.list
    }

    /// A listed direct message.
    pub(crate) fn get(&self, id: ChannelId) -> Option<&DirectConversation> {
        self.list.iter().find(|conversation| conversation.id == id)
    }

    /// Is this place one of my conversations, listed or a group?
    pub(crate) fn knows(&self, id: ChannelId) -> bool {
        self.get(id).is_some() || self.groups.contains(&id)
    }

    /// Is this place a group, set aside (T127)?
    pub(crate) fn is_group(&self, id: ChannelId) -> bool {
        self.groups.contains(&id)
    }

    /// Is this place one of my conversations, known or announced?
    pub(crate) fn holds(&self, id: ChannelId) -> bool {
        self.knows(id) || self.announced.contains(&id)
    }

    /// The whole view is refreshed: my conversations stay, the unread
    /// the new snapshot announces for the others wait for their page.
    pub(crate) fn refreshed(self, fresh: Self) -> Self {
        let announced = fresh
            .announced
            .into_iter()
            .filter(|id| !self.knows(*id))
            .collect();
        Self { announced, ..self }
    }

    /// What the pages said so far: `None` before the first one, then
    /// whether older conversations are left to request (F323).
    pub(crate) fn pages(&self) -> Option<HistoryState> {
        self.pages
    }

    /// Bound of the next page: the oldest conversation received, group
    /// or direct message.
    pub(crate) fn cursor(&self) -> Option<ConversationCursor> {
        self.oldest
    }

    /// Does a page still bring this conversation? Not once it left my
    /// list: the page was answered before.
    pub(crate) fn page_brings(&self, conversation: &Conversation) -> bool {
        !self.closed.contains(&conversation.parts().channel_id)
    }

    /// Does an announced conversation still wait for its page, while the
    /// server has more? Its unread would otherwise stay uncounted (F324).
    pub(crate) fn awaits_announced(&self) -> bool {
        !self.announced.is_empty() && self.pages == Some(HistoryState::More)
    }

    /// A page received: what it says of the older conversations, and
    /// its oldest conversation, the bound of the next page.
    pub(crate) fn paged(&mut self, state: HistoryState, page: &[Conversation]) {
        self.pages = Some(state);
        let rank = |cursor: &ConversationCursor| (cursor.activity_at, cursor.channel_id);
        let received = page.iter().map(|conversation| {
            let parts = conversation.parts();
            ConversationCursor {
                activity_at: parts.activity_at,
                channel_id: parts.channel_id,
            }
        });
        self.oldest = self.oldest.into_iter().chain(received).min_by_key(rank);
    }

    /// A conversation given by the server (answer, page, appearance).
    pub(crate) fn entered(&mut self, conversation: &Conversation) -> Entered {
        let parts = conversation.parts();
        self.announced.remove(&parts.channel_id);
        self.closed.remove(&parts.channel_id);
        if parts.kind == ConversationKind::Group {
            self.groups.insert(parts.channel_id);
            return Entered::Group;
        }
        let entry = DirectConversation {
            id: parts.channel_id,
            participants: parts.participants.as_slice().to_vec(),
            activity_at: parts.activity_at,
            last_message: parts.last_message.clone(),
        };
        let entered = match self.list.iter_mut().find(|known| known.id == entry.id) {
            // A page read before a live message never moves it back.
            Some(known) if known.rank() > entry.rank() => {
                known.participants = entry.participants;
                Entered::Known
            }
            Some(known) => {
                *known = entry;
                Entered::Known
            }
            None => {
                self.list.push(entry);
                Entered::New(parts.channel_id)
            }
        };
        self.sort();
        entered
    }

    /// The conversation left my list: hidden, or left (F325).
    pub(crate) fn closed(&mut self, id: ChannelId) {
        self.list.retain(|conversation| conversation.id != id);
        self.groups.remove(&id);
        self.announced.remove(&id);
        self.closed.insert(id);
    }

    /// A message arrived in a listed conversation: it becomes its last
    /// one, and the conversation comes first (F323).
    pub(crate) fn message_created(&mut self, message: &ChatMessage) {
        let Some(known) = self.find_mut(message.channel_id) else {
            return;
        };
        known.activity_at = known.activity_at.max(message.created_at);
        if known
            .last_message
            .as_ref()
            .is_none_or(|last| last.id <= message.id)
        {
            known.last_message = Some(message.clone());
        }
        self.sort();
    }

    /// An edited message: the last one follows.
    pub(crate) fn message_edited(&mut self, message: &ChatMessage) {
        if let Some(last) = self
            .find_mut(message.channel_id)
            .and_then(|known| known.last_message.as_mut())
            .filter(|last| last.id == message.id)
        {
            *last = message.clone();
        }
    }

    /// A deleted message: if it was the last one, the message before it,
    /// `before` (`None`: there is none left), takes its place; the
    /// activity stays.
    pub(crate) fn message_deleted(
        &mut self,
        place: ChannelId,
        id: MessageId,
        before: Option<&ChatMessage>,
    ) {
        if let Some(known) = self.find_mut(place)
            && known
                .last_message
                .as_ref()
                .is_some_and(|last| last.id == id)
        {
            known.last_message = before.cloned();
        }
    }

    /// A member renamed (F333): the participants and the last messages
    /// follow.
    pub(crate) fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        for known in &mut self.list {
            for participant in known
                .participants
                .iter_mut()
                .filter(|participant| participant.user_id == user)
            {
                participant.nickname.clone_from(nickname);
            }
            if let Some(last) = known
                .last_message
                .as_mut()
                .filter(|last| last.author_id == user)
            {
                last.author_nickname.clone_from(nickname);
            }
        }
    }

    /// A member's picture changed (F333).
    pub(crate) fn pictured(&mut self, user: UserId, avatar: Option<&AvatarId>) {
        for participant in self
            .list
            .iter_mut()
            .flat_map(|known| known.participants.iter_mut())
            .filter(|participant| participant.user_id == user)
        {
            participant.avatar = avatar.cloned();
        }
    }

    fn find_mut(&mut self, id: ChannelId) -> Option<&mut DirectConversation> {
        self.list
            .iter_mut()
            .find(|conversation| conversation.id == id)
    }

    fn sort(&mut self) {
        self.list
            .sort_by_key(|conversation| std::cmp::Reverse(conversation.rank()));
    }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
