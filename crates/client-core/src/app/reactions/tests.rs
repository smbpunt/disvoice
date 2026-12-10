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
    Reactors {
        names: names.iter().map(|name| (*name).to_owned()).collect(),
        total,
    }
}

use HoverSpot::{Chip, Tip as OnTip};
use PointerMove::{Entered, Left};

fn answer(ui: &ReactUi, key: TipKey) -> Option<Answer> {
    ui.open_tip(key).map(|tip| tip.answer.clone())
}

/// F208 : l'infobulle demande qui a réagi à son ouverture seulement ; la
/// survoler à nouveau ne redemande rien tant que rien ne change.
#[test]
fn the_tip_asks_once_and_keeps_the_answer() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    assert!(ui.pointer(thumbs, Chip, Entered));
    assert_eq!(answer(&ui, thumbs), Some(Answer::Asked { again: false }));
    assert!(!ui.reactors_arrived(thumbs, reactors(&["alice"], 1)));
    ui.pointer(thumbs, Chip, Left);
    assert!(ui.open_tip(thumbs).is_none());
    assert!(!ui.pointer(thumbs, Chip, Entered), "réponse gardée");
    assert_eq!(
        answer(&ui, thumbs),
        Some(Answer::Known(reactors(&["alice"], 1)))
    );
}

/// B1 : GPUI annonce l'entrée dans l'infobulle avant la sortie de la
/// pastille ; dans les deux ordres, l'infobulle reste ouverte, puis se
/// ferme quand le curseur quitte l'infobulle.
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

/// Une demande à la fois : un survol pendant la demande n'en ajoute pas.
#[test]
fn only_one_request_is_in_flight() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    assert!(ui.pointer(thumbs, Chip, Entered));
    ui.pointer(thumbs, Chip, Left);
    assert!(!ui.pointer(thumbs, Chip, Entered));
    // Une réaction change pendant la demande : on redemande à l'arrivée.
    assert!(!ui.reactions_changed(thumbs, false));
    assert!(ui.reactors_arrived(thumbs, reactors(&["alice"], 1)));
    assert!(!ui.reactors_arrived(thumbs, reactors(&["alice", "bob"], 2)));
    assert_eq!(
        answer(&ui, thumbs),
        Some(Answer::Known(reactors(&["alice", "bob"], 2)))
    );
}

/// Échec : l'infobulle le dit ; un nouveau survol redemande.
#[test]
fn a_failure_is_shown_and_a_new_hover_retries() {
    let mut ui = ReactUi::default();
    let thumbs = key(10, "👍");
    ui.pointer(thumbs, Chip, Entered);
    ui.reactors_failed(thumbs);
    assert_eq!(answer(&ui, thumbs), Some(Answer::Failed));
    // Passer de la pastille à l'infobulle ne la rouvre pas : pas de
    // nouvelle demande ; la quitter puis revenir redemande.
    assert!(!ui.pointer(thumbs, OnTip, Entered));
    ui.pointer(thumbs, Chip, Left);
    ui.pointer(thumbs, OnTip, Left);
    assert!(ui.pointer(thumbs, Chip, Entered), "nouveau survol");
    assert_eq!(answer(&ui, thumbs), Some(Answer::Asked { again: false }));
}

/// Réponse en retard pour un autre emoji, ou pour une infobulle
/// remplacée : ignorée. Sortie d'une autre pastille : rien.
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

/// Une réaction change : l'infobulle ouverte redemande ; fermée, ou sa
/// pastille disparue, elle est oubliée.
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

/// Message supprimé : son infobulle et le sélecteur ouvert pour lui se
/// ferment, pas ceux d'un autre message.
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

/// C2 : une coupure ou une vue rafraîchie oublie l'infobulle et le
/// sélecteur de ce serveur seulement.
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

/// Chaque ouverture du sélecteur a son numéro (focus de la recherche).
#[test]
fn each_opening_has_its_number() {
    let mut revisions = Revisions::default();
    let place = (server(), ChannelId::new(1).unwrap());
    let first = Picker::new(place, PickerTarget::Draft, &mut revisions);
    let second = Picker::new(place, PickerTarget::Draft, &mut revisions);
    assert_ne!(first.opened(), second.opened());
}

/// F203, mémoire (T56) : une catégorie à la fois, ou les résultats bornés
/// de la recherche ; choisir un onglet vide la recherche.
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
    assert!(picker.search().revision() > before, "le champ est réécrit");
    assert!(
        picker
            .shown()
            .iter()
            .any(|entry| entry.emoji.as_str() == "🐶")
    );
}
