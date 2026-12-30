//! Search rule (F221) and text to index.

use std::collections::HashSet;

use crate::fold::{fold, words};

/// Minimum number of characters of a searched word (F221).
const MIN_QUERY_WORD_CHARS: usize = 2;

/// Words of a search: folded words of at least two characters, without duplicates,
/// in search order (F221).
///
/// The maximum length of a search (100 characters) is checked by the
/// protocol, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
}

impl Query {
    /// Prepares a search.
    pub fn new(query: &str) -> Self {
        let folded = fold(query);
        let mut kept: Vec<String> = Vec::new();
        for word in words(&folded) {
            if word.chars().count() >= MIN_QUERY_WORD_CHARS && !kept.iter().any(|w| w == word) {
                kept.push(word.to_owned());
            }
        }
        Self { words: kept }
    }

    /// Searched words, folded. Each contains only letters and
    /// digits, never an ASCII uppercase letter: the server can give them as
    /// they are, as prefixes, to an FTS5 table with the `ascii` tokenizer filled by
    /// [`index_text`].
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// True if the search has no usable word (« Tapez au moins deux
    /// caractères. »).
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Rule of F221: true if the search has at least one word and each one
    /// is the start of a word of the message.
    pub fn matches(&self, body: &str) -> bool {
        let folded = fold(body);
        let body_words: Vec<&str> = words(&folded).collect();
        !self.is_empty()
            && self
                .words
                .iter()
                .all(|q| body_words.iter().any(|w| is_hit(q, w)))
    }

    /// True if an already folded word starts with one of the searched words: it is
    /// the word to highlight in an excerpt.
    pub(crate) fn hits(&self, folded_word: &str) -> bool {
        self.words.iter().any(|q| is_hit(q, folded_word))
    }
}

/// A searched word finds a message word of which it is the start (F221).
fn is_hit(query_word: &str, folded_word: &str) -> bool {
    folded_word.starts_with(query_word)
}

/// Rule of F221, the only reference for search: true if `query` has at least
/// one word of two characters or more and each of its words is the start
/// of a word of `body`, ignoring case and accents.
pub fn matches(query: &str, body: &str) -> bool {
    Query::new(query).matches(body)
}

/// Rule of F321, the only reference for a search by nickname: the rule of
/// F221, or, when `query` has no word of two characters, the start of the
/// nickname, ignoring case and accents.
pub fn matches_nickname(query: &str, nickname: &str) -> bool {
    let words = Query::new(query);
    if words.is_empty() {
        fold(nickname).starts_with(fold(query.trim()).as_str())
    } else {
        words.matches(nickname)
    }
}

/// Text to index for a message: its folded words, without duplicates, in
/// order, separated by a space.
///
/// The FTS5 `ascii` tokenizer splits it back into exactly these words (no
/// ASCII character other than a lowercase letter or a digit appears in it apart from
/// spaces), so a prefix query made of the
/// [`Query::words`] finds the same messages as [`matches`].
pub fn index_text(body: &str) -> String {
    let folded = fold(body);
    let mut seen: HashSet<&str> = HashSet::new();
    let kept: Vec<&str> = words(&folded).filter(|word| seen.insert(word)).collect();
    kept.join(" ")
}
