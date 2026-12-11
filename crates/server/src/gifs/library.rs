//! The library of the server as a source of GIFs (F248 to F250): its GIFs
//! are rows of the database, listed the most sent first, searched by name
//! with the rule of the search (F221), and paged by cursors of its own
//! (`cursor`). This is the only source that knows the database.

use disvoice_protocol::{GifCursor, GifId, GifItem, SearchQuery};
use disvoice_text::Query;

use super::cursor::{Listing, Position};
use super::source::{GifContent, GifSource, SourceError, SourcePage};
use crate::storage::{Database, StoreError};

/// A GIF of the library with its number of sends: its place in the pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ranked {
    /// What the clients see of it.
    pub(crate) item: GifItem,
    /// Its number of sends.
    pub(crate) sends: u64,
}

/// The GIF library of the server.
#[derive(Clone)]
pub(crate) struct Library {
    database: Database,
}

impl Library {
    /// The library kept in `database`.
    pub(crate) fn new(database: Database) -> Self {
        Self { database }
    }

    /// At most `limit` GIFs of `listing` after `cursor`, those whose name
    /// matches `query` if there is one.
    async fn list(
        &self,
        listing: Listing,
        query: Option<Query>,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        let after = match cursor {
            Some(cursor) => Some(listing.resume(&cursor).ok_or(SourceError::Cursor)?),
            None => None,
        };
        let wanted = limit.saturating_add(1);
        let rows = self
            .database
            .call(move |db| db.library_page(after.as_ref(), query.as_ref(), wanted))
            .await
            .map_err(unavailable)?
            .map_err(unavailable)?;
        Ok(page_of(&listing, rows, limit))
    }
}

fn unavailable(error: StoreError) -> SourceError {
    SourceError::Unavailable(error.to_string())
}

/// The first `limit` rows, and the cursor after the last if there are more.
fn page_of(listing: &Listing, mut rows: Vec<Ranked>, limit: usize) -> SourcePage {
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = match (more, rows.last()) {
        (true, Some(last)) => listing.cursor(&Position {
            sends: last.sends,
            id: last.item.id.clone(),
        }),
        (true, None) | (false, _) => None,
    };
    SourcePage {
        items: rows.into_iter().map(|row| row.item).collect(),
        next,
    }
}

impl GifSource for Library {
    async fn popular(
        &self,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        self.list(Listing::popular(), None, cursor, limit).await
    }

    async fn search(
        &self,
        query: SearchQuery,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        let query = Query::new(query.as_str());
        let listing = Listing::search(&query);
        self.list(listing, Some(query), cursor, limit).await
    }

    async fn get(&self, id: GifId) -> Result<Option<GifContent>, SourceError> {
        self.database
            .call(move |db| db.library_gif(&id))
            .await
            .map_err(unavailable)?
            .map_err(unavailable)
    }
}
