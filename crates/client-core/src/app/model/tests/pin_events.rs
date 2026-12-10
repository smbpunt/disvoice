//! Épinglés sous les événements du serveur (F218, F219) : la liste suit
//! épinglages, désépinglages, suppressions et modifications, dans le
//! désordre aussi ; la ligne d'épinglage du fil ; la liste redemandée
//! quand ce que le lecteur peut lire change.

use std::time::Duration;

use disvoice_protocol::{ChatMessage, HistoryMode, MessageBody, Role, ServerMessage, Timestamp};

use super::pins::{
    DONE, MORE, SERVER, chat, items, listed, opened, page, pinned, pins, pins_request, shown,
    toggle,
};
use super::{ANNONCES, BOB, DISCUSSION, channel, message, message_id};
use crate::app::intent::Intent;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};

fn pin(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessagePinned {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn unpin(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessageUnpinned {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn deleted(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessageDeleted {
        channel_id: channel(channel_id),
        message_id: message_id(id),
    }
}

fn edited(message: ChatMessage, body: &str) -> ServerMessage {
    ServerMessage::MessageEdited {
        message: ChatMessage {
            body: MessageBody::new(body).unwrap(),
            edited_at: Some(Timestamp(1_795_784_800_000)),
            ..message
        },
    }
}

/// Texte de l'extrait du premier épinglé de la liste.
fn first_excerpt(harness: &super::Harness) -> String {
    items(harness)[0]
        .excerpt
        .iter()
        .map(|part| part.text.as_str())
        .collect()
}

/// F218, F219 : `message_pinned` d'un message chargé l'ajoute en tête de
/// la liste et le marque dans le fil ; d'un message non chargé, la liste
/// est redemandée.
#[test]
fn the_list_follows_message_pinned() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[120], DONE));
    assert!(pins_request(&harness.message(SERVER, pin(160, ANNONCES))).is_none());
    assert_eq!(listed(&harness), [160, 120]);
    assert!(shown(&harness, 160).pin.pinned);
    let commands = harness.message(SERVER, pin(130, ANNONCES));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    // Une seconde annonce avant la réponse n'en redemande pas une autre.
    assert!(pins_request(&harness.message(SERVER, pin(140, ANNONCES))).is_none());
    harness.message(SERVER, pins(ANNONCES, &[160, 140, 130, 120], DONE));
    assert_eq!(listed(&harness), [160, 140, 130, 120]);
}

/// F218 : désépinglé, il sort de la liste et perd sa marque.
#[test]
fn the_list_follows_message_unpinned() {
    let mut harness = opened(Role::Member);
    harness.message(SERVER, pin(160, ANNONCES));
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    harness.message(SERVER, unpin(160, ANNONCES));
    assert_eq!(listed(&harness), [120]);
    assert!(!shown(&harness, 160).pin.pinned);
}

/// F218 : supprimé, il sort de la liste ; annoncé épinglé après sa
/// suppression (désordre), il n'y revient pas.
#[test]
fn the_list_follows_message_deleted() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    harness.message(SERVER, deleted(160, ANNONCES));
    assert_eq!(listed(&harness), [120]);
    harness.message(SERVER, deleted(170, ANNONCES));
    let commands = harness.message(SERVER, pin(170, ANNONCES));
    assert!(pins_request(&commands).is_none());
    assert_eq!(listed(&harness), [120]);
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F218 : modifié, son extrait suit, qu'il soit chargé dans le fil ou non.
#[test]
fn the_list_follows_message_edited() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 40], DONE));
    harness.message(SERVER, edited(pinned(160, ANNONCES), "corrigé ||fin||"));
    assert_eq!(first_excerpt(&harness), "corrigé xxx", "spoiler masqué");
    assert!(shown(&harness, 160).pin.pinned);
    harness.message(SERVER, edited(pinned(40, ANNONCES), "ancien corrigé"));
    let old: String = items(&harness)[1]
        .excerpt
        .iter()
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(old, "ancien corrigé");
}

/// Non-lus de « discussion » et d'« annonces ».
fn unread_counts(harness: &super::Harness) -> (u64, u64) {
    let state = &harness.states.servers[&SERVER];
    (
        state.unread(channel(DISCUSSION)),
        state.unread(channel(ANNONCES)),
    )
}

/// F219 : « Un message a été épinglé. » sous le plus récent du fil ; ni
/// non-lu ni message du canal, elle disparaît au rechargement du fil.
#[test]
fn the_pin_notice_is_not_a_message() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.message(SERVER, page(DISCUSSION, (1, 5), DONE));
    let unread = unread_counts(&harness);
    harness.message(SERVER, pin(3, DISCUSSION));
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    // La ligne ne compte pas comme non-lu dans son canal.
    assert_eq!(unread_counts(&harness), unread);
    assert_eq!(chat(&harness).messages.len(), 5);
    let state = &harness.states.servers[&SERVER];
    assert_eq!(state.messages(channel(DISCUSSION)).len(), 5);
    // Un message de bob arrive : la ligne reste où elle était.
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(6, DISCUSSION, BOB),
        },
    );
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    assert_eq!(shown(&harness, 6).pin.notices, 0);
    // Une annonce ailleurs non plus.
    let unread = unread_counts(&harness);
    harness.message(SERVER, pin(160, ANNONCES));
    assert_eq!(unread_counts(&harness), unread);
    // Une suppression dans un autre canal laisse la ligne.
    harness.message(SERVER, deleted(160, ANNONCES));
    assert_eq!(shown(&harness, 5).pin.notices, 1);
    // Rechargé (vue rafraîchie), le fil n'a plus la ligne.
    let snapshot = super::welcome("Un", Role::Member).server;
    harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    harness.message(SERVER, page(DISCUSSION, (1, 6), DONE));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F214, F219 : fil détaché après un saut, pas de ligne ; l'épingle des
/// messages chargés suit quand même.
#[test]
fn a_detached_thread_gets_no_notice() {
    let mut harness = opened(Role::Member);
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(40)));
    harness.message(
        SERVER,
        ServerMessage::History {
            channel_id: channel(ANNONCES),
            messages: (30..=50)
                .rev()
                .map(|id| message(id, ANNONCES, BOB))
                .collect(),
            older: MORE,
            newer: MORE,
            reactions: Vec::new(),
        },
    );
    harness.message(SERVER, pin(40, ANNONCES));
    harness.message(SERVER, pin(190, ANNONCES));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    assert!(shown(&harness, 40).pin.pinned);
}

/// F55, F218 : la liste ouverte est redemandée à la vue rafraîchie, au
/// changement du réglage d'historique du canal et à la reconnexion ; une
/// page en retard d'avant la coupure est ignorée.
#[test]
fn the_list_is_asked_again_when_access_changes() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let snapshot = super::welcome("Un", Role::Member).server;
    let commands = harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    // Même disposition : rien ; réglage d'historique changé : redemandée.
    let state = &harness.states.servers[&SERVER];
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    let layout = |channels| ServerMessage::LayoutChanged {
        categories: categories.clone(),
        channels,
    };
    assert!(pins_request(&harness.message(SERVER, layout(channels.clone()))).is_none());
    for info in &mut channels {
        if info.id == channel(ANNONCES) {
            info.history = HistoryMode::Full;
        }
    }
    let commands = harness.message(SERVER, layout(channels));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    // Coupure : la page attendue n'arrivera pas, une page en retard est
    // ignorée ; resynchronisé, la liste est redemandée.
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    harness.message(SERVER, pins(ANNONCES, &[190], DONE));
    assert_eq!(listed(&harness), [160]);
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 160], DONE));
    assert_eq!(listed(&harness), [190, 160]);
}

/// Un épinglage dans un autre canal ne touche ni la liste ouverte ni le
/// fil affiché.
#[test]
fn another_channel_pin_leaves_the_list_alone() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let commands = harness.message(SERVER, pin(4, DISCUSSION));
    assert!(pins_request(&commands).is_none());
    harness.message(SERVER, unpin(160, DISCUSSION));
    assert_eq!(listed(&harness), [160]);
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    assert!(!shown(&harness, 160).pin.pinned);
}

/// F218 : un épinglage ou un désépinglage annoncé avant la première page
/// la redemande à son arrivée, car elle a pu être lue avant lui ; la
/// page redemandée fait foi.
#[test]
fn a_pin_change_before_the_first_page_asks_again() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let commands = harness.message(SERVER, unpin(120, ANNONCES));
    assert!(pins_request(&commands).is_none());
    let commands = harness.message(SERVER, pin(160, ANNONCES));
    assert!(pins_request(&commands).is_none());
    let commands = harness.message(SERVER, pins(ANNONCES, &[120], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    assert_eq!(listed(&harness), [160]);
}

/// F218 : reconnexion dans l'ordre réel, `Welcome` (synchronisé) puis
/// `Connected` : la liste redemandée à la synchronisation n'est pas
/// oubliée à `Connected`, sa page s'affiche.
#[test]
fn the_list_asked_at_synchronization_survives_connected() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    harness.message(SERVER, pins(ANNONCES, &[190, 160], DONE));
    assert_eq!(listed(&harness), [190, 160]);
}
