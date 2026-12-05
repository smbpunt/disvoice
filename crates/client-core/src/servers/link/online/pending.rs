//! Requêtes envoyées dont la connexion attend la réponse : requêtes du
//! gestionnaire (dont `set_server_password`, F133), `join_voice`,
//! `set_self_voice` (F140) et signalisation vocale.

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
    /// `set_self_voice` (F140) : un refus (sorti du vocal entre-temps) est
    /// sans suite, l'état repart dans le prochain `join_voice`.
    SelfVoice,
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

    /// Un refus du serveur fait-il rouvrir la session vocale ? Oui pour la
    /// signalisation ; non pour `set_self_voice`, refusé seulement si l'on
    /// a quitté le vocal entre-temps : journalisé, sans suite.
    fn refusal_reopens_voice(&self) -> bool {
        match self {
            Self::Signal => true,
            Self::SelfVoice | Self::Caller(_) | Self::PasswordSet { .. } | Self::Join(_) => false,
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
            (None, _) | (Some(Pending::Signal | Pending::SelfVoice), Ok(())) => Ok(()),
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
            (Some(pending @ (Pending::Signal | Pending::SelfVoice)), Err(error)) => {
                if pending.refusal_reopens_voice() {
                    tracing::debug!("signalisation vocale refusée : {error:?}");
                    self.voice_lost().await;
                } else {
                    tracing::debug!("état micro/casque refusé : {error:?}");
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un `set_self_voice` refusé ne touche pas à la session vocale ; une
    /// signalisation refusée la rouvre.
    #[test]
    fn a_refused_self_voice_has_no_follow_up() {
        assert!(!Pending::SelfVoice.refusal_reopens_voice());
        assert!(Pending::Signal.refusal_reopens_voice());
    }
}
