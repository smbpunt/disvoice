//! Glued nestings (F190) and empty lines at the edge of the message.

mod common;

use common::{BOLD, ITALIC, PLAIN, STRIKE, line, one_line, one_line_of, text};
use disvoice_text::{Block, Piece, Style, parse, plain};

const BOLD_ITALIC: Style = Style {
    bold: true,
    italic: true,
    strike: false,
};

// --- `*` with `*`, `**` with `**` ---

#[test]
fn italic_glued_inside_bold() {
    assert_eq!(
        parse("**a*b*c**"),
        one_line_of(vec![
            text("a", BOLD),
            text("b", BOLD_ITALIC),
            text("c", BOLD)
        ])
    );
}

#[test]
fn bold_glued_inside_italic() {
    assert_eq!(
        parse("*a**b**c*"),
        one_line_of(vec![
            text("a", ITALIC),
            text("b", BOLD_ITALIC),
            text("c", ITALIC)
        ])
    );
}

#[test]
fn lone_star_inside_bold_stays_a_star() {
    assert_eq!(parse("**5*3**"), one_line_of(vec![text("5*3", BOLD)]));
    assert_eq!(parse("**a*b**"), one_line_of(vec![text("a*b", BOLD)]));
}

#[test]
fn double_star_inside_italic_stays_stars() {
    assert_eq!(parse("*a**b*"), one_line_of(vec![text("a**b", ITALIC)]));
}

#[test]
fn triple_star_still_opens_bold_and_italic() {
    assert_eq!(parse("***a***"), one_line_of(vec![text("a", BOLD_ITALIC)]));
    assert_eq!(
        parse("***a* b**"),
        one_line_of(vec![text("a", BOLD_ITALIC), text(" b", BOLD)])
    );
    assert_eq!(
        parse("***a** b*"),
        one_line_of(vec![text("a", BOLD_ITALIC), text(" b", ITALIC)])
    );
}

// --- The same shapes with `~~` and `||` ---

#[test]
fn italic_glued_inside_strike_and_spoiler() {
    let strike_italic = Style {
        italic: true,
        ..STRIKE
    };
    assert_eq!(
        parse("~~a*b*c~~"),
        one_line_of(vec![
            text("a", STRIKE),
            text("b", strike_italic),
            text("c", STRIKE)
        ])
    );
    assert_eq!(
        parse("||a*b*c||"),
        one_line(vec![Piece::Spoiler(vec![
            text("a", PLAIN),
            text("b", ITALIC),
            text("c", PLAIN)
        ])])
    );
}

#[test]
fn strike_and_spoiler_glued_inside_bold() {
    let bold_strike = Style {
        strike: true,
        ..BOLD
    };
    assert_eq!(
        parse("**a~~b~~c**"),
        one_line_of(vec![
            text("a", BOLD),
            text("b", bold_strike),
            text("c", BOLD)
        ])
    );
    assert_eq!(
        parse("**a||b||c**"),
        one_line(vec![
            Piece::Span(text("a", BOLD)),
            Piece::Spoiler(vec![text("b", BOLD)]),
            Piece::Span(text("c", BOLD))
        ])
    );
}

#[test]
fn lone_star_inside_strike_and_spoiler_stays_a_star() {
    assert_eq!(parse("~~5*3~~"), one_line_of(vec![text("5*3", STRIKE)]));
    assert_eq!(
        parse("||a**b||"),
        one_line(vec![Piece::Spoiler(vec![text("a**b", PLAIN)])])
    );
}

#[test]
fn lone_star_crossing_spoiler_and_bold() {
    assert_eq!(
        parse("**a||b*c||d**"),
        one_line(vec![
            Piece::Span(text("a", BOLD)),
            Piece::Spoiler(vec![text("b*c", BOLD)]),
            Piece::Span(text("d", BOLD))
        ])
    );
}

// --- Empty lines at the edge of the message ---

#[test]
fn trailing_blank_lines_give_no_paragraph() {
    assert_eq!(
        parse("a\n```\nx\n```\n").blocks,
        vec![
            Block::Paragraph(vec![line(vec![text("a", PLAIN)])]),
            Block::Code("x".to_owned()),
        ]
    );
    assert_eq!(
        parse("\n  \n**a**\n\n").blocks,
        vec![Block::Paragraph(vec![line(vec![text("a", BOLD)])])]
    );
}

#[test]
fn blank_lines_between_text_are_kept() {
    assert_eq!(parse("a\n\nb").blocks.len(), 1);
    let Block::Paragraph(lines) = &parse("a\n\nb").blocks[0] else {
        panic!("paragraph expected");
    };
    assert_eq!(lines.len(), 3);
}

#[test]
fn plain_keeps_the_blank_lines() {
    let Block::Paragraph(lines) = &plain("\na\n").blocks[0] else {
        panic!("paragraph expected");
    };
    assert_eq!(lines.len(), 3);
}
