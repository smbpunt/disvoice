//! Requêtes vocales d'une session : droits (`rights`), validation du canal,
//! puis transmission à la tâche du vocal.
//!
//! L'accès au canal est vérifié à `join_voice` ; la signalisation (`sdp_*`,
//! `ice_candidate`, `set_speaking`, `leave_voice`) n'agit que sur la place
//! de la session, vérifiée par le relais. Une place qui devient invisible
//! (canal réservé, rôle perdu, canal supprimé) est libérée par `view`.

use disvoice_protocol::{
    ChannelId, ChannelKind, ErrorCode, IceCandidateLine, Role, SessionDescription, SpeakingState,
};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, ChannelPolicy, authorize};
use crate::server_info::LayoutStore;

/// `join_voice` : seul un canal vocal existant et visible est rejoignable.
///
/// Le canal est revérifié après l'inscription, avec le rôle tenu par le
/// registre : s'il a été supprimé ou réservé entre-temps, ou si
/// l'utilisateur a été rétrogradé, il en ressort.
pub(crate) async fn join(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
    check_voice_channel(context, caller.role, channel_id).await?;
    context.voice.join(caller.participant(), channel_id).await?;
    let role = current_role(context, caller).await?;
    if let Err(error) = check_voice_channel(context, role, channel_id).await {
        context.voice.leave(caller.user_id).await?;
        return Err(error);
    }
    Ok(())
}

/// Rôle de l'appelant selon le registre, plus récent que celui de la
/// session (qui n'apprend un changement qu'à la lecture de sa file).
async fn current_role(context: &Context, caller: Caller) -> Result<Role, ErrorCode> {
    let sessions = context.hub.sessions().await.map_err(internal)?;
    Ok(sessions
        .iter()
        .find(|session| session.user.user_id == caller.user_id)
        .map_or(caller.role, |session| session.user.role))
}

/// Le canal existe, l'appelant le voit et il est vocal : `not_found` ou
/// `invalid_state` sinon.
async fn check_voice_channel(
    context: &Context,
    role: Role,
    channel_id: ChannelId,
) -> Result<(), ErrorCode> {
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
    authorize(role, Action::UseVoice(ChannelPolicy::of(channel)))?;
    match channel.kind {
        ChannelKind::Voice { .. } => Ok(()),
        ChannelKind::Text => Err(ErrorCode::InvalidState),
    }
}

/// `leave_voice` : sans effet hors du vocal.
pub(crate) async fn leave(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    context.voice.leave(caller.user_id).await
}

/// `sdp_offer` du client.
pub(crate) async fn offer(
    context: &Context,
    caller: Caller,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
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
    context.voice.answer(caller.participant(), sdp).await
}

/// `ice_candidate` du client.
pub(crate) async fn candidate(
    context: &Context,
    caller: Caller,
    candidate: IceCandidateLine,
) -> Result<(), ErrorCode> {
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
    context.voice.speaking(caller.participant(), state).await
}
