//! "Typing" and read receipts (F327, F328, F286 extended). Neither is ever
//! written for itself: "typing" only passes through the registry, and a
//! reading is the last read message of the unread, published apart. The
//! registry decides whether a session is shown to the others: an invisible
//! member out of voice publishes neither.

use disvoice_protocol::{ChannelId, DirectEvent, ErrorCode, MessageId, ServerMessage, UserId};

use super::rules::others;
use super::store::DirectError;
use super::{participant, run};
use crate::chat::ChannelLookup;
use crate::hub::Delivery;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::direct::Seat;

/// `typing`: ignored at once (`ack`), before anything is read, when the
/// requester is hidden from the others or typed there less than 3 s before
/// (the same for any identifier); otherwise a
/// conversation the requester takes part in, anything else (channel
/// included) answered like an unknown identifier (F74, F330); relayed to
/// the other participants who show it, connected (F327).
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
    let seats = run(context, move |db| {
        participant(db, channel, user)?;
        Ok(db.seats(channel)?)
    })
    .await?;
    let event = ServerMessage::Direct(DirectEvent::Typing {
        channel_id: channel,
        user_id: user,
    });
    let readers = others(&seats, user, None);
    context
        .hub
        .deliver(readers, Delivery::Event(event))
        .await
        .map_err(internal)
}

/// Publishes the readings of `user` that moved since the last published,
/// in conversation `only` or in all of theirs (`None`): `read_receipt` to
/// the other participants who show the conversation and read the message
/// (F328). Nothing while `user` is hidden from the others; their readings
/// wait for their return (F286 extended).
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
        let reads = db.publish_reads(user, only)?;
        reads
            .into_iter()
            .map(|(channel, message)| Ok((channel, message, db.seats(channel)?)))
            .collect::<Result<Vec<(ChannelId, MessageId, Vec<Seat>)>, DirectError>>()
    })
    .await?;
    for (channel, message, seats) in published {
        let event = ServerMessage::Direct(DirectEvent::ReadReceipt {
            channel_id: channel,
            user_id: user,
            message_id: message,
        });
        let readers = others(&seats, user, Some(message));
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
