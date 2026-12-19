//! A conversation as listed (F315, F318, F323): direct message or group,
//! its participants of the moment, and the pure rules read from them:
//! the name shown (F318), who manages it, and the read receipt under my
//! messages (F328).

use disvoice_protocol::{
    ChannelId, ChatMessage, Conversation, ConversationKind, ConversationName, ConversationState,
    ConversationUpdate, MessageId, Participant, Timestamp, UserId,
};

/// A conversation of my list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListedConversation {
    pub(super) id: ChannelId,
    kind: ConversationKind,
    /// Name of a group; `None`: none, always for a direct message.
    name: Option<ConversationName>,
    /// Manager of a group.
    manager: Option<UserId>,
    /// Participants, by arrival; nicknames and pictures of the moment
    /// (F333).
    pub(super) participants: Vec<Participant>,
    /// Open, or read only (F332).
    state: ConversationState,
    /// Last message sent, creation or last addition: never moves back.
    pub(super) activity_at: Timestamp,
    /// Last message I can read; `None`: none.
    pub(super) last_message: Option<ChatMessage>,
}

/// What a group shows under one of my messages (F328): the message, and
/// the other participants who read it, by arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Receipt<'a> {
    /// My message the receipt stands under.
    pub(crate) message: MessageId,
    /// Who read it.
    pub(crate) readers: Vec<&'a Participant>,
}

impl ListedConversation {
    /// The conversation as the server gives it.
    pub(super) fn of(conversation: &Conversation) -> Self {
        let parts = conversation.parts();
        Self {
            id: parts.channel_id,
            kind: parts.kind,
            name: parts.name.clone(),
            manager: parts.manager,
            participants: parts.participants.as_slice().to_vec(),
            state: parts.state,
            activity_at: parts.activity_at,
            last_message: parts.last_message.clone(),
        }
    }

    /// Takes the participants, name, manager and state of an update; a
    /// receipt never moves back (F328).
    pub(super) fn update(&mut self, update: &ConversationUpdate) {
        let parts = update.parts();
        let mut participants = parts.participants.as_slice().to_vec();
        self.keep_seen(&mut participants);
        self.name.clone_from(&parts.name);
        self.manager = parts.manager;
        self.participants = participants;
        self.state = parts.state;
    }

    /// Keeps the participants, name and manager of `known`: an update
    /// arrived live since, newer than what a page says. Not its state:
    /// a ban may end without any event, and only an answer tells it
    /// (F332); a page older than a ban that says "open" lets a message
    /// go, which the server refuses.
    pub(super) fn keep_shape(&mut self, known: &Self) {
        self.name.clone_from(&known.name);
        self.manager = known.manager;
        self.participants.clone_from(&known.participants);
    }

    /// What `self` knew of the readings, kept in `participants`.
    fn keep_seen(&self, participants: &mut [Participant]) {
        for participant in participants {
            let known = self
                .participant(participant.user_id)
                .and_then(|known| known.seen);
            participant.seen = participant.seen.max(known);
        }
    }

    /// Takes what another reading of the server says, the activity and
    /// the last message excepted when `live` (what arrived live is
    /// newer); a receipt never moves back (F328).
    pub(super) fn refresh(&mut self, mut fresh: Self, live: bool) {
        self.keep_seen(&mut fresh.participants);
        if live {
            fresh.activity_at = self.activity_at;
            fresh.last_message = self.last_message.take();
        }
        *self = fresh;
    }

    /// Place of chat of the conversation.
    pub(crate) fn id(&self) -> ChannelId {
        self.id
    }

    /// Direct message or group.
    pub(crate) fn kind(&self) -> ConversationKind {
        self.kind
    }

    /// Open, or read only (F332).
    pub(crate) fn state(&self) -> ConversationState {
        self.state
    }

    /// The name the manager gave the group, if any.
    pub(crate) fn name(&self) -> Option<&ConversationName> {
        self.name.as_ref()
    }

    /// The participants, me included, by arrival.
    pub(crate) fn participants(&self) -> &[Participant] {
        &self.participants
    }

    /// A participant.
    pub(crate) fn participant(&self, user: UserId) -> Option<&Participant> {
        self.participants
            .iter()
            .find(|participant| participant.user_id == user)
    }

    /// The other participants, by arrival.
    pub(crate) fn others(&self, me: UserId) -> impl Iterator<Item = &Participant> {
        self.participants
            .iter()
            .filter(move |participant| participant.user_id != me)
    }

    /// Is `user` the manager of this group (F318)? Never in a direct
    /// message. The server keeps the rule; the client only hides what it
    /// would refuse.
    pub(crate) fn managed_by(&self, user: UserId) -> bool {
        self.manager == Some(user)
    }

    /// Last message I can read.
    pub(crate) fn last_message(&self) -> Option<&ChatMessage> {
        self.last_message.as_ref()
    }

    /// Name shown (F318, F333): a direct message by the other's nickname;
    /// a group by its name, or without one by the nicknames of the others
    /// in their order of arrival (« Alice, Bob, Chloé »); a group where I
    /// am alone by my own.
    pub(crate) fn title(&self, me: UserId) -> String {
        if let Some(name) = &self.name {
            return name.to_string();
        }
        let others: Vec<&str> = self
            .others(me)
            .map(|participant| participant.nickname.as_str())
            .collect();
        if others.is_empty() {
            return self
                .participant(me)
                .map(|participant| participant.nickname.to_string())
                .unwrap_or_default();
        }
        others.join(", ")
    }

    /// The read receipt (F328): under the last of `mine` (my messages, in
    /// order) that another participant read, those who read it. `None`
    /// when nobody read any.
    pub(crate) fn receipt(
        &self,
        me: UserId,
        mine: impl DoubleEndedIterator<Item = MessageId>,
    ) -> Option<Receipt<'_>> {
        mine.rev().find_map(|message| {
            let readers: Vec<&Participant> = self
                .others(me)
                .filter(|participant| participant.seen.is_some_and(|seen| seen >= message))
                .collect();
            (!readers.is_empty()).then_some(Receipt { message, readers })
        })
    }

    /// `user` read up to `message` (F328): the receipt only moves on.
    pub(super) fn seen(&mut self, user: UserId, message: MessageId) {
        if let Some(participant) = self
            .participants
            .iter_mut()
            .find(|participant| participant.user_id == user)
        {
            participant.seen = participant.seen.max(Some(message));
        }
    }

    /// Position in the list: newest activity first, then the newest place
    /// on a tie, as the server pages them.
    pub(super) fn rank(&self) -> (Timestamp, ChannelId) {
        (self.activity_at, self.id)
    }
}
