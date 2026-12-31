//! Picker on a message already at 5 emojis (F209), focus of its
//! search (F203), Enter in the search, Tab in the completion, and
//! `:name` completion next to mentions (F204, F113), click beside the
//! picker (F203), reaction that is neither unread nor mention (F207).

use crate::state::Role;
use disvoice_protocol::{ClientMessage, OwnReaction, ReactionChange, ReactionCount, ServerMessage};

use super::reactions::{
    LIMIT, POST, SERVER, chat, emoji, four, harness, picker_content, react, reaction, requests,
};
use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, message_id, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Field, Intent, ReactIntent};
use crate::app::view::PickerContent;

fn five() -> Vec<disvoice_protocol::MessageReaction> {
    let mut list = four();
    list.push(reaction("🔥", 1, OwnReaction::None));
    list
}

fn labels(harness: &Harness) -> Vec<String> {
    let suggestions = chat(harness).composer.suggestions;
    suggestions.into_iter().map(|item| item.label).collect()
}

/// F209: opened on a message that already has 5 emojis, the picker announces
/// the limit, its tabs are inactive; a new emoji does not go out (the
/// picker stays), one of the 5 does.
#[test]
fn a_picker_opened_at_five_refuses_only_a_new_emoji() {
    let mut harness = harness(Role::Member, five());
    react(
        &mut harness,
        ReactIntent::OpenForMessage(super::message_id(POST)),
    );
    assert_eq!(
        picker_content(&harness),
        Some(PickerContent::Limit(LIMIT.into()))
    );
    let picker = chat(&harness).picker.expect("ouvert");
    assert!(picker.tabs.iter().all(|tab| tab.intent.is_none()));
    assert!(requests(&react(&mut harness, ReactIntent::Pick(emoji("🐶")))).is_empty());
    assert!(chat(&harness).picker.is_some(), "reste ouvert");
    let picked = react(&mut harness, ReactIntent::Pick(emoji("🔥")));
    let expected = ClientMessage::AddReaction {
        message_id: super::message_id(POST),
        emoji: emoji("🔥"),
    };
    assert_eq!(requests(&picked), [(expected, Purpose::React)]);
}

/// F203: Enter in the search chooses the first result.
#[test]
fn enter_in_the_search_picks_the_first_result() {
    let mut harness = harness(Role::Member, Vec::new());
    react(&mut harness, ReactIntent::OpenForDraft);
    harness.intent(Intent::Edit(Field::EmojiSearch, "broken heart".into()));
    harness.intent(Intent::Submit(Field::EmojiSearch));
    assert_eq!(chat(&harness).composer.draft.text, "💔");
    assert!(chat(&harness).picker.is_none());
}

/// C1: each opening gives the focus back to the search, even when the
/// picker reopens right after closing (click on another "React").
#[test]
fn each_opening_gives_the_focus_back_to_the_search() {
    let mut harness = harness(Role::Member, Vec::new());
    react(&mut harness, ReactIntent::OpenForDraft);
    let first = harness.view();
    assert_eq!(first.focus, Some(Field::EmojiSearch));
    react(&mut harness, ReactIntent::ClosePicker);
    react(
        &mut harness,
        ReactIntent::OpenForMessage(super::message_id(POST)),
    );
    let second = harness.view();
    assert_eq!(second.focus, Some(Field::EmojiSearch));
    assert_ne!(first.focus_revision, second.focus_revision);
}

/// F204: Tab validates the chosen emoji, without sending.
#[test]
fn tab_completes_an_emoji() {
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::Edit(Field::Composer, "ok :thumbsu".into()));
    let commands = harness.intent(Intent::FocusNext(Field::Composer));
    assert!(requests(&commands).is_empty());
    assert_eq!(chat(&harness).composer.draft.text, "ok 👍");
}

/// F204, F113: a `:name` already written does not prevent the nickname list,
/// nor a mention the emoji one.
#[test]
fn names_and_mentions_live_side_by_side() {
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::Edit(Field::Composer, ":smile: @b".into()));
    assert_eq!(labels(&harness), ["@bob"]);
    harness.intent(Intent::Edit(Field::Composer, "@bob :thumbsu".into()));
    assert_eq!(labels(&harness), ["👍 :thumbsup:"]);
}

/// F203: a click beside the picker (the interface sends `ClosePicker`)
/// closes it, whether it was opened to write or to react.
#[test]
fn a_click_outside_closes_the_picker() {
    let mut harness = harness(Role::Member, Vec::new());
    react(&mut harness, ReactIntent::OpenForDraft);
    assert!(chat(&harness).picker.is_some());
    react(&mut harness, ReactIntent::ClosePicker);
    assert!(chat(&harness).picker.is_none());
    react(
        &mut harness,
        ReactIntent::OpenForMessage(super::message_id(POST)),
    );
    assert!(chat(&harness).picker.is_some());
    react(&mut harness, ReactIntent::ClosePicker);
    assert!(chat(&harness).picker.is_none());
}

/// F207: a reaction to my message, in a channel I am not reading,
/// is neither an unread nor a mention: neither counter, nor mention
/// pill, nor sound.
#[test]
fn a_reaction_is_neither_unread_nor_a_mention() {
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = harness.message(
        SERVER,
        ServerMessage::ReactionChanged {
            channel_id: channel(ANNONCES),
            message_id: message_id(POST + 1),
            emoji: emoji("👍"),
            user_id: user(BOB),
            change: ReactionChange::Added,
            count: ReactionCount(1),
        },
    );
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::Cue(_))),
        "{commands:?}"
    );
    let annonces = harness
        .server_view()
        .groups
        .iter()
        .flat_map(|group| &group.channels)
        .find(|item| item.id == channel(ANNONCES))
        .cloned()
        .expect("annonces in the panel");
    assert_eq!((annonces.unread, annonces.mentions), (None, None));
}
