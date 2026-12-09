//! Découpage d'une ligne en jetons : code, liens, texte et suites de signes.

use std::ops::Range;

use crate::links::find_links;
use crate::split::{Part, split_at_ranges};

/// Jeton d'une ligne, avant l'appariement des signes.
#[derive(Debug)]
pub(super) enum Token<'a> {
    /// Texte sans signe de mise en forme.
    Text(&'a str),
    /// Contenu d'un code en ligne, sans ses accents graves.
    Code(&'a str),
    /// Adresse cliquable.
    Link(&'a str),
    /// Suite de signes identiques (`*`, `~` ou `|`).
    Run(Run),
}

/// Famille d'un signe de mise en forme dans une ligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    /// `*` (italique) et `**` (gras).
    Star,
    /// `~~` (barré).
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

    /// Caractère du signe.
    pub(super) fn char(self) -> char {
        match self {
            Self::Star => '*',
            Self::Tilde => '~',
            Self::Pipe => '|',
        }
    }
}

/// Mise en forme posée par une paire de signes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mark {
    Bold,
    Italic,
    Strike,
    Spoiler,
}

impl Mark {
    /// Nombre de caractères du signe.
    pub(super) fn width(self) -> usize {
        match self {
            Self::Italic => 1,
            Self::Bold | Self::Strike | Self::Spoiler => 2,
        }
    }
}

/// Suite maximale d'un même signe, et ce que l'appariement en a fait.
#[derive(Debug)]
pub(super) struct Run {
    pub(super) sign: Sign,
    /// Nombre de caractères de la suite.
    pub(super) len: usize,
    /// Suivie d'un caractère qui n'est pas un blanc (F190).
    pub(super) can_open: bool,
    /// Précédée d'un caractère qui n'est pas un blanc (F190).
    pub(super) can_close: bool,
    /// Paires fermées par le début de la suite, de gauche à droite.
    pub(super) closes: Vec<Mark>,
    /// Paires ouvertes par la fin de la suite, de la plus intérieure (la plus
    /// à droite) à la plus extérieure.
    pub(super) opens: Vec<Mark>,
    /// Caractères encore disponibles pour ouvrir, pendant l'appariement.
    pub(super) open_left: usize,
}

impl Run {
    /// Caractères de la suite restés du texte ordinaire.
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

/// Plages (en octets, accents graves compris) des codes en ligne d'une ligne.
///
/// Un accent grave ouvre s'il est suivi d'un caractère qui n'est pas un blanc ;
/// le suivant ferme s'il est précédé d'un caractère qui n'est pas un blanc et
/// que le code n'est pas vide. Sinon ce second accent grave peut à son tour
/// ouvrir.
pub(crate) fn code_spans(line: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(open) = line.get(from..).and_then(|s| s.find('`')).map(|i| from + i) {
        // L'accent grave est ASCII : `open + 1` est une frontière de caractère.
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

/// Découpe une ligne en jetons : code en ligne d'abord, puis liens dans le
/// reste, puis suites de signes dans le texte.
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

/// Contenu d'un code en ligne, sans ses deux accents graves.
fn strip_backticks(code: &str) -> &str {
    code.strip_prefix('`')
        .and_then(|c| c.strip_suffix('`'))
        .unwrap_or(code)
}

/// Sépare le texte ordinaire des suites de signes.
fn push_runs<'a>(text: &'a str, tokens: &mut Vec<Token<'a>>) {
    // Les positions viennent de `char_indices` et les signes sont ASCII :
    // les tranches ci-dessous tombent sur des frontières de caractère.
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

/// Caractère au bord d'un jeton : `first` pour le premier, sinon le dernier.
/// Le code compte pour son accent grave, jamais un blanc.
fn edge(token: &Token<'_>, first: bool) -> Option<char> {
    match token {
        Token::Text(text) | Token::Link(text) if first => text.chars().next(),
        Token::Text(text) | Token::Link(text) => text.chars().next_back(),
        Token::Code(_) => Some('`'),
        Token::Run(run) => Some(run.sign.char()),
    }
}

/// Calcule, pour chaque suite de signes, si elle peut ouvrir ou fermer.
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
