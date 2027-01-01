//! "Typing" and read receipts (F327, F328, F286 extended). Neither is ever
//! written for itself: "typing" only passes through the registry, and a
//! reading is the last read message of the unread, published apart. The
//! registry decides whether a session is shown to the others: an invisible
//! member out of voice publishes neither.

use disvoice_protocol::{
    ChannelId, ConversationKind, DirectEvent, ErrorCode, ServerMessage, UserId,
};

use super::rules::others;
use super::store::DirectError;
use super::{features, participant, run};
use crate::chat::ChannelLookup;
use crate::hub::Delivery;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::{self, Use};

/// `typing`: ignored at once (`ack`), before anything is read, when the
/// requester is hidden from the others or typed there less than 3 s before
/// (the same for any identifier); otherwise a conversation the requester
/// takes part in, anything else (channel included) answered like an
/// unknown identifier (F74, F330); refused while the server switches it
/// off (F340); where they may not write (a visitor, F603, blocked, refused,
/// read only), an
/// `ack` and nothing relayed; otherwise relayed to the other participants
/// who show it, connected, but not to one with whom a block stands (F327,
/// F336, F339).
pub(super) async fn typing(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let at = context.clock.now();
    if !context
        .hub
        .admit_typing(user, channel, at)
        .await
        .map_err(internal)?
    {
        return Ok(());
    }
    let readers = run(context, move |db| {
        participant(db, channel, user)?;
        let standing = db.conversation_standing(channel, user, at)?;
        let Some(standing) = standing else {
            return Err(DirectError::NotFound);
        };
        direct::enabled(standing.features, standing.kind)?;
        let powers = db.powers_now(user)?;
        // A visitor, blocked, refused or read only: nothing relayed, nor said.
        if direct::admit(standing, Use::Write(powers)).is_err() {
            return Ok(Vec::new());
        }
        let blocks = db.blocks_among(channel)?;
        let mut readers = others(&db.seats(channel)?, user, None);
        readers.retain(|reader| direct::shares_activity(&blocks, user, reader.user));
        Ok(readers)
    })
    .await?;
    if readers.is_empty() {
        return Ok(());
    }
    let event = ServerMessage::Direct(DirectEvent::Typing {
        channel_id: channel,
        user_id: user,
    });
    context
        .hub
        .deliver(readers, Delivery::Event(event))
        .await
        .map_err(internal)
}

/// Publishes the readings of `user` that moved since the last published,
/// in conversation `only` or in all of theirs (`None`): `read_receipt` to
/// the other participants who show the conversation and read the message,
/// but not to one with whom a block stands (F328, F336), and not in a
/// conversation the server switched off (F340). Nothing while `user` is
/// hidden from the others; their readings wait for their return (F286
/// extended).
pub(crate) async fn publish_reads(
    context: &Context,
    user: UserId,
    only: Option<ChannelId>,
) -> Result<(), ErrorCode> {
    let shown = context.hub.shows_activity(user).await.map_err(internal)?;
    if !shown {
        return Ok(());
    }
    let published = run(context, move |db| {
        let features = features(db)?;
        let mut published = Vec::new();
        // Switched off: nothing is published, nor marked as published.
        if direct::enabled(features, ConversationKind::Direct).is_err() {
            return Ok(published);
        }
        let groups = direct::enabled(features, ConversationKind::Group).is_ok();
        for (channel, message) in db.publish_reads(user, only, groups)? {
            let blocks = db.blocks_among(channel)?;
            published.push((channel, message, db.seats(channel)?, blocks));
        }
        Ok::<_, DirectError>(published)
    })
    .await?;
    for (channel, message, seats, blocks) in published {
        let event = ServerMessage::Direct(DirectEvent::ReadReceipt {
            channel_id: channel,
            user_id: user,
            message_id: message,
        });
        let mut readers = others(&seats, user, Some(message));
        readers.retain(|reader| direct::shares_activity(&blocks, user, reader.user));
        let delivery = Delivery::Event(event);
        context
            .hub
            .deliver(readers, delivery)
            .await
            .map_err(internal)?;
    }
    Ok(())
}

/// `user` may just have become shown to the others (connection, status,
/// entry in voice): their readings kept back are published. A failure is
/// only logged: the request that caused it succeeded.
pub(crate) async fn publish_kept_reads(context: &Context, user: UserId) {
    if let Err(error) = publish_reads(context, user, None).await {
        tracing::warn!("readings of user {user} not published: {error:?}");
    }
}
