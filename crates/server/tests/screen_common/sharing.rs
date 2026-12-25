//! What the client of the relay tests offers and sends: its part, the
//! versions it shares, and the ways its stream can lie (F474).

use std::time::{Duration, Instant};

use disvoice_protocol::h264::{baseline_sps, fake_picture_head, nal_units};
use disvoice_protocol::{TrackRole, VideoKind, VideoVersion};
use tokio::time::{Interval, MissedTickBehavior};

use super::frames::{Header, KEYFRAME_WEIGHT, video_header};
use super::roles::{sending, slot};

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

/// What a sharer sends: their share, or their webcam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sharing {
    /// Which of the two.
    pub kind: VideoKind,
    /// The full version; its pace is that of the source.
    pub full: Track,
    /// The light version, which takes one picture of the source out of
    /// several, according to its own pace.
    pub light: Option<Track>,
    /// Also sends the share sound.
    pub audio: bool,
    /// Paced like a true client: a key frame asked for goes at once, in
    /// addition to the pace, instead of replacing the next ordinary frame; and
    /// what a late machine kept from sending in time is skipped, not sent all
    /// at once.
    pub honest: bool,
    /// Full version of their webcam, sent along with their share, at its pace.
    pub along: Option<Track>,
}

impl Sharing {
    /// The full version alone, in 1080p.
    pub const fn full(fps: u32, kbps: u32) -> Self {
        Self {
            kind: VideoKind::Share,
            full: Track::new((1920, 1080), fps, kbps),
            light: None,
            audio: false,
            honest: false,
            along: None,
        }
    }

    /// The full version of a webcam alone, in 1080p.
    pub const fn webcam(fps: u32, kbps: u32) -> Self {
        Self {
            kind: VideoKind::Webcam,
            ..Self::full(fps, kbps)
        }
    }

    /// Role of the track of its full version.
    pub(super) fn full_role(&self) -> TrackRole {
        sending(self.kind, VideoVersion::Full)
    }

    /// Versions it sends, each on its track.
    pub(super) fn tracks(&self) -> Vec<(TrackRole, Track)> {
        let light = sending(self.kind, VideoVersion::Light);
        let mut tracks = vec![(self.full_role(), self.full)];
        tracks.extend(self.light.map(|track| (light, track)));
        tracks.extend(self.along.map(|track| (TrackRole::WebcamFull, track)));
        tracks
    }

    /// Those in which the source picture of this rank goes.
    pub(super) fn tracks_at(&self, tick: u64) -> Vec<(TrackRole, Track)> {
        let mut tracks = self.tracks();
        tracks.retain(|(_, track)| {
            let every = u64::from(self.full.fps.div_ceil(track.fps));
            tick.is_multiple_of(every)
        });
        tracks
    }
}

/// Pace of the source of this sharing.
pub(super) fn source_ticks(sharing: Option<Sharing>) -> Interval {
    let fps = sharing.map_or(1, |sharing| sharing.full.fps);
    ticks(sharing, Duration::from_secs(1) / fps)
}

/// Ticks of what this sharing sends at this interval.
pub(super) fn ticks(sharing: Option<Sharing>, interval: Duration) -> Interval {
    let mut ticks = tokio::time::interval(interval);
    if sharing.is_some_and(|sharing| sharing.honest) {
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    }
    ticks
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
    /// Offers a video track for the first webcam slot.
    WebcamViewer,
    /// Offers all that a session can carry (27 lines), and sends nothing.
    Everything,
}

impl Part {
    /// First frame of each version that it can send.
    pub(super) fn outgoing(self) -> Vec<Outgoing> {
        let Self::Sharer { user, .. } = self else {
            return Vec::new();
        };
        let versions = [VideoVersion::Full, VideoVersion::Light];
        [VideoKind::Share, VideoKind::Webcam]
            .into_iter()
            .flat_map(|kind| versions.map(|version| Outgoing::new(user, kind, version)))
            .collect()
    }

    /// Roles of the lines it offers.
    pub(super) fn roles(self) -> Vec<TrackRole> {
        let view = |index| TrackRole::View { slot: slot(index) };
        let sound = |index| TrackRole::ViewAudio { slot: slot(index) };
        match self {
            Self::Sharer { sharing, .. } => {
                let tracks = sharing.tracks().into_iter().map(|(role, _)| role);
                let sound = sharing.audio.then_some(TrackRole::ShareAudio);
                tracks.chain(sound).collect()
            }
            Self::Viewer => vec![view(0), sound(0)],
            Self::WebcamViewer => vec![view(3)],
            Self::WideViewer => (0..3)
                .flat_map(|index| [view(index), sound(index)])
                .collect(),
            Self::Everything => {
                let sent = [
                    TrackRole::ShareFull,
                    TrackRole::ShareLight,
                    TrackRole::WebcamFull,
                    TrackRole::WebcamLight,
                    TrackRole::ShareAudio,
                ];
                let views = (0..19).map(view).chain((0..3).map(sound));
                sent.into_iter().chain(views).collect()
            }
        }
    }
}

/// Frames of a version sent.
#[derive(Debug)]
pub(super) struct Outgoing {
    /// Of the next one.
    header: Header,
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
    /// No frame sent yet by `sharer`.
    pub(super) fn new(sharer: u64, kind: VideoKind, version: VideoVersion) -> Self {
        Self {
            header: Header {
                sharer,
                kind,
                version,
                sequence: 0,
                origin: 0,
                sent: Instant::now(),
            },
            time: 0,
            owes_keyframe: true,
        }
    }

    /// Role of its track.
    pub(super) fn role(&self) -> TrackRole {
        sending(self.header.kind, self.header.version)
    }

    /// Next frame of this version.
    pub(super) fn next(&mut self, track: Track) -> Frame {
        let keyframe = std::mem::take(&mut self.owes_keyframe);
        if keyframe {
            self.header.origin = self.header.sequence;
        }
        let mut payload = head(track, keyframe);
        payload.extend_from_slice(&video_header(&self.header));
        let weight = if keyframe { KEYFRAME_WEIGHT } else { 1 };
        let size = track.frame_bytes() * usize::try_from(weight).unwrap();
        payload.resize(size.max(payload.len()), 0x5A);
        if track.shape == Shape::Doubled {
            payload.extend_from_slice(&fake_picture_head(None));
            payload.resize(payload.len() + 50, 0x5A);
        }
        let time = self.time;
        self.header.sequence += 1;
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
