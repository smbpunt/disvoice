//! Tools for the search tests: a results page requested from the
//! server, and what is looked at in it.

#![allow(dead_code)]

use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, HistoryState, MAX_PAGE_BYTES, MessageId,
    SearchQuery, SearchScope, ServerMessage,
};

use crate::policy_common::ask;
use crate::support::wait_for;

/// "Whole server".
pub const SERVER: SearchScope = SearchScope::Server;

/// "This channel".
pub fn channel(channel_id: ChannelId) -> SearchScope {
    SearchScope::Channel { channel_id }
}

/// Results page: messages (from newest to oldest) and state.
pub type Results = (Vec<ChatMessage>, HistoryState);

fn is_page(message: &ServerMessage) -> bool {
    matches!(message, ServerMessage::SearchResults { .. })
}

/// Sends `search_messages` and returns the page received, or the refusal; its frame
/// fits in `MAX_PAGE_BYTES`, and a refusal is not preceded by any page.
/// The page goes through the session queue, like `pins` and `reactors`:
/// in practice it arrives right after the `ack` (see `PROTOCOL.md`).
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
    assert!(early.len() <= 1, "only one page per request");
    if let Err(error) = answer {
        assert!(early.is_empty(), "page sent despite the refusal {error:?}");
        return Err(error);
    }
    let page = match early.pop() {
        Some(page) => page,
        None => wait_for(connection, is_page).await,
    };
    let bytes = serde_json::to_vec(&page).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} bytes");
    match page {
        ServerMessage::SearchResults { messages, state } => Ok((messages, state)),
        other => unreachable!("{other:?}"),
    }
}

/// First page, which must be accepted.
pub async fn first_page(connection: &mut Connection, scope: SearchScope, text: &str) -> Results {
    search(connection, scope, text, None).await.unwrap()
}

/// Texts of the results, from newest to oldest.
pub fn bodies(messages: &[ChatMessage]) -> Vec<&str> {
    messages
        .iter()
        .map(|message| message.content.as_text().unwrap().body_text())
        .collect()
}

/// Identifiers of the results, from newest to oldest.
pub fn ids(messages: &[ChatMessage]) -> Vec<MessageId> {
    messages.iter().map(|message| message.id).collect()
}
