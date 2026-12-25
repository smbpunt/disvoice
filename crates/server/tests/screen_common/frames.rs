//! Fake frames of the screen relay tests, and what a client counts of them.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use disvoice_protocol::h264::{NalKind, SliceStart, Sps, nal_units};
use disvoice_protocol::{UserId, VideoKind, VideoVersion, ViewMark};
use str0m::media::Mid;

use super::gaps::Packets;

/// Frames received from `sharer`.
pub fn frames_from(stats: &Stats, sharer: UserId) -> usize {
    stats
        .frames
        .iter()
        .filter(|frame| frame.sharer == sharer.get())
        .count()
}

/// Start of the header of the fake frames.
const VIDEO_MAGIC: &[u8; 4] = b"DVV|";

/// Size of a share sound frame (stereo Opus, 128 kbit/s, 20 ms).
pub const AUDIO_BYTES: usize = 320;

/// A fake key frame weighs this many ordinary ones.
pub const KEYFRAME_WEIGHT: u64 = 3;

/// Origin of the instants written in the fake frames.
static ORIGIN: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Now, for a fake frame: microseconds since the origin.
pub(super) fn stamp() -> u64 {
    u64::try_from(ORIGIN.elapsed().as_micros()).unwrap()
}

fn instant(stamp: u64) -> Instant {
    *ORIGIN + Duration::from_micros(stamp)
}

/// What a fake frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Who sends it.
    pub sharer: u64,
    /// Their share or their webcam.
    pub kind: VideoKind,
    pub version: VideoVersion,
    /// Its number in its version.
    pub sequence: u64,
    /// Number of the key frame it builds on: its own for a key frame.
    pub origin: u64,
    /// Before it was sent.
    pub sent: Instant,
}

/// Header of a fake frame sent now, at the start of its slice: sharer,
/// numbers, instant and stream, in ASCII hexadecimal to never imitate a start code (00 00 01).
pub(super) fn video_header(header: &Header) -> Vec<u8> {
    let stream = 2 * u8::from(header.kind == VideoKind::Webcam)
        + u8::from(header.version == VideoVersion::Light);
    let (sharer, sequence, origin) = (header.sharer, header.sequence, header.origin);
    let sent = stamp();
    let mut bytes = VIDEO_MAGIC.to_vec();
    bytes.extend_from_slice(
        format!("{sharer:016x}|{sequence:016x}|{origin:016x}|{sent:016x}|{stream}|").as_bytes(),
    );
    bytes
}

/// Header of a received fake frame, and whether it is a key frame.
pub fn read_video(data: &[u8]) -> Option<(Header, bool)> {
    let start = data.windows(4).position(|window| window == VIDEO_MAGIC)? + 4;
    let text = std::str::from_utf8(data.get(start..start + 70)?).ok()?;
    let mut fields = text.split('|');
    let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
    let (sharer, sequence, origin, sent) = (next()?, next()?, next()?, next()?);
    let (kind, version) = match next()? {
        0 => (VideoKind::Share, VideoVersion::Full),
        1 => (VideoKind::Share, VideoVersion::Light),
        2 => (VideoKind::Webcam, VideoVersion::Full),
        _ => (VideoKind::Webcam, VideoVersion::Light),
    };
    let header = Header {
        sharer,
        kind,
        version,
        sequence,
        origin,
        sent: instant(sent),
    };
    let keyframe = data[..start]
        .windows(4)
        .any(|window| window[..3] == [0, 0, 1] && window[3] & 0x1F == 5);
    Some((header, keyframe))
}

/// What the units of a received frame say, whoever sent it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Units {
    /// Largest size shown according to its SPSs.
    pub size: Option<(u32, u32)>,
    /// One of its SPSs is unreadable.
    pub unreadable: bool,
    /// Its pictures: slices that start at the first macroblock.
    pub pictures: u32,
}

impl Units {
    /// Reads those of this frame.
    pub fn of(frame: &[u8]) -> Self {
        let mut units = Self::default();
        for nal in nal_units(frame) {
            match NalKind::of(nal) {
                Some(NalKind::Sps) => match Sps::read(nal) {
                    Some(sps) => {
                        let (width, height) = units.size.unwrap_or_default();
                        units.size = Some((width.max(sps.shown.0), height.max(sps.shown.1)));
                    }
                    None => units.unreadable = true,
                },
                Some(NalKind::Slice | NalKind::IdrSlice) => {
                    let start = SliceStart::read(nal);
                    let first = start.is_some_and(|start| start.first_macroblock == 0);
                    units.pictures += u32::from(first);
                }
                _ => {}
            }
        }
        units
    }
}

/// Frame received by a viewer.
#[derive(Debug, Clone, Copy)]
pub struct Received {
    /// Sharer who sent it.
    pub sharer: u64,
    /// Their share or their webcam.
    pub kind: VideoKind,
    /// Number of the frame in its version (consecutive at sending).
    pub sequence: u64,
    /// Number of the key frame it builds on.
    pub origin: u64,
    /// Packets that carried it.
    pub packets: Packets,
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
    /// What its units say.
    pub units: Units,
    /// Instant just before it was sent.
    pub sent: Instant,
    /// Instant at which it left the server, as it says in the packets: a
    /// client that is late does not change it.
    pub left: Instant,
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
    /// The packet that carried it.
    pub packets: Packets,
    /// Slot on which it arrived.
    pub slot: u64,
    /// Mark it carries.
    pub mark: Option<ViewMark>,
    /// Instant just before it was sent.
    pub sent: Instant,
    /// Instant at which it left the server, as it says in the packets: a
    /// client that is late does not change it.
    pub left: Instant,
    /// Instant of reception.
    pub at: Instant,
}

/// Fake sound frame of a share.
pub fn sound_frame(sharer: u64, sequence: u64) -> Vec<u8> {
    let mut payload = sharer.to_be_bytes().to_vec();
    payload.extend_from_slice(&sequence.to_be_bytes());
    payload.extend_from_slice(&stamp().to_be_bytes());
    payload.resize(AUDIO_BYTES, 0xA5);
    payload
}

/// Sharer and number of a received fake sound frame, and when it was sent.
pub fn read_sound(data: &[u8]) -> Option<(u64, u64, Instant)> {
    let (sharer, rest) = data.split_first_chunk()?;
    let (sequence, rest) = rest.split_first_chunk()?;
    let sent = u64::from_be_bytes(*rest.first_chunk()?);
    let numbers = [sharer, sequence].map(|bytes| u64::from_be_bytes(*bytes));
    Some((numbers[0], numbers[1], instant(sent)))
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
    /// Datagrams lost by a link too narrow for them.
    pub overflowed: u64,
}

impl Stats {
    /// Bytes that left the server between these instants, and arrived.
    pub fn received_between(&self, from: Instant, to: Instant) -> usize {
        self.frames
            .iter()
            .filter(|frame| frame.left >= from && frame.left < to)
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
