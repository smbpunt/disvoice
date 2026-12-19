//! Search in messages (F220 to F224): a page of results to the
//! requester alone, computed on the database thread, never in a
//! Tokio task. Nothing is broadcast or marked as read.

pub(crate) mod store;

use disvoice_protocol::{ErrorCode, MessageId, SearchQuery, SearchScope, ServerMessage};

pub(crate) use store::SearchReader;

use super::{current_requester, run, send_to_caller};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// `search_messages`: sends the page (`search_results`) to the
/// requester alone, with their current rights (current role, invitation).
pub(crate) async fn search_messages(
    context: &Context,
    caller: Caller,
    scope: SearchScope,
    query: SearchQuery,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let requester = current_requester(context, caller).await?;
    let found = run(context, move |db| {
        store::search(db, requester, scope, &query, before)
    })
    .await?;
    let page = ServerMessage::SearchResults {
        messages: found.messages,
        state: found.state,
    };
    send_to_caller(context, caller, page).await
}
