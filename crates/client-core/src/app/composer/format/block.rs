//! "Code" on a multi-line selection: code block (F191,
//! F195), added around the lines or removed.

use std::ops::Range;

use super::{Edits, Lean, line_end, line_start};

/// Fence of a code block.
const FENCE: &str = "```";

/// Line that opens a block: ` ``` ` followed by at most one word (F192).
fn opens_block(line: &str) -> bool {
    line.strip_prefix(FENCE)
        .is_some_and(|word| !word.contains(char::is_whitespace) && !word.contains('`'))
}

/// "Code" on several lines: block around the lines `block`, or block
/// removed if its fences are just inside or just around.
pub(super) fn code_block(text: &str, block: Range<usize>) -> (Edits, Range<usize>) {
    if let Some(edits) = block_inside(text, &block).or_else(|| block_around(text, &block)) {
        let selection = edits.map(block.start, Lean::After)..edits.map(block.end, Lean::Before);
        return (edits, selection);
    }
    // The blanks that precede the first line and follow the last
    // stay in the block (code indentation); other text on these
    // lines stays outside the block, which starts on its own line.
    let first = line_start(text, block.start);
    let last = line_end(text, block.end);
    let (open_at, open) = if text[first..block.start].trim().is_empty() {
        (first, format!("{FENCE}\n"))
    } else {
        (block.start, format!("\n{FENCE}\n"))
    };
    let (close_at, close) = if text[block.end..last].trim().is_empty() {
        (last, format!("\n{FENCE}"))
    } else {
        (block.end, format!("\n{FENCE}\n"))
    };
    let mut edits = Edits::default();
    edits.push(open_at..open_at, &open);
    edits.push(close_at..close_at, &close);
    let selection = edits.map(open_at, Lean::After)..edits.map(close_at, Lean::Before);
    (edits, selection)
}

/// Fences on the first and the last line of the selection.
fn block_inside(text: &str, block: &Range<usize>) -> Option<Edits> {
    let part = &text[block.clone()];
    let first = &part[..part.find('\n')?];
    let closing = format!("\n{FENCE}");
    if !opens_block(first) || !part.ends_with(&closing) {
        return None;
    }
    let open_end = block.start + first.len() + 1;
    let close_start = block.end - closing.len();
    if close_start < open_end {
        return None;
    }
    let mut edits = Edits::default();
    edits.push(block.start..open_end, "");
    edits.push(close_start..block.end, "");
    Some(edits)
}

/// Fences on the line before and the line after.
fn block_around(text: &str, block: &Range<usize>) -> Option<Edits> {
    let first = line_start(text, block.start);
    let last = line_end(text, block.end);
    let blank_edges =
        text[first..block.start].trim().is_empty() && text[block.end..last].trim().is_empty();
    if !blank_edges || first == 0 || last == text.len() {
        return None;
    }
    let previous = line_start(text, first - 1);
    let next_end = line_end(text, last + 1);
    let fenced = opens_block(&text[previous..first - 1]) && &text[last + 1..next_end] == FENCE;
    if !fenced {
        return None;
    }
    let mut edits = Edits::default();
    edits.push(previous..first, "");
    edits.push(last..next_end, "");
    Some(edits)
}
