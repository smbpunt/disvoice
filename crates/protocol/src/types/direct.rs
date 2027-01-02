//! Conversations (F315 to F325): direct messages between two members and
//! groups, each a place of chat designated by a `ChannelId`.

use serde::{Deserialize, Serialize};

use crate::constants::{CONVERSATION_PAGE_SIZE, MAX_CONVERSATION_PARTICIPANTS, MAX_NAME_CHARS};
use crate::error::ValidationError;
use crate::known::Named;
use crate::types::avatar::AvatarId;
use crate::types::ids::{ChannelId, MessageId, UserId};
use crate::types::lists::{BoundedList, ListRule, ordered_by, unique_by};
use crate::types::mention::MentionSet;
use crate::types::model::{ChatMessage, UnreadCount};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, Nickname, TextRule};
use crate::types::values::Timestamp;

/// Kind of a conversation (F315). In JSON: `"direct"` or `"group"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationKind {
    /// Direct message between two members.
    Direct,
    /// Group of 1 to 10 participants, with a manager.
    Group,
}

/// State of a conversation for the session (F332, F339). In JSON:
/// `"open"`, `"read_only"` or `"refused"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationState {
    /// Participants can write.
    Open,
    /// Direct message whose other member is banned: read only.
    ReadOnly,
    /// Direct message whose other member refuses direct messages, for a
    /// session that is not admin: it reads, but does not write (F339).
    Refused,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Rule for group names: 1 to 64 characters, one line, no edge whitespace,
/// the characters refused by taglines refused too (F318).
#[derive(Debug)]
pub enum ConversationNameRule {}
impl TextRule for ConversationNameRule {
    const FIELD: &'static str = "name";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_NAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Plain;
}

/// Name of a group; "no name" is `null` (F318).
pub type ConversationName = BoundedText<ConversationNameRule>;

/// Last conversation of a page, to ask for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConversationCursor {
    /// Activity of the last conversation of the page.
    pub activity_at: Timestamp,
    /// Last conversation of the page.
    pub channel_id: ChannelId,
}

/// Participant of a conversation, as the session sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    /// Member.
    pub user_id: UserId,
    /// Nickname of the moment.
    pub nickname: Nickname,
    /// Profile picture of the moment; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub avatar: Option<AvatarId>,
    /// Arrival in the conversation.
    pub joined_at: Timestamp,
    /// Last message whose reading is published (F328); `null`: none, or
    /// one of the two members blocked the other.
    #[serde(deserialize_with = "Option::deserialize")]
    pub seen: Option<MessageId>,
}

/// Rule of [`Participants`]: 1 to 10, each member once.
#[derive(Debug)]
pub enum ParticipantsRule {}
impl ListRule for ParticipantsRule {
    type Item = Participant;
    const FIELD: &'static str = "participants";
    const MIN: usize = 1;
    const MAX: usize = MAX_CONVERSATION_PARTICIPANTS;
    fn check(items: &[Participant]) -> Result<(), ValidationError> {
        unique_by(items, |participant| participant.user_id, Self::FIELD)
    }
}

/// Participants of a conversation, banned members included.
pub type Participants = BoundedList<ParticipantsRule>;

/// What a conversation is made of, in JSON order; [`Conversation`] is its
/// validated form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationParts {
    /// Place of chat of the conversation.
    pub channel_id: ChannelId,
    /// Direct message or group.
    pub kind: ConversationKind,
    /// Name of a group; `null`: none, always for a direct message.
    #[serde(deserialize_with = "Option::deserialize")]
    pub name: Option<ConversationName>,
    /// Manager of a group, one of its participants; `null` for a direct
    /// message.
    #[serde(deserialize_with = "Option::deserialize")]
    pub manager: Option<UserId>,
    /// Two for a direct message; for a group, sorted by `joined_at` then
    /// by identifier.
    pub participants: Participants,
    /// Always `open` for a group.
    pub state: ConversationState,
    /// Creation.
    pub created_at: Timestamp,
    /// Last message sent, or creation; never moves back.
    pub activity_at: Timestamp,
    /// Last message the session can read; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub last_message: Option<ChatMessage>,
    /// Unread of the session in the conversation (F324).
    pub unread: UnreadCount,
}

/// Conversation as the session sees it: a direct message has neither
/// name nor manager and two participants; a group has a manager among its
/// participants, sorted by arrival, and is `open`. The last message and
/// the unread are those of the conversation, without `@tous`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ConversationParts", into = "ConversationParts")]
pub struct Conversation(ConversationParts);

impl Conversation {
    /// Validates and builds the conversation.
    pub fn new(parts: ConversationParts) -> Result<Self, ValidationError> {
        check_shape(
            parts.kind,
            parts.name.as_ref(),
            parts.manager,
            &parts.participants,
            parts.state,
        )?;
        check_last_message(parts.channel_id, parts.last_message.as_ref())?;
        let unread = &parts.unread;
        if unread.channel_id != parts.channel_id || unread.everyone_mentions != 0 {
            return Err(ValidationError::Inconsistent { field: "unread" });
        }
        Ok(Self(parts))
    }

    /// Fields of the conversation.
    pub fn parts(&self) -> &ConversationParts {
        &self.0
    }

    /// Returns the fields of the conversation.
    pub fn into_parts(self) -> ConversationParts {
        self.0
    }
}

impl TryFrom<ConversationParts> for Conversation {
    type Error = ValidationError;
    fn try_from(parts: ConversationParts) -> Result<Self, Self::Error> {
        Self::new(parts)
    }
}

impl From<Conversation> for ConversationParts {
    fn from(conversation: Conversation) -> Self {
        conversation.0
    }
}

/// The last message of a conversation is one of its own, and `@tous` does
/// not exist there.
fn check_last_message(
    place: ChannelId,
    last_message: Option<&ChatMessage>,
) -> Result<(), ValidationError> {
    let foreign = last_message.is_some_and(|message| {
        message.channel_id != place || message.mentions == MentionSet::Everyone
    });
    if foreign {
        return Err(ValidationError::Inconsistent {
            field: "last_message",
        });
    }
    Ok(())
}

/// The forms a conversation can take: see [`Conversation`].
fn check_shape(
    kind: ConversationKind,
    name: Option<&ConversationName>,
    manager: Option<UserId>,
    participants: &Participants,
    state: ConversationState,
) -> Result<(), ValidationError> {
    let participants = participants.as_slice();
    match kind {
        ConversationKind::Direct => {
            if name.is_some() {
                return Err(ValidationError::Inconsistent { field: "name" });
            }
            if manager.is_some() {
                return Err(ValidationError::Inconsistent { field: "manager" });
            }
            if participants.len() != 2 {
                return Err(ValidationError::Inconsistent {
                    field: "participants",
                });
            }
        }
        ConversationKind::Group => {
            let managed = manager.is_some_and(|manager| {
                participants
                    .iter()
                    .any(|participant| participant.user_id == manager)
            });
            if !managed {
                return Err(ValidationError::Inconsistent { field: "manager" });
            }
            if !matches!(state, ConversationState::Open | ConversationState::Unknown) {
                return Err(ValidationError::Inconsistent { field: "state" });
            }
            let arrival = |participant: &Participant| (participant.joined_at, participant.user_id);
            ordered_by(
                participants,
                |first, second| arrival(first) < arrival(second),
                "participants",
            )?;
        }
    }
    Ok(())
}

/// What just changed in a conversation, for the discreet line of F320. In
/// JSON: `{"kind":"joined","user_id":3}`, `{"kind":"renamed"}`…
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConversationChange {
    /// A member was added to the group.
    Joined {
        /// Added member.
        user_id: UserId,
    },
    /// A participant left the group.
    Left {
        /// Leaving participant.
        user_id: UserId,
    },
    /// The manager removed a participant.
    Removed {
        /// Removed participant.
        user_id: UserId,
    },
    /// The group was renamed, or lost its name.
    Renamed,
    /// The group has a new manager.
    ManagerChanged,
    /// The direct message became read only, or open again.
    StateChanged,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl ConversationChange {
    /// Can it happen to a conversation of this kind? State changes belong to
    /// direct messages, everything else to groups; nothing is known of an
    /// unknown one.
    fn can_happen_to(self, kind: ConversationKind) -> bool {
        match self {
            ConversationChange::Joined { .. }
            | ConversationChange::Left { .. }
            | ConversationChange::Removed { .. }
            | ConversationChange::Renamed
            | ConversationChange::ManagerChanged => kind == ConversationKind::Group,
            ConversationChange::StateChanged => kind == ConversationKind::Direct,
            ConversationChange::Unknown => true,
        }
    }
}

/// Fields of `conversation_updated`, in JSON order; [`ConversationUpdate`]
/// is their validated form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationUpdateParts {
    /// Conversation.
    pub channel_id: ChannelId,
    /// Name of the group; `null`: none.
    #[serde(deserialize_with = "Option::deserialize")]
    pub name: Option<ConversationName>,
    /// Manager of the group; `null`: a direct message.
    #[serde(deserialize_with = "Option::deserialize")]
    pub manager: Option<UserId>,
    /// Participants, as in [`ConversationParts`].
    pub participants: Participants,
    /// State.
    pub state: ConversationState,
    /// What just changed.
    pub change: ConversationChange,
}

/// New participants, name, manager or state of a conversation: the same
/// forms as [`Conversation`], a group being the one with a manager, and a
/// change that can happen to that kind of conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ConversationUpdateParts", into = "ConversationUpdateParts")]
pub struct ConversationUpdate(ConversationUpdateParts);

impl ConversationUpdate {
    /// Validates and builds the update.
    pub fn new(parts: ConversationUpdateParts) -> Result<Self, ValidationError> {
        let kind = match parts.manager {
            Some(_) => ConversationKind::Group,
            None => ConversationKind::Direct,
        };
        check_shape(
            kind,
            parts.name.as_ref(),
            parts.manager,
            &parts.participants,
            parts.state,
        )?;
        if !parts.change.can_happen_to(kind) {
            return Err(ValidationError::Inconsistent { field: "change" });
        }
        Ok(Self(parts))
    }

    /// Fields of the update.
    pub fn parts(&self) -> &ConversationUpdateParts {
        &self.0
    }

    /// Returns the fields of the update.
    pub fn into_parts(self) -> ConversationUpdateParts {
        self.0
    }
}

impl TryFrom<ConversationUpdateParts> for ConversationUpdate {
    type Error = ValidationError;
    fn try_from(parts: ConversationUpdateParts) -> Result<Self, Self::Error> {
        Self::new(parts)
    }
}

impl From<ConversationUpdate> for ConversationUpdateParts {
    fn from(update: ConversationUpdate) -> Self {
        update.0
    }
}

impl Named for Conversation {
    type Word = ConversationKind;
    const AT: &'static str = "/kind";
}

/// Rule of [`ConversationList`]: at most 50, each conversation once, by
/// decreasing activity.
#[derive(Debug)]
pub enum ConversationListRule {}
impl ListRule for ConversationListRule {
    type Item = Conversation;
    const FIELD: &'static str = "conversations";
    const MIN: usize = 0;
    const MAX: usize = CONVERSATION_PAGE_SIZE;
    fn check(items: &[Conversation]) -> Result<(), ValidationError> {
        unique_by(items, |conversation| conversation.0.channel_id, Self::FIELD)?;
        ordered_by(
            items,
            |first, second| first.0.activity_at >= second.0.activity_at,
            Self::FIELD,
        )
    }
}

/// Page of `conversations`, by decreasing activity.
pub type ConversationList = BoundedList<ConversationListRule>;
