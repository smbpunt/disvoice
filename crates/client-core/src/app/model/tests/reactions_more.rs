//! Sélecteur sur un message déjà à 5 emojis (F209), focus de sa
//! recherche (F203), Entrée dans la recherche, Tab dans la complétion, et
//! complétion `:nom` à côté des mentions (F204, F113), clic à côté du
//! sélecteur (F203), réaction qui n'est ni non-lu ni mention (F207).

use disvoice_protocol::{
    ClientMessage, OwnReaction, ReactionChange, ReactionCount, Role, ServerMessage,
};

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

/// F209 : ouvert sur un message qui a déjà 5 emojis, le sélecteur annonce
/// la limite, ses onglets sont inactifs ; un nouvel emoji ne part pas (le
/// sélecteur reste), un des 5 part.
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

/// F203 : Entrée dans la recherche choisit le premier résultat.
#[test]
fn enter_in_the_search_picks_the_first_result() {
    let mut harness = harness(Role::Member, Vec::new());
    react(&mut harness, ReactIntent::OpenForDraft);
    harness.intent(Intent::Edit(Field::EmojiSearch, "broken heart".into()));
    harness.intent(Intent::Submit(Field::EmojiSearch));
    assert_eq!(chat(&harness).composer.draft.text, "💔");
    assert!(chat(&harness).picker.is_none());
}

/// C1 : chaque ouverture redonne le focus à la recherche, même quand le
/// sélecteur se rouvre aussitôt fermé (clic sur un autre « Réagir »).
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

/// F204 : Tab valide l'emoji choisi, sans envoyer.
#[test]
fn tab_completes_an_emoji() {
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::Edit(Field::Composer, "ok :thumbsu".into()));
    let commands = harness.intent(Intent::FocusNext(Field::Composer));
    assert!(requests(&commands).is_empty());
    assert_eq!(chat(&harness).composer.draft.text, "ok 👍");
}

/// F204, F113 : un `:nom` déjà écrit n'empêche pas la liste des pseudos,
/// ni une mention celle des emojis.
#[test]
fn names_and_mentions_live_side_by_side() {
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::Edit(Field::Composer, ":smile: @b".into()));
    assert_eq!(labels(&harness), ["@bob"]);
    harness.intent(Intent::Edit(Field::Composer, "@bob :thumbsu".into()));
    assert_eq!(labels(&harness), ["👍 :thumbsup:"]);
}

/// F203 : un clic à côté du sélecteur (l'interface envoie `ClosePicker`)
/// le ferme, qu'il ait été ouvert pour écrire ou pour réagir.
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

/// F207 : une réaction à mon message, dans un canal que je ne lis pas,
/// n'est ni un non-lu ni une mention : ni compteur, ni pastille de
/// mention, ni son.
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
        .expect("annonces dans le panneau");
    assert_eq!((annonces.unread, annonces.mentions), (None, None));
}
