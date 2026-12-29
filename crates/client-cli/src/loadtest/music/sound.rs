//! Fake frames of music: Opus for whoever relays them, and what they are for
//! whoever receives them.

use anyhow::ensure;
use disvoice_protocol::companion::{MusicBlock, MusicFrame, MusicFrameIndex, StreamId};

/// First byte of an Opus packet of one stereo frame of 20 ms.
const TOC: u8 = 0xFC;

/// Marker of the fake frames.
const MAGIC: [u8; 4] = *b"DVMU";

/// Size of a frame of 128 kbit/s, what YouTube serves.
const BYTES: usize = 320;

/// What a frame says of itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    /// Number of its piece in the playlist.
    pub(super) piece: u32,
    /// Its rank there.
    pub(super) rank: u32,
}

fn encode(mark: Mark) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(BYTES);
    bytes.push(TOC);
    bytes.extend(MAGIC);
    bytes.extend(mark.piece.to_be_bytes());
    bytes.extend(mark.rank.to_be_bytes());
    bytes.resize(BYTES, 0x5A);
    bytes
}

/// Reads what a frame says; `None`: it is not one of these, or not whole.
pub(super) fn decode(frame: &[u8]) -> Option<Mark> {
    let number = |from: usize| {
        let bytes = frame.get(from..from + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    };
    let whole = frame.len() == BYTES && frame.get(1..5)? == MAGIC;
    whole.then_some(Mark {
        piece: number(5)?,
        rank: number(9)?,
    })
}

/// Block of the frames `from` to `to` of a piece.
pub(super) fn block(
    stream: StreamId,
    piece: u32,
    (from, to): (u32, u32),
) -> anyhow::Result<Vec<u8>> {
    ensure!(from < to, "a block without frames");
    let frames = (from..to).map(|rank| MusicFrame::new(encode(Mark { piece, rank })));
    let from = MusicFrameIndex::new(from.into())?;
    let frames = frames.collect::<Result<_, _>>()?;
    Ok(MusicBlock::new(stream, from, frames)?.encode())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A frame, for the tests of what is received.
    pub(in crate::loadtest::music) fn bytes(mark: Mark) -> Vec<u8> {
        encode(mark)
    }

    #[test]
    fn a_frame_says_what_it_is() {
        let block = block(StreamId(3), 12, (49, 99)).unwrap();
        let block = MusicBlock::decode(&block).unwrap();
        let marks = block.frames().iter().map(|frame| decode(frame.as_bytes()));
        let expected = (49..99).map(|rank| Some(Mark { piece: 12, rank }));
        assert!(marks.eq(expected));
        assert_eq!(decode(&encode(Mark { piece: 1, rank: 2 })[1..]), None);
        assert_eq!(decode(&[]), None);
    }
}
