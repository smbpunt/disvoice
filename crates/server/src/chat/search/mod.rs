//! Recherche dans les messages (F220 à F224) : une page de résultats au
//! seul demandeur, calculée dans le thread de la base, jamais dans une
//! tâche Tokio. Rien n'est diffusé ni marqué comme lu.

pub(crate) mod store;

use disvoice_protocol::{ErrorCode, MessageId, SearchQuery, SearchScope, ServerMessage};

pub(crate) use store::SearchReader;

use super::{run, send_to_caller, viewer_of};
use crate::net::Context;
use crate::net::dispatch::Caller;

/// `search_messages` : envoie la page (`search_results`) au seul
/// demandeur, avec ses droits du moment (rôle courant, invitation).
pub(crate) async fn search_messages(
    context: &Context,
    caller: Caller,
    scope: SearchScope,
    query: SearchQuery,
    before: Option<MessageId>,
) -> Result<(), ErrorCode> {
    let viewer = viewer_of(context, caller).await?;
    let found = run(context, move |db| {
        store::search(db, viewer, scope, &query, before)
    })
    .await?;
    let page = ServerMessage::SearchResults {
        messages: found.messages,
        state: found.state,
    };
    send_to_caller(context, caller, page).await
}
