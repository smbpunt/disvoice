//! Requêtes envoyées dont la connexion attend la réponse : requêtes du
//! gestionnaire (dont `set_server_password`, F133), `join_voice` et
//! signalisation vocale.

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, RequestId, ServerPassword};
use tokio::sync::oneshot;

use super::Online;
use crate::connection::ConnectionError;
use crate::servers::events::RequestError;

/// Requête envoyée dont on attend la réponse.
pub(super) enum Pending {
    /// Requête du gestionnaire : la réponse lui revient.
    Caller(oneshot::Sender<Result<(), RequestError>>),
    /// `set_server_password` du gestionnaire : accepté, ce mot de passe
    /// remplace celui de la connexion (F133).
    PasswordSet {
        reply: oneshot::Sender<Result<(), RequestError>>,
        password: Option<ServerPassword>,
    },
    /// `join_voice` vers ce canal.
    Join(ChannelId),
    /// Signalisation (offre, réponse SDP, départ) : seul un refus compte.
    Signal,
}

impl Pending {
    /// Attente d'une requête du gestionnaire.
    pub(super) fn for_request(
        message: &ClientMessage,
        reply: oneshot::Sender<Result<(), RequestError>>,
    ) -> Self {
        if let ClientMessage::SetServerPassword { password } = message {
            Self::PasswordSet {
                reply,
                password: password.clone(),
            }
        } else {
            Self::Caller(reply)
        }
    }
}

impl Online<'_> {
    /// Réponse du serveur à une requête envoyée.
    pub(super) async fn answered(
        &mut self,
        request_id: RequestId,
        result: Result<(), ErrorCode>,
    ) -> Result<(), ConnectionError> {
        match (self.pending.remove(&request_id), result) {
            (None, _) | (Some(Pending::Signal), Ok(())) => Ok(()),
            (Some(Pending::Caller(reply)), result) => {
                let _ = reply.send(result.map_err(RequestError::Rejected));
                Ok(())
            }
            (Some(Pending::PasswordSet { reply, password }), result) => {
                if result.is_ok() {
                    self.link.password_set(password);
                }
                let _ = reply.send(result.map_err(RequestError::Rejected));
                Ok(())
            }
            (Some(Pending::Join(_)), Ok(())) => Ok(()),
            (Some(Pending::Join(channel)), Err(error)) => {
                self.join_refused(channel, error).await;
                Ok(())
            }
            (Some(Pending::Signal), Err(error)) => {
                tracing::debug!("signalisation vocale refusée : {error:?}");
                self.voice_lost().await;
                Ok(())
            }
        }
    }
}
