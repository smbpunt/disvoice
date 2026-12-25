//! When a version of an outgoing video encodes, pure logic: the last captured
//! image as soon as the pace allows it, again when a key frame is due, and
//! repeated while nothing moves. A repeat makes up for what was lost on the
//! way: without a new image, neither the server nor the viewer would notice
//! (F468). It also pushes out the image an encoder would have kept.

use std::time::Duration;

use crate::media::pacing::FrameGate;

/// Waits before each repeat of an image asked for: 100 ms after it, 300 ms
/// after it, then every second (T165).
const REPEATS: [Duration; 3] = [
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_secs(1),
];

/// Time left to the encoder to give a key frame before asking it for another:
/// a late encoder first gives the images it still held.
const KEYFRAME_WAIT: Duration = Duration::from_millis(250);

/// Pause after a failure that the next image would only repeat.
const SETBACK: Duration = Duration::from_secs(1);

/// Pause after a first failure: a new encoder often does better.
const FIRST_SETBACK: Duration = Duration::from_millis(100);

/// What to do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Due {
    /// Encode the last captured image.
    Now {
        /// As a key frame.
        keyframe: bool,
        /// It has already been encoded.
        again: bool,
    },
    /// Nothing before this instant, unless something changes.
    At(Duration),
}

/// What an encoding gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Output {
    /// The image given.
    Prompt,
    /// Nothing, or an earlier image: the one given is still in the encoder.
    Late,
}

/// Encoding rhythm of a version. The instants are those of the common clock.
#[derive(Debug, Default)]
pub(super) struct Cadence {
    gate: FrameGate,
    /// Last encoding: its instant and the number of its image.
    last: Option<(Duration, u64)>,
    /// Repeats since the last image asked for.
    repeats: usize,
    /// Key frame asked of the encoder and not given yet.
    asked: Option<Duration>,
    /// Failures since the last encoding.
    failures: u32,
    /// Nothing before this instant, after a failure.
    paused: Duration,
}

impl Cadence {
    /// Another source, or another session: the key frame that was awaited is
    /// no longer the one that is due, and past failures say nothing of it.
    pub(super) fn restart(&mut self) {
        self.asked = None;
        self.repeats = 0;
        self.failures = 0;
        self.paused = Duration::ZERO;
    }

    /// The key frame awaited was given, or lost.
    pub(super) fn keyframe_out(&mut self) {
        self.asked = None;
    }

    /// Is the captured image number `image` to be encoded at `now`, at the
    /// pace of `rate` images per second? `keyframe`: one is due.
    pub(super) fn due(&mut self, image: u64, keyframe: bool, rate: u32, now: Duration) -> Due {
        if now < self.paused {
            return Due::At(self.paused);
        }
        let Some((last, encoded)) = self.last else {
            return self.start(keyframe, false, rate, now);
        };
        let again = encoded == image;
        let awaited = self.asked.is_some_and(|asked| now < asked + KEYFRAME_WAIT);
        let due = if keyframe && !awaited {
            last + Duration::from_secs(1) / rate.max(1)
        } else if again {
            last + REPEATS[self.repeats.min(REPEATS.len() - 1)]
        } else {
            self.gate.opens(rate)
        };
        if now < due {
            return Due::At(due);
        }
        self.start(keyframe && !awaited, again, rate, now)
    }

    fn start(&mut self, keyframe: bool, again: bool, rate: u32, now: Duration) -> Due {
        self.gate.admit(now, rate);
        Due::Now { keyframe, again }
    }

    /// The image number `image` was encoded at `now`.
    pub(super) fn encoded(&mut self, image: u64, keyframe: bool, output: Output, now: Duration) {
        let again = self.last.is_some_and(|(_, encoded)| encoded == image);
        self.repeats = match (keyframe, again, output) {
            (true, _, _) | (false, false, Output::Late) => 0,
            (false, true, _) => self.repeats + 1,
            // It moves: the last image went out, one repeat a second is
            // enough once it stops.
            (false, false, Output::Prompt) => REPEATS.len() - 1,
        };
        self.last = Some((now, image));
        self.failures = 0;
        if keyframe {
            self.asked = Some(now);
        }
    }

    /// The encoder failed. A second failure in a row is not a passing one.
    pub(super) fn failed(&mut self, now: Duration) {
        self.asked = None;
        self.failures += 1;
        let pause = if self.failures == 1 {
            FIRST_SETBACK
        } else {
            SETBACK
        };
        self.paused = now + pause;
    }

    /// The image cannot go out, at any bitrate: another try right away would
    /// do no better.
    pub(super) fn refused(&mut self, now: Duration) {
        self.paused = now + SETBACK;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    const KEY: Due = Due::Now {
        keyframe: true,
        again: false,
    };
    const REPEAT: Due = Due::Now {
        keyframe: false,
        again: true,
    };

    /// F468: a still image asked for goes out at once, then again 100 ms and
    /// 300 ms later, then every second; asked for again, it starts over.
    #[test]
    fn a_still_image_is_repeated_at_100_ms_300_ms_then_every_second() {
        let mut cadence = Cadence::default();
        let mut start = ms(5_000);
        for _ in 0..2 {
            let Due::Now { keyframe: true, .. } = cadence.due(1, true, 30, start) else {
                panic!("asked for: at once");
            };
            cadence.encoded(1, true, Output::Prompt, start);
            cadence.keyframe_out();
            for repeat in [100, 300, 1_300, 2_300] {
                let at = start + ms(repeat);
                assert_eq!(cadence.due(1, false, 30, at - ms(1)), Due::At(at));
                assert_eq!(cadence.due(1, false, 30, at), REPEAT);
                cadence.encoded(1, false, Output::Prompt, at);
            }
            start += ms(3_000);
        }
    }

    /// A captured image waits for the pace, and the newest one is encoded
    /// then: the last one before a source stops is never forgotten.
    #[test]
    fn an_image_early_for_the_pace_waits_for_its_turn() {
        let mut cadence = Cadence::default();
        assert_eq!(cadence.due(1, true, 10, ms(0)), KEY);
        cadence.encoded(1, true, Output::Prompt, ms(0));
        cadence.keyframe_out();
        let new = Due::Now {
            keyframe: false,
            again: false,
        };
        // 10 images per second: the next turn is at 100 ms, less a quarter.
        assert_eq!(cadence.due(2, false, 10, ms(20)), Due::At(ms(75)));
        assert_eq!(cadence.due(3, false, 10, ms(75)), new);
        cadence.encoded(3, false, Output::Prompt, ms(75));
        // Nothing moves any more: one repeat, a second later.
        assert_eq!(cadence.due(3, false, 10, ms(80)), Due::At(ms(1_075)));
    }

    /// A late encoder is not flooded with key frames: the images that follow
    /// push the one asked for out. It is asked again if it never comes.
    #[test]
    fn a_key_frame_still_in_the_encoder_is_not_asked_for_twice() {
        let mut cadence = Cadence::default();
        assert_eq!(cadence.due(1, true, 30, ms(0)), KEY);
        cadence.encoded(1, true, Output::Late, ms(0));
        assert_eq!(cadence.due(1, true, 30, ms(40)), Due::At(ms(100)));
        assert_eq!(cadence.due(1, true, 30, ms(100)), REPEAT);
        cadence.encoded(1, false, Output::Late, ms(100));
        let again = Due::Now {
            keyframe: true,
            again: true,
        };
        assert_eq!(cadence.due(1, true, 30, ms(250)), again);
        // Another source: its key frame does not wait.
        cadence.encoded(1, true, Output::Late, ms(250));
        cadence.restart();
        assert_eq!(cadence.due(2, true, 30, ms(290)), KEY);
    }

    /// A moving image kept by the encoder comes out without waiting a second.
    #[test]
    fn the_last_image_of_a_late_encoder_is_pushed_out_soon() {
        let mut cadence = Cadence::default();
        cadence.encoded(1, false, Output::Prompt, ms(0));
        cadence.encoded(2, false, Output::Late, ms(33));
        assert_eq!(cadence.due(2, false, 30, ms(40)), Due::At(ms(133)));
    }

    #[test]
    fn a_failure_is_not_tried_again_at_the_pace_of_the_images() {
        let mut cadence = Cadence::default();
        cadence.failed(ms(0));
        assert_eq!(cadence.due(1, true, 30, ms(50)), Due::At(ms(100)));
        assert_eq!(cadence.due(2, true, 30, ms(100)), KEY);
        cadence.failed(ms(100));
        assert_eq!(cadence.due(3, true, 30, ms(200)), Due::At(ms(1_100)));
        assert_eq!(cadence.due(9, true, 30, ms(1_100)), KEY);
        cadence.encoded(9, true, Output::Prompt, ms(1_100));
        cadence.keyframe_out();
        cadence.refused(ms(1_100));
        assert_eq!(cadence.due(10, true, 30, ms(1_200)), Due::At(ms(2_100)));
        // Another source does not wait for the pause of the previous one.
        cadence.restart();
        assert_eq!(cadence.due(11, true, 30, ms(1_200)), KEY);
    }
}
