//! `add_participant`, `remove_participant` and `leave_conversation` (F318
//! to F320). A participant who leaves or is removed loses everything at
//! once: their pending uploads towards the group are erased, the registry
//! forgets the group for them, and the group, its messages and its files
//! go when the last one leaves.

use disvoice_protocol::{ChannelId, ConversationChange, DirectEvent, ErrorCode, UploadId, UserId};

use super::list::announce_opened;
use super::reach::check_reach;
use super::rules::{has_room, successor, within_group_limit};
use super::store::DirectError;
use super::updates::{Changed, allowed, announce, changed};
use super::{current_role, run, send_to};
use crate::chat::ChannelLookup;
use crate::files::{self, UploadFilter, UploadWriter};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::provisioning::Atomic;
use crate::rights::direct::{GroupAction, Listing};
use crate::storage::SqliteStore;

/// `add_participant`: in this order, a group the requester takes part in
/// (`not_found`), groups switched on (F340), its manager (`forbidden`), a
/// known member (`not_found`), already there (`ack`, nothing broadcast), a
/// member who cannot be reached (`direct_unavailable`, F337, F339), 10
/// participants (`conversation_full`), the limit of the member
/// (`conversation_limit_reached`), checked and written in one transaction.
/// The added member reads from the last message that exists (F320) and
/// receives `conversation_opened`, unless the group has no message yet: it
/// appears to them at its first one (F322); the others who show it receive
/// `conversation_updated` (`joined`).
pub(super) async fn add(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
    member: UserId,
) -> Result<(), ErrorCode> {
    let manager = caller.user_id;
    let role = current_role(context, caller).await?;
    let now = context.clock.now();
    let added = run(context, move |db| {
        db.atomically(|db| {
            allowed(db, (channel, manager), GroupAction::Add)?;
            if !db.member_exists(member)? {
                return Err(DirectError::NotFound);
            }
            if db.seat(channel, member)?.is_some() {
                return Ok(None);
            }
            check_reach(db, (manager, role), (member, false), now)?;
            if !has_room(db.participant_count(channel)?) {
                return Err(DirectError::Full);
            }
            if !within_group_limit(db.group_count(member)?) {
                return Err(DirectError::LimitReached);
            }
            db.add_member(channel, member, now)?;
            Ok(Some(changed(db, channel, now)?))
        })
    })
    .await?;
    let Some(changed) = added else {
        return Ok(());
    };
    if announce_opened(context, member, channel).await.is_err() {
        tracing::warn!("a group was not announced to its new participant");
    }
    let change = ConversationChange::Joined { user_id: member };
    announce(context, changed, change, Some(member)).await
}

/// `remove_participant`: the first checks of `add_participant`, then
/// oneself (`invalid_state`: one leaves) and a member who takes no part
/// (`not_found`). The removed member receives `conversation_closed`, unless
/// the group had not appeared to them yet (F322); the others who show it
/// `conversation_updated` (`removed`).
pub(super) async fn remove(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
    member: UserId,
) -> Result<(), ErrorCode> {
    let manager = caller.user_id;
    let now = context.clock.now();
    let (changed, uploads, listing) = run(context, move |db| {
        db.atomically(|db| {
            allowed(db, (channel, manager), GroupAction::Remove(member))?;
            let seat = db.seat(channel, member)?.ok_or(DirectError::NotFound)?;
            let uploads = take_out(db, channel, member)?;
            Ok((changed(db, channel, now)?, uploads, seat.listing))
        })
    })
    .await?;
    // Stored: the others hear of it even if the removed member could not.
    let closed = match listing {
        Listing::Pending => Ok(()),
        Listing::Shown | Listing::Hidden => close_for(context, member, channel, &uploads).await,
    };
    let change = ConversationChange::Removed { user_id: member };
    let announced = announce(context, changed, change, None).await;
    closed.and(announced)
}

/// What a departure left.
enum Left {
    /// The group goes on, with a new manager if the leaver managed it.
    Remains(Changed),
    /// The leaver was the last: the group is deleted.
    Deleted,
}

/// `leave_conversation`: a direct message is not left (`invalid_state`,
/// F319). The leaver receives `conversation_closed`, the others
/// `conversation_updated` (`left`) with the new manager if it was them;
/// the last one deletes the group with its messages and their files, and
/// so does the creator of a group without any message, the only one who
/// sees it (F322).
pub(super) async fn leave(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
) -> Result<(), ErrorCode> {
    let user = caller.user_id;
    let now = context.clock.now();
    let (left, uploads) = run(context, move |db| {
        db.atomically(|db| {
            let head = allowed(db, (channel, user), GroupAction::Leave)?;
            let uploads = take_out(db, channel, user)?;
            let remaining = db.candidates(channel, now)?;
            let Some(successor) = successor(&remaining, head.written) else {
                db.delete_conversation(channel)?;
                return Ok((Left::Deleted, uploads));
            };
            if head.manager == Some(user) {
                db.set_manager(channel, successor)?;
            }
            Ok((Left::Remains(changed(db, channel, now)?), uploads))
        })
    })
    .await?;
    // Stored: the others hear of it even if the leaver could not.
    let closed = close_for(context, user, channel, &uploads).await;
    let announced = match left {
        Left::Remains(changed) => {
            let change = ConversationChange::Left { user_id: user };
            announce(context, changed, change, None).await
        }
        Left::Deleted => {
            files::collect(context).await;
            Ok(())
        }
    };
    closed.and(announced)
}

/// Takes `member` out of group `channel` with their pending uploads
/// towards it; returns these uploads.
fn take_out(
    db: &mut SqliteStore,
    channel: ChannelId,
    member: UserId,
) -> Result<Vec<UploadId>, DirectError> {
    db.remove_member(channel, member)?;
    let departure = UploadFilter::Departure {
        user: member,
        channel,
    };
    Ok(db.remove_uploads(departure)?)
}

/// After `member` left group `channel`: their uploads towards it are cut,
/// the registry forgets it for them, and they receive
/// `conversation_closed`.
async fn close_for(
    context: &Context,
    member: UserId,
    channel: ChannelId,
    uploads: &[UploadId],
) -> Result<(), ErrorCode> {
    files::forget_uploads(context, uploads).await;
    context
        .hub
        .forget_conversation(member, channel)
        .await
        .map_err(internal)?;
    send_to(
        context,
        member,
        DirectEvent::ConversationClosed {
            channel_id: channel,
        },
    )
    .await
}
