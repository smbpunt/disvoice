//! Requests of a session on what a voice channel plays (F522 to F525, F534,
//! F536, F562): read here, checked and run by the task.

use disvoice_protocol::{
    ChannelId, ErrorCode, PlaybackAction, PlaybackEntryId, PlaybackMedia, PlaybackReport, Role,
};

use super::handle::{Asker, Deck, Order, Played};
use super::reports::Finding;
use crate::net::Context;
use crate::net::dispatch::Caller;
use crate::voice::requests::{current_role, read_layout, voice_channel};

/// `control_playback` (F523).
pub(super) async fn control(
    context: &Context,
    caller: Caller,
    entry_id: PlaybackEntryId,
    action: PlaybackAction,
) -> Result<(), ErrorCode> {
    run(context, caller, Order::Control { entry_id, action }).await
}

/// `move_playback_entry` (F562).
pub(super) async fn move_entry(
    context: &Context,
    caller: Caller,
    entry_id: PlaybackEntryId,
    before: Option<PlaybackEntryId>,
) -> Result<(), ErrorCode> {
    run(context, caller, Order::Move { entry_id, before }).await
}

/// `clear_playback_queue` (F524).
pub(super) async fn clear(
    context: &Context,
    caller: Caller,
    (channel, media): (ChannelId, PlaybackMedia),
) -> Result<(), ErrorCode> {
    in_channel(
        context,
        caller,
        channel,
        Order::Clear(Deck { channel, media }),
    )
    .await
}

/// `stop_playback` (F524).
pub(super) async fn stop(
    context: &Context,
    caller: Caller,
    (channel, media): (ChannelId, PlaybackMedia),
) -> Result<(), ErrorCode> {
    in_channel(
        context,
        caller,
        channel,
        Order::Stop(Deck { channel, media }),
    )
    .await
}

/// `fetch_playback`.
pub(super) async fn fetch(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
) -> Result<(), ErrorCode> {
    in_channel(context, caller, channel, Order::Fetch { channel }).await
}

/// `watch_playback` (F534).
pub(super) async fn watch(
    context: &Context,
    caller: Caller,
    entry_id: PlaybackEntryId,
) -> Result<(), ErrorCode> {
    run(context, caller, Order::Watch { entry_id }).await
}

/// `unwatch_playback` (F534).
pub(super) async fn unwatch(
    context: &Context,
    caller: Caller,
    entry_id: PlaybackEntryId,
) -> Result<(), ErrorCode> {
    run(context, caller, Order::Unwatch { entry_id }).await
}

/// `report_playback` (F534, F536).
pub(super) async fn report(
    context: &Context,
    caller: Caller,
    entry_id: PlaybackEntryId,
    report: PlaybackReport,
) -> Result<(), ErrorCode> {
    let order = match report {
        PlaybackReport::Playing {
            duration_ms: length,
            position_ms: position,
        } => Order::Plays {
            entry_id,
            played: Played { length, position },
        },
        PlaybackReport::Blocked => Order::Refuses {
            entry_id,
            finding: Finding::Blocked,
        },
        PlaybackReport::Live => Order::Refuses {
            entry_id,
            finding: Finding::Live,
        },
    };
    run(context, caller, order).await
}

/// Runs a request about a channel. An admin, who reaches those where they are
/// not, learns whether it exists; a member is only told whether they are in
/// it.
async fn in_channel(
    context: &Context,
    caller: Caller,
    channel: ChannelId,
    order: Order,
) -> Result<(), ErrorCode> {
    match current_role(context, caller).await? {
        Role::Admin => {
            voice_channel(&read_layout(context).await?, channel)?;
        }
        Role::Member => {}
    }
    run(context, caller, order).await
}

async fn run(context: &Context, caller: Caller, order: Order) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent demotion already counts.
    let role = current_role(context, caller).await?;
    let who = caller.participant();
    context.playback.run(Asker { who, role }, order).await
}
