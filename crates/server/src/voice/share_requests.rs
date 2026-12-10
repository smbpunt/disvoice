//! Screen share requests of a session (F117 to F124), without media:
//! rights (`rights`), sharing right of the channel, then passing to the
//! voice task, which holds the rules of the shares (`shares`).

use disvoice_protocol::{ErrorCode, ShareAudio, ShareSource, UserId};

use super::ShareOrder;
use super::requests::{current_role, read_layout, voice_channel};
use super::shares::stop_reason;
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::rights::{Action, Ownership, authorize};
use crate::server_info::share_policy;

/// `start_share`: outside voice or already sharing, `invalid_state`; channel
/// right refused, `forbidden`; full channel, `share_limit_reached`.
///
/// The right is re-verified after the announcement: a change of right that arrived
/// in the meantime stops the share right away (`not_allowed`).
pub(crate) async fn start(
    context: &Context,
    caller: Caller,
    source: ShareSource,
    audio: ShareAudio,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    let channel = context
        .voice
        .seat_of(who)
        .await?
        .ok_or(ErrorCode::InvalidState)?;
    let layout = read_layout(context).await?;
    let policy = share_policy(voice_channel(&layout, channel)?.kind);
    // Role from the registry: a very recent promotion or demotion
    // already counts.
    let role = current_role(context, caller).await?;
    authorize(role, Action::Share(policy))?;
    let order = ShareOrder::Start {
        who,
        channel,
        source,
        audio,
    };
    context.voice.share(order).await?;
    crate::view::stop_unallowed_shares(context).await
}

/// `stop_share`: their own share, or that of another for an admin;
/// `not_found` if there is none.
pub(crate) async fn stop(
    context: &Context,
    caller: Caller,
    sharer: UserId,
) -> Result<(), ErrorCode> {
    let ownership = Ownership::of(caller.user_id, sharer);
    authorize(caller.role, Action::StopShare(ownership))?;
    let order = ShareOrder::StopOne(sharer, stop_reason(ownership));
    context.voice.share(order).await
}

/// `watch_share`: watches this share of their voice channel.
pub(crate) async fn watch(
    context: &Context,
    caller: Caller,
    sharer: UserId,
) -> Result<(), ErrorCode> {
    let order = ShareOrder::Watch(caller.participant(), sharer);
    context.voice.share(order).await
}

/// `unwatch_share`: watches nothing anymore; always accepted.
pub(crate) async fn unwatch(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    let order = ShareOrder::Unwatch(caller.participant());
    context.voice.share(order).await
}
