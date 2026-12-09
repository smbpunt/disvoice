//! Pliage (casse et accents) et découpage en mots (F221).
//!
//! Limites connues :
//!
//! - les écritures indiennes (devanagari, bengali…) perdent leurs signes
//!   voyelles, qui sont des marques : deux mots qui ne diffèrent que par eux se
//!   confondent ;
//! - les formes de compatibilité (chiffres pleine chasse `２`, exposants `²`,
//!   ligatures autres que `ﬁ` et `ﬂ`…) ne sont pas pliées vers leur forme
//!   ordinaire : `２０２６` ne trouve pas `2026`.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Plie un texte pour la recherche : minuscules (`char::to_lowercase`,
/// caractère par caractère), décomposition canonique (NFD), marques retirées
/// (toute la catégorie Mark, sélecteurs de variante compris), puis `œ`, `æ`,
/// `ß`, `ς`, `ø`, `ł`, `đ`, `ﬁ` et `ﬂ` remplacés par `oe`, `ae`, `ss`, `σ`,
/// `o`, `l`, `d`, `fi` et `fl`. Un caractère qui porte une marque englobante
/// (touches `1️⃣`, `#️⃣`) devient une espace. Le reste (ponctuation, emojis)
/// est gardé : [`words`] en fait des séparateurs.
///
/// `fold(&fold(t)) == fold(t)` pour tout texte `t`.
pub fn fold(text: &str) -> String {
    fold_clusters(text, |_, _| {})
}

/// Plie `text` comme [`fold`], et donne pour chaque groupe (un caractère et
/// les marques qui le suivent) sa plage dans `text` et sa plage dans le texte
/// plié.
pub(crate) fn fold_clusters(
    text: &str,
    mut each: impl FnMut(Range<usize>, Range<usize>),
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut buffer: Vec<char> = Vec::new();
    // Positions tirées de `char_indices` : frontières de caractère.
    let mut start = 0;
    for (at, c) in text.char_indices().skip(1) {
        if !is_combining_mark(c) {
            fold_cluster(
                &text[start..at],
                &mut buffer,
                &mut out,
                &mut each,
                start..at,
            );
            start = at;
        }
    }
    if start < text.len() {
        fold_cluster(
            &text[start..],
            &mut buffer,
            &mut out,
            &mut each,
            start..text.len(),
        );
    }
    out
}

/// Plie un groupe et note la correspondance de ses plages.
fn fold_cluster(
    cluster: &str,
    buffer: &mut Vec<char>,
    out: &mut String,
    each: &mut impl FnMut(Range<usize>, Range<usize>),
    range: Range<usize>,
) {
    let folded_start = out.len();
    buffer.clear();
    buffer.extend(cluster.chars().flat_map(char::to_lowercase).nfd());
    let mut i = 0;
    while let Some(&c) = buffer.get(i) {
        let mut next = i + 1;
        let mut enclosed = false;
        while let Some(&mark) = buffer.get(next).filter(|&&m| is_combining_mark(m)) {
            enclosed |= is_enclosing_mark(mark);
            next += 1;
        }
        if is_combining_mark(c) {
            // Marque sans caractère de base (début du texte) : retirée.
        } else if enclosed {
            out.push(' ');
        } else {
            push_folded(c, out);
        }
        i = next;
    }
    each(range, folded_start..out.len());
}

/// Marques englobantes (catégorie Me) : le caractère qui les porte devient un
/// symbole (touche `1️⃣`), donc un séparateur.
fn is_enclosing_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0488}'..='\u{0489}'
            | '\u{1ABE}'
            | '\u{20DD}'..='\u{20E0}'
            | '\u{20E2}'..='\u{20E4}'
            | '\u{A670}'..='\u{A672}'
    )
}

/// Pliage d'un caractère sans marque : ligatures et lettres que NFD ne
/// décompose pas (table écrite à la main).
fn push_folded(c: char, out: &mut String) {
    match c {
        'œ' => out.push_str("oe"),
        'æ' => out.push_str("ae"),
        'ß' => out.push_str("ss"),
        'ς' => out.push('σ'),
        'ø' => out.push('o'),
        'ł' => out.push('l'),
        'đ' => out.push('d'),
        'ﬁ' => out.push_str("fi"),
        'ﬂ' => out.push_str("fl"),
        other => out.push(other),
    }
}

/// Caractère d'un mot : lettre ou chiffre (`char::is_alphanumeric`), sauf les
/// symboles qu'Unicode range parmi les lettres : `ℹ`, lettres encerclées
/// (`Ⓐ` à `ⓩ`), lettres en carré et encerclées en négatif (`🄰` à `🆉`).
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
        && !matches!(c, '\u{2139}' | '\u{24B6}'..='\u{24E9}' | '\u{1F130}'..='\u{1F189}')
}

/// Mots d'un texte déjà plié par [`fold`] : suites maximales de lettres et de
/// chiffres. Emojis, ponctuation, `_`, apostrophes et signes de mise en forme
/// séparent les mots.
pub fn words(folded: &str) -> impl Iterator<Item = &str> {
    word_ranges(folded)
        .into_iter()
        .map(move |range| &folded[range])
}

/// Plages (en octets) des mots d'un texte plié, dans l'ordre.
pub(crate) fn word_ranges(folded: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (at, c) in folded.char_indices() {
        match (is_word_char(c), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                ranges.push(from..at);
                start = None;
            }
            (true, Some(_)) | (false, None) => {}
        }
    }
    if let Some(from) = start {
        ranges.push(from..folded.len());
    }
    ranges
}
