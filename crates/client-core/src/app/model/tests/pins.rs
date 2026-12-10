//! Épinglés (F217, F218) : colonne de droite, liste et ses pages, clic
//! qui saute, actions selon le rôle et refus du serveur.

use disvoice_protocol::{
    ChannelFormatting, ChatMessage, ClientMessage, ErrorCode, HistoryState, MessageBody, PinState,
    Role, ServerMessage,
};

use super::message_menu::{menu, offered};
use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, history_anchor, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, PinIntent};
use crate::app::view::{
    ActionEffect, ChatView, ExcerptLook, HistoryView, MessageAction, MessageView, PinItemView,
    PinsBody, PinsView, SideView,
};
use crate::servers::{RequestError, ServerId};

pub(super) const SERVER: ServerId = ServerId(1);
pub(super) const MORE: HistoryState = HistoryState::More;
pub(super) const DONE: HistoryState = HistoryState::Complete;

/// Page d'historique des messages `from..=to` de bob, du plus récent au
/// plus ancien.
pub(super) fn page(channel_id: u64, (from, to): (u64, u64), older: HistoryState) -> ServerMessage {
    ServerMessage::History {
        channel_id: channel(channel_id),
        messages: (from..=to)
            .rev()
            .map(|id| message(id, channel_id, BOB))
            .collect(),
        older,
        newer: DONE,
        reactions: Vec::new(),
    }
}

/// Message `id` de bob, épinglé.
pub(super) fn pinned(id: u64, channel_id: u64) -> ChatMessage {
    ChatMessage {
        pin: PinState::Pinned,
        ..message(id, channel_id, BOB)
    }
}

/// Page `pins` des épinglés `ids`, dans l'ordre donné.
pub(super) fn pins(channel_id: u64, ids: &[u64], state: HistoryState) -> ServerMessage {
    ServerMessage::Pins {
        channel_id: channel(channel_id),
        messages: ids.iter().map(|id| pinned(*id, channel_id)).collect(),
        state,
    }
}

/// « annonces » ouvert sur ses derniers messages, 151 à 200.
pub(super) fn opened(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE));
    harness
}

pub(super) fn toggle(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Pins(PinIntent::Toggle))
}

/// Page d'épinglés demandée parmi les effets : canal et curseur.
pub(super) fn pins_request(commands: &[Command]) -> Option<(u64, Option<u64>)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message: ClientMessage::FetchPins { channel_id, before },
            ..
        } => Some((channel_id.get(), before.map(|id| id.get()))),
        _ => None,
    })
}

pub(super) fn chat(harness: &Harness) -> ChatView {
    harness.server_view().chat().cloned().expect("chat affiché")
}

pub(super) fn shown(harness: &Harness, id: u64) -> MessageView {
    chat(harness)
        .messages
        .iter()
        .find(|shown| shown.id == message_id(id))
        .cloned()
        .expect("message affiché")
}

/// Liste ouverte dans la colonne de droite.
pub(super) fn list(harness: &Harness) -> PinsView {
    match harness.server_view().side {
        SideView::Pins(pins) => pins,
        SideView::Members | SideView::Search(_) => panic!("liste des épinglés attendue"),
    }
}

pub(super) fn items(harness: &Harness) -> Vec<PinItemView> {
    match list(harness).body {
        PinsBody::Items(items) => items,
        other => panic!("épinglés attendus, reçu {other:?}"),
    }
}

/// Messages de la liste ouverte, par le saut de chacun.
pub(super) fn listed(harness: &Harness) -> Vec<u64> {
    items(harness)
        .iter()
        .map(|item| match item.jump {
            Intent::JumpToMessage(_, id) => id.get(),
            ref other => panic!("saut attendu, reçu {other:?}"),
        })
        .collect()
}

pub(super) fn refuse(harness: &mut Harness, purpose: Purpose, code: ErrorCode) -> Vec<Command> {
    let commands = harness.model.request_answered(
        SERVER,
        purpose,
        Err(RequestError::Rejected(code)),
        &harness.states,
    );
    harness.apply_local(&commands);
    commands
}

/// F183, F218 : le bouton de l'en-tête remplace les membres par la liste,
/// demande ses épinglés les plus récents, puis la referme.
#[test]
fn the_button_switches_the_column_to_pins_and_back() {
    let mut harness = opened(Role::Member);
    assert_eq!(harness.server_view().side, SideView::Members);
    assert!(!chat(&harness).pins_open);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    assert!(chat(&harness).pins_open);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    assert_eq!(listed(&harness), [160, 120]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
    assert!(toggle(&mut harness).is_empty());
    assert_eq!(harness.server_view().side, SideView::Members);
    assert!(!chat(&harness).pins_open);
}

/// F218 : changer de canal ferme la liste et rend la colonne aux membres ;
/// la page en retard de l'ancien canal n'est plus montrée nulle part, ni
/// dans la liste d'un autre canal.
#[test]
fn changing_channel_gives_the_column_back_to_the_members() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(harness.server_view().side, SideView::Members);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((DISCUSSION, None)));
    harness.message(SERVER, pins(ANNONCES, &[160], DONE));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    harness.message(SERVER, pins(DISCUSSION, &[7], DONE));
    assert_eq!(listed(&harness), [7]);
    // Fermée puis page en retard : la colonne reste aux membres.
    toggle(&mut harness);
    toggle(&mut harness);
    toggle(&mut harness);
    harness.message(SERVER, pins(DISCUSSION, &[7], DONE));
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F218 : sans épinglé, « Aucun message épinglé. ».
#[test]
fn an_empty_list_says_so() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[], DONE));
    assert_eq!(list(&harness).body, PinsBody::Empty);
}

/// F218 : chaque épinglé donne son auteur et sa date.
#[test]
fn each_pin_gives_its_author_and_date() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[190], DONE));
    let first = &items(&harness)[0];
    assert_eq!(
        (first.author.as_str(), first.time.as_str()),
        ("bob", "27/11/2026 13:05")
    );
}

/// F218 : une page coupée laisse charger les plus anciens, une seule
/// demande à la fois, avec le plus ancien reçu pour curseur.
#[test]
fn the_list_loads_older_pins_page_by_page() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[190, 160], MORE));
    assert_eq!(list(&harness).more, HistoryView::More);
    let commands = harness.intent(Intent::Pins(PinIntent::More));
    assert_eq!(pins_request(&commands), Some((ANNONCES, Some(160))));
    assert_eq!(list(&harness).more, HistoryView::Loading);
    assert!(harness.intent(Intent::Pins(PinIntent::More)).is_empty());
    harness.message(SERVER, pins(ANNONCES, &[120, 40], DONE));
    assert_eq!(listed(&harness), [190, 160, 120, 40]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
    assert!(harness.intent(Intent::Pins(PinIntent::More)).is_empty());
}

/// F218, F214 : un clic saute au message, chargé ou non, sans fermer la
/// liste ; un saut refusé laisse le fil et la liste où ils sont.
#[test]
fn clicking_a_pin_jumps_to_its_message() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[160, 40], DONE));
    let far = items(&harness)[1].jump.clone();
    assert_eq!(
        far,
        Intent::JumpToMessage(channel(ANNONCES), message_id(40))
    );
    let commands = harness.intent(far);
    assert!(history_anchor(&commands).is_some());
    refuse(
        &mut harness,
        Purpose::Jump(channel(ANNONCES), message_id(40)),
        ErrorCode::NotFound,
    );
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce message n'est plus disponible.")
    );
    assert_eq!(listed(&harness), [160, 40]);
    harness.intent(items(&harness)[0].jump.clone());
    assert!(shown(&harness, 160).focused);
    assert_eq!(listed(&harness), [160, 40]);
}

/// F217 : « Épingler » et « Désépingler » ne sont montrés qu'aux admins.
#[test]
fn only_admins_see_the_pin_actions() {
    let mut member = opened(Role::Member);
    member.message(
        SERVER,
        ServerMessage::MessagePinned {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    for id in [160, 161] {
        let offered = offered(&mut member, id);
        assert!(!offered.contains(&MessageAction::Pin), "{id}");
        assert!(!offered.contains(&MessageAction::Unpin), "{id}");
    }
    assert!(shown(&member, 160).pin.pinned);
    let mut admin = opened(Role::Admin);
    admin.message(
        SERVER,
        ServerMessage::MessagePinned {
            channel_id: channel(ANNONCES),
            message_id: message_id(160),
        },
    );
    let mut pin_action = |id: u64| {
        menu(&mut admin, id)
            .into_iter()
            .find(|a| matches!(a.action, MessageAction::Pin | MessageAction::Unpin))
            .expect("action")
    };
    let pin = pin_action(161);
    assert_eq!(pin.label, "Épingler");
    assert_eq!(
        pin.effect,
        ActionEffect::Send(Intent::Pins(PinIntent::Pin(message_id(161))))
    );
    let unpin = pin_action(160);
    assert_eq!(unpin.label, "Désépingler");
    assert_eq!(
        unpin.effect,
        ActionEffect::Send(Intent::Pins(PinIntent::Unpin(message_id(160))))
    );
}

/// F217 : épingler et désépingler partent au serveur, qui juge du droit
/// et de la limite ; le 51ᵉ est refusé avec le texte de F217, sans que le
/// client l'ait retenu lui-même.
#[test]
fn the_server_refuses_the_fifty_first_pin() {
    let mut harness = opened(Role::Admin);
    toggle(&mut harness);
    let fifty: Vec<u64> = (151..=200).collect();
    harness.message(SERVER, pins(ANNONCES, &fifty, DONE));
    let commands = harness.intent(Intent::Pins(PinIntent::Pin(message_id(150))));
    let sent = commands.iter().any(|command| {
        matches!(
            command,
            Command::Request {
                message: ClientMessage::PinMessage { message_id: id },
                purpose: Purpose::Pin(PinState::Pinned),
                ..
            } if *id == message_id(150)
        )
    });
    assert!(sent);
    refuse(
        &mut harness,
        Purpose::Pin(PinState::Pinned),
        ErrorCode::PinLimitReached,
    );
    assert_eq!(
        harness.view().notice.as_deref(),
        Some("Ce canal a déjà 50 messages épinglés.")
    );
    let commands = harness.intent(Intent::Pins(PinIntent::Unpin(message_id(160))));
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Request {
            message: ClientMessage::UnpinMessage { .. },
            ..
        }
    )));
    refuse(
        &mut harness,
        Purpose::Pin(PinState::Unpinned),
        ErrorCode::Forbidden,
    );
    let notice = harness.view().notice.expect("refus");
    assert!(notice.starts_with("Désépinglage impossible : "), "{notice}");
}

/// F218, F193, F200 : l'extrait d'un épinglé masque ses spoilers comme
/// le fil (un `x` par caractère, emoji compris) ; dans un
/// canal sans mise en forme, il est en texte brut.
#[test]
fn excerpts_hide_spoilers() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let secret = ChatMessage {
        body: MessageBody::new("voir **ça** ||la fin 😀||").unwrap(),
        ..pinned(160, ANNONCES)
    };
    harness.message(
        SERVER,
        ServerMessage::Pins {
            channel_id: channel(ANNONCES),
            messages: vec![secret],
            state: DONE,
        },
    );
    let parts = items(&harness)[0].excerpt.clone();
    let text: String = parts.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(text, "voir ça xx xxx x");
    let hidden: Vec<&str> = parts
        .iter()
        .filter(|part| part.look == ExcerptLook::Spoiler)
        .map(|part| part.text.as_str())
        .collect();
    assert_eq!(hidden, ["xx xxx x"], "ni le texte ni l'emoji");
    let mut channels = harness.states.servers[&SERVER].channels().to_vec();
    channels[0].formatting = ChannelFormatting::Disabled;
    let categories = harness.states.servers[&SERVER].categories().to_vec();
    harness.message(
        SERVER,
        ServerMessage::LayoutChanged {
            categories,
            channels,
        },
    );
    let parts = items(&harness)[0].excerpt.clone();
    assert!(parts.iter().all(|part| part.look == ExcerptLook::Text));
    assert_eq!(parts[0].text, "voir **ça** ||la fin 😀||");
}
