//! F547: the frames of music, checked byte by byte.

use super::*;

/// First byte of a CELT frame of 20 ms, stereo: what YouTube serves.
const TWENTY_MS: u8 = (31 << 3) | 0b100;

/// Frame of `size` bytes, 20 ms long.
fn frame(size: usize) -> Vec<u8> {
    let mut bytes = vec![0xaa; size];
    bytes[0] = TWENTY_MS;
    bytes
}

fn block(from: u64, sizes: &[usize]) -> MusicBlock {
    let frames = sizes
        .iter()
        .map(|size| MusicFrame::new(frame(*size)).unwrap())
        .collect();
    MusicBlock::new(StreamId(3), MusicFrameIndex::new(from).unwrap(), frames).unwrap()
}

/// Binary message written by hand: header, then these frames.
fn message(from: u32, frames: &[&[u8]]) -> Vec<u8> {
    let mut message = vec![0, 0, 0, 3];
    message.extend(from.to_be_bytes());
    for frame in frames {
        message.extend(u16::try_from(frame.len()).unwrap().to_be_bytes());
        message.extend(*frame);
    }
    message
}

#[test]
fn a_block_has_this_layout() {
    let block = block(258, &[1, 3]);
    let written = [
        [0, 0, 0, 3].as_slice(),
        &[0, 0, 1, 2],
        &[0, 1, TWENTY_MS],
        &[0, 3, TWENTY_MS, 0xaa, 0xaa],
    ]
    .concat();
    assert_eq!(block.encode(), written);
    let read = MusicBlock::decode(&written).unwrap();
    assert_eq!(read, block);
    assert_eq!((read.stream(), read.from().get()), (StreamId(3), 258));
    assert_eq!(read.frames()[1].as_bytes(), frame(3));
    let sizes = read.into_frames().into_iter().map(|f| f.into_bytes().len());
    assert_eq!(sizes.collect::<Vec<_>>(), [1, 3]);
}

/// One second of the largest frames makes the heaviest block.
#[test]
fn the_heaviest_block_fits_in_a_frame() {
    let heaviest = block(MAX_MUSIC_FRAMES - 50, &[MAX_MUSIC_FRAME_BYTES; 50]);
    let written = heaviest.encode();
    assert_eq!(written.len(), 8 + 50 * 1_002);
    assert!(written.len() <= MAX_FRAME_BYTES);
    assert_eq!(MusicBlock::decode(&written), Ok(heaviest));
}

/// Wherever the message is cut, it is refused, or gives whole frames only.
#[test]
fn a_cut_block_is_refused() {
    let whole = block(0, &[2, 5, 3]).encode();
    // The cuts that fall right after a frame.
    let clean = [8 + 4, 8 + 4 + 7];
    for length in 0..whole.len() {
        let read = MusicBlock::decode(&whole[..length]);
        if length == 8 {
            assert_eq!(read, Err(MusicBlockError::FrameCount { actual: 0 }));
        } else if clean.contains(&length) {
            assert!(read.is_ok(), "{length}");
        } else {
            assert_eq!(read, Err(MusicBlockError::Truncated), "{length}");
        }
    }
    let mut longer = whole.clone();
    longer.push(0);
    assert_eq!(MusicBlock::decode(&longer), Err(MusicBlockError::Truncated));
}

/// The announced length is never believed: nothing is reserved for it.
#[test]
fn a_length_beyond_the_message_is_refused() {
    let mut message = message(0, &[]);
    message.extend([0xff, 0xff, TWENTY_MS]);
    assert_eq!(
        MusicBlock::decode(&message),
        Err(MusicBlockError::Truncated)
    );
}

#[test]
fn hostile_frames_are_refused() {
    let read = |frame: &[u8]| MusicBlock::decode(&message(0, &[frame]));
    assert!(read(&frame(1)).is_ok() && read(&frame(1_000)).is_ok());
    for size in [0, 1_001, 65_535] {
        let mut bytes = vec![0; size];
        if let Some(first) = bytes.first_mut() {
            *first = TWENTY_MS;
        }
        let expected = Err(MusicBlockError::FrameSize { actual: size });
        assert_eq!(read(&bytes), expected);
    }
    // 10 ms, 60 ms, twice 20 ms, no count: none is a frame of 20 ms.
    for bytes in [
        &[30 << 3][..],
        &[3 << 3],
        &[TWENTY_MS | 1],
        &[TWENTY_MS | 3],
    ] {
        assert_eq!(read(bytes), Err(MusicBlockError::FrameDuration));
    }
    // Twice 10 ms, in one packet, is 20 ms.
    assert!(read(&[(30 << 3) | 1, 0]).is_ok());
    // One wrong frame refuses the whole block.
    let mixed = message(0, &[&frame(4), &[0]]);
    assert_eq!(
        MusicBlock::decode(&mixed),
        Err(MusicBlockError::FrameDuration)
    );
}

#[test]
fn the_number_and_the_place_of_the_frames_are_bounded() {
    let one = frame(1);
    let read = |from: u64, count: usize| {
        MusicBlock::decode(&message(u32::try_from(from).unwrap(), &vec![&*one; count]))
    };
    assert!(read(0, 50).is_ok());
    assert_eq!(read(0, 51), Err(MusicBlockError::FrameCount { actual: 51 }));
    assert_eq!(read(0, 0), Err(MusicBlockError::FrameCount { actual: 0 }));
    assert!(read(MAX_MUSIC_FRAMES - 1, 1).is_ok());
    for (from, count) in [
        (MAX_MUSIC_FRAMES, 1),
        (MAX_MUSIC_FRAMES - 1, 2),
        (MAX_MUSIC_FRAMES + 1, 1),
        (u64::from(u32::MAX), 1),
    ] {
        assert_eq!(read(from, count), Err(MusicBlockError::TooFar), "{from}");
    }
}
