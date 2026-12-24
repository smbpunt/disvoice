//! What the client of the relay tests offers and sends: its part, the
//! versions it shares, and the ways its stream can lie (F474).

use disvoice_protocol::VideoVersion;
use disvoice_protocol::h264::{baseline_sps, fake_picture_head, nal_units};
use str0m::media::{Direction, MediaKind};

use super::frames::video_header;

/// Unit that changes nothing. Between two groups of parameters, it also
/// makes str0m send both of them: it would keep only the last one.
const FILLER: [u8; 5] = [0x06, 0x05, 0x01, 0x5A, 0x80];

/// SPS whose values make no sense.
const ABSURD_SPS: [u8; 13] = [0x67, 66, 0xE0, 31, 0, 0, 3, 0, 0, 3, 0, 0, 3];

/// What the units of a version say, honestly or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Each key frame has its true SPS.
    Honest,
    /// The key frames have neither SPS nor PPS.
    Bare,
    /// The SPS of the key frames is cut short.
    Cut,
    /// The SPS of the key frames makes no sense.
    Absurd,
    /// The SPS of the key frames is repeated, one of this size hidden between
    /// two true ones.
    Repeated((u32, u32)),
    /// The ordinary frames carry an SPS of this size.
    Stray((u32, u32)),
    /// Each frame holds two pictures.
    Doubled,
}

/// A version sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    /// Size of its pictures.
    pub size: (u32, u32),
    /// Pictures per second.
    pub fps: u32,
    /// Bitrate of its ordinary frames (a key frame weighs three times more).
    pub kbps: u32,
    /// What its units say.
    pub shape: Shape,
}

impl Track {
    /// Honest version.
    pub const fn new(size: (u32, u32), fps: u32, kbps: u32) -> Self {
        Self {
            size,
            fps,
            kbps,
            shape: Shape::Honest,
        }
    }

    /// Bytes of an ordinary frame.
    fn frame_bytes(&self) -> usize {
        usize::try_from(self.kbps * 125 / self.fps).unwrap()
    }
}

/// What a sharer sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sharing {
    /// The full version; its pace is that of the source.
    pub full: Track,
    /// The light version, which takes one picture of the source out of
    /// several, according to its own pace.
    pub light: Option<Track>,
    /// Also sends the share sound.
    pub audio: bool,
    /// A key frame asked for goes at once, in addition to the pace, instead
    /// of replacing the next ordinary frame.
    pub extra_keyframes: bool,
}

impl Sharing {
    /// The full version alone, in 1080p.
    pub const fn full(fps: u32, kbps: u32) -> Self {
        Self {
            full: Track::new((1920, 1080), fps, kbps),
            light: None,
            audio: false,
            extra_keyframes: false,
        }
    }

    /// Does the source picture of this rank also go in the light version?
    pub(super) fn light_at(&self, tick: u64) -> Option<Track> {
        let light = self.light?;
        let every = u64::from(self.full.fps.div_ceil(light.fps));
        tick.is_multiple_of(every).then_some(light)
    }
}

/// Role of the client in the `screen` session.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// Sends fake frames and its sound. Key frame at the start, on server
    /// request, and when what it sends changes.
    Sharer {
        /// Identifier of the sharer, written into each frame.
        user: u64,
        /// What they send.
        sharing: Sharing,
    },
    /// Offers a video track and an audio track for reception (first slot).
    Viewer,
    /// The same for the three slots of the shares.
    WideViewer,
    /// Offers all that a session can carry (27 lines), and sends nothing.
    Everything,
}

impl Part {
    /// Tracks it offers.
    pub(super) fn media(self) -> Vec<(MediaKind, Direction)> {
        use Direction::{RecvOnly, SendOnly};
        use MediaKind::{Audio, Video};
        match self {
            Self::Sharer { sharing, .. } => {
                let mut media = vec![(Video, SendOnly)];
                media.extend(sharing.light.map(|_| (Video, SendOnly)));
                media.extend(sharing.audio.then_some((Audio, SendOnly)));
                media
            }
            Self::Viewer => vec![(Video, RecvOnly), (Audio, RecvOnly)],
            Self::WideViewer => [(Video, RecvOnly), (Audio, RecvOnly)].repeat(3),
            Self::Everything => [
                vec![(Video, SendOnly); 4],
                vec![(Audio, SendOnly)],
                vec![(Video, RecvOnly); 19],
                vec![(Audio, RecvOnly); 3],
            ]
            .concat(),
        }
    }
}

/// Frames of a version sent.
#[derive(Debug)]
pub(super) struct Outgoing {
    version: VideoVersion,
    sequence: u64,
    /// Media time of the next one, at 90 kHz.
    time: u64,
    /// The next one is a key frame.
    pub(super) owes_keyframe: bool,
}

/// A frame ready to go.
pub(super) struct Frame {
    /// Media time, at 90 kHz.
    pub(super) time: u64,
    pub(super) keyframe: bool,
    pub(super) payload: Vec<u8>,
}

impl Outgoing {
    pub(super) fn new(version: VideoVersion) -> Self {
        Self {
            version,
            sequence: 0,
            time: 0,
            owes_keyframe: true,
        }
    }

    /// Next frame of this version, sent by `user`.
    pub(super) fn next(&mut self, user: u64, track: Track) -> Frame {
        let keyframe = std::mem::take(&mut self.owes_keyframe);
        let mut payload = head(track, keyframe);
        payload.extend_from_slice(&video_header(user, self.sequence, self.version));
        let size = track.frame_bytes() * if keyframe { 3 } else { 1 };
        payload.resize(size.max(payload.len()), 0x5A);
        if track.shape == Shape::Doubled {
            payload.extend_from_slice(&fake_picture_head(None));
            payload.resize(payload.len() + 50, 0x5A);
        }
        let time = self.time;
        self.sequence += 1;
        self.time += u64::from(90_000 / track.fps);
        Frame {
            time,
            keyframe,
            payload,
        }
    }
}

/// Units of a fake frame, up to the start of its slice.
fn head(track: Track, keyframe: bool) -> Vec<u8> {
    let honest = fake_picture_head(Some(track.size));
    let [sps, pps, idr] = nal_units(&honest)[..] else {
        panic!("an SPS, a PPS and a slice expected");
    };
    match (track.shape, keyframe) {
        (Shape::Bare, true) => annex_b(&[idr]),
        (Shape::Cut, true) => annex_b(&[&sps[..6], pps, idr]),
        (Shape::Absurd, true) => annex_b(&[&ABSURD_SPS, pps, idr]),
        (Shape::Repeated(size), true) => {
            let hidden = baseline_sps(size.0, size.1);
            let (filler, hidden) = (&FILLER[..], &hidden[..]);
            annex_b(&[sps, pps, filler, hidden, pps, filler, sps, pps, idr])
        }
        (Shape::Stray(size), false) => {
            let ordinary = fake_picture_head(None);
            let stray = baseline_sps(size.0, size.1);
            [annex_b(&[&stray, pps]), ordinary].concat()
        }
        (_, true) => honest,
        (_, false) => fake_picture_head(None),
    }
}

/// These units, one after the other.
fn annex_b(units: &[&[u8]]) -> Vec<u8> {
    let framed = units.iter().map(|unit| [&[0, 0, 0, 1], *unit].concat());
    framed.collect::<Vec<_>>().concat()
}
