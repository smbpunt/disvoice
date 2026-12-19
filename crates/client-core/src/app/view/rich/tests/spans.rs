//! Mention spans in the text drawn (F281): `@` and the current nickname,
//! whole and apart, highlighted only when mentioned; no nickname searched
//! in the text.

use super::*;

/// Look of the span of rank 0.
fn member_look(style: Emphasis, mentioned: bool) -> Look {
    Look::Member {
        style,
        card: CardTarget::new(crate::servers::ServerId(1), member(0)),
        mentioned,
    }
}

/// F190, F281: a mention in bold keeps the bold, apart from the text
/// around it.
#[test]
fn a_mention_in_bold_stays_bold() {
    let text = build(
        "**a @Robert b**",
        ChannelFormatting::Enabled,
        false,
        &[(4..11, true)],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("a ", &Look::Text(BOLD), false),
            ("@Robert", &member_look(BOLD, true), false),
            (" b", &Look::Text(BOLD), false),
        ]
    );
}

/// F281: a span whose member is not in the mentions (the author, a reader
/// without the right) shows the nickname, not highlighted.
#[test]
fn a_span_outside_the_mentions_is_not_highlighted() {
    let text = build(
        "moi @alice",
        ChannelFormatting::Enabled,
        false,
        &[(4..10, false)],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("moi ", &Look::Text(NONE), false),
            ("@alice", &member_look(NONE, false), false),
        ]
    );
}

/// F282: an `@nickname` without span (written before the V1.7 under a
/// nickname changed since) is shown as written, not highlighted.
#[test]
fn an_at_nickname_without_span_is_plain_text() {
    let text = build("salut @bob", ChannelFormatting::Enabled, false, &[], &[]);
    assert_eq!(runs(&text), [("salut @bob", &Look::Text(NONE), false)]);
}

/// F281: a nickname holding formatting markers is drawn whole, as
/// written, and does not format the text after it.
#[test]
fn a_nickname_with_markers_stays_whole() {
    let text = build(
        "@*bo* et *x*",
        ChannelFormatting::Enabled,
        false,
        &[(0..5, true)],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("@*bo*", &member_look(NONE, true), false),
            (" et ", &Look::Text(NONE), false),
            ("x", &Look::Text(ITALIC), false),
        ]
    );
}

/// F193, F281: a hidden spoiler masks the current nickname; revealed, the
/// mention is apart.
#[test]
fn a_span_in_a_spoiler_is_masked_then_shown() {
    let body = "||@Robert||";
    let hidden = build(
        body,
        ChannelFormatting::Enabled,
        false,
        &[(2..9, true)],
        &[],
    );
    assert_eq!(runs(&hidden), [("xxxxxxx", &reveal(0), false)]);
    let shown = build(
        body,
        ChannelFormatting::Enabled,
        false,
        &[(2..9, true)],
        &[0],
    );
    assert_eq!(runs(&shown), [("@Robert", &member_look(NONE, true), true)]);
}

/// F114, F200, F281: without formatting, a span is apart too; with `@all`,
/// only `@all` is highlighted, still found in the text after the span.
#[test]
fn everyone_after_a_span_in_raw_text() {
    let text = build(
        "`c` @Robert @tous",
        ChannelFormatting::Disabled,
        true,
        &[(4..11, false)],
        &[],
    );
    assert_eq!(
        runs(&text),
        [
            ("`c` ", &Look::Text(NONE), false),
            ("@Robert", &member_look(NONE, false), false),
            (" ", &Look::Text(NONE), false),
            ("@tous", &Look::Everyone(NONE), false),
        ]
    );
}

/// F198, F281: without formatting, a span that falls in code (the server
/// gives none there, the screen does not rely on it) is drawn as the
/// code's text, not highlighted.
#[test]
fn a_span_in_raw_code_is_plain_text() {
    let text = build(
        "`@bob` x",
        ChannelFormatting::Disabled,
        false,
        &[(1..5, true)],
        &[],
    );
    let pieces = runs(&text);
    assert!(
        pieces
            .iter()
            .all(|(_, look, _)| matches!(look, Look::Text(_)))
    );
    let joined: String = pieces.iter().map(|(text, _, _)| *text).collect();
    assert_eq!(joined, "`@bob` x");
}

/// F192, F198, F281: a span in inline code, in a code block or in a link
/// is put back as written there, never as a mention.
#[test]
fn a_span_in_code_or_link_is_put_back() {
    let text = build(
        "`@bob`\n```\n@eve\n```",
        ChannelFormatting::Enabled,
        false,
        &[(1..5, true), (11..15, true)],
        &[],
    );
    let [RichBlock::Paragraph(lines), RichBlock::Code(code)] = text.blocks.as_slice() else {
        panic!("{text:?}");
    };
    assert_eq!(lines[0].runs[0].text, "@bob");
    assert_eq!(lines[0].runs[0].look, Look::Code);
    assert_eq!(code, "@eve");
    let link = build(
        "voir https://ex.fr/@bob",
        ChannelFormatting::Enabled,
        false,
        &[(19..23, true)],
        &[],
    );
    assert_eq!(
        runs(&link),
        [
            ("voir ", &Look::Text(NONE), false),
            ("https://ex.fr/@bob", &Look::Link(NONE), false),
        ]
    );
}

/// F281: a message with 100 spans draws each one, the last (rank 99)
/// included, as its member.
#[test]
fn the_hundredth_span_is_drawn() {
    let body = "@ab ".repeat(100);
    // 50 mentioned at most: the others are spans only.
    let marks: Vec<Mark> = (0..100).map(|n| (n * 4..n * 4 + 3, n < 50)).collect();
    let text = build(&body, ChannelFormatting::Enabled, false, &marks, &[]);
    let members: Vec<UserId> = text
        .runs()
        .filter_map(|run| match run.look {
            Look::Member { card, .. } => Some(card.user),
            Look::Text(_) | Look::Everyone(_) | Look::Code | Look::Link(_) | Look::Hidden(_) => {
                None
            }
        })
        .collect();
    assert_eq!(members.len(), 100);
    assert_eq!(members.last(), Some(&member(99)));
}
