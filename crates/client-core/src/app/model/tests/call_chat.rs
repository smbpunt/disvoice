//! Return to the call from a voice room's chat (R7): only the chat of the
//! voice room one is in carries the button, which brings back the call view
//! without marking anything read during the call (F184).

use crate::state::Role;
use disvoice_protocol::{ChannelAudience, ChannelId, ServerMessage};

use super::alerts::{JEUX, with_voice_channel};
use super::call::{SERVER, chat_channel, in_call, marks_read, salon_item};
use super::call_follow::moved_to_jeux;
use super::{BOB, DISCUSSION, Harness, SALON, channel, message};
use crate::app::intent::Intent;
use crate::app::view::{CenterView, ChatCall};
use crate::servers::ServerId;

/// Channel of the displayed chat and its place relative to the call; `None` without a
/// chat.
fn shown_chat(harness: &Harness) -> Option<(ChannelId, ChatCall)> {
    harness
        .server_view()
        .chat()
        .map(|chat| (chat.id, chat.call))
}

/// R7: the chat of the voice room one is in, opened from the call
/// view, is "in the call"; that of a text room is not.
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

/// R7: call being connected (neither `VoiceJoined` nor voice link
/// established), the room's chat is already "in the call" and the button
/// brings back the call view.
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

/// R7: without a call, the chat of a voice room has no button.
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

/// R7: in a call on another server, the chat of the voice room of the same
/// number is not in the call.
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

/// R7: in the room's call, the chat of another voice room of the same
/// server has no button; moved by an admin (F110) while one is
/// reading the chat of the old room, the button disappears, and the chat of the
/// new room has it.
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

/// R7, F184: the button brings back the call view; messages that
/// arrive afterwards in the room are not marked read as long as the call
/// view hides its chat.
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
