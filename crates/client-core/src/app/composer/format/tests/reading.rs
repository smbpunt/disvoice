//! What each button produces, read back by the parser (F190, F191, F195):
//! varied selections, selections that already contain signs,
//! list and quote lines, known limits.

use super::*;

/// Buttons with a pair of signs.
const PAIRS: [FormatButton; 5] = [Bold, Italic, Strike, Code, Spoiler];

/// Pieces (text, style, place) of all the text lines of the
/// document, outside code blocks.
fn all_spans(text: &str) -> Vec<(String, Style, &'static str)> {
    disvoice_text::parse(text)
        .blocks
        .iter()
        .flat_map(|block| match block {
            Block::Paragraph(lines) | Block::Quote(lines) | Block::BulletList(lines) => {
                lines.iter().flat_map(line_spans).collect()
            }
            Block::NumberedList(items) => items
                .iter()
                .flat_map(|item| line_spans(&item.line))
                .collect(),
            Block::Code(_) => Vec::new(),
        })
        .collect()
}

/// Displayed text, piece after piece.
fn shown(text: &str) -> String {
    all_spans(text)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect()
}

/// Does the piece carry the formatting of `button`?
fn has(button: FormatButton, (_, style, place): &(String, Style, &str)) -> bool {
    match button {
        Bold => style.bold,
        Italic => style.italic,
        Strike => style.strike,
        Code => *place == "code",
        Spoiler => *place == "spoiler",
        Quote | List => false,
    }
}

/// Does all the displayed text of `marked` carry the formatting of
/// `button`?
fn all_have(marked: &str, button: FormatButton) -> bool {
    let spans = all_spans(&plain(marked));
    !spans.is_empty()
        && spans
            .iter()
            .all(|span| span.0.trim().is_empty() || has(button, span))
}

/// Presses `button`: the result is read with its formatting everywhere
/// and displays the same text; the second click returns to the start, or
/// removes all this formatting, displayed text unchanged.
fn reads_and_toggles(start: &str, button: FormatButton) {
    let once = press(start, button);
    assert!(all_have(&once, button), "{start:?} {button:?} : {once:?}");
    assert_eq!(shown(&plain(&once)), shown(&plain(start)), "{once:?}");
    let twice = press(&once, button);
    let spans = all_spans(&plain(&twice));
    let cleared = !spans.iter().any(|span| has(button, span));
    assert!(
        twice == start || cleared,
        "{button:?} deux fois : {twice:?}"
    );
    assert_eq!(shown(&plain(&twice)), shown(&plain(start)), "{twice:?}");
}

/// F195: accents, emoji, surrounding text, selection on a list,
/// quote or numbered line: each pair button is read everywhere.
#[test]
fn each_pair_button_is_read_on_varied_selections() {
    for button in PAIRS {
        for start in [
            "«café crème»",
            "«🙂 ok»",
            "«déjà vu»",
            "«è»",
            "- «un»",
            "> «une citation»",
            "1. «premier»",
        ] {
            reads_and_toggles(start, button);
        }
    }
}

/// F195: several lines, including list lines: each line is
/// wrapped after its line-start sign, the list stays a list.
#[test]
fn list_and_quote_lines_keep_their_sign_first() {
    assert_eq!(press("«- un\n- deux»", Bold), "- **«un**\n- **deux»**");
    assert_eq!(press("«> un\n> deux»", Italic), "> *«un*\n> *deux»*");
    for button in [Bold, Italic, Strike, Spoiler] {
        let once = press("«- un\n- deux»", button);
        let blocks = disvoice_text::parse(&plain(&once)).blocks;
        assert!(
            matches!(blocks.as_slice(), [Block::BulletList(_)]),
            "{once:?}"
        );
        reads_and_toggles("«- un\n- deux»", button);
        reads_and_toggles("«un\nde ux»", button);
    }
}

/// F195: a selection that already contains signs of the same button
/// receives new ones, read by the parser: never a sign left visible.
#[test]
fn a_selection_holding_signs_of_the_same_button() {
    for (start, button) in [
        ("«**a** et **b**»", Bold),
        ("«*a* et *b*»", Italic),
        ("«`a` et `b`»", Code),
        ("«||a|| et ||b||»", Spoiler),
        ("«~~a~~ et ~~b~~»", Strike),
        ("«*a* b»", Italic),
        ("«a *b*»", Italic),
        ("«`a` b»", Code),
        ("«a `b`»", Code),
        ("«**a** b»", Italic),
        ("«a *b* c»", Bold),
    ] {
        reads_and_toggles(start, button);
    }
    // Italic and code: the inner signs are merged into the pair.
    assert_eq!(press("«*a* b»", Italic), "*«a b»*");
    assert_eq!(press("«`a` b»", Code), "`«a b»`");
    // Bold: the inner pair stays, the parser reads everything as bold.
    assert_eq!(press("«**a** et **b**»", Bold), "**«**a** et **b**»**");
}

/// Known limits: without a writing the parser would read correctly,
/// the button leaves the line as is rather than displaying signs.
#[test]
fn known_limits_leave_the_line() {
    // A lone backtick cannot go into code (no
    // escape in the grammar, F192).
    assert_eq!(press("«a`b»", Code), "«a`b»");
    // Taking a word surrounded by blanks out of bold: the closing should
    // follow a blank, which the grammar refuses (F190).
    assert_eq!(press("**a «b» c**", Bold), "**a «b» c**");
    // Stuck to letters on both sides, it is possible.
    assert_eq!(press("**ab«c»d**", Bold), "**ab**«c»**d**");
}
