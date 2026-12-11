//! Source of GIFs of the tests: GIFs kept in memory, with cursors of its
//! own (numbers of a table of the places it gave), so that the code that
//! calls a source is shown to work with another than the library.

use std::sync::{Mutex, PoisonError};

use disvoice_protocol::{FileSize, GifCursor, GifId, GifItem, GifName, PixelSize, SearchQuery};
use sha2::{Digest, Sha256};

use super::source::{GifContent, GifSource, SourceError, SourcePage};
use crate::files::BlobHash;

/// A GIF of the test source.
#[derive(Debug, Clone)]
struct TestGif {
    content: GifContent,
    sends: u64,
}

/// What a cursor of the test source stands for: a listing (`None`: the
/// most sent) and the place after which it resumes.
type Mark = (Option<String>, u64, String);

/// The source of the tests.
#[derive(Debug, Default)]
pub(crate) struct TestSource {
    gifs: Mutex<Vec<TestGif>>,
    marks: Mutex<Vec<Mark>>,
}

fn content_hash(text: &str) -> BlobHash {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    BlobHash::finish(hasher)
}

impl TestSource {
    /// Adds a GIF named `name`, sent `sends` times.
    pub(crate) fn add(&self, name: &str, sends: u64) -> GifId {
        let mut gifs = self.gifs.lock().unwrap_or_else(PoisonError::into_inner);
        let id = GifId::new(format!("t{:04}", gifs.len())).unwrap();
        gifs.push(TestGif {
            content: GifContent {
                item: GifItem {
                    id: id.clone(),
                    name: GifName::new(name).unwrap(),
                    size: FileSize::new(10).unwrap(),
                    width: PixelSize::new(4).unwrap(),
                    height: PixelSize::new(3).unwrap(),
                },
                file: content_hash(id.as_str()),
                thumbnail: content_hash(&format!("{}-thumbnail", id.as_str())),
            },
            sends,
        });
        id
    }

    /// Removes a GIF.
    pub(crate) fn remove(&self, id: &GifId) {
        let mut gifs = self.gifs.lock().unwrap_or_else(PoisonError::into_inner);
        gifs.retain(|gif| gif.content.item.id != *id);
    }

    /// Place after which a cursor of listing `query` resumes.
    fn resume(&self, query: &Option<String>, cursor: GifCursor) -> Result<Mark, SourceError> {
        let marks = self.marks.lock().unwrap_or_else(PoisonError::into_inner);
        let number = cursor
            .as_str()
            .strip_prefix('c')
            .ok_or(SourceError::Cursor)?;
        let index: usize = number.parse().map_err(|_| SourceError::Cursor)?;
        let mark = marks.get(index).cloned().ok_or(SourceError::Cursor)?;
        match mark.0 == *query {
            true => Ok(mark),
            false => Err(SourceError::Cursor),
        }
    }

    /// Cursor that resumes listing `query` after `gif`.
    fn mark(&self, query: Option<String>, gif: &TestGif) -> GifCursor {
        let mut marks = self.marks.lock().unwrap_or_else(PoisonError::into_inner);
        marks.push((query, gif.sends, gif.content.item.id.as_str().to_owned()));
        GifCursor::new(format!("c{}", marks.len() - 1)).unwrap()
    }

    fn list(
        &self,
        query: Option<String>,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        let after = cursor
            .map(|cursor| self.resume(&query, cursor))
            .transpose()?;
        let mut gifs = self
            .gifs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        gifs.sort_by(|a, b| {
            let by_id = || a.content.item.id.as_str().cmp(b.content.item.id.as_str());
            b.sends.cmp(&a.sends).then_with(by_id)
        });
        let later = |gif: &TestGif| {
            after.as_ref().is_none_or(|(_, sends, id)| {
                let own = gif.content.item.id.as_str();
                gif.sends < *sends || (gif.sends == *sends && own > id.as_str())
            })
        };
        let matching = |gif: &TestGif| {
            let name = gif.content.item.name.as_str();
            query
                .as_deref()
                .is_none_or(|query| disvoice_text::matches(query, name))
        };
        let found: Vec<TestGif> = gifs
            .into_iter()
            .filter(|g| later(g) && matching(g))
            .collect();
        let next = (found.len() > limit).then(|| self.mark(query, &found[limit - 1]));
        let items = found
            .into_iter()
            .take(limit)
            .map(|gif| gif.content.item)
            .collect();
        Ok(SourcePage { items, next })
    }
}

impl GifSource for TestSource {
    async fn popular(
        &self,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        self.list(None, cursor, limit)
    }

    async fn search(
        &self,
        query: SearchQuery,
        cursor: Option<GifCursor>,
        limit: usize,
    ) -> Result<SourcePage, SourceError> {
        self.list(Some(query.as_str().to_owned()), cursor, limit)
    }

    async fn get(&self, id: GifId) -> Result<Option<GifContent>, SourceError> {
        let gifs = self.gifs.lock().unwrap_or_else(PoisonError::into_inner);
        let found = gifs.iter().find(|gif| gif.content.item.id == id);
        Ok(found.map(|gif| gif.content.clone()))
    }
}
