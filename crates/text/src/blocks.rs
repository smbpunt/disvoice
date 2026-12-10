//! Block formatting (F191, F192) and code ranges (F198).

use std::ops::Range;

use crate::document::{Block, Document, Line, NumberedItem};
use crate::inline::{code_spans, parse_line};

/// A classified line of a message, with its position in the text.
enum Item<'a> {
    /// Complete code block: range from the opening line to the end of the
    /// closing line, and content.
    Code {
        range: Range<usize>,
        content: &'a str,
    },
    /// Ordinary, quote or list line: its kind, and its text after the
    /// line-start marker, with the position of that text.
    Line {
        kind: LineKind<'a>,
        text: &'a str,
        offset: usize,
    },
}

/// Kind of a line outside a code block.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind<'a> {
    Plain,
    Quote,
    Bullet,
    /// Numbered item, with its number as written.
    Numbered(&'a str),
}

/// Parses the formatting of a message (F190 to F194).
///
/// Never fails: a marker without its counterpart stays ordinary text. The
/// work is at worst quadratic in the length of a line, and does not loop
/// on any input.
///
/// Empty lines (or lines made only of blanks) at the start and end of the
/// message are omitted: no block is made only of such lines. A message
/// with no other line, `""` included, therefore yields `Document::default()`,
/// with no block. Empty lines between two lines of text are kept.
pub fn parse(text: &str) -> Document {
    let mut items = items(text);
    let end = items
        .iter()
        .rposition(|item| !is_blank(item))
        .map_or(0, |last| last + 1);
    items.truncate(end);
    let start = items.iter().position(|item| !is_blank(item)).unwrap_or(end);
    let mut blocks: Vec<Block> = Vec::new();
    for item in items.into_iter().skip(start) {
        match item {
            Item::Code { content, .. } => blocks.push(Block::Code(content.to_owned())),
            Item::Line { kind, text, .. } => push_line(&mut blocks, kind, parse_line(text)),
        }
    }
    Document { blocks }
}

/// Ordinary line that is empty or made only of blanks.
fn is_blank(item: &Item<'_>) -> bool {
    match item {
        Item::Line {
            kind: LineKind::Plain,
            text,
            ..
        } => text.trim().is_empty(),
        Item::Line { .. } | Item::Code { .. } => false,
    }
}

/// Ranges (in bytes) of the code of a message: inline code with its
/// backticks, code blocks from the opening line to the closing line
/// included. A mention that starts inside one of them is not active
/// (F198), whatever the channel setting.
pub fn code_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    for item in items(text) {
        match item {
            Item::Code { range, .. } => ranges.push(range),
            Item::Line { text, offset, .. } => ranges.extend(
                code_spans(text)
                    .into_iter()
                    .map(|span| span.start + offset..span.end + offset),
            ),
        }
    }
    ranges
}

/// Appends a parsed line to the last block if it has the same kind,
/// otherwise opens a new block.
fn push_line(blocks: &mut Vec<Block>, kind: LineKind<'_>, line: Line) {
    match (kind, blocks.last_mut()) {
        (LineKind::Plain, Some(Block::Paragraph(lines)))
        | (LineKind::Quote, Some(Block::Quote(lines)))
        | (LineKind::Bullet, Some(Block::BulletList(lines))) => lines.push(line),
        (LineKind::Numbered(number), Some(Block::NumberedList(items))) => {
            items.push(numbered(number, line));
        }
        (LineKind::Plain, _) => blocks.push(Block::Paragraph(vec![line])),
        (LineKind::Quote, _) => blocks.push(Block::Quote(vec![line])),
        (LineKind::Bullet, _) => blocks.push(Block::BulletList(vec![line])),
        (LineKind::Numbered(number), _) => {
            blocks.push(Block::NumberedList(vec![numbered(number, line)]));
        }
    }
}

fn numbered(number: &str, line: Line) -> NumberedItem {
    NumberedItem {
        number: number.to_owned(),
        line,
    }
}

/// Splits a message into classified lines. A code block exists only if it
/// is closed; otherwise its opening line is an ordinary line (F194).
fn items(text: &str) -> Vec<Item<'_>> {
    let lines = split_lines(text);
    let closes = next_fence_close(&lines);
    let mut items = Vec::with_capacity(lines.len());
    let mut i = 0;
    while let Some(&(start, line)) = lines.get(i) {
        let close = closes.get(i + 1).copied().flatten();
        if let Some(j) = close.filter(|_| is_fence_open(line)) {
            items.push(code_item(text, &lines, i, j));
            i = j + 1;
        } else {
            let (kind, prefix) = classify(line);
            items.push(Item::Line {
                kind,
                text: line.get(prefix..).unwrap_or(""),
                offset: start + prefix,
            });
            i += 1;
        }
    }
    items
}

/// For each line `i`, the first closing line of a code block starting at
/// `i` (included), if there is one.
fn next_fence_close(lines: &[(usize, &str)]) -> Vec<Option<usize>> {
    let mut next = vec![None; lines.len()];
    let mut found = None;
    for (i, &(_, line)) in lines.iter().enumerate().rev() {
        if is_fence_close(line) {
            found = Some(i);
        }
        next[i] = found;
    }
    next
}

/// Code block opened at line `open` and closed at line `close`.
fn code_item<'a>(text: &'a str, lines: &[(usize, &'a str)], open: usize, close: usize) -> Item<'a> {
    let (open_start, open_line) = lines.get(open).copied().unwrap_or((0, ""));
    let (close_start, close_line) = lines.get(close).copied().unwrap_or((0, ""));
    let content_start = open_start + open_line.len() + 1;
    // Without a content line, the content is empty (the opening `\n` is
    // also the one before the closing).
    let content = text
        .get(content_start..close_start.saturating_sub(1))
        .unwrap_or("");
    Item::Code {
        range: open_start..close_start + close_line.len(),
        content,
    }
}

/// Lines of the text (separated by `\n`), with the position of their start.
fn split_lines(text: &str) -> Vec<(usize, &str)> {
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let at = start;
            start += line.len() + 1;
            (at, line)
        })
        .collect()
}

/// Opening line of a code block: `` ``` ``, optionally followed by a
/// glued word (the language name, F192), then blanks.
fn is_fence_open(line: &str) -> bool {
    line.trim_end()
        .strip_prefix("```")
        .is_some_and(|word| !word.contains(|c: char| c.is_whitespace() || c == '`'))
}

/// Closing line of a code block: `` ``` `` alone, then blanks.
fn is_fence_close(line: &str) -> bool {
    line.trim_end() == "```"
}

/// Kind of a line and length of its line-start marker.
fn classify(line: &str) -> (LineKind<'_>, usize) {
    if line.starts_with("> ") {
        return (LineKind::Quote, 2);
    }
    if line.starts_with("- ") {
        return (LineKind::Bullet, 2);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if let Some((number, rest)) = line.split_at_checked(digits)
        && digits > 0
        && rest.starts_with(". ")
    {
        return (LineKind::Numbered(number), digits + 2);
    }
    (LineKind::Plain, 0)
}
