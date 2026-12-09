//! Ce que produit chaque bouton, relu par l'analyseur (F190, F191, F195) :
//! sélections variées, sélections qui contiennent déjà des signes,
//! lignes de liste et de citation, limites connues.

use super::*;

/// Boutons à paire de signes.
const PAIRS: [FormatButton; 5] = [Bold, Italic, Strike, Code, Spoiler];

/// Morceaux (texte, style, place) de toutes les lignes de texte du
/// document, hors blocs de code.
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

/// Texte affiché, morceau après morceau.
fn shown(text: &str) -> String {
    all_spans(text)
        .into_iter()
        .map(|(text, _, _)| text)
        .collect()
}

/// Le morceau porte-t-il la mise en forme de `button` ?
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

/// Tout le texte affiché de `marked` porte-t-il la mise en forme de
/// `button` ?
fn all_have(marked: &str, button: FormatButton) -> bool {
    let spans = all_spans(&plain(marked));
    !spans.is_empty()
        && spans
            .iter()
            .all(|span| span.0.trim().is_empty() || has(button, span))
}

/// Appuie sur `button` : le résultat est lu avec sa mise en forme partout
/// et affiche le même texte ; le second clic revient au départ, ou
/// enlève toute cette mise en forme, texte affiché inchangé.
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

/// F195 : accents, emoji, texte autour, sélection sur une ligne de liste,
/// de citation ou numérotée : chaque bouton à paire est lu partout.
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

/// F195 : plusieurs lignes, dont des lignes de liste : chaque ligne est
/// entourée après son signe de début de ligne, la liste reste une liste.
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

/// F195 : une sélection qui contient déjà des signes du même bouton en
/// reçoit de nouveaux, lus par l'analyseur : jamais de signe resté visible.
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
    // Italique et code : les signes du dedans sont fondus dans la paire.
    assert_eq!(press("«*a* b»", Italic), "*«a b»*");
    assert_eq!(press("«`a` b»", Code), "`«a b»`");
    // Gras : la paire du dedans reste, l'analyseur lit tout en gras.
    assert_eq!(press("«**a** et **b**»", Bold), "**«**a** et **b**»**");
}

/// Limites connues : sans écriture que l'analyseur lirait correctement,
/// le bouton laisse la ligne telle quelle plutôt que d'afficher des signes.
#[test]
fn known_limits_leave_the_line() {
    // Un accent grave seul ne peut pas entrer dans du code (pas
    // d'échappement dans la grammaire, F192).
    assert_eq!(press("«a`b»", Code), "«a`b»");
    // Sortir du gras un mot entouré de blancs : la fermeture devrait
    // suivre un blanc, ce que la grammaire refuse (F190).
    assert_eq!(press("**a «b» c**", Bold), "**a «b» c**");
    // Collé à des lettres des deux côtés, c'est possible.
    assert_eq!(press("**ab«c»d**", Bold), "**ab**«c»**d**");
}
