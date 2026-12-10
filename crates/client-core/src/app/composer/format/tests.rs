//! Tests of the toolbar buttons (F195): each button with and
//! without a selection, second click, several lines, edge blanks,
//! partly formatted selection, 2,000-character limit, cursor
//! after each operation, and reading of the result by `disvoice_text`.
//!
//! Notation: `«` and `»` bound the selection, `‸` is the cursor.

use disvoice_text::{Block, Document, Line, Piece, Span, Style};

use super::*;

use FormatButton::{Bold, Code, Italic, List, Quote, Spoiler, Strike};

mod reading;

/// Text and selection of a noted draft.
fn draft(marked: &str) -> (String, Range<usize>) {
    if let Some(at) = marked.find('‸') {
        return (marked.replacen('‸', "", 1), at..at);
    }
    let start = marked.find('«').expect("selection or cursor");
    let end = marked.find('»').expect("end of selection") - '«'.len_utf8();
    (marked.replacen('«', "", 1).replacen('»', "", 1), start..end)
}

/// Noted draft.
fn noted(formatted: &Formatted) -> String {
    let Formatted { text, selection } = formatted;
    if selection.is_empty() {
        return format!("{}‸{}", &text[..selection.start], &text[selection.start..]);
    }
    format!(
        "{}«{}»{}",
        &text[..selection.start],
        &text[selection.clone()],
        &text[selection.end..]
    )
}

/// Applies `button` to the noted draft.
fn press(marked: &str, button: FormatButton) -> String {
    let (text, selection) = draft(marked);
    noted(&apply(&text, selection, button).expect("button applied"))
}

/// Presses, checks, presses again: the second click returns to the start.
fn toggles(start: &str, button: FormatButton, once: &str) {
    let first = press(start, button);
    assert_eq!(first, once, "{button:?} sur {start:?}");
    assert_eq!(press(&first, button), start, "{button:?} sur {first:?}");
}

/// Text of the draft, without the marks.
fn plain(marked: &str) -> String {
    marked.replace(['«', '»', '‸'], "")
}

/// Pieces of the only line of a document made of one paragraph.
fn spans(document: &Document) -> Vec<(String, Style, &'static str)> {
    let [Block::Paragraph(lines)] = document.blocks.as_slice() else {
        panic!("un paragraphe attendu : {document:?}");
    };
    lines.iter().flat_map(line_spans).collect()
}

fn line_spans(line: &Line) -> Vec<(String, Style, &'static str)> {
    let span = |span: &Span, place| match span {
        Span::Text { text, style } => (text.clone(), *style, place),
        Span::Code(text) => (text.clone(), Style::default(), "code"),
        Span::Link { url, style } => (url.clone(), *style, place),
    };
    line.pieces
        .iter()
        .flat_map(|piece| match piece {
            Piece::Span(one) => vec![span(one, "texte")],
            Piece::Spoiler(inner) => inner.iter().map(|one| span(one, "spoiler")).collect(),
        })
        .collect()
}

/// Piece `word` of the paragraph `marked`, read by the parser.
fn read(marked: &str, word: &str) -> (Style, &'static str) {
    let document = disvoice_text::parse(&plain(marked));
    spans(&document)
        .into_iter()
        .find(|(text, _, _)| text == word)
        .map(|(_, style, place)| (style, place))
        .unwrap_or_else(|| panic!("{word:?} absent de {document:?}"))
}

const BOLD: Style = Style {
    bold: true,
    italic: false,
    strike: false,
};
const ITALIC: Style = Style {
    bold: false,
    italic: true,
    strike: false,
};
const STRIKE: Style = Style {
    bold: false,
    italic: false,
    strike: true,
};
const BOTH: Style = Style {
    bold: true,
    italic: true,
    strike: false,
};

/// F195: each button on a selection wraps it (or puts its sign at the
/// start of the line), the selection stays on the text; a second click
/// removes it.
#[test]
fn each_button_on_a_selection_then_again() {
    toggles("un «mot» ici", Bold, "un **«mot»** ici");
    toggles("un «mot» ici", Italic, "un *«mot»* ici");
    toggles("un «mot» ici", Strike, "un ~~«mot»~~ ici");
    toggles("un «mot» ici", Code, "un `«mot»` ici");
    toggles("un «mot» ici", Spoiler, "un ||«mot»|| ici");
    toggles("un «mot» ici", Quote, "> un «mot» ici");
    toggles("un «mot» ici", List, "- un «mot» ici");
}

/// F195: without a selection, a button inserts its signs, cursor inside;
/// the second click removes the empty pair.
#[test]
fn each_button_without_a_selection_then_again() {
    toggles("un ‸", Bold, "un **‸**");
    toggles("un ‸", Italic, "un *‸*");
    toggles("un ‸", Strike, "un ~~‸~~");
    toggles("un ‸", Code, "un `‸`");
    toggles("un ‸", Spoiler, "un ||‸||");
    // Quote and list: sign at the start of the cursor's line, which
    // stays in front of the same text.
    toggles("un‸ deux", Quote, "> un‸ deux");
    toggles("‸", Quote, "> ‸");
    toggles("a\nb‸c", List, "a\n- b‸c");
    toggles("‸", List, "- ‸");
}

/// F190, F191: what each button produces is read as such by
/// the parser, and the second click returns a text without formatting.
#[test]
fn the_parser_reads_what_each_button_writes() {
    let once = |button| press("un «mot» ici", button);
    assert_eq!(read(&once(Bold), "mot"), (BOLD, "texte"));
    assert_eq!(read(&once(Italic), "mot"), (ITALIC, "texte"));
    assert_eq!(read(&once(Strike), "mot"), (STRIKE, "texte"));
    assert_eq!(read(&once(Code), "mot"), (Style::default(), "code"));
    assert_eq!(read(&once(Spoiler), "mot"), (Style::default(), "spoiler"));
    let blocks = |marked: &str| disvoice_text::parse(&plain(marked)).blocks;
    assert!(matches!(blocks(&once(Quote)).as_slice(), [Block::Quote(_)]));
    assert!(matches!(
        blocks(&once(List)).as_slice(),
        [Block::BulletList(_)]
    ));
    // Second clic : plus rien.
    for button in FormatButton::ALL {
        let again = press(&once(button), button);
        assert_eq!(read(&again, "un mot ici"), (Style::default(), "texte"));
    }
}

/// F195: on several lines, the pairs wrap each line,
/// "Code" makes a block, "Quote" and "List" mark each line;
/// the second click removes everything.
#[test]
fn a_selection_over_several_lines_for_each_button() {
    toggles("«un\ndeux»", Bold, "**«un**\n**deux»**");
    toggles("«un\ndeux»", Italic, "*«un*\n*deux»*");
    toggles("«un\ndeux»", Strike, "~~«un~~\n~~deux»~~");
    toggles("«un\ndeux»", Spoiler, "||«un||\n||deux»||");
    toggles("«un\ndeux»", Code, "```\n«un\ndeux»\n```");
    toggles("«un\ndeux»", Quote, "> «un\n> deux»");
    toggles("«un\ndeux»", List, "- «un\n- deux»");
    // Reading by the parser.
    let bold = plain(&press("«un\ndeux»", Bold));
    let document = disvoice_text::parse(&bold);
    assert!(spans(&document).iter().all(|(_, style, _)| *style == BOLD));
    let code = plain(&press("«un\ndeux»", Code));
    assert_eq!(
        disvoice_text::parse(&code).blocks,
        [Block::Code("un\ndeux".to_owned())]
    );
    let quote = plain(&press("«un\ndeux»", Quote));
    let quoted = disvoice_text::parse(&quote);
    let [Block::Quote(lines)] = quoted.blocks.as_slice() else {
        panic!("citation attendue");
    };
    assert_eq!(lines.len(), 2);
    // A selection that ends at the start of a line does not touch it.
    assert_eq!(press("«un\n»deux", List), "- «un\n»deux");
}

/// F195: the edge blanks of the selection stay outside the signs, on
/// each line; an empty or blank line receives none.
#[test]
fn a_selection_bordered_by_blanks() {
    assert_eq!(press("« mot  »", Bold), " **«mot»**  ");
    assert_eq!(press("a« mot »b", Code), "a `«mot»` b");
    assert_eq!(
        press("«  un \n\n deux »", Spoiler),
        "  ||«un|| \n\n ||deux»|| "
    );
    assert_eq!(press("«un\n\n\tdeux»", Quote), "> «un\n\n> \tdeux»");
    // Code indentation kept in the block.
    toggles(
        "avant\n  «x = 1\ny = 2»\napres",
        Code,
        "avant\n```\n«  x = 1\ny = 2»\n```\napres",
    );
    // A selection made of blanks only: like a cursor at its end.
    assert_eq!(press("a«  »b", Bold), "a  **‸**b");
}

/// F195: a selection only partly formatted receives new signs;
/// signs just inside or just around are removed.
#[test]
fn a_selection_partly_formatted() {
    // Signs of the same button stuck at the edge: the parser reads everything as bold.
    let edge = press("«**a** b»", Bold);
    assert_eq!(edge, "**«**a** b»**");
    assert_eq!(read(&edge, "a b"), (BOLD, "texte"));
    let partly = press("«a *b* c»", Bold);
    assert_eq!(partly, "**«a *b* c»**");
    assert_eq!(read(&partly, "a "), (BOLD, "texte"));
    assert_eq!(read(&partly, "b"), (BOTH, "texte"));
    // Signs just inside, just around, or straddling.
    assert_eq!(press("«**mot**»", Bold), "«mot»");
    assert_eq!(press("**«mot»**", Bold), "«mot»");
    assert_eq!(press("«**mot»**", Bold), "«mot»");
    // Line already bold among others: only the others receive some,
    // and the next click removes everything.
    let lines = press("«**un**\ndeux»", Bold);
    assert_eq!(lines, "«**un**\n**deux»**");
    assert_eq!(press(&lines, Bold), "«un\ndeux»");
    // Bold and italic share the asterisk.
    assert_eq!(press("**«mot»**", Italic), "***«mot»***");
    assert_eq!(read(&press("**«mot»**", Italic), "mot"), (BOTH, "texte"));
    assert_eq!(press("***«mot»***", Bold), "*«mot»*");
    assert_eq!(press("***«mot»***", Italic), "**«mot»**");
    assert_eq!(press("*«mot»*", Bold), "***«mot»***");
    // Known limit: the parser reads "```word```" as code wrapped
    // in displayed backticks; no correctly read writing removes
    // the code, the button leaves the line.
    assert_eq!(press("```«mot»```", Code), "```«mot»```");
    // List already placed on every other line: placed on the other.
    assert_eq!(press("«- un\ndeux»", List), "«- un\n- deux»");
}

/// F195: without a selection, the second click removes only an empty pair
/// around the cursor; a cursor in an already bold word inserts a
/// new pair.
#[test]
fn a_cursor_between_an_empty_pair() {
    assert_eq!(press("a **‸** b", Bold), "a ‸ b");
    assert_eq!(press("*‸*", Italic), "‸");
    assert_eq!(press("~~‸~~", Strike), "‸");
    assert_eq!(press("`‸`", Code), "‸");
    assert_eq!(press("||‸||", Spoiler), "‸");
    // Empty bold pair and italic: an italic pair is added.
    assert_eq!(press("**‸**", Italic), "***‸***");
    assert_eq!(press("***‸***", Italic), "**‸**");
    // Cursor in a bold word.
    assert_eq!(press("**mo‸t**", Bold), "**mo**‸**t**");
    // Cursor after a bold word: not an empty pair.
    assert_eq!(press("**mot**‸", Bold), "**mot****‸**");
    assert_eq!(press("**mot****‸**", Bold), "**mot**‸");
    // Between two stuck-together formattings: nothing is merged, a pair
    // is added.
    assert_eq!(press("*a*‸*b*", Italic), "*a**‸**b*");
    assert_eq!(press("**x**‸**y**", Bold), "**x****‸****y**");
    assert_eq!(press("`a`‸`b`", Code), "`a``‸``b`");
    // Empty pair at a line edge or near a blank: removed.
    assert_eq!(press("a\n**‸**b", Bold), "a\n‸b");
    assert_eq!(press("a**‸** b", Bold), "a‸ b");
    // Empty pair in the middle of a word, between punctuation signs or
    // accented letters: the second click returns to the start.
    for (button, empty) in [
        (Bold, "a**‸**b"),
        (Italic, "a*‸*b"),
        (Strike, "a~~‸~~b"),
        (Code, "a`‸`b"),
        (Spoiler, "a||‸||b"),
    ] {
        toggles("a‸b", button, empty);
        let punctuated = empty.replace('a', "(").replace('b', ")");
        toggles("(‸)", button, &punctuated);
        toggles("é‸é", button, &empty.replace(['a', 'b'], "é"));
    }
}

/// F195: a button that would exceed 2,000 characters does nothing;
/// at exactly 2,000, it acts. Removing stays possible.
#[test]
fn a_button_that_would_exceed_2000_characters() {
    let near = "é".repeat(MAX_MESSAGE_CHARS - 2);
    let all = 0..near.len();
    assert_eq!(apply(&near, all.clone(), Bold), None);
    assert_eq!(apply(&near, all.clone(), Strike), None);
    assert_eq!(apply(&near, all.clone(), Spoiler), None);
    assert_eq!(apply(&near, near.len()..near.len(), Bold), None);
    for button in [Italic, Code, Quote, List] {
        let fits = apply(&near, all.clone(), button).expect("exactly 2,000");
        assert_eq!(fits.text.chars().count(), MAX_MESSAGE_CHARS, "{button:?}");
    }
    let full = format!("**{}**", "a".repeat(MAX_MESSAGE_CHARS - 4));
    let removed = apply(&full, 2..full.len() - 2, Bold).expect("enlever");
    assert_eq!(removed.text.chars().count(), MAX_MESSAGE_CHARS - 4);
    // Draft already too long (refused on send): removing stays allowed.
    let over = format!("**{}**", "a".repeat(MAX_MESSAGE_CHARS));
    assert!(apply(&over, 2..over.len() - 2, Bold).is_some());
    assert_eq!(apply(&over, 0..0, Bold), None);
}

/// A selection outside the text or in the middle of a character is ignored.
#[test]
fn an_invalid_selection_does_nothing() {
    assert_eq!(apply("é", 1..1, Bold), None);
    assert_eq!(apply("ab", 0..3, Bold), None);
    let reversed = Range { start: 2, end: 1 };
    assert_eq!(apply("ab", reversed, Bold), None);
}

/// Cursor and selection after each operation, including when the
/// cursor is in the middle of a removed sign or in accented text.
#[test]
fn the_cursor_after_each_operation() {
    // Selection unchanged on the text, signs around.
    assert_eq!(press("été «déjà» là", Bold), "été **«déjà»** là");
    // Cursor in the removed quote sign: at the start of the line.
    let removed = apply("> un", 1..1, Quote).expect("quote removed");
    assert_eq!(noted(&removed), "‸un");
    // Selection that starts at the start of a line: after the sign placed.
    assert_eq!(press("a\n«b»", Quote), "a\n> «b»");
    // Code block added in the middle of a line: the block starts on its
    // own line, the selection stays on the code.
    assert_eq!(
        press("dit «un\ndeux» fin", Code),
        "dit \n```\n«un\ndeux»\n```\n fin"
    );
    // Block whose fences are in the selection: removed.
    assert_eq!(press("«```rust\nfn x\n```»", Code), "«fn x»");
}
