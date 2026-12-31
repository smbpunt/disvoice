//! Voice requests of a session, passed to the voice task, which judges the
//! rights (`rights`) and the channel when it acts.
//!
//! The signaling (`sdp_*`, `ice_candidate`, `set_speaking`, `set_self_voice`,
//! `leave_voice`) acts only on the seat of the session, verified by the relay.
//! The signaling of the `screen` session goes to the screen task. A seat that
//! becomes invisible (reserved channel, role lost, channel deleted) is freed
//! by the voice task itself. Moving and removing from voice are admin
//! gestures (F110, F111).

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, MediaSession, OfferSession, SelfVoice, ServerMessage,
    SessionDescription, SpeakingState, UserId, VoiceLeaveReason,
};

use super::Moderation;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};

/// `join_voice`: only an existing and visible voice channel can be joined.
/// The mic/headset state (F140) is kept with the seat.
pub(crate) async fn join(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    self_voice: SelfVoice,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    context.voice.join(who, channel_id, self_voice).await?;
    // Seated, an invisible member is shown: their readings kept back go out
    // (F328, F286 extended).
    crate::direct::publish_kept_reads(context, caller.user_id).await;
    Ok(())
}

/// `move_voice` (F110): a moderator moves a user in voice to another
/// voice channel, both among those they see (F600). A member moved into a reserved
/// channel is invited there: they receive `voice_moved`, the presences of the
/// move, then `view_refreshed` with this channel.
pub(crate) async fn move_user(
    context: &Context,
    caller: Caller,
    target: UserId,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    let order = Moderation::Move {
        by: caller.user_id,
        user: target,
        channel: channel_id,
    };
    context.voice.moderate(order).await?;
    // The registry learned the invitation, if any, before this answer.
    let session = context.hub.session_of(target).await.map_err(internal)?;
    if session.is_some_and(|session| session.guest == Some(channel_id)) {
        crate::view::refresh(context, target).await?;
    }
    Ok(())
}

/// `remove_from_voice` (F111): a moderator removes a user from voice; they
/// stay connected.
pub(crate) async fn remove_user(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    let order = Moderation::Remove {
        by: caller.user_id,
        user: target,
    };
    context.voice.moderate(order).await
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
