//! What a change to a conversation leaves, and `conversation_updated` to the
//! participants who have it in their list (F320, F325, F332).

use disvoice_protocol::{
    ChannelId, ConversationChange, ConversationKind, ConversationState, ConversationUpdate,
    ConversationUpdateParts, DirectEvent, ErrorCode, Participant, Participants, ServerMessage,
    Timestamp, UserId,
};

use super::rules::{others, readers};
use super::store::{DirectError, Head};
use crate::chat::ChannelLookup;
use crate::hub::Delivery;
use crate::net::{Context, internal};
use crate::rights::Powers;
use crate::rights::direct::{self, Blocks, Counterpart, GroupAction, GroupRefusal, Seat};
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
    /// Each participant, as the state of a direct message depends on them
    /// at the change (F332, F339).
    pub(super) members: Vec<Member>,
}

/// A participant, as the state of a direct message depends on them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Member {
    /// Participant.
    user: UserId,
    /// As the other member sees them: banned, refusing direct messages.
    counterpart: Counterpart,
    /// What they may do, which may lift the refusal of the other (F339).
    powers: Powers,
}

impl Changed {
    /// State of the conversation for `reader` (F332, F339); `None` for
    /// someone who takes no part in it.
    fn state_for(&self, reader: UserId) -> Option<ConversationState> {
        let mut members = self.members.iter();
        let powers = members.find(|member| member.user == reader)?.powers;
        let counterpart = match self.head.kind {
            ConversationKind::Direct => self
                .members
                .iter()
                .find(|member| member.user != reader)
                .map(|member| member.counterpart),
            ConversationKind::Group => None,
        };
        Some(direct::state(counterpart, powers))
    }
}

/// The conversation `channel` as it is at `now`.
pub(super) fn changed(
    db: &SqliteStore,
    channel: ChannelId,
    now: Timestamp,
) -> Result<Changed, DirectError> {
    let participants = db.participants(channel)?;
    let mut members = Vec::with_capacity(participants.len());
    for participant in &participants {
        let user = participant.user_id;
        members.push(Member {
            user,
            counterpart: db.counterpart(user, now)?,
            powers: db.powers_now(user)?,
        });
    }
    Ok(Changed {
        channel,
        head: db.head(channel)?.ok_or(DirectError::NotFound)?,
        participants,
        seats: db.seats(channel)?,
        blocks: db.blocks_among(channel)?,
        members,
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
    let powers = db.powers_now(caller)?;
    let decided = direct::authorize_group((caller, powers), (head.kind, head.manager), action);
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
/// and the state of the conversation for them (F332, F339).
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
        let mut seats = changed.seats.iter();
        let seat = seats.find(|seat| seat.user == reader.user);
        let (Some(seat), Some(state)) = (seat, changed.state_for(reader.user)) else {
            continue;
        };
        let participants = direct::seen_from(seat.floor, changed.participants.clone());
        let participants = direct::seen_by(reader.user, &changed.blocks, participants);
        let update = ConversationUpdate::new(ConversationUpdateParts {
            channel_id: changed.channel,
            name: changed.head.name.clone(),
            manager: changed.head.manager,
            participants: Participants::new(participants).map_err(internal)?,
            state,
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

/// What a change of a member (ban, refusal) changed, in the conversations
/// the server shows now (F340): a conversation switched off learns nothing.
pub(super) type Changes = Vec<(Changed, ConversationChange)>;

/// The conversations of `changes` the server shows, as they are at `now`.
pub(super) fn shown(
    db: &SqliteStore,
    changes: Vec<(ChannelId, ConversationKind, ConversationChange)>,
    now: Timestamp,
) -> Result<Changes, DirectError> {
    let features = super::features(db)?;
    let mut shown = Changes::new();
    for (channel, kind, change) in changes {
        if direct::enabled(features, kind).is_ok() {
            shown.push((changed(db, channel, now)?, change));
        }
    }
    Ok(shown)
}

/// Announces each change to the participants but
/// `user`; the first failure is returned once all were tried.
pub(super) async fn announce_all(
    context: &Context,
    user: UserId,
    changes: Changes,
) -> Result<(), ErrorCode> {
    let mut outcome = Ok(());
    for (changed, change) in changes {
        let sent = announce(context, changed, change, Some(user)).await;
        outcome = outcome.and(sent);
    }
    outcome
}
