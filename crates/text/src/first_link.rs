//! First link of a message, the one that gets a preview (F382), and the
//! spoiler that hides it (F393).

use crate::document::{Block, Document, Line, Piece, Span};

/// First `http://` or `https://` link of a document, outside code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstLink<'a> {
    /// The link, as written in the text (F201).
    pub url: &'a str,
    /// Rank of the spoiler that contains it, counted from 0 in the order
    /// of the document, as the client counts them to reveal one (F193);
    /// `None`: not in a spoiler.
    pub spoiler: Option<usize>,
}

/// First link of a document, outside code (F382), with the rank of its
/// spoiler. Give it [`parse`](crate::parse) of the text in a channel with
/// formatting, [`plain`](crate::plain) without: there, a link between
/// backticks counts, and there is no spoiler (F200).
pub fn first_link(document: &Document) -> Option<FirstLink<'_>> {
    let mut spoilers = 0;
    document
        .blocks
        .iter()
        .flat_map(lines)
        .find_map(|line| link_of_line(line, &mut spoilers))
}

/// Lines of a block; a code block has none (F192).
fn lines(block: &Block) -> Vec<&Line> {
    match block {
        Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
            lines.iter().collect()
        }
        Block::NumberedList(items) => items.iter().map(|item| &item.line).collect(),
        Block::Code(_) => Vec::new(),
    }
}

/// First link of a line; counts the spoilers passed on the way.
fn link_of_line<'a>(line: &'a Line, spoilers: &mut usize) -> Option<FirstLink<'a>> {
    for piece in &line.pieces {
        match piece {
            Piece::Span(span) => {
                if let Some(url) = link(span) {
                    return Some(FirstLink { url, spoiler: None });
                }
            }
            Piece::Spoiler(spans) => {
                let rank = *spoilers;
                *spoilers += 1;
                if let Some(url) = spans.iter().find_map(link) {
                    return Some(FirstLink {
                        url,
                        spoiler: Some(rank),
                    });
                }
            }
        }
    }
    None
}

fn link(span: &Span) -> Option<&str> {
    match span {
        Span::Link { url, .. } => Some(url),
        Span::Text { .. } | Span::Code(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, plain};

    fn first(text: &str) -> Option<(String, Option<usize>)> {
        first_link(&parse(text)).map(|link| (link.url.to_owned(), link.spoiler))
    }

    #[test]
    fn first_of_several_links() {
        assert_eq!(
            first("voir https://a.fr/x, puis http://b.org"),
            Some(("https://a.fr/x".to_owned(), None))
        );
    }

    #[test]
    fn link_in_code_is_ignored() {
        assert_eq!(
            first("`https://a.fr` et https://b.fr"),
            Some(("https://b.fr".to_owned(), None))
        );
        assert_eq!(
            first("```\nhttps://a.fr\n```\nhttps://b.fr"),
            Some(("https://b.fr".to_owned(), None))
        );
        assert_eq!(first("```\nhttps://a.fr\n```"), None);
    }

    #[test]
    fn link_in_a_spoiler_gives_its_rank() {
        assert_eq!(
            first("||chut|| > ||https://a.fr||"),
            Some(("https://a.fr".to_owned(), Some(1)))
        );
        assert_eq!(
            first("||un||\n> ||deux||\n- ||voir https://a.fr|| https://b.fr"),
            Some(("https://a.fr".to_owned(), Some(2)))
        );
        // A spoiler after the link does not change anything.
        assert_eq!(
            first("https://a.fr ||https://b.fr||"),
            Some(("https://a.fr".to_owned(), None))
        );
    }

    #[test]
    fn spoilers_in_lists_and_quotes_are_counted() {
        assert_eq!(
            first("1. ||a||\n2. ||b||\n\n> ||c https://a.fr||"),
            Some(("https://a.fr".to_owned(), Some(2)))
        );
    }

    #[test]
    fn without_formatting_backticks_and_bars_are_text() {
        let document = plain("`https://a.fr` ||https://b.fr||");
        assert_eq!(
            first_link(&document),
            Some(FirstLink {
                url: "https://a.fr",
                spoiler: None
            })
        );
        let document = plain("||https://b.fr||");
        assert_eq!(first_link(&document).map(|link| link.spoiler), Some(None));
    }

    #[test]
    fn no_link() {
        assert_eq!(first("rien ici"), None);
        assert_eq!(first(""), None);
        assert_eq!(first_link(&plain("")), None);
    }

    #[test]
    fn other_schemes_are_not_links() {
        assert_eq!(
            first("ftp://a.fr mailto:x@y.fr www.a.fr https://b.fr"),
            Some(("https://b.fr".to_owned(), None))
        );
        assert_eq!(first("ftp://a.fr"), None);
    }
}
