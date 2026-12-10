//! Reading of the draft by the parser (`disvoice_text::parse`): the
//! buttons rewrite no formatting rule, they ask the
//! parser what it reads.
//!
//! The parsed document does not keep the positions: they are found
//! by following, in order, the displayed characters that are not
//! signs up to the same character of the text. A character removed by
//! the parser (start of a quote or list, block fence) and equal to the
//! next displayed one can shift this reading: a case with no effect on ordinary
//! selections.

use std::ops::Range;

use disvoice_text::{Block, Document, Line, Piece, Span, Style};

use super::FormatButton;

/// Characters of the inline formatting signs.
const SIGNS: [char; 4] = ['*', '~', '|', '`'];

/// Look of a displayed character.
#[derive(Debug, Clone, Copy, Default)]
struct Look {
    style: Style,
    code: bool,
    spoiler: bool,
}

impl Look {
    fn has(self, button: FormatButton) -> bool {
        match button {
            FormatButton::Bold => self.style.bold,
            FormatButton::Italic => self.style.italic,
            FormatButton::Strike => self.style.strike,
            FormatButton::Code => self.code,
            FormatButton::Spoiler => self.spoiler,
            FormatButton::Quote | FormatButton::List => false,
        }
    }
}

/// Displayed text of the draft, signs left as ordinary text included,
/// lines separated by `\n`.
pub(super) fn visible_text(text: &str) -> String {
    shown(&disvoice_text::parse(text))
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// Does everything the parser displays of `segment` (outside signs) carry
/// the formatting of `button`? `false` if it displays nothing of it.
pub(super) fn covers(text: &str, segment: &Range<usize>, button: FormatButton) -> bool {
    let mut inside = located(text)
        .into_iter()
        .filter(|(at, _)| segment.contains(at))
        .peekable();
    inside.peek().is_some() && inside.all(|(_, look)| look.has(button))
}

/// Are the signs `signs` just before and just after `cursor` an
/// empty pair, that is, left as ordinary text by the parser?
/// A blank placed at the cursor separates them: stuck to text on both sides
/// (`*a*‸*b*`), they close and open a formatting and disappear
/// from the display; an empty pair, for its part, stays displayed.
pub(super) fn empty_pair(text: &str, cursor: usize, signs: &str) -> bool {
    let probe = format!("{} {}", &text[..cursor], &text[cursor..]);
    let pair = format!("{signs} {signs}");
    visible_text(&probe).matches(&pair).count() >= probe.matches(&pair).count()
}

/// Length of the line-start sign (quote, bullet, number) that
/// the parser reads at the start of `line`, 0 if there is none.
pub(super) fn marker_len(line: &str) -> usize {
    match disvoice_text::parse(line).blocks.as_slice() {
        [Block::Quote(_) | Block::BulletList(_)] => 2,
        [Block::NumberedList(items)] => items.first().map_or(0, |item| item.number.len() + 2),
        _ => 0,
    }
}

/// Position and look of each displayed character that is not a sign.
fn located(text: &str) -> Vec<(usize, Look)> {
    let mut source = text.char_indices();
    let mut out = Vec::new();
    for (c, look) in shown(&disvoice_text::parse(text)) {
        if SIGNS.contains(&c) || c == '\n' {
            continue;
        }
        match source.find(|(_, s)| *s == c) {
            Some((at, _)) => out.push((at, look)),
            None => break,
        }
    }
    out
}

/// Displayed characters of the document, in order, with their look.
fn shown(document: &Document) -> Vec<(char, Look)> {
    let mut out = Vec::new();
    let plain = Look::default();
    for (index, block) in document.blocks.iter().enumerate() {
        if index > 0 {
            out.push(('\n', plain));
        }
        let lines: Vec<&Line> = match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                lines.iter().collect()
            }
            Block::NumberedList(items) => {
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        out.push(('\n', plain));
                    }
                    out.extend(item.number.chars().map(|c| (c, plain)));
                    line_chars(&item.line, &mut out);
                }
                continue;
            }
            Block::Code(code) => {
                let look = Look {
                    code: true,
                    ..plain
                };
                out.extend(code.chars().map(|c| (c, look)));
                continue;
            }
        };
        for (at, line) in lines.into_iter().enumerate() {
            if at > 0 {
                out.push(('\n', plain));
            }
            line_chars(line, &mut out);
        }
    }
    out
}

fn line_chars(line: &Line, out: &mut Vec<(char, Look)>) {
    for piece in &line.pieces {
        match piece {
            Piece::Span(span) => span_chars(span, false, out),
            Piece::Spoiler(spans) => spans.iter().for_each(|span| span_chars(span, true, out)),
        }
    }
}

fn span_chars(span: &Span, spoiler: bool, out: &mut Vec<(char, Look)>) {
    let (text, look) = match span {
        Span::Text { text, style } | Span::Link { url: text, style } => (
            text,
            Look {
                style: *style,
                code: false,
                spoiler,
            },
        ),
        Span::Code(code) => (
            code,
            Look {
                style: Style::default(),
                code: true,
                spoiler,
            },
        ),
    };
    out.extend(text.chars().map(|c| (c, look)));
}
