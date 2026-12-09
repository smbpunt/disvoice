//! La vue d'appel suit le vocal (F181, F184) : hors du vocal, le serveur
//! revient au chat du salon, alors lu ; déplacé par un admin (F110), elle
//! montre le nouveau salon ; tant qu'elle est affichée, le chat caché du
//! salon n'est jamais marqué lu.

use std::time::Duration;

use disvoice_protocol::{
    ChannelAudience, ErrorCode, Role, ServerMessage, VoiceJoinReason, VoiceLeaveReason,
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

/// Bob écrit le message `id` dans le salon `channel_id`.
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

/// Le chat du salon vocal est affiché, et `commands` le marque lu.
fn shows_the_voice_chat_read(harness: &Harness, commands: &[Command]) {
    assert!(marks_read(commands), "{commands:?}");
    assert_eq!(chat_channel(harness), Some(channel(SALON)));
    assert_eq!(salon_item(harness).unread, None);
    assert_eq!(pane(harness, SERVER), Some(Pane::Chat));
}

/// Dans l'appel, un message non lu de bob dans le salon.
fn in_call_with_unread() -> Harness {
    let mut harness = in_call();
    bob_posts(&mut harness, 40, SALON);
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
    harness
}

/// F07 : raccrocher montre le chat du salon, lu.
#[test]
fn leaving_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.intent(Intent::LeaveVoice);
    let commands = voice(&mut harness, VoiceStatus::Left);
    shows_the_voice_chat_read(&harness, &commands);
}

/// Salon refusé par le serveur : le chat du salon, lu.
#[test]
fn a_refused_voice_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.states.voice = None;
    let refused = VoiceStatus::Refused(channel(SALON), ErrorCode::NotFound);
    let commands = voice(&mut harness, refused);
    shows_the_voice_chat_read(&harness, &commands);
}

/// F111 : sorti du vocal par un admin, le chat du salon, lu.
#[test]
fn removed_by_an_admin_shows_the_voice_chat_read() {
    let mut harness = in_call_with_unread();
    harness.states.voice = None;
    let mut commands = harness.message(SERVER, voice_left(ME, SALON, VoiceLeaveReason::Removed));
    commands.extend(voice(&mut harness, VoiceStatus::Left));
    shows_the_voice_chat_read(&harness, &commands);
}

/// F07 : le vocal rejoint sur un autre serveur, le premier revient à son
/// chat, lu dès qu'on y retourne.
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

/// F134 : expulsé puis reconnecté, le serveur montre le chat du salon,
/// lu.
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

/// Déplacé dans « jeux » par un admin : session vocale rouverte, comme
/// la rapporte le gestionnaire.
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

/// F110 : déplacé pendant la vue d'appel, elle montre le nouveau salon ;
/// ni l'ancien ni le nouveau chat n'est marqué lu.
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

/// F110 : déplacé pendant qu'un chat est affiché, le chat reste et la
/// barre d'appel nomme le nouveau salon.
#[test]
fn a_move_keeps_the_shown_chat() {
    let mut harness = in_call();
    with_voice_channel(&mut harness, ChannelAudience::default());
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    moved_to_jeux(&mut harness);
    assert_eq!(chat_channel(&harness), Some(channel(DISCUSSION)));
    let place = harness.view().call.expect("barre d'appel").place;
    assert_eq!(place.as_deref(), Some("jeux / Les Veilleurs"));
}

/// F181 : rejoindre un salon qui a des non-lus montre la vue d'appel sans
/// lire son chat, avant même que le vocal soit établi.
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

/// F166 : la barre d'appel ramène la vue d'appel sans lire le chat caché.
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

/// F184 : revenir sur le serveur, sur sa vue d'appel, ne lit pas le chat
/// caché.
#[test]
fn coming_back_to_the_server_keeps_the_voice_chat_unread() {
    let mut harness = in_call_with_unread();
    harness.intent(Intent::OpenHome);
    let commands = harness.intent(Intent::SelectServer(SERVER));
    assert!(!marks_read(&commands), "{commands:?}");
    assert!(call(&harness).is_some());
    assert_eq!(salon_item(&harness).unread.as_deref(), Some("1"));
}

/// Reconnexion pendant l'appel : la vue d'appel reste, le chat caché
/// n'est pas lu.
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
