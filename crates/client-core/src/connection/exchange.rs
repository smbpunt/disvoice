//! Requête et réponse : envoie un message, attend son `ack` ou son erreur,
//! et garde de côté les événements reçus entre-temps pour `next_message`.

use std::collections::VecDeque;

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

    /// Retire le premier message reçu que `extract` accepte (déjà mis de
    /// côté ou à venir) et rend ce qu'il en tire ; `extract` rend les autres
    /// messages intacts (en boîte), qui restent disponibles pour
    /// `next_message`.
    pub(crate) async fn take_message<T, F>(&mut self, extract: F) -> Result<T, ConnectionError>
    where
        F: Fn(ServerMessage) -> Result<T, Box<ServerMessage>>,
    {
        let mut kept = VecDeque::with_capacity(self.pending.len());
        let mut found = None;
        while let Some(message) = self.pending.pop_front() {
            match found {
                Some(_) => kept.push_back(message),
                None => match extract(message) {
                    Ok(value) => found = Some(value),
                    Err(message) => kept.push_back(*message),
                },
            }
        }
        self.pending = kept;
        if let Some(value) = found {
            return Ok(value);
        }
        loop {
            match extract(self.channel.receive().await?) {
                Ok(value) => return Ok(value),
                Err(message) => self.pending.push_back(*message),
            }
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
