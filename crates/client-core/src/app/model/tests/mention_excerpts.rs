//! Mentions that follow the identity (F281), continued: a nickname holding
//! formatting signs is drawn whole and literal in the thread and in the
//! four excerpts; a nickname with a space; a typed marker; the home
//! already open when someone else is renamed.

use crate::state::Role;
use disvoice_protocol::{ChatMessage, Nickname, OnlineUser, Reply, ServerMessage};

use super::home::busy;
use super::mention_spans::{content, joined, mentioning, pieces, renamed, span};
use super::pins::{DONE, SERVER, items as pinned_items, opened, shown, toggle};
use super::replies::created;
use super::search::{items as found_items, search};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, message, message_id, user};
use crate::app::intent::Intent;
use crate::app::view::{Emphasis, Look, QuoteView};

/// Third user, with a nickname holding a space.
const JEAN: u64 = 3;

/// Message `id` of bob: "salut @bob et *x*", which mentions me.
fn starred(id: u64, channel_id: u64) -> ChatMessage {
    ChatMessage {
        content: content("salut @bob et *x*", vec![span(6, 4, BOB, "bob")]),
        mentions: mentioning(&[ME]),
        ..message(id, channel_id, BOB)
    }
}

const ITALIC: Emphasis = Emphasis {
    bold: false,
    italic: true,
    strike: false,
};

/// F190, F281: bob renamed `*bo*`; the thread shows `@*bo*` as written
/// and only `x` in italics.
#[test]
fn a_nickname_with_signs_stays_literal_in_the_thread() {
    let mut harness = opened(Role::Member);
    created(&mut harness, starred(201, ANNONCES));
    harness.message(SERVER, renamed(BOB, "*bo*"));
    let runs: Vec<(String, Look)> = shown(&harness, 201)
        .text
        .runs()
        .map(|run| (run.text.clone(), run.look.clone()))
        .collect();
    let texts: Vec<&str> = runs.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(texts, ["salut ", "@*bo*", " et ", "x"]);
    assert_eq!(runs[3].1, Look::Text(ITALIC));
}

/// F212, F218, F222, F281: in the quoted line, the pinned list and the
/// search results, `*bo*` is literal and formats nothing.
#[test]
fn a_nickname_with_signs_stays_literal_in_the_excerpts() {
    let mut harness = opened(Role::Member);
    let quoted = disvoice_protocol::QuotedContent::of(&starred(160, ANNONCES).content);
    let answer = ChatMessage {
        reply: Some(Reply::Available {
            message_id: message_id(160),
            author_id: user(BOB),
            author_nickname: Nickname::new("bob").unwrap(),
            content: quoted,
        }),
        ..message(201, ANNONCES, ME)
    };
    created(&mut harness, answer);
    toggle(&mut harness);
    let pinned = ChatMessage {
        pin: disvoice_protocol::PinState::Pinned,
        ..starred(160, ANNONCES)
    };
    let messages = vec![pinned];
    let channel_id = super::channel(ANNONCES);
    harness.message(
        SERVER,
        ServerMessage::Pins {
            channel_id,
            messages,
            state: DONE,
        },
    );
    harness.message(SERVER, renamed(BOB, "*bo*"));
    let expected = "salut @*bo* et x";
    match shown(&harness, 201).quote {
        Some(QuoteView::Available { excerpt, .. }) => assert_eq!(joined(&excerpt), expected),
        other => panic!("{other:?}"),
    }
    assert_eq!(joined(&pinned_items(&harness)[0].excerpt), expected);
    search(&mut harness, "salut");
    let messages = vec![starred(160, ANNONCES)];
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages,
            state: DONE,
        },
    );
    assert_eq!(joined(&found_items(&harness)[0].excerpt), expected);
}

/// F170, F281: the home, already open, follows the rename of the author
/// mentioned in the text, `*bo*` literal.
#[test]
fn the_open_home_follows_the_rename_of_another_member() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mention = starred(50, DISCUSSION);
    harness.message(SERVER, ServerMessage::MessageCreated { message: mention });
    harness.intent(Intent::OpenHome);
    let text = |harness: &Harness| {
        let entry = busy(harness).mentions.remove(0);
        entry
            .message
            .map(|message| (message.author, joined(&message.text)))
    };
    assert_eq!(
        text(&harness),
        Some(("bob".to_owned(), "salut @bob et x".to_owned()))
    );
    harness.message(SERVER, renamed(BOB, "*bo*"));
    assert_eq!(
        text(&harness),
        Some(("*bo*".to_owned(), "salut @*bo* et x".to_owned()))
    );
}

/// F112, F115, F281: a message that mentions me is highlighted and its
/// mention too; a nickname with a space (`@Jean Pierre`) is one span,
/// highlighted, in a message that does not mention me.
#[test]
fn a_message_that_mentions_me_is_highlighted() {
    let mut harness = opened(Role::Member);
    let jean = OnlineUser {
        user_id: user(JEAN),
        nickname: Nickname::new("Jean Pierre").unwrap(),
        standing: crate::state::role::fixtures::standing(Role::Member),
        status: disvoice_protocol::Status::Online,
        avatar: None,
    };
    harness.message(SERVER, ServerMessage::UserConnected { user: jean });
    let mine = ChatMessage {
        content: content("coucou @alice !", vec![span(7, 6, ME, "alice")]),
        mentions: mentioning(&[ME]),
        ..message(201, ANNONCES, BOB)
    };
    let other = ChatMessage {
        content: content(
            "@Jean Pierre tu viens ?",
            vec![span(0, 12, JEAN, "Jean Pierre")],
        ),
        mentions: mentioning(&[JEAN]),
        ..message(202, ANNONCES, BOB)
    };
    created(&mut harness, mine);
    created(&mut harness, other);
    assert!(shown(&harness, 201).mentions_me);
    let expected = [("coucou ", false), ("@alice", true), (" !", false)];
    let expected = expected.map(|(text, lit)| (text.to_owned(), lit));
    assert_eq!(pieces(&harness, 201), expected);
    assert!(!shown(&harness, 202).mentions_me);
    let expected = [("@Jean Pierre", true), (" tu viens ?", false)];
    let expected = expected.map(|(text, lit)| (text.to_owned(), lit));
    assert_eq!(pieces(&harness, 202), expected);
}

/// F281: a marker character typed in a message that also has a span is
/// drawn U+FFFD and designates nobody; the span keeps its nickname; the
/// copy keeps what was typed.
#[test]
fn a_typed_marker_designates_nobody_in_the_thread() {
    let mut harness = opened(Role::Member);
    let body = "a\u{F0000} @bob";
    let typed = ChatMessage {
        content: content(body, vec![span(3, 4, BOB, "bob")]),
        ..message(201, ANNONCES, BOB)
    };
    created(&mut harness, typed);
    let expected = [("a\u{FFFD} ", false), ("@bob", false)];
    assert_eq!(
        pieces(&harness, 201),
        expected.map(|(t, l)| (t.to_owned(), l))
    );
    assert_eq!(shown(&harness, 201).body, body);
}
