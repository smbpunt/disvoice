//! Voice: join and leave, a single active channel (F07), who speaks
//! (F25), link state; the audio side is in `voice_audio`.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ClientMessage, ErrorCode, ServerMessage, SpeakingState, SpeechRight};

use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::Command;
use crate::app::intent::Intent;
use crate::app::view::VoiceLinkView;
use crate::audio::CueKind;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, ServerId, VoiceStatus};

pub(super) const A: ServerId = ServerId(1);
pub(super) const B: ServerId = ServerId(2);

/// Two connected servers, the first displayed.
pub(super) fn two_servers() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness.connect(2, "Bravo", Role::Member);
    harness.intent(Intent::SelectServer(A));
    harness
}

fn joined(commands: &[Command]) -> Option<(ServerId, u64)> {
    commands.iter().find_map(|command| match command {
        Command::JoinVoice { server, channel } => Some((*server, channel.get())),
        _ => None,
    })
}

fn speaking_request(commands: &[Command]) -> Option<(ServerId, SpeakingState)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            server,
            message: ClientMessage::SetSpeaking { state },
            ..
        } => Some((*server, *state)),
        _ => None,
    })
}

/// F07: joining a channel of another server replaces the active channel,
/// shown in the call bar and in the server list.
#[test]
fn one_voice_channel_across_servers() {
    let mut harness = two_servers();
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(joined(&commands), Some((A, SALON)));
    let view = harness.view();
    let bar = view.voice.expect("barre vocale");
    assert_eq!((bar.server, bar.place.as_str()), (A, "salon / Alpha"));
    assert_eq!(bar.link, VoiceLinkView::Connecting);
    assert!(view.servers[0].in_voice && !view.servers[1].in_voice);
    // The same channel is not joined twice.
    assert_eq!(
        joined(&harness.intent(Intent::JoinVoice(channel(SALON)))),
        None
    );

    harness.intent(Intent::SelectServer(B));
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(joined(&commands), Some((B, SALON)));
    let view = harness.view();
    assert_eq!(view.voice.expect("barre vocale").server, B);
    assert!(!view.servers[0].in_voice && view.servers[1].in_voice);
    let salon = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    assert!(salon.in_voice && salon.selected);

    // The leaving sound goes out before the audio chain stops (F58).
    assert!(matches!(
        harness.intent(Intent::LeaveVoice).as_slice(),
        [Command::Cue(CueKind::Left), Command::LeaveVoice]
    ));
    assert!(harness.view().voice.is_none());
    assert!(harness.intent(Intent::LeaveVoice).is_empty());
}

fn cues(commands: &[Command]) -> Vec<CueKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Cue(kind) => Some(*kind),
            _ => None,
        })
        .collect()
}

/// F58: presences broadcast by the servers give a sound only
/// for my voice channel of the server where I am.
#[test]
fn cues_follow_my_voice_channel() {
    let mut harness = two_servers();
    let joined = |user, channel_id| ServerMessage::VoiceJoined {
        server_mute: disvoice_protocol::ServerMute::Unmuted,
        user_id: super::user(user),
        channel_id: channel(channel_id),
        self_voice: disvoice_protocol::SelfVoice::Open,
        speech: disvoice_protocol::SpeechRight::Allowed,
        reason: disvoice_protocol::VoiceJoinReason::Joined,
    };
    assert!(cues(&harness.message(A, joined(BOB, SALON))).is_empty());
    let commands = harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(cues(&commands), [CueKind::Joined]);
    assert!(cues(&harness.message(A, joined(ME, SALON))).is_empty());
    assert_eq!(
        cues(&harness.message(A, joined(3, SALON))),
        [CueKind::Joined]
    );
    assert!(cues(&harness.message(B, joined(3, SALON))).is_empty());
    let left = ServerMessage::VoiceLeft {
        user_id: user(3),
        channel_id: channel(SALON),
        reason: disvoice_protocol::VoiceLeaveReason::Left,
    };
    assert_eq!(cues(&harness.message(A, left)), [CueKind::Left]);
}

/// A text channel cannot be joined.
#[test]
fn text_channels_are_not_joined() {
    let mut harness = two_servers();
    assert!(
        harness
            .intent(Intent::JoinVoice(channel(super::DISCUSSION)))
            .is_empty()
    );
}

/// Link state: connecting, connected, reconnecting, refusal.
#[test]
fn voice_link_state_is_visible() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let link = |harness: &Harness| harness.view().voice.map(|bar| bar.link);
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(link(&harness), Some(VoiceLinkView::Connected));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Interrupted(channel(SALON))),
    );
    assert_eq!(link(&harness), Some(VoiceLinkView::Reconnecting));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Refused(channel(SALON), ErrorCode::NotFound)),
    );
    assert!(
        harness
            .view()
            .said()
            .unwrap()
            .contains("Canal vocal refusé")
    );
}

/// Repeated voice failures, server reachable: unreachable audio displayed
/// until the session returns; a server reconnection keeps its
/// own text.
#[test]
fn unreachable_audio_is_explained() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let bar = |harness: &Harness| harness.view().voice.map(|bar| (bar.link, bar.status));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Unreachable(channel(SALON))),
    );
    assert_eq!(
        bar(&harness),
        Some((
            VoiceLinkView::Unreachable,
            "Audio injoignable : vérifiez l'adresse audio du serveur".to_owned()
        ))
    );
    harness.event(
        A,
        ServerEventKind::Status(ConnectionStatus::Reconnecting {
            attempt: 1,
            retry_in: Duration::from_secs(1),
            cause: RetryCause::Lost,
        }),
    );
    assert_eq!(
        bar(&harness),
        Some((
            VoiceLinkView::Reconnecting,
            "Reconnexion au vocal…".to_owned()
        ))
    );
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
    harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(
        bar(&harness),
        Some((VoiceLinkView::Connected, "Vocal connecté".to_owned()))
    );
}

/// F25, F171: the participants of my channel who speak are signalled.
#[test]
fn who_is_speaking() {
    let mut harness = two_servers();
    harness.message(
        A,
        ServerMessage::VoiceJoined {
            server_mute: disvoice_protocol::ServerMute::Unmuted,
            user_id: user(ME),
            channel_id: channel(SALON),
            self_voice: disvoice_protocol::SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
            reason: disvoice_protocol::VoiceJoinReason::Joined,
        },
    );
    harness.message(
        A,
        ServerMessage::SpeakingChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state: SpeakingState::Speaking,
        },
    );
    let participants = |harness: &Harness| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .find(|item| item.id == channel(SALON))
            .expect("salon")
            .participants
    };
    let bob = participants(&harness)
        .into_iter()
        .find(|participant| !participant.me)
        .expect("bob");
    assert!(bob.speaking.is_speaking() && bob.name == "bob");
    assert!(
        participants(&harness)
            .iter()
            .any(|participant| participant.me)
    );
}

/// F25: local voice activation is announced to the active voice's server,
/// and again once the link is established; outside voice, nothing.
#[test]
fn own_speaking_is_announced() {
    let mut harness = two_servers();
    let states = std::mem::take(&mut harness.states);
    assert!(
        harness
            .model
            .speaking_changed(SpeakingState::Speaking, &states)
            .is_empty()
    );
    harness.states = states;
    harness.model.speaking = SpeakingState::Silent;

    harness.intent(Intent::JoinVoice(channel(SALON)));
    let commands = harness
        .model
        .speaking_changed(SpeakingState::Speaking, &harness.states);
    assert_eq!(
        speaking_request(&commands),
        Some((A, SpeakingState::Speaking))
    );
    let commands = harness.event(
        A,
        ServerEventKind::Voice(VoiceStatus::Connected(channel(SALON))),
    );
    assert_eq!(
        speaking_request(&commands),
        Some((A, SpeakingState::Speaking))
    );
}

/// F605: what I say while I may only listen is refused; the right back, it is
/// announced without waiting for my next word. Nothing for someone else, on
/// another server, or while I am silent.
#[test]
fn speech_in_progress_is_announced_once_allowed() {
    let mut harness = two_servers();
    harness.intent(Intent::JoinVoice(channel(SALON)));
    let changed = |user_id, state| ServerMessage::SpeechRightChanged {
        user_id: user(user_id),
        channel_id: channel(SALON),
        state,
    };
    let silent = harness.message(A, changed(ME, SpeechRight::Allowed));
    assert_eq!(speaking_request(&silent), None);
    harness
        .model
        .speaking_changed(SpeakingState::Speaking, &harness.states);
    for (server, who, state, expected) in [
        (A, ME, SpeechRight::ListenOnly, None),
        (A, BOB, SpeechRight::Allowed, None),
        (B, ME, SpeechRight::Allowed, None),
        (
            A,
            ME,
            SpeechRight::Allowed,
            Some((A, SpeakingState::Speaking)),
        ),
    ] {
        let commands = harness.message(server, changed(who, state));
        assert_eq!(speaking_request(&commands), expected, "{who} {state:?}");
    }
}
