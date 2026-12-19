use disvoice_protocol::{ChannelId, Emoji, MessageId};

use super::*;
use crate::servers::ServerId;

fn server() -> ServerId {
    ServerId(1)
}

fn key(message: u64, emoji: &str) -> TipKey {
    TipKey::new(
        server(),
        MessageId::new(message).unwrap(),
        Emoji::new(emoji).unwrap(),
    )
}

fn reactors(names: &[&str], total: u32) -> Reactors {
    let people = (1..)
        .zip(names)
        .map(|(id, name)| disvoice_protocol::Reactor {
            user_id: disvoice_protocol::UserId::new(id).unwrap(),
            nickname: disvoice_protocol::Nickname::new(*name).unwrap(),
        });
    Reactors {
        people: people.collect(),
        total,
    }
}

use HoverSpot::{Chip, Tip as OnTip};
use PointerMove::{Entered, Left};

fn answer(ui: &ReactUi, key: TipKey) -> Option<Answer> {
    ui.open_tip(key).map(|tip| tip.answer.clone())
}

/// F208: the tooltip asks who reacted on opening only;
/// hovering it again asks for nothing as long as nothing changes.
#[test]
fn the_tip_asks_once_and_keeps_the_answer() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    assert!(ui.pointer(thumbs, Chip, Entered));
    assert_eq!(answer(&ui, thumbs), Some(Answer::Asked { again: false }));
    assert!(!ui.reactors_arrived(thumbs, reactors(&["alice"], 1)));
    ui.pointer(thumbs, Chip, Left);
    assert!(ui.open_tip(thumbs).is_none());
    assert!(!ui.pointer(thumbs, Chip, Entered), "response kept");
    assert_eq!(
        answer(&ui, thumbs),
        Some(Answer::Known(reactors(&["alice"], 1)))
    );
}

/// B1: GPUI announces entry into the tooltip before exit from the
/// pill; in both orders, the tooltip stays open, then
/// closes when the cursor leaves the tooltip.
#[test]
fn moving_from_the_chip_to_the_tip_keeps_it_open_in_both_orders() {
    for tip_first in [true, false] {
        let mut ui = ReactUi::default();
        let thumbs = key(10, "👍");
        ui.pointer(thumbs, Chip, Entered);
        if tip_first {
            ui.pointer(thumbs, OnTip, Entered);
            ui.pointer(thumbs, Chip, Left);
        } else {
            ui.pointer(thumbs, Chip, Left);
            ui.pointer(thumbs, OnTip, Entered);
        }
        assert!(ui.open_tip(thumbs).is_some(), "ordre {tip_first}");
        ui.pointer(thumbs, OnTip, Left);
        assert!(ui.open_tip(thumbs).is_none());
    }
}

/// One request at a time: a hover during the request adds none.
#[test]
fn only_one_request_is_in_flight() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    assert!(ui.pointer(thumbs, Chip, Entered));
    ui.pointer(thumbs, Chip, Left);
    assert!(!ui.pointer(thumbs, Chip, Entered));
    // A reaction changes during the request: we ask again on arrival.
    assert!(!ui.reactions_changed(thumbs, false));
    assert!(ui.reactors_arrived(thumbs, reactors(&["alice"], 1)));
    assert!(!ui.reactors_arrived(thumbs, reactors(&["alice", "bob"], 2)));
    assert_eq!(
        answer(&ui, thumbs),
        Some(Answer::Known(reactors(&["alice", "bob"], 2)))
    );
}

/// Failure: the tooltip says so; a new hover asks again.
#[test]
fn a_failure_is_shown_and_a_new_hover_retries() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    ui.pointer(thumbs, Chip, Entered);
    ui.reactors_failed(thumbs);
    assert_eq!(answer(&ui, thumbs), Some(Answer::Failed));
    // Going from the pill to the tooltip does not reopen it: no
    // new request; leaving it then coming back asks again.
    assert!(!ui.pointer(thumbs, OnTip, Entered));
    ui.pointer(thumbs, Chip, Left);
    ui.pointer(thumbs, OnTip, Left);
    assert!(ui.pointer(thumbs, Chip, Entered), "nouveau survol");
    assert_eq!(answer(&ui, thumbs), Some(Answer::Asked { again: false }));
}

/// Late response for another emoji, or for a replaced
/// tooltip: ignored. Exit from another pill: nothing.
#[test]
fn a_late_answer_for_another_chip_is_ignored() {
    let mut ui = ReactUi::default();
    let (thumbs, party) = (key(10, "👍"), key(10, "🎉"));
    ui.pointer(thumbs, Chip, Entered);
    ui.pointer(party, Chip, Entered);
    ui.reactors_arrived(thumbs, reactors(&["alice"], 1));
    assert_eq!(answer(&ui, party), Some(Answer::Asked { again: false }));
    ui.pointer(thumbs, Chip, Left);
    ui.pointer(thumbs, OnTip, Entered);
    assert!(ui.open_tip(party).is_some());
    assert!(ui.open_tip(thumbs).is_none());
}

/// A reaction changes: the open tooltip asks again; closed, or its
/// pill gone, it is forgotten.
#[test]
fn a_change_refreshes_the_open_tip_and_forgets_a_closed_one() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    ui.pointer(thumbs, Chip, Entered);
    ui.reactors_arrived(thumbs, reactors(&["alice"], 1));
    assert!(!ui.reactions_changed(key(11, "👍"), false));
    assert!(ui.reactions_changed(thumbs, false));
    assert_eq!(answer(&ui, thumbs), Some(Answer::Asked { again: false }));
    assert!(!ui.reactions_changed(thumbs, true));
    assert!(ui.tip.is_none());
    ui.pointer(thumbs, Chip, Entered);
    ui.pointer(thumbs, Chip, Left);
    assert!(!ui.reactions_changed(thumbs, false));
    assert!(ui.tip.is_none());
}

/// Message deleted: its tooltip and the picker open for it
/// close, not those of another message.
#[test]
fn a_deleted_message_closes_its_tip_and_picker() {
    let mut revisions = Revisions::default();
    let place = (server(), ChannelId::new(1).unwrap());
    let ten = MessageId::new(10).unwrap();
    let mut ui = ReactUi::default();
    ui.pointer(key(10, "👍"), Chip, Entered);
    ui.picker = Some(Picker::new(
        place,
        PickerTarget::Message(ten),
        &mut revisions,
    ));
    ui.message_gone(server(), MessageId::new(11).unwrap());
    assert!(ui.tip.is_some() && ui.picker.is_some());
    ui.message_gone(server(), ten);
    assert!(ui.tip.is_none() && ui.picker.is_none());
    ui.picker = Some(Picker::new(place, PickerTarget::Draft, &mut revisions));
    ui.message_gone(server(), ten);
    assert!(ui.close_picker());
    assert!(!ui.close_picker());
}

/// C2: a disconnection or a refreshed view forgets the tooltip and the
/// picker of that server only.
#[test]
fn a_server_going_away_forgets_its_tip_and_picker() {
    let mut revisions = Revisions::default();
    let mut ui = ReactUi::default();
    ui.pointer(key(10, "👍"), Chip, Entered);
    let place = (server(), ChannelId::new(1).unwrap());
    ui.picker = Some(Picker::new(place, PickerTarget::Draft, &mut revisions));
    ui.forget_server(ServerId(2));
    assert!(ui.tip.is_some() && ui.picker.is_some());
    ui.forget_server(server());
    assert!(ui.tip.is_none() && ui.picker.is_none());
}

/// Each opening of the picker has its number (search focus).
#[test]
fn each_opening_has_its_number() {
    let mut revisions = Revisions::default();
    let place = (server(), ChannelId::new(1).unwrap());
    let first = Picker::new(place, PickerTarget::Draft, &mut revisions);
    let second = Picker::new(place, PickerTarget::Draft, &mut revisions);
    assert_ne!(first.opened(), second.opened());
}

/// F203, memory (T56): one category at a time, or the bounded results
/// of the search; choosing a tab clears the search.
#[test]
fn the_picker_shows_one_category_or_bounded_results() {
    let mut revisions = Revisions::default();
    let place = (server(), ChannelId::new(1).unwrap());
    let mut picker = Picker::new(place, PickerTarget::Draft, &mut revisions);
    assert_eq!(picker.category(), EmojiCategory::Smileys);
    let smileys = picker.shown();
    assert!(smileys.iter().any(|entry| entry.emoji.as_str() == "😄"));
    assert!(!smileys.iter().any(|entry| entry.emoji.as_str() == "🐶"));
    picker.searched("dog".to_owned());
    assert!(picker.searching());
    let found = picker.shown();
    assert!(found.iter().any(|entry| entry.emoji.as_str() == "🐶"));
    assert!(found.len() <= MAX_FOUND);
    picker.searched("a".to_owned());
    assert_eq!(picker.shown().len(), MAX_FOUND);
    picker.searched("broken heart".to_owned());
    assert_eq!(picker.shown()[0].emoji.as_str(), "💔", "espace = `_`");
    let before = picker.search().revision();
    picker.show(EmojiCategory::Animals, &mut revisions);
    assert!(!picker.searching());
    assert!(
        picker.search().revision() > before,
        "the field is rewritten"
    );
    assert!(
        picker
            .shown()
            .iter()
            .any(|entry| entry.emoji.as_str() == "🐶")
    );
}
