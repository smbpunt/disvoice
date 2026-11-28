//! Traitement des messages d'une session authentifiée.
//!
//! Le `match` est exhaustif et sans joker : un nouveau message du protocole
//! oblige à décider ici de son traitement.

use std::net::IpAddr;

use disvoice_protocol::{AdminToken, ClientMessage, ErrorCode, Role, UserId};

use super::{Context, internal};
use crate::auth::admin_token::{RedeemError, redeem};
use crate::layout;
use crate::rights::{HistoryFloor, Viewer};
use crate::voice::Participant;
use crate::voice::requests as voice;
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
    pub(crate) fn viewer(self) -> Viewer {
        Viewer {
            role: self.role,
            history_floor: self.history_floor,
        }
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
        | ClientMessage::SetChannelAudience { .. }) => {
            layout::handle(context, caller, message).await
        }
        ClientMessage::JoinVoice { channel_id } => voice::join(context, caller, channel_id).await,
        ClientMessage::LeaveVoice => voice::leave(context, caller).await,
        ClientMessage::SdpOffer { sdp } => voice::offer(context, caller, sdp).await,
        ClientMessage::SdpAnswer { sdp } => voice::answer(context, caller, sdp).await,
        ClientMessage::IceCandidate { candidate } => {
            voice::candidate(context, caller, candidate).await
        }
        ClientMessage::SetSpeaking { state } => voice::speaking(context, caller, state).await,
        ClientMessage::SendMessage { channel_id, body } => {
            chat::send(context, caller, channel_id, body).await
        }
        ClientMessage::EditMessage { message_id, body } => {
            chat::edit(context, caller, message_id, body).await
        }
        ClientMessage::DeleteMessage { message_id } => {
            chat::delete(context, caller, message_id).await
        }
        ClientMessage::FetchHistory { channel_id, before } => {
            chat::history(context, caller, channel_id, before).await
        }
        ClientMessage::MarkRead {
            channel_id,
            message_id,
        } => chat::mark_read(context, caller, channel_id, message_id).await,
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
