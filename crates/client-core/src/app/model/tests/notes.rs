//! F539, F540: the note of a playback, a message without text nor file: its
//! sentence in the thread, its excerpt wherever a message is quoted, and
//! nothing that counts, rings or notifies.

use crate::state::Role;
use disvoice_protocol::{
    ChatMessage, EntryNote, MessageContent, Nickname, PlaybackCount, PlaybackMedia, PlaybackNote,
    PlaybackOutcome, PlaylistId, PlaylistNote, PreviewTitle, QuotedContent, Reply, ServerMessage,
    VideoId,
};

use super::alerts::cues;
use super::message_menu::offered;
use super::pins::{DONE, SERVER, chat, opened, shown, toggle};
use super::replies::created;
use super::search::{items, search};
use super::{ANNONCES, BOB, DISCUSSION, Harness, ME, message, message_id, user};
use crate::app::command::Command;
use crate::app::intent::{DesktopIntent, Intent, LinkPreviewIntent};
use crate::app::view::{
    ExcerptLook, ExcerptPart, MessageAction, ModalView, NoteView, PlayingKind, QuoteView, RichText,
};
use crate::audio::CueKind;
use crate::i18n::LanguageChoice;
use crate::notify::Level;

const TITLE: &str = "Un été à la mer";

/// The same, wherever a message is quoted.
const EXCERPT: &str = "Vidéo : Un été à la mer";
const ADDRESS: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn entry_note() -> EntryNote {
    EntryNote {
        media: PlaybackMedia::Video,
        video_id: VideoId::new("dQw4w9WgXcQ").unwrap(),
        title: PreviewTitle::new(TITLE).unwrap(),
        outcome: PlaybackOutcome::Launched,
    }
}

fn note() -> PlaybackNote {
    PlaybackNote::Entry(entry_note())
}

fn with(note: PlaybackNote, id: u64, place: u64, author: u64) -> ChatMessage {
    ChatMessage {
        content: MessageContent::Playback(note),
        ..message(id, place, author)
    }
}

/// Message `id` of "annonces": the note of what `author` launched.
fn noted(id: u64, author: u64) -> ChatMessage {
    with(note(), id, ANNONCES, author)
}

/// The note of message 201 in the thread.
fn drawn(harness: &Harness) -> NoteView {
    shown(harness, 201).note.expect("note")
}

/// Message `id` of `author`, which replies to bob's note 201.
fn reply(id: u64, author: u64) -> ChatMessage {
    let mut reply = message(id, ANNONCES, author);
    reply.reply = Some(Reply::Available {
        message_id: message_id(201),
        author_id: user(BOB),
        author_nickname: Nickname::new("bob").unwrap(),
        content: QuotedContent::Playback(note()),
    });
    reply
}

fn text(parts: &[ExcerptPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// F539: what, by whom, its title and its link; « Copier le texte » gives
/// them all. Never the voice channel.
#[test]
fn a_note_says_what_was_launched_and_by_whom() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, BOB));
    let expected = NoteView {
        kind: PlayingKind::Video,
        lead: "Vidéo demandée par bob :".to_owned(),
        title: TITLE.to_owned(),
        address: ADDRESS.to_owned(),
        open: Intent::LinkPreview(LinkPreviewIntent::Ask(message_id(201))),
        refusal: None,
        added: None,
        video: None,
    };
    assert_eq!(drawn(&harness), expected);
    let body = shown(&harness, 201).body;
    assert_eq!(body, format!("Vidéo demandée par bob : {TITLE}\n{ADDRESS}"));
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    assert_eq!(drawn(&harness).lead, "Video requested by bob:");
    let mut harness = opened(Role::Member);
    let media = PlaybackMedia::Music;
    let music = PlaybackNote::Entry(EntryNote {
        media,
        ..entry_note()
    });
    created(&mut harness, with(music, 201, ANNONCES, BOB));
    assert_eq!(drawn(&harness).kind, PlayingKind::Music);
    assert_eq!(drawn(&harness).lead, "Musique demandée par bob :");
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    assert_eq!(drawn(&harness).lead, "Music requested by bob:");
}

/// F563: the note of a playlist has its name and its link; without a name, the
/// link stands for it.
#[test]
fn the_note_of_a_playlist_shows_its_name_or_its_link() {
    let address = "https://www.youtube.com/playlist?list=PLqW3eRtY";
    for (name, title) in [(Some(TITLE), TITLE), (None, address)] {
        let mut harness = opened(Role::Member);
        let playlist = PlaybackNote::Playlist(PlaylistNote {
            media: PlaybackMedia::Music,
            playlist_id: PlaylistId::new("PLqW3eRtY").unwrap(),
            title: name.map(|name| PreviewTitle::new(name).unwrap()),
            added: PlaybackCount::new(100).unwrap(),
        });
        created(&mut harness, with(playlist, 201, ANNONCES, BOB));
        let note = drawn(&harness);
        assert_eq!(note.kind, PlayingKind::Music);
        assert_eq!(
            (note.title.as_str(), note.address.as_str()),
            (title, address)
        );
        assert_eq!(note.refusal, None);
        assert_eq!(note.lead, "Playlist de musiques demandée par bob :");
        let added = "100 éléments ajoutés à la file";
        assert_eq!(note.added.as_deref(), Some(added));
        assert!(shown(&harness, 201).body.ends_with(added), "copied too");
        assert_eq!(note.video, None);
        assert!(harness.intent(note.open).is_empty(), "nothing opened");
        match harness.view().modal {
            Some(ModalView::OpenLink(warning)) => assert_eq!(warning.address, address),
            other => panic!("warning expected, got {other:?}"),
        }
    }
}

/// F539: a refused item says why, in both languages.
#[test]
fn a_refused_item_says_why() {
    let reasons = [
        (
            PlaybackOutcome::Blocked,
            "Non lue : YouTube ne permet pas de la lire ici",
            "Not played: YouTube does not allow it to play here",
        ),
        (
            PlaybackOutcome::Live,
            "Non lue : un direct ne peut pas être lancé",
            "Not played: a live stream cannot be launched",
        ),
        (
            PlaybackOutcome::Failed,
            "Non lue : la musique n'a pas pu être récupérée",
            "Not played: the music could not be fetched",
        ),
    ];
    for (outcome, french, english) in reasons {
        let mut harness = opened(Role::Member);
        let refused = PlaybackNote::Entry(EntryNote {
            outcome,
            ..entry_note()
        });
        created(&mut harness, with(refused, 201, ANNONCES, BOB));
        assert_eq!(drawn(&harness).refusal.as_deref(), Some(french));
        assert!(shown(&harness, 201).body.ends_with(french), "copied too");
        harness.intent(Intent::SetLanguage(LanguageChoice::En));
        assert_eq!(drawn(&harness).refusal.as_deref(), Some(english));
    }
}

/// F539, F540: refused after its message came, the item says why in the same
/// message, wherever it is quoted: not marked as edited, neither unread, nor
/// heard, nor notified.
#[test]
fn a_late_refusal_changes_the_message_quietly() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, BOB));
    created(&mut harness, reply(202, ME));
    assert_eq!(drawn(&harness).refusal, None);
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    harness.model.notifications.prefs.default_level = Level::All;
    let badge = |harness: &Harness| harness.model.desktop_shown(&harness.states).badge;
    let before = badge(&harness);
    let blocked = PlaybackNote::Entry(EntryNote {
        outcome: PlaybackOutcome::Blocked,
        ..entry_note()
    });
    for (id, place) in [(201, ANNONCES), (301, DISCUSSION)] {
        let message = with(blocked.clone(), id, place, BOB);
        let commands = harness.message(SERVER, ServerMessage::MessageEdited { message });
        assert!(commands.is_empty(), "{commands:?}");
    }
    assert_eq!(badge(&harness), before);
    let view = shown(&harness, 201);
    assert!(!view.edited);
    let refusal = view.note.expect("note").refusal;
    let french = "Non lue : YouTube ne permet pas de la lire ici";
    assert_eq!(refusal.as_deref(), Some(french));
    assert!(view.body.ends_with(french), "copied too");
    let Some(QuoteView::Available { excerpt, .. }) = shown(&harness, 202).quote else {
        panic!("quote expected");
    };
    assert_eq!(text(&excerpt), EXCERPT);
}

/// F539: the title is a data of YouTube: neither formatted, nor a mention,
/// in the thread as in the excerpts.
#[test]
fn a_title_is_shown_as_it_is() {
    let written = "**gras** ||caché|| @alice @everyone https://exemple.fr";
    let title = PreviewTitle::new(written).unwrap();
    let mut harness = opened(Role::Member);
    let odd = PlaybackNote::Entry(EntryNote {
        title,
        ..entry_note()
    });
    let mut pinned = with(odd, 201, ANNONCES, BOB);
    pinned.pin = disvoice_protocol::PinState::Pinned;
    created(&mut harness, pinned.clone());
    assert_eq!(drawn(&harness).title, written);
    let view = shown(&harness, 201);
    assert_eq!(view.text, RichText::default(), "nothing formatted");
    assert!(!view.mentions_me);
    assert_eq!(view.link_preview, None);
    toggle(&mut harness);
    let pins = ServerMessage::Pins {
        channel_id: super::channel(ANNONCES),
        messages: vec![pinned],
        state: DONE,
    };
    harness.message(SERVER, pins);
    let excerpt = text(&super::pins::items(&harness)[0].excerpt);
    assert_eq!(excerpt, format!("Vidéo : {written}"));
}

/// F387, F539: its title asks before opening its address.
#[test]
fn the_title_asks_before_opening_the_browser() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, BOB));
    let open = drawn(&harness).open;
    assert!(harness.intent(open).is_empty(), "nothing opened");
    match harness.view().modal {
        Some(ModalView::OpenLink(warning)) => assert_eq!(warning.address, ADDRESS),
        other => panic!("warning expected, got {other:?}"),
    }
}

/// F540: neither unread, nor badge of the icon, nor sound, nor notification,
/// live, and live after a reconnection.
#[test]
fn a_note_counts_nowhere() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    harness.model.notifications.prefs.default_level = Level::All;
    let called = |commands: &[Command]| {
        let mut commands = commands.iter();
        commands.any(|command| matches!(command, Command::Cue(_) | Command::Notify(_)))
    };
    let unread = |harness: &Harness| {
        let view = harness.server_view();
        let count = view.groups[1].channels[0].unread.clone();
        (count, harness.view().servers[0].unread.clone())
    };
    let before = unread(&harness);
    let badge = |harness: &Harness| harness.model.desktop_shown(&harness.states).badge;
    let figures = badge(&harness);
    for (id, place) in [(301, ANNONCES), (302, DISCUSSION), (303, DISCUSSION)] {
        if id == 303 {
            let counts = vec![super::home::unread(DISCUSSION, 2, 0, 0)];
            super::home::set_unread(&mut harness, 1, "Un", counts);
        }
        let sent = with(note(), id, place, BOB);
        let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
        assert!(!called(&commands), "{commands:?}");
    }
    assert_eq!(unread(&harness), before);
    assert_eq!(badge(&harness), figures);
    // A true message calls, and counts for one beside the notes.
    let commands = created(&mut harness, message(304, DISCUSSION, BOB));
    assert!(called(&commands), "{commands:?}");
    assert_eq!(unread(&harness).0.as_deref(), Some("3"));
}

/// F540: a reply to a note is heard as any reply.
#[test]
fn a_reply_to_ones_note_notifies() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, ME));
    let mut answer = reply(202, BOB);
    if let Some(Reply::Available { author_id, .. }) = &mut answer.reply {
        *author_id = user(ME);
    }
    harness.intent(Intent::Desktop(DesktopIntent::Foreground(false)));
    let commands = created(&mut harness, answer);
    assert!(shown(&harness, 202).mentions_me);
    assert_eq!(cues(&commands), [CueKind::Mention]);
}

/// F540: deleted as a message of whoever launched it, and by the admins.
#[test]
fn a_note_is_deleted_like_a_message_of_its_requester() {
    let deletable = |role, author| {
        let mut harness = opened(role);
        created(&mut harness, noted(201, author));
        let menu = offered(&mut harness, 201);
        assert!(!menu.contains(&MessageAction::Edit));
        menu.contains(&MessageAction::Delete)
    };
    assert!(deletable(Role::Member, ME), "mine");
    assert!(!deletable(Role::Member, BOB), "bob's");
    assert!(deletable(Role::Admin, BOB), "an admin");
}

#[test]
fn the_quote_of_a_note_shows_its_title() {
    let mut harness = opened(Role::Member);
    created(&mut harness, noted(201, BOB));
    created(&mut harness, reply(202, ME));
    let quote = shown(&harness, 202).quote;
    let Some(QuoteView::Available { excerpt, .. }) = quote else {
        panic!("quote expected: {quote:?}");
    };
    assert_eq!(text(&excerpt), EXCERPT);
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
    assert_eq!(text(&super::pins::items(&harness)[0].excerpt), EXCERPT);
    let mut harness = opened(Role::Member);
    search(&mut harness, "ete");
    let results = ServerMessage::SearchResults {
        messages: vec![noted(161, BOB)],
        state: DONE,
    };
    harness.message(SERVER, results);
    let excerpt = items(&harness)[0].excerpt.clone();
    assert_eq!(text(&excerpt), EXCERPT);
    let lit = excerpt
        .iter()
        .find(|part| part.look == ExcerptLook::Highlight);
    assert_eq!(lit.map(|part| part.text.as_str()), Some("été"));
    // Edited by the server, it still matches: it stays in the results.
    let message = noted(161, BOB);
    harness.message(SERVER, ServerMessage::MessageEdited { message });
    assert_eq!(items(&harness).len(), 1);
}
