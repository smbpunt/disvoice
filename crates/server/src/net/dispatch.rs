//! Traitement des messages d'une session authentifiée.
//!
//! Le `match` est exhaustif et sans joker : un nouveau message du protocole
//! oblige à décider ici de son traitement.

use std::net::IpAddr;

use disvoice_protocol::{AdminToken, ClientMessage, ErrorCode, Role, UserId};

use super::{Context, internal};
use crate::auth::admin_token::{RedeemError, redeem};
use crate::chat::{pins, reactions};
use crate::layout;
use crate::rights::{HistoryFloor, Viewer};
use crate::voice::Participant;
use crate::voice::requests as voice;
use crate::voice::share_requests as share;
use crate::{administration, chat, moderation, provisioning};

/// Ce que la session sait de son utilisateur.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caller {
    /// Utilisateur de la session.
    pub(crate) user_id: UserId,
    /// Rôle courant.
    pub(crate) role: Role,
    /// Plancher d'historique (F54).
    pub(crate) history_floor: HistoryFloor,
    /// Numéro de la session dans le registre.
    pub(crate) serial: u64,
    /// Adresse du serveur vue par le client (candidat ICE annoncé).
    pub(crate) local_ip: IpAddr,
}

impl Caller {
    /// Ce que l'appelant a le droit de voir.
    /// Sans invitation dans un canal réservé (F110) : celle-ci est tenue
    /// par le registre (`HubHandle::session_of`).
    pub(crate) fn viewer(self) -> Viewer {
        Viewer::new(self.role, self.history_floor)
    }

    /// Session de l'appelant, vue par le vocal.
    pub(crate) fn participant(self) -> Participant {
        Participant {
            user: self.user_id,
            serial: self.serial,
        }
    }
}

/// Traite un message ; une erreur est renvoyée au client avec le numéro de
/// sa requête.
pub(crate) async fn dispatch(
    context: &Context,
    caller: Caller,
    message: ClientMessage,
) -> Result<(), ErrorCode> {
    match message {
        ClientMessage::Auth { .. } => Err(ErrorCode::AlreadyAuthenticated),
        ClientMessage::RedeemAdminToken { token } => {
            redeem_admin_token(context, caller, token).await
        }
        message @ (ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. }
        | ClientMessage::SetChannelHistory { .. }
        | ClientMessage::SetChannelAudience { .. }
        | ClientMessage::SetChannelShare { .. }
        | ClientMessage::SetChannelFormatting { .. }) => {
            layout::handle(context, caller, message).await
        }
        ClientMessage::JoinVoice {
            channel_id,
            self_voice,
        } => voice::join(context, caller, channel_id, self_voice).await,
        ClientMessage::LeaveVoice => voice::leave(context, caller).await,
        ClientMessage::SetSelfVoice { state } => voice::self_voice(context, caller, state).await,
        ClientMessage::SdpOffer { session, sdp } => {
            voice::offer(context, caller, session, sdp).await
        }
        ClientMessage::SdpAnswer { session, sdp } => {
            voice::answer(context, caller, session, sdp).await
        }
        ClientMessage::IceCandidate { session, candidate } => {
            voice::candidate(context, caller, session, candidate).await
        }
        ClientMessage::SetSpeaking { state } => voice::speaking(context, caller, state).await,
        ClientMessage::ServerMute { user_id, state } => {
            moderation::server_mute(context, caller, user_id, state).await
        }
        ClientMessage::MoveVoice {
            user_id,
            channel_id,
        } => voice::move_user(context, caller, user_id, channel_id).await,
        ClientMessage::RemoveFromVoice { user_id } => {
            voice::remove_user(context, caller, user_id).await
        }
        ClientMessage::StartShare { source, audio } => {
            share::start(context, caller, source, audio).await
        }
        ClientMessage::StopShare { user_id } => share::stop(context, caller, user_id).await,
        ClientMessage::WatchShare { user_id } => share::watch(context, caller, user_id).await,
        ClientMessage::UnwatchShare => share::unwatch(context, caller).await,
        ClientMessage::SendMessage {
            channel_id,
            body,
            reply_to,
        } => chat::send(context, caller, channel_id, body, reply_to).await,
        ClientMessage::EditMessage { message_id, body } => {
            chat::edit(context, caller, message_id, body).await
        }
        ClientMessage::DeleteMessage { message_id } => {
            chat::delete(context, caller, message_id).await
        }
        ClientMessage::FetchHistory { channel_id, anchor } => {
            chat::history(context, caller, channel_id, anchor).await
        }
        ClientMessage::MarkRead {
            channel_id,
            message_id,
        } => chat::mark_read(context, caller, channel_id, message_id).await,
        ClientMessage::AddReaction { message_id, emoji } => {
            reactions::add(context, caller, message_id, emoji).await
        }
        ClientMessage::RemoveReaction { message_id, emoji } => {
            reactions::remove(context, caller, message_id, emoji).await
        }
        ClientMessage::ClearReaction { message_id, emoji } => {
            reactions::clear(context, caller, message_id, emoji).await
        }
        ClientMessage::FetchReactors { message_id, emoji } => {
            reactions::reactors(context, caller, message_id, emoji).await
        }
        ClientMessage::PinMessage { message_id } => {
            pins::pin_message(context, caller, message_id).await
        }
        ClientMessage::UnpinMessage { message_id } => {
            pins::unpin_message(context, caller, message_id).await
        }
        ClientMessage::FetchPins { channel_id, before } => {
            pins::fetch_pins(context, caller, channel_id, before).await
        }
        ClientMessage::SearchMessages { .. } => Err(not_delivered_yet()),
        ClientMessage::Kick { user_id } => moderation::kick(context, caller, user_id).await,
        ClientMessage::Ban { user_id, duration } => {
            moderation::ban(context, caller, user_id, duration).await
        }
        ClientMessage::Unban { public_key } => moderation::unban(context, caller, public_key).await,
        ClientMessage::SetRole { user_id, role } => {
            moderation::set_role(context, caller, user_id, role).await
        }
        ClientMessage::SetServerName { name } => {
            administration::set_server_name(context, caller, name).await
        }
        ClientMessage::SetServerPassword { password } => {
            administration::set_server_password(context, caller, password).await
        }
        ClientMessage::GetConfig => provisioning::get_config(context, caller).await,
        ClientMessage::PlanConfig {
            toml,
            base_revision,
        } => provisioning::plan_config(context, caller, toml, base_revision).await,
        ClientMessage::ApplyConfig {
            toml,
            base_revision,
            deletions,
        } => provisioning::apply_config(context, caller, toml, base_revision, deletions).await,
    }
}

/// Requête du protocole 5 que le serveur ne traite pas encore : recherche
/// (T64). Elle répond `invalid_state`, comme le dit « Ordre de livraison »
/// de `PROTOCOL.md`.
fn not_delivered_yet() -> ErrorCode {
    ErrorCode::InvalidState
}

/// F42 : le premier qui saisit le jeton devient admin.
async fn redeem_admin_token(
    context: &Context,
    caller: Caller,
    token: AdminToken,
) -> Result<(), ErrorCode> {
    let user_id = caller.user_id;
    let now = context.clock.now();
    let result = context
        .database
        .call(move |store| redeem(store, user_id, &token, now))
        .await
        .map_err(internal)?;
    match result {
        Ok(()) => {
            tracing::info!("utilisateur {user_id} devenu admin par le jeton du premier démarrage");
            crate::view::change_role(context, user_id, Role::Admin).await
        }
        Err(RedeemError::Invalid) => Err(ErrorCode::InvalidAdminToken),
        Err(RedeemError::Store(error)) => Err(internal(error)),
    }
}
