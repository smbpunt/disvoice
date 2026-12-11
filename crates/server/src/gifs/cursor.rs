//! Cursors of the pages of the library of the server (F250): the place of
//! the last GIF given (its number of sends and its identifier, the order of
//! the pages), and the listing they belong to. A page after a cursor starts
//! right after that place: a GIF added or removed between two pages neither
//! repeats nor hides another. Pure logic; the clients see an opaque text.

use disvoice_protocol::{GifCursor, GifId};
use disvoice_text::Query;
use sha2::{Digest, Sha256};

/// Bytes of the search digest kept in a cursor.
const DIGEST_BYTES: usize = 8;

/// Place of a GIF in the order of the pages: the most sent first, then by
/// identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Position {
    /// Its number of sends.
    pub(crate) sends: u64,
    /// Its identifier.
    pub(crate) id: GifId,
}

/// Which listing a cursor continues: the most sent, or one search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Listing(String);

impl Listing {
    /// The most sent.
    pub(crate) fn popular() -> Self {
        Self("p".to_owned())
    }

    /// The search of these words: a digest of its folded words, so that a
    /// cursor of a search does not continue another.
    pub(crate) fn search(query: &Query) -> Self {
        let mut hasher = Sha256::new();
        for word in query.words() {
            hasher.update(word.as_bytes());
            hasher.update([0]);
        }
        let digest = hasher.finalize();
        Self(format!("s{}", hex::encode(&digest[..DIGEST_BYTES])))
    }

    /// Cursor of the page that follows `last`.
    pub(crate) fn cursor(&self, last: &Position) -> Option<GifCursor> {
        GifCursor::new(format!("{}_{}_{}", self.0, last.sends, last.id.as_str())).ok()
    }

    /// Place where a cursor of this listing resumes; `None` for a cursor
    /// that is unreadable or of another listing.
    pub(crate) fn resume(&self, cursor: &GifCursor) -> Option<Position> {
        let mut parts = cursor.as_str().splitn(3, '_');
        let (listing, sends, id) = (parts.next()?, parts.next()?, parts.next()?);
        if listing != self.0 || !canonical_number(sends) {
            return None;
        }
        // The database counts in `i64`: beyond, no GIF was ever sent so often.
        let sends: u64 = sends.parse().ok()?;
        i64::try_from(sends).ok()?;
        Some(Position {
            sends,
            id: GifId::new(id).ok()?,
        })
    }
}

/// Most digits of a `u64`.
const MAX_DIGITS: usize = 20;

/// Decimal digits without a leading zero: one cursor per place.
fn canonical_number(text: &str) -> bool {
    let digits =
        !text.is_empty() && text.len() <= MAX_DIGITS && text.bytes().all(|b| b.is_ascii_digit());
    digits && (text == "0" || !text.starts_with('0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(sends: u64, id: &str) -> Position {
        Position {
            sends,
            id: GifId::new(id).unwrap(),
        }
    }

    #[test]
    fn a_cursor_resumes_its_own_listing_only() {
        let last = position(12, "ab12");
        let popular = Listing::popular();
        let cursor = popular.cursor(&last).unwrap();
        assert_eq!(popular.resume(&cursor), Some(last.clone()));
        let chat = Listing::search(&Query::new("Chat"));
        let accents = Listing::search(&Query::new("chât"));
        assert_eq!(chat, accents, "the same folded words");
        assert_eq!(chat.resume(&cursor), None);
        let dog = Listing::search(&Query::new("chien"));
        let cursor = chat.cursor(&last).unwrap();
        assert_eq!(chat.resume(&cursor), Some(last));
        assert_eq!(dog.resume(&cursor), None);
        assert_eq!(popular.resume(&cursor), None);
    }

    #[test]
    fn unreadable_cursors_resume_nothing() {
        let popular = Listing::popular();
        for text in ["p", "p_1", "p_x_ab", "p_01_ab", "p__ab", "p_1_", "q_1_ab"] {
            let cursor = GifCursor::new(text).unwrap();
            assert_eq!(popular.resume(&cursor), None, "{text}");
        }
        let most = GifCursor::new(format!("p_{}_ab", i64::MAX)).unwrap();
        assert_eq!(popular.resume(&most), Some(position(i64::MAX as u64, "ab")));
        let beyond = GifCursor::new(format!("p_{}_ab", i64::MAX as u64 + 1)).unwrap();
        assert_eq!(popular.resume(&beyond), None);
        assert_eq!(
            popular.resume(&GifCursor::new("p_18446744073709551615_ab").unwrap()),
            None
        );
        let zero = GifCursor::new("p_0_ab").unwrap();
        assert_eq!(popular.resume(&zero), Some(position(0, "ab")));
    }
}
