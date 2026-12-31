//! Excerpts of a message without text (T83): the quoted line of a reply,
//! a pin, a search result and "Talking about you" name its first file, as
//! it is; such a message offers no "Copy text". A search result found by
//! a file name shows that name (F245).

use crate::state::Role;
use disvoice_protocol::{
    FileName, ImageFormat, MentionSet, MentionedUsers, QuotedText, Reply, ServerMessage,
};

use super::pictures::{image, plain, shown, thread, with_files};
use super::pins::{DONE, SERVER, opened, toggle};
use super::{ANNONCES, BOB, ME, message, message_id, user};
use crate::app::intent::{Intent, MessageMenuIntent};
use crate::app::view::{ActionEffect, ExcerptPart, MessageAction, QuoteView};

/// Message 160 from bob in "annonces", a photo and no text.
fn photo_only() -> disvoice_protocol::ChatMessage {
    with_files(160, None, vec![image(1, (800, 600), ImageFormat::Png)])
}

fn text(parts: &[ExcerptPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// T83: the quoted line of a reply to a message without text names its
/// first file; such a message offers no "Copy text".
#[test]
fn a_message_without_text_is_quoted_by_its_first_file() {
    let mut harness = thread();
    let mut reply = message(202, ANNONCES, ME);
    let name = FileName::new("photo1.png").unwrap_or_else(|error| panic!("{error}"));
    reply.reply = Some(Reply::Available {
        message_id: message_id(201),
        author_id: user(BOB),
        author_nickname: disvoice_protocol::Nickname::new("bob")
            .unwrap_or_else(|error| panic!("{error}")),
        content: QuotedText::new(None, Some(name))
            .unwrap_or_else(|error| panic!("{error}"))
            .into(),
    });
    harness.message(SERVER, ServerMessage::MessageCreated { message: reply });
    let quote = shown(&harness, 202).quote;
    let Some(QuoteView::Available { excerpt, .. }) = quote else {
        panic!("quote expected: {quote:?}");
    };
    assert_eq!(text(&excerpt), "photo1.png");
    harness.intent(Intent::MessageMenu(MessageMenuIntent::Open(message_id(
        201,
    ))));
    let menu = shown(&harness, 201).menu.unwrap_or_default();
    assert!(
        menu.iter()
            .all(|action| action.action != MessageAction::CopyText
                && !matches!(action.effect, ActionEffect::Copy(_)))
    );
}

/// A pinned message without text: its pin names its first file.
#[test]
fn a_pin_without_text_names_its_first_file() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let mut pinned = photo_only();
    pinned.pin = disvoice_protocol::PinState::Pinned;
    harness.message(
        SERVER,
        ServerMessage::Pins {
            channel_id: super::channel(ANNONCES),
            messages: vec![pinned],
            state: DONE,
        },
    );
    assert_eq!(text(&super::pins::items(&harness)[0].excerpt), "photo1.png");
}

/// A search result without text names its first file.
#[test]
fn a_result_without_text_names_its_first_file() {
    let mut harness = opened(Role::Member);
    super::search::search(&mut harness, "photo");
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![photo_only()],
            state: DONE,
        },
    );
    let found = super::search::items(&harness);
    assert_eq!(text(&found[0].excerpt), "photo1.png");
}

/// F245: a result found by a file name shows that name, after its text,
/// or alone for a message without text, even when it is not the first.
#[test]
fn a_result_found_by_a_file_name_shows_that_name() {
    let mut harness = opened(Role::Member);
    super::search::search(&mut harness, "capture");
    let mut capture = plain(2);
    capture.name = FileName::new("capture-écran.png").unwrap_or_else(|error| panic!("{error}"));
    let with_text = with_files(
        161,
        Some("voici les journaux"),
        vec![plain(1), capture.clone()],
    );
    let files_only = with_files(162, None, vec![plain(1), capture]);
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![with_text, files_only],
            state: DONE,
        },
    );
    let mut found: Vec<String> = super::search::items(&harness)
        .iter()
        .map(|item| text(&item.excerpt))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "capture-écran.png",
            "voici les journaux · capture-écran.png"
        ]
    );
}

/// A result found by its text alone names no file.
#[test]
fn a_result_found_by_its_text_names_no_file() {
    let mut harness = opened(Role::Member);
    super::search::search(&mut harness, "journaux");
    let found_by_text = with_files(161, Some("voici les journaux"), vec![plain(1)]);
    harness.message(
        SERVER,
        ServerMessage::SearchResults {
            messages: vec![found_by_text],
            state: DONE,
        },
    );
    assert_eq!(
        text(&super::search::items(&harness)[0].excerpt),
        "voici les journaux"
    );
}

/// A mention without text, in "Talking about you", names its first file.
#[test]
fn a_mention_without_text_names_its_first_file() {
    let mut harness = super::Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    let photo = vec![image(1, (800, 600), ImageFormat::Png)];
    let mut mention = with_files(50, None, photo);
    mention.channel_id = super::channel(super::DISCUSSION);
    mention.mentions = MentionSet::Users {
        users: MentionedUsers::new(vec![user(ME)]).unwrap_or_else(|error| panic!("{error}")),
    };
    let created = ServerMessage::MessageCreated { message: mention };
    harness.message(crate::servers::ServerId(2), created);
    harness.intent(Intent::OpenHome);
    let entry = super::home::busy(&harness).mentions.remove(0);
    let shown = entry.message.unwrap_or_else(|| panic!("its message"));
    assert_eq!(text(&shown.text), "photo1.png");
}
