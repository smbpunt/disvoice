//! WebM files made by hand, for the unit tests and for the others. No real
//! sound is kept in the repository.

/// First byte of a CELT frame of 20 ms, stereo: what YouTube serves.
pub const TWENTY_MS: u8 = (31 << 3) | 0b100;

pub const EBML: &[u8] = &[0x1a, 0x45, 0xdf, 0xa3];
pub const DOC_TYPE: &[u8] = &[0x42, 0x82];
pub const SEGMENT: &[u8] = &[0x18, 0x53, 0x80, 0x67];
pub const INFO: &[u8] = &[0x15, 0x49, 0xa9, 0x66];
pub const TRACKS: &[u8] = &[0x16, 0x54, 0xae, 0x6b];
pub const TRACK: &[u8] = &[0xae];
pub const CLUSTER: &[u8] = &[0x1f, 0x43, 0xb6, 0x75];
pub const CUES: &[u8] = &[0x1c, 0x53, 0xbb, 0x6b];
pub const TIMESTAMP: &[u8] = &[0xe7];
pub const SIMPLE_BLOCK: &[u8] = &[0xa3];
pub const GROUP: &[u8] = &[0xa0];
pub const BLOCK: &[u8] = &[0xa1];
pub const VOID: &[u8] = &[0xec];

/// Header of an element of unknown size.
pub const UNKNOWN: &[u8] = &[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];

/// Element, its size on 8 bytes.
pub fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let size = (body.len() as u64 | 1 << 56).to_be_bytes();
    [id, &size, body].concat()
}

/// Element that does not say where it ends.
pub fn open(id: &[u8], body: &[u8]) -> Vec<u8> {
    [id, UNKNOWN, body].concat()
}

/// Frame `number` of a piece: 20 ms, a size of its own, and its number to be
/// recognised.
pub fn frame(number: u32) -> Vec<u8> {
    let mut frame = vec![TWENTY_MS];
    frame.extend(number.to_be_bytes());
    frame.resize(5 + (number as usize * 37) % 400, 0xaa);
    frame
}

/// Number written in a frame.
pub fn number(frame: &[u8]) -> u32 {
    u32::from_be_bytes(frame[1..5].try_into().unwrap())
}

/// Body of a block of the first track that holds `frame`.
pub fn block(frame: &[u8]) -> Vec<u8> {
    [&[0x81, 0, 0, 0x80], frame].concat()
}

pub fn file_header() -> Vec<u8> {
    element(EBML, &element(DOC_TYPE, b"webm"))
}

/// Header of Opus.
pub fn opus_head(channels: u8, mapping: u8) -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, channels, 0x38, 1, 0x80, 0xbb, 0, 0, 0, 0, mapping]);
    head
}

/// Track of this kind, codec and header.
pub fn track(kind: u8, codec: &[u8], head: &[u8]) -> Vec<u8> {
    let audio = [
        element(&[0xb5], &48_000_f64.to_be_bytes()),
        element(&[0x9f], &[2]),
    ];
    let fields = [
        element(&[0xd7], &[1]),
        element(&[0x73, 0xc5], &[7]),
        element(&[0x83], &[kind]),
        element(&[0x86], codec),
        element(&[0x63, 0xa2], head),
        element(&[0xe1], &audio.concat()),
    ];
    element(TRACK, &fields.concat())
}

pub fn opus_tracks() -> Vec<u8> {
    element(TRACKS, &track(2, b"A_OPUS", &opus_head(2, 0)))
}

/// Everything before the first cluster, as YouTube writes it: information,
/// track, index.
pub fn before_the_sound() -> Vec<u8> {
    let cue = [
        element(&[0xb3], &[0]),
        element(
            &[0xb7],
            &[element(&[0xf7], &[1]), element(&[0xf1], &[0])].concat(),
        ),
    ];
    let cue = element(&[0xbb], &cue.concat());
    let info = [
        element(&[0x2a, 0xd7, 0xb1], &1_000_000_u32.to_be_bytes()),
        element(&[0x4d, 0x80], b"muxer"),
        element(&[0x57, 0x41], b"writer"),
    ];
    [
        element(VOID, &[0; 40]),
        element(INFO, &info.concat()),
        opus_tracks(),
        element(CUES, &cue.repeat(20)),
    ]
    .concat()
}

/// Content of a cluster that holds these frames, the last one in a group.
pub fn cluster(frames: std::ops::Range<u32>) -> Vec<u8> {
    let mut body = element(TIMESTAMP, &[0]);
    let last = frames.end - 1;
    for number in frames {
        let block = block(&frame(number));
        if number == last {
            let padding = element(&[0x75, 0xa2], &[1]);
            let group = [element(BLOCK, &block), padding].concat();
            body.extend(element(GROUP, &group));
        } else {
            body.extend(element(SIMPLE_BLOCK, &block));
        }
    }
    body
}

/// File of `count` frames, in clusters of 10 s.
pub fn file(count: u32) -> Vec<u8> {
    let mut segment = before_the_sound();
    for first in (0..count).step_by(500) {
        let frames = first..count.min(first + 500);
        segment.extend(element(CLUSTER, &cluster(frames)));
    }
    [file_header(), element(SEGMENT, &segment)].concat()
}
