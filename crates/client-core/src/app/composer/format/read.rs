//! Lecture du brouillon par l'analyseur (`disvoice_text::parse`) : les
//! boutons ne réécrivent aucune règle de mise en forme, ils demandent à
//! l'analyseur ce qu'il lit.
//!
//! Le document analysé ne garde pas les positions : elles sont retrouvées
//! en suivant, dans l'ordre, les caractères affichés qui ne sont pas des
//! signes jusqu'au même caractère du texte. Un caractère enlevé par
//! l'analyseur (début de citation ou de liste, clôture de bloc) et égal au
//! suivant affiché peut décaler cette lecture : cas sans effet sur les
//! sélections ordinaires.

use std::ops::Range;

use disvoice_text::{Block, Document, Line, Piece, Span, Style};

use super::FormatButton;

/// Caractères des signes de mise en forme en ligne.
const SIGNS: [char; 4] = ['*', '~', '|', '`'];

/// Aspect d'un caractère affiché.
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

/// Texte affiché du brouillon, signes restés du texte ordinaire compris,
/// lignes séparées par `\n`.
pub(super) fn visible_text(text: &str) -> String {
    shown(&disvoice_text::parse(text))
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// Tout ce que l'analyseur affiche de `segment` (hors signes) porte-t-il
/// la mise en forme de `button` ? `false` s'il n'en affiche rien.
pub(super) fn covers(text: &str, segment: &Range<usize>, button: FormatButton) -> bool {
    let mut inside = located(text)
        .into_iter()
        .filter(|(at, _)| segment.contains(at))
        .peekable();
    inside.peek().is_some() && inside.all(|(_, look)| look.has(button))
}

/// Les signes `signs` juste avant et juste après `cursor` sont-ils une
/// paire vide, c'est-à-dire laissés en texte ordinaire par l'analyseur ?
/// Un blanc posé au curseur les sépare : collés à du texte des deux côtés
/// (`*a*‸*b*`), ils ferment et ouvrent une mise en forme et disparaissent
/// de l'affichage ; une paire vide, elle, reste affichée.
pub(super) fn empty_pair(text: &str, cursor: usize, signs: &str) -> bool {
    let probe = format!("{} {}", &text[..cursor], &text[cursor..]);
    let pair = format!("{signs} {signs}");
    visible_text(&probe).matches(&pair).count() >= probe.matches(&pair).count()
}

/// Longueur du signe de début de ligne (citation, puce, numéro) que
/// l'analyseur lit au début de `line`, 0 s'il n'y en a pas.
pub(super) fn marker_len(line: &str) -> usize {
    match disvoice_text::parse(line).blocks.as_slice() {
        [Block::Quote(_) | Block::BulletList(_)] => 2,
        [Block::NumberedList(items)] => items.first().map_or(0, |item| item.number.len() + 2),
        _ => 0,
    }
}

/// Position et aspect de chaque caractère affiché qui n'est pas un signe.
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

/// Caractères affichés du document, dans l'ordre, avec leur aspect.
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
