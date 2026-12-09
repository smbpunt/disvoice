//! Outils des tests de recherche : une page de résultats demandée au
//! serveur, et ce qu'on en regarde.

#![allow(dead_code)]

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, HistoryState, MAX_PAGE_BYTES, MessageId,
    SearchQuery, SearchScope, ServerMessage,
};

use crate::policy_common::ask;
use crate::support::wait_for;

/// « Tout le serveur ».
pub const SERVER: SearchScope = SearchScope::Server;

/// « Ce canal ».
pub fn channel(channel_id: ChannelId) -> SearchScope {
    SearchScope::Channel { channel_id }
}

/// Page de résultats : messages (du plus récent au plus ancien) et état.
pub type Results = (Vec<ChatMessage>, HistoryState);

fn is_page(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::SearchResults { .. })
}

/// Envoie `search_messages` et rend la page reçue, ou le refus ; sa trame
/// tient dans `MAX_PAGE_BYTES`, et un refus n'est précédé d'aucune page.
/// La page part par la file de la session, comme `pins` et `reactors` :
/// elle arrive en pratique juste après l'`ack` (voir `PROTOCOL.md`).
pub async fn search(
    connection: &mut Connection,
    scope: SearchScope,
    text: &str,
    before: Option<MessageId>,
) -> Result<Results, ErrorCode> {
    let query = SearchQuery::new(text).unwrap();
    let request = ClientMessage::SearchMessages {
        scope,
        query,
        before,
    };
    let (answer, received) = ask(connection, request).await;
    let mut early: Vec<ServerMessage> = received.into_iter().filter(is_page).collect();
    assert!(early.len() <= 1, "une seule page par requête");
    if let Err(error) = answer {
        assert!(early.is_empty(), "page envoyée malgré le refus {error:?}");
        return Err(error);
    }
    let page = match early.pop() {
        Some(page) => page,
        None => wait_for(connection, is_page).await,
    };
    let bytes = serde_json::to_vec(&page).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} octets");
    match page {
        ServerMessage::SearchResults { messages, state } => Ok((messages, state)),
        other => unreachable!("{other:?}"),
    }
}

/// Première page, qui doit être acceptée.
pub async fn first_page(connection: &mut Connection, scope: SearchScope, text: &str) -> Results {
    search(connection, scope, text, None).await.unwrap()
}

/// Textes des résultats, du plus récent au plus ancien.
pub fn bodies(messages: &[ChatMessage]) -> Vec<&str> {
    messages
        .iter()
        .map(|message| message.body.as_str())
        .collect()
}

/// Identifiants des résultats, du plus récent au plus ancien.
pub fn ids(messages: &[ChatMessage]) -> Vec<MessageId> {
    messages.iter().map(|message| message.id).collect()
}
