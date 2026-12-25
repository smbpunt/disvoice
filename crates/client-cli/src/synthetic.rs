//! Fake frames, verifiable on arrival.
//!
//! - Opus: header (magic, sender, sequence number, send time) then padding
//!   up to the size of a real 20 ms frame at the channel bitrate. Screen
//!   share audio has the same shape.
//! - H.264 (share or webcam): a fake Annex B picture, true SPS and PPS and an
//!   IDR slice for a keyframe, plain slice otherwise, whose header is written as
//!   ASCII so it never imitates a start code (00 00 01).

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use disvoice_protocol::h264::fake_picture_head;
use disvoice_protocol::{Bitrate, UserId, VideoKind, VideoVersion};

/// Magic bytes of fake frames.
const MAGIC: [u8; 4] = *b"DVSY";

/// Header size: magic, sender, sequence number, send time.
const HEADER_BYTES: usize = 4 + 8 + 8 + 8;

/// Size of a 20 ms frame at `bitrate` (at least the header).
pub(crate) fn frame_bytes(bitrate: Bitrate) -> usize {
    let bytes = usize::try_from(bitrate.kbps() * 20 / 8).unwrap_or(HEADER_BYTES);
    bytes.max(HEADER_BYTES)
}

/// Header read from a fake frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Header {
    /// Declared sender.
    pub(crate) sender: u64,
    /// Frame sequence number.
    pub(crate) sequence: u64,
    /// Send time, in microseconds since the Unix epoch.
    pub(crate) sent_at_us: u64,
}

/// Builds a fake frame of `size` bytes.
pub(crate) fn encode(header: Header, size: usize) -> Vec<u8> {
    let mut payload = Vec::with_capacity(size.max(HEADER_BYTES));
    payload.extend_from_slice(&MAGIC);
    payload.extend_from_slice(&header.sender.to_be_bytes());
    payload.extend_from_slice(&header.sequence.to_be_bytes());
    payload.extend_from_slice(&header.sent_at_us.to_be_bytes());
    payload.resize(size.max(HEADER_BYTES), 0x5A);
    payload
}

/// Reads the header of a fake frame; `None` if it is not one.
pub(crate) fn decode(payload: &[u8]) -> Option<Header> {
    let field = |start: usize| -> Option<u64> {
        let bytes: [u8; 8] = payload.get(start..start + 8)?.try_into().ok()?;
        Some(u64::from_be_bytes(bytes))
    };
    if payload.get(..4)? != MAGIC {
        return None;
    }
    Some(Header {
        sender: field(4)?,
        sequence: field(12)?,
        sent_at_us: field(20)?,
    })
}

/// Magic bytes of fake pictures.
const VIDEO_MAGIC: [u8; 4] = *b"DVV|";

/// Length of the ASCII header of a picture: three fields of 16 hexadecimal
/// digits, each followed by a `|`, then the letter of the video.
const VIDEO_HEADER_BYTES: usize = 3 * 17 + 1;

/// What a fake picture says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PictureHeader {
    /// Sender, number in this version of this video, send time.
    pub(crate) header: Header,
    /// Share or webcam.
    pub(crate) kind: VideoKind,
    /// Version of the video.
    pub(crate) version: VideoVersion,
}

/// Every video and version, by the letter that names it in a picture.
const VIDEO_LETTERS: [(char, VideoKind, VideoVersion); 4] = [
    ('S', VideoKind::Share, VideoVersion::Full),
    ('s', VideoKind::Share, VideoVersion::Light),
    ('W', VideoKind::Webcam, VideoVersion::Full),
    ('w', VideoKind::Webcam, VideoVersion::Light),
];

/// Builds a fake H.264 picture of `bytes` bytes (at least its header):
/// a keyframe with this size, true in its SPS since the server reads it
/// (F474), or an ordinary picture.
pub(crate) fn encode_video(
    picture: &PictureHeader,
    keyframe: Option<(u32, u32)>,
    bytes: usize,
) -> Vec<u8> {
    let mut data = fake_picture_head(keyframe);
    data.extend_from_slice(&VIDEO_MAGIC);
    let header = picture.header;
    let letter = VIDEO_LETTERS
        .iter()
        .find(|(_, kind, version)| (*kind, *version) == (picture.kind, picture.version))
        .map_or('?', |(letter, ..)| *letter);
    let fields = format!(
        "{:016x}|{:016x}|{:016x}|{letter}",
        header.sender, header.sequence, header.sent_at_us
    );
    data.extend_from_slice(fields.as_bytes());
    data.resize(bytes.max(data.len()), 0x5A);
    data
}

/// Reads the header of a fake picture, and whether it is a keyframe (IDR
/// slice); `None` if it is not one.
pub(crate) fn decode_video(data: &[u8]) -> Option<(PictureHeader, bool)> {
    let start = data
        .windows(VIDEO_MAGIC.len())
        .position(|window| window == VIDEO_MAGIC)?
        + VIDEO_MAGIC.len();
    let text = std::str::from_utf8(data.get(start..start + VIDEO_HEADER_BYTES)?).ok()?;
    let mut fields = text.split('|');
    let mut next = || u64::from_str_radix(fields.next()?, 16).ok();
    let header = Header {
        sender: next()?,
        sequence: next()?,
        sent_at_us: next()?,
    };
    let letter = fields.next()?;
    let (_, kind, version) = VIDEO_LETTERS
        .into_iter()
        .find(|(known, ..)| letter.starts_with(*known))?;
    let keyframe = data[..start]
        .windows(4)
        .any(|window| window[..3] == [0, 0, 1] && window[3] & 0x1F == 5);
    let picture = PictureHeader {
        header,
        kind,
        version,
    };
    Some((picture, keyframe))
}

/// Reception counts for one speaker.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SpeakerStats {
    /// Frames received.
    pub(crate) frames: u64,
    /// Frames whose declared sender is not the announced speaker.
    pub(crate) misattributed: u64,
    /// Frames missing according to sequence numbers (loss or reordering).
    pub(crate) missing: u64,
    /// Sum of delivery delays, in microseconds.
    pub(crate) delay_sum_us: u64,
    last_sequence: Option<u64>,
}

impl SpeakerStats {
    /// Mean delivery delay (same clock: local measurement only).
    pub(crate) fn mean_delay_ms(&self) -> Option<u64> {
        self.delay_sum_us
            .checked_div(self.frames)
            .map(|us| us / 1000)
    }
}

/// Current time in microseconds since the Unix epoch (clock shared by
/// sender and receiver when they run on the same machine).
pub(crate) fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX)
        })
}

/// Reception counts, per speaker.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    speakers: BTreeMap<UserId, SpeakerStats>,
}

impl Tally {
    /// Records a frame received from `speaker` at time `now_us`.
    pub(crate) fn record(&mut self, speaker: UserId, payload: &[u8], now_us: u64) {
        let stats = self.speakers.entry(speaker).or_default();
        stats.frames += 1;
        let Some(header) = decode(payload) else {
            stats.misattributed += 1;
            return;
        };
        if header.sender != speaker.get() {
            stats.misattributed += 1;
        }
        if let Some(last) = stats.last_sequence
            && header.sequence > last + 1
        {
            stats.missing += header.sequence - last - 1;
        }
        stats.last_sequence = Some(header.sequence.max(stats.last_sequence.unwrap_or(0)));
        stats.delay_sum_us += now_us.saturating_sub(header.sent_at_us);
    }

    /// Counts per speaker.
    pub(crate) fn speakers(&self) -> impl Iterator<Item = (&UserId, &SpeakerStats)> {
        self.speakers.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_size_matches_the_channel_bitrate() {
        assert_eq!(frame_bytes(Bitrate::from_kbps(64).unwrap()), 160);
        assert_eq!(frame_bytes(Bitrate::from_kbps(128).unwrap()), 320);
    }

    #[test]
    fn header_round_trips() {
        let header = Header {
            sender: 7,
            sequence: 42,
            sent_at_us: 1_000,
        };
        let payload = encode(header, 160);
        assert_eq!(payload.len(), 160);
        assert_eq!(decode(&payload), Some(header));
        assert_eq!(decode(b"autre chose"), None);
    }

    #[test]
    fn video_header_round_trips_without_start_codes() {
        let header = Header {
            sender: 7,
            sequence: 1 << 40,
            sent_at_us: 123_456,
        };
        let picture = |(_, kind, version)| PictureHeader {
            header,
            kind,
            version,
        };
        // Three start codes in the keyframe, a single one otherwise.
        let starts = |data: &[u8]| data.windows(3).filter(|w| *w == [0, 0, 1]).count();
        for video in VIDEO_LETTERS.map(picture) {
            let key = encode_video(&video, Some((1280, 720)), 3000);
            assert_eq!((key.len(), starts(&key)), (3000, 3));
            assert_eq!(decode_video(&key), Some((video, true)));
            let delta = encode_video(&video, None, 10);
            assert_eq!(starts(&delta), 1);
            assert_eq!(decode_video(&delta), Some((video, false)));
        }
        assert_eq!(decode_video(b"pas une image"), None);
    }

    #[test]
    fn tally_counts_gaps_and_misattribution() {
        let alice = UserId::new(7).unwrap();
        let frame = |sender, sequence| {
            encode(
                Header {
                    sender,
                    sequence,
                    sent_at_us: 100_000,
                },
                64,
            )
        };
        let mut tally = Tally::default();
        tally.record(alice, &frame(7, 0), 110_000);
        tally.record(alice, &frame(7, 3), 130_000);
        tally.record(alice, &frame(8, 4), 130_000);
        let (_, stats) = tally.speakers().next().unwrap();
        assert_eq!(stats.frames, 3);
        assert_eq!(stats.missing, 2);
        assert_eq!(stats.misattributed, 1);
        assert_eq!(stats.mean_delay_ms(), Some(23));
    }
}
