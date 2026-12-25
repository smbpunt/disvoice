//! What a version of a video weighs on the link of a viewer (F487): pure
//! logic. The bitrate a sender really has is measured, since it depends on
//! their settings and on what they show; as long as a version was never
//! received, its usual bitrate stands for it.

use std::time::{Duration, Instant};

use disvoice_protocol::{VideoKind, VideoVersion};

/// Time over which a bitrate is measured.
const WINDOW: Duration = Duration::from_secs(1);

/// Without a picture for this long, the version was not being sent: what was
/// measured before is kept as it is.
const GAP: Duration = Duration::from_secs(3);

/// What is left of the highest bitrate after each quieter window, in percent:
/// a still screen that moves now and then does not look light at once.
const DECAY_PERCENT: u32 = 90;

/// Weight on the way of 100 bytes of pictures, RTP headers included.
const HEADERS_PERCENT: u64 = 105;

/// Sound of a share, in kbit/s: Opus at 128 and its headers.
pub(crate) const SOUND_KBPS: u32 = 150;

/// Usual weight of a version, in kbit/s: what the client aims at, headers
/// included.
pub(crate) fn usual_kbps(kind: VideoKind, version: VideoVersion) -> u32 {
    match (kind, version) {
        (VideoKind::Share, VideoVersion::Full) => 4_200,
        (VideoKind::Share, VideoVersion::Light) => 850,
        (VideoKind::Webcam, VideoVersion::Full) => 1_600,
        (VideoKind::Webcam, VideoVersion::Light) => 330,
    }
}

/// What a version weighs, in kbit/s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Weight {
    /// Measured on what the sender sent, if they ever did.
    pub(crate) measured: Option<u32>,
    /// What it should be otherwise.
    pub(crate) usual: u32,
}

impl Weight {
    /// What is certain: nothing before a measure.
    pub(crate) fn proven(self) -> u32 {
        self.measured.unwrap_or(0)
    }

    /// Best guess.
    pub(crate) fn likely(self) -> u32 {
        self.measured.unwrap_or(self.usual)
    }
}

/// Pictures received since the start of a window.
#[derive(Debug, Clone, Copy)]
struct Window {
    start: Instant,
    bytes: u64,
    /// Its first key frame was left out.
    keyframe: bool,
}

/// Bitrate of a version, measured on its pictures: the highest lately.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    window: Option<Window>,
    kbps: Option<u32>,
}

impl Meter {
    /// Bitrate, in kbit/s, once a whole window was received.
    pub(crate) fn kbps(&self) -> Option<u32> {
        self.kbps
    }

    /// Counts a picture of `bytes` bytes received at `now`. One key frame per
    /// window is left out: rare and spread by the pacing, it says nothing of
    /// what follows.
    pub(crate) fn count(&mut self, bytes: usize, keyframe: bool, now: Instant) {
        let current = self.window.take().and_then(|window| {
            let elapsed = now.saturating_duration_since(window.start);
            if elapsed < WINDOW {
                return Some(window);
            }
            if elapsed < GAP {
                self.close(window.bytes, elapsed);
            }
            None
        });
        let mut window = current.unwrap_or(Window {
            start: now,
            bytes: 0,
            keyframe: false,
        });
        if keyframe && !window.keyframe {
            window.keyframe = true;
        } else {
            window.bytes += bytes as u64;
        }
        self.window = Some(window);
    }

    fn close(&mut self, bytes: u64, elapsed: Duration) {
        let millis = elapsed.as_millis().max(1);
        // Bits per millisecond are kilobits per second.
        let kbps = u128::from(bytes * 8 * HEADERS_PERCENT / 100) / millis;
        let kbps = u32::try_from(kbps).unwrap_or(u32::MAX);
        let faded = self.kbps.map_or(0, |kbps| kbps / 100 * DECAY_PERCENT);
        self.kbps = Some(kbps.max(faded));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends 30 pictures per second of `bytes` during `seconds`, the first of
    /// each second a key frame ten times larger; returns the end.
    fn send(meter: &mut Meter, bytes: usize, seconds: u32, start: Instant) -> Instant {
        for index in 0..seconds * 30 {
            let now = start + Duration::from_secs(1) * index / 30;
            let keyframe = index % 30 == 0;
            let size = if keyframe { bytes * 10 } else { bytes };
            meter.count(size, keyframe, now);
        }
        start + Duration::from_secs(u64::from(seconds))
    }

    #[test]
    fn the_bitrate_is_that_of_the_ordinary_pictures() {
        let start = Instant::now();
        let mut meter = Meter::default();
        // 5,000 bytes, 29 times per second: 1,160 kbit/s, and the headers.
        let end = send(&mut meter, 5_000, 1, start);
        assert_eq!(meter.kbps(), None, "first second not over");
        meter.count(5_000, false, end);
        assert_eq!(meter.kbps(), Some(1_218));
    }

    /// A version sent as key frames only is not light for all that.
    #[test]
    fn repeated_keyframes_count() {
        let start = Instant::now();
        let mut meter = Meter::default();
        for index in 0..=10 {
            let now = start + Duration::from_millis(100) * index;
            meter.count(10_000, true, now);
        }
        assert_eq!(meter.kbps(), Some(756));
    }

    #[test]
    fn a_quieter_moment_fades_and_a_stop_keeps_what_was_known() {
        let start = Instant::now();
        let mut meter = Meter::default();
        let end = send(&mut meter, 5_000, 3, start);
        let quiet = send(&mut meter, 50, 2, end);
        let faded = meter.kbps().unwrap();
        assert!((1_000..1_218).contains(&faded), "{faded}");
        let quiet = send(&mut meter, 50, 30, quiet);
        let faded = meter.kbps().unwrap();
        assert!(faded < 200, "{faded}");
        // Not sent for a minute, then again.
        meter.count(50, false, quiet + Duration::from_secs(60));
        assert_eq!(meter.kbps(), Some(faded));
    }

    #[test]
    fn a_weight_is_guessed_until_it_is_measured() {
        let usual = usual_kbps(VideoKind::Share, VideoVersion::Full);
        let mut weight = Weight {
            measured: None,
            usual,
        };
        assert_eq!((weight.proven(), weight.likely()), (0, usual));
        weight.measured = Some(900);
        assert_eq!((weight.proven(), weight.likely()), (900, 900));
    }
}
