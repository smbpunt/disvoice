//! "Who reacted" tooltip (F208), an admin's "Remove" (F210),
//! message deleted or server cut while it is open.

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, Nickname, OwnReaction, ReactionChange, ReactionCount, Reactor, ServerMessage,
};

use super::reactions::{
    POST, SERVER, changed, chat, emoji, fetch, harness, react, reaction, reactions, requests,
};
use super::{ANNONCES, BOB, Harness, channel, message_id, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{HoverSpot, PointerMove, ReactIntent};
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};

fn pointer(spot: HoverSpot, moved: PointerMove) -> ReactIntent {
    ReactIntent::Pointer(message_id(POST), emoji("👍"), spot, moved)
}

fn enter_chip(harness: &mut Harness) -> Vec<Command> {
    react(harness, pointer(HoverSpot::Chip, PointerMove::Entered))
}

/// F208: the tooltip requests who reacted only on its opening, and
/// shows "Loading…" until then.
#[test]
fn the_tip_asks_who_reacted_once() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 3, OwnReaction::None)]);
    assert_eq!(requests(&enter_chip(&mut harness)), [fetch("👍")]);
    assert_eq!(tip_text(&harness), Some("Chargement…".into()));
    // A new hover before the response: no second request.
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    assert!(requests(&enter_chip(&mut harness)).is_empty());
    harness.message(SERVER, reactors("👍", &["alice", "bob", "carol"], 3));
    assert_eq!(tip_text(&harness), Some("alice, bob, carol".into()));
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    assert_eq!(tip_text(&harness), None);
    assert!(requests(&enter_chip(&mut harness)).is_empty(), "kept");
    // A reaction changes while the tooltip is open: it requests again.
    let commands = harness.message(SERVER, changed("👍", BOB, ReactionChange::Removed, 2));
    assert_eq!(requests(&commands), [fetch("👍")]);
}

/// B1: from the pill to the tooltip, the tooltip stays open whatever
/// the order of the two announcements; "Remove" is therefore reachable.
#[test]
fn the_tip_stays_open_from_chip_to_tip_in_both_orders() {
    let orders = [
        [HoverSpot::Tip, HoverSpot::Chip],
        [HoverSpot::Chip, HoverSpot::Tip],
    ];
    for order in orders {
        let mut harness = harness(Role::Admin, vec![reaction("👍", 2, OwnReaction::None)]);
        enter_chip(&mut harness);
        for spot in order {
            let moved = match spot {
                HoverSpot::Tip => PointerMove::Entered,
                HoverSpot::Chip => PointerMove::Left,
            };
            react(&mut harness, pointer(spot, moved));
        }
        let tip = reactions(&harness).chips[0].tip.clone();
        assert!(tip.and_then(|tip| tip.remove).is_some(), "{order:?}");
        react(&mut harness, pointer(HoverSpot::Tip, PointerMove::Left));
        assert_eq!(tip_text(&harness), None);
    }
}

/// C3: the refused request is said in the tooltip; a new hover
/// requests again.
#[test]
fn a_failed_request_is_shown_and_retried() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    enter_chip(&mut harness);
    let purpose = Purpose::Reactors(message_id(POST), emoji("👍"));
    harness
        .model
        .request_failed(SERVER, purpose, &RequestError::NotConnected);
    assert_eq!(tip_text(&harness), Some("Liste indisponible".into()));
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    assert_eq!(requests(&enter_chip(&mut harness)), [fetch("👍")]);
}

/// F208: 50 names at most, then "and 1 other" in the singular, "and 2
/// others" in the plural; a response for another emoji is ignored.
#[test]
fn the_tip_names_fifty_then_counts_the_others() {
    let mut harness = harness(
        Role::Member,
        vec![
            reaction("👍", 51, OwnReaction::None),
            reaction("🎉", 1, OwnReaction::None),
        ],
    );
    enter_chip(&mut harness);
    harness.message(SERVER, reactors("🎉", &["zoé"], 1));
    assert_eq!(tip_text(&harness), Some("Chargement…".into()));
    let names: Vec<String> = (0..50).map(|index| format!("u{index}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    harness.message(SERVER, reactors("👍", &names, 51));
    let text = tip_text(&harness).expect("infobulle ouverte");
    assert!(text.starts_with("u0, u1, "), "{text}");
    assert!(text.ends_with("u49 et 1 autre"), "{text}");
    harness.message(SERVER, changed("👍", BOB, ReactionChange::Added, 52));
    harness.message(SERVER, reactors("👍", &names, 52));
    let text = tip_text(&harness).expect("infobulle ouverte");
    assert!(text.ends_with("u49 et 2 autres"), "{text}");
}

/// F210: "Remove" in an admin's tooltip only; a member
/// sends nothing.
#[test]
fn only_an_admin_can_remove_an_emoji() {
    for role in [Role::Member, Role::Admin] {
        let mut harness = harness(role, vec![reaction("👍", 2, OwnReaction::None)]);
        enter_chip(&mut harness);
        let tip = reactions(&harness).chips[0].tip.clone().expect("ouverte");
        assert_eq!(tip.remove.is_some(), role == Role::Admin);
        let commands = react(
            &mut harness,
            ReactIntent::Clear(message_id(POST), emoji("👍")),
        );
        let expected = ClientMessage::ClearReaction {
            message_id: message_id(POST),
            emoji: emoji("👍"),
        };
        let sent = requests(&commands);
        assert_eq!(
            sent.first().map(|(message, _)| message),
            (role == Role::Admin).then_some(&expected)
        );
    }
}

/// A deleted message takes its pills, its tooltip and the
/// picker open for it with it.
#[test]
fn a_deleted_message_closes_what_was_open_for_it() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    enter_chip(&mut harness);
    react(&mut harness, ReactIntent::OpenForMessage(message_id(POST)));
    harness.message(
        SERVER,
        ServerMessage::MessageDeleted {
            channel_id: channel(ANNONCES),
            message_id: message_id(POST),
        },
    );
    assert!(chat(&harness).picker.is_none());
    // Late response: ignored.
    harness.message(SERVER, reactors("👍", &["bob"], 1));
    assert!(harness.model.reacting.tip.is_none());
}

/// C2: a cut forgets the kept response and the picker: after the
/// reconnection, hovering requests again.
#[test]
fn a_cut_forgets_the_answer_and_the_picker() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    enter_chip(&mut harness);
    harness.message(SERVER, reactors("👍", &["bob"], 1));
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    react(&mut harness, ReactIntent::OpenForDraft);
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(SERVER, ServerEventKind::Status(cut));
    assert!(harness.model.reacting.tip.is_none());
    assert!(harness.model.reacting.picker.is_none());
}

/// C2: a refreshed view also forgets the kept response.
#[test]
fn a_refreshed_view_forgets_the_answer() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 1, OwnReaction::None)]);
    enter_chip(&mut harness);
    harness.message(SERVER, reactors("👍", &["bob"], 1));
    harness.model.view_refreshed(SERVER, &harness.states);
    assert!(harness.model.reacting.tip.is_none());
}

fn tip_text(harness: &Harness) -> Option<String> {
    let view = reactions(harness);
    view.chips
        .into_iter()
        .find_map(|chip| chip.tip.map(|tip| tip.text))
}

fn reactors(text: &str, names: &[&str], total: u32) -> ServerMessage {
    ServerMessage::Reactors {
        message_id: message_id(POST),
        emoji: emoji(text),
        users: names
            .iter()
            .zip(100..)
            .map(|(name, id)| Reactor {
                user_id: user(id),
                nickname: Nickname::new(*name).unwrap(),
            })
            .collect(),
        total: ReactionCount(total),
    }
}
