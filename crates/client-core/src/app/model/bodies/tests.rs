//! Parsed documents kept per message, and revealed spoilers.

use disvoice_protocol::{MentionSet, MessageBody, MessageContent, Nickname, PinState, TextContent};

use super::*;
use crate::state::shown::fixtures::{span, spans, user};

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn place(channel: u64, formatting: ChannelFormatting) -> Place {
    (ServerId(1), ChannelId::new(channel).unwrap(), formatting)
}

fn enabled() -> Place {
    place(1, ChannelFormatting::Enabled)
}

/// Message `value` of user 2, text `body`, never edited, without span.
fn written(value: u64, body: &str) -> ChatMessage {
    ChatMessage {
        mentions: MentionSet::none(),
        id: id(value),
        channel_id: ChannelId::new(1).unwrap(),
        author_id: user(2),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        author_avatar: None,
        content: MessageContent::text(MessageBody::new(body).unwrap()),
        created_at: Timestamp(1_795_784_709_000),
        edited_at: None,
        pin: PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

/// The same message, edited into `body` with `list` as spans.
fn edited(
    message: &ChatMessage,
    body: &str,
    list: Vec<disvoice_protocol::MentionSpan>,
) -> ChatMessage {
    let content = TextContent::text(MessageBody::new(body).unwrap())
        .with_mention_spans(spans(list))
        .unwrap();
    let at = message.edited_at.map_or(1, |at| at.0 + 1);
    ChatMessage {
        content: content.into(),
        edited_at: Some(Timestamp(at)),
        ..message.clone()
    }
}

fn revealed(bodies: &Bodies, place: Place, message: &ChatMessage) -> Vec<usize> {
    bodies
        .shown(place, message)
        .map(|kept| kept.revealed.iter().copied().collect())
        .unwrap_or_default()
}

/// The parsing is kept: a second pass returns the same document.
#[test]
fn a_document_is_kept_while_its_text_is_unchanged() {
    let message = written(1, "**a**");
    let mut bodies = Bodies::default();
    bodies.sync(enabled(), [&message]);
    let first = Arc::clone(bodies.shown(enabled(), &message).unwrap().document);
    bodies.sync(enabled(), [&message]);
    let second = bodies.shown(enabled(), &message).unwrap().document;
    assert!(Arc::ptr_eq(&first, second));
    // A version that has not been seen is not served.
    assert!(bodies.shown(enabled(), &written(1, "**b**")).is_none());
}

/// F281: a rename changes the nickname a span carries, not the parsed
/// source: the document is kept.
#[test]
fn a_rename_does_not_parse_again() {
    let with = |name: &str| {
        let content = TextContent::text(MessageBody::new("**a @bob**").unwrap())
            .with_mention_spans(spans(vec![span(4, 4, 3, name)]))
            .unwrap();
        ChatMessage {
            content: content.into(),
            ..written(1, "x")
        }
    };
    let mut bodies = Bodies::default();
    bodies.sync(enabled(), [&with("bob")]);
    let first = Arc::clone(bodies.shown(enabled(), &with("bob")).unwrap().document);
    bodies.sync(enabled(), [&with("Robert")]);
    let second = bodies.shown(enabled(), &with("Robert")).unwrap().document;
    assert!(Arc::ptr_eq(&first, second));
}

/// F198: without formatting, the raw code ranges are read once
/// and kept with the document; with it, there are none.
#[test]
fn raw_code_ranges_are_kept_without_formatting() {
    let message = written(1, "a `@bob` b");
    let disabled = place(1, ChannelFormatting::Disabled);
    let mut bodies = Bodies::default();
    bodies.sync(disabled, [&message]);
    let first = Arc::clone(bodies.shown(disabled, &message).unwrap().raw_code);
    assert_eq!(first.first(), Some(&(2..8)));
    assert_eq!(first.len(), 1);
    bodies.sync(disabled, [&message]);
    let second = bodies.shown(disabled, &message).unwrap().raw_code;
    assert!(Arc::ptr_eq(&first, second));
    bodies.sync(enabled(), [&message]);
    assert!(
        bodies
            .shown(enabled(), &message)
            .unwrap()
            .raw_code
            .is_empty()
    );
}

/// F193: a click reveals only one spoiler; changing channel,
/// editing and changing the setting mask them again.
#[test]
fn revealed_spoilers_are_forgotten() {
    let body = "||un|| et ||deux||";
    let (one, two) = (written(1, body), written(2, body));
    let mut bodies = Bodies::default();
    bodies.sync(enabled(), [&one, &two]);
    bodies.reveal(id(1), 1);
    bodies.reveal(id(1), 7);
    assert_eq!(revealed(&bodies, enabled(), &one), [1]);
    assert!(revealed(&bodies, enabled(), &two).is_empty());

    // Edit: the document is redone, nothing is revealed.
    let one = edited(&one, "||un|| et ||trois||", Vec::new());
    bodies.sync(enabled(), [&one]);
    assert!(revealed(&bodies, enabled(), &one).is_empty());

    // Changement de canal, puis retour.
    bodies.reveal(id(1), 0);
    let other = place(2, ChannelFormatting::Enabled);
    bodies.sync(other, []);
    bodies.sync(enabled(), [&one]);
    assert!(revealed(&bodies, enabled(), &one).is_empty());

    // Setting change.
    bodies.reveal(id(1), 0);
    let disabled = place(1, ChannelFormatting::Disabled);
    bodies.sync(disabled, [&one]);
    bodies.reveal(id(1), 0);
    // Without formatting, there is no spoiler to reveal.
    assert!(revealed(&bodies, disabled, &one).is_empty());
    assert!(bodies.shown(enabled(), &one).is_none());
}

/// F193, F281: an edit that only changes who a span designates gives the
/// same parsed source, yet the revealed spoilers are forgotten.
#[test]
fn an_edit_of_the_mention_alone_hides_the_spoilers_again() {
    let before = edited(
        &written(1, "x"),
        "@bob ||secret||",
        vec![span(0, 4, 3, "bob")],
    );
    let mut bodies = Bodies::default();
    bodies.sync(enabled(), [&before]);
    bodies.reveal(id(1), 0);
    assert_eq!(revealed(&bodies, enabled(), &before), [0]);
    let after = edited(&before, "@eve ||secret||", vec![span(0, 4, 4, "eve")]);
    bodies.sync(enabled(), [&after]);
    assert!(revealed(&bodies, enabled(), &after).is_empty());
}

/// A message that vanished from the channel is forgotten.
#[test]
fn a_deleted_message_is_purged() {
    let (one, two) = (written(1, "a"), written(2, "b"));
    let mut bodies = Bodies::default();
    bodies.sync(enabled(), [&one, &two]);
    bodies.sync(enabled(), [&two]);
    assert!(bodies.shown(enabled(), &one).is_none());
    assert!(bodies.shown(enabled(), &two).is_some());
}

#[test]
fn spoilers_are_counted_in_every_block() {
    let document = analyse(
        "||a||\n> ||b||\n- ||c|| ||d||\n1. ||e||\n```\n||f||\n```",
        ChannelFormatting::Enabled,
    );
    assert_eq!(spoilers(&document), 5);
}
