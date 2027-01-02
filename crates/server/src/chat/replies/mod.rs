//! Replies (F211 to F215): message targeted by a reply, and what an
//! unread reply counts for its reader.
//!
//! What each reader sees of the quoted message is decided by
//! `rights::quote_for`; the storage returns the quoted message as it is
//! (`available`, or `unavailable` if it is deleted), and each send to a
//! reader goes through `rights::message_for`.

use disvoice_protocol::{ChannelId, MessageId};

use super::place::{ChannelLookup, require_readable};
use super::store::{ChatError, MessageReader, Requester};
use crate::rights::direct::Use;

/// Checks that `requester` can reply to message `target` from `channel`:
/// it must exist, be in this channel and be readable by the author of the
/// reply (F55, F74). Otherwise `NotFound` (other channel, deleted, under their
/// floor). Replying to one's own message is allowed.
pub(crate) fn require_target<S>(
    store: &S,
    requester: Requester,
    channel: ChannelId,
    target: MessageId,
) -> Result<(), ChatError>
where
    S: ChannelLookup + MessageReader,
{
    let (quoted, _) = require_readable(store, requester, target, Use::Read)?;
    if quoted.channel_id == channel {
        Ok(())
    } else {
        Err(ChatError::NotFound)
    }
}

/// What an unread message counts for its reader, in addition to `count`
/// (F152, F215): a single counter, in this order of priority.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Notice {
    /// It mentions the reader by `@nickname`.
    Mention,
    /// It carries `@tous`.
    Everyone,
    /// It replies to an existing message of the reader, without mentioning them.
    Reply,
    /// Nothing more than an unread.
    Nothing,
}

/// Counter of an unread message for `reader`. `quoted_author`: author of the
/// quoted message if it still exists (`None`: not a reply, or quoted
/// message deleted, which no longer notifies anyone). SQLite applies the same
/// rule in its counting query; both storages pass the
/// same scenarios.
#[cfg(test)]
pub(crate) fn notice(
    mentions: &disvoice_protocol::MentionSet,
    reader: disvoice_protocol::UserId,
    quoted_author: Option<disvoice_protocol::UserId>,
) -> Notice {
    use disvoice_protocol::MentionSet;
    match mentions {
        MentionSet::Everyone => Notice::Everyone,
        MentionSet::Users { users } if users.contains(reader) => Notice::Mention,
        MentionSet::Users { .. } if quoted_author == Some(reader) => Notice::Reply,
        MentionSet::Users { .. } | MentionSet::Unknown => Notice::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::{MentionSet, MentionedUsers, UserId};

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    /// F215: a reply counts only once, after the mentions; not
    /// once the quoted message is deleted, nor for anyone other than its author.
    #[test]
    fn a_reply_counts_once_and_after_mentions() {
        let (me, other) = (user(1), user(2));
        let none = MentionSet::none();
        let me_named = MentionSet::Users {
            users: MentionedUsers::new(vec![me]).unwrap(),
        };
        assert_eq!(notice(&none, me, Some(me)), Notice::Reply);
        assert_eq!(notice(&me_named, me, Some(me)), Notice::Mention);
        assert_eq!(
            notice(&MentionSet::Everyone, me, Some(me)),
            Notice::Everyone
        );
        assert_eq!(notice(&none, me, Some(other)), Notice::Nothing);
        assert_eq!(notice(&none, me, None), Notice::Nothing);
    }
}
