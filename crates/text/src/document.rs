//! Parsed document: blocks, lines and pieces.

/// Text of a message split for display: a sequence of blocks.
///
/// Rendered by [`parse`](crate::parse) (channel with formatting) or by
/// [`plain`](crate::plain) (channel without formatting).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Blocks in text order.
    pub blocks: Vec<Block>,
}

/// Block of a document (F191). Blocks do not nest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Neighbouring ordinary lines, empty lines included.
    Paragraph(Vec<Line>),
    /// Code block between two `` ``` `` lines: its content as written,
    /// lines separated by `\n`, without the language word (F192).
    Code(String),
    /// Quote: neighbouring lines starting with `> `, without that marker.
    Quote(Vec<Line>),
    /// Bullet list: neighbouring lines starting with `- `, without that marker.
    BulletList(Vec<Line>),
    /// Numbered list: neighbouring lines starting with a number followed by
    /// `. `.
    NumberedList(Vec<NumberedItem>),
}

/// Item of a numbered list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedItem {
    /// Number as written (ASCII digits, without the dot), displayed as is.
    pub number: String,
    /// Text of the item, after `. `.
    pub line: Line,
}

/// A line of text: its pieces, in order. Formatting never crosses a
/// line (F190).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// Pieces of the line; empty for an empty line.
    pub pieces: Vec<Piece>,
}

/// Piece of a line: visible as is, or hidden in a spoiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Visible piece.
    Span(Span),
    /// Spoiler (`||…||`, F193): its pieces, hidden until clicked. A spoiler
    /// written inside another merges into the one around it.
    Spoiler(Vec<Span>),
}

/// Elementary piece of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    /// Ordinary text with its styles.
    Text {
        /// Displayed text, formatting markers removed.
        text: String,
        /// Applied styles.
        style: Style,
    },
    /// Inline code (`` `…` ``): displayed as is, with no style, link or
    /// mention (F192).
    Code(String),
    /// Link (F201): the displayed text is exactly the opened address (F202).
    Link {
        /// Address, `http://` or `https://`.
        url: String,
        /// Applied styles (a link can be bold).
        style: Style,
    },
}

impl Span {
    /// Displayed text of the piece: the text, the code or the address.
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Text { text, .. } | Self::Code(text) | Self::Link { url: text, .. } => text,
        }
    }
}

/// Styles of a text, which combine freely (F190).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// Bold (`**…**`).
    pub bold: bool,
    /// Italic (`*…*`).
    pub italic: bool,
    /// Strikethrough (`~~…~~`).
    pub strike: bool,
}
