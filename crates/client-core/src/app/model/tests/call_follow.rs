//! The call view follows the voice (F181, F184): outside voice, the server
//! goes back to the room's chat, then read; moved by an admin (F110), it
//! shows the new room; as long as it is displayed, the room's hidden chat
//! is never marked read.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    ChannelAudience, ErrorCode, ServerMessage, VoiceJoinReason, VoiceLeaveReason,
};

use super::super::Pane;
use super::alerts::{JEUX, voice_joined, voice_left, with_voice_channel};
use super::call::{SERVER, call, chat_channel, in_call, marks_read, salon_item};
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, message};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::servers::{
    ConnectionStatus, RetryCause, ServerEventKind, ServerId, StopReason, VoiceStatus,
};

/// Bob writes message `id` in room `channel_id`.
fn bob_posts(harness: &mut Harness, id: u64, channel_id: u64) {
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: message(id, channel_id, BOB),
        },
    );
}

fn voice(harness: &mut Harness, status: VoiceStatus) -> Vec<Command> {
    harness.event(SERVER, ServerEventKind::Voice(status))
}

fn pane(harness: &Harness, server: ServerId) -> Option<Pane> {
    harness.model.slot(server).map(|slot| slot.pane)
}

/// The voice room's chat is displayed, and `commands` marks it read.
fn shows_the_voice_chat_read(harness: &Harness, commands: &[Command]) {
    assert!(marks_read(commands), "{commands:?}");
    assert_eq!(chat_channel(harness), Some(channel(SALON)));
    assert_eq!(salon_item(harness).unread, None);
    assert_eq!(pane(harness, SERVER), Some(Pane::Chat));
}

/// In the call, an unread message from bob in the room.
fn in_call_with_unread() -> Harness {
    let mut harness = in_call();
    bob_posts(&mut harness, 40, SALON);
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
    harness
}

/// F07: hanging up shows the room's chat, read.
#[test]
fn leaving_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.intent(Intent::LeaveVoice);
    let commands = voice(&mut harness, VoiceStatus::Left);
    shows_the_voice_chat_read(&harness, &commands);
}

/// Room refused by the server: the room's chat, read.
#[test]
fn a_refused_voice_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.states.voice = None;
    let refused = VoiceStatus::Refused(channel(SALON), ErrorCode::NotFound);
    let commands = voice(&mut harness, refused);
    shows_the_voice_chat_read(&harness, &commands);
}

/// F111: removed from voice by an admin, the room's chat, read.
#[test]
fn removed_by_an_admin_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.states.voice = None;
    let mut commands = harness.message(SERVER, voice_left(ME, SALON, VoiceLeaveReason::Removed));
    commands.extend(voice(&mut harness, VoiceStatus::Left));
    shows_the_voice_chat_read(&harness, &commands);
}

/// F07: voice joined on another server, the first goes back to its
/// chat, read as soon as one returns to it.
#[test]
fn voice_on_another_server_brings_back_the_chat() {
    let mut harness = in_call_with_unread();
    harness.connect_in_background(2, "Deux", Role::Member);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(harness.states.voice, Some((ServerId(2), channel(SALON))));
    voice(&mut harness, VoiceStatus::Left);
    assert_eq!(pane(&harness, SERVER), Some(Pane::Chat));
    let commands = harness.intent(Intent::SelectServer(SERVER));
    shows_the_voice_chat_read(&harness, &commands);
}

/// F134: kicked then reconnected, the server shows the room's chat,
/// read.
#[test]
fn a_kick_then_reconnection_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.states.voice = None;
    let kicked = ConnectionStatus::Stopped(StopReason::Kicked);
    harness.event(SERVER, ServerEventKind::Status(kicked));
    assert_eq!(pane(&harness, SERVER), Some(Pane::Chat));
    harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected));
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    shows_the_voice_chat_read(&harness, &commands);
}

/// Moved to "jeux" by an admin: voice session reopened, as
/// the manager reports it.
pub(super) fn moved_to_jeux(harness: &mut Harness) -> Vec<Command> {
    harness.states.voice = Some((SERVER, channel(JEUX)));
    let moved = ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    };
    let mut commands = harness.message(SERVER, moved);
    commands.extend(voice(harness, VoiceStatus::Joining(channel(JEUX))));
    commands.extend(harness.message(SERVER, voice_left(ME, SALON, VoiceLeaveReason::Moved)));
    commands.extend(harness.message(SERVER, voice_joined(ME, JEUX, VoiceJoinReason::Moved)));
    commands.extend(voice(harness, VoiceStatus::Connected(channel(JEUX))));
    commands
}

/// F110: moved during the call view, it shows the new room;
/// neither the old nor the new chat is marked read.
#[test]
fn a_move_by_an_admin_is_followed_by_the_call_view() {
    let mut harness = in_call_with_unread();
    with_voice_channel(&mut harness, ChannelAudience::default());
    bob_posts(&mut harness, 41, JEUX);
    let commands = moved_to_jeux(&mut harness);
    assert!(!marks_read(&commands), "{commands:?}");
    assert_eq!(call(&harness).map(|call| call.channel), Some(channel(JEUX)));
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
    let state = harness.states.servers.get(&SERVER).expect("serveur");
    assert_eq!(state.unread(channel(JEUX)), 1);
}

/// F110: moved while a chat is displayed, the chat stays and the
/// call bar names the new room.
#[test]
fn a_move_keeps_the_shown_chat() {
    let mut harness = in_call();
    with_voice_channel(&mut harness, ChannelAudience::default());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    moved_to_jeux(&mut harness);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    let place = harness.view().call.expect("call bar").place;
    assert_eq!(place.as_deref(), Some("jeux / Les Veilleurs"));
}

/// F181: joining a room that has unreads shows the call view without
/// reading its chat, even before the voice is established.
#[test]
fn joining_keeps_the_voice_chat_unread() {
    let mut harness = Harness::new();
    harness.connect(1, "Les Veilleurs", Role::Member);
    bob_posts(&mut harness, 40, SALON);
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert!(!marks_read(&commands), "{commands:?}");
    assert!(call(&harness).is_some());
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}

/// F166: the call bar brings back the call view without reading the hidden chat.
#[test]
fn the_call_bar_keeps_the_voice_chat_unread() {
    let mut harness = in_call();
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    bob_posts(&mut harness, 40, SALON);
    let commands = harness.intent(Intent::OpenCall);
    assert!(!marks_read(&commands), "{commands:?}");
    assert!(call(&harness).is_some());
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}

/// F184: coming back to the server, on its call view, does not read the
/// hidden chat.
#[test]
fn coming_back_to_the_server_keeps_the_voice_chat_unread() {
    let mut harness = in_call_with_unread();
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::SelectServer(SERVER));
    assert!(!marks_read(&commands), "{commands:?}");
    assert!(call(&harness).is_some());
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}

/// Reconnection during the call: the call view stays, the hidden chat
/// is not read.
#[test]
fn a_reconnection_keeps_the_call_and_the_voice_chat_unread() {
    let mut harness = in_call_with_unread();
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    let mut commands = harness.event(SERVER, ServerEventKind::Status(cut));
    commands.extend(voice(
        &mut harness,
        VoiceStatus::Interrupted(channel(SALON)),
    ));
    commands.extend(harness.event(SERVER, ServerEventKind::Status(ConnectionStatus::Connected)));
    commands.extend(harness.event(SERVER, ServerEventKind::Synchronized));
    commands.extend(voice(&mut harness, VoiceStatus::Joining(channel(SALON))));
    commands.extend(voice(&mut harness, VoiceStatus::Connected(channel(SALON))));
    assert!(!marks_read(&commands), "{commands:?}");
    assert!(call(&harness).is_some());
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}
