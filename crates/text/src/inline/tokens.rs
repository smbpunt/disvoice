//! Splitting of a line into tokens: code, links, text and runs of markers.

use std::ops::Range;

use crate::links::find_links;
use crate::split::{Part, split_at_ranges};

/// Token of a line, before the markers are paired.
#[derive(Debug)]
pub(super) enum Token<'a> {
    /// Text without formatting markers.
    Text(&'a str),
    /// Content of an inline code, without its backticks.
    Code(&'a str),
    /// Clickable address.
    Link(&'a str),
    /// Run of identical markers (`*`, `~` or `|`).
    Run(Run),
}

/// Family of a formatting marker within a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    /// `*` (italic) and `**` (bold).
    Star,
    /// `~~` (strikethrough).
    Tilde,
    /// `||` (spoiler).
    Pipe,
}

impl Sign {
    fn of(c: char) -> Option<Self> {
        match c {
            '*' => Some(Self::Star),
            '~' => Some(Self::Tilde),
            '|' => Some(Self::Pipe),
            _ => None,
        }
    }

    /// Character of the marker.
    pub(super) fn char(self) -> char {
        match self {
            Self::Star => '*',
            Self::Tilde => '~',
            Self::Pipe => '|',
        }
    }
}

/// Formatting applied by a pair of markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Bold,
    Italic,
    Strike,
    Spoiler,
}

impl Mark {
    /// Number of characters of the marker.
    pub(super) fn width(self) -> usize {
        match self {
            Self::Italic => 1,
            Self::Bold | Self::Strike | Self::Spoiler => 2,
        }
    }
}

/// Maximal run of the same marker, and what the pairing made of it.
#[derive(Debug)]
pub(super) struct Run {
    pub(super) sign: Sign,
    /// Number of characters of the run.
    pub(super) len: usize,
    /// Followed by a character that is not a blank (F190).
    pub(super) can_open: bool,
    /// Preceded by a character that is not a blank (F190).
    pub(super) can_close: bool,
    /// Pairs closed by the start of the run, from left to right.
    pub(super) closes: Vec<Mark>,
    /// Pairs opened by the end of the run, from the innermost (the
    /// rightmost) to the outermost.
    pub(super) opens: Vec<Mark>,
    /// Characters still available to open, during pairing.
    pub(super) open_left: usize,
}

impl Run {
    /// Characters of the run that stayed ordinary text.
    pub(super) fn literal_len(&self) -> usize {
        let used: usize = self
            .closes
            .iter()
            .chain(&self.opens)
            .map(|m| m.width())
            .sum();
        self.len.saturating_sub(used)
    }
}

/// Ranges (in bytes, backticks included) of the inline codes of a line.
///
/// A backtick opens if it is followed by a character that is not a blank;
/// the next one closes if it is preceded by a character that is not a blank and
/// the code is not empty. Otherwise that second backtick can in turn
/// open.
pub(crate) fn code_spans(line: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(open) = line.get(from..).and_then(|s| s.find('`')).map(|i| from + i) {
        // The backtick is ASCII: `open + 1` is a character boundary.
        let after = open + 1;
        let tail = line.get(after..).unwrap_or("");
        if !starts_with_non_blank(tail) {
            from = after;
            continue;
        }
        let Some(close) = tail.find('`').map(|i| after + i) else {
            break;
        };
        if close > after && ends_with_non_blank(line.get(..close).unwrap_or("")) {
            spans.push(open..close + 1);
            from = close + 1;
        } else {
            from = close;
        }
    }
    spans
}

fn starts_with_non_blank(text: &str) -> bool {
    text.chars().next().is_some_and(|c| !c.is_whitespace())
}

fn ends_with_non_blank(text: &str) -> bool {
    text.chars().next_back().is_some_and(|c| !c.is_whitespace())
}

/// Splits a line into tokens: inline code first, then links in the
/// rest, then runs of markers in the text.
pub(super) fn tokenize(line: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    for part in split_at_ranges(line, &code_spans(line)) {
        match part {
            Part::Between(text) => push_outside_code(text, &mut tokens),
            Part::Inside(code) => tokens.push(Token::Code(strip_backticks(code))),
        }
    }
    set_flanks(&mut tokens);
    tokens
}

fn push_outside_code<'a>(text: &'a str, tokens: &mut Vec<Token<'a>>) {
    for part in split_at_ranges(text, &find_links(text)) {
        match part {
            Part::Between(text) => push_runs(text, tokens),
            Part::Inside(url) => tokens.push(Token::Link(url)),
        }
    }
}

/// Content of an inline code, without its two backticks.
fn strip_backticks(code: &str) -> &str {
    code.strip_prefix('`')
        .and_then(|c| c.strip_suffix('`'))
        .unwrap_or(code)
}

/// Separates ordinary text from runs of markers.
fn push_runs<'a>(text: &'a str, tokens: &mut Vec<Token<'a>>) {
    // The positions come from `char_indices` and the markers are ASCII:
    // the slices below fall on character boundaries.
    let mut plain_start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let Some(sign) = Sign::of(c) else { continue };
        let mut len = 1;
        while chars.next_if(|&(_, next)| next == c).is_some() {
            len += 1;
        }
        if plain_start < at {
            tokens.push(Token::Text(&text[plain_start..at]));
        }
        tokens.push(Token::Run(Run {
            sign,
            len,
            can_open: false,
            can_close: false,
            closes: Vec::new(),
            opens: Vec::new(),
            open_left: 0,
        }));
        plain_start = at + len;
    }
    if plain_start < text.len() {
        tokens.push(Token::Text(&text[plain_start..]));
    }
}

/// Character at the edge of a token: `first` for the first, otherwise the last.
/// Code counts as its backtick, never a blank.
fn edge(token: &Token<'_>, first: bool) -> Option<char> {
    match token {
        Token::Text(text) | Token::Link(text) if first => text.chars().next(),
        Token::Text(text) | Token::Link(text) => text.chars().next_back(),
        Token::Code(_) => Some('`'),
        Token::Run(run) => Some(run.sign.char()),
    }
}

/// Computes, for each run of markers, whether it can open or close.
fn set_flanks(tokens: &mut [Token<'_>]) {
    for i in 0..tokens.len() {
        let before = i.checked_sub(1).and_then(|p| edge(&tokens[p], false));
        let after = tokens.get(i + 1).and_then(|t| edge(t, true));
        if let Some(Token::Run(run)) = tokens.get_mut(i) {
            run.can_open = after.is_some_and(|c| !c.is_whitespace());
            run.can_close = before.is_some_and(|c| !c.is_whitespace());
        }
    }
}
