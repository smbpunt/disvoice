//! Mise en forme (F190 à F194) et plages de code (F198).

mod common;

use common::{BOLD, ITALIC, PLAIN, STRIKE, code, line, one_line, one_line_of, text};
use disvoice_text::{Block, Document, Line, NumberedItem, Piece, Style, code_ranges, parse};

fn both(bold: bool, italic: bool, strike: bool) -> Style {
    Style {
        bold,
        italic,
        strike,
    }
}

// --- Une mise en forme à la fois (F190, F191) ---

#[test]
fn bold() {
    assert_eq!(
        parse("du **gras** ici"),
        one_line_of(vec![
            text("du ", PLAIN),
            text("gras", BOLD),
            text(" ici", PLAIN)
        ])
    );
}

#[test]
fn italic() {
    assert_eq!(parse("*penché*"), one_line_of(vec![text("penché", ITALIC)]));
}

#[test]
fn strike() {
    assert_eq!(parse("~~barré~~"), one_line_of(vec![text("barré", STRIKE)]));
}

#[test]
fn inline_code_keeps_signs_as_written() {
    assert_eq!(
        parse("a `**x** @alice https://x.fr` b"),
        one_line_of(vec![
            text("a ", PLAIN),
            code("**x** @alice https://x.fr"),
            text(" b", PLAIN)
        ])
    );
}

#[test]
fn spoiler() {
    assert_eq!(
        parse("fin : ||il meurt||"),
        one_line(vec![
            Piece::Span(text("fin : ", PLAIN)),
            Piece::Spoiler(vec![text("il meurt", PLAIN)])
        ])
    );
}

#[test]
fn code_block() {
    assert_eq!(
        parse("avant\n```\nlet a = **b**;\n  @alice\n```\naprès"),
        Document {
            blocks: vec![
                Block::Paragraph(vec![line(vec![text("avant", PLAIN)])]),
                Block::Code("let a = **b**;\n  @alice".to_owned()),
                Block::Paragraph(vec![line(vec![text("après", PLAIN)])]),
            ]
        }
    );
}

#[test]
fn empty_code_block() {
    assert_eq!(parse("```\n```").blocks, vec![Block::Code(String::new())]);
}

#[test]
fn quote_lines_form_one_block() {
    assert_eq!(
        parse("> un\n> **deux**\nfin").blocks,
        vec![
            Block::Quote(vec![
                line(vec![text("un", PLAIN)]),
                line(vec![text("deux", BOLD)])
            ]),
            Block::Paragraph(vec![line(vec![text("fin", PLAIN)])]),
        ]
    );
}

#[test]
fn bullet_list() {
    assert_eq!(
        parse("- un\n- *deux*").blocks,
        vec![Block::BulletList(vec![
            line(vec![text("un", PLAIN)]),
            line(vec![text("deux", ITALIC)])
        ])]
    );
}

#[test]
fn numbered_list_keeps_written_numbers() {
    assert_eq!(
        parse("1. un\n7. sept\n10. dix").blocks,
        vec![Block::NumberedList(vec![
            NumberedItem {
                number: "1".to_owned(),
                line: line(vec![text("un", PLAIN)])
            },
            NumberedItem {
                number: "7".to_owned(),
                line: line(vec![text("sept", PLAIN)])
            },
            NumberedItem {
                number: "10".to_owned(),
                line: line(vec![text("dix", PLAIN)])
            },
        ])]
    );
}

#[test]
fn different_neighbour_blocks_stay_apart() {
    let blocks = parse("- a\n1. b\n> c\nd").blocks;
    assert!(matches!(
        blocks.as_slice(),
        [
            Block::BulletList(_),
            Block::NumberedList(_),
            Block::Quote(_),
            Block::Paragraph(_)
        ]
    ));
}

#[test]
fn line_signs_need_their_space_and_the_line_start() {
    for written in [
        ">sans espace",
        "-sans espace",
        "1.sans espace",
        " > décalé",
        " - décalé",
    ] {
        assert_eq!(
            parse(written),
            one_line_of(vec![text(written, PLAIN)]),
            "{written:?}"
        );
    }
}

#[test]
fn blocks_do_not_nest() {
    assert_eq!(
        parse("> - pas une liste").blocks,
        vec![Block::Quote(vec![line(vec![text(
            "- pas une liste",
            PLAIN
        )])])]
    );
}

// --- Emboîtements (F190) ---

#[test]
fn bold_inside_italic() {
    assert_eq!(
        parse("*a **b** c*"),
        one_line_of(vec![
            text("a ", ITALIC),
            text("b", both(true, true, false)),
            text(" c", ITALIC)
        ])
    );
}

#[test]
fn triple_star_is_bold_and_italic() {
    assert_eq!(
        parse("***fort***"),
        one_line_of(vec![text("fort", both(true, true, false))])
    );
}

#[test]
fn all_styles_combine() {
    assert_eq!(
        parse("~~***tout***~~"),
        one_line_of(vec![text("tout", both(true, true, true))])
    );
}

#[test]
fn styles_inside_a_spoiler() {
    assert_eq!(
        parse("||a **b** `c`||"),
        one_line(vec![Piece::Spoiler(vec![
            text("a ", PLAIN),
            text("b", BOLD),
            text(" ", PLAIN),
            code("c")
        ])])
    );
}

#[test]
fn spoiler_inside_bold() {
    assert_eq!(
        parse("**a ||b||**"),
        one_line(vec![
            Piece::Span(text("a ", BOLD)),
            Piece::Spoiler(vec![text("b", BOLD)])
        ])
    );
}

#[test]
fn spoiler_inside_spoiler_merges_into_it() {
    assert_eq!(
        parse("||a ||b|| c||"),
        one_line(vec![Piece::Spoiler(vec![text("a b c", PLAIN)])])
    );
}

#[test]
fn two_spoilers_stay_two() {
    assert_eq!(
        parse("||a|| et ||b||"),
        one_line(vec![
            Piece::Spoiler(vec![text("a", PLAIN)]),
            Piece::Span(text(" et ", PLAIN)),
            Piece::Spoiler(vec![text("b", PLAIN)])
        ])
    );
}

#[test]
fn crossing_signs_keep_the_inner_pair() {
    // `**` s'ouvre, `~~` s'ouvre, `**` ferme : le `~~` ouvert au milieu
    // redevient du texte, et le dernier `~~` n'a plus de pendant.
    assert_eq!(
        parse("**a ~~b** c~~"),
        one_line_of(vec![text("a ~~b", BOLD), text(" c~~", PLAIN)])
    );
}

// --- Cas de F190 à F194 ---

#[test]
fn sign_without_its_pair_is_text() {
    for written in ["**gras", "gras**", "*a", "~~a", "||a", "`a", "a ** b"] {
        assert_eq!(
            parse(written),
            one_line_of(vec![text(written, PLAIN)]),
            "{written:?}"
        );
    }
}

#[test]
fn signs_next_to_blanks_do_nothing() {
    for written in [
        "2 * 3 * 4",
        "** a**",
        "**a **",
        "|| a ||",
        "~~ a~~",
        "` a`",
        "*\ta*",
    ] {
        assert_eq!(
            parse(written),
            one_line_of(vec![text(written, PLAIN)]),
            "{written:?}"
        );
    }
}

#[test]
fn signs_inside_a_word_still_format() {
    assert_eq!(
        parse("2*3*4"),
        one_line_of(vec![text("2", PLAIN), text("3", ITALIC), text("4", PLAIN)])
    );
}

#[test]
fn formatting_does_not_cross_a_line_break() {
    assert_eq!(
        parse("**a\nb**").blocks,
        vec![Block::Paragraph(vec![
            line(vec![text("**a", PLAIN)]),
            line(vec![text("b**", PLAIN)])
        ])]
    );
    assert_eq!(
        parse("`a\nb`").blocks,
        vec![Block::Paragraph(vec![
            line(vec![text("`a", PLAIN)]),
            line(vec![text("b`", PLAIN)])
        ])]
    );
}

#[test]
fn empty_lines_are_kept_in_a_paragraph() {
    assert_eq!(
        parse("a\n\nb").blocks,
        vec![Block::Paragraph(vec![
            line(vec![text("a", PLAIN)]),
            Line::default(),
            line(vec![text("b", PLAIN)])
        ])]
    );
}

#[test]
fn unclosed_code_block_is_ordinary_text() {
    assert_eq!(
        parse("```rust\nlet a = **b**;").blocks,
        vec![Block::Paragraph(vec![
            line(vec![text("```rust", PLAIN)]),
            line(vec![
                text("let a = ", PLAIN),
                text("b", BOLD),
                text(";", PLAIN)
            ])
        ])]
    );
}

#[test]
fn language_word_is_not_shown() {
    assert_eq!(
        parse("```rust\nfn main() {}\n```").blocks,
        vec![Block::Code("fn main() {}".to_owned())]
    );
}

#[test]
fn opening_line_with_two_words_is_not_a_fence() {
    // « ```rust extra » n'ouvre pas : le « ``` » suivant ouvre donc le bloc.
    assert_eq!(
        parse("```rust extra\n```\nx\n```").blocks,
        vec![
            Block::Paragraph(vec![line(vec![text("```rust extra", PLAIN)])]),
            Block::Code("x".to_owned()),
        ]
    );
}

#[test]
fn empty_text_has_no_block() {
    assert_eq!(parse(""), Document::default());
    assert_eq!(parse("\n \n\t"), Document::default());
}

// --- Plages de code (F198) ---

#[test]
fn code_ranges_cover_inline_code_and_blocks() {
    let message = "@alice `@bob` x\n> `@tous`\n```\n@carol\n```\n@dave";
    let ranges: Vec<&str> = code_ranges(message)
        .into_iter()
        .map(|r| &message[r])
        .collect();
    assert_eq!(ranges, ["`@bob`", "`@tous`", "```\n@carol\n```"]);
}

#[test]
fn code_ranges_ignore_unclosed_code() {
    assert!(code_ranges("`@bob et ```\n@carol").is_empty());
}
