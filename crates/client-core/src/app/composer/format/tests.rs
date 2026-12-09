//! Tests des boutons de la barre d'outils (F195) : chaque bouton avec et
//! sans sélection, second clic, plusieurs lignes, blancs du bord,
//! sélection en partie mise en forme, limite de 2 000 caractères, curseur
//! après chaque opération, et lecture du résultat par `disvoice_text`.
//!
//! Notation : `«` et `»` bornent la sélection, `‸` est le curseur.

use disvoice_text::{Block, Document, Line, Piece, Span, Style};

use super::*;

use FormatButton::{Bold, Code, Italic, List, Quote, Spoiler, Strike};

mod reading;

/// Texte et sélection d'un brouillon noté.
fn draft(marked: &str) -> (String, Range<usize>) {
    if let Some(at) = marked.find('‸') {
        return (marked.replacen('‸', "", 1), at..at);
    }
    let start = marked.find('«').expect("sélection ou curseur");
    let end = marked.find('»').expect("fin de sélection") - '«'.len_utf8();
    (marked.replacen('«', "", 1).replacen('»', "", 1), start..end)
}

/// Brouillon noté.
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

/// Applique `button` au brouillon noté.
fn press(marked: &str, button: FormatButton) -> String {
    let (text, selection) = draft(marked);
    noted(&apply(&text, selection, button).expect("bouton appliqué"))
}

/// Appuie, vérifie, appuie de nouveau : le second clic revient au départ.
fn toggles(start: &str, button: FormatButton, once: &str) {
    let first = press(start, button);
    assert_eq!(first, once, "{button:?} sur {start:?}");
    assert_eq!(press(&first, button), start, "{button:?} sur {first:?}");
}

/// Texte du brouillon, sans les marques.
fn plain(marked: &str) -> String {
    marked.replace(['«', '»', '‸'], "")
}

/// Morceaux de la seule ligne d'un document fait d'un paragraphe.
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

/// Morceau `word` du paragraphe `marked`, lu par l'analyseur.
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

/// F195 : chaque bouton sur une sélection l'entoure (ou pose son signe en
/// début de ligne), la sélection reste sur le texte ; un second clic
/// l'enlève.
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

/// F195 : sans sélection, un bouton insère ses signes, curseur dedans ;
/// le second clic enlève la paire vide.
#[test]
fn each_button_without_a_selection_then_again() {
    toggles("un ‸", Bold, "un **‸**");
    toggles("un ‸", Italic, "un *‸*");
    toggles("un ‸", Strike, "un ~~‸~~");
    toggles("un ‸", Code, "un `‸`");
    toggles("un ‸", Spoiler, "un ||‸||");
    // Citation et liste : signe au début de la ligne du curseur, qui
    // reste devant le même texte.
    toggles("un‸ deux", Quote, "> un‸ deux");
    toggles("‸", Quote, "> ‸");
    toggles("a\nb‸c", List, "a\n- b‸c");
    toggles("‸", List, "- ‸");
}

/// F190, F191 : ce que produit chaque bouton est lu comme tel par
/// l'analyseur, et le second clic rend un texte sans mise en forme.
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

/// F195 : sur plusieurs lignes, les paires entourent chaque ligne,
/// « Code » fait un bloc, « Citation » et « Liste » marquent chaque ligne ;
/// le second clic enlève tout.
#[test]
fn a_selection_over_several_lines_for_each_button() {
    toggles("«un\ndeux»", Bold, "**«un**\n**deux»**");
    toggles("«un\ndeux»", Italic, "*«un*\n*deux»*");
    toggles("«un\ndeux»", Strike, "~~«un~~\n~~deux»~~");
    toggles("«un\ndeux»", Spoiler, "||«un||\n||deux»||");
    toggles("«un\ndeux»", Code, "```\n«un\ndeux»\n```");
    toggles("«un\ndeux»", Quote, "> «un\n> deux»");
    toggles("«un\ndeux»", List, "- «un\n- deux»");
    // Lecture par l'analyseur.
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
    // Une sélection qui finit au début d'une ligne ne la touche pas.
    assert_eq!(press("«un\n»deux", List), "- «un\n»deux");
}

/// F195 : les blancs du bord de la sélection restent hors des signes, sur
/// chaque ligne ; une ligne vide ou blanche n'en reçoit pas.
#[test]
fn a_selection_bordered_by_blanks() {
    assert_eq!(press("« mot  »", Bold), " **«mot»**  ");
    assert_eq!(press("a« mot »b", Code), "a `«mot»` b");
    assert_eq!(
        press("«  un \n\n deux »", Spoiler),
        "  ||«un|| \n\n ||deux»|| "
    );
    assert_eq!(press("«un\n\n\tdeux»", Quote), "> «un\n\n> \tdeux»");
    // Indentation du code gardée dans le bloc.
    toggles(
        "avant\n  «x = 1\ny = 2»\napres",
        Code,
        "avant\n```\n«  x = 1\ny = 2»\n```\napres",
    );
    // Une sélection faite de blancs seulement : comme un curseur à sa fin.
    assert_eq!(press("a«  »b", Bold), "a  **‸**b");
}

/// F195 : une sélection mise en forme en partie seulement en reçoit de
/// nouveaux ; des signes juste à l'intérieur ou juste autour s'enlèvent.
#[test]
fn a_selection_partly_formatted() {
    // Signes du même bouton collés au bord : l'analyseur lit tout en gras.
    let edge = press("«**a** b»", Bold);
    assert_eq!(edge, "**«**a** b»**");
    assert_eq!(read(&edge, "a b"), (BOLD, "texte"));
    let partly = press("«a *b* c»", Bold);
    assert_eq!(partly, "**«a *b* c»**");
    assert_eq!(read(&partly, "a "), (BOLD, "texte"));
    assert_eq!(read(&partly, "b"), (BOTH, "texte"));
    // Signes juste dedans, juste autour, ou à cheval.
    assert_eq!(press("«**mot**»", Bold), "«mot»");
    assert_eq!(press("**«mot»**", Bold), "«mot»");
    assert_eq!(press("«**mot»**", Bold), "«mot»");
    // Ligne déjà en gras parmi d'autres : seules les autres en reçoivent,
    // et le clic suivant enlève tout.
    let lines = press("«**un**\ndeux»", Bold);
    assert_eq!(lines, "«**un**\n**deux»**");
    assert_eq!(press(&lines, Bold), "«un\ndeux»");
    // Gras et italique partagent l'astérisque.
    assert_eq!(press("**«mot»**", Italic), "***«mot»***");
    assert_eq!(read(&press("**«mot»**", Italic), "mot"), (BOTH, "texte"));
    assert_eq!(press("***«mot»***", Bold), "*«mot»*");
    assert_eq!(press("***«mot»***", Italic), "**«mot»**");
    assert_eq!(press("*«mot»*", Bold), "***«mot»***");
    // Limite connue : l'analyseur lit « ```mot``` » comme du code entouré
    // d'accents graves affichés ; aucune écriture lue correctement n'enlève
    // le code, le bouton laisse la ligne.
    assert_eq!(press("```«mot»```", Code), "```«mot»```");
    // Liste déjà posée sur une ligne sur deux : posée sur l'autre.
    assert_eq!(press("«- un\ndeux»", List), "«- un\n- deux»");
}

/// F195 : sans sélection, le second clic n'enlève qu'une paire vide
/// autour du curseur ; un curseur dans un mot déjà en gras insère une
/// nouvelle paire.
#[test]
fn a_cursor_between_an_empty_pair() {
    assert_eq!(press("a **‸** b", Bold), "a ‸ b");
    assert_eq!(press("*‸*", Italic), "‸");
    assert_eq!(press("~~‸~~", Strike), "‸");
    assert_eq!(press("`‸`", Code), "‸");
    assert_eq!(press("||‸||", Spoiler), "‸");
    // Paire de gras vide et italique : une paire d'italique s'ajoute.
    assert_eq!(press("**‸**", Italic), "***‸***");
    assert_eq!(press("***‸***", Italic), "**‸**");
    // Curseur dans un mot en gras.
    assert_eq!(press("**mo‸t**", Bold), "**mo**‸**t**");
    // Curseur après un mot en gras : pas une paire vide.
    assert_eq!(press("**mot**‸", Bold), "**mot****‸**");
    assert_eq!(press("**mot****‸**", Bold), "**mot**‸");
    // Entre deux mises en forme collées : rien n'est fusionné, une paire
    // s'ajoute.
    assert_eq!(press("*a*‸*b*", Italic), "*a**‸**b*");
    assert_eq!(press("**x**‸**y**", Bold), "**x****‸****y**");
    assert_eq!(press("`a`‸`b`", Code), "`a``‸``b`");
    // Paire vide en bord de ligne ou près d'un blanc : enlevée.
    assert_eq!(press("a\n**‸**b", Bold), "a\n‸b");
    assert_eq!(press("a**‸** b", Bold), "a‸ b");
    // Paire vide au milieu d'un mot, entre signes de ponctuation ou
    // lettres accentuées : le second clic revient au départ.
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

/// F195 : un bouton qui ferait dépasser 2 000 caractères ne fait rien ;
/// à 2 000 tout juste, il agit. Enlever reste possible.
#[test]
fn a_button_that_would_exceed_2000_characters() {
    let near = "é".repeat(MAX_MESSAGE_CHARS - 2);
    let all = 0..near.len();
    assert_eq!(apply(&near, all.clone(), Bold), None);
    assert_eq!(apply(&near, all.clone(), Strike), None);
    assert_eq!(apply(&near, all.clone(), Spoiler), None);
    assert_eq!(apply(&near, near.len()..near.len(), Bold), None);
    for button in [Italic, Code, Quote, List] {
        let fits = apply(&near, all.clone(), button).expect("2 000 tout juste");
        assert_eq!(fits.text.chars().count(), MAX_MESSAGE_CHARS, "{button:?}");
    }
    let full = format!("**{}**", "a".repeat(MAX_MESSAGE_CHARS - 4));
    let removed = apply(&full, 2..full.len() - 2, Bold).expect("enlever");
    assert_eq!(removed.text.chars().count(), MAX_MESSAGE_CHARS - 4);
    // Brouillon déjà trop long (refusé à l'envoi) : enlever reste permis.
    let over = format!("**{}**", "a".repeat(MAX_MESSAGE_CHARS));
    assert!(apply(&over, 2..over.len() - 2, Bold).is_some());
    assert_eq!(apply(&over, 0..0, Bold), None);
}

/// Une sélection hors du texte ou au milieu d'un caractère est ignorée.
#[test]
fn an_invalid_selection_does_nothing() {
    assert_eq!(apply("é", 1..1, Bold), None);
    assert_eq!(apply("ab", 0..3, Bold), None);
    let reversed = Range { start: 2, end: 1 };
    assert_eq!(apply("ab", reversed, Bold), None);
}

/// Curseur et sélection après chaque opération, y compris quand le
/// curseur est au milieu d'un signe enlevé ou dans un texte accentué.
#[test]
fn the_cursor_after_each_operation() {
    // Sélection inchangée sur le texte, signes autour.
    assert_eq!(press("été «déjà» là", Bold), "été **«déjà»** là");
    // Curseur dans le signe de citation enlevé : au début de la ligne.
    let removed = apply("> un", 1..1, Quote).expect("citation enlevée");
    assert_eq!(noted(&removed), "‸un");
    // Sélection qui commence au début d'une ligne : après le signe posé.
    assert_eq!(press("a\n«b»", Quote), "a\n> «b»");
    // Bloc de code ajouté au milieu d'une ligne : le bloc commence sur sa
    // propre ligne, la sélection reste sur le code.
    assert_eq!(
        press("dit «un\ndeux» fin", Code),
        "dit \n```\n«un\ndeux»\n```\n fin"
    );
    // Bloc dont les clôtures sont dans la sélection : enlevé.
    assert_eq!(press("«```rust\nfn x\n```»", Code), "«fn x»");
}
