//! Requêtes vocales d'une session : droits (`rights`), validation du canal,
//! puis transmission à la tâche du vocal.

use disvoice_protocol::{
    ChannelId, ChannelKind, ErrorCode, IceCandidateLine, SessionDescription, SpeakingState,
};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::LayoutStore;

/// `join_voice` : seul un canal vocal existant est rejoignable.
///
/// Le canal est revérifié après l'inscription : s'il a été supprimé
/// entre-temps (`delete_channel` concurrent), l'utilisateur en ressort.
pub(crate) async fn join(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    check_voice_channel(context, channel_id).await?;
    context.voice.join(caller.participant(), channel_id).await?;
    if let Err(error) = check_voice_channel(context, channel_id).await {
        context.voice.leave(caller.user_id).await?;
        return Err(error);
    }
    Ok(())
}

/// Le canal existe et il est vocal : `not_found` ou `invalid_state` sinon.
async fn check_voice_channel(context: &Context, channel_id: ChannelId) -> Result<(), ErrorCode> {
    let layout = context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    let channel = layout
        .channels
        .iter()
        .find(|channel| channel.id == channel_id)
        .ok_or(ErrorCode::NotFound)?;
    match channel.kind {
        ChannelKind::Voice { .. } => Ok(()),
        ChannelKind::Text => Err(ErrorCode::InvalidState),
    }
}

/// `leave_voice` : sans effet hors du vocal.
pub(crate) async fn leave(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    context.voice.leave(caller.user_id).await
}

/// `sdp_offer` du client.
pub(crate) async fn offer(
    context: &Context,
    caller: Caller,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    context
        .voice
        .offer(caller.participant(), caller.local_ip, sdp)
        .await
}

/// `sdp_answer` du client.
pub(crate) async fn answer(
    context: &Context,
    caller: Caller,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    context.voice.answer(caller.participant(), sdp).await
}

/// `ice_candidate` du client.
pub(crate) async fn candidate(
    context: &Context,
    caller: Caller,
    candidate: IceCandidateLine,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    context
        .voice
        .candidate(caller.participant(), candidate)
        .await
}

/// `set_speaking` (F25).
pub(crate) async fn speaking(
    context: &Context,
    caller: Caller,
    state: SpeakingState,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::UseVoice)?;
    context.voice.speaking(caller.participant(), state).await
}
