//! Displayed text of a message (F281, F282).

use disvoice_protocol::MentionSpan;

use super::fixtures::{span, spans, user};
use super::*;

fn nickname(text: &str) -> Nickname {
    Nickname::new(text).unwrap()
}

/// Displayed text and its `@nickname`, without renames.
fn display(body: &str, list: Vec<MentionSpan>) -> (String, Vec<String>) {
    let spans = spans(list);
    let shown = shown(body, &spans, |_| None);
    let names = shown
        .mentions
        .iter()
        .map(|mention| shown.text[mention.range.clone()].to_owned())
        .collect();
    (shown.text.into_owned(), names)
}

/// No span: the text as written, borrowed, `@` included.
#[test]
fn without_span_the_text_is_kept() {
    let body = "salut @bob et @tous";
    let spans = MentionSpans::default();
    let shown = shown(body, &spans, |_| None);
    assert!(matches!(shown.text, Cow::Borrowed(text) if text == body));
    assert!(shown.mentions.is_empty());
}

/// One span: replaced by `@` and the current nickname, longer or shorter
/// than the written one; the text of the span is not read.
#[test]
fn one_span_takes_the_current_nickname() {
    assert_eq!(
        display("salut @bob !", vec![span(6, 4, 2, "Robert")]),
        ("salut @Robert !".to_owned(), vec!["@Robert".to_owned()])
    );
    assert_eq!(
        display("salut @Bérénice !", vec![span(6, 9, 2, "Bé")]),
        ("salut @Bé !".to_owned(), vec!["@Bé".to_owned()])
    );
    // Whatever the span holds, only its place counts.
    assert_eq!(display("@xyz", vec![span(0, 4, 2, "bob")]).0, "@bob");
}

/// Three spans, the last at the very end of the text.
#[test]
fn three_spans_in_order() {
    let body = "@a, @bb et @ccc";
    let list = vec![
        span(0, 2, 2, "anne"),
        span(4, 3, 3, "bo"),
        span(11, 4, 4, "Cécile Dupont"),
    ];
    assert_eq!(
        display(body, list),
        (
            "@anne, @bo et @Cécile Dupont".to_owned(),
            vec![
                "@anne".to_owned(),
                "@bo".to_owned(),
                "@Cécile Dupont".to_owned()
            ]
        )
    );
}

/// Positions count code points: an emoji (one code point, four bytes)
/// or a composed one before the span does not shift it.
#[test]
fn an_emoji_before_the_span_counts_as_characters() {
    assert_eq!(
        display("😀 @bob", vec![span(2, 4, 2, "Bobby")]).0,
        "😀 @Bobby"
    );
    // 👍🏽: two code points.
    assert_eq!(
        display("👍🏽 @bob ok", vec![span(3, 4, 2, "bo")]).0,
        "👍🏽 @bo ok"
    );
}

/// A nickname renamed during the session wins over the one the span
/// carries (message read by the server just before the rename).
#[test]
fn the_latest_rename_wins_over_the_span() {
    let spans = spans(vec![span(0, 4, 2, "bob"), span(5, 4, 3, "eve")]);
    let renamed = nickname("Bobby");
    let shown = shown("@bob @eve", &spans, |who| {
        (who == user(2)).then_some(&renamed)
    });
    assert_eq!(shown.text, "@Bobby @eve");
    assert_eq!(shown.mentions[0].user_id, user(2));
    assert_eq!(shown.mentions[1].range, 7..11);
}

/// A span that does not fit in the text is ignored, the rest kept.
#[test]
fn a_span_beyond_the_text_is_ignored() {
    let list = vec![span(0, 2, 2, "anne"), span(3, 4, 3, "bob")];
    assert_eq!(display("@a @b", list).0, "@anne @b");
}

/// The bot's reading: each nickname of a span marked, the rest of the
/// text untouched; no span, the text as written.
#[test]
fn marked_nicknames_keep_the_rest_of_the_text() {
    let two = spans(vec![span(0, 4, 2, "bob"), span(8, 4, 3, "eve")]);
    let mark = |name: &str| format!("[{name}]");
    let text = marked(shown("@bob et @eve !", &two, |_| None), mark);
    assert_eq!(text, "@[bob] et @[eve] !");
    let none = spans(Vec::new());
    assert_eq!(marked(shown("@bob", &none, |_| None), mark), "@bob");
}
