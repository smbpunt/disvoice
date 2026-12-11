//! The code that calls the source of GIFs (F250, F254): a page of
//! `fetch_gifs`, the GIF that `send_gif` or a download asks for. It knows
//! the trait only: neither the database, nor the rights, nor the quotas,
//! which those who send the GIF apply as for any file.

use disvoice_protocol::{ErrorCode, GIF_PAGE_SIZE, GifCursor, GifId, SearchQuery};

use super::source::{GifContent, GifSource, SourceError, SourcePage};
use crate::net::internal;

/// What a refusal of the source answers: an unreadable or foreign cursor is
/// a malformed request.
fn refused(error: SourceError) -> ErrorCode {
    match error {
        SourceError::Cursor => ErrorCode::MalformedMessage,
        SourceError::Unavailable(reason) => internal(reason),
    }
}

/// A page of `GIF_PAGE_SIZE` GIFs at most: the most sent without `query`,
/// those whose name matches it otherwise, after `cursor`.
pub(crate) async fn page<G: GifSource>(
    source: &G,
    query: Option<SearchQuery>,
    cursor: Option<GifCursor>,
) -> Result<SourcePage, ErrorCode> {
    let page = match query {
        None => source.popular(cursor, GIF_PAGE_SIZE).await,
        Some(query) => source.search(query, cursor, GIF_PAGE_SIZE).await,
    };
    page.map_err(refused)
}

/// The GIF `id`; `not_found` if the source does not know it.
pub(crate) async fn pick<G: GifSource>(source: &G, id: GifId) -> Result<GifContent, ErrorCode> {
    source
        .get(id)
        .await
        .map_err(refused)?
        .ok_or(ErrorCode::NotFound)
}
