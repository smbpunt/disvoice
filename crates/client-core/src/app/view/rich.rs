//! Texte d'un message prêt à dessiner (F190 à F202) : blocs, lignes et
//! morceaux, tirés du document analysé une fois et gardé avec le message
//! (`crates/text`, [`super::super::model`]), avec les mentions mises en
//! évidence hors du code (F112, F198) et les spoilers masqués ou révélés
//! (F193). L'interface ne fait que dessiner ces morceaux.

use std::collections::BTreeSet;
use std::ops::Range;

use disvoice_protocol::MessageId;
use disvoice_text::{Block, Document, Line, Piece, Span};

use super::super::intent::Intent;
use super::mentions::mention_ranges;

/// Styles d'un morceau : gras, italique, barré (F190).
pub use disvoice_text::Style as Emphasis;

/// Texte d'un message, bloc par bloc (F191).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichText {
    /// Blocs dans l'ordre du texte.
    pub blocks: Vec<RichBlock>,
}

#[cfg(test)]
impl RichText {
    /// Tous les morceaux du texte, bloc après bloc (code en bloc exclu).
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

/// Bloc d'un message. Les blocs ne s'emboîtent pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichBlock {
    /// Lignes ordinaires, lignes vides comprises.
    Paragraph(Vec<RichLine>),
    /// Bloc de code, tel qu'écrit, sans mot de langage (F192) : police à
    /// chasse fixe, fond distinct, ni lien ni mention.
    Code(String),
    /// Citation, sans ses `> `.
    Quote(Vec<RichLine>),
    /// Liste à puces, sans ses `- `.
    BulletList(Vec<RichLine>),
    /// Liste numérotée, avec les numéros écrits.
    NumberedList(Vec<NumberedLine>),
}

/// Élément d'une liste numérotée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedLine {
    /// Numéro tel qu'écrit, sans le point.
    pub number: String,
    /// Texte de l'élément.
    pub line: RichLine,
}

/// Ligne d'un bloc : ses morceaux, dans l'ordre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichLine {
    /// Morceaux ; vide pour une ligne vide.
    pub runs: Vec<Run>,
}

/// Morceau de texte d'une ligne, avec son apparence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// Texte affiché. Pour un lien, c'est l'adresse ouverte (F202) ; pour
    /// un spoiler masqué, un cache sans le texte caché.
    pub text: String,
    /// Apparence et effet d'un clic.
    pub look: Look,
    /// Morceau d'un spoiler révélé : dessiné sur un fond distinct.
    pub in_spoiler: bool,
}

/// Apparence d'un morceau.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    /// Texte ordinaire.
    Text(Emphasis),
    /// `@pseudo` ou `@tous` retenu par le serveur (F112), hors du code
    /// (F198).
    Mention(Emphasis),
    /// Code en ligne : chasse fixe, fond distinct (F192).
    Code,
    /// Lien `http` ou `https` (F201) : un clic ouvre l'adresse affichée,
    /// le texte du morceau, dans le navigateur du système.
    Link(Emphasis),
    /// Spoiler masqué (F193) : un clic le révèle. Rien de ce qu'il cache
    /// n'est cliquable, liens compris.
    Hidden(Intent),
}

/// Ce que le dessin d'un message doit savoir en plus de son document.
pub(super) struct Marks<'a> {
    /// Message dessiné.
    pub(super) message: MessageId,
    /// Pseudos mentionnés que le serveur a retenus (F112).
    pub(super) names: &'a [&'a str],
    /// Rangs des spoilers révélés (F193).
    pub(super) revealed: &'a BTreeSet<usize>,
    /// Plages de code du texte brut quand le canal est sans mise en forme
    /// (F198, F200) : ses lignes sont alors celles du texte, signes
    /// compris. Vide si le canal a la mise en forme : le code y est déjà à
    /// part.
    pub(super) raw_code: &'a [Range<usize>],
}

/// Caractère qui remplace, dans un spoiler masqué, tout ce qui n'est pas
/// un blanc : le texte caché n'est pas dessiné, même en partie (un emoji
/// en couleur se verrait sous un fond uni), et les blancs gardés laissent
/// le cache passer à la ligne comme le texte.
const MASK: char = 'x';

/// Texte d'un message, morceau par morceau.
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

/// Cache d'un spoiler masqué : même nombre de caractères, blancs gardés.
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
    /// Position dans le texte brut du prochain caractère, comptée pour un
    /// canal sans mise en forme seulement (ses morceaux, bout à bout,
    /// rendent le texte).
    raw: usize,
    /// Rang du prochain spoiler du message.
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

    /// Texte ordinaire, ses mentions à part, hors du code du texte brut.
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
