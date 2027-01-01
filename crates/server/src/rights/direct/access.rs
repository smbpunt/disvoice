//! Who may write to whom (F332, F334 to F340): the switches of the server,
//! blocking, the refusal of the direct messages and a banned member. A block
//! is never told to the blocked member: their refusal is the one of a member
//! who refuses direct messages (F336), and nothing else changes for them.

use disvoice_protocol::{
    ConversationKind, ConversationState, DirectAvailability, ErrorCode, FeatureState, MAX_BLOCKED,
    Participant, UserId,
};

use crate::rights::{Powers, sees_everybody};
use crate::server_info::DirectFeatures;

/// What a request does in a conversation it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    /// Read: history, pins, search, reactors, downloads, reading mark.
    Read,
    /// Take back what one put there: delete one's message, remove one's
    /// reaction.
    Withdraw,
    /// Unpin, by a requester with these powers.
    Unpin(Powers),
    /// Write, by a requester with these powers: post a message, edit, react,
    /// pin, send a file.
    Write(Powers),
}

/// Why a conversation refuses a request, or a member cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectRefusal {
    /// Blocked one way or the other, refused, or banned: the code does not
    /// say which (F336, F337, F339).
    Unavailable,
    /// Direct message whose other member is banned (F332).
    ReadOnly,
    /// Direct messages disabled by the server (F340).
    MessagesDisabled,
    /// Groups disabled by the server (F340).
    GroupsDisabled,
    /// The requester does not see the members: they only read (F603).
    Visitor,
}

impl From<DirectRefusal> for ErrorCode {
    fn from(refusal: DirectRefusal) -> Self {
        match refusal {
            DirectRefusal::Unavailable => ErrorCode::DirectUnavailable,
            DirectRefusal::ReadOnly => ErrorCode::ConversationReadOnly,
            DirectRefusal::MessagesDisabled => ErrorCode::DirectMessagesDisabled,
            DirectRefusal::GroupsDisabled => ErrorCode::GroupsDisabled,
            DirectRefusal::Visitor => ErrorCode::Forbidden,
        }
    }
}

/// The other member of a direct message, as the requester stands with
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Peer {
    /// Banned from the server now.
    pub(crate) banned: bool,
    /// One of the two blocked the other.
    pub(crate) blocked: bool,
    /// They refuse direct messages.
    pub(crate) refuses: bool,
}

/// What decides what a participant may do in a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Standing {
    /// Direct message or group.
    pub(crate) kind: ConversationKind,
    /// Switches of the server.
    pub(crate) features: DirectFeatures,
    /// The other member of a direct message; `None` for a group, where a
    /// block, a ban or a refusal changes nothing for the others (F332,
    /// F337, F339).
    pub(crate) peer: Option<Peer>,
}

/// Is a conversation of `kind` switched on? Direct messages disabled
/// refuse everything, groups disabled refuse the groups (F340).
pub(crate) fn enabled(
    features: DirectFeatures,
    kind: ConversationKind,
) -> Result<(), DirectRefusal> {
    if features.messages == FeatureState::Disabled {
        return Err(DirectRefusal::MessagesDisabled);
    }
    match (kind, features.groups) {
        (ConversationKind::Group, FeatureState::Disabled) => Err(DirectRefusal::GroupsDisabled),
        (ConversationKind::Group, FeatureState::Enabled) | (ConversationKind::Direct, _) => Ok(()),
    }
}

/// May someone with these powers write privately, or start and manage
/// conversations (F603)? Whoever does not see the members may not, whoever
/// is there and whatever the server switched on.
pub(crate) fn may_converse(powers: Powers) -> Result<(), DirectRefusal> {
    if sees_everybody(powers) {
        Ok(())
    } else {
        Err(DirectRefusal::Visitor)
    }
}

/// May a participant standing as `standing` do `what` there? Someone who does
/// not see the members only reads and takes back (F603); a disabled
/// feature refuses everything; a direct message whose other member is
/// banned is read only, and one where either blocked the other, or whose
/// other member refuses direct messages, refuses writing, unless the writer
/// is an admin for the refusal; all still let one take back what one put
/// there (F332, F336, F339).
pub(crate) fn admit(standing: Standing, what: Use) -> Result<(), DirectRefusal> {
    match what {
        Use::Read | Use::Withdraw => {}
        Use::Write(powers) | Use::Unpin(powers) => may_converse(powers)?,
    }
    enabled(standing.features, standing.kind)?;
    let Some(peer) = standing.peer else {
        return Ok(());
    };
    match what {
        Use::Read | Use::Withdraw | Use::Unpin(_) => Ok(()),
        Use::Write(_) if peer.banned => Err(DirectRefusal::ReadOnly),
        Use::Write(_) if peer.blocked => Err(DirectRefusal::Unavailable),
        Use::Write(powers) if peer.refuses && !powers.is_admin() => Err(DirectRefusal::Unavailable),
        Use::Write(_) => Ok(()),
    }
}

/// The other member of a direct message, as its state shows them to the
/// reader. A block never shows there (F336).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counterpart {
    /// Banned from the server now.
    pub(crate) banned: bool,
    /// They refuse direct messages.
    pub(crate) refuses: bool,
}

/// State of a conversation for a reader with these powers, whose other member
/// in a direct message is `counterpart` (`None` for a group, always open):
/// read only while they are banned (F332), refused while they refuse direct
/// messages and the reader is not an admin (F339).
pub(crate) fn state(counterpart: Option<Counterpart>, powers: Powers) -> ConversationState {
    match counterpart {
        Some(other) if other.banned => ConversationState::ReadOnly,
        Some(other) if other.refuses && !powers.is_admin() => ConversationState::Refused,
        Some(_) | None => ConversationState::Open,
    }
}

/// A member someone wants to write to, add to a group or see the profile
/// of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    /// Banned from the server now.
    pub(crate) banned: bool,
    /// They blocked the requester.
    pub(crate) blocks_requester: bool,
    /// They refuse new direct messages.
    pub(crate) refuses: bool,
}

/// May a requester with these powers open a conversation with `target`, or
/// add them to a group (F332, F336, F337, F339)? Always the direct message
/// of the two once written to (`written`, never for a group), given as it
/// is; otherwise not if they are banned, blocked the requester, or refuse
/// direct messages, the last one lifted for an admin. A block of the
/// requester does not prevent opening: writing is refused there
/// afterwards.
pub(crate) fn can_reach(
    target: Target,
    written: bool,
    powers: Powers,
) -> Result<(), DirectRefusal> {
    if written {
        return Ok(());
    }
    let refused = target.refuses && !powers.is_admin();
    if target.banned || target.blocks_requester || refused {
        Err(DirectRefusal::Unavailable)
    } else {
        Ok(())
    }
}

/// What a requester with these powers can do from the profile of `target`
/// (F339, F378, F603): refused to whoever writes to nobody, then banned,
/// refused (unless admin), or available. A block never shows there.
pub(crate) fn availability(target: Target, powers: Powers) -> DirectAvailability {
    if may_converse(powers).is_err() {
        DirectAvailability::Refused
    } else if target.banned {
        DirectAvailability::Banned
    } else if target.refuses && !powers.is_admin() {
        DirectAvailability::Refused
    } else {
        DirectAvailability::Available
    }
}

/// Why a block is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockRefusal {
    /// Nobody blocks themselves.
    Oneself,
    /// 100 members already blocked (F335).
    Limit,
}

impl From<BlockRefusal> for ErrorCode {
    fn from(refusal: BlockRefusal) -> Self {
        match refusal {
            BlockRefusal::Oneself => ErrorCode::InvalidState,
            BlockRefusal::Limit => ErrorCode::BlockLimitReached,
        }
    }
}

/// May `caller` block `target`? Never themselves; an admin may be blocked
/// (F335).
pub(crate) fn can_block(caller: UserId, target: UserId) -> Result<(), BlockRefusal> {
    if caller == target {
        Err(BlockRefusal::Oneself)
    } else {
        Ok(())
    }
}

/// May a member who already blocked `count` members block one more (F335)?
pub(crate) fn within_block_limit(count: usize) -> Result<(), BlockRefusal> {
    if count < MAX_BLOCKED {
        Ok(())
    } else {
        Err(BlockRefusal::Limit)
    }
}

/// Is `member`, `banned` or not, found by a search of `requester` (F321)?
/// Neither the requester nor a banned member; presence plays no part.
pub(crate) fn can_find(requester: UserId, member: UserId, banned: bool) -> bool {
    member != requester && !banned
}

/// Blocks between participants of a conversation: who blocked whom.
///
/// Rule « silenced author » (F337): in a group shared with a member the
/// reader blocked, the messages of that member reach the reader but count
/// for nothing for them (unread, mention, reply) and do not bring back a
/// conversation the reader hid. It bears on every message of a page, so the
/// storage holds it in its queries (`conversations::read::counted`,
/// `places::record_message`), which name it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Blocks(Vec<(UserId, UserId)>);

impl Blocks {
    /// Blocks of these (blocker, blocked) pairs.
    pub(crate) fn new(pairs: Vec<(UserId, UserId)>) -> Self {
        Self(pairs)
    }

    /// Did one of the two block the other?
    pub(crate) fn between(&self, first: UserId, second: UserId) -> bool {
        self.0
            .iter()
            .any(|pair| *pair == (first, second) || *pair == (second, first))
    }
}

/// Does `reader` receive the "typing" and the readings of `actor`? Not
/// when one of the two blocked the other, in either direction (F336).
pub(crate) fn shares_activity(blocks: &Blocks, actor: UserId, reader: UserId) -> bool {
    !blocks.between(actor, reader)
}

/// The participants as `reader` sees them: the reading (`seen`) of a
/// member with whom a block stands is not shown, either way (F336).
pub(crate) fn seen_by(
    reader: UserId,
    blocks: &Blocks,
    mut participants: Vec<Participant>,
) -> Vec<Participant> {
    for participant in &mut participants {
        if !shares_activity(blocks, participant.user_id, reader) {
            participant.seen = None;
        }
    }
    participants
}

#[cfg(test)]
mod tests;
