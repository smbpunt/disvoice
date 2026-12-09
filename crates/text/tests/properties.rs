//! Propriétés vérifiées sur des chaînes tirées au hasard (générateur
//! déterministe) et, pour le pliage, sur chaque caractère d'Unicode.

mod common;

use common::Rng;
use disvoice_text::{
    Block, Document, Piece, Query, Span, code_ranges, excerpt, fold, index_text, matches, parse,
    plain, search_excerpt, words,
};

const RUNS: usize = 5_000;

/// Texte d'un document de `plain`, remis bout à bout.
fn rebuild(document: &Document) -> String {
    let mut lines = Vec::new();
    for block in &document.blocks {
        let Block::Paragraph(block_lines) = block else {
            panic!("plain ne rend que des paragraphes : {block:?}");
        };
        for line in block_lines {
            let mut text = String::new();
            for piece in &line.pieces {
                match piece {
                    Piece::Span(Span::Text { text: t, .. }) => text.push_str(t),
                    Piece::Span(Span::Link { url, .. }) => text.push_str(url),
                    Piece::Span(Span::Code(_)) | Piece::Spoiler(_) => {
                        panic!("plain ne rend ni code ni spoiler : {piece:?}")
                    }
                }
            }
            lines.push(text);
        }
    }
    lines.join("\n")
}

fn strings(seed: u64) -> impl Iterator<Item = String> {
    let mut rng = Rng::new(seed);
    (0..RUNS).map(move |i| {
        if i % 4 == 0 {
            rng.any_string(60)
        } else {
            rng.tricky_string(60)
        }
    })
}

#[test]
fn plain_rebuilds_the_original_text() {
    for text in strings(1) {
        assert_eq!(rebuild(&plain(&text)), text, "{text:?}");
    }
}

#[test]
fn parse_and_excerpts_never_panic() {
    // Une panique ou une boucle sans fin ferait échouer ou bloquer ce test.
    for text in strings(2) {
        let document = parse(&text);
        let _ = excerpt(&document);
        let _ = search_excerpt(&Query::new(&text), &document);
        let _ = search_excerpt(&Query::new("a ab é"), &plain(&text));
        for range in code_ranges(&text) {
            assert!(text.get(range.clone()).is_some(), "{range:?} dans {text:?}");
        }
    }
}

#[test]
fn parse_long_runs_of_signs() {
    for sign in [
        "*", "~", "|", "`", "> ", "- ", "1. ", "```\n", "a*", "*a", "||a",
    ] {
        let text = sign.repeat(2_000);
        let _ = parse(&text);
        let _ = code_ranges(&text);
    }
}

#[test]
fn excerpt_segments_are_never_empty_nor_multiline() {
    for text in strings(3) {
        for document in [parse(&text), plain(&text)] {
            for segment in excerpt(&document).segments() {
                assert!(!segment.text.is_empty(), "{text:?}");
                assert!(!segment.text.contains('\n'), "{text:?}");
            }
        }
    }
}

#[test]
fn fold_is_idempotent_on_any_string() {
    for text in strings(4) {
        let once = fold(&text);
        assert_eq!(fold(&once), once, "{text:?}");
    }
}

#[test]
fn query_matches_its_own_text() {
    for text in strings(5) {
        let query = Query::new(&text);
        assert_eq!(!query.is_empty(), matches(&text, &text), "{text:?}");
    }
}

/// Le tokenizer `ascii` de FTS5 garde dans un même jeton les lettres et
/// chiffres ASCII et tout caractère non ASCII ; il met les majuscules ASCII
/// en minuscules. Un mot indexé ne doit contenir ni autre caractère ASCII ni
/// majuscule ASCII, sinon l'index et la règle divergeraient.
fn is_fts_ascii_token(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|c| !c.is_ascii() || c.is_ascii_lowercase() || c.is_ascii_digit())
}

#[test]
fn indexed_and_query_words_stay_one_fts_token() {
    for text in strings(6) {
        for word in index_text(&text).split(' ').filter(|w| !w.is_empty()) {
            assert!(is_fts_ascii_token(word), "{word:?} de {text:?}");
        }
        for word in Query::new(&text).words() {
            assert!(is_fts_ascii_token(word), "{word:?} de {text:?}");
        }
    }
}

#[test]
fn every_char_folds_idempotently_into_fts_tokens() {
    for code in 0..=u32::from(char::MAX) {
        let Some(c) = char::from_u32(code) else {
            continue;
        };
        let once = fold(c.encode_utf8(&mut [0; 4]));
        // Chaque caractère du résultat est déjà plié : le pliage d'un texte
        // plié (sans marque, donc caractère par caractère) ne change rien.
        for folded in once.chars() {
            let again = fold(folded.encode_utf8(&mut [0; 4]));
            assert_eq!(again, folded.to_string(), "U+{code:04X}");
        }
        for word in words(&once) {
            assert!(is_fts_ascii_token(word), "U+{code:04X} : {word:?}");
        }
    }
}
