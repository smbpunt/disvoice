//! Pinned messages (F217, F218): right column, list and its pages, click
//! that jumps, actions by role and server refusal.

use crate::state::Role;
use disvoice_protocol::{
    ChannelFormatting, ChatMessage, ClientMessage, ErrorCode, History, HistoryState, MessageBody,
    PinState, PinnedMessages, ServerMessage,
};

use super::message_menu::{menu, offered};
use super::{ANNONCES, BOB, DISCUSSION, Harness, channel, history_anchor, message, message_id};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, PinIntent};
use crate::app::view::{
    ActionEffect, ChatView, ExcerptLook, HistoryView, MessageAction, MessageView, PinItemView,
    PinsBody, PinsButton, PinsView, SideView,
};
use crate::servers::{RequestError, ServerId};

pub(super) const SERVER: ServerId = ServerId(1);
pub(super) const MORE: HistoryState = HistoryState::More;
pub(super) const DONE: HistoryState = HistoryState::Complete;

/// History page of messages `from..=to` from bob, from most recent to
/// oldest; a message that it does not hold is pinned in the channel, so that
/// the header has its button (F218).
pub(super) fn page(channel_id: u64, (from, to): (u64, u64), older: HistoryState) -> ServerMessage {
    ServerMessage::History(History {
        channel_id: channel(channel_id),
        messages: (from..=to)
            .rev()
            .map(|id| message(id, channel_id, BOB))
            .collect(),
        older,
        newer: DONE,
        reactions: Vec::new(),
        pins: PinnedMessages::new(vec![message_id(1)]).unwrap(),
    })
}

/// Message `id` from bob, pinned.
pub(super) fn pinned(id: u64, channel_id: u64) -> ChatMessage {
    ChatMessage {
        pin: PinState::Pinned,
        ..message(id, channel_id, BOB)
    }
}

/// `pins` page of the pinned messages `ids`, in the given order.
pub(super) fn pins(channel_id: u64, ids: &[u64], state: HistoryState) -> ServerMessage {
    ServerMessage::Pins {
        channel_id: channel(channel_id),
        messages: ids.iter().map(|id| pinned(*id, channel_id)).collect(),
        state,
    }
}

/// "annonces" open on its latest messages, 151 to 200.
pub(super) fn opened(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.message(SERVER, page(ANNONCES, (151, 200), MORE));
    harness
}

pub(super) fn toggle(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::Pins(PinIntent::Toggle))
}

/// Pinned page requested among the effects: channel and cursor.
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
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
}

pub(super) fn shown(harness: &Harness, id: u64) -> MessageView {
    chat(harness)
        .messages
        .iter()
        .find(|shown| shown.id == message_id(id))
        .cloned()
        .expect("displayed message")
}

/// List open in the right column.
pub(super) fn list(harness: &Harness) -> PinsView {
    match harness.server_view().side {
        SideView::Pins(pins) => pins,
        SideView::Members | SideView::Search(_) | SideView::Queue(_) | SideView::Music(_) => {
            panic!("pinned list expected")
        }
    }
}

pub(super) fn items(harness: &Harness) -> Vec<PinItemView> {
    match list(harness).body {
        PinsBody::Items(items) => items,
        other => panic!("pinned expected, got {other:?}"),
    }
}

/// Messages of the open list, by each one's jump.
pub(super) fn listed(harness: &Harness) -> Vec<u64> {
    items(harness)
        .iter()
        .map(|item| match item.jump {
            Intent::JumpToMessage(_, id) => id.get(),
            ref other => panic!("jump expected, got {other:?}"),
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

/// F183, F218: the header button replaces the members with the list,
/// requests its most recent pinned messages, then closes it.
#[test]
fn the_button_switches_the_column_to_pins_and_back() {
    let mut harness = opened(Role::Member);
    assert_eq!(harness.server_view().side, SideView::Members);
    assert_eq!(chat(&harness).pins, PinsButton::Closed);
    let commands = toggle(&mut harness);
    assert_eq!(pins_request(&commands), Some((ANNONCES, None)));
    assert_eq!(list(&harness).body, PinsBody::Loading);
    assert_eq!(chat(&harness).pins, PinsButton::Open);
    harness.message(SERVER, pins(ANNONCES, &[160, 120], DONE));
    assert_eq!(listed(&harness), [160, 120]);
    assert_eq!(list(&harness).more, HistoryView::Complete);
    assert!(toggle(&mut harness).is_empty());
    assert_eq!(harness.server_view().side, SideView::Members);
    assert_eq!(chat(&harness).pins, PinsButton::Closed);
}

/// F218: changing channel closes the list and gives the column back to the members;
/// the late page of the old channel is no longer shown anywhere, nor
/// in another channel's list.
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
    // Closed then late page: the column stays with the members.
    toggle(&mut harness);
    toggle(&mut harness);
    toggle(&mut harness);
    harness.message(SERVER, pins(DISCUSSION, &[7], DONE));
    assert_eq!(harness.server_view().side, SideView::Members);
}

/// F218: without a pinned message, "No pinned message.".
#[test]
fn an_empty_list_says_so() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    harness.message(SERVER, pins(ANNONCES, &[], DONE));
    assert_eq!(list(&harness).body, PinsBody::Empty);
}

/// F218: each pinned message gives its author and its date.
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

/// F218: a cut page lets one load the older ones, a single
/// request at a time, with the oldest received as cursor.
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

/// F218, F214: a click jumps to the message, loaded or not, without closing the
/// list; a refused jump leaves the thread and the list where they are.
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
        harness.view().said(),
        Some("Ce message n'est plus disponible.")
    );
    assert_eq!(listed(&harness), [160, 40]);
    harness.intent(items(&harness)[0].jump.clone());
    assert!(shown(&harness, 160).focused);
    assert_eq!(listed(&harness), [160, 40]);
}

/// F217: "Pin" and "Unpin" are only shown to admins.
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

/// F217: pinning and unpinning go to the server, which judges the right
/// and the limit; the 51st is refused with the text of F217, without the
/// client having retained it itself.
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
        harness.view().said(),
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
    let notice = harness.view().said().map(str::to_owned).expect("refus");
    assert!(notice.starts_with("Désépinglage impossible : "), "{notice}");
}

/// F218, F193, F200: the excerpt of a pinned message hides its spoilers like
/// the thread (an `x` per character, emoji included); in a
/// channel without formatting, it is raw text.
#[test]
fn excerpts_hide_spoilers() {
    let mut harness = opened(Role::Member);
    toggle(&mut harness);
    let secret = ChatMessage {
        content: disvoice_protocol::MessageContent::text(
            MessageBody::new("voir **ça** ||la fin 😀||").unwrap(),
        ),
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
    assert_eq!(hidden, ["xx xxx x"], "neither the text nor the emoji");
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
