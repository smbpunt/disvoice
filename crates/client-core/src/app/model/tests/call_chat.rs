//! Retour à l'appel depuis le chat d'un salon vocal (R7) : seul le chat du
//! salon vocal où l'on est porte le bouton, qui ramène à la vue d'appel
//! sans rien marquer lu pendant l'appel (F184).

use disvoice_protocol::{ChannelAudience, ChannelId, Role, ServerMessage};

use super::alerts::{JEUX, with_voice_channel};
use super::call::{SERVER, chat_channel, in_call, marks_read, salon_item};
use super::call_follow::moved_to_jeux;
use super::{BOB, DISCUSSION, Harness, SALON, channel, message};
use crate::app::intent::Intent;
use crate::app::view::{CenterView, ChatCall};
use crate::servers::ServerId;

/// Canal du chat affiché et sa place par rapport à l'appel ; `None` sans
/// chat.
fn shown_chat(harness: &Harness) -> Option<(ChannelId, ChatCall)> {
    harness
        .server_view()
        .chat()
        .map(|chat| (chat.id, chat.call))
}

/// R7 : le chat du salon vocal où l'on est, ouvert depuis la vue
/// d'appel, est « dans l'appel » ; celui d'un salon texte ne l'est pas.
#[test]
fn the_joined_voice_chat_is_in_the_call() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(SALON), ChatCall::InCall))
    );
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(DISCUSSION), ChatCall::Outside))
    );
}

/// R7 : appel en cours de connexion (ni `VoiceJoined` ni liaison
/// établie), le chat du salon est déjà « dans l'appel » et le bouton
/// ramène à la vue d'appel.
#[test]
fn a_connecting_call_already_shows_the_button() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    harness.intent(Intent::SelectChannel(channel(SALON)));
    let (shown, place) = shown_chat(&harness).expect("chat");
    assert_eq!((shown, place), (channel(SALON), ChatCall::InCall));
    harness.intent(place.back_to_call().expect("bouton"));
    assert!(matches!(harness.server_view().center, CenterView::Call(_)));
}

/// R7 : sans appel, le chat d'un salon vocal n'a pas de bouton.
#[test]
fn a_voice_chat_without_a_call_is_outside() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(harness.states.voice, None);
    assert_eq!(
        shown_chat(&harness),
        Some((channel(SALON), ChatCall::Outside))
    );
}

/// R7 : en appel sur un autre serveur, le chat du salon vocal de même
/// numéro n'est pas dans l'appel.
#[test]
fn a_voice_chat_of_another_server_is_outside() {
    let mut harness = in_call();
    harness.connect_in_background(2, "Bravo", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(harness.states.voice, Some((SERVER, channel(SALON))));
    assert_eq!(harness.model.selected(), Some(ServerId(2)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(SALON), ChatCall::Outside))
    );
}

/// R7 : dans l'appel du salon, le chat d'un autre salon vocal du même
/// serveur n'a pas de bouton ; déplacé par un admin (F110) pendant qu'on
/// lit le chat de l'ancien salon, le bouton disparaît, et le chat du
/// nouveau salon l'a.
#[test]
fn another_voice_chat_of_the_server_is_outside() {
    let mut harness = in_call();
    with_voice_channel(&mut harness, ChannelAudience::default());
    harness.intent(Intent::SelectChannel(channel(JEUX)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(JEUX), ChatCall::Outside))
    );

    harness.intent(Intent::SelectChannel(channel(SALON)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(SALON), ChatCall::InCall))
    );
    moved_to_jeux(&mut harness);
    assert_eq!(
        shown_chat(&harness),
        Some((channel(SALON), ChatCall::Outside))
    );
    harness.intent(Intent::SelectChannel(channel(JEUX)));
    assert_eq!(
        shown_chat(&harness),
        Some((channel(JEUX), ChatCall::InCall))
    );
}

/// R7, F184 : le bouton ramène à la vue d'appel ; les messages qui
/// arrivent ensuite dans le salon ne sont pas marqués lus tant que la vue
/// d'appel cache son chat.
#[test]
fn back_to_call_returns_to_the_call_without_reading() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    let (_, place) = shown_chat(&harness).expect("chat");
    harness.intent(place.back_to_call().expect("bouton"));
    assert!(matches!(harness.server_view().center, CenterView::Call(_)));
    assert_eq!(chat_channel(&harness), None);

    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(41, SALON, BOB),
        },
    );
    assert!(!marks_read(&commands), "{commands:?}");
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}
