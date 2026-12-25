//! Holes in what a client received: what the server decided, apart from what
//! the network lost.
//!
//! The server numbers the packets that it relays one after the other: a frame
//! that it refuses, or that it never received, leaves no hole in these numbers.
//! A frame that it relayed and that got lost on its way to the client (a
//! loaded machine empties its sockets too late) leaves one, large enough for
//! all its packets. Any hole that the packets do not explain in full is held
//! against the server.

use std::ops::RangeInclusive;

use super::frames::{KEYFRAME_WEIGHT, Received, Sound};

/// Numbers (RTP) of the packets that carried a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Packets {
    pub first: u64,
    pub last: u64,
}

impl Packets {
    /// Those of this range.
    pub(super) fn of<N: std::ops::Deref<Target = u64>>(range: &RangeInclusive<N>) -> Self {
        Self {
            first: **range.start(),
            last: **range.end(),
        }
    }

    fn count(self) -> u64 {
        self.last - self.first + 1
    }

    /// Packets sent after `previous` and before these, that never came.
    fn lost_since(self, previous: Self) -> u64 {
        self.first.saturating_sub(previous.last + 1)
    }
}

/// Packets of an ordinary frame, judging by this one.
fn ordinary(frame: &Received) -> u64 {
    match frame.keyframe {
        true => (frame.packets.count() / KEYFRAME_WEIGHT).max(1),
        false => frame.packets.count(),
    }
}

/// Were all the frames from number `first` to `after`, excluded, relayed after
/// `before` then lost by the network? Only if as many packets are missing.
fn lost_on_the_way(before: &Received, after: &Received, first: u64) -> bool {
    let stream = |frame: &Received| (frame.line, frame.sharer, frame.kind, frame.version);
    let Some(frames @ 1..) = after.sequence.checked_sub(first) else {
        return false;
    };
    let each = ordinary(before).min(ordinary(after));
    let mut packets = frames * each;
    if (first..after.sequence).contains(&after.origin) {
        // At least: the last packet of a frame may be almost empty.
        packets += (KEYFRAME_WEIGHT - 1) * (each - 1);
    }
    stream(before) == stream(after) && after.packets.lost_since(before.packets) >= packets
}

/// After each frame that the server did not relay, the flow resumes with a key
/// frame; returns the number of such gaps. Those of the network, which the
/// server does not know of, do not count.
pub fn assert_resumes_on_keyframes(frames: &[Received]) -> usize {
    let mut gaps = 0;
    for pair in frames.windows(2) {
        let [before, after] = [&pair[0], &pair[1]];
        let next = before.sequence + 1;
        if after.sequence == next {
            continue;
        }
        gaps += usize::from(!lost_on_the_way(before, after, next));
        // Its key frame may have been lost too: the server then relayed all
        // that follows it.
        let resumed = next.max(after.origin);
        assert!(
            after.keyframe || lost_on_the_way(before, after, resumed),
            "resume without key frame: {pair:?}"
        );
    }
    gaps
}

/// The server relayed every frame between the first and the last of these.
pub fn assert_unbroken(frames: &[Received]) {
    for pair in frames.windows(2) {
        let next = pair[0].sequence + 1;
        assert!(
            pair[1].sequence == next || lost_on_the_way(&pair[0], &pair[1], next),
            "not relayed: {pair:?}"
        );
    }
}

/// The same, from a key frame on.
pub fn assert_unbroken_from_keyframe(frames: &[Received]) {
    assert!(frames[0].keyframe, "{:?}", frames[0]);
    assert_unbroken(frames);
}

/// The server relayed every sound frame between the first and the last of
/// these; each fits in one packet.
pub fn assert_sound_unbroken(sounds: &[Sound]) {
    for pair in sounds.windows(2) {
        let missing = pair[1].sequence.checked_sub(pair[0].sequence + 1);
        let lost = pair[1].packets.lost_since(pair[0].packets);
        assert!(
            missing.is_some_and(|missing| missing <= lost),
            "not relayed: {pair:?}"
        );
    }
}
