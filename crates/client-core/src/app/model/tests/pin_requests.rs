//! Épinglés dans le désordre (F218, F219) : redemandes dues pendant
//! qu'une page est en route, première page refusée, refus arrivé après
//! la page suivante, liste vidée, saut refusé, ligne d'épinglage et
//! fenêtre remplacée, liste fermée par la vue d'appel.

use disvoice_protocol::{ErrorCode, HistoryState, Role, ServerMessage};

use super::pins::{
    DONE, MORE, SERVER, chat, list, listed, opened, pins, pins_request, refuse, shown, toggle,
};
use super::{ANNONCES, BOB, DISCUSSION, channel, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, PinIntent};
use crate::app::view::{HistoryView, PinsBody, SideView};

fn pin(id: u64) -> ServerMessage {
    ServerMessage::MessagePinned {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    }
}

fn unpin(id: u64) -> ServerMessage {
    ServerMessage::MessageUnpinned {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    }
}

fn more(harness: &mut super::Harness) -> Vec<Command> {
    harness.intent(Intent::Pins(PinIntent::More))
}

/// Liste d'« annonces » ouverte sur [190, 100], d'autres plus anciens à
/// charger.
fn listed_with_more() -> super::Harness {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[190, 100], MORE));
    harness
}

/// F218 : un épinglé inconnu annoncé pendant que « plus anciens » est en
/// route : la redemande part à l'arrivée de cette page, pas avant.
#[test]
fn a_reload_waits_for_the_page_in_flight() {
    let mut harness = listed_with_more();
    assert_eq!(
        pins_request(&more(&mut harness)),
        Some((ANNONCES, Some(100)))
    );
    assert!(pins_request(&harness.message(SERVER, pin(120))).is_none());
    let commands = harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 120, 100, 60], DONE));
    assert_eq!(listed(&harness), [190, 120, 100, 60]);
}

/// Vingt annonces avant la première page : une seule redemande, à son
/// arrivée.
#[test]
fn a_burst_before_the_first_page_asks_once() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    for id in 101..=120 {
        assert!(pins_request(&harness.message(SERVER, pin(id))).is_none());
    }
    let commands = harness.message(SERVER, pins(ANNONCES, &[100], DONE));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    let commands = harness.message(SERVER, pins(ANNONCES, &[120, 100], DONE));
    assert!(pins_request(&commands).is_none());
}

/// F218 : première page refusée : la liste dit qu'elle est indisponible,
/// et rouverte, elle est redemandée.
#[test]
fn a_refused_first_page_can_be_asked_again() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), None),
        ErrorCode::Forbidden,
    );
    assert_eq!(list(&harness).body, PinsBody::Unavailable);
    assert!(harness.view().notice.is_some());
    toggle(&mut harness);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    assert_eq!(listed(&harness), [160]);
}

/// « Plus » refusé, la liste rouverte entre-temps : la page de la
/// redemande, qui ne peut pas suivre « plus », arrive avant le refus et
/// remplace la liste ; ensuite, plus rien n'est attendu.
#[test]
fn a_late_refusal_after_a_newer_first_page() {
    let mut harness = listed_with_more();
    more(&mut harness);
    toggle(&mut harness);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[190, 150], DONE));
    assert_eq!(listed(&harness), [190, 150]);
    let commands = refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), Some(message_id(100))),
        ErrorCode::NotFound,
    );
    assert!(pins_request(&commands).is_none());
    assert_eq!(listed(&harness), [190, 150]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
}

/// Même course, mais la page de la redemande aurait pu suivre « plus » :
/// elle lui est rattachée (et ignorée), puis le refus dit qu'elle a été
/// mal lue : la liste est redemandée, et rien ne reste en attente.
#[test]
fn a_misread_page_is_asked_again() {
    let mut harness = listed_with_more();
    more(&mut harness);
    toggle(&mut harness);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    let commands = refuse(
        &mut harness,
        Purpose::Pins(channel(ANNONCES), Some(message_id(100))),
        ErrorCode::NotFound,
    );
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(listed(&harness), [60]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
}

/// Les épinglés chargés tous désépinglés alors qu'il en reste : la liste
/// est redemandée au lieu de se dire vide.
#[test]
fn an_emptied_list_with_older_pins_asks_again() {
    let mut harness = listed_with_more();
    assert!(pins_request(&harness.message(SERVER, unpin(190))).is_none());
    let commands = harness.message(SERVER, unpin(100));
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    harness.message(SERVER, pins(ANNONCES, &[60], DONE));
    assert_eq!(listed(&harness), [60]);
}

/// F214 : un saut refusé (`not_found`) redemande la liste, pour que
/// l'épinglé disparu n'y reste pas.
#[test]
fn a_refused_jump_asks_the_list_again() {
    let mut harness = listed_with_more();
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(100)));
    let commands = harness.model.request_answered(
        SERVER,
        Purpose::Jump(channel(ANNONCES), message_id(100)),
        Err(crate::servers::RequestError::Rejected(ErrorCode::NotFound)),
        &harness.states,
    );
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
}

/// F219 : la ligne d'épinglage s'en va avec la fenêtre qu'un saut
/// remplace, et ne revient pas avec les derniers messages.
#[test]
fn a_jump_takes_the_notices_away() {
    let mut harness = opened(Role::Member);
    harness.message(SERVER, pin(160));
    assert_eq!(shown(&harness, 200).pin.notices, 1);
    harness.intent(Intent::JumpToMessage(channel(ANNONCES), message_id(40)));
    harness.message(
        SERVER,
        ServerMessage::History {
            channel_id: channel(ANNONCES),
            messages: (30..=50)
                .rev()
                .map(|id| message(id, ANNONCES, BOB))
                .collect(),
            older: HistoryState::More,
            newer: HistoryState::More,
            reactions: Vec::new(),
        },
    );
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
    harness.intent(Intent::BackToLatest);
    harness.message(SERVER, super::pins::page(ANNONCES, (151, 200), MORE));
    assert!(
        chat(&harness)
            .messages
            .iter()
            .all(|shown| shown.pin.notices == 0)
    );
}

/// F183, F218 : la vue d'appel ferme la liste et rend la colonne aux
/// membres.
#[test]
fn the_call_view_closes_the_list() {
    let mut harness = super::call::in_call();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    toggle(&mut harness);
    assert!(matches!(harness.server_view().side, SideView::Pins(_)));
    harness.intent(Intent::OpenCall);
    assert_eq!(harness.server_view().side, SideView::Members);
}
