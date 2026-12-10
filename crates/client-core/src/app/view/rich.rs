//! Text of a message ready to draw (F190 to F202): blocks, lines and
//! pieces, drawn from the document parsed once and kept with the message
//! (`crates/text`, [`super::super::model`]), with mentions highlighted
//! outside code (F112, F198) and spoilers hidden or revealed
//! (F193). The interface only draws these pieces.

use std::collections::BTreeSet;
use std::ops::Range;

use disvoice_protocol::MessageId;
use disvoice_text::{Block, Document, Line, Piece, Span};

use super::super::intent::Intent;
use super::mentions::mention_ranges;

/// Styles of a piece: bold, italic, strikethrough (F190).
pub use disvoice_text::Style as Emphasis;

/// Text of a message, block by block (F191).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichText {
    /// Blocks in text order.
    pub blocks: Vec<RichBlock>,
}

#[cfg(test)]
impl RichText {
    /// All the pieces of the text, block after block (block code excluded).
    pub(crate) fn runs(&self) -> impl Iterator<Item = &Run> {
        self.blocks.iter().flat_map(|block| {
            let lines: Vec<&RichLine> = match block {
                RichBlock::Paragraph(lines)
                | RichBlock::Quote(lines)
                | RichBlock::BulletList(lines) => lines.iter().collect(),
                RichBlock::NumberedList(items) => items.iter().map(|item| &item.line).collect(),
                RichBlock::Code(_) => Vec::new(),
            };
            lines.into_iter().flat_map(|line| &line.runs)
        })
    }
}

/// Block of a message. Blocks do not nest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichBlock {
    /// Lignes ordinaires, lignes vides comprises.
    Paragraph(Vec<RichLine>),
    /// Code block, as written, without a language word (F192): fixed-width
    /// font, distinct background, neither link nor mention.
    Code(String),
    /// Quote, without its `> `.
    Quote(Vec<RichLine>),
    /// Bulleted list, without its `- `.
    BulletList(Vec<RichLine>),
    /// Numbered list, with the numbers as written.
    NumberedList(Vec<NumberedLine>),
}

/// Item of a numbered list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedLine {
    /// Number as written, without the dot.
    pub number: String,
    /// Text of the item.
    pub line: RichLine,
}

/// Line of a block: its pieces, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichLine {
    /// Pieces; empty for an empty line.
    pub runs: Vec<Run>,
}

/// Piece of text of a line, with its look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Displayed text. For a link, it is the opened address (F202); for
    /// a hidden spoiler, a mask without the hidden text.
    pub text: String,
    /// Look and effect of a click.
    pub look: Look,
    /// Piece of a revealed spoiler: drawn on a distinct background.
    pub in_spoiler: bool,
}

/// Look of a piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// Texte ordinaire.
    Text(Emphasis),
    /// `@nickname` or `@all` retained by the server (F112), outside code
    /// (F198).
    Mention(Emphasis),
    /// Code en ligne : chasse fixe, fond distinct (F192).
    Code,
    /// `http` or `https` link (F201): a click opens the displayed address,
    /// the text of the piece, in the system browser.
    Link(Emphasis),
    /// Hidden spoiler (F193): a click reveals it. Nothing it hides
    /// is clickable, links included.
    Hidden(Intent),
}

/// What the drawing of a message must know beyond its document.
pub(super) struct Marks<'a> {
    /// Message drawn.
    pub(super) message: MessageId,
    /// Mentioned nicknames retained by the server (F112).
    pub(super) names: &'a [&'a str],
    /// Ranks of the revealed spoilers (F193).
    pub(super) revealed: &'a BTreeSet<usize>,
    /// Code ranges of the raw text when the channel has no formatting
    /// (F198, F200): its lines are then those of the text, markers
    /// included. Empty if the channel has formatting: code is already
    /// apart there.
    pub(super) raw_code: &'a [Range<usize>],
}

/// Character that replaces, in a hidden spoiler, everything that is not
/// a blank: the hidden text is not drawn, even in part (a colour
/// emoji would show under a plain background), and the kept blanks let
/// the mask wrap like the text.
const MASK: char = 'x';

/// Text of a message, piece by piece.
pub(super) fn rich_text(document: &Document, marks: &Marks<'_>) -> RichText {
    let mut builder = Builder {
        marks,
        raw: 0,
        spoiler: 0,
    };
    let blocks = document
        .blocks
        .iter()
        .map(|block| builder.block(block))
        .collect();
    RichText { blocks }
}

/// Mask of a hidden spoiler: same number of characters, blanks kept.
pub(super) fn mask(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_whitespace() {
                character
            } else {
                MASK
            }
        })
        .collect()
}

struct Builder<'a> {
    marks: &'a Marks<'a>,
    /// Position in the raw text of the next character, counted for a
    /// channel without formatting only (its pieces, end to end,
    /// give back the text).
    raw: usize,
    /// Rank of the next spoiler of the message.
    spoiler: usize,
}

impl Builder<'_> {
    fn block(&mut self, block: &Block) -> RichBlock {
        match block {
            Block::Paragraph(lines) => RichBlock::Paragraph(self.lines(lines)),
            Block::Code(code) => RichBlock::Code(code.clone()),
            Block::Quote(lines) => RichBlock::Quote(self.lines(lines)),
            Block::BulletList(lines) => RichBlock::BulletList(self.lines(lines)),
            Block::NumberedList(items) => RichBlock::NumberedList(
                items
                    .iter()
                    .map(|item| NumberedLine {
                        number: item.number.clone(),
                        line: self.line(&item.line),
                    })
                    .collect(),
            ),
        }
    }

    fn lines(&mut self, lines: &[Line]) -> Vec<RichLine> {
        lines.iter().map(|line| self.line(line)).collect()
    }

    /// Une ligne ; `raw` passe aussi son saut de ligne.
    fn line(&mut self, line: &Line) -> RichLine {
        let mut runs = Vec::new();
        let mut previous = None;
        for piece in &line.pieces {
            match piece {
                Piece::Span(span) => self.span(span, false, &mut previous, &mut runs),
                Piece::Spoiler(spans) => self.spoiler(spans, &mut previous, &mut runs),
            }
        }
        self.raw += 1;
        RichLine { runs }
    }

    fn spoiler(&mut self, spans: &[Span], previous: &mut Option<char>, runs: &mut Vec<Run>) {
        let index = self.spoiler;
        self.spoiler += 1;
        if self.marks.revealed.contains(&index) {
            for span in spans {
                self.span(span, true, previous, runs);
            }
            return;
        }
        let hidden: String = spans.iter().map(span_text).collect();
        *previous = hidden.chars().next_back().or(*previous);
        self.raw += hidden.len();
        push(
            runs,
            mask(&hidden),
            Look::Hidden(Intent::RevealSpoiler(self.marks.message, index)),
            false,
        );
    }

    fn span(
        &mut self,
        span: &Span,
        in_spoiler: bool,
        previous: &mut Option<char>,
        runs: &mut Vec<Run>,
    ) {
        let text = span_text(span);
        match span {
            Span::Text { style, .. } => self.text(text, *style, in_spoiler, *previous, runs),
            Span::Code(_) => push(runs, text.to_owned(), Look::Code, in_spoiler),
            Span::Link { style, .. } => push(runs, text.to_owned(), Look::Link(*style), in_spoiler),
        }
        *previous = text.chars().next_back().or(*previous);
        self.raw += text.len();
    }

    /// Ordinary text, its mentions apart, outside the raw text's code.
    fn text(
        &self,
        text: &str,
        style: Emphasis,
        in_spoiler: bool,
        previous: Option<char>,
        runs: &mut Vec<Run>,
    ) {
        let start = self.raw;
        let in_code = |range: &Range<usize>| {
            let (from, to) = (start + range.start, start + range.end);
            self.marks
                .raw_code
                .iter()
                .any(|code| code.start < to && from < code.end)
        };
        let mut done = 0;
        for range in mention_ranges(text, self.marks.names, previous) {
            if in_code(&range) {
                continue;
            }
            let before = &text[done..range.start];
            push(runs, before.to_owned(), Look::Text(style), in_spoiler);
            let mention = text[range.clone()].to_owned();
            push(runs, mention, Look::Mention(style), in_spoiler);
            done = range.end;
        }
        push(runs, text[done..].to_owned(), Look::Text(style), in_spoiler);
    }
}

fn span_text(span: &Span) -> &str {
    match span {
        Span::Text { text, .. } | Span::Code(text) | Span::Link { url: text, .. } => text,
    }
}

/// Ajoute un morceau non vide.
fn push(runs: &mut Vec<Run>, text: String, look: Look, in_spoiler: bool) {
    if !text.is_empty() {
        runs.push(Run {
            text,
            look,
            in_spoiler,
        });
    }
}

#[cfg(test)]
mod tests;
