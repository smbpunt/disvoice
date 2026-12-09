//! Messages épinglés (F217 à F219) : épingler et désépingler (admins), et
//! liste des épinglés d'un canal. Les changements sont diffusés aux seules
//! sessions qui peuvent lire le message (portée `Scope::Message`).

pub(crate) mod store;

use disvoice_protocol::{ChannelId, ErrorCode, MessageId, ServerMessage};

pub(crate) use store::{PinReader, PinWriter};

use super::{broadcast_if_changed, current_requester, run, send_to_caller, viewer_of};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// `pin_message` : épingle puis diffuse `message_pinned` (F217, F219).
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

/// `unpin_message` : désépingle puis diffuse `message_unpinned` (F217).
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

/// `fetch_pins` : envoie la page (`pins`) au seul demandeur (F218).
pub(crate) async fn fetch_pins(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let viewer = viewer_of(context, caller).await?;
    let found = run(context, move |db| {
        store::pins(db, viewer, channel_id, before)
    })
    .await?;
    let page = ServerMessage::Pins {
        channel_id,
        messages: found.messages,
        state: found.state,
    };
    send_to_caller(context, caller, page).await
}
