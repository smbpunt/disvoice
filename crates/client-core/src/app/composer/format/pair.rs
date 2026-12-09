//! Boutons à paire de signes (gras, italique, barré, code en ligne,
//! spoiler) : autour du curseur ou de chaque ligne de la sélection.
//!
//! Ce qui est déjà mis en forme est demandé à l'analyseur ([`read`]) ;
//! un ajout n'est gardé que si l'analyseur lit ensuite toute la ligne
//! sélectionnée avec la mise en forme, sans signe resté visible.

use std::ops::Range;

use super::block::code_block;
use super::{Edits, FormatButton, Lean, Pair, Run, line_start, read, segments, trimmed};

/// Paire : autour du curseur, de chaque ligne de la sélection, ou bloc de
/// code sur plusieurs lignes.
pub(super) fn pair_edits(
    text: &str,
    selection: Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> (Edits, Range<usize>) {
    let segments = segments(text, &selection);
    if segments.is_empty() {
        return at_cursor(text, selection.end, pair);
    }
    if button == FormatButton::Code && segments.len() > 1 {
        let block = segments[0].start..segments[segments.len() - 1].end;
        return code_block(text, block);
    }
    let segments: Vec<Range<usize>> = segments
        .into_iter()
        .map(|segment| after_marker(text, segment))
        .filter(|segment| !segment.is_empty())
        .collect();
    let covered: Vec<bool> = segments
        .iter()
        .map(|segment| read::covers(text, segment, button))
        .collect();
    let all_covered = covered.iter().all(|covered| *covered);
    let mut edits = Edits::default();
    for (segment, covered) in segments.iter().zip(covered) {
        let found = match (all_covered, covered) {
            (true, _) => unformatted(text, segment, pair, button),
            (false, false) => formatted(text, segment, pair, button),
            (false, true) => None,
        };
        found.into_iter().flatten().for_each(|(range, insert)| {
            edits.push(range, &insert);
        });
    }
    let (Some(first), Some(last)) = (segments.first(), segments.last()) else {
        return (edits, selection);
    };
    let selection = edits.map(first.start, Lean::After)..edits.map(last.end, Lean::Before);
    (edits, selection)
}

type Changes = Vec<(Range<usize>, String)>;

/// Une ligne de liste ou de citation est mise en forme après son signe de
/// début de ligne, qui doit rester en tête pour être lu.
fn after_marker(text: &str, segment: Range<usize>) -> Range<usize> {
    let start = line_start(text, segment.start);
    let content = start + read::marker_len(&text[start..super::line_end(text, start)]);
    if segment.start < content {
        trimmed(text, content.min(segment.end)..segment.end)
    } else {
        segment
    }
}

/// Ligne déjà mise en forme : signes juste dedans ou juste autour
/// enlevés, sinon la ligne est sortie de la mise en forme qui l'entoure.
/// Gardé seulement si l'analyseur ne la lit plus mise en forme.
fn unformatted(
    text: &str,
    segment: &Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> Option<Changes> {
    let (left, right) = sides(text, segment, pair.ch);
    if pair.present(left.run()) && pair.present(right.run()) {
        let outside = left.outside.min(pair.count);
        let right_outside = right.outside.min(pair.count);
        return Some(vec![
            (
                segment.start - outside..segment.start + pair.count - outside,
                String::new(),
            ),
            (
                segment.end - (pair.count - right_outside)..segment.end + right_outside,
                String::new(),
            ),
        ]);
    }
    let changes = wrap(segment, pair, Vec::new());
    checked(text, segment, button, changes, false)
}

/// Ligne pas (ou pas entièrement) mise en forme : entourée de signes,
/// ou, si l'analyseur ne lit pas le résultat, entourée après avoir retiré
/// les signes du même bouton qu'elle contient. `None` si aucune écriture
/// n'est lue correctement : la ligne est laissée.
fn formatted(
    text: &str,
    segment: &Range<usize>,
    pair: Pair,
    button: FormatButton,
) -> Option<Changes> {
    let plain = wrap(segment, pair, Vec::new());
    checked(text, segment, button, plain, true).or_else(|| {
        let merged = wrap(segment, pair, inner_signs(text, segment, pair, button));
        checked(text, segment, button, merged, true)
    })
}

/// Signes ajoutés aux deux bords de `segment`, autour de `inside`.
fn wrap(segment: &Range<usize>, pair: Pair, inside: Changes) -> Changes {
    let signs = pair.text();
    let mut changes = vec![(segment.start..segment.start, signs.clone())];
    changes.extend(inside);
    changes.push((segment.end..segment.end, signs));
    changes
}

/// `changes` gardés si l'analyseur lit ensuite la ligne avec (`wanted`)
/// ou sans la mise en forme, et affiche le même texte qu'avant.
fn checked(
    text: &str,
    segment: &Range<usize>,
    button: FormatButton,
    changes: Changes,
    wanted: bool,
) -> Option<Changes> {
    let mut edits = Edits::default();
    for (range, insert) in &changes {
        edits.push(range.clone(), insert);
    }
    let after = edits.apply(text);
    let moved = edits.map(segment.start, Lean::After)..edits.map(segment.end, Lean::Before);
    let reads = read::covers(&after, &moved, button) == wanted;
    (reads && read::visible_text(&after) == read::visible_text(text)).then_some(changes)
}

/// Une couche de signes de `button` retirée de chaque suite de signes
/// dans `segment` (pour le code : les accents graves des codes en ligne).
fn inner_signs(text: &str, segment: &Range<usize>, pair: Pair, button: FormatButton) -> Changes {
    if button == FormatButton::Code {
        return disvoice_text::code_ranges(text)
            .into_iter()
            .filter(|code| segment.start <= code.start && code.end <= segment.end)
            .filter(|code| !text[code.clone()].starts_with("``"))
            .flat_map(|code| {
                [
                    (code.start..code.start + 1, String::new()),
                    (code.end - 1..code.end, String::new()),
                ]
            })
            .collect();
    }
    let part = &text[segment.clone()];
    let mut changes = Vec::new();
    let mut at = 0;
    while let Some(found) = part[at..].find(pair.ch) {
        let start = at + found;
        let len = part[start..].chars().take_while(|c| *c == pair.ch).count();
        let removed = match pair.run {
            Run::AtLeast if len >= pair.count => pair.count,
            Run::Odd if len % 2 == 1 => 1,
            Run::AtLeast | Run::Odd | Run::One => 0,
        };
        if removed > 0 {
            let from = segment.start + start;
            changes.push((from..from + removed, String::new()));
        }
        at = start + len;
    }
    changes
}

/// Sans sélection : la paire vide autour du curseur est enlevée, sinon une
/// paire est insérée, curseur dedans. La paire est vide si l'analyseur la
/// laisse en texte ordinaire ([`read::empty_pair`]) : `a**‸**b` l'est,
/// `*a*‸*b*` ne l'est pas.
fn at_cursor(text: &str, cursor: usize, pair: Pair) -> (Edits, Range<usize>) {
    let left = run_back(text, cursor, 0, pair.ch);
    let right = run_forward(text, cursor, text.len(), pair.ch);
    let signs = pair.text();
    let mut edits = Edits::default();
    if pair.present(left) && pair.present(right) && read::empty_pair(text, cursor, &signs) {
        edits.push(cursor - pair.count..cursor + pair.count, "");
        let at = cursor - pair.count;
        return (edits, at..at);
    }
    edits.push(cursor..cursor, &format!("{signs}{signs}"));
    let at = cursor + pair.count;
    (edits, at..at)
}

/// Signes collés à un bord d'une ligne sélectionnée : dehors (avant le
/// début, après la fin) et dedans.
#[derive(Debug, Clone, Copy)]
struct Side {
    outside: usize,
    inside: usize,
}

impl Side {
    fn run(self) -> usize {
        self.outside + self.inside
    }
}

fn sides(text: &str, segment: &Range<usize>, ch: char) -> (Side, Side) {
    let left_inside = run_forward(text, segment.start, segment.end, ch);
    let left = Side {
        outside: run_back(text, segment.start, 0, ch),
        inside: left_inside,
    };
    let right = Side {
        inside: run_back(text, segment.end, segment.start + left_inside, ch),
        outside: run_forward(text, segment.end, text.len(), ch),
    };
    (left, right)
}

/// Nombre de `ch` juste avant `at`, sans descendre sous `floor`.
fn run_back(text: &str, at: usize, floor: usize, ch: char) -> usize {
    text[floor..at]
        .chars()
        .rev()
        .take_while(|c| *c == ch)
        .count()
}

/// Nombre de `ch` juste après `at`, sans dépasser `ceiling`.
fn run_forward(text: &str, at: usize, ceiling: usize, ch: char) -> usize {
    text[at..ceiling].chars().take_while(|c| *c == ch).count()
}
