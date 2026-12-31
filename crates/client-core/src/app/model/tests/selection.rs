//! Text selected in the thread (F560): words, paragraphs, composed emojis,
//! order of the messages, what is copied and when the selection goes away,
//! on the messages the model publishes.

use std::ops::Range;
use std::sync::Arc;

use crate::state::Role;
use disvoice_protocol::{MessageBody, MessageContent, ServerMessage, Timestamp};

use super::mention_spans::{content, renamed, span};
use super::pins::{SERVER, chat};
use super::replies::created;
use super::{ANNONCES, BOB, Harness, message, message_id};
use crate::app::intent::Intent;
use crate::app::selection::{
    Pointed, Press, PressedOn, Release, ShownThread, TextPlace, ThreadSelection, part_starts,
};
use crate::app::view::MessageView;

/// A family of four, one character of 25 bytes; a flag, one of 8; "é"
/// written with a combining accent.
const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
const FLAG: &str = "\u{1F1EB}\u{1F1F7}";
const ACCENTED: &str = "e\u{301}";

type Messages = Arc<[MessageView]>;

/// Where a press is made, far from the next one.
const DOWN: (f32, f32) = (100.0, 100.0);
const AWAY: (f32, f32) = (300.0, 180.0);

fn thread(bodies: &[&str]) -> (Harness, Messages) {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    for (id, body) in (1..).zip(bodies) {
        created(&mut harness, written(id, body));
    }
    let messages = chat(&harness).messages;
    assert_eq!(messages.len(), bodies.len());
    (harness, messages)
}

fn written(id: u64, body: &str) -> disvoice_protocol::ChatMessage {
    disvoice_protocol::ChatMessage {
        content: MessageContent::text(MessageBody::new(body).unwrap()),
        ..message(id, ANNONCES, BOB)
    }
}

fn edited(harness: &mut Harness, id: u64, body: &str) -> Messages {
    let mut message = written(id, body);
    message.edited_at = Some(Timestamp(1_795_784_800_000));
    harness.message(SERVER, ServerMessage::MessageEdited { message });
    chat(harness).messages
}

fn place(id: u64, offset: usize) -> TextPlace {
    TextPlace {
        message: message_id(id),
        offset,
    }
}

/// The left edge of the character at a place.
fn pointed(at: TextPlace) -> Pointed {
    Pointed {
        message: at.message,
        edge: at.offset,
        character: at.offset,
    }
}

fn press(selection: &mut ThreadSelection, at: TextPlace, clicks: usize, messages: &Messages) {
    let press = Press {
        at: DOWN,
        nearest: pointed(at),
        on: PressedOn::Text,
        clicks,
    };
    selection.press(press, messages);
}

/// Pressed at a place, released at another.
fn dragged(from: TextPlace, to: TextPlace, messages: &Messages) -> ThreadSelection {
    let mut selection = ThreadSelection::default();
    press(&mut selection, from, 1, messages);
    selection.drag(AWAY, pointed(to), true, messages);
    selection.release();
    selection
}

/// The same channel goes from `before` to `after`.
fn follow(selection: &mut ThreadSelection, before: &Messages, after: &Messages) -> bool {
    let shown = |messages: &Messages| ShownThread {
        server: SERVER,
        channel: super::channel(ANNONCES),
        messages: Arc::clone(messages),
    };
    selection.follow(Some(&shown(before)), Some(&shown(after)))
}

/// `clicks` presses in a row at a place.
fn clicked(at: TextPlace, clicks: usize, messages: &Messages) -> Option<String> {
    let mut selection = ThreadSelection::default();
    press(&mut selection, at, clicks, messages);
    assert_eq!(selection.release(), Some(Release::Click));
    selection.copied(messages)
}

fn at(text: &str, part: &str) -> usize {
    text.find(part).unwrap()
}

/// F560: a double click takes the word, a triple click the line as written,
/// in the middle as at the edges; nothing on an empty line.
#[test]
fn a_double_click_takes_a_word_and_a_triple_click_a_paragraph() {
    let text = "Un été, l'arbre\ndeuxième ligne\n\nfin";
    let (_, messages) = thread(&[text]);
    let word = |part| clicked(place(1, at(text, part)), 2, &messages);
    let paragraph = |offset| clicked(place(1, offset), 3, &messages);
    assert_eq!(word("té").as_deref(), Some("été"));
    assert_eq!(word("Un").as_deref(), Some("Un"));
    assert_eq!(word("fin").as_deref(), Some("fin"));
    assert_eq!(paragraph(3).as_deref(), Some("Un été, l'arbre"));
    assert_eq!(
        paragraph(at(text, "ligne")).as_deref(),
        Some("deuxième ligne")
    );
    assert_eq!(paragraph(at(text, "\n\n") + 1), None);
    assert_eq!(paragraph(text.len()).as_deref(), Some("fin"));
    assert_eq!(clicked(place(1, 4), 5, &messages), paragraph(4));
    assert_eq!(clicked(place(1, 4), 1, &messages), None);
}

/// F560: a drag after a double or triple click goes on by words and by
/// paragraphs, both ways, the first one kept.
#[test]
fn a_drag_goes_on_by_words_and_paragraphs() {
    let text = "un deux trois\nquatre cinq";
    let (_, messages) = thread(&[text]);
    let taken = |clicks, from, to| {
        let mut selection = ThreadSelection::default();
        press(&mut selection, place(1, at(text, from)), clicks, &messages);
        selection.drag(AWAY, pointed(place(1, at(text, to) + 1)), true, &messages);
        selection.copied(&messages).unwrap()
    };
    assert_eq!(taken(2, "deux", "trois"), "deux trois");
    assert_eq!(taken(2, "deux", "un"), "un deux");
    assert_eq!(taken(3, "deux", "cinq"), text);
    assert_eq!(taken(3, "cinq", "un"), text);
}

/// F560: composed emojis, combined accents and Chinese are copied exactly,
/// and never cut: a place inside a character is the start of it.
#[test]
fn composed_characters_are_never_cut() {
    let text = format!("a{FAMILY}b{FLAG}{ACCENTED}你好世界 fin");
    let (_, messages) = thread(&[&text]);
    let graphemes: Vec<usize> = {
        use unicode_segmentation::UnicodeSegmentation as _;
        let starts = text.grapheme_indices(true).map(|(at, _)| at);
        starts.chain([text.len()]).collect()
    };
    for from in 0..=text.len() {
        for to in 0..=text.len() {
            let copied = dragged(place(1, from), place(1, to), &messages).copied(&messages);
            let start = |at: usize| *graphemes.iter().rfind(|edge| **edge <= at).unwrap();
            let (from, to) = (start(from.min(to)), start(from.max(to)));
            let expected = (from < to).then(|| text[from..to].to_owned());
            assert_eq!(copied, expected, "{from}..{to}");
        }
    }
    let all = dragged(place(1, 0), place(1, text.len()), &messages);
    assert_eq!(all.copied(&messages), Some(text));
}

/// F560: over several messages, in the order of the thread whichever way the
/// pointer goes: a line for each, without the names, those between whole.
#[test]
fn several_messages_are_copied_in_the_order_of_the_thread() {
    let (_, messages) = thread(&["premier message", "deux\nlignes", "le dernier"]);
    let down = dragged(place(1, 8), place(3, 2), &messages);
    let up = dragged(place(3, 2), place(1, 8), &messages);
    let expected = "message\ndeux\nlignes\nle";
    assert_eq!(down.copied(&messages).as_deref(), Some(expected));
    assert_eq!(up.copied(&messages).as_deref(), Some(expected));
    let ranges = |selection: &ThreadSelection| -> Vec<Option<Range<usize>>> {
        let ids = [1, 2, 3].map(message_id);
        ids.map(|id| selection.range_in(id)).to_vec()
    };
    assert_eq!(
        ranges(&down),
        [Some(8..usize::MAX), Some(0..usize::MAX), Some(0..2)]
    );
    assert_eq!(ranges(&down), ranges(&up));
    // To the start of the next message: nothing of it, no line for it.
    let edge = dragged(place(1, 8), place(2, 0), &messages);
    assert_eq!(edge.copied(&messages).as_deref(), Some("message"));
    assert_eq!(edge.range_in(message_id(2)), None);
}

/// F560: what is copied is the text as drawn, without the marks of the
/// formatting nor those of the lists, a line for each item.
#[test]
fn a_formatted_message_is_copied_as_drawn() {
    let body = "**gras** et `code`\n```\nun  bloc\n```\n> cité\n- puce\n- autre\n1. un";
    let (_, messages) = thread(&[body]);
    let all = dragged(place(1, 0), place(1, usize::MAX), &messages);
    let drawn = "gras et code\nun  bloc\ncité\npuce\nautre\nun";
    assert_eq!(all.copied(&messages).as_deref(), Some(drawn));
    let starts = part_starts(&messages[0].text);
    let parts = ["gras", "un  bloc", "cité", "puce", "autre"].map(|part| at(drawn, part));
    assert_eq!(starts[..5], parts);
    assert_eq!(starts[5], drawn.len() - 2);
}

/// F560: a hidden spoiler is not copied, nor its mask; revealed, it is.
#[test]
fn a_hidden_spoiler_is_not_copied() {
    let (mut harness, messages) = thread(&["avant ||secret|| après", "||tout caché||", "fin"]);
    let all = |messages: &Messages| {
        dragged(place(1, 0), place(3, usize::MAX), messages)
            .copied(messages)
            .unwrap()
    };
    assert_eq!(all(&messages), "avant  après\nfin");
    // A double click on the mask alone: nothing to copy.
    assert_eq!(clicked(place(2, 1), 2, &messages), None);
    harness.intent(Intent::RevealSpoiler(message_id(1), 0));
    let messages = chat(&harness).messages;
    assert_eq!(all(&messages), "avant secret après\nfin");
}

/// F560, F281: a mention is copied with the nickname on screen; once
/// renamed, the message changed.
#[test]
fn a_mention_is_copied_as_shown() {
    let (mut harness, _) = thread(&[]);
    let sent = disvoice_protocol::ChatMessage {
        content: content("salut @bob !", vec![span(6, 4, BOB, "bob")]),
        ..message(1, ANNONCES, BOB)
    };
    created(&mut harness, sent);
    let before = chat(&harness).messages;
    let mut selection = dragged(place(1, 0), place(1, usize::MAX), &before);
    assert_eq!(selection.copied(&before).as_deref(), Some("salut @bob !"));
    harness.message(SERVER, renamed(BOB, "robert"));
    assert!(follow(&mut selection, &before, &chat(&harness).messages));
    assert_eq!(selection, ThreadSelection::default());
}

/// F560: the selection goes away when its first or its last message changes
/// or is deleted, not when one between does, nor when a message arrives.
#[test]
fn the_selection_goes_away_with_its_first_or_last_message() {
    let bodies = ["avant", "premier", "milieu", "dernier"];
    let select = |messages: &Messages| dragged(place(2, 3), place(4, 3), messages);
    for (changed, goes) in [(1, false), (2, true), (3, false), (4, true)] {
        let (mut harness, before) = thread(&bodies);
        let mut selection = select(&before);
        let after = edited(&mut harness, changed, "autre chose");
        assert_eq!(
            follow(&mut selection, &before, &after),
            goes,
            "{changed} edited"
        );
        assert_eq!(selection.copied(&after).is_none(), goes);

        let (mut harness, before) = thread(&bodies);
        let mut selection = select(&before);
        harness.message(
            SERVER,
            ServerMessage::MessageDeleted {
                channel_id: super::channel(ANNONCES),
                message_id: message_id(changed),
            },
        );
        let after = chat(&harness).messages;
        assert_eq!(
            follow(&mut selection, &before, &after),
            goes,
            "{changed} deleted"
        );
    }
    let (mut harness, before) = thread(&bodies);
    let mut selection = select(&before);
    created(&mut harness, written(5, "nouveau"));
    assert!(!follow(&mut selection, &before, &chat(&harness).messages));
    assert!(selection.copied(&before).is_some());
}

/// F560: the menu opened on a selected message is not a change of its text.
#[test]
fn the_menu_of_a_message_keeps_the_selection() {
    let (mut harness, before) = thread(&["un message"]);
    let mut selection = dragged(place(1, 0), place(1, 2), &before);
    let open = crate::app::intent::MessageMenuIntent::Open(message_id(1));
    harness.intent(Intent::MessageMenu(open));
    let after = chat(&harness).messages;
    assert!(after[0].menu_open());
    assert!(!follow(&mut selection, &before, &after));
    assert_eq!(selection.copied(&after).as_deref(), Some("un"));
}

/// F560: a press that hardly moves is a click and selects nothing; beyond, it
/// is a drag, even back where it started.
#[test]
fn a_trembling_hand_still_clicks() {
    let (_, messages) = thread(&["https://exemple.fr"]);
    let mut selection = ThreadSelection::default();
    press(&mut selection, place(1, 3), 1, &messages);
    assert!(!selection.drag((102.0, 101.0), pointed(place(1, 4)), true, &messages));
    assert_eq!(selection.copied(&messages), None);
    assert_eq!(selection.release(), Some(Release::Click));

    press(&mut selection, place(1, 3), 1, &messages);
    assert!(selection.drag((110.0, 100.0), pointed(place(1, 6)), true, &messages));
    assert!(selection.is_dragging());
    assert!(!selection.drag((111.0, 100.0), pointed(place(1, 6)), true, &messages));
    assert!(selection.drag(DOWN, pointed(place(1, 3)), true, &messages));
    assert_eq!(selection.copied(&messages), None);
    assert_eq!(selection.release(), Some(Release::Drag));
    assert_eq!(selection.release(), None);
}

/// F560: a double click takes the word of the character under the pointer,
/// even from its right half, closer to the next word.
#[test]
fn a_double_click_takes_the_character_under_the_pointer() {
    let (_, messages) = thread(&["fin\u{1F389} 你好"]);
    let word = |edge, character| {
        let mut selection = ThreadSelection::default();
        let nearest = Pointed {
            message: message_id(1),
            edge,
            character,
        };
        let press = Press {
            at: DOWN,
            nearest,
            on: PressedOn::Text,
            clicks: 2,
        };
        selection.press(press, &messages);
        selection.copied(&messages)
    };
    assert_eq!(word(3, 2).as_deref(), Some("fin"));
    assert_eq!(word(11, 8).as_deref(), Some("你"));
}

/// F560: a double or triple click on a link opens it once; a click just after
/// a gesture opens it, even counted as the second one by the system.
#[test]
fn a_double_click_acts_once() {
    let (_, messages) = thread(&["https://exemple.fr"]);
    let mut selection = ThreadSelection::default();
    let mut click = |clicks, moved| {
        press(&mut selection, place(1, 3), clicks, &messages);
        if moved {
            selection.drag(AWAY, pointed(place(1, 6)), true, &messages);
        }
        selection.release().unwrap()
    };
    assert_eq!(click(1, false), Release::Click);
    assert_eq!(click(2, false), Release::Repeat);
    assert_eq!(click(3, false), Release::Repeat);
    assert_eq!(click(1, true), Release::Drag);
    assert_eq!(click(2, false), Release::Click);
}

/// F560: a press on what is not a text (image, reaction) selects nothing
/// until the pointer comes to a text, and several in a row take no word.
#[test]
fn a_press_outside_the_texts_waits_for_one() {
    let (_, messages) = thread(&["un message"]);
    let mut selection = ThreadSelection::default();
    let outside = Press {
        at: DOWN,
        nearest: pointed(place(1, 10)),
        on: PressedOn::Away,
        clicks: 2,
    };
    selection.press(outside, &messages);
    assert_eq!(selection.copied(&messages), None);
    assert!(!selection.drag(AWAY, pointed(place(1, 3)), false, &messages));
    assert!(!selection.is_dragging());
    assert!(selection.drag(AWAY, pointed(place(1, 3)), true, &messages));
    assert_eq!(selection.copied(&messages).as_deref(), Some("message"));
}

/// F560: a new press removes the former selection; a message unknown to the
/// thread starts nothing.
#[test]
fn a_new_press_removes_the_selection() {
    let (_, messages) = thread(&["un message"]);
    let mut selection = dragged(place(1, 0), place(1, 2), &messages);
    press(&mut selection, place(1, 5), 1, &messages);
    assert_eq!(selection.copied(&messages), None);
    let mut selection = dragged(place(1, 0), place(1, 2), &messages);
    press(&mut selection, place(9, 0), 1, &messages);
    assert!(!selection.is_held());
    assert_eq!(selection.range_in(message_id(1)), None);
}
