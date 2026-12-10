//! Buttons with a pair of signs (bold, italic, strikethrough, inline code,
//! spoiler): around the cursor or each line of the selection.
//!
//! What is already formatted is asked of the parser ([`read`]);
//! an addition is kept only if the parser then reads the whole selected
//! line with the formatting, without a sign left visible.

use std::ops::Range;

use super::block::code_block;
use super::{Edits, FormatButton, Lean, Pair, Run, line_start, read, segments, trimmed};

/// Pair: around the cursor, each line of the selection, or code block
/// on several lines.
pub(super) fn pair_edits(
    text: &str,
    selection: Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> (Edits, Range<usize>) {
    let segments = segments(text, &selection);
    if segments.is_empty() {
        return at_cursor(text, selection.end, pair);
    }
    if button == FormatButton::Code && segments.len() > 1 {
        let block = segments[0].start..segments[segments.len() - 1].end;
        return code_block(text, block);
    }
    let segments: Vec<Range<usize>> = segments
        .into_iter()
        .map(|segment| after_marker(text, segment))
        .filter(|segment| !segment.is_empty())
        .collect();
    let covered: Vec<bool> = segments
        .iter()
        .map(|segment| read::covers(text, segment, button))
        .collect();
    let all_covered = covered.iter().all(|covered| *covered);
    let mut edits = Edits::default();
    for (segment, covered) in segments.iter().zip(covered) {
        let found = match (all_covered, covered) {
            (true, _) => unformatted(text, segment, pair, button),
            (false, false) => formatted(text, segment, pair, button),
            (false, true) => None,
        };
        found.into_iter().flatten().for_each(|(range, insert)| {
            edits.push(range, &insert);
        });
    }
    let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
        return (edits, selection);
    };
    let selection = edits.map(first.start, Lean::After)..edits.map(last.end, Lean::Before);
    (edits, selection)
}

type Changes = Vec<(Range<usize>, String)>;

/// A list or quote line is formatted after its line-start
/// sign, which must stay at the head to be read.
fn after_marker(text: &str, segment: Range<usize>) -> Range<usize> {
    let start = line_start(text, segment.start);
    let content = start + read::marker_len(&text[start..super::line_end(text, start)]);
    if segment.start < content {
        trimmed(text, content.min(segment.end)..segment.end)
    } else {
        segment
    }
}

/// Line already formatted: signs just inside or just around
/// removed, otherwise the line is taken out of the formatting that surrounds it.
/// Kept only if the parser no longer reads it as formatted.
fn unformatted(
    text: &str,
    segment: &Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> Option<Changes> {
    let (left, right) = sides(text, segment, pair.ch);
    if pair.present(left.run()) && pair.present(right.run()) {
        let outside = left.outside.min(pair.count);
        let right_outside = right.outside.min(pair.count);
        return Some(vec![
            (
                segment.start - outside..segment.start + pair.count - outside,
                String::new(),
            ),
            (
                segment.end - (pair.count - right_outside)..segment.end + right_outside,
                String::new(),
            ),
        ]);
    }
    let changes = wrap(segment, pair, Vec::new());
    checked(text, segment, button, changes, false)
}

/// Line not (or not entirely) formatted: wrapped in signs,
/// or, if the parser does not read the result, wrapped after removing
/// the signs of the same button it contains. `None` if no writing
/// is read correctly: the line is left.
fn formatted(
    text: &str,
    segment: &Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> Option<Changes> {
    let plain = wrap(segment, pair, Vec::new());
    checked(text, segment, button, plain, true).or_else(|| {
        let merged = wrap(segment, pair, inner_signs(text, segment, pair, button));
        checked(text, segment, button, merged, true)
    })
}

/// Signs added at the two edges of `segment`, around `inside`.
fn wrap(segment: &Range<usize>, pair: Pair, inside: Changes) -> Changes {
    let signs = pair.text();
    let mut changes = vec![(segment.start..segment.start, signs.clone())];
    changes.extend(inside);
    changes.push((segment.end..segment.end, signs));
    changes
}

/// `changes` kept if the parser then reads the line with (`wanted`)
/// or without the formatting, and displays the same text as before.
fn checked(
    text: &str,
    segment: &Range<usize>,
    button: FormatButton,
    changes: Changes,
    wanted: bool,
) -> Option<Changes> {
    let mut edits = Edits::default();
    for (range, insert) in &changes {
        edits.push(range.clone(), insert);
    }
    let after = edits.apply(text);
    let moved = edits.map(segment.start, Lean::After)..edits.map(segment.end, Lean::Before);
    let reads = read::covers(&after, &moved, button) == wanted;
    (reads && read::visible_text(&after) == read::visible_text(text)).then_some(changes)
}

/// One layer of `button` signs removed from each run of signs
/// in `segment` (for code: the backticks of inline codes).
fn inner_signs(text: &str, segment: &Range<usize>, pair: Pair, button: FormatButton) -> Changes {
    if button == FormatButton::Code {
        return disvoice_text::code_ranges(text)
            .into_iter()
            .filter(|code| segment.start <= code.start && code.end <= segment.end)
            .filter(|code| !text[code.clone()].starts_with("``"))
            .flat_map(|code| {
                [
                    (code.start..code.start + 1, String::new()),
                    (code.end - 1..code.end, String::new()),
                ]
            })
            .collect();
    }
    let part = &text[segment.clone()];
    let mut changes = Vec::new();
    let mut at = 0;
    while let Some(found) = part[at..].find(pair.ch) {
        let start = at + found;
        let len = part[start..].chars().take_while(|c| *c == pair.ch).count();
        let removed = match pair.run {
            Run::AtLeast if len >= pair.count => pair.count,
            Run::Odd if len % 2 == 1 => 1,
            Run::AtLeast | Run::Odd | Run::One => 0,
        };
        if removed > 0 {
            let from = segment.start + start;
            changes.push((from..from + removed, String::new()));
        }
        at = start + len;
    }
    changes
}

/// Without a selection: the empty pair around the cursor is removed, otherwise a
/// pair is inserted, cursor inside. The pair is empty if the parser
/// leaves it as ordinary text ([`read::empty_pair`]): `a**‸**b` is,
/// `*a*‸*b*` is not.
fn at_cursor(text: &str, cursor: usize, pair: Pair) -> (Edits, Range<usize>) {
    let left = run_back(text, cursor, 0, pair.ch);
    let right = run_forward(text, cursor, text.len(), pair.ch);
    let signs = pair.text();
    let mut edits = Edits::default();
    if pair.present(left) && pair.present(right) && read::empty_pair(text, cursor, &signs) {
        edits.push(cursor - pair.count..cursor + pair.count, "");
        let at = cursor - pair.count;
        return (edits, at..at);
    }
    edits.push(cursor..cursor, &format!("{signs}{signs}"));
    let at = cursor + pair.count;
    (edits, at..at)
}

/// Signs stuck to an edge of a selected line: outside (before the
/// start, after the end) and inside.
#[derive(Debug, Clone, Copy)]
struct Side {
    outside: usize,
    inside: usize,
}

impl Side {
    fn run(self) -> usize {
        self.outside + self.inside
    }
}

fn sides(text: &str, segment: &Range<usize>, ch: char) -> (Side, Side) {
    let left_inside = run_forward(text, segment.start, segment.end, ch);
    let left = Side {
        outside: run_back(text, segment.start, 0, ch),
        inside: left_inside,
    };
    let right = Side {
        inside: run_back(text, segment.end, segment.start + left_inside, ch),
        outside: run_forward(text, segment.end, text.len(), ch),
    };
    (left, right)
}

/// Number of `ch` just before `at`, not going below `floor`.
fn run_back(text: &str, at: usize, floor: usize, ch: char) -> usize {
    text[floor..at]
        .chars()
        .rev()
        .take_while(|c| *c == ch)
        .count()
}

/// Number of `ch` just after `at`, not exceeding `ceiling`.
fn run_forward(text: &str, at: usize, ceiling: usize, ch: char) -> usize {
    text[at..ceiling].chars().take_while(|c| *c == ch).count()
}
