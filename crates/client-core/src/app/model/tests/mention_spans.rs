//! Mentions that follow the identity (F281, F282): the thread, the
//! excerpts (quoted message, pinned, results, home), the copy and the
//! start of an edit all show the displayed text, each span with the
//! current nickname; a rename reaches what is already loaded.

use crate::state::Role;
use disvoice_protocol::{
    ChatMessage, MAX_MESSAGE_CHARS, MentionSet, MentionSpan, MentionedUsers, MessageBody,
    MessageContent, Nickname, ProfileEvent, QuotedContent, Reply, ServerMessage, TextContent,
};

use super::home::busy;
use super::message_menu::menu;
use super::pins::{DONE, SERVER, chat, items as pinned_items, opened, shown, toggle};
use super::replies::created;
use super::search::{items as found_items, search};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, message, message_id, user};
use crate::app::intent::{Field, Intent};
use crate::app::view::{ActionEffect, ExcerptPart, Look, MessageAction, QuoteView, Run};
pub(super) use crate::state::shown::fixtures::{span, spans};

pub(super) fn content(body: &str, list: Vec<MentionSpan>) -> MessageContent {
    TextContent::text(MessageBody::new(body).unwrap())
        .with_mention_spans(spans(list))
        .unwrap()
        .into()
}

pub(super) fn mentioning(ids: &[u64]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.iter().map(|id| user(*id)).collect()).unwrap(),
    }
}

/// Message `id` of `author` in "annonces": "salut @bob et @alice !",
/// read when bob was "bob"; only alice (me) is mentioned.
fn greeting(id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        content: content(
            "salut @bob et @alice !",
            vec![span(6, 4, BOB, "bob"), span(14, 6, ME, "alice")],
        ),
        mentions: mentioning(&[ME]),
        ..message(id, ANNONCES, author)
    }
}

pub(super) fn renamed(who: u64, name: &str) -> ServerMessage {
    ServerMessage::Profile(ProfileEvent::NicknameChanged {
        user_id: user(who),
        nickname: Nickname::new(name).unwrap(),
    })
}

/// Pieces of a message of the thread: text, and highlighted or not.
pub(super) fn pieces(harness: &Harness, id: u64) -> Vec<(String, bool)> {
    shown(harness, id)
        .text
        .runs()
        .map(|run: &Run| {
            let highlighted = matches!(
                run.look,
                Look::Member {
                    mentioned: true,
                    ..
                } | Look::Everyone(_)
            );
            (run.text.clone(), highlighted)
        })
        .collect()
}

pub(super) fn joined(parts: &[ExcerptPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// F281: the thread shows the current nickname at each span, highlights
/// the mentioned one only; a rename changes it without reloading, still
/// highlighted; the text "as displayed" follows.
#[test]
fn the_thread_follows_a_rename_and_keeps_the_highlight() {
    let mut harness = opened(Role::Member);
    created(&mut harness, greeting(201, BOB));
    let pieces_before = pieces(&harness, 201);
    assert_eq!(
        pieces_before,
        [
            ("salut ".to_owned(), false),
            ("@bob".to_owned(), false),
            (" et ".to_owned(), false),
            ("@alice".to_owned(), true),
            (" !".to_owned(), false),
        ]
    );
    harness.message(SERVER, renamed(BOB, "Robert"));
    harness.message(SERVER, renamed(ME, "Al"));
    assert_eq!(
        pieces(&harness, 201),
        [
            ("salut ".to_owned(), false),
            ("@Robert".to_owned(), false),
            (" et ".to_owned(), false),
            ("@Al".to_owned(), true),
            (" !".to_owned(), false),
        ]
    );
    assert_eq!(shown(&harness, 201).body, "salut @Robert et @Al !");
    // Read before the rename, received after it: the nickname held wins.
    created(&mut harness, greeting(202, BOB));
    assert_eq!(shown(&harness, 202).body, "salut @Robert et @Al !");
}

/// F114, F282: `@all` is still found in the text; an `@nickname`
/// without span is shown as written, not highlighted.
#[test]
fn everyone_is_found_and_a_bare_nickname_stays_as_written() {
    let mut harness = opened(Role::Member);
    let everyone = ChatMessage {
        content: content("@tous et @bob", Vec::new()),
        mentions: MentionSet::Everyone,
        ..message(201, ANNONCES, BOB)
    };
    created(&mut harness, everyone);
    assert_eq!(
        pieces(&harness, 201),
        [("@tous".to_owned(), true), (" et @bob".to_owned(), false)]
    );
}

/// F281: "Copy text" copies the displayed text.
#[test]
fn the_copy_is_the_displayed_text() {
    let mut harness = opened(Role::Member);
    created(&mut harness, greeting(201, BOB));
    harness.message(SERVER, renamed(BOB, "Robert"));
    let copy = menu(&mut harness, 201)
        .into_iter()
        .find(|entry| entry.action == MessageAction::CopyText)
        .map(|entry| entry.effect);
    assert_eq!(
        copy,
        Some(ActionEffect::Copy("salut @Robert et @alice !".into()))
    );
}

/// F281, N7: an edit starts from the displayed text.
#[test]
fn an_edit_starts_from_the_displayed_text() {
    let mut harness = opened(Role::Member);
    created(&mut harness, greeting(201, ME));
    harness.message(SERVER, renamed(BOB, "Robert"));
    harness.intent(Intent::StartEdit(message_id(201)));
    assert_eq!(
        chat(&harness).composer.draft.text,
        "salut @Robert et @alice !"
    );
}

/// F30, F281: a displayed text over 2 000 characters (nickname grown
/// longer) gives the ordinary limit when the edit starts.
#[test]
fn a_displayed_text_over_the_limit_is_refused_like_any_other() {
    let mut harness = opened(Role::Member);
    let body = format!("{} @bob", "x".repeat(MAX_MESSAGE_CHARS - 5));
    let start = u64::try_from(MAX_MESSAGE_CHARS - 4).unwrap();
    let long = ChatMessage {
        content: content(&body, vec![span(start, 4, BOB, "bob")]),
        ..message(201, ANNONCES, ME)
    };
    created(&mut harness, long);
    harness.message(SERVER, renamed(BOB, "Robert-le-Magnifique"));
    harness.intent(Intent::StartEdit(message_id(201)));
    let composer = chat(&harness).composer;
    assert!(composer.draft.text.ends_with(" @Robert-le-Magnifique"));
    assert!(composer.over_limit);
    assert!(harness.intent(Intent::SendDraft).is_empty());
    // Shortened by its author, it leaves.
    harness.intent(Intent::Edit(Field::Composer, "court @Robert".into()));
    assert!(!harness.intent(Intent::SendDraft).is_empty());
}

/// F212, F281: the quoted message line shows the displayed text and
/// follows a rename.
#[test]
fn the_quoted_excerpt_follows_a_rename() {
    let mut harness = opened(Role::Member);
    let quoted = QuotedContent::of(&content("vu @bob ?", vec![span(3, 4, BOB, "bob")]));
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
    let excerpt = |harness: &Harness| match shown(harness, 201).quote {
        Some(QuoteView::Available { excerpt, .. }) => joined(&excerpt),
        other => panic!("{other:?}"),
    };
    assert_eq!(excerpt(&harness), "vu @bob ?");
    harness.message(SERVER, renamed(BOB, "Robert"));
    assert_eq!(excerpt(&harness), "vu @Robert ?");
}

/// F218, F222, F281: the pinned list and the search results show the
/// displayed text and follow a rename.
#[test]
fn pinned_and_found_excerpts_follow_a_rename() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let pinned = ChatMessage {
        pin: disvoice_protocol::PinState::Pinned,
        ..greeting(160, BOB)
    };
    harness.message(
        SERVER,
        ServerMessage::Pins {
            channel_id: super::channel(ANNONCES),
            messages: vec![pinned],
            state: DONE,
        },
    );
    let pinned_text = |harness: &Harness| joined(&pinned_items(harness)[0].excerpt);
    assert_eq!(pinned_text(&harness), "salut @bob et @alice !");
    harness.message(SERVER, renamed(BOB, "Robert"));
    assert_eq!(pinned_text(&harness), "salut @Robert et @alice !");

    search(&mut harness, "salut");
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![greeting(160, BOB)],
            state: DONE,
        },
    );
    let found_text = |harness: &Harness| joined(&found_items(harness)[0].excerpt);
    assert_eq!(found_text(&harness), "salut @Robert et @alice !");
    harness.message(SERVER, renamed(BOB, "Bobby"));
    assert_eq!(found_text(&harness), "salut @Bobby et @alice !");
}

/// F170, F281: the mention shown on the home is the displayed text.
#[test]
fn the_home_excerpt_is_the_displayed_text() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mention = ChatMessage {
        channel_id: super::channel(DISCUSSION),
        ..greeting(50, BOB)
    };
    harness.message(SERVER, ServerMessage::MessageCreated { message: mention });
    harness.message(SERVER, renamed(ME, "Al"));
    harness.intent(Intent::OpenHome);
    let entry = busy(&harness).mentions.remove(0);
    let text = entry.message.map(|message| joined(&message.text));
    assert_eq!(text.as_deref(), Some("salut @bob et @Al !"));
}
