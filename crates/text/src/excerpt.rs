//! Extrait d'un message sur une ligne (F193) et extrait d'un résultat de
//! recherche (F222).

use std::ops::Range;

use crate::document::{Block, Document, Line, Piece};
use crate::fold::{fold_clusters, word_ranges};
use crate::search::Query;
use crate::split::{Part, split_at_ranges};

/// Nombre de caractères gardés, au plus, avant le premier mot trouvé dans
/// l'extrait d'un résultat de recherche (« peu avant », F222).
const LEAD_CHARS: usize = 20;

/// Marque d'un début de texte coupé.
const ELLIPSIS: &str = "…";

/// Extrait d'un message sur une ligne : rien n'y est cliquable, les mentions y
/// sont du texte ordinaire, un spoiler y reste masqué (F193). C'est
/// l'affichage qui le coupe à la place disponible.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Excerpt {
    segments: Vec<Segment>,
}

/// Morceau d'un extrait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Texte du morceau (jamais vide, sans saut de ligne).
    pub text: String,
    /// Façon de l'afficher.
    pub kind: SegmentKind,
}

/// Façon d'afficher un morceau d'extrait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentKind {
    /// Texte ordinaire.
    Text,
    /// Texte d'un spoiler, toujours masqué dans un extrait.
    Spoiler,
    /// Mot trouvé par une recherche, mis en évidence (jamais dans un spoiler).
    Highlight,
}

/// Extrait d'un message (F193) : le texte du document, sans signes de mise en
/// forme ni mot de langage (ils n'y sont plus), lignes jointes par une espace,
/// lignes vides omises. Les numéros d'une liste numérotée sont gardés (`1. `),
/// puisqu'ils sont affichés tels qu'écrits.
///
/// Pour un canal sans mise en forme, passer le document de
/// [`plain`](crate::plain) : l'extrait garde alors les signes, sans spoiler
/// masqué (F200).
pub fn excerpt(document: &Document) -> Excerpt {
    let mut out = Excerpt::default();
    for block in &document.blocks {
        match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                lines
                    .iter()
                    .for_each(|line| out.push_line(line_segments("", line)));
            }
            Block::NumberedList(items) => items.iter().for_each(|item| {
                let number = format!("{}. ", item.number);
                out.push_line(line_segments(&number, &item.line));
            }),
            Block::Code(code) => code.split('\n').for_each(|line| {
                out.push_line(vec![text_segment(line, SegmentKind::Text)]);
            }),
        }
    }
    out
}

/// Extrait d'un résultat de recherche (F222) : celui de [`excerpt`], où les
/// mots visibles qui commencent par un mot cherché sont mis en évidence en
/// entier. S'il y en a, l'extrait commence peu avant le premier (au début d'un
/// mot, précédé de « … ») ; sinon (mots trouvés seulement dans un spoiler ou
/// dans le mot de langage d'un bloc), il part du début, sans rien en évidence.
///
/// La règle de correspondance est celle de [`Query`] ; seule la découpe en
/// mots diffère, parce qu'elle se fait sur le texte affiché, signes retirés.
/// Deux limites connues en découlent :
///
/// - un mot coupé par des signes (`épi**nglé**`) est un seul mot affiché,
///   « épinglé » ; la recherche « ngl » trouve le message (mot « nglé » du
///   texte écrit) mais rien n'est mis en évidence ;
/// - à l'inverse, dans `mo**t** motif`, la recherche « mot » met en évidence
///   le « mot » affiché alors que le texte écrit n'a que « mo » et « t » : le
///   message est trouvé par « motif ».
pub fn search_excerpt(query: &Query, document: &Document) -> Excerpt {
    let mut out = Excerpt::default();
    for segment in excerpt(document).segments {
        match segment.kind {
            SegmentKind::Text => highlight(query, &segment.text, &mut out),
            SegmentKind::Spoiler | SegmentKind::Highlight => out.push(&segment.text, segment.kind),
        }
    }
    out.cut_before_first_highlight();
    out
}

impl Excerpt {
    /// Morceaux de l'extrait, dans l'ordre ; deux voisins sont toujours de
    /// genres différents. Vide pour un message sans texte visible.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// Ajoute du texte, fusionné avec le morceau précédent s'il est du même
    /// genre.
    fn push(&mut self, text: &str, kind: SegmentKind) {
        if text.is_empty() {
            return;
        }
        match self.segments.last_mut() {
            Some(last) if last.kind == kind => last.text.push_str(text),
            Some(_) | None => self.segments.push(text_segment(text, kind)),
        }
    }

    /// Ajoute une ligne, précédée d'une espace s'il y a déjà du texte. Une
    /// ligne faite seulement de blancs est omise.
    fn push_line(&mut self, line: Vec<Segment>) {
        if line.iter().all(|s| s.text.trim().is_empty()) {
            return;
        }
        if !self.segments.is_empty() {
            self.push(" ", SegmentKind::Text);
        }
        line.iter().for_each(|s| self.push(&s.text, s.kind));
    }

    /// Coupe le début de l'extrait s'il y a plus de [`LEAD_CHARS`] caractères
    /// avant le premier mot en évidence.
    fn cut_before_first_highlight(&mut self) {
        let Some(first) = self
            .segments
            .iter()
            .position(|s| s.kind == SegmentKind::Highlight)
        else {
            return;
        };
        let before: String = self
            .segments
            .iter()
            .take(first)
            .map(|s| s.text.as_str())
            .collect();
        let count = before.chars().count();
        if count <= LEAD_CHARS {
            return;
        }
        let from = before
            .char_indices()
            .nth(count - LEAD_CHARS)
            .map_or(before.len(), |(at, _)| at);
        let cut = cut_point(&before, from);
        let rest = std::mem::take(&mut self.segments);
        self.push(ELLIPSIS, SegmentKind::Text);
        drop_prefix(rest, cut)
            .iter()
            .for_each(|s| self.push(&s.text, s.kind));
    }
}

/// Endroit où couper `text` (ce qui précède le premier mot trouvé) pour en
/// garder au plus [`LEAD_CHARS`] caractères à partir de `from` (frontière de
/// caractère) : `from` s'il commence un mot, sinon le début du mot suivant ;
/// et `from` lui-même si aucun mot ne commence avant la fin (pas de blanc, ou
/// seulement celui qui précède le mot trouvé) : le contexte est alors gardé,
/// coupé au caractère.
fn cut_point(text: &str, from: usize) -> usize {
    let (head, tail) = text.split_at_checked(from).unwrap_or((text, ""));
    if head.ends_with(char::is_whitespace) {
        return from;
    }
    let next_word = tail
        .find(char::is_whitespace)
        .and_then(|blank| tail.get(blank..))
        .map(|after| text.len() - after.trim_start().len());
    next_word.filter(|&at| at < text.len()).unwrap_or(from)
}

/// Retire les `cut` premiers octets d'une suite de morceaux.
fn drop_prefix(segments: Vec<Segment>, mut cut: usize) -> Vec<Segment> {
    let mut kept = Vec::with_capacity(segments.len());
    for mut segment in segments {
        if cut >= segment.text.len() {
            cut -= segment.text.len();
            continue;
        }
        segment.text.drain(..cut);
        cut = 0;
        kept.push(segment);
    }
    kept
}

/// Ajoute un texte visible en mettant en évidence ses mots trouvés.
fn highlight(query: &Query, text: &str, out: &mut Excerpt) {
    for part in split_at_ranges(text, &hit_ranges(query, text)) {
        match part {
            Part::Between(text) => out.push(text, SegmentKind::Text),
            Part::Inside(word) => out.push(word, SegmentKind::Highlight),
        }
    }
}

/// Plages (dans `text`) des mots qui commencent par un mot cherché, avec la
/// même découpe en mots que la recherche.
fn hit_ranges(query: &Query, text: &str) -> Vec<Range<usize>> {
    let mut clusters: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let folded = fold_clusters(text, |original, folded| clusters.push((original, folded)));
    let original_of = |folded_at: usize| {
        let i = clusters.partition_point(|(_, f)| f.end <= folded_at);
        clusters.get(i).map(|(o, _)| o.clone())
    };
    word_ranges(&folded)
        .into_iter()
        .filter(|range| query.hits(&folded[range.clone()]))
        .filter_map(|range| {
            let start = original_of(range.start)?.start;
            let end = original_of(range.end.checked_sub(1)?)?.end;
            Some(start..end)
        })
        .collect()
}

/// Morceaux d'une ligne pour un extrait, précédés de `prefix` (numéro).
fn line_segments(prefix: &str, line: &Line) -> Vec<Segment> {
    let mut out = Excerpt::default();
    out.push(prefix, SegmentKind::Text);
    for piece in &line.pieces {
        match piece {
            Piece::Span(span) => out.push(span.text(), SegmentKind::Text),
            Piece::Spoiler(spans) => spans
                .iter()
                .for_each(|span| out.push(span.text(), SegmentKind::Spoiler)),
        }
    }
    out.segments
}

fn text_segment(text: &str, kind: SegmentKind) -> Segment {
    Segment {
        text: text.to_owned(),
        kind,
    }
}
