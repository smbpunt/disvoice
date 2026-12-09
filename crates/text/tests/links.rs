//! Liens (F201, F202), avec et sans mise en forme.

mod common;

use common::{
    BOLD, ITALIC, PLAIN, STRIKE, all_spans, code, link, one_line, one_line_of, text, urls,
};
use disvoice_text::{Piece, Span, parse, plain};

#[test]
fn address_is_a_link_in_both_modes() {
    let message = "voir https://exemple.fr/a?b=1&c=%20 merci";
    let expected = one_line_of(vec![
        text("voir ", PLAIN),
        link("https://exemple.fr/a?b=1&c=%20", PLAIN),
        text(" merci", PLAIN),
    ]);
    assert_eq!(parse(message), expected);
    assert_eq!(plain(message), expected);
}

#[test]
fn http_is_a_link_too() {
    assert_eq!(urls(&parse("http://exemple.fr")), ["http://exemple.fr"]);
}

#[test]
fn other_addresses_stay_text() {
    for message in [
        "disvoice://serveur:4433/invite",
        "www.exemple.fr",
        "mailto:a@b.fr",
        "ftp://exemple.fr",
    ] {
        assert_eq!(
            parse(message),
            one_line_of(vec![text(message, PLAIN)]),
            "{message:?}"
        );
        assert!(urls(&plain(message)).is_empty(), "{message:?}");
    }
}

#[test]
fn final_punctuation_is_not_part_of_the_link() {
    for (message, url) in [
        ("va sur https://exemple.fr.", "https://exemple.fr"),
        ("https://exemple.fr, puis", "https://exemple.fr"),
        ("https://exemple.fr;", "https://exemple.fr"),
        ("https://exemple.fr:", "https://exemple.fr"),
        ("https://exemple.fr!?", "https://exemple.fr"),
        ("(https://exemple.fr)", "https://exemple.fr"),
        ("https://exemple.fr/a_(b)", "https://exemple.fr/a_(b)"),
        ("https://exemple.fr/a.html", "https://exemple.fr/a.html"),
    ] {
        assert_eq!(urls(&parse(message)), [url], "parse {message:?}");
        assert_eq!(urls(&plain(message)), [url], "plain {message:?}");
    }
}

#[test]
fn glued_formatting_signs_are_not_part_of_the_link() {
    assert_eq!(
        parse("**https://exemple.fr**"),
        one_line_of(vec![link("https://exemple.fr", BOLD)])
    );
    assert_eq!(
        parse("*https://exemple.fr*."),
        one_line_of(vec![link("https://exemple.fr", ITALIC), text(".", PLAIN)])
    );
    assert_eq!(
        parse("~~https://exemple.fr~~"),
        one_line_of(vec![link("https://exemple.fr", STRIKE)])
    );
    assert_eq!(
        parse("||https://exemple.fr||"),
        one_line(vec![Piece::Spoiler(vec![link(
            "https://exemple.fr",
            PLAIN
        )])])
    );
}

#[test]
fn glued_signs_without_formatting_give_the_same_link() {
    for message in [
        "**https://exemple.fr**",
        "||https://exemple.fr||",
        "~~https://exemple.fr~~",
        "`https://exemple.fr`",
    ] {
        let doc = plain(message);
        assert_eq!(urls(&doc), ["https://exemple.fr"], "{message:?}");
    }
}

#[test]
fn link_in_code_is_not_a_link() {
    assert_eq!(
        parse("`https://exemple.fr`"),
        one_line_of(vec![code("https://exemple.fr")])
    );
}

#[test]
fn bracket_text_does_not_hide_the_address() {
    let message = "[cliquez ici](https://exemple.fr)";
    let expected = one_line_of(vec![
        text("[cliquez ici](", PLAIN),
        link("https://exemple.fr", PLAIN),
        text(")", PLAIN),
    ]);
    assert_eq!(parse(message), expected);
    assert_eq!(plain(message), expected);
}

#[test]
fn shown_text_is_the_opened_address() {
    // Un lien n'a pas d'autre texte que son adresse : le type `Span::Link`
    // n'en porte pas. Ici, le texte entre crochets reste du texte ordinaire.
    let message = "**[a](https://x.fr/?q=1)** et https://y.fr/z";
    for document in [parse(message), plain(message)] {
        assert_eq!(urls(&document), ["https://x.fr/?q=1", "https://y.fr/z"]);
        assert!(
            all_spans(&document)
                .iter()
                .any(|span| matches!(span, Span::Text { text, .. } if text.contains("[a](")))
        );
    }
}
