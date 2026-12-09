//! Le fil suit le chat réellement affiché (F214, F35) : vue d'appel,
//! rapports de l'interface périmés, canal jamais ouvert, vue rafraîchie.

use disvoice_protocol::{HistoryAnchor, Role, ServerMessage};

use super::super::call::in_call;
use super::super::{ANNONCES, BOB, DISCUSSION, SALON, channel, history_anchor, message};
use super::{
    DONE, MORE, SERVER, around, chat, detached, focused, ids, jump, marked_read, opened, page,
    refuse_jump, scroll, scrolled,
};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::thread::{Reading, ScrollReport, ScrollTo};
use crate::app::view::{CenterView, HistoryView};

/// Ancres des pages demandées, par canal.
fn fetched(commands: &[Command]) -> Vec<(u64, HistoryAnchor)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::FetchHistory {
                channel, anchor, ..
            } => Some((channel.get(), *anchor)),
            _ => None,
        })
        .collect()
}

fn created(id: u64, channel_id: u64) -> ServerMessage {
    ServerMessage::MessageCreated {
        message: message(id, channel_id, BOB),
    }
}

/// F214 : le chat d'un salon vocal, détaché puis caché par la vue
/// d'appel, se rouvre sur ses derniers messages, sans mise en évidence,
/// comme la liste de l'interface qui repart du bas.
#[test]
fn a_voice_chat_hidden_by_the_call_reopens_on_its_latest_messages() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(SALON)));
    harness.message(SERVER, page(SALON, (151, 200), MORE, DONE));
    jump(&mut harness, SALON, 40);
    harness.message(SERVER, page(SALON, (15, 64), MORE, MORE));
    scrolled(&mut harness, Reading::Above);
    assert_eq!(focused(&chat(&harness)), [40]);
    let back = chat(&harness).call.back_to_call().expect("bouton");
    let commands = harness.intent(back);
    assert!(matches!(harness.server_view().center, CenterView::Call(_)));
    assert_eq!(fetched(&commands), [(SALON, HistoryAnchor::Latest)]);
    harness.message(SERVER, page(SALON, (151, 200), MORE, DONE));
    harness.intent(Intent::SelectChannel(channel(SALON)));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
    assert_eq!(view.newer, HistoryView::Complete);
    // En bas, sur ses derniers messages : ce qui arrive est lu.
    let commands = harness.message(SERVER, created(201, SALON));
    assert_eq!(marked_read(&commands), Some(201));
}

/// F35 : un rapport parti de l'ancien canal, arrivé après le changement,
/// ne s'applique pas au nouveau.
#[test]
fn a_report_from_the_previous_channel_is_ignored() {
    let mut harness = opened();
    let old = chat(&harness).scroll.map_or(0, |order| order.serial);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    harness.message(SERVER, page(DISCUSSION, (1, 5), DONE, DONE));
    let stale = ScrollReport {
        serial: old,
        reading: Reading::Above,
    };
    harness.intent(Intent::ThreadScrolled(stale));
    assert!(!chat(&harness).back_to_latest);
    let commands = harness.message(SERVER, created(6, DISCUSSION));
    assert_eq!(marked_read(&commands), Some(6));
}

/// Un canal jamais ouvert, qui n'a reçu que des messages en direct, n'a
/// pas d'historique : un saut vers l'un d'eux demande la page qui
/// l'entoure, et l'ouvre sur elle.
#[test]
fn a_jump_to_a_live_message_of_an_unopened_channel_loads_its_history() {
    let mut harness = opened();
    harness.message(SERVER, created(300, DISCUSSION));
    let commands = jump(&mut harness, DISCUSSION, 300);
    assert_eq!(fetched(&commands), [(DISCUSSION, around(300))]);
    harness.message(SERVER, page(DISCUSSION, (260, 300), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&260));
    assert_eq!(focused(&view), [300]);
}

/// Saut refusé vers un canal jamais ouvert mais pas vide (messages reçus
/// en direct) : il reçoit ses derniers messages.
#[test]
fn a_refused_jump_to_an_unopened_channel_loads_its_latest_messages() {
    let mut harness = opened();
    harness.message(SERVER, created(300, DISCUSSION));
    jump(&mut harness, DISCUSSION, 7);
    let commands = refuse_jump(&mut harness, DISCUSSION, 7);
    assert_eq!(fetched(&commands), [(DISCUSSION, HistoryAnchor::Latest)]);
}

/// La vue rafraîchie (rôle ou accès changés) reconstruit l'état sans ses
/// messages : le canal affiché redemande ses derniers messages, et un fil
/// détaché repart en bas.
#[test]
fn a_refreshed_view_reloads_the_shown_channel_at_the_bottom() {
    let mut harness = detached();
    let snapshot = super::super::welcome("Un", Role::Member).server;
    let commands = harness.message(SERVER, ServerMessage::ViewRefreshed { server: snapshot });
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
}
