//! One-line excerpt of a message (F193) and excerpt of a search result
//! (F222).

use std::ops::Range;

use crate::document::{Block, Document, Line, Piece};
use crate::fold::{fold_clusters, word_ranges};
use crate::search::Query;
use crate::split::{Part, split_at_ranges};

/// Maximum number of characters kept before the first found word in
/// the excerpt of a search result ("a little before", F222).
const LEAD_CHARS: usize = 20;

/// Marker of a cut start of text.
const ELLIPSIS: &str = "…";

/// One-line excerpt of a message: nothing in it is clickable, mentions are
/// ordinary text there, a spoiler stays hidden (F193). The display is what
/// cuts it to the available space.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Excerpt {
    segments: Vec<Segment>,
}

/// Piece of an excerpt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Text of the piece (never empty, no line break).
    pub text: String,
    /// How to display it.
    pub kind: SegmentKind,
}

/// How to display an excerpt piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentKind {
    /// Ordinary text.
    Text,
    /// Text of a spoiler, always hidden in an excerpt.
    Spoiler,
    /// Word found by a search, highlighted (never in a spoiler).
    Highlight,
}

/// Excerpt of a message (F193): the text of the document, without formatting
/// markers or language word (they are no longer there), lines joined by a space,
/// empty lines omitted. The numbers of a numbered list are kept (`1. `),
/// since they are displayed as written.
///
/// For a channel without formatting, pass the document of
/// [`plain`](crate::plain): the excerpt then keeps the markers, with no hidden
/// spoiler (F200).
pub fn excerpt(document: &Document) -> Excerpt {
    let mut out = Excerpt::default();
    for block in &document.blocks {
        match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                lines
                    .iter()
                    .for_each(|line| out.push_line(line_segments("", line)));
            }
            Block::NumberedList(items) => items.iter().for_each(|item| {
                let number = format!("{}. ", item.number);
                out.push_line(line_segments(&number, &item.line));
            }),
            Block::Code(code) => code.split('\n').for_each(|line| {
                out.push_line(vec![text_segment(line, SegmentKind::Text)]);
            }),
        }
    }
    out
}

/// Excerpt of a search result (F222): that of [`excerpt`], where the
/// visible words that start with a searched word are highlighted in
/// full. If there are any, the excerpt starts a little before the first (at the start of a
/// word, preceded by « … »); otherwise (words found only in a spoiler or
/// in the language word of a block), it starts from the beginning, with nothing highlighted.
///
/// The matching rule is that of [`Query`]; only the split into
/// words differs, because it is done on the displayed text, markers removed.
/// Two known limits follow:
///
/// - a word split by markers (`épi**nglé**`) is a single displayed word,
///   « épinglé »; the search « ngl » finds the message (word « nglé » of the
///   written text) but nothing is highlighted;
/// - conversely, in `mo**t** motif`, the search « mot » highlights the
///   displayed « mot » while the written text only has « mo » and « t »: the
///   message is found by « motif ».
pub fn search_excerpt(query: &Query, document: &Document) -> Excerpt {
    let mut out = Excerpt::default();
    for segment in excerpt(document).segments {
        match segment.kind {
            SegmentKind::Text => highlight(query, &segment.text, &mut out),
            SegmentKind::Spoiler | SegmentKind::Highlight => out.push(&segment.text, segment.kind),
        }
    }
    out.cut_before_first_highlight();
    out
}

impl Excerpt {
    /// Pieces of the excerpt, in order; two neighbours always have
    /// different kinds. Empty for a message without visible text.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Appends text, merged with the previous piece if it has the same
    /// kind.
    fn push(&mut self, text: &str, kind: SegmentKind) {
        if text.is_empty() {
            return;
        }
        match self.segments.last_mut() {
            Some(last) if last.kind == kind => last.text.push_str(text),
            Some(_) | None => self.segments.push(text_segment(text, kind)),
        }
    }

    /// Appends a line, preceded by a space if there is already text. A
    /// line made only of blanks is omitted.
    fn push_line(&mut self, line: Vec<Segment>) {
        if line.iter().all(|s| s.text.trim().is_empty()) {
            return;
        }
        if !self.segments.is_empty() {
            self.push(" ", SegmentKind::Text);
        }
        line.iter().for_each(|s| self.push(&s.text, s.kind));
    }

    /// Cuts the start of the excerpt if there are more than [`LEAD_CHARS`] characters
    /// before the first highlighted word.
    fn cut_before_first_highlight(&mut self) {
        let Some(first) = self
            .segments
            .iter()
            .position(|s| s.kind == SegmentKind::Highlight)
        else {
            return;
        };
        let before: String = self
            .segments
            .iter()
            .take(first)
            .map(|s| s.text.as_str())
            .collect();
        let count = before.chars().count();
        if count <= LEAD_CHARS {
            return;
        }
        let from = before
            .char_indices()
            .nth(count - LEAD_CHARS)
            .map_or(before.len(), |(at, _)| at);
        let cut = cut_point(&before, from);
        let rest = std::mem::take(&mut self.segments);
        self.push(ELLIPSIS, SegmentKind::Text);
        drop_prefix(rest, cut)
            .iter()
            .for_each(|s| self.push(&s.text, s.kind));
    }
}

/// Where to cut `text` (what precedes the first found word) to keep
/// at most [`LEAD_CHARS`] characters from `from` (character boundary):
/// `from` if it starts a word, otherwise the start of the next word;
/// and `from` itself if no word starts before the end (no blank, or
/// only the one that precedes the found word): the context is then kept,
/// cut at the character.
fn cut_point(text: &str, from: usize) -> usize {
    let (head, tail) = text.split_at_checked(from).unwrap_or((text, ""));
    if head.ends_with(char::is_whitespace) {
        return from;
    }
    let next_word = tail
        .find(char::is_whitespace)
        .and_then(|blank| tail.get(blank..))
        .map(|after| text.len() - after.trim_start().len());
    next_word.filter(|&at| at < text.len()).unwrap_or(from)
}

/// Removes the first `cut` bytes of a sequence of pieces.
fn drop_prefix(segments: Vec<Segment>, mut cut: usize) -> Vec<Segment> {
    let mut kept = Vec::with_capacity(segments.len());
    for mut segment in segments {
        if cut >= segment.text.len() {
            cut -= segment.text.len();
            continue;
        }
        segment.text.drain(..cut);
        cut = 0;
        kept.push(segment);
    }
    kept
}

/// Appends a visible text, highlighting its found words.
fn highlight(query: &Query, text: &str, out: &mut Excerpt) {
    for part in split_at_ranges(text, &hit_ranges(query, text)) {
        match part {
            Part::Between(text) => out.push(text, SegmentKind::Text),
            Part::Inside(word) => out.push(word, SegmentKind::Highlight),
        }
    }
}

/// Ranges (in `text`) of the words that start with a searched word, with the
/// same split into words as the search.
fn hit_ranges(query: &Query, text: &str) -> Vec<Range<usize>> {
    let mut clusters: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let folded = fold_clusters(text, |original, folded| clusters.push((original, folded)));
    let original_of = |folded_at: usize| {
        let i = clusters.partition_point(|(_, f)| f.end <= folded_at);
        clusters.get(i).map(|(o, _)| o.clone())
    };
    word_ranges(&folded)
        .into_iter()
        .filter(|range| query.hits(&folded[range.clone()]))
        .filter_map(|range| {
            let start = original_of(range.start)?.start;
            let end = original_of(range.end.checked_sub(1)?)?.end;
            Some(start..end)
        })
        .collect()
}

/// Pieces of a line for an excerpt, preceded by `prefix` (number).
fn line_segments(prefix: &str, line: &Line) -> Vec<Segment> {
    let mut out = Excerpt::default();
    out.push(prefix, SegmentKind::Text);
    for piece in &line.pieces {
        match piece {
            Piece::Span(span) => out.push(span.text(), SegmentKind::Text),
            Piece::Spoiler(spans) => spans
                .iter()
                .for_each(|span| out.push(span.text(), SegmentKind::Spoiler)),
        }
    }
    out.segments
}

fn text_segment(text: &str, kind: SegmentKind) -> Segment {
    Segment {
        text: text.to_owned(),
        kind,
    }
}
