//! Traitement des messages d'une session authentifiée.
//!
//! Le `match` est exhaustif et sans joker : un nouveau message du protocole
//! oblige à décider ici de son traitement.

use disvoice_protocol::{AdminToken, ClientMessage, ErrorCode, Role, UserId};

use super::{Context, internal};
use crate::auth::admin_token::{RedeemError, redeem};
use crate::layout;
use crate::rights::{Action, authorize};
use crate::{administration, chat, moderation};

/// Ce que la session sait de son utilisateur.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caller {
    /// Utilisateur de la session.
    pub(crate) user_id: UserId,
    /// Rôle courant.
    pub(crate) role: Role,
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
        | ClientMessage::SetChannelBitrate { .. }) => {
            layout::handle(context, caller, message).await
        }
        ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. }
        | ClientMessage::SetSpeaking { .. } => not_implemented(caller, Action::UseVoice),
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
        ClientMessage::SetRole { user_id, role } => {
            moderation::set_role(context, caller, user_id, role).await
        }
        ClientMessage::SetServerName { name } => {
            administration::set_server_name(context, caller, name).await
        }
        ClientMessage::SetServerPassword { password } => {
            administration::set_server_password(context, caller, password).await
        }
    }
}

/// Message reconnu mais pas encore pris en charge : les droits sont tout de
/// même vérifiés, pour qu'un membre reçoive `forbidden` dès maintenant.
fn not_implemented(caller: Caller, action: Action) -> Result<(), ErrorCode> {
    authorize(caller.role, action)?;
    Err(ErrorCode::NotImplemented)
}

/// F42 : le premier qui saisit le jeton devient admin.
async fn redeem_admin_token(
    context: &Context,
    caller: Caller,
    token: AdminToken,
) -> Result<(), ErrorCode> {
    let user_id = caller.user_id;
    let result = context
        .database
        .call(move |store| redeem(store, user_id, &token))
        .await
        .map_err(internal)?;
    match result {
        Ok(()) => {
            tracing::info!("utilisateur {user_id} devenu admin par le jeton du premier démarrage");
            context
                .hub
                .set_role(user_id, Role::Admin)
                .await
                .map_err(internal)
        }
        Err(RedeemError::Invalid) => Err(ErrorCode::InvalidAdminToken),
        Err(RedeemError::Store(error)) => Err(internal(error)),
    }
}
