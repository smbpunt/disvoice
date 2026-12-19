//! What a change to a group leaves, and `conversation_updated` to the
//! participants who have it in their list (F320, F325).

use disvoice_protocol::{
    ChannelId, ConversationChange, ConversationState, ConversationUpdate, ConversationUpdateParts,
    DirectEvent, ErrorCode, Participant, Participants, ServerMessage, UserId,
};

use super::rules::{others, readers};
use super::store::{DirectError, Head};
use crate::chat::ChannelLookup;
use crate::hub::Delivery;
use crate::net::{Context, internal};
use crate::rights::direct::{self, GroupAction, Seat};
use crate::storage::SqliteStore;

/// A group as a change left it, read in the transaction that made it.
#[derive(Debug, Clone)]
pub(super) struct Changed {
    /// Group.
    pub(super) channel: ChannelId,
    /// Its name and manager.
    pub(super) head: Head,
    /// Its participants, by arrival.
    pub(super) participants: Vec<Participant>,
    /// Their seats, to know who receives the change.
    pub(super) seats: Vec<Seat>,
}

/// The group `channel` as it is now.
pub(super) fn changed(db: &SqliteStore, channel: ChannelId) -> Result<Changed, DirectError> {
    Ok(Changed {
        channel,
        head: db.head(channel)?.ok_or(DirectError::NotFound)?,
        participants: db.participants(channel)?,
        seats: db.seats(channel)?,
    })
}

/// The head of conversation `channel` once `caller` is allowed to do
/// `action` there: a conversation they take part in (`not_found`
/// otherwise, like an unknown identifier, F330), then the rights of
/// `rights::direct`.
pub(super) fn allowed(
    db: &SqliteStore,
    (channel, caller): (ChannelId, UserId),
    action: GroupAction,
) -> Result<Head, DirectError> {
    super::participant(db, channel, caller)?;
    let head = db.head(channel)?.ok_or(DirectError::NotFound)?;
    direct::authorize_group(caller, (head.kind, head.manager), action)?;
    Ok(head)
}

/// `conversation_updated` with `change` to the participants who have the
/// group in their list, but `except` (who received `conversation_opened`);
/// each sees the readings from their own floor.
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
        let update = ConversationUpdate::new(ConversationUpdateParts {
            channel_id: changed.channel,
            name: changed.head.name.clone(),
            manager: changed.head.manager,
            participants: Participants::new(participants).map_err(internal)?,
            state: ConversationState::Open,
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
