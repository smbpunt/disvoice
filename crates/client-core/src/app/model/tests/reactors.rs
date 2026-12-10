//! Infobulle « qui a réagi » (F208), « Retirer » d'un admin (F210),
//! message supprimé ou serveur coupé pendant qu'elle est ouverte.

use disvoice_protocol::{
    ClientMessage, Nickname, OwnReaction, ReactionChange, ReactionCount, Reactor, Role,
    ServerMessage,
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

/// F208 : l'infobulle demande qui a réagi à son ouverture seulement, et
/// montre « Chargement… » d'ici là.
#[test]
fn the_tip_asks_who_reacted_once() {
    let mut harness = harness(Role::Member, vec![reaction("👍", 3, OwnReaction::None)]);
    assert_eq!(requests(&enter_chip(&mut harness)), [fetch("👍")]);
    assert_eq!(tip_text(&harness), Some("Chargement…".into()));
    // Un nouveau survol avant la réponse : pas de seconde demande.
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    assert!(requests(&enter_chip(&mut harness)).is_empty());
    harness.message(SERVER, reactors("👍", &["alice", "bob", "carol"], 3));
    assert_eq!(tip_text(&harness), Some("alice, bob, carol".into()));
    react(&mut harness, pointer(HoverSpot::Chip, PointerMove::Left));
    assert_eq!(tip_text(&harness), None);
    assert!(requests(&enter_chip(&mut harness)).is_empty(), "gardé");
    // Une réaction change pendant que l'infobulle est ouverte : on redemande.
    let commands = harness.message(SERVER, changed("👍", BOB, ReactionChange::Removed, 2));
    assert_eq!(requests(&commands), [fetch("👍")]);
}

/// B1 : de la pastille à l'infobulle, l'infobulle reste ouverte quel que
/// soit l'ordre des deux annonces ; « Retirer » s'atteint donc.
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

/// C3 : la demande refusée est dite dans l'infobulle ; un nouveau survol
/// redemande.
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

/// F208 : 50 noms au plus, puis « et 1 autre » au singulier, « et 2
/// autres » au pluriel ; une réponse pour un autre emoji est ignorée.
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

/// F210 : « Retirer » dans l'infobulle d'un admin seulement ; un membre
/// n'envoie rien.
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

/// Un message supprimé emporte ses pastilles, son infobulle et le
/// sélecteur ouvert pour lui.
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
    // Réponse en retard : ignorée.
    harness.message(SERVER, reactors("👍", &["bob"], 1));
    assert!(harness.model.reacting.tip.is_none());
}

/// C2 : une coupure oublie la réponse gardée et le sélecteur : après la
/// reconnexion, le survol redemande.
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

/// C2 : une vue rafraîchie oublie aussi la réponse gardée.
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
