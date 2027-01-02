//! My conversations on a server, as the client knows them (F315, F318 to
//! F325, F328), as pure logic: direct messages and groups listed, newest
//! activity first, with their participants, their receipts and their
//! last message. Their messages, their unread and their window live in
//! the `ChannelChat` of their `ChannelId`, like a channel's.

mod listed;

use std::collections::{BTreeSet, HashMap};

use disvoice_protocol::{
    AvatarId, ChannelId, ChatMessage, Conversation, ConversationCursor, ConversationKind,
    ConversationUpdate, HistoryState, MessageId, Nickname, UserId,
};

pub(crate) use listed::ListedConversation;

/// What a conversation received from the server is for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entered {
    /// A conversation the list did not have: its unread are taken from
    /// the server.
    New(ChannelId),
    /// Already listed: its fields are updated, its unread stay the live
    /// ones.
    Known,
}

/// My conversations on a server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Conversations {
    /// Conversations not hidden, newest activity first.
    list: Vec<ListedConversation>,
    /// Nicknames of the participants who left one of my groups, for the
    /// line that says so (F320).
    former: HashMap<UserId, Nickname>,
    /// Conversations changed by a `conversation_updated` in this session:
    /// a page or an answer read later may be older, their shape stays.
    reshaped: BTreeSet<ChannelId>,
    /// The last update of a conversation not listed yet, applied when it
    /// enters.
    early: HashMap<ChannelId, ConversationUpdate>,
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

    /// The conversations listed, newest activity first.
    pub(crate) fn list(&self) -> &[ListedConversation] {
        &self.list
    }

    /// A listed conversation.
    pub(crate) fn get(&self, id: ChannelId) -> Option<&ListedConversation> {
        self.list.iter().find(|conversation| conversation.id == id)
    }

    /// Is this place one of my listed conversations?
    pub(crate) fn knows(&self, id: ChannelId) -> bool {
        self.get(id).is_some()
    }

    /// Nickname of a participant who left one of my groups, as it was
    /// then or renamed since (F320, F333).
    pub(crate) fn former(&self, user: UserId) -> Option<&Nickname> {
        self.former.get(&user)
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

    /// The server changed what it serves (F340): the conversations of a
    /// kind it no longer serves leave, those announced too (their kind is
    /// unknown), without being taken for closed; the pages start over.
    /// Returns the places that left.
    pub(crate) fn restarted(
        &mut self,
        serves: impl Fn(ConversationKind) -> bool,
    ) -> Vec<ChannelId> {
        let mut gone: Vec<ChannelId> = std::mem::take(&mut self.announced).into_iter().collect();
        self.list.retain(|conversation| {
            let kept = serves(conversation.kind());
            if !kept {
                gone.push(conversation.id);
            }
            kept
        });
        for id in &gone {
            self.reshaped.remove(id);
            self.early.remove(id);
        }
        self.pages = None;
        self.oldest = None;
        gone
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
    /// its oldest conversation, the bound of the next page. Nothing in it
    /// that this version knows (F622): there is no bound to go on from.
    pub(crate) fn paged(&mut self, state: HistoryState, page: &[Conversation]) {
        self.pages = Some(if page.is_empty() {
            HistoryState::Complete
        } else {
            state
        });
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

    /// A conversation given whole by the server after everything received
    /// so far (the answer to my request, an appearance): it says the
    /// truth of its shape, a page next takes it as is.
    pub(crate) fn given_whole(&mut self, id: ChannelId) {
        self.reshaped.remove(&id);
    }

    /// A conversation given by the server (answer, page, appearance).
    pub(crate) fn entered(&mut self, conversation: &Conversation) -> Entered {
        let mut entry = ListedConversation::of(conversation);
        let id = entry.id;
        self.announced.remove(&id);
        self.closed.remove(&id);
        if let Some(update) = self.early.remove(&id) {
            entry.update(&update);
            self.reshaped.insert(id);
        }
        let reshaped = self.reshaped.contains(&id);
        let entered = match self.list.iter_mut().find(|known| known.id == id) {
            // A page read before a live message or update never moves it
            // back.
            Some(known) => {
                let live = known.rank() > entry.rank();
                if reshaped {
                    entry.keep_shape(known);
                }
                known.refresh(entry, live);
                Entered::Known
            }
            None => {
                self.list.push(entry);
                Entered::New(id)
            }
        };
        self.sort();
        entered
    }

    /// Participants, name, manager or state of a listed conversation
    /// changed (F318 to F320, F332): those who left are remembered by
    /// their nickname. The update of a conversation not listed yet waits
    /// for it.
    pub(crate) fn updated(&mut self, update: &ConversationUpdate) {
        let parts = update.parts();
        let id = parts.channel_id;
        let Some(known) = self.find_mut(id) else {
            self.early.insert(id, update.clone());
            return;
        };
        let staying = parts.participants.as_slice();
        let gone: Vec<(UserId, Nickname)> = known
            .participants()
            .iter()
            .filter(|old| !staying.iter().any(|new| new.user_id == old.user_id))
            .map(|old| (old.user_id, old.nickname.clone()))
            .collect();
        known.update(update);
        self.former.extend(gone);
        self.reshaped.insert(id);
    }

    /// `user` read up to `message` in `place` (F328).
    pub(crate) fn read_receipt(&mut self, place: ChannelId, user: UserId, message: MessageId) {
        if let Some(known) = self.find_mut(place) {
            known.seen(user, message);
        }
    }

    /// The conversation left my list: hidden, or left (F325).
    pub(crate) fn closed(&mut self, id: ChannelId) {
        self.list.retain(|conversation| conversation.id != id);
        self.announced.remove(&id);
        self.reshaped.remove(&id);
        self.early.remove(&id);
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
        if let Some(former) = self.former.get_mut(&user) {
            former.clone_from(nickname);
        }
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

    fn find_mut(&mut self, id: ChannelId) -> Option<&mut ListedConversation> {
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
mod group_tests;
#[cfg(test)]
mod tests;
