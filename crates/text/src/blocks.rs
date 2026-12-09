//! Mise en forme par blocs (F191, F192) et plages de code (F198).

use std::ops::Range;

use crate::document::{Block, Document, Line, NumberedItem};
use crate::inline::{code_spans, parse_line};

/// Ligne d'un message, classée, avec sa position dans le texte.
enum Item<'a> {
    /// Bloc de code complet : plage de la ligne d'ouverture à la fin de la
    /// ligne de fermeture, et contenu.
    Code {
        range: Range<usize>,
        content: &'a str,
    },
    /// Ligne ordinaire, de citation ou de liste : son genre, et son texte
    /// après le signe de début de ligne, avec la position de ce texte.
    Line {
        kind: LineKind<'a>,
        text: &'a str,
        offset: usize,
    },
}

/// Genre d'une ligne hors bloc de code.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind<'a> {
    Plain,
    Quote,
    Bullet,
    /// Élément numéroté, avec son numéro tel qu'écrit.
    Numbered(&'a str),
}

/// Analyse la mise en forme d'un message (F190 à F194).
///
/// N'échoue jamais : un signe sans son pendant reste du texte ordinaire. Le
/// travail est au pire quadratique dans la longueur d'une ligne, et ne
/// boucle sur aucune entrée.
///
/// Les lignes vides (ou faites seulement de blancs) du début et de la fin du
/// message sont omises : aucun bloc n'est fait que de ces lignes. Un message
/// sans autre ligne, `""` compris, rend donc `Document::default()`, sans
/// bloc. Les lignes vides entre deux lignes de texte sont gardées.
pub fn parse(text: &str) -> Document {
    let mut items = items(text);
    let end = items
        .iter()
        .rposition(|item| !is_blank(item))
        .map_or(0, |last| last + 1);
    items.truncate(end);
    let start = items.iter().position(|item| !is_blank(item)).unwrap_or(end);
    let mut blocks: Vec<Block> = Vec::new();
    for item in items.into_iter().skip(start) {
        match item {
            Item::Code { content, .. } => blocks.push(Block::Code(content.to_owned())),
            Item::Line { kind, text, .. } => push_line(&mut blocks, kind, parse_line(text)),
        }
    }
    Document { blocks }
}

/// Ligne ordinaire vide ou faite seulement de blancs.
fn is_blank(item: &Item<'_>) -> bool {
    match item {
        Item::Line {
            kind: LineKind::Plain,
            text,
            ..
        } => text.trim().is_empty(),
        Item::Line { .. } | Item::Code { .. } => false,
    }
}

/// Plages (en octets) du code d'un message : codes en ligne avec leurs accents
/// graves, blocs de code de la ligne d'ouverture à la ligne de fermeture
/// comprises. Une mention qui commence dans l'une d'elles n'est pas active
/// (F198), quel que soit le réglage du canal.
pub fn code_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    for item in items(text) {
        match item {
            Item::Code { range, .. } => ranges.push(range),
            Item::Line { text, offset, .. } => ranges.extend(
                code_spans(text)
                    .into_iter()
                    .map(|span| span.start + offset..span.end + offset),
            ),
        }
    }
    ranges
}

/// Ajoute une ligne analysée au dernier bloc s'il est du même genre, sinon
/// ouvre un nouveau bloc.
fn push_line(blocks: &mut Vec<Block>, kind: LineKind<'_>, line: Line) {
    match (kind, blocks.last_mut()) {
        (LineKind::Plain, Some(Block::Paragraph(lines)))
        | (LineKind::Quote, Some(Block::Quote(lines)))
        | (LineKind::Bullet, Some(Block::BulletList(lines))) => lines.push(line),
        (LineKind::Numbered(number), Some(Block::NumberedList(items))) => {
            items.push(numbered(number, line));
        }
        (LineKind::Plain, _) => blocks.push(Block::Paragraph(vec![line])),
        (LineKind::Quote, _) => blocks.push(Block::Quote(vec![line])),
        (LineKind::Bullet, _) => blocks.push(Block::BulletList(vec![line])),
        (LineKind::Numbered(number), _) => {
            blocks.push(Block::NumberedList(vec![numbered(number, line)]));
        }
    }
}

fn numbered(number: &str, line: Line) -> NumberedItem {
    NumberedItem {
        number: number.to_owned(),
        line,
    }
}

/// Découpe un message en lignes classées. Un bloc de code n'existe que s'il
/// est refermé ; sinon sa ligne d'ouverture est une ligne ordinaire (F194).
fn items(text: &str) -> Vec<Item<'_>> {
    let lines = split_lines(text);
    let closes = next_fence_close(&lines);
    let mut items = Vec::with_capacity(lines.len());
    let mut i = 0;
    while let Some(&(start, line)) = lines.get(i) {
        let close = closes.get(i + 1).copied().flatten();
        if let Some(j) = close.filter(|_| is_fence_open(line)) {
            items.push(code_item(text, &lines, i, j));
            i = j + 1;
        } else {
            let (kind, prefix) = classify(line);
            items.push(Item::Line {
                kind,
                text: line.get(prefix..).unwrap_or(""),
                offset: start + prefix,
            });
            i += 1;
        }
    }
    items
}

/// Pour chaque ligne `i`, la première ligne de fermeture d'un bloc de code à
/// partir de `i` (comprise), s'il y en a une.
fn next_fence_close(lines: &[(usize, &str)]) -> Vec<Option<usize>> {
    let mut next = vec![None; lines.len()];
    let mut found = None;
    for (i, &(_, line)) in lines.iter().enumerate().rev() {
        if is_fence_close(line) {
            found = Some(i);
        }
        next[i] = found;
    }
    next
}

/// Bloc de code ouvert à la ligne `open` et fermé à la ligne `close`.
fn code_item<'a>(text: &'a str, lines: &[(usize, &'a str)], open: usize, close: usize) -> Item<'a> {
    let (open_start, open_line) = lines.get(open).copied().unwrap_or((0, ""));
    let (close_start, close_line) = lines.get(close).copied().unwrap_or((0, ""));
    let content_start = open_start + open_line.len() + 1;
    // Sans ligne de contenu, le contenu est vide (le `\n` d'ouverture est
    // aussi celui qui précède la fermeture).
    let content = text
        .get(content_start..close_start.saturating_sub(1))
        .unwrap_or("");
    Item::Code {
        range: open_start..close_start + close_line.len(),
        content,
    }
}

/// Lignes du texte (séparées par `\n`), avec la position de leur début.
fn split_lines(text: &str) -> Vec<(usize, &str)> {
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let at = start;
            start += line.len() + 1;
            (at, line)
        })
        .collect()
}

/// Ligne d'ouverture d'un bloc de code : `` ``` ``, éventuellement suivi d'un
/// mot collé (le nom de langage, F192), puis de blancs.
fn is_fence_open(line: &str) -> bool {
    line.trim_end()
        .strip_prefix("```")
        .is_some_and(|word| !word.contains(|c: char| c.is_whitespace() || c == '`'))
}

/// Ligne de fermeture d'un bloc de code : `` ``` `` seul, puis des blancs.
fn is_fence_close(line: &str) -> bool {
    line.trim_end() == "```"
}

/// Genre d'une ligne et longueur de son signe de début de ligne.
fn classify(line: &str) -> (LineKind<'_>, usize) {
    if line.starts_with("> ") {
        return (LineKind::Quote, 2);
    }
    if line.starts_with("- ") {
        return (LineKind::Bullet, 2);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if let Some((number, rest)) = line.split_at_checked(digits)
        && digits > 0
        && rest.starts_with(". ")
    {
        return (LineKind::Numbered(number), digits + 2);
    }
    (LineKind::Plain, 0)
}
