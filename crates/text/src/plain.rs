//! Document d'un canal sans mise en forme (F200).

use crate::document::{Block, Document, Line, Piece, Span, Style};
use crate::links::find_links;
use crate::split::{Part, split_at_ranges};

/// Découpe un message d'un canal sans mise en forme : un seul paragraphe, une
/// ligne par ligne du texte, signes compris, avec ses liens (F200, F201).
///
/// Remis bout à bout, les morceaux des lignes, joints par `\n`, rendent
/// exactement le texte d'origine.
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
