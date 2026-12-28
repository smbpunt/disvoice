//! Who speaks in my voice channel (F25, F171): told by the server to those
//! present only, forgotten as soon as it would no longer tell the silence.

use disvoice_protocol::{ServerMute, SpeakingState, VoiceLeaveReason};

use super::*;

const START: SpeakingState = SpeakingState::Speaking;
const STOP: SpeakingState = SpeakingState::Silent;

fn speaks(user: u64, channel: u64, state: SpeakingState) -> ServerMessage {
    ServerMessage::SpeakingChanged {
        user_id: id(user),
        channel_id: id(channel),
        state,
    }
}

fn left(user: u64, channel: u64) -> ServerMessage {
    ServerMessage::VoiceLeft {
        user_id: id(user),
        channel_id: id(channel),
        reason: VoiceLeaveReason::Left,
    }
}

fn speaking(state: &ServerState) -> Vec<u64> {
    [1, 5, 6]
        .into_iter()
        .filter(|user| state.is_speaking(id(*user)))
        .collect()
}

/// Me (1) and two others (5, 6) in channel 3, all speaking.
fn all_speaking() -> ServerState {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&joined(6, 3));
    state.apply(&joined(1, 3));
    for user in [1, 5, 6] {
        state.apply(&speaks(user, 3, START));
    }
    assert_eq!(speaking(&state), [1, 5, 6]);
    state
}

#[test]
fn speaking_state_is_tracked() {
    let mut state = all_speaking();
    state.apply(&speaks(5, 3, STOP));
    assert_eq!(speaking(&state), [1, 6]);
    state.apply(&speaks(5, 3, START));
    assert_eq!(speaking(&state), [1, 5, 6]);
}

/// The departure of a speaker, their mute or their disconnection is enough:
/// no `silent` follows.
#[test]
fn a_departure_ends_the_sentence_of_the_speaker_alone() {
    let ends = [
        joined(5, 2),
        joined(5, 3),
        left(5, 3),
        ServerMessage::UserDisconnected { user_id: id(5) },
        ServerMessage::ServerMuteChanged {
            user_id: id(5),
            state: ServerMute::Muted,
        },
    ];
    for end in ends {
        let mut state = all_speaking();
        state.apply(&end);
        assert_eq!(speaking(&state), [1, 6], "{end:?}");
    }
}

/// X78: gone in the middle of a sentence, I will not be told its end. No
/// ring stays lit, not even once back.
#[test]
fn nobody_speaks_any_more_once_i_am_gone() {
    let deleted = ServerMessage::LayoutChanged {
        categories: Vec::new(),
        channels: vec![channel(1), voice_channel(2, 64)],
    };
    for departure in [left(1, 3), joined(1, 2), deleted] {
        let mut state = all_speaking();
        state.apply(&departure);
        assert!(speaking(&state).is_empty(), "{departure:?}");
        state.apply(&joined(1, 3));
        assert!(speaking(&state).is_empty(), "{departure:?}");
    }
    let mut state = all_speaking();
    state.session_lost();
    assert!(speaking(&state).is_empty());
}

/// A late message about the channel I left, or about someone who is
/// elsewhere, lights nothing.
#[test]
fn who_speaks_elsewhere_is_ignored() {
    let mut state = ServerState::from_welcome(&voice_welcome());
    state.apply(&speaks(5, 3, START));
    assert!(speaking(&state).is_empty(), "out of voice");
    state.apply(&joined(1, 2));
    state.apply(&speaks(5, 3, START));
    state.apply(&speaks(5, 2, START));
    assert!(speaking(&state).is_empty());
}

/// `view_refreshed` does not say who speaks: the server tells it afterwards,
/// a silence missed meanwhile leaves nothing lit.
#[test]
fn a_refreshed_view_waits_for_the_server_to_tell_again() {
    let mut state = all_speaking();
    let mut server = voice_welcome().server;
    server.voice_states.push(disvoice_protocol::VoiceState {
        user_id: id(1),
        ..server.voice_states[0]
    });
    state.apply(&ServerMessage::ViewRefreshed { server });
    assert!(speaking(&state).is_empty());
    state.apply(&speaks(5, 3, START));
    assert_eq!(speaking(&state), [5]);
}

/// A guest moved into a reserved channel hears of who speaks there before
/// the refreshed view that shows who is in it (F110).
#[test]
fn a_guest_is_told_who_speaks_before_seeing_who_is_there() {
    let mut state = ServerState::from_welcome(&welcome());
    state.apply(&joined(1, 3));
    state.apply(&speaks(5, 3, START));
    assert_eq!(speaking(&state), [5]);
}
