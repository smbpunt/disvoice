//! Document of a channel without formatting (F200).

use crate::document::{Block, Document, Line, Piece, Span, Style};
use crate::links::find_links;
use crate::split::{Part, split_at_ranges};

/// Splits a message of a channel without formatting: a single paragraph, one
/// line per line of the text, markers included, with its links (F200, F201).
///
/// Put back to back, the pieces of the lines, joined by `\n`, yield
/// exactly the original text.
pub fn plain(text: &str) -> Document {
    let lines = text.split('\n').map(plain_line).collect();
    Document {
        blocks: vec![Block::Paragraph(lines)],
    }
}

fn plain_line(line: &str) -> Line {
    let pieces = split_at_ranges(line, &find_links(line))
        .into_iter()
        .map(|part| {
            Piece::Span(match part {
                Part::Between(text) => Span::Text {
                    text: text.to_owned(),
                    style: Style::default(),
                },
                Part::Inside(url) => Span::Link {
                    url: url.to_owned(),
                    style: Style::default(),
                },
            })
        })
        .collect();
    Line { pieces }
}
