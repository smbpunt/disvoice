//! Voice requests of a session: rights (`rights`), channel validation,
//! then passing to the voice task.
//!
//! Access to the channel is verified at `join_voice`; the signaling (`sdp_*`,
//! `ice_candidate`, `set_speaking`, `set_self_voice`, `leave_voice`) acts
//! only on the seat of the session, verified by the relay. The signaling of the
//! `screen` session goes to the screen task. A seat that becomes invisible
//! (reserved channel, role lost, channel deleted) is freed by `view`.
//! Moving and removing from voice are admin gestures (F110, F111).

use disvoice_protocol::{
    ChannelId, ChannelInfo, ChannelKind, ErrorCode, IceCandidateLine, MediaSession, OfferSession,
    Role, SelfVoice, ServerMessage, SessionDescription, SpeakingState, UserId, VoiceLeaveReason,
};

use super::Moderation;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{self, Action, ChannelPolicy, authorize};
use crate::server_info::{Layout, LayoutStore};

/// `join_voice`: only an existing and visible voice channel can be joined.
/// The mic/headset state (F140) is kept with the seat.
///
/// The channel is re-verified after registration, with the role held by the
/// registry: if it was deleted (`deleted`) or reserved in the meantime, or
/// if the user was demoted (`restricted`), they are removed from it.
pub(crate) async fn join(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    self_voice: SelfVoice,
) -> Result<(), ErrorCode> {
    let layout = read_layout(context).await?;
    check_voice_channel(&layout, caller.role, channel_id)?;
    let who = caller.participant();
    context.voice.join(who, channel_id, self_voice).await?;
    let role = current_role(context, caller).await?;
    let layout = read_layout(context).await?;
    if let Err(error) = check_voice_channel(&layout, role, channel_id) {
        let reason = crate::view::lost_seat_reason(&layout, channel_id);
        context.voice.leave(caller.user_id, reason).await?;
        return Err(error);
    }
    // Seated, an invisible member is shown: their readings kept back go out
    // (F328, F286 extended).
    crate::direct::publish_kept_reads(context, caller.user_id).await;
    Ok(())
}

/// Role of the caller according to the registry, more recent than that of the
/// session (which learns a change only when reading its queue).
pub(crate) async fn current_role(context: &Context, caller: Caller) -> Result<Role, ErrorCode> {
    let session = context
        .hub
        .session_of(caller.user_id)
        .await
        .map_err(internal)?;
    Ok(session.map_or(caller.role, |session| session.user.role))
}

/// The channel exists, the caller sees it and it is voice: `not_found` or
/// `invalid_state` otherwise.
fn check_voice_channel(
    layout: &Layout,
    role: Role,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    let channel = layout
        .channels
        .iter()
        .find(|channel| channel.id == channel_id)
        .ok_or(ErrorCode::NotFound)?;
    // A hidden channel does not exist (`not_found`) before being text.
    authorize(role, Action::UseVoice(ChannelPolicy::of(channel)))?;
    voice_channel(layout, channel_id).map(|_| ())
}

/// Current layout, read from the database.
pub(crate) async fn read_layout(context: &Context) -> Result<Layout, ErrorCode> {
    context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)
}

/// Voice channel of the layout: `not_found` if it does not exist,
/// `invalid_state` if it is text.
pub(crate) fn voice_channel(
    layout: &Layout,
    channel_id: ChannelId,
) -> Result<&ChannelInfo, ErrorCode> {
    let channel = layout
        .channels
        .iter()
        .find(|channel| channel.id == channel_id)
        .ok_or(ErrorCode::NotFound)?;
    match channel.kind {
        ChannelKind::Voice { .. } => Ok(channel),
        ChannelKind::Text => Err(ErrorCode::InvalidState),
    }
}

/// `move_voice` (F110): an admin moves a user in voice to another
/// voice channel, reserved included. A member moved into a reserved
/// channel is invited there: they receive `voice_moved`, the presences of the
/// move, then `view_refreshed` with this channel.
pub(crate) async fn move_user(
    context: &Context,
    caller: Caller,
    target: UserId,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    rights::authorize_voice_moderation(caller.role, caller.user_id, target)?;
    let layout = read_layout(context).await?;
    let audience = voice_channel(&layout, channel_id)?.audience;
    let session = context
        .hub
        .session_of(target)
        .await
        .map_err(internal)?
        .ok_or(ErrorCode::InvalidState)?;
    let guest = rights::guest_seat(session.user.role, channel_id, audience).is_some();
    let order = Moderation::Move {
        user: target,
        channel: channel_id,
        guest,
    };
    // The voice task decides: the invitation is set only if the
    // move succeeds, before the messages of the reserved channel.
    context.voice.moderate(order).await?;
    if guest {
        crate::view::refresh(context, target).await?;
    }
    Ok(())
}

/// `remove_from_voice` (F111): an admin removes a user from voice; they
/// stay connected.
pub(crate) async fn remove_user(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    rights::authorize_voice_moderation(caller.role, caller.user_id, target)?;
    context.voice.moderate(Moderation::Remove(target)).await
}

/// `leave_voice`: no effect outside voice.
pub(crate) async fn leave(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    context
        .voice
        .leave(caller.user_id, VoiceLeaveReason::Left)
        .await
}

/// `set_self_voice` (F140): for all roles, only in voice
/// (`invalid_state` otherwise, verified by the relay). It is only a
/// display: nothing is muted by the server.
pub(crate) async fn self_voice(
    context: &Context,
    caller: Caller,
    state: SelfVoice,
) -> Result<(), ErrorCode> {
    context
        .voice
        .set_self_voice(caller.participant(), state)
        .await
}

/// `sdp_offer` of the client. For the `screen` session, the SDP answer is
/// sent to them by the registry, like that of the voice session.
pub(crate) async fn offer(
    context: &Context,
    caller: Caller,
    session: OfferSession,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    match session {
        OfferSession::Voice => context.voice.offer(who, caller.local_ip, sdp).await,
        OfferSession::Screen { tracks } => {
            let answer = context
                .voice
                .screen_offer(who, caller.local_ip, sdp, tracks)
                .await?;
            let answer = ServerMessage::SdpAnswer {
                session: MediaSession::Screen,
                sdp: answer,
            };
            context
                .hub
                .send_to(caller.user_id, answer)
                .await
                .map_err(internal)
        }
    }
}

/// `sdp_answer` of the client. The server never makes an offer in the
/// `screen` session: an answer there is out of state.
pub(crate) async fn answer(
    context: &Context,
    caller: Caller,
    session: MediaSession,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
    match session {
        MediaSession::Voice => context.voice.answer(caller.participant(), sdp).await,
        MediaSession::Screen => Err(ErrorCode::InvalidState),
    }
}

/// `ice_candidate` of the client.
pub(crate) async fn candidate(
    context: &Context,
    caller: Caller,
    session: MediaSession,
    candidate: IceCandidateLine,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    match session {
        MediaSession::Voice => context.voice.candidate(who, candidate).await,
        MediaSession::Screen => context.voice.screen_candidate(who, candidate).await,
    }
}

/// `set_speaking` (F25).
pub(crate) async fn speaking(
    context: &Context,
    caller: Caller,
    state: SpeakingState,
) -> Result<(), ErrorCode> {
    context.voice.speaking(caller.participant(), state).await
}
