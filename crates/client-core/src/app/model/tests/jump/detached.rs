//! Fil détaché (F214, F35, F32) : messages reçus, lecture au bas du fil,
//! pages dans les deux sens, envoi, canal quitté, modifications.

use disvoice_protocol::{ClientMessage, HistoryAnchor, MessageBody, ServerMessage};

use super::super::{ANNONCES, BOB, DISCUSSION, ME, channel, history_anchor, message, message_id};
use super::{
    DONE, MORE, SERVER, announces_unread, chat, detached, focused, ids, jump, marked_read, opened,
    page, scroll, scrolled,
};
use crate::app::command::Command;
use crate::app::intent::{Field, Intent};
use crate::app::thread::{Reading, ScrollReport, ScrollTo};
use crate::app::view::HistoryView;

/// F35, F214 : fil détaché, un message reçu ne s'ajoute pas (il
/// laisserait un trou), ne déplace rien et reste non lu.
#[test]
fn a_message_received_while_detached_stays_unread_and_out_of_the_thread() {
    let mut harness = detached();
    let before = chat(&harness);
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    assert_eq!(marked_read(&commands), None);
    let view = chat(&harness);
    assert_eq!(ids(&view), ids(&before));
    assert_eq!(view.scroll, before.scroll);
    assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
}

/// F35, F214 : aux derniers messages mais remonté, un message reçu
/// s'ajoute sans être lu ; il l'est quand le fil revient en bas.
#[test]
fn messages_are_read_only_at_the_bottom_of_the_thread() {
    let mut harness = opened();
    scrolled(&mut harness, Reading::Above);
    assert!(chat(&harness).back_to_latest);
    let commands = harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    assert_eq!(marked_read(&commands), None);
    assert_eq!(ids(&chat(&harness)).last(), Some(&201));
    assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
    let commands = scrolled(&mut harness, Reading::Bottom);
    assert_eq!(marked_read(&commands), Some(201));
    assert_eq!(announces_unread(&harness), None);
    assert!(!chat(&harness).back_to_latest);
    // En bas d'une fenêtre détachée, rien n'est lu.
    let mut harness = detached();
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(201, ANNONCES, BOB),
        },
    );
    scrolled(&mut harness, Reading::Above);
    let commands = scrolled(&mut harness, Reading::Bottom);
    assert_eq!(marked_read(&commands), None);
    assert!(chat(&harness).back_to_latest);
}

/// F35, F214 : fil tenu en bas d'une fenêtre détachée, la page suivante
/// qui rejoint les derniers messages est placée sur son début : rien n'est
/// lu avant que l'interface ait appliqué ce défilement et dit où est le
/// fil. Page longue : remonté, rien n'est lu ; page courte, que la liste
/// ne peut pas monter : en bas, tout est lu.
#[test]
fn a_newer_page_reaching_the_latest_messages_is_read_only_once_seen() {
    for (reading, read) in [(Reading::Above, None), (Reading::Bottom, Some(201))] {
        let mut harness = detached();
        scrolled(&mut harness, Reading::Above);
        scrolled(&mut harness, Reading::Bottom);
        let before = chat(&harness).scroll;
        harness.message(
            SERVER,
            ServerMessage::MessageCreated {
                message: message(201, ANNONCES, BOB),
            },
        );
        harness.intent(Intent::LoadNewer);
        let commands = harness.message(SERVER, page(ANNONCES, (152, 201), MORE, DONE));
        assert_eq!(marked_read(&commands), None);
        assert_eq!(announces_unread(&harness).as_deref(), Some("1"));
        let view = chat(&harness);
        assert_eq!(scroll(&view), Some(ScrollTo::Message(message_id(152))));
        assert!(view.back_to_latest);
        // Un rapport d'avant ce défilement ne compte pas.
        let stale = ScrollReport {
            serial: before.map_or(0, |order| order.serial),
            reading: Reading::Bottom,
        };
        let commands = harness.intent(Intent::ThreadScrolled(stale));
        assert_eq!(marked_read(&commands), None);
        let commands = scrolled(&mut harness, reading);
        assert_eq!(marked_read(&commands), read);
        assert_eq!(chat(&harness).back_to_latest, read.is_none());
    }
}

/// F32, F214 : vers le bas, page par page, une page plus courte que 50
/// rejoint les derniers messages ; vers le haut, une page courte atteint
/// le début du canal (ou le plancher « depuis l'arrivée »).
#[test]
fn short_pages_reach_both_ends() {
    let mut harness = detached();
    let commands = harness.intent(Intent::LoadNewer);
    assert_eq!(
        history_anchor(&commands),
        Some((
            channel(ANNONCES),
            HistoryAnchor::After {
                message_id: message_id(64)
            }
        ))
    );
    assert_eq!(chat(&harness).newer, HistoryView::Loading);
    assert_eq!(chat(&harness).history, HistoryView::More);
    assert!(harness.intent(Intent::LoadNewer).is_empty());
    harness.message(SERVER, page(ANNONCES, (65, 100), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(view.newer, HistoryView::Complete);
    assert_eq!(ids(&view).len(), 86);
    assert!(harness.intent(Intent::LoadNewer).is_empty());
    harness.intent(Intent::LoadOlder);
    harness.message(SERVER, page(ANNONCES, (3, 14), DONE, MORE));
    let view = chat(&harness);
    assert_eq!(view.history, HistoryView::Complete);
    assert_eq!(ids(&view).first(), Some(&3));
    assert!(harness.intent(Intent::LoadOlder).is_empty());
}

/// F214 : envoyer un message ramène au bas du fil ; fil détaché, les
/// derniers messages sont redemandés, et le message envoyé y figure.
#[test]
fn sending_while_detached_returns_to_the_latest_messages() {
    let mut harness = detached();
    harness.intent(Intent::Edit(Field::Composer, "salut".into()));
    let commands = harness.intent(Intent::SendDraft);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Request {
            message: ClientMessage::SendMessage { .. },
            ..
        }
    )));
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    let mut own = message(201, ANNONCES, ME);
    own.body = MessageBody::new("salut").unwrap();
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: own.clone(),
        },
    );
    // La fenêtre ne change qu'à l'arrivée de la page, envoyée après le
    // message : elle le contient.
    assert_eq!(ids(&chat(&harness)).first(), Some(&15));
    let ServerMessage::History { mut messages, .. } = page(ANNONCES, (152, 200), MORE, DONE) else {
        unreachable!("page d'historique");
    };
    messages.insert(0, own);
    harness.message(
        SERVER,
        ServerMessage::History {
            channel_id: channel(ANNONCES),
            messages,
            older: MORE,
            newer: DONE,
            reactions: Vec::new(),
        },
    );
    let view = chat(&harness);
    assert_eq!(ids(&view).len(), 50);
    assert_eq!(
        view.messages.last().map(|shown| shown.body.as_str()),
        Some("salut")
    );
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(announces_unread(&harness), None);
}

/// F214 : un canal quitté détaché redemande ses derniers messages ;
/// rouvert, il s'affiche sur eux, sans mise en évidence.
#[test]
fn a_channel_left_detached_reopens_on_its_latest_messages() {
    let mut harness = detached();
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let fetched: Vec<_> = commands
        .iter()
        .filter_map(|command| match command {
            Command::FetchHistory {
                channel, anchor, ..
            } => Some((channel.get(), *anchor)),
            _ => None,
        })
        .collect();
    assert_eq!(
        fetched,
        [
            (DISCUSSION, HistoryAnchor::Latest),
            (ANNONCES, HistoryAnchor::Latest)
        ]
    );
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    let commands = harness.intent(Intent::SelectChannel(channel(ANNONCES)));
    assert_eq!(history_anchor(&commands), None);
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert!(focused(&view).is_empty() && !view.back_to_latest);
    assert_eq!(scroll(&view), Some(ScrollTo::Bottom));
    assert_eq!(view.newer, HistoryView::Complete);
}

/// F214 : quitté pendant l'attente d'un saut, le canal redemande aussi
/// ses derniers messages : la page du saut, arrivée après, est ignorée.
#[test]
fn a_channel_left_during_a_jump_does_not_reopen_detached() {
    let mut harness = opened();
    jump(&mut harness, ANNONCES, 40);
    let commands = harness.intent(Intent::OpenHome);
    assert_eq!(
        history_anchor(&commands),
        Some((channel(ANNONCES), HistoryAnchor::Latest))
    );
    harness.message(SERVER, page(ANNONCES, (15, 64), MORE, MORE));
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE, DONE));
    harness.intent(Intent::SelectServer(SERVER));
    let view = chat(&harness);
    assert_eq!(ids(&view).first(), Some(&151));
    assert_eq!(view.newer, HistoryView::Complete);
    assert!(focused(&view).is_empty());
}

/// La suite demandée après un message supprimé : avant la demande, la
/// borne est le nouveau dernier message ; après, la page est prise quand
/// même.
#[test]
fn the_next_page_after_a_deleted_message_is_kept() {
    let deleted = |id: u64| ServerMessage::MessageDeleted {
        channel_id: channel(ANNONCES),
        message_id: message_id(id),
    };
    let mut harness = detached();
    harness.message(SERVER, deleted(64));
    let commands = harness.intent(Intent::LoadNewer);
    assert_eq!(
        history_anchor(&commands),
        Some((
            channel(ANNONCES),
            HistoryAnchor::After {
                message_id: message_id(63)
            }
        ))
    );
    harness.message(SERVER, page(ANNONCES, (65, 114), MORE, MORE));
    assert_eq!(ids(&chat(&harness)).last(), Some(&114));
    harness.intent(Intent::LoadNewer);
    harness.message(SERVER, deleted(114));
    harness.message(SERVER, page(ANNONCES, (115, 120), MORE, DONE));
    let view = chat(&harness);
    assert_eq!(ids(&view).last(), Some(&120));
    assert_eq!(view.newer, HistoryView::Complete);
}

/// Message modifié ou supprimé dans un fil détaché, mis en évidence
/// compris.
#[test]
fn edits_and_deletions_inside_a_detached_thread() {
    let mut harness = detached();
    let mut edited = message(40, ANNONCES, BOB);
    edited.body = MessageBody::new("corrigé").unwrap();
    edited.edited_at = Some(disvoice_protocol::Timestamp(1));
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    let view = chat(&harness);
    let shown = view
        .messages
        .iter()
        .find(|shown| shown.id == message_id(40));
    assert!(shown.is_some_and(|shown| shown.edited && shown.body == "corrigé" && shown.focused));
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(40),
        },
    );
    let view = chat(&harness);
    assert!(focused(&view).is_empty());
    assert_eq!(ids(&view).len(), 49);
}
