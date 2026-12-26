//! Whole, cut, hostile and random files (F551). None is a real one.

use disvoice_protocol::companion::{MusicBlockError, MusicFrame};

use super::{Demuxer, LARGEST_READ, WebmError};
use crate::made::*;

/// Most bytes the demuxer may keep between two calls.
const KEPT: usize = LARGEST_READ as usize + 12;

/// Frames of a file given in pieces of `size` bytes, and how it ended.
fn read_by(file: &[u8], size: usize) -> (Vec<MusicFrame>, Result<(), WebmError>) {
    let mut demuxer = Demuxer::new();
    let mut frames = Vec::new();
    for bytes in file.chunks(size) {
        if let Err(error) = demuxer.push(bytes, &mut frames) {
            return (frames, Err(error));
        }
        assert!(demuxer.pending.len() <= KEPT);
        assert!(demuxer.entered.len() <= 4);
    }
    (frames, demuxer.finish())
}

fn read(file: &[u8]) -> (Vec<MusicFrame>, Result<(), WebmError>) {
    read_by(file, 4096)
}

/// Why a file is refused.
fn refusal(file: &[u8]) -> WebmError {
    let whole = read(file).1.unwrap_err();
    assert_eq!(read_by(file, 1).1, Err(whole), "byte by byte");
    whole
}

/// File whose segment holds this, of known size.
fn segment(body: &[u8]) -> Vec<u8> {
    [file_header(), element(SEGMENT, body)].concat()
}

/// File with a good track, then this.
fn after_the_track(body: &[u8]) -> Vec<u8> {
    segment(&[&opus_tracks(), body].concat())
}

/// File whose only cluster holds this.
fn in_a_cluster(body: &[u8]) -> Vec<u8> {
    after_the_track(&element(CLUSTER, body))
}

fn numbers(frames: &[MusicFrame]) -> Vec<u32> {
    frames.iter().map(|f| number(f.as_bytes())).collect()
}

#[test]
fn a_whole_file_gives_its_frames_in_order() {
    let file = file(1_234);
    let (frames, end) = read(&file);
    assert_eq!(end, Ok(()));
    assert_eq!(numbers(&frames), (0..1_234).collect::<Vec<_>>());
    assert_eq!(frames[77].as_bytes(), frame(77));
    for size in [1, 7, 1_000, file.len()] {
        assert_eq!(read_by(&file, size), (frames.clone(), Ok(())), "{size}");
    }
}

/// Segment and clusters that do not say their size, as a live recorder
/// writes them.
#[test]
fn unknown_sizes_are_followed() {
    let clusters = [
        open(CLUSTER, &cluster(0..3)),
        open(CLUSTER, &cluster(3..5)),
        element(CUES, &[1; 30]),
        open(CLUSTER, &cluster(5..6)),
    ];
    let body = [before_the_sound(), clusters.concat()].concat();
    for file in [
        [file_header(), open(SEGMENT, &body)].concat(),
        segment(&body),
    ] {
        let (frames, end) = read(&file);
        assert_eq!((numbers(&frames), end), ((0..6).collect(), Ok(())));
    }
}

/// Wherever it is cut, the frames before the cut are given, and the file is
/// not taken for a whole one.
#[test]
fn a_cut_file_gives_its_first_frames_only() {
    let file = file(40);
    let (frames, _) = read(&file);
    for length in 0..file.len() {
        let (some, end) = read(&file[..length]);
        assert_eq!(end, Err(WebmError::Truncated), "{length}");
        assert_eq!(some, frames[..some.len()], "{length}");
        assert!(some.len() < frames.len() || length > file.len() - 15);
    }
}

#[test]
fn only_webm_is_read() {
    let webm = file_header();
    let other = element(EBML, &element(DOC_TYPE, b"matroska"));
    let nameless = element(EBML, &element(VOID, &[0; 5]));
    let rest = &file(3)[webm.len()..];
    for file in [
        b"<html>403</html>".to_vec(),
        rest.to_vec(),
        [&other, rest].concat(),
        [&nameless, rest].concat(),
        [&webm, &webm, rest].concat(),
        [&file(3), &webm[..]].concat(),
        [webm.as_slice(), &open(SEGMENT, &webm)].concat(),
        [webm.as_slice(), &open(SEGMENT, rest)].concat(),
    ] {
        assert!(matches!(refusal(&file), WebmError::Malformed(_)));
    }
}

#[test]
fn only_one_plain_opus_track_is_read() {
    let good = track(2, b"A_OPUS", &opus_head(2, 0));
    let sound = element(CLUSTER, &cluster(0..2));
    let with = |tracks: &[u8]| segment(&[&element(TRACKS, tracks), &sound[..]].concat());
    assert_eq!(read(&with(&good)).1, Ok(()));
    let mono = track(2, b"A_OPUS\0\0", &opus_head(1, 0));
    assert_eq!(read(&with(&mono)).1, Ok(()));
    for tracks in [
        vec![],
        [good.as_slice(), &good].concat(),
        track(1, b"A_OPUS", &opus_head(2, 0)),
        track(2, b"A_VORBIS", &opus_head(2, 0)),
        track(2, b"A_OPUS/2", &opus_head(2, 0)),
        // Surround: a packet is then more than one frame.
        track(2, b"A_OPUS", &opus_head(6, 1)),
        track(2, b"A_OPUS", &opus_head(2, 255)),
        track(2, b"A_OPUS", b"OpusHead"),
        track(2, b"A_OPUS", b""),
        element(TRACK, &[]),
        element(TRACK, &element(&[0x86], &[b'A'; 5_000])),
    ] {
        assert_eq!(refusal(&with(&tracks)), WebmError::NotOpus);
    }
    // The sound before its track.
    let early = segment(&[&sound, &opus_tracks()[..]].concat());
    assert_eq!(refusal(&early), WebmError::NotOpus);
    let encoded = element(TRACK, &element(&[0x6d, 0x80], &[0; 4]));
    let encoded = refusal(&with(&encoded));
    assert_eq!(encoded, WebmError::Unsupported("encoded track"));
}

/// F547: the rules on the frames are those of the protocol.
#[test]
fn frames_that_cannot_be_relayed_are_refused() {
    let with = |frame: &[u8]| in_a_cluster(&element(SIMPLE_BLOCK, &block(frame)));
    let mut large = frame(0);
    large.resize(1_000, 0);
    assert_eq!(read(&with(&large)).1, Ok(()));
    for size in [0, 1_001, 1_007] {
        large.resize(size, 0);
        let refused = WebmError::Frame(MusicBlockError::FrameSize { actual: size });
        assert_eq!(refusal(&with(&large)), refused);
    }
    large.resize(1_008, 0);
    let refused = WebmError::Unsupported("block too large");
    assert_eq!(refusal(&with(&large)), refused);
    // 10 ms, then twice 20 ms.
    for first in [30 << 3, TWENTY_MS | 1] {
        let refused = WebmError::Frame(MusicBlockError::FrameDuration);
        assert_eq!(refusal(&with(&[first, 0])), refused);
    }
}

#[test]
fn hostile_blocks_are_refused() {
    let with = |block: &[u8]| in_a_cluster(&element(SIMPLE_BLOCK, block));
    for short in [&[][..], &[0x81], &[0x81, 0], &[0x81, 0, 0], &[0x40]] {
        assert_eq!(refusal(&with(short)), WebmError::Malformed("block"));
    }
    for lacing in [0b010, 0b100, 0b110] {
        let laced = with(&[0x81, 0, 0, lacing, 1, TWENTY_MS]);
        let refused = WebmError::Unsupported("several frames in a block");
        assert_eq!(refusal(&laced), refused);
    }
    for other in [0x82, 0xff] {
        let other = with(&[other, 0, 0, 0, TWENTY_MS]);
        let refused = WebmError::Unsupported("block of another track");
        assert_eq!(refusal(&other), refused);
    }
}

/// Sizes that lie: nothing is reserved nor kept for them.
#[test]
fn announced_sizes_are_not_believed() {
    const HUGE: &[u8] = &[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe];
    // Beyond the end of the parent.
    for id in [VOID, CLUSTER, TRACKS] {
        let file = after_the_track(&[id, HUGE].concat());
        let refused = WebmError::Malformed("larger than its parent");
        assert_eq!(refusal(&file), refused);
    }
    // In a segment without a size, it lasts until the end of the file.
    let body = [&opus_tracks(), VOID, HUGE, &[0; 100_000][..]].concat();
    let file = [file_header(), open(SEGMENT, &body)].concat();
    assert_eq!(refusal(&file), WebmError::Truncated);
    let body = [&opus_tracks()[..], &open(CLUSTER, SIMPLE_BLOCK), HUGE].concat();
    let file = [file_header(), open(SEGMENT, &body)].concat();
    assert_eq!(refusal(&file), WebmError::Unsupported("block too large"));
    // Only a segment and a cluster may leave it out.
    for id in [VOID, TRACKS, SIMPLE_BLOCK] {
        let file = [file_header(), open(SEGMENT, &open(id, &[0; 9]))].concat();
        assert!(matches!(refusal(&file), WebmError::Malformed(_)));
    }
}

/// Elements nested in themselves, and empty ones by the thousand.
#[test]
fn nesting_and_repetition_cost_nothing() {
    for id in [CLUSTER, GROUP, TRACKS, TRACK, INFO, VOID, EBML, SEGMENT] {
        let nested = open(id, &[]).repeat(50_000);
        let file = [file_header(), open(SEGMENT, &nested)].concat();
        // Whatever the answer: bounded, and without a panic.
        let _ = read(&file);
        let _ = read(&nested);
    }
    let empty = element(CLUSTER, &[]).repeat(50_000);
    let (frames, end) = read(&after_the_track(&empty));
    assert_eq!((frames.len(), end), (0, Ok(())));
}

/// Small generator, always the same numbers.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }
}

/// Pieces that open, nest, close or lie.
const PARTS: &[&[u8]] = &[
    EBML,
    DOC_TYPE,
    SEGMENT,
    INFO,
    TRACKS,
    TRACK,
    CLUSTER,
    CUES,
    TIMESTAMP,
    SIMPLE_BLOCK,
    GROUP,
    BLOCK,
    VOID,
    UNKNOWN,
    &[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe],
    &[0x80],
    &[0x81],
    &[0x00],
];

fn damage(random: &mut Random, file: &mut Vec<u8>) {
    let at = random.below(file.len());
    match random.below(6) {
        0 => file[at] ^= 1 << random.below(8),
        1 => file[at] = random.next() as u8,
        2 => file.truncate(at),
        3 => {
            let part = PARTS[random.below(PARTS.len())];
            file.splice(at..at, part.iter().copied());
        }
        4 => {
            let end = (at + random.below(300)).min(file.len());
            file.drain(at..end);
        }
        _ => {
            let end = (at + random.below(300)).min(file.len());
            let copy = file[at..end].to_vec();
            let to = random.below(file.len());
            file.splice(to..to, copy);
        }
    }
    file.push(0);
}

/// F547, F551: no byte makes it panic, keep much, or give a frame that the
/// protocol refuses. The seeds are fixed.
#[test]
fn random_files_are_read_without_a_panic() {
    let mut random = Random(0x5bd1_e995_1234_5678);
    let good = file(30);
    for _ in 0..4_000 {
        let mut damaged = good.clone();
        for _ in 0..=random.below(4) {
            damage(&mut random, &mut damaged);
        }
        let size = 1 + random.below(3_000);
        let (frames, _) = read_by(&damaged, size);
        assert!(frames.len() <= damaged.len());
    }
    // Known elements in any order, then noise.
    for _ in 0..4_000 {
        let mut noise = if random.below(2) == 0 {
            good[..random.below(good.len())].to_vec()
        } else {
            Vec::new()
        };
        for _ in 0..random.below(200) {
            if random.below(3) == 0 {
                noise.push(random.next() as u8);
            } else {
                noise.extend(PARTS[random.below(PARTS.len())]);
            }
        }
        let _ = read_by(&noise, 1 + random.below(500));
    }
}

/// Bytes given after an error change nothing: no panic.
#[test]
fn a_file_given_up_can_still_be_fed() {
    let mut random = Random(42);
    let mut demuxer = Demuxer::new();
    let mut frames = Vec::new();
    for _ in 0..20_000 {
        let part = PARTS[random.below(PARTS.len())];
        let _ = demuxer.push(part, &mut frames);
        assert!(demuxer.pending.len() <= KEPT);
    }
}
