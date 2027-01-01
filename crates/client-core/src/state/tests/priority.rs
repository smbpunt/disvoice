//! Priority speakers of my voice channel (F440) and attenuation of the
//! server (F437, F438).

use disvoice_protocol::{
    PriorityAttenuation, PriorityEvent, PriorityState, SelfVoice, ServerMute, VoiceLeaveReason,
    VoiceState,
};

use super::*;

fn priority(user: u64, channel: u64, state: PriorityState) -> ServerMessage {
    ServerMessage::Priority(PriorityEvent::PrioritySpeakerChanged {
        user_id: id(user),
        channel_id: id(channel),
        state,
    })
}

fn left(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id: id(user),
        channel_id: id(channel),
        reason: VoiceLeaveReason::Left,
    }
}

/// Me (1) and two others (5, 6) in channel 3, both with priority.
fn two_priority_speakers() -> ServerState {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(6, 3));
    state.apply(&joined(1, 3));
    for user in [5, 6] {
        state.apply(&priority(user, 3, PriorityState::Priority));
        assert!(state.is_priority_speaker(id(user)));
    }
    state
}

#[test]
fn priority_follows_the_server() {
    let mut state = two_priority_speakers();
    assert!(!state.is_priority_speaker(id(1)));
    state.apply(&priority(5, 3, PriorityState::Normal));
    assert!(!state.is_priority_speaker(id(5)));
    assert!(state.is_priority_speaker(id(6)));
    // Mine too: the server tells it like that of the others.
    state.apply(&priority(1, 3, PriorityState::Priority));
    assert!(state.is_priority_speaker(id(1)));
}

/// The events that end "speaking" end the priority as well.
#[test]
fn priority_ends_with_the_events_that_end_speaking() {
    let ends = [
        ServerMessage::ServerMuteChanged {
            user_id: id(5),
            state: ServerMute::Muted,
        },
        joined(5, 2),
        left(5, 3),
        ServerMessage::UserDisconnected { user_id: id(5) },
    ];
    for end in ends {
        let mut state = two_priority_speakers();
        state.apply(&end);
        assert!(!state.is_priority_speaker(id(5)), "{end:?}");
        assert!(state.is_priority_speaker(id(6)), "{end:?}");
    }
    let mut state = two_priority_speakers();
    state.apply(&ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1), voice_channel(2, 64)],
    });
    assert!(!state.is_priority_speaker(id(5)));
    assert!(!state.is_priority_speaker(id(6)));
}

/// Once I am elsewhere, the server no longer tells me the end: what I knew
/// is forgotten, and coming back starts from nothing.
#[test]
fn leaving_or_changing_channel_forgets_the_priority_speakers() {
    for departure in [left(1, 3), joined(1, 2)] {
        let mut state = two_priority_speakers();
        state.apply(&departure);
        for user in [5, 6] {
            assert!(!state.is_priority_speaker(id(user)), "{departure:?}");
        }
        state.apply(&joined(1, 3));
        assert!(!state.is_priority_speaker(id(5)), "{departure:?}");
    }
}

/// Only the priority speakers of my channel are kept.
#[test]
fn priority_elsewhere_is_ignored() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    // Out of voice.
    state.apply(&priority(5, 3, PriorityState::Priority));
    assert!(!state.is_priority_speaker(id(5)));
    state.apply(&joined(1, 2));
    // Another channel, then a channel where the user is not.
    state.apply(&priority(5, 3, PriorityState::Priority));
    state.apply(&priority(5, 2, PriorityState::Priority));
    assert!(!state.is_priority_speaker(id(5)));
}

/// Snapshot where I am in voice with these users, muted or not.
fn refreshed(channel: u64, others: &[(u64, ServerMute)]) -> ServerMessage {
    let mut server = voice_welcome().server;
    server.voice_states = [(1, ServerMute::Unmuted)]
        .iter()
        .chain(others)
        .map(|(user, server_mute)| VoiceState {
            user_id: id(*user),
            channel_id: id(channel),
            server_mute: *server_mute,
            self_voice: SelfVoice::Open,
            speech: disvoice_protocol::SpeechRight::Allowed,
        })
        .collect();
    ServerMessage::ViewRefreshed { server }
}

/// The snapshot says nothing of the priority (F440): a refresh while I stay
/// in the channel forgets only those who left it or were muted.
#[test]
fn a_refreshed_view_keeps_the_priority_speakers_of_my_channel() {
    let open = ServerMute::Unmuted;
    let known = |message: ServerMessage| {
        let mut state = two_priority_speakers();
        state.apply(&message);
        [5, 6].map(|user| state.is_priority_speaker(id(user)))
    };
    assert_eq!(known(refreshed(3, &[(5, open), (6, open)])), [true, true]);
    assert_eq!(known(refreshed(3, &[(6, open)])), [false, true]);
    let muted = refreshed(3, &[(5, ServerMute::Muted), (6, open)]);
    assert_eq!(known(muted), [false, true]);
    assert_eq!(known(refreshed(2, &[(5, open), (6, open)])), [false, false]);
}

/// A guest moved into a reserved channel hears of the priority speakers
/// before the refreshed view that shows who is there (F110, F440).
#[test]
fn a_guest_keeps_the_priority_announced_before_the_view() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&joined(1, 3));
    state.apply(&priority(5, 3, PriorityState::Priority));
    state.apply(&refreshed(3, &[(5, ServerMute::Unmuted)]));
    assert!(state.is_priority_speaker(id(5)));
}

#[test]
fn the_attenuation_is_the_one_of_the_server() {
    let percent = |value| PriorityAttenuation::from_percent(value).unwrap();
    let mut welcome = voice_welcome();
    welcome.server.priority_attenuation_percent = percent(30);
    let mut state = ServerState::from_welcome(&welcome);
    assert_eq!(state.priority_attenuation(), percent(30));
    state.apply(&ServerMessage::Priority(
        PriorityEvent::PriorityAttenuationChanged {
            percent: percent(100),
        },
    ));
    assert_eq!(state.priority_attenuation(), percent(100));
    state.apply(&ServerMessage::ViewRefreshed {
        server: voice_welcome().server,
    });
    assert_eq!(state.priority_attenuation(), PriorityAttenuation::DEFAULT);
}
