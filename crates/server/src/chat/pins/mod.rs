//! Pinned messages (F217 to F219): pin and unpin (admins), and
//! list of the pinned messages of a channel. Changes are broadcast only to the
//! sessions that can read the message (scope `Scope::Message`).

pub(crate) mod store;

use disvoice_protocol::{ChannelId, ErrorCode, MessageId, ServerMessage};

pub(crate) use store::{PinReader, PinWriter};

use super::{broadcast_if_changed, current_requester, run, send_to_caller};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// `pin_message`: pins then broadcasts `message_pinned` (F217, F219).
pub(crate) async fn pin_message(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let pinned = run(context, move |db| store::pin(db, requester, message_id)).await?;
    broadcast_if_changed(context, pinned, message_id, |channel_id| {
        ServerMessage::MessagePinned {
            channel_id,
            message_id,
        }
    })
    .await
}

/// `unpin_message`: unpins then broadcasts `message_unpinned` (F217).
pub(crate) async fn unpin_message(
    context: &Context,
    caller: Caller,
    message_id: MessageId,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let unpinned = run(context, move |db| store::unpin(db, requester, message_id)).await?;
    broadcast_if_changed(context, unpinned, message_id, |channel_id| {
        ServerMessage::MessageUnpinned {
            channel_id,
            message_id,
        }
    })
    .await
}

/// `fetch_pins`: sends the page (`pins`) to the requester alone (F218).
pub(crate) async fn fetch_pins(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let found = run(context, move |db| {
        store::pins(db, requester, channel_id, before)
    })
    .await?;
    let page = ServerMessage::Pins {
        channel_id,
        messages: found.messages,
        state: found.state,
    };
    send_to_caller(context, caller, page).await
}
