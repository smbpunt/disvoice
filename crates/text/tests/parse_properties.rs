//! Properties of `parse` on randomly drawn strings: what it removes
//! from the text, and its time on messages of 2,000 characters.

mod common;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use common::Rng;
use disvoice_text::{Block, Document, Line, Piece, Query, excerpt, parse, search_excerpt};

/// Characters that `parse` can remove anywhere: formatting markers,
/// line-start markers (`> `, `- `, `1. `) and blanks.
fn is_droppable(c: char) -> bool {
    matches!(c, '*' | '~' | '|' | '`' | '>' | '-' | '.') || c.is_whitespace()
}

fn push_line(line: &Line, out: &mut String) {
    for piece in &line.pieces {
        let spans = match piece {
            Piece::Span(span) => std::slice::from_ref(span),
            Piece::Spoiler(spans) => spans.as_slice(),
        };
        for span in spans {
            out.push_str(match span {
                disvoice_text::Span::Text { text, .. } | disvoice_text::Span::Code(text) => text,
                disvoice_text::Span::Link { url, .. } => url,
            });
        }
    }
}

/// Visible text of a document, put back to back, list numbers included.
fn visible(document: &Document) -> String {
    let mut out = String::new();
    for block in &document.blocks {
        match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                lines.iter().for_each(|line| push_line(line, &mut out));
            }
            Block::NumberedList(items) => items.iter().for_each(|item| {
                out.push_str(&item.number);
                push_line(&item.line, &mut out);
            }),
            Block::Code(code) => out.push_str(code),
        }
    }
    out
}

fn is_subsequence(small: &str, big: &str) -> bool {
    let mut big = big.chars();
    small.chars().all(|c| big.any(|b| b == c))
}

fn counts(text: &str) -> HashMap<char, usize> {
    let mut map = HashMap::new();
    for c in text.chars().filter(|&c| !is_droppable(c)) {
        *map.entry(c).or_insert(0) += 1;
    }
    map
}

/// Characters that can be a language word: those of the lines that
/// start with `` ``` ``.
fn language_chars(text: &str) -> HashMap<char, usize> {
    let fences: String = text
        .split('\n')
        .filter_map(|line| line.strip_prefix("```"))
        .collect();
    counts(&fences)
}

#[test]
fn parse_only_drops_signs_line_prefixes_and_language_words() {
    let mut rng = Rng::new(11);
    for i in 0..5_000 {
        let text = if i % 4 == 0 {
            rng.any_string(60)
        } else {
            rng.tricky_string(60)
        };
        let shown = visible(&parse(&text));
        assert!(is_subsequence(&shown, &text), "{text:?} → {shown:?}");
        let before = counts(&text);
        let after = counts(&shown);
        let language = language_chars(&text);
        for (c, n) in before {
            let kept = after.get(&c).copied().unwrap_or(0);
            let lost = n - kept;
            let allowed = language.get(&c).copied().unwrap_or(0);
            assert!(
                lost <= allowed,
                "{c:?} perdu {lost} fois dans {text:?} → {shown:?}"
            );
        }
    }
}

/// String of 2,000 characters made of tricky pieces.
fn tricky_message(rng: &mut Rng) -> String {
    let mut text = String::new();
    while text.chars().count() < 2_000 {
        text.push_str(&rng.tricky_piece());
    }
    text.chars().take(2_000).collect()
}

#[test]
fn long_random_messages_parse_quickly() {
    // Generous bound (unoptimised code): it catches quadratic or worse
    // behaviour, not ordinary slowness.
    const LIMIT: Duration = Duration::from_millis(200);
    let mut rng = Rng::new(12);
    let query = Query::new("ab é mot chat");
    for i in 0..60 {
        let text = if i % 3 == 0 {
            (0..2_000).map(|_| rng.any_char()).collect()
        } else {
            tricky_message(&mut rng)
        };
        let started = Instant::now();
        let document = parse(&text);
        let _ = excerpt(&document);
        let _ = search_excerpt(&query, &document);
        let spent = started.elapsed();
        assert!(spent < LIMIT, "{spent:?} for {text:?}");
    }
}
