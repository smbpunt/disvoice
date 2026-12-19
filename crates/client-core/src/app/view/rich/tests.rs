//! Text of a message ready to draw: each formatting, raw text,
//! spoilers, links, `@all` outside code and mention spans.

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelFormatting, MentionSet, MentionedUsers, MessageId, UserId};
use disvoice_text::code_ranges;

use super::*;
use crate::app::model::analyse;
use crate::app::model::bodies::marked::marked;
use crate::state::shown::fixtures::{span, spans};
use crate::state::shown::shown;

mod spans;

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

/// A span of the text: its bytes, and is its member mentioned? The span
/// of rank `n` designates [`member`]`(n)`, under the nickname it covers,
/// so the displayed text is the text as written.
type Mark = (std::ops::Range<usize>, bool);

/// Member designated by the span of rank `rank`.
fn member(rank: usize) -> UserId {
    UserId::new(10 + u64::try_from(rank).unwrap()).unwrap()
}

/// Text of a message, as the chat view does: its marked source parsed,
/// its displayed text, its spans and `@all` retained or not.
fn build(
    body: &str,
    formatting: ChannelFormatting,
    everyone: bool,
    marks: &[Mark],
    shown_spoilers: &[usize],
) -> RichText {
    let revealed: BTreeSet<usize> = shown_spoilers.iter().copied().collect();
    let chars = |byte: usize| u64::try_from(body[..byte].chars().count()).unwrap();
    let list = marks
        .iter()
        .enumerate()
        .map(|(rank, (range, _))| {
            let length = chars(range.end) - chars(range.start);
            let who = member(rank).get();
            span(
                chars(range.start),
                length,
                who,
                &body[range.start + 1..range.end],
            )
        })
        .collect();
    let spans = spans(list);
    let mentions = if everyone {
        MentionSet::Everyone
    } else {
        let users = marks
            .iter()
            .enumerate()
            .filter(|(_, (_, mentioned))| *mentioned)
            .map(|(rank, _)| member(rank))
            .collect();
        MentionSet::Users {
            users: MentionedUsers::new(users).unwrap(),
        }
    };
    let displayed = shown(body, &spans, |_| None);
    assert_eq!(displayed.text, body, "the nicknames are those written");
    let source = marked(body, &spans);
    let raw_code = match formatting {
        ChannelFormatting::Enabled => Vec::new(),
        ChannelFormatting::Disabled => code_ranges(&source),
    };
    let marks = Marks {
        server: crate::servers::ServerId(1),
        message: id(),
        mentions: &mentions,
        shown: &displayed,
        revealed: &revealed,
        raw_code: &raw_code,
    };
    rich_text(&analyse(&source, formatting), &marks)
}

fn formatted(body: &str) -> RichText {
    build(body, ChannelFormatting::Enabled, false, &[], &[])
}

/// Pieces of the single line of a paragraph.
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

/// F190: bold, italic, strikethrough and inline code, each apart.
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

/// F191, F192: code block without a language word, quote, bulleted
/// and numbered lists, each its own block.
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

/// F200: without formatting, the text stays raw, markers included, and its
/// links stay links.
#[test]
fn a_disabled_channel_shows_the_raw_text() {
    let body = "**g** ||s|| `c` https://ex.fr/a";
    let text = build(body, ChannelFormatting::Disabled, false, &[], &[]);
    assert_eq!(
        runs(&text),
        [
            ("**g** ||s|| `c` ", &Look::Text(NONE), false),
            ("https://ex.fr/a", &Look::Link(NONE), false),
        ]
    );
}

/// F193: a hidden spoiler shows nothing of its text and is revealed by
/// its rank; revealing one leaves the other hidden.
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
    let second = build(body, ChannelFormatting::Enabled, false, &[], &[1]);
    assert_eq!(
        runs(&second),
        [
            ("xx x", &reveal(0), false),
            (" et ", &Look::Text(NONE), false),
            ("deux", &Look::Text(NONE), true),
        ]
    );
}

/// F193: a link in a hidden spoiler is not a link; revealed, it
/// becomes one again.
#[test]
fn a_link_in_a_hidden_spoiler_does_not_open() {
    let body = "||voir https://ex.fr||";
    let hidden = formatted(body);
    assert!(
        runs(&hidden)
            .iter()
            .all(|(_, look, _)| !matches!(look, Look::Link(_)))
    );
    let shown = build(body, ChannelFormatting::Enabled, false, &[], &[0]);
    assert_eq!(
        runs(&shown),
        [
            ("voir ", &Look::Text(NONE), true),
            ("https://ex.fr", &Look::Link(NONE), true),
        ]
    );
}

/// F201, F202: the text of a link is the opened address; `[texte](…)`
/// stays displayed as is, only the address is clickable; the final
/// punctuation is not part of it.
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
    // A lone `www.`, `mailto:` or `disvoice://` stay text.
    let other = formatted("www.ex.fr mailto:a@b.fr disvoice://x");
    assert!(
        runs(&other)
            .iter()
            .all(|(_, look, _)| matches!(look, Look::Text(_)))
    );
}

/// F114, F198: a retained `@all` is highlighted, not in
/// code, inline or block.
#[test]
fn a_mention_in_code_is_not_highlighted() {
    let text = build(
        "`@tous` et @tous\n```\n@tous\n```",
        ChannelFormatting::Enabled,
        true,
        &[],
        &[],
    );
    let [RichBlock::Paragraph(lines), RichBlock::Code(code)] = text.blocks.as_slice() else {
        panic!("{text:?}");
    };
    assert_eq!(code, "@tous");
    let looks: Vec<_> = lines[0].runs.iter().map(|run| &run.look).collect();
    assert_eq!(
        looks,
        [&Look::Code, &Look::Text(NONE), &Look::Everyone(NONE)]
    );
    // In bold, the mention keeps its style.
    let bold = build("**@tous**", ChannelFormatting::Enabled, true, &[], &[]);
    assert_eq!(runs(&bold), [("@tous", &Look::Everyone(BOLD), false)]);
}

/// F198, F200: without formatting, an `@all` written in code is
/// not highlighted either.
#[test]
fn a_mention_in_raw_code_is_not_highlighted() {
    let text = build(
        "`x @tous` et @tous\n@tous",
        ChannelFormatting::Disabled,
        true,
        &[],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("`x @tous` et ", &Look::Text(NONE), false),
            ("@tous", &Look::Everyone(NONE), false),
            ("@tous", &Look::Everyone(NONE), false),
        ]
    );
}

/// F198, F200: without formatting, a multi-line code block
/// turns off the mentions of all its lines; those before and after
/// the block stay highlighted (positions in the raw text follow
/// line breaks).
#[test]
fn a_mention_in_a_raw_code_block_is_not_highlighted() {
    let text = build(
        "avant @tous\n```\n@tous\nfin @tous\n```\naprès @tous",
        ChannelFormatting::Disabled,
        true,
        &[],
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
                .filter(|run| matches!(run.look, Look::Everyone(_)))
                .count()
        })
        .collect();
    assert_eq!(mentions, [1, 0, 0, 0, 0, 1]);
    let last: Vec<&str> = lines[5].runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(last, ["après ", "@tous"]);
}

/// A spoiler's mask keeps blanks and hides everything else.
#[test]
fn the_mask_keeps_blanks_only() {
    assert_eq!(mask("a b\tc🙂é"), "x x\txxx");
}
