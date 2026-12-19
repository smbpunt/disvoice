//! What a change to a conversation leaves, and `conversation_updated` to the
//! participants who have it in their list (F320, F325, F332).

use disvoice_protocol::{
    ChannelId, ConversationChange, ConversationUpdate, ConversationUpdateParts, DirectEvent,
    ErrorCode, Participant, Participants, ServerMessage, Timestamp, UserId,
};

use super::rules::{others, readers};
use super::store::{DirectError, Head};
use crate::chat::ChannelLookup;
use crate::hub::Delivery;
use crate::net::{Context, internal};
use crate::rights::direct::{self, Blocks, GroupAction, GroupRefusal, Seat};
use crate::storage::SqliteStore;

/// A conversation as a change left it, read in the transaction that made
/// it.
#[derive(Debug, Clone)]
pub(super) struct Changed {
    /// Conversation.
    pub(super) channel: ChannelId,
    /// Its kind, name and manager.
    pub(super) head: Head,
    /// Its participants, by arrival.
    pub(super) participants: Vec<Participant>,
    /// Their seats, to know who receives the change.
    pub(super) seats: Vec<Seat>,
    /// Blocks between them: their readings are not shown (F336).
    pub(super) blocks: Blocks,
    /// Participants banned at the change (F332).
    pub(super) banned: Vec<UserId>,
}

/// The conversation `channel` as it is at `now`.
pub(super) fn changed(
    db: &SqliteStore,
    channel: ChannelId,
    now: Timestamp,
) -> Result<Changed, DirectError> {
    let participants = db.participants(channel)?;
    let mut banned = Vec::new();
    for participant in &participants {
        if db.is_banned(participant.user_id, now)? {
            banned.push(participant.user_id);
        }
    }
    Ok(Changed {
        channel,
        head: db.head(channel)?.ok_or(DirectError::NotFound)?,
        participants,
        seats: db.seats(channel)?,
        blocks: db.blocks_among(channel)?,
        banned,
    })
}

/// The head of conversation `channel` once `caller` is allowed to do
/// `action` there: a conversation they take part in (`not_found`
/// otherwise, like an unknown identifier, F330), switched on by the server
/// (F340), then the rights of `rights::direct`.
pub(super) fn allowed(
    db: &SqliteStore,
    (channel, caller): (ChannelId, UserId),
    action: GroupAction,
) -> Result<Head, DirectError> {
    super::participant(db, channel, caller)?;
    let head = db.head(channel)?.ok_or(DirectError::NotFound)?;
    let decided = direct::authorize_group(caller, (head.kind, head.manager), action);
    // A direct message is no group to manage, whatever the switches.
    if decided == Err(GroupRefusal::NotFound) {
        return Err(DirectError::NotFound);
    }
    direct::enabled(super::features(db)?, head.kind)?;
    decided?;
    Ok(head)
}

/// `conversation_updated` with `change` to the participants who have the
/// conversation in their list, but `except` (who received
/// `conversation_opened`, or is banned); each sees the readings from their
/// own floor, but not those of a member with whom a block stands (F336),
/// and the state of the conversation for them (F332).
pub(super) async fn announce(
    context: &Context,
    changed: Changed,
    change: ConversationChange,
    except: Option<UserId>,
) -> Result<(), ErrorCode> {
    let receivers = match except {
        Some(user) => others(&changed.seats, user, None),
        None => readers(&changed.seats, None),
    };
    for reader in receivers {
        let Some(seat) = changed.seats.iter().find(|seat| seat.user == reader.user) else {
            continue;
        };
        let participants = direct::seen_from(seat.floor, changed.participants.clone());
        let participants = direct::seen_by(reader.user, &changed.blocks, participants);
        let peer_banned = changed.banned.iter().any(|user| *user != reader.user);
        let update = ConversationUpdate::new(ConversationUpdateParts {
            channel_id: changed.channel,
            name: changed.head.name.clone(),
            manager: changed.head.manager,
            participants: Participants::new(participants).map_err(internal)?,
            state: direct::state(changed.head.kind, peer_banned),
            change,
        })
        .map_err(internal)?;
        let event = ServerMessage::Direct(DirectEvent::ConversationUpdated(update));
        context
            .hub
            .deliver(vec![reader], Delivery::Event(event))
            .await
            .map_err(internal)?;
    }
    Ok(())
}
