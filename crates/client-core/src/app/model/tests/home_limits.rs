//! Accueil (F150, F153) : cartes vers un serveur absent, brouillon gardé,
//! fenêtre bloquante, limite de 5 cartes dans la vue.

use disvoice_protocol::Role;

use super::{Harness, saved};
use crate::app::command::Origin;
use crate::app::intent::{Field, Intent};
use crate::app::view::{HomeView, MainView, ReadingView};
use crate::servers::ServerId;

fn home(harness: &Harness) -> HomeView {
    match harness.view().main {
        MainView::Home(home) => home,
        other => panic!("accueil attendu, reçu {other:?}"),
    }
}

fn card_names(home: &HomeView) -> Vec<&str> {
    home.cards.iter().map(|card| card.name.as_str()).collect()
}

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
        .chat
        .map(|chat| chat.composer.draft.text);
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
    let view = home(&harness);
    assert_eq!(view.cards.len(), 5);
    assert_eq!(
        card_names(&view),
        [
            "Serveur 1",
            "Serveur 2",
            "Serveur 3",
            "Serveur 4",
            "Serveur 5"
        ]
    );
    assert_eq!(
        view.reading,
        ReadingView::Figures {
            active_servers: 7,
            unread: 14,
            everyone_mentions: 0,
            personal_mentions: 0,
        }
    );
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
