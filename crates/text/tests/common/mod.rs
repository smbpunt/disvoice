//! Shared test tools: piece constructors and a deterministic
//! pseudo-random generator.

#![allow(dead_code)]

use disvoice_text::{Block, Document, Line, Piece, Span, Style};

/// Style with nothing set.
pub const PLAIN: Style = Style {
    bold: false,
    italic: false,
    strike: false,
};
pub const BOLD: Style = Style {
    bold: true,
    ..PLAIN
};
pub const ITALIC: Style = Style {
    italic: true,
    ..PLAIN
};
pub const STRIKE: Style = Style {
    strike: true,
    ..PLAIN
};

pub fn text(text: &str, style: Style) -> Span {
    Span::Text {
        text: text.to_owned(),
        style,
    }
}

pub fn link(url: &str, style: Style) -> Span {
    Span::Link {
        url: url.to_owned(),
        style,
    }
}

pub fn code(code: &str) -> Span {
    Span::Code(code.to_owned())
}

/// Line made of visible pieces.
pub fn line(spans: Vec<Span>) -> Line {
    Line {
        pieces: spans.into_iter().map(Piece::Span).collect(),
    }
}

/// Document of a single one-line paragraph.
pub fn one_line(pieces: Vec<Piece>) -> Document {
    Document {
        blocks: vec![Block::Paragraph(vec![Line { pieces }])],
    }
}

/// Document of a single paragraph of one line of visible pieces.
pub fn one_line_of(spans: Vec<Span>) -> Document {
    one_line(spans.into_iter().map(Piece::Span).collect())
}

/// All the pieces of a document outside code blocks, spoilers included, in
/// order.
pub fn all_spans(document: &Document) -> Vec<Span> {
    let lines = document.blocks.iter().flat_map(|block| match block {
        Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
            lines.iter().collect::<Vec<_>>()
        }
        Block::NumberedList(items) => items.iter().map(|item| &item.line).collect(),
        Block::Code(_) => Vec::new(),
    });
    lines
        .flat_map(|line| &line.pieces)
        .flat_map(|piece| match piece {
            Piece::Span(span) => vec![span.clone()],
            Piece::Spoiler(spans) => spans.clone(),
        })
        .collect()
}

/// Addresses of the links of a document, in order.
pub fn urls(document: &Document) -> Vec<String> {
    all_spans(document)
        .into_iter()
        .filter_map(|span| match span {
            Span::Link { url, .. } => Some(url),
            Span::Text { .. } | Span::Code(_) => None,
        })
        .collect()
}

/// Tricky pieces: markers, line and address starts, accented
/// letters, marks, emojis.
const PIECES: &[&str] = &[
    "*",
    "**",
    "***",
    "~",
    "~~",
    "|",
    "||",
    "`",
    "```",
    "\n",
    "\n```",
    "```rust\n",
    "\n```\n",
    "> ",
    "\n> ",
    "- ",
    "\n- ",
    "1. ",
    "\n12. ",
    " ",
    "\t",
    "a",
    "é",
    "e\u{301}",
    "Œ",
    "ß",
    "İ",
    "😀",
    "👍🏽",
    "1️⃣",
    "#️⃣",
    "🅰️",
    "ℹ️",
    "日本",
    "ﬁ",
    "Ⓐ",
    "\u{20DD}",
    "\u{301}",
    "\u{FE0F}",
    "(",
    ")",
    ".",
    ",",
    "!",
    "?",
    ":",
    "https://",
    "http://x.fr",
    "[t](",
    "@alice",
    "_",
    "'",
    "’",
    "Straße",
    "ΣΟΦΙΑΣ",
    "한국",
];

/// Pseudo-random generator (SplitMix64): reproducible, dependency-free.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// Any Unicode character (surrogates excluded).
    pub fn any_char(&mut self) -> char {
        loop {
            if let Some(c) = char::from_u32(self.below(0x11_0000) as u32) {
                return c;
            }
        }
    }

    /// Piece drawn mostly from [`PIECES`], sometimes any character.
    pub fn tricky_piece(&mut self) -> String {
        if self.below(8) == 0 {
            self.any_char().to_string()
        } else {
            PIECES[self.below(PIECES.len())].to_owned()
        }
    }

    /// String of at most `max` pieces drawn by [`Rng::tricky_piece`].
    pub fn tricky_string(&mut self, max: usize) -> String {
        let count = self.below(max + 1);
        (0..count).map(|_| self.tricky_piece()).collect()
    }

    /// String of at most `max` arbitrary characters.
    pub fn any_string(&mut self, max: usize) -> String {
        let count = self.below(max + 1);
        (0..count).map(|_| self.any_char()).collect()
    }
}
