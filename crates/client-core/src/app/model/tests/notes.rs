//! F539: the note of a playback, a message without text nor file. Until its
//! sentence is written (T214), its title stands for it wherever a message is
//! shown.

use disvoice_protocol::{
    ChatMessage, MessageContent, Nickname, PlaybackMedia, PlaybackNote, PlaybackOutcome,
    PreviewTitle, QuotedContent, Reply, Role, ServerMessage, VideoId,
};

use super::pins::{DONE, SERVER, chat, opened, shown, toggle};
use super::replies::created;
use super::search::{items, search};
use super::{ANNONCES, BOB, ME, message, message_id, user};
use crate::app::intent::Intent;
use crate::app::view::{ExcerptPart, MessageAction, QuoteView};

const TITLE: &str = "Un été à la mer";

fn note() -> PlaybackNote {
    PlaybackNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new(TITLE).unwrap(),
        outcome: PlaybackOutcome::Played,
    }
}

/// Message `id` of "annonces": the note of what `author` launched.
fn noted(id: u64, author: u64) -> ChatMessage {
    ChatMessage {
        content: MessageContent::Playback(note()),
        ..message(id, ANNONCES, author)
    }
}

fn text(parts: &[ExcerptPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

#[test]
fn a_note_and_its_quote_show_the_title() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, BOB));
    assert_eq!(shown(&harness, 201).body, TITLE);
    let mut reply = message(202, ANNONCES, ME);
    reply.reply = Some(Reply::Available {
        message_id: message_id(201),
        author_id: user(BOB),
        author_nickname: Nickname::new("bob").unwrap(),
        content: QuotedContent::Playback(note()),
    });
    created(&mut harness, reply);
    let quote = shown(&harness, 202).quote;
    let Some(QuoteView::Available { excerpt, .. }) = quote else {
        panic!("quote expected: {quote:?}");
    };
    assert_eq!(text(&excerpt), TITLE);
}

/// F540: a note is not edited, even by the person who launched it.
#[test]
fn one_does_not_edit_ones_note() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, ME));
    created(&mut harness, message(202, ANNONCES, ME));
    let offered = |id| {
        let bar = shown(&harness, id).bar;
        bar.iter().any(|view| view.action == MessageAction::Edit)
    };
    assert!(!offered(201), "a note");
    assert!(offered(202), "a text");
    let commands = harness.intent(Intent::StartEdit(message_id(201)));
    assert!(commands.is_empty(), "{commands:?}");
    let composer = chat(&harness).composer;
    assert!(!composer.editing);
    assert_eq!(composer.draft.text, "");
}

/// F540: a note is pinned and found like any other message.
#[test]
fn a_pinned_note_and_a_found_note_show_the_title() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let mut pinned = noted(160, BOB);
    pinned.pin = disvoice_protocol::PinState::Pinned;
    let pins = ServerMessage::Pins {
        channel_id: super::channel(ANNONCES),
        messages: vec![pinned],
        state: DONE,
    };
    harness.message(SERVER, pins);
    assert_eq!(text(&super::pins::items(&harness)[0].excerpt), TITLE);
    let mut harness = opened(Role::Member);
    search(&mut harness, "ete");
    let results = ServerMessage::SearchResults {
        messages: vec![noted(161, BOB)],
        state: DONE,
    };
    harness.message(SERVER, results);
    assert_eq!(text(&items(&harness)[0].excerpt), TITLE);
    // Edited by the server, it still matches: it stays in the results.
    let message = noted(161, BOB);
    harness.message(SERVER, ServerMessage::MessageEdited { message });
    assert_eq!(items(&harness).len(), 1);
}
