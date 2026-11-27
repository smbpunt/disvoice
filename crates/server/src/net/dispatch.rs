//! Traitement des messages d'une session authentifiée.
//!
//! Le `match` est exhaustif et sans joker : un nouveau message du protocole
//! oblige à décider ici de son traitement.

use disvoice_protocol::{AdminToken, ClientMessage, ErrorCode, Role, UserId};

use super::{Context, internal};
use crate::auth::admin_token::{RedeemError, redeem};
use crate::rights::{Action, authorize};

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
        ClientMessage::CreateCategory { .. }
        | ClientMessage::RenameCategory { .. }
        | ClientMessage::MoveCategory { .. }
        | ClientMessage::DeleteCategory { .. }
        | ClientMessage::CreateChannel { .. }
        | ClientMessage::RenameChannel { .. }
        | ClientMessage::MoveChannel { .. }
        | ClientMessage::DeleteChannel { .. }
        | ClientMessage::SetChannelBitrate { .. } => {
            not_implemented(caller, Action::ManageChannels)
        }
        ClientMessage::JoinVoice { .. }
        | ClientMessage::LeaveVoice
        | ClientMessage::SdpOffer { .. }
        | ClientMessage::SdpAnswer { .. }
        | ClientMessage::IceCandidate { .. }
        | ClientMessage::SetSpeaking { .. } => not_implemented(caller, Action::UseVoice),
        ClientMessage::SendMessage { .. }
        | ClientMessage::FetchHistory { .. }
        | ClientMessage::MarkRead { .. } => not_implemented(caller, Action::Chat),
        // Le droit dépend de l'auteur du message, connu après lecture en base.
        ClientMessage::EditMessage { .. } | ClientMessage::DeleteMessage { .. } => {
            Err(ErrorCode::NotImplemented)
        }
        ClientMessage::Kick { .. } | ClientMessage::Ban { .. } => {
            not_implemented(caller, Action::Moderate)
        }
        ClientMessage::SetRole { .. } => not_implemented(caller, Action::ManageRoles),
        ClientMessage::SetServerName { .. } | ClientMessage::SetServerPassword { .. } => {
            not_implemented(caller, Action::ManageServer)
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
