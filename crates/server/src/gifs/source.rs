//! Source of GIFs (F250, F254): the trait through which the GIFs are listed,
//! searched and obtained, defined here, on the consumer side. It only takes
//! and returns GIF types: an opaque identifier, a name, dimensions, a cursor
//! and a reference to the content. Rights, quotas and the database are not
//! its business, nor that of the code that calls it: whoever sends a GIF
//! applies them, as for any file.
//!
//! Two implementations: the library of the server (`library`) and the one
//! of the tests. This is the deliberate exception of `docs/v1.6/spec.md`
//! § 4 to "no anticipated abstraction", and it stops here.

use std::future::Future;

use disvoice_protocol::{GifCursor, GifId, GifItem, SearchQuery};

use crate::files::BlobHash;

/// One page of GIFs, in the order of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourcePage {
    /// The GIFs of the page.
    pub(crate) items: Vec<GifItem>,
    /// Cursor of the next page; `None` when there is no more.
    pub(crate) next: Option<GifCursor>,
}

/// A GIF and where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GifContent {
    /// What the clients see of it.
    pub(crate) item: GifItem,
    /// Content of the GIF.
    pub(crate) file: BlobHash,
    /// Content of its fixed thumbnail.
    pub(crate) thumbnail: BlobHash,
}

/// Why a source does not answer.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SourceError {
    /// The cursor is not one of this source for this listing: unreadable,
    /// stale, or given by another search.
    #[error("unreadable cursor")]
    Cursor,
    /// The source failed.
    #[error("GIF source unavailable: {0}")]
    Unavailable(String),
}

/// Where the GIFs come from.
pub(crate) trait GifSource: Send + Sync {
    /// At most `limit` GIFs, the most sent first, after `cursor`.
    fn popular(
        &self,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> impl Future<Output = Result<SourcePage, SourceError>> + Send;

    /// At most `limit` GIFs whose name matches `query` by the rule of the
    /// search (F221), after `cursor`.
    fn search(
        &self,
        query: SearchQuery,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> impl Future<Output = Result<SourcePage, SourceError>> + Send;

    /// The GIF `id`; `None` if the source does not know it (any more).
    fn get(
        &self,
        id: GifId,
    ) -> impl Future<Output = Result<Option<GifContent>, SourceError>> + Send;
}
