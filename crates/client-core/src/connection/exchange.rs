//! Requête et réponse : envoie un message, attend son `ack` ou son erreur,
//! et garde de côté les événements reçus entre-temps pour `next_message`.

use disvoice_protocol::{ClientMessage, RequestId, ServerMessage};

use super::{Connection, ConnectionError};

/// Réponse du serveur à une requête donnée, si `message` en est une.
fn answer_to(
    request_id: RequestId,
    message: &ServerMessage,
) -> Option<Result<(), ConnectionError>> {
    if let ServerMessage::Ack { request_id: id } = message
        && *id == request_id
    {
        return Some(Ok(()));
    }
    if let ServerMessage::Error {
        request_id: Some(id),
        error,
    } = message
        && *id == request_id
    {
        return Some(Err(ConnectionError::Rejected(error.clone())));
    }
    None
}

impl Connection {
    /// Envoie une requête et attend son `ack` ; une erreur du serveur devient
    /// `ConnectionError::Rejected`.
    pub(crate) async fn request(&mut self, message: ClientMessage) -> Result<(), ConnectionError> {
        let request_id = self.send(message).await?;
        loop {
            let message = self.channel.receive().await?;
            match answer_to(request_id, &message) {
                Some(answer) => return answer,
                None => self.pending.push_back(message),
            }
        }
    }

    /// Retire et rend le premier message reçu qui vérifie `wanted`, déjà mis
    /// de côté ou à venir ; les autres restent disponibles pour `next_message`.
    pub(crate) async fn take_message<F>(
        &mut self,
        wanted: F,
    ) -> Result<ServerMessage, ConnectionError>
    where
        F: Fn(&ServerMessage) -> bool,
    {
        if let Some(index) = self.pending.iter().position(&wanted)
            && let Some(message) = self.pending.remove(index)
        {
            return Ok(message);
        }
        loop {
            let message = self.channel.receive().await?;
            if wanted(&message) {
                return Ok(message);
            }
            self.pending.push_back(message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::ErrorCode;

    #[test]
    fn only_the_matching_request_is_answered() {
        let ack = ServerMessage::Ack {
            request_id: RequestId(3),
        };
        assert!(matches!(answer_to(RequestId(3), &ack), Some(Ok(()))));
        assert!(answer_to(RequestId(4), &ack).is_none());
        let error = ServerMessage::Error {
            request_id: Some(RequestId(4)),
            error: ErrorCode::Forbidden,
        };
        assert!(matches!(
            answer_to(RequestId(4), &error),
            Some(Err(ConnectionError::Rejected(ErrorCode::Forbidden)))
        ));
        let spontaneous = ServerMessage::Error {
            request_id: None,
            error: ErrorCode::MalformedMessage,
        };
        assert!(answer_to(RequestId(4), &spontaneous).is_none());
    }
}
