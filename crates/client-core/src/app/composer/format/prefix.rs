//! « Citation » et « Liste » : signe en début de ligne (F191, F195).

use std::ops::Range;

use super::{Edits, Lean, line_start, lines};

/// « Citation » et « Liste » : signe au début de chaque ligne touchée
/// (lignes vides laissées, sauf si toutes le sont), ou enlevé si toutes
/// l'ont déjà.
pub(super) fn prefix_edits(
    text: &str,
    selection: Range<usize>,
    prefix: &str,
) -> (Edits, Range<usize>) {
    // Une sélection qui finit au début d'une ligne ne la touche pas.
    let last = if !selection.is_empty() && line_start(text, selection.end) == selection.end {
        selection.end - 1
    } else {
        selection.end
    };
    let first = line_start(text, selection.start);
    let touched: Vec<Range<usize>> = lines(text)
        .filter(|line| line.end >= first && line.start <= last)
        .collect();
    let filled: Vec<Range<usize>> = touched
        .iter()
        .filter(|line| !text[(*line).clone()].trim().is_empty())
        .cloned()
        .collect();
    let considered = if filled.is_empty() { touched } else { filled };
    let starts = |line: &Range<usize>| text[line.clone()].starts_with(prefix);
    let mut edits = Edits::default();
    if considered.iter().all(starts) {
        for line in &considered {
            edits.push(line.start..line.start + prefix.len(), "");
        }
    } else {
        for line in considered.iter().filter(|line| !starts(line)) {
            edits.push(line.start..line.start, prefix);
        }
    }
    let selection = edits.map(selection.start, Lean::After)..edits.map(selection.end, Lean::After);
    (edits, selection)
}
