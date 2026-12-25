//! What a synthetic sender sends: each version of its videos at its own pace,
//! only while someone receives it (F468), and the sound of its share. Pure
//! logic.

use std::time::{Duration, Instant};

use disvoice_protocol::{UserId, VideoKind, VideoVersion};

use crate::synthetic::{self, Header, PictureHeader};

/// A keyframe weighs as much as three ordinary pictures.
const KEYFRAME_FACTOR: usize = 3;

/// Interval between two sounds.
const SOUND_INTERVAL: Duration = Duration::from_millis(20);

/// Version of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Track {
    /// Size of its pictures.
    pub(crate) size: (u32, u32),
    /// Pictures per second.
    pub(crate) fps: u32,
    /// Bitrate of its ordinary pictures, in kbit/s.
    pub(crate) kbps: u32,
}

/// Video that a client can send; that of a share comes with its sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Source {
    /// Share or webcam.
    pub(crate) kind: VideoKind,
    /// Full version.
    pub(crate) full: Track,
    /// Light version.
    pub(crate) light: Track,
}

/// Instants at which something regular leaves. What a late machine kept from
/// sending in time is skipped, not sent in a burst: like an encoder.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pace {
    interval: Duration,
    next: Option<Instant>,
}

impl Pace {
    pub(super) fn sound() -> Self {
        Self::every(SOUND_INTERVAL)
    }

    fn every(interval: Duration) -> Self {
        Self {
            interval,
            next: None,
        }
    }

    /// Runs from `now`, or stops; does nothing if it already does.
    fn run(&mut self, on: bool, now: Instant) {
        self.next = on.then(|| self.next.unwrap_or(now));
    }

    /// Next departure; `None` when stopped.
    fn deadline(&self) -> Option<Instant> {
        self.next
    }

    /// Is something to leave at `now`? The next one is then set.
    fn take(&mut self, now: Instant) -> bool {
        let Some(due) = self.next.filter(|due| *due <= now) else {
            return false;
        };
        let next = due + self.interval;
        self.next = Some(if next < now {
            now + self.interval
        } else {
            next
        });
        true
    }
}

/// A version being sent, or ready to be.
#[derive(Debug)]
pub(super) struct Outgoing {
    pub(super) kind: VideoKind,
    pub(super) version: VideoVersion,
    track: Track,
    pace: Pace,
    sequence: u64,
    owes_keyframe: bool,
}

/// A picture ready to leave.
pub(super) struct Departure {
    pub(super) payload: Vec<u8>,
    pub(super) keyframe: bool,
}

impl Outgoing {
    /// Both versions of `source`, sent to nobody yet.
    pub(super) fn both(source: &Source) -> [Self; 2] {
        let versions = [
            (VideoVersion::Full, source.full),
            (VideoVersion::Light, source.light),
        ];
        versions.map(|(version, track)| Self {
            kind: source.kind,
            version,
            track,
            pace: Pace::every(Duration::from_secs(1) / track.fps.max(1)),
            sequence: 0,
            owes_keyframe: true,
        })
    }

    /// Someone receives it, or nobody does any more; it starts again from a
    /// keyframe.
    pub(super) fn want(&mut self, wanted: bool, now: Instant) {
        self.owes_keyframe |= !wanted;
        self.pace.run(wanted, now);
    }

    /// The next picture is a keyframe.
    pub(super) fn owe_keyframe(&mut self) {
        self.owes_keyframe = true;
    }

    /// Bitrate it takes now, in kbit/s.
    pub(super) fn kbps(&self) -> u32 {
        self.pace.deadline().map_or(0, |_| self.track.kbps)
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.pace.deadline()
    }

    /// Picture of `user` to send at `now`.
    pub(super) fn take(&mut self, user: UserId, now: Instant) -> Option<Departure> {
        if !self.pace.take(now) {
            return None;
        }
        let keyframe = self.owes_keyframe.then_some(self.track.size);
        let bits = self.track.kbps * 1_000 / self.track.fps.max(1);
        let ordinary = usize::try_from(bits / 8).unwrap_or(usize::MAX);
        let bytes = match keyframe {
            Some(_) => ordinary.saturating_mul(KEYFRAME_FACTOR),
            None => ordinary,
        };
        let picture = PictureHeader {
            header: header(user, self.sequence),
            kind: self.kind,
            version: self.version,
        };
        Some(Departure {
            payload: synthetic::encode_video(&picture, keyframe, bytes),
            keyframe: keyframe.is_some(),
        })
    }

    /// The picture just taken did leave.
    pub(super) fn left(&mut self) {
        self.sequence += 1;
        self.owes_keyframe = false;
    }
}

/// Sound of a share: stereo Opus at 128 kbit/s, 20 ms frames.
#[derive(Debug)]
pub(super) struct Sound {
    pace: Pace,
    sequence: u64,
}

impl Sound {
    const BYTES: usize = 128_000 / 8 / 50;

    pub(super) fn new() -> Self {
        Self {
            pace: Pace::sound(),
            sequence: 0,
        }
    }

    pub(super) fn want(&mut self, wanted: bool, now: Instant) {
        self.pace.run(wanted, now);
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.pace.deadline()
    }

    /// Frame of `user` to send at `now`.
    pub(super) fn take(&mut self, user: UserId, now: Instant) -> Option<Vec<u8>> {
        if !self.pace.take(now) {
            return None;
        }
        self.sequence += 1;
        let header = header(user, self.sequence);
        Some(synthetic::encode(header, Self::BYTES))
    }
}

fn header(user: UserId, sequence: u64) -> Header {
    Header {
        sender: user.get(),
        sequence,
        sent_at_us: synthetic::now_us(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Track = Track {
        size: (640, 360),
        fps: 10,
        kbps: 800,
    };

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// F468: nothing leaves as long as nobody receives it; wanted, each
    /// version keeps its pace and starts from a keyframe, again after a stop.
    #[test]
    fn a_version_leaves_only_while_it_is_wanted() {
        let user = UserId::new(4).unwrap();
        let start = Instant::now();
        let source = Source {
            kind: VideoKind::Webcam,
            full: Track { fps: 30, ..LIGHT },
            light: LIGHT,
        };
        let [full, mut light] = Outgoing::both(&source);
        assert_eq!((full.kbps(), full.deadline()), (0, None));
        assert!(light.take(user, start).is_none());

        light.want(true, start);
        assert_eq!(light.kbps(), 800);
        let first = light.take(user, start).unwrap();
        assert!(first.keyframe);
        assert_eq!(first.payload.len(), 30_000);
        light.left();
        assert!(light.take(user, at(start, 99)).is_none());
        let second = light.take(user, at(start, 100)).unwrap();
        assert!(!second.keyframe);
        assert_eq!(second.payload.len(), 10_000);
        let (picture, _) = synthetic::decode_video(&second.payload).unwrap();
        assert_eq!((picture.header.sender, picture.header.sequence), (4, 1));
        assert_eq!(picture.version, VideoVersion::Light);
        light.left();
        // Wanted once more: the pace does not start over.
        light.want(true, at(start, 150));
        assert_eq!(light.deadline(), Some(at(start, 200)));
        // Late by three pictures: one leaves, not three.
        assert!(light.take(user, at(start, 520)).is_some());
        assert!(light.take(user, at(start, 520)).is_none());

        light.want(false, at(start, 600));
        assert!(light.take(user, at(start, 900)).is_none());
        light.want(true, at(start, 900));
        assert!(light.take(user, at(start, 900)).unwrap().keyframe);
    }
}
