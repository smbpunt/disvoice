//! Requêtes vocales d'une session : droits (`rights`), validation du canal,
//! puis transmission à la tâche du vocal.
//!
//! L'accès au canal est vérifié à `join_voice` ; la signalisation (`sdp_*`,
//! `ice_candidate`, `set_speaking`, `set_self_voice`, `leave_voice`) n'agit
//! que sur la place de la session, vérifiée par le relais. La signalisation de la session
//! `screen` va à la tâche de l'écran. Une place qui devient invisible
//! (canal réservé, rôle perdu, canal supprimé) est libérée par `view`.
//! Déplacer et sortir du vocal sont des gestes d'admin (F110, F111).

use disvoice_protocol::{
    ChannelId, ChannelInfo, ChannelKind, ErrorCode, IceCandidateLine, MediaSession, Role,
    SelfVoice, ServerMessage, SessionDescription, SpeakingState, UserId, VoiceLeaveReason,
};

use super::Moderation;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{self, Action, ChannelPolicy, authorize};
use crate::server_info::{Layout, LayoutStore};

/// `join_voice` : seul un canal vocal existant et visible est rejoignable.
/// L'état micro/casque (F140) est gardé avec la place.
///
/// Le canal est revérifié après l'inscription, avec le rôle tenu par le
/// registre : s'il a été supprimé (`deleted`) ou réservé entre-temps, ou
/// si l'utilisateur a été rétrogradé (`restricted`), il en ressort.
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
    Ok(())
}

/// Rôle de l'appelant selon le registre, plus récent que celui de la
/// session (qui n'apprend un changement qu'à la lecture de sa file).
pub(crate) async fn current_role(context: &Context, caller: Caller) -> Result<Role, ErrorCode> {
    let session = context
        .hub
        .session_of(caller.user_id)
        .await
        .map_err(internal)?;
    Ok(session.map_or(caller.role, |session| session.user.role))
}

/// Le canal existe, l'appelant le voit et il est vocal : `not_found` ou
/// `invalid_state` sinon.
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
    // Un canal caché n'existe pas (`not_found`) avant d'être texte.
    authorize(role, Action::UseVoice(ChannelPolicy::of(channel)))?;
    voice_channel(layout, channel_id).map(|_| ())
}

/// Disposition courante, lue en base.
pub(crate) async fn read_layout(context: &Context) -> Result<Layout, ErrorCode> {
    context
        .database
        .call(|store| store.layout())
        .await
        .map_err(internal)?
        .map_err(internal)
}

/// Canal vocal de la disposition : `not_found` s'il n'existe pas,
/// `invalid_state` s'il est texte.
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

/// `move_voice` (F110) : un admin déplace un utilisateur en vocal vers un
/// autre canal vocal, réservé compris. Un membre déplacé dans un canal
/// réservé y est invité : il reçoit `voice_moved`, les présences du
/// déplacement, puis `view_refreshed` avec ce canal.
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
    // La tâche du vocal décide : l'invitation n'est posée que si le
    // déplacement réussit, avant les messages du canal réservé.
    context.voice.moderate(order).await?;
    if guest {
        crate::view::refresh(context, target).await?;
    }
    Ok(())
}

/// `remove_from_voice` (F111) : un admin sort un utilisateur du vocal ; il
/// reste connecté.
pub(crate) async fn remove_user(
    context: &Context,
    caller: Caller,
    target: UserId,
) -> Result<(), ErrorCode> {
    rights::authorize_voice_moderation(caller.role, caller.user_id, target)?;
    context.voice.moderate(Moderation::Remove(target)).await
}

/// `leave_voice` : sans effet hors du vocal.
pub(crate) async fn leave(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    context
        .voice
        .leave(caller.user_id, VoiceLeaveReason::Left)
        .await
}

/// `set_self_voice` (F140) : pour tous les rôles, seulement en vocal
/// (`invalid_state` sinon, vérifié par le relais). Ce n'est qu'un
/// affichage : rien n'est coupé par le serveur.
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

/// `sdp_offer` du client. Pour la session `screen`, la réponse SDP lui est
/// envoyée par le registre, comme celle de la session vocale.
pub(crate) async fn offer(
    context: &Context,
    caller: Caller,
    session: MediaSession,
    sdp: SessionDescription,
) -> Result<(), ErrorCode> {
    let who = caller.participant();
    match session {
        MediaSession::Voice => context.voice.offer(who, caller.local_ip, sdp).await,
        MediaSession::Screen => {
            let answer = context
                .voice
                .screen_offer(who, caller.local_ip, sdp)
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

/// `sdp_answer` du client. Le serveur ne fait jamais d'offre dans la
/// session `screen` : une réponse y est hors d'état.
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

/// `ice_candidate` du client.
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
