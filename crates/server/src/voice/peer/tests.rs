//! The session of a participant who stays while others come and go,
//! negotiated with a real str0m client, without network.

mod arrivals;
mod listener;

use super::*;

/// F108: the voice of a muted user is dropped before the relay.
#[test]
fn muted_frames_are_dropped_before_relay() {
    let speech = SpeechRight::Allowed;
    let gate = |muted| Gate { muted, speech };
    assert!(admits_frame(gate(false), true, 100));
    assert!(!admits_frame(gate(true), true, 100));
    assert!(!admits_frame(gate(false), false, 100));
    assert!(!admits_frame(gate(false), true, MAX_FRAME_BYTES + 1));
}

/// F605: whoever only listens is not relayed, muted or not; the right to speak
/// does not lift the cut of a moderator.
#[test]
fn a_frame_needs_the_right_to_speak_and_no_cut() {
    for (speech, muted, relayed) in [
        (SpeechRight::Allowed, false, true),
        (SpeechRight::Allowed, true, false),
        (SpeechRight::ListenOnly, false, false),
        (SpeechRight::ListenOnly, true, false),
    ] {
        assert_eq!(admits_frame(Gate { muted, speech }, true, 100), relayed);
    }
}
