//! The sound of the pieces, from the fake program: frames that say which
//! video they are of, and their rank.

use std::collections::HashMap;

use disvoice_protocol::companion::{
    FromCompanion, MusicBlock, MusicFrame, MusicFrameIndex, StreamId, ToCompanion,
};
use tokio_tungstenite::tungstenite::Message;

use super::{Program, lasts, text};

/// First byte of the frames: Opus, 20 ms, stereo, one frame per packet.
pub const TOC: u8 = 0xFC;

/// Size of a frame at 128 kbit/s.
const MUSIC_BYTES: usize = 320;

/// Frame `rank` of the piece `mark`.
pub fn sound_frame(mark: u8, rank: u32) -> Vec<u8> {
    let mut bytes = vec![TOC, mark];
    bytes.extend(rank.to_be_bytes());
    bytes.resize(MUSIC_BYTES, 0x5A);
    bytes
}

/// Piece and rank of a frame, if it is one of [`sound_frame`].
pub fn sound_marks(frame: &[u8]) -> Option<(u8, u32)> {
    match frame {
        [TOC, mark, rank @ ..] if frame.len() == MUSIC_BYTES => {
            Some((*mark, u32::from_be_bytes(rank[..4].try_into().ok()?)))
        }
        _ => None,
    }
}

/// Block of these frames of the piece `mark`, as it is sent.
pub fn sound_block(stream: StreamId, mark: u8, (from, count): (u32, u32)) -> Message {
    let frames = (from..from + count).map(|rank| MusicFrame::new(sound_frame(mark, rank)).unwrap());
    let from = MusicFrameIndex::new(from.into()).unwrap();
    let block = MusicBlock::new(stream, from, frames.collect()).unwrap();
    Message::binary(block.encode())
}

/// Block written by hand, that no check went through.
pub fn raw_block(stream: StreamId, from: u32, frames: &[&[u8]]) -> Message {
    let mut bytes = [stream.0.to_be_bytes(), from.to_be_bytes()].concat();
    for frame in frames {
        bytes.extend((frame.len() as u16).to_be_bytes());
        bytes.extend(*frame);
    }
    Message::binary(bytes)
}

impl Program {
    /// Answers everything by itself until the server leaves: each video lasts
    /// ten minutes, and its frames carry the last digit of its identifier.
    pub async fn serve(mut self) {
        let mut marks = HashMap::new();
        while let Some(message) = self.any().await {
            match message {
                ToCompanion::Describe {
                    request_id,
                    video_id,
                } => {
                    let described = FromCompanion::Described {
                        request_id,
                        title: text(video_id.as_str()),
                        duration_ms: lasts(600),
                    };
                    self.send(&described).await;
                }
                ToCompanion::Open { stream, video_id } => {
                    let digit = video_id.as_str().as_bytes()[10] - b'0';
                    marks.insert(stream, digit);
                    self.opened(stream).await;
                }
                ToCompanion::Read {
                    stream,
                    from,
                    count,
                } => {
                    let range = (from.get() as u32, count.get() as u32);
                    self.play(stream, marks[&stream], range).await;
                }
                ToCompanion::Close { .. } => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// Reads `open`, of the next piece.
    pub async fn asked_open(&mut self) -> StreamId {
        match self.next_sound().await {
            ToCompanion::Open { stream, .. } => stream,
            other => panic!("open expected: {other:?}"),
        }
    }

    /// Reads `read` of this piece: first frame, how many.
    pub async fn asked_read(&mut self, of: StreamId) -> (u32, u32) {
        match self.next_sound().await {
            ToCompanion::Read {
                stream,
                from,
                count,
            } => {
                assert_eq!(stream, of);
                (from.get() as u32, count.get() as u32)
            }
            other => panic!("read expected: {other:?}"),
        }
    }

    /// Reads `open` and the reads of the ten seconds in advance, says that the
    /// piece is open, and answers nothing else.
    pub async fn prepare(&mut self, from: u32) -> StreamId {
        let stream = self.asked_open().await;
        for block in 0..10 {
            assert_eq!(self.asked_read(stream).await, (from + block * 50, 50));
        }
        self.opened(stream).await;
        stream
    }

    pub async fn opened(&mut self, stream: StreamId) {
        let duration_ms = lasts(600);
        self.send(&FromCompanion::Opened {
            stream,
            duration_ms,
        })
        .await;
    }

    /// Sends frames of the piece `mark`.
    pub async fn play(&mut self, stream: StreamId, mark: u8, range: (u32, u32)) {
        self.send_raw(sound_block(stream, mark, range)).await;
    }

    pub async fn end(&mut self, stream: StreamId, frames: u32) {
        let frames = MusicFrameIndex::new(frames.into()).unwrap();
        self.send(&FromCompanion::End { stream, frames }).await;
    }
}
