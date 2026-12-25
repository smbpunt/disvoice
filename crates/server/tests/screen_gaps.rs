//! What the checks of the relay tests make of a hole: a frame lost by the
//! network is forgiven, a frame that the server did not relay never is.

mod common;
mod screen_common;
mod voice_common;

use std::panic::catch_unwind;
use std::time::Instant;

use disvoice_protocol::{VideoKind, VideoVersion};
use screen_common::frames::{Received, Sound, Units};
use screen_common::gaps::{
    Packets, assert_resumes_on_keyframes, assert_sound_unbroken, assert_unbroken,
};

/// Packets of an ordinary frame, then of a key frame.
const ORDINARY: u64 = 10;
const KEY: u64 = 30;

/// Frame number `sequence`, built on the key frame number `origin`, whose
/// first packet has this number.
fn frame(sequence: u64, origin: u64, first: u64) -> Received {
    let keyframe = sequence == origin;
    let count = if keyframe { KEY } else { ORDINARY };
    Received {
        sharer: 1,
        kind: VideoKind::Share,
        sequence,
        origin,
        packets: Packets {
            first,
            last: first + count - 1,
        },
        version: VideoVersion::Full,
        slot: 0,
        line: "a".into(),
        mark: None,
        keyframe,
        decodable: true,
        bytes: 0,
        units: Units::default(),
        sent: Instant::now(),
        left: Instant::now(),
        at: Instant::now(),
    }
}

/// Frame 6, whose packets end at 109, then this one.
fn after_six(next: Received) -> [Received; 2] {
    [frame(6, 0, 100), next]
}

/// Gaps of the server found in these frames; `None` if they are refused.
fn gaps(frames: [Received; 2]) -> Option<usize> {
    catch_unwind(|| assert_resumes_on_keyframes(&frames)).ok()
}

fn unbroken(frames: [Received; 2]) -> bool {
    catch_unwind(|| assert_unbroken(&frames)).is_ok()
}

#[test]
fn frames_that_follow_one_another_have_no_gap() {
    let frames = after_six(frame(7, 0, 110));
    assert_eq!(gaps(frames), Some(0));
    assert!(unbroken(frames));
}

/// Frames 7 and 8 were relayed: their twenty packets are missing.
#[test]
fn frames_lost_by_the_network_are_forgiven() {
    let frames = after_six(frame(9, 0, 130));
    assert_eq!(gaps(frames), Some(0));
    assert!(unbroken(frames));
}

/// Frames 7 and 8 were not relayed: the packets follow one another.
#[test]
fn frames_refused_by_the_server_call_for_a_keyframe() {
    let resumed = after_six(frame(9, 0, 110));
    assert_eq!(gaps(resumed), None);
    assert!(!unbroken(resumed));
    let restarted = after_six(frame(9, 9, 110));
    assert_eq!(gaps(restarted), Some(1));
    assert!(!unbroken(restarted), "even with a key frame");
}

/// A loss does not hide a refusal: one packet, or one frame, is not enough.
#[test]
fn a_loss_does_not_excuse_a_refusal() {
    for missing in [1, ORDINARY, 2 * ORDINARY - 1] {
        let frames = after_six(frame(9, 0, 110 + missing));
        assert_eq!(gaps(frames), None, "{missing} packets");
        assert!(!unbroken(frames), "{missing} packets");
    }
    let elsewhere = Received {
        line: "b".into(),
        ..frame(9, 0, 130)
    };
    assert_eq!(gaps(after_six(elsewhere)), None, "other packet numbers");
}

/// Frames 7 and 8 refused; key frame 9, relayed, lost with frame 10.
#[test]
fn a_keyframe_lost_after_a_refusal_is_forgiven() {
    let frames = after_six(frame(11, 9, 110 + KEY + ORDINARY));
    assert_eq!(gaps(frames), Some(1));
    assert!(!unbroken(frames), "7 and 8 are still missing");
    // Refused too, the server resumed at frame 10 without a key frame.
    assert_eq!(gaps(after_six(frame(11, 9, 110 + ORDINARY))), None);
}

#[test]
fn sounds_follow_the_same_rule() {
    let sound = |sequence, packet| Sound {
        sharer: 1,
        sequence,
        packets: Packets {
            first: packet,
            last: packet,
        },
        slot: 0,
        mark: None,
        sent: Instant::now(),
        left: Instant::now(),
        at: Instant::now(),
    };
    let unbroken = |next| catch_unwind(|| assert_sound_unbroken(&[sound(6, 50), next])).is_ok();
    assert!(unbroken(sound(7, 51)));
    assert!(unbroken(sound(9, 53)), "lost by the network");
    assert!(!unbroken(sound(9, 51)), "not relayed");
    assert!(!unbroken(sound(9, 52)), "one of the two not relayed");
}
