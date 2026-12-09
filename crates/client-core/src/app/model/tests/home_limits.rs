//! Accueil (F150, F153) : cartes vers un serveur absent, brouillon gardé,
//! fenêtre bloquante, limite de 5 cartes dans la vue, boutons vers
//! « Vos serveurs » et l'ajout d'un serveur (F169, F171).

use disvoice_protocol::Role;

use super::home::{busy, figures, home, set_unread, unread};
use super::{Harness, saved};
use crate::app::command::Origin;
use crate::app::intent::{Field, Intent};
use crate::app::view::{HomePage, MainView, ModalView};
use crate::servers::ServerId;

/// F153 : une carte vers un serveur retiré entre-temps ne fait rien ; vers
/// un serveur sans état (en connexion), il s'ouvre comme depuis la liste.
#[test]
fn a_card_to_a_removed_or_unsynced_server() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::OpenHome);
    assert!(harness.intent(Intent::OpenHomeCard(ServerId(9))).is_empty());
    assert!(matches!(harness.view().main, MainView::Home(_)));
    harness.model.saved.add(saved("b.example.org"));
    harness
        .model
        .server_added(saved("b.example.org"), Origin::Saved, Ok(ServerId(2)));
    assert!(harness.intent(Intent::OpenHomeCard(ServerId(2))).is_empty());
    assert!(matches!(harness.view().main, MainView::Offline(_)));
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
}

/// F150 : le brouillon du canal affiché est gardé pendant l'accueil.
#[test]
fn the_draft_survives_a_visit_home() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::Edit(Field::Composer, "à finir".to_owned()));
    harness.intent(Intent::OpenHome);
    harness.intent(Intent::SelectServer(ServerId(1)));
    let draft = harness
        .server_view()
        .chat()
        .map(|chat| chat.composer.draft.text.clone());
    assert_eq!(draft.as_deref(), Some("à finir"));
}

/// F153, F164 : sous une fenêtre bloquante, ni les onglets ni une carte ne
/// changent l'écran.
#[test]
fn home_and_cards_wait_for_a_modal() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.connect(2, "Deux", Role::Member);
    harness.intent(Intent::RemoveServer(ServerId(1)));
    assert!(harness.intent(Intent::OpenHome).is_empty());
    assert!(harness.intent(Intent::OpenServers).is_empty());
    assert!(harness.intent(Intent::OpenHomeCard(ServerId(2))).is_empty());
    assert_eq!(harness.server_view().id, ServerId(1));
    assert!(harness.view().modal.is_some());
}

/// F153 : la vue ne donne pas plus de 5 cartes.
#[test]
fn home_shows_five_cards_at_most() {
    let mut harness = Harness::new();
    for id in 1..=7 {
        harness.connect(id, &format!("Serveur {id}"), Role::Member);
    }
    harness.intent(Intent::OpenHome);
    let view = busy(&harness);
    assert_eq!(view.cards.len(), 5);
    let names: Vec<&str> = view.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Serveur 1",
            "Serveur 2",
            "Serveur 3",
            "Serveur 4",
            "Serveur 5"
        ]
    );
    // 14 non-lus, 7 serveurs actifs, Bob en vocal sur chacun.
    assert_eq!(figures(&view), [14, 0, 0, 7, 7]);
}

/// F150, F166 : sur l'accueil, le vocal reste visible et réglable (barre
/// d'appel, micro), comme sur un serveur.
#[test]
fn voice_stays_at_hand_on_home() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::JoinVoice(super::channel(super::SALON)));
    harness.intent(Intent::OpenHome);
    let view = harness.view();
    assert!(matches!(view.main, MainView::Home(_)));
    assert!(view.call.is_some());
    assert_eq!(view.voice.map(|bar| bar.server), Some(ServerId(1)));
    assert!(!view.controls.mic_muted);
    harness.intent(Intent::ToggleMic);
    assert!(harness.view().controls.mic_muted);
    harness.intent(Intent::LeaveVoice);
    assert_eq!(harness.view().voice, None);
}

/// F169, F171 : « Tout voir et ranger » (accueil ordinaire) et « Voir tous
/// vos serveurs » (accueil calme) ouvrent l'onglet « Vos serveurs ».
#[test]
fn see_all_opens_the_servers_tab() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    harness.intent(Intent::OpenHome);
    assert!(matches!(home(&harness).page, HomePage::Calm(_)));
    harness.intent(Intent::OpenServers);
    assert!(matches!(harness.view().main, MainView::Servers(_)));
    set_unread(
        &mut harness,
        1,
        "Un",
        vec![unread(super::DISCUSSION, 1, 1, 0)],
    );
    harness.intent(Intent::OpenHome);
    busy(&harness);
    harness.intent(Intent::OpenServers);
    assert!(matches!(harness.view().main, MainView::Servers(_)));
}

/// F169 : « Ajouter un serveur » de l'accueil ouvre le formulaire d'ajout,
/// l'accueil restant dessous.
#[test]
fn add_a_server_from_home_opens_the_form() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    set_unread(
        &mut harness,
        1,
        "Un",
        vec![unread(super::DISCUSSION, 1, 1, 0)],
    );
    harness.intent(Intent::OpenHome);
    busy(&harness);
    harness.intent(Intent::OpenAddServer);
    let view = harness.view();
    assert!(matches!(view.modal, Some(ModalView::AddServer(_))));
    assert!(matches!(view.main, MainView::Home(_)));
}
