//! `open_direct` and `hide_conversation` (F322, F325, F332, F336, F339).

use disvoice_protocol::{ChannelId, ConversationKind, DirectEvent, ErrorCode, RequestId, UserId};

use super::reach::check_reach;
use super::rules::Pair;
use super::store::{ConversationRow, DirectError};
use super::{features, run, send_to, usable, view};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights::direct;

/// `open_direct`: in this order, someone who does not see the members
/// (`forbidden`, before anything is read of the target, F603), direct messages disabled
/// (`direct_messages_disabled`), oneself (`invalid_state`), unknown member
/// (`not_found`); then the direct message of the pair once written to,
/// given as it is (read only if the other is banned) whatever a block or a
/// refusal; otherwise a member banned, who blocked the requester or refuses
/// direct messages to a non-admin is `direct_unavailable` (F332, F336,
/// F339); otherwise the existing direct message never written to, or a new
/// one, which the other member sees only at its first message (F322). The
/// requester shows it again in their list. The pair is unique in the
/// database, checked and written in one transaction. `conversation`
/// follows the `ack`.
pub(super) async fn open_direct(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    target: UserId,
) -> Result<(), ErrorCode> {
    let requester = caller.user_id;
    let now = context.clock.now();
    let row = run(context, move |db| {
        db.atomically(|db| {
            let powers = db.powers_now(requester)?;
            direct::may_converse(powers)?;
            direct::enabled(features(db)?, ConversationKind::Direct)?;
            if !direct::can_open_direct(requester, target) {
                return Err(DirectError::InvalidState);
            }
            let pair = Pair::of(requester, target).ok_or(DirectError::InvalidState)?;
            if !db.member_exists(target)? {
                return Err(DirectError::NotFound);
            }
            let written = db.direct_of(pair)?.is_some_and(|(_, written)| written);
            check_reach(db, (requester, powers), (target, written), now)?;
            let id = db.open_direct(pair, requester, now)?;
            db.conversation(id, requester, now)?
                .ok_or(DirectError::NotFound)
        })
    })
    .await?;
    respond(context, requester, request_id, row).await
}

/// `conversation`, the answer to `open_direct` and `create_group`, to the
/// requester alone: it follows the `ack`.
pub(super) async fn respond(
    context: &Context,
    requester: UserId,
    request_id: RequestId,
    row: ConversationRow,
) -> Result<(), ErrorCode> {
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
/// part in is unknown (F330); a disabled feature refuses it (F340).
pub(super) async fn hide(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    run(context, move |db| {
        usable(db, channel_id, user)?;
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
