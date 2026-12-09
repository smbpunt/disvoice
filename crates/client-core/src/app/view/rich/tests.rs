//! Texte d'un message prêt à dessiner : chaque mise en forme, texte brut,
//! spoilers, liens et mentions hors du code.

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelFormatting, MessageId};
use disvoice_text::code_ranges;

use super::*;
use crate::app::model::analyse;

const BOLD: Emphasis = Emphasis {
    bold: true,
    italic: false,
    strike: false,
};
const ITALIC: Emphasis = Emphasis {
    bold: false,
    italic: true,
    strike: false,
};
const STRIKE: Emphasis = Emphasis {
    bold: false,
    italic: false,
    strike: true,
};
const NONE: Emphasis = Emphasis {
    bold: false,
    italic: false,
    strike: false,
};

fn id() -> MessageId {
    MessageId::new(7).unwrap()
}

/// Texte d'un message, comme le fait la vue du chat.
fn build(body: &str, formatting: ChannelFormatting, names: &[&str], shown: &[usize]) -> RichText {
    let revealed: BTreeSet<usize> = shown.iter().copied().collect();
    let raw_code = match formatting {
        ChannelFormatting::Enabled => Vec::new(),
        ChannelFormatting::Disabled => code_ranges(body),
    };
    let marks = Marks {
        message: id(),
        names,
        revealed: &revealed,
        raw_code: &raw_code,
    };
    rich_text(&analyse(body, formatting), &marks)
}

fn formatted(body: &str) -> RichText {
    build(body, ChannelFormatting::Enabled, &[], &[])
}

/// Morceaux de la seule ligne d'un paragraphe.
fn runs(text: &RichText) -> Vec<(&str, &Look, bool)> {
    let [RichBlock::Paragraph(lines)] = text.blocks.as_slice() else {
        panic!("un paragraphe attendu : {text:?}");
    };
    lines
        .iter()
        .flat_map(|line| &line.runs)
        .map(|run| (run.text.as_str(), &run.look, run.in_spoiler))
        .collect()
}

fn reveal(spoiler: usize) -> Look {
    Look::Hidden(Intent::RevealSpoiler(id(), spoiler))
}

/// F190 : gras, italique, barré et code en ligne, chacun à part.
#[test]
fn inline_formats_are_distinct() {
    let text = formatted("**g** *i* ~~b~~ `c`");
    assert_eq!(
        runs(&text),
        [
            ("g", &Look::Text(BOLD), false),
            (" ", &Look::Text(NONE), false),
            ("i", &Look::Text(ITALIC), false),
            (" ", &Look::Text(NONE), false),
            ("b", &Look::Text(STRIKE), false),
            (" ", &Look::Text(NONE), false),
            ("c", &Look::Code, false),
        ]
    );
}

/// F191, F192 : bloc de code sans mot de langage, citation, listes à
/// puces et numérotée, chacun son bloc.
#[test]
fn blocks_are_distinct() {
    let text = formatted("```rust\nlet a = **1**;\n```\n> cité\n- puce\n3. trois\n4. quatre");
    let plain = |text: &str| RichLine {
        runs: vec![Run {
            text: text.to_owned(),
            look: Look::Text(NONE),
            in_spoiler: false,
        }],
    };
    assert_eq!(
        text.blocks,
        [
            RichBlock::Code("let a = **1**;".to_owned()),
            RichBlock::Quote(vec![plain("cité")]),
            RichBlock::BulletList(vec![plain("puce")]),
            RichBlock::NumberedList(vec![
                NumberedLine {
                    number: "3".to_owned(),
                    line: plain("trois"),
                },
                NumberedLine {
                    number: "4".to_owned(),
                    line: plain("quatre"),
                },
            ]),
        ]
    );
}

/// F200 : sans mise en forme, le texte reste brut, signes compris, et ses
/// liens restent des liens.
#[test]
fn a_disabled_channel_shows_the_raw_text() {
    let body = "**g** ||s|| `c` https://ex.fr/a";
    let text = build(body, ChannelFormatting::Disabled, &[], &[]);
    assert_eq!(
        runs(&text),
        [
            ("**g** ||s|| `c` ", &Look::Text(NONE), false),
            ("https://ex.fr/a", &Look::Link(NONE), false),
        ]
    );
}

/// F193 : un spoiler masqué ne montre rien de son texte et se révèle par
/// son rang ; révéler l'un laisse l'autre masqué.
#[test]
fn one_spoiler_out_of_two_is_revealed() {
    let body = "||un 🙂|| et ||deux||";
    let hidden = formatted(body);
    assert_eq!(
        runs(&hidden),
        [
            ("xx x", &reveal(0), false),
            (" et ", &Look::Text(NONE), false),
            ("xxxx", &reveal(1), false),
        ]
    );
    let second = build(body, ChannelFormatting::Enabled, &[], &[1]);
    assert_eq!(
        runs(&second),
        [
            ("xx x", &reveal(0), false),
            (" et ", &Look::Text(NONE), false),
            ("deux", &Look::Text(NONE), true),
        ]
    );
}

/// F193 : un lien dans un spoiler masqué n'est pas un lien ; révélé, il
/// en redevient un.
#[test]
fn a_link_in_a_hidden_spoiler_does_not_open() {
    let body = "||voir https://ex.fr||";
    let hidden = formatted(body);
    assert!(
        runs(&hidden)
            .iter()
            .all(|(_, look, _)| !matches!(look, Look::Link(_)))
    );
    let shown = build(body, ChannelFormatting::Enabled, &[], &[0]);
    assert_eq!(
        runs(&shown),
        [
            ("voir ", &Look::Text(NONE), true),
            ("https://ex.fr", &Look::Link(NONE), true),
        ]
    );
}

/// F201, F202 : le texte d'un lien est l'adresse ouverte ; `[texte](…)`
/// reste affiché tel quel, seule l'adresse est cliquable ; la ponctuation
/// finale n'en fait pas partie.
#[test]
fn a_link_shows_the_address_it_opens() {
    let text = formatted("[ici](https://ex.fr/p?q=1). **https://gras.fr**");
    let links: Vec<_> = runs(&text)
        .into_iter()
        .filter(|(_, look, _)| matches!(look, Look::Link(_)))
        .collect();
    assert_eq!(
        links,
        [
            ("https://ex.fr/p?q=1", &Look::Link(NONE), false),
            ("https://gras.fr", &Look::Link(BOLD), false),
        ]
    );
    // `www.` seul, `mailto:` ou `disvoice://` restent du texte.
    let other = formatted("www.ex.fr mailto:a@b.fr disvoice://x");
    assert!(
        runs(&other)
            .iter()
            .all(|(_, look, _)| matches!(look, Look::Text(_)))
    );
}

/// F112, F198 : une mention retenue est mise en évidence, pas dans du
/// code, en ligne ou en bloc.
#[test]
fn a_mention_in_code_is_not_highlighted() {
    let text = build(
        "`@bob` et @bob\n```\n@bob\n```",
        ChannelFormatting::Enabled,
        &["bob"],
        &[],
    );
    let [RichBlock::Paragraph(lines), RichBlock::Code(code)] = text.blocks.as_slice() else {
        panic!("{text:?}");
    };
    assert_eq!(code, "@bob");
    let looks: Vec<_> = lines[0].runs.iter().map(|run| &run.look).collect();
    assert_eq!(
        looks,
        [&Look::Code, &Look::Text(NONE), &Look::Mention(NONE)]
    );
    // En gras, la mention garde son style.
    let bold = build("**@bob**", ChannelFormatting::Enabled, &["bob"], &[]);
    assert_eq!(runs(&bold), [("@bob", &Look::Mention(BOLD), false)]);
}

/// F198, F200 : sans mise en forme, une mention écrite dans du code n'est
/// pas mise en évidence non plus.
#[test]
fn a_mention_in_raw_code_is_not_highlighted() {
    let text = build(
        "`x @bob` et @bob\n@bob",
        ChannelFormatting::Disabled,
        &["bob"],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("`x @bob` et ", &Look::Text(NONE), false),
            ("@bob", &Look::Mention(NONE), false),
            ("@bob", &Look::Mention(NONE), false),
        ]
    );
}

/// F198, F200 : sans mise en forme, un bloc de code sur plusieurs lignes
/// éteint les mentions de toutes ses lignes ; celles d'avant et d'après
/// le bloc restent en évidence (les positions dans le texte brut suivent
/// les sauts de ligne).
#[test]
fn a_mention_in_a_raw_code_block_is_not_highlighted() {
    let text = build(
        "avant @bob\n```\n@bob\nfin @bob\n```\naprès @bob",
        ChannelFormatting::Disabled,
        &["bob"],
        &[],
    );
    let [RichBlock::Paragraph(lines)] = text.blocks.as_slice() else {
        panic!("{text:?}");
    };
    let mentions: Vec<usize> = lines
        .iter()
        .map(|line| {
            line.runs
                .iter()
                .filter(|run| matches!(run.look, Look::Mention(_)))
                .count()
        })
        .collect();
    assert_eq!(mentions, [1, 0, 0, 0, 0, 1]);
    let last: Vec<&str> = lines[5].runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(last, ["après ", "@bob"]);
}

/// Le cache d'un spoiler garde les blancs et cache tout le reste.
#[test]
fn the_mask_keeps_blanks_only() {
    assert_eq!(mask("a b\tc🙂é"), "x x\txxx");
}
