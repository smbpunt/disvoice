//! Effect of a toolbar button on the draft (F195, F196):
//! pure function from (draft, selection, button) to (draft,
//! selection). The signs are those of F190 and F191; what is already
//! formatted is read by `disvoice_text::parse` ([`read`]), without any rule
//! rewritten here.
//!
//! Rules (docs/v1.5/decisions.md, "Buttons (F195)"):
//!
//! - with a selection, "Bold", "Italic", "Strikethrough", "Spoiler" and
//!   "Code" wrap each touched line in their signs, edge blanks
//!   and quote or list sign left outside; "Code" on
//!   several lines gives a block; "Quote" and "List" put their
//!   sign at the start of each line;
//! - a line the parser already reads as entirely formatted comes out of it
//!   (signs just inside or just around removed) when all of them are;
//!   otherwise the other lines receive some, and an addition is kept only if
//!   the parser then reads the line formatted with no visible sign:
//!   otherwise the line is left (known limits in the tests, for
//!   example a lone backtick in a selection turned into code);
//! - without a selection, a button inserts its signs and places the cursor
//!   inside; a second click removes the empty pair around the cursor;
//! - a button that would exceed 2,000 characters does nothing.

use std::ops::Range;

use disvoice_protocol::MAX_MESSAGE_CHARS;

use pair::pair_edits;
use prefix::prefix_edits;

/// Toolbar button (F195); "Bold" and "Italic" also have
/// their shortcut (F196).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormatButton {
    /// Gras (`**`).
    Bold,
    /// Italique (`*`).
    Italic,
    /// Strikethrough (`~~`).
    Strike,
    /// Inline code (`` ` ``), or block (` ``` `) on several lines.
    Code,
    /// Quote (`> ` at the start of a line).
    Quote,
    /// Bulleted list (`- ` at the start of a line).
    List,
    /// Spoiler (`||`).
    Spoiler,
}

impl FormatButton {
    /// The buttons, in toolbar order.
    pub const ALL: [FormatButton; 7] = [
        FormatButton::Bold,
        FormatButton::Italic,
        FormatButton::Strike,
        FormatButton::Code,
        FormatButton::Quote,
        FormatButton::List,
        FormatButton::Spoiler,
    ];
}

/// Draft and selection after a button; the selection goes from `start`
/// (anchor) to `end` (cursor), empty for a simple cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Formatted {
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
}

/// Applies `button` to the draft `text` whose `selection` (bytes) is
/// selected. `None`: selection outside the text or outside a character,
/// or a result that would exceed 2,000 characters (F195).
pub(crate) fn apply(
    text: &str,
    selection: Range<usize>,
    button: FormatButton,
) -> Option<Formatted> {
    let valid = selection.start <= selection.end
        && selection.end <= text.len()
        && text.is_char_boundary(selection.start)
        && text.is_char_boundary(selection.end);
    if !valid {
        return None;
    }
    let (edits, selection) = match sign(button) {
        Sign::Pair(pair) => pair_edits(text, selection, pair, button),
        Sign::Prefix(prefix) => prefix_edits(text, selection, prefix),
    };
    let formatted = edits.apply(text);
    let (before, after) = (text.chars().count(), formatted.chars().count());
    if after > MAX_MESSAGE_CHARS && after > before {
        return None;
    }
    Some(Formatted {
        text: formatted,
        selection,
    })
}

/// Signs of a button.
enum Sign {
    /// Pair around the text: a repeated character.
    Pair(Pair),
    /// Sign at the start of a line.
    Prefix(&'static str),
}

#[derive(Clone, Copy)]
struct Pair {
    ch: char,
    count: usize,
    run: Run,
}

/// When a run of stuck-together signs carries the formatting of a pair.
#[derive(Clone, Copy)]
enum Run {
    /// Au moins `count` signes.
    AtLeast,
    /// An odd number: bold and italic share the asterisk, `***`
    /// is both and `**` bold alone (F190).
    Odd,
    /// Only one: inline code fits between two single backticks.
    One,
}

impl Pair {
    fn text(self) -> String {
        self.ch.to_string().repeat(self.count)
    }

    /// Does a run of `run` stuck-together signs carry this formatting?
    fn present(self, run: usize) -> bool {
        match self.run {
            Run::AtLeast => run >= self.count,
            Run::Odd => run % 2 == 1,
            Run::One => run == 1,
        }
    }
}

fn sign(button: FormatButton) -> Sign {
    let pair = |ch, count, run| Sign::Pair(Pair { ch, count, run });
    match button {
        FormatButton::Bold => pair('*', 2, Run::AtLeast),
        FormatButton::Italic => pair('*', 1, Run::Odd),
        FormatButton::Strike => pair('~', 2, Run::AtLeast),
        FormatButton::Code => pair('`', 1, Run::One),
        FormatButton::Spoiler => pair('|', 2, Run::AtLeast),
        FormatButton::Quote => Sign::Prefix("> "),
        FormatButton::List => Sign::Prefix("- "),
    }
}

/// Piece of each line touched by the selection, edge blanks
/// removed; pieces made of blanks only are left.
fn segments(text: &str, selection: &Range<usize>) -> Vec<Range<usize>> {
    if selection.is_empty() {
        return Vec::new();
    }
    lines(text)
        .filter_map(|line| {
            let start = line.start.max(selection.start);
            let end = line.end.min(selection.end);
            (start < end).then(|| trimmed(text, start..end))
        })
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// `range` without the blanks at its edges.
fn trimmed(text: &str, range: Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + (part.len() - part.trim_start().len());
    let end = range.end - (part.len() - part.trim_end().len());
    start..end.max(start)
}

/// Ranges of the lines of the text, without their line break.
fn lines(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    text.split('\n').map(move |line| {
        let range = start..start + line.len();
        start = range.end + 1;
        range
    })
}

fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |index| index + 1)
}

fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |index| at + index)
}

/// Replacements in the text, in text order, without overlap.
#[derive(Default)]
struct Edits(Vec<(Range<usize>, String)>);

impl Edits {
    fn push(&mut self, range: Range<usize>, insert: &str) {
        self.0.push((range, insert.to_owned()));
    }

    fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 16);
        let mut at = 0;
        for (range, insert) in &self.0 {
            out.push_str(&text[at..range.start]);
            out.push_str(insert);
            at = range.end;
        }
        out.push_str(&text[at..]);
        out
    }

    /// Place in the modified text of the position `at`; `lean` says on
    /// which side of a text inserted right at `at`, or replacing a range
    /// that contains `at`, it ends up.
    fn map(&self, at: usize, lean: Lean) -> usize {
        let after = lean == Lean::After;
        let (mut added, mut removed) = (0, 0);
        for (range, insert) in &self.0 {
            let counted = range.end < at || (range.end == at && (!range.is_empty() || after));
            if counted {
                added += insert.len();
                removed += range.len();
            } else if range.start < at {
                let inserted = if after { insert.len() } else { 0 };
                return range.start + added - removed + inserted;
            } else {
                break;
            }
        }
        at + added - removed
    }
}

/// Side of an inserted text where a position ends up ([`Edits::map`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lean {
    /// Before the inserted text.
    Before,
    /// After the inserted text.
    After,
}

mod block;
mod pair;
mod prefix;
mod read;
#[cfg(test)]
mod tests;
