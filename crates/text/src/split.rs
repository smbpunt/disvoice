//! Découpe d'un texte selon des plages (code, liens, mots trouvés).

use std::ops::Range;

/// Morceau d'un texte découpé par [`split_at_ranges`].
pub(crate) enum Part<'a> {
    /// Texte entre deux plages (jamais vide).
    Between(&'a str),
    /// Texte d'une plage.
    Inside(&'a str),
}

/// Découpe `text` selon des plages (en octets) triées, disjointes et tombant
/// sur des frontières de caractère : rend dans l'ordre les morceaux entre les
/// plages et les plages elles-mêmes. Une plage qui ne respecte pas cela est
/// ignorée (son texte reste dans le morceau suivant) : rien ne panique.
pub(crate) fn split_at_ranges<'a>(text: &'a str, ranges: &[Range<usize>]) -> Vec<Part<'a>> {
    let mut parts = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut cursor = 0;
    for range in ranges {
        if let (Some(between), Some(inside)) =
            (text.get(cursor..range.start), text.get(range.clone()))
        {
            if !between.is_empty() {
                parts.push(Part::Between(between));
            }
            parts.push(Part::Inside(inside));
            cursor = range.end;
        }
    }
    if let Some(rest) = text.get(cursor..).filter(|rest| !rest.is_empty()) {
        parts.push(Part::Between(rest));
    }
    parts
}
