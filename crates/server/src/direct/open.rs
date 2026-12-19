//! `open_direct` and `hide_conversation` (F322, F325).

use disvoice_protocol::{ChannelId, DirectEvent, ErrorCode, RequestId, UserId};

use super::rules::Pair;
use super::store::DirectError;
use super::{run, send_to, view};
use crate::chat::ChannelLookup;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights::direct;

/// `open_direct`: in this order, oneself (`invalid_state`), unknown member
/// (`not_found`); then the existing direct message of the pair, shown again
/// in the list of the requester, or a new one, which the other member sees
/// only at its first message (F322). The pair is unique in the database,
/// checked and written in one transaction. `conversation` follows the `ack`.
pub(super) async fn open_direct(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: UserId,
) -> Result<(), ErrorCode> {
    let requester = caller.user_id;
    if !direct::can_open_direct(requester, target) {
        return Err(ErrorCode::InvalidState);
    }
    let pair = Pair::of(requester, target).ok_or(ErrorCode::InvalidState)?;
    let now = context.clock.now();
    let row = run(context, move |db| {
        db.atomically(|db| {
            if !db.member_exists(target)? {
                return Err(DirectError::NotFound);
            }
            let id = db.open_direct(pair, requester, now)?;
            db.conversation(id, requester)?.ok_or(DirectError::NotFound)
        })
    })
    .await?;
    let conversation = view::conversation(row).map_err(internal)?;
    let event = DirectEvent::Conversation {
        request_id,
        conversation,
    };
    send_to(context, requester, event).await
}

/// `hide_conversation`: the conversation leaves the list of the requester,
/// on all their devices, without erasing anything nor telling anyone
/// (F325); `conversation_closed` follows the `ack`. A place they do not take
/// part in is unknown (F330).
pub(super) async fn hide(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    run(context, move |db| {
        direct::policy(db.seat(channel_id, user)?).ok_or(DirectError::NotFound)?;
        Ok(db.hide(channel_id, user)?)
    })
    .await?;
    send_to(
        context,
        user,
        DirectEvent::ConversationClosed { channel_id },
    )
    .await
}
