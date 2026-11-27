//! Outils communs aux tests des canaux, du chat et de la modération.

#![allow(dead_code)]

use std::time::Duration;

use disvoice_client_core::{Connection, ConnectionError};
use disvoice_protocol::{ErrorCode, ServerMessage};

/// Délai maximal d'attente d'un événement.
pub const EVENT_TIMEOUT: Duration = Duration::from_secs(5);

/// Attend le prochain message qui vérifie `wanted`, en ignorant les autres.
pub async fn wait_for<F>(connection: &mut Connection, wanted: F) -> ServerMessage
where
    F: Fn(&ServerMessage) -> bool,
{
    let waiting = async {
        loop {
            let message = connection.next_message().await.expect("message du serveur");
            if wanted(&message) {
                return message;
            }
        }
    };
    tokio::time::timeout(EVENT_TIMEOUT, waiting)
        .await
        .expect("événement attendu dans le délai")
}

/// Code d'erreur d'une requête refusée.
pub fn rejection<T: std::fmt::Debug>(result: Result<T, ConnectionError>) -> ErrorCode {
    match result {
        Err(ConnectionError::Rejected(code)) => code,
        other => panic!("refus attendu, reçu {other:?}"),
    }
}
