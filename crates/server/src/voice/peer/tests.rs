//! The session of a participant who stays while others come and go,
//! negotiated with a real str0m client, without network.

mod arrivals;
mod listener;

use super::*;

/// F108: the voice of a muted user is dropped before the relay.
#[test]
fn muted_frames_are_dropped_before_relay() {
    assert!(admits_frame(false, true, 100));
    assert!(!admits_frame(true, true, 100));
    assert!(!admits_frame(false, false, 100));
    assert!(!admits_frame(false, true, MAX_FRAME_BYTES + 1));
}
