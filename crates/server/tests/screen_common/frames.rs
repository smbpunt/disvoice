//! Fake frames of the screen relay tests, and what a client counts of them.

use std::time::Instant;

use disvoice_protocol::{UserId, VideoVersion, ViewMark};
use str0m::media::Mid;

/// Frames received from `sharer`.
pub fn frames_from(stats: &Stats, sharer: UserId) -> usize {
    stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == sharer.get())
        .count()
}

/// After each gap in the received frame numbers, the flow resumes
/// with a key frame; returns the number of gaps.
pub fn assert_resumes_on_keyframes(frames: &[Received]) -> usize {
    let mut gaps = 0;
    for pair in frames.windows(2) {
        if pair[1].sequence != pair[0].sequence + 1 {
            gaps += 1;
            assert!(pair[1].keyframe, "resume without key frame: {pair:?}");
        }
    }
    gaps
}

/// Start of the header of the fake frames.
const VIDEO_MAGIC: &[u8; 4] = b"DVV|";

/// Size of a share sound frame (stereo Opus, 128 kbit/s, 20 ms).
const AUDIO_BYTES: usize = 320;

/// Fake H.264 frame (Annex B): SPS, PPS and IDR slice for a key
/// frame, ordinary slice otherwise. The header (sharer, number, version) is
/// written in ASCII hexadecimal to never imitate a start code (00 00 01).
pub fn video_frame(
    sharer: u64,
    sequence: u64,
    version: VideoVersion,
    keyframe: bool,
    size: usize,
) -> Vec<u8> {
    let version = u8::from(version == VideoVersion::Light);
    let mut data = Vec::with_capacity(size);
    if keyframe {
        data.extend_from_slice(&[0, 0, 0, 1, 0x67, b'S', b'P', b'S', b'!']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x68, b'P', b'P', b'S']);
        data.extend_from_slice(&[0, 0, 0, 1, 0x65]);
    } else {
        data.extend_from_slice(&[0, 0, 0, 1, 0x41]);
    }
    data.extend_from_slice(VIDEO_MAGIC);
    data.extend_from_slice(format!("{sharer:016x}|{sequence:016x}|{version}|").as_bytes());
    data.resize(size.max(data.len()), 0x5A);
    data
}

/// Sharer, number and version of a received fake frame, and whether it is a
/// key frame.
pub fn read_video(data: &[u8]) -> Option<(u64, u64, VideoVersion, bool)> {
    let start = data.windows(4).position(|window| window == VIDEO_MAGIC)? + 4;
    let text = std::str::from_utf8(data.get(start..start + 36)?).ok()?;
    let mut fields = text.split('|');
    let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
    let (sharer, sequence) = (next()?, next()?);
    let version = match next()? {
        0 => VideoVersion::Full,
        _ => VideoVersion::Light,
    };
    let keyframe = data[..start]
        .windows(4)
        .any(|window| window[..3] == [0, 0, 1] && window[3] & 0x1F == 5);
    Some((sharer, sequence, version, keyframe))
}

/// Frame received by a viewer.
#[derive(Debug, Clone, Copy)]
pub struct Received {
    /// Sharer who sent it.
    pub sharer: u64,
    /// Number of the frame in its version (consecutive at sending).
    pub sequence: u64,
    /// Version it belongs to.
    pub version: VideoVersion,
    /// Slot on which it arrived.
    pub slot: u64,
    /// Line of the session on which it arrived.
    pub line: Mid,
    /// Mark it carries.
    pub mark: Option<ViewMark>,
    /// Key frame.
    pub keyframe: bool,
    /// Nothing is missing on its slot and its line since a key frame.
    pub decodable: bool,
    /// Size, in bytes.
    pub bytes: usize,
    /// Instant of reception.
    pub at: Instant,
}

/// Sound frame received by a viewer.
#[derive(Debug, Clone, Copy)]
pub struct Sound {
    /// Sharer who sent it.
    pub sharer: u64,
    /// Number of the frame at the sharer (consecutive at sending).
    pub sequence: u64,
    /// Slot on which it arrived.
    pub slot: u64,
    /// Mark it carries.
    pub mark: Option<ViewMark>,
    /// Instant of reception.
    pub at: Instant,
}

/// Fake sound frame of a share.
pub fn sound_frame(sharer: u64, sequence: u64) -> Vec<u8> {
    let mut payload = sharer.to_be_bytes().to_vec();
    payload.extend_from_slice(&sequence.to_be_bytes());
    payload.resize(AUDIO_BYTES, 0xA5);
    payload
}

/// Sharer and number of a received fake sound frame.
pub fn read_sound(data: &[u8]) -> Option<(u64, u64)> {
    let (sharer, rest) = data.split_first_chunk()?;
    let sequence = rest.first_chunk()?;
    Some((u64::from_be_bytes(*sharer), u64::from_be_bytes(*sequence)))
}

impl Stats {
    /// Frames received on this slot.
    pub fn on_slot(&self, slot: u64) -> Vec<Received> {
        let frames = self.frames.iter().filter(|frame| frame.slot == slot);
        frames.copied().collect()
    }
}

/// Counts of a client.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    /// Session established (ICE and DTLS).
    pub connected: bool,
    /// Session closed (end received from the server or ICE lost).
    pub closed: bool,
    /// Frames received (viewer).
    pub frames: Vec<Received>,
    /// Sound frames received (viewer).
    pub audio: Vec<Sound>,
    /// Frames of the full version sent: instant and size (sharer).
    pub sent: Vec<(Instant, usize)>,
    /// Key frame requests received from the server for the full version
    /// (sharer).
    pub keyframe_requests: u64,
    /// The same, for the light version.
    pub light_requests: u64,
    /// Key frames of the full version sent (sharer).
    pub keyframes_sent: u64,
}

impl Stats {
    /// Bytes received between these instants.
    pub fn received_between(&self, from: Instant, to: Instant) -> usize {
        self.frames
            .iter()
            .filter(|frame| frame.at >= from && frame.at < to)
            .map(|frame| frame.bytes)
            .sum()
    }

    /// Bytes sent between these instants.
    pub fn sent_between(&self, from: Instant, to: Instant) -> usize {
        self.sent
            .iter()
            .filter(|(at, _)| *at >= from && *at < to)
            .map(|(_, bytes)| *bytes)
            .sum()
    }
}

/// Frames of a version sent.
#[derive(Debug)]
pub struct Outgoing {
    sequence: u64,
    /// The next one is a key frame.
    pub owes_keyframe: bool,
}

/// A frame ready to go.
pub struct Frame {
    pub sequence: u64,
    pub keyframe: bool,
    pub payload: Vec<u8>,
}

impl Default for Outgoing {
    fn default() -> Self {
        Self {
            sequence: 0,
            owes_keyframe: true,
        }
    }
}

impl Outgoing {
    /// Next frame, of `bytes` bytes; three times more for a key frame.
    pub fn next(&mut self, user: u64, version: VideoVersion, bytes: usize) -> Frame {
        let (sequence, keyframe) = (self.sequence, std::mem::take(&mut self.owes_keyframe));
        self.sequence += 1;
        let size = bytes * if keyframe { 3 } else { 1 };
        Frame {
            sequence,
            keyframe,
            payload: video_frame(user, sequence, version, keyframe, size),
        }
    }
}
