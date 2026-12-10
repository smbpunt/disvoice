//! Splitting of a text along ranges (code, links, found words).

use std::ops::Range;

/// Piece of a text split by [`split_at_ranges`].
pub(crate) enum Part<'a> {
    /// Text between two ranges (never empty).
    Between(&'a str),
    /// Text of a range.
    Inside(&'a str),
}

/// Splits `text` along sorted, disjoint ranges (in bytes) that fall
/// on character boundaries: yields in order the pieces between the
/// ranges and the ranges themselves. A range that does not respect this is
/// ignored (its text stays in the next piece): nothing panics.
pub(crate) fn split_at_ranges<'a>(text: &'a str, ranges: &[Range<usize>]) -> Vec<Part<'a>> {
    let mut parts = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut cursor = 0;
    for range in ranges {
        if let (Some(between), Some(inside)) =
            (text.get(cursor..range.start), text.get(range.clone()))
        {
            if !between.is_empty() {
                parts.push(Part::Between(between));
            }
            parts.push(Part::Inside(inside));
            cursor = range.end;
        }
    }
    if let Some(rest) = text.get(cursor..).filter(|rest| !rest.is_empty()) {
        parts.push(Part::Between(rest));
    }
    parts
}
