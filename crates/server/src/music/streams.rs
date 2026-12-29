//! Pieces of music asked of the program of a connection, pure logic: what it
//! sends of them is believed only if it was asked for (F547).

use std::collections::HashMap;

use disvoice_protocol::companion::{
    CompanionFailure, MusicBlock, MusicFrameIndex, StreamId, ToCompanion,
};

use super::sound::{Frame, SoundAsk, StreamEvent};

/// The program sent something that nobody asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("sound that was not asked for")]
pub(super) struct Unasked;

/// What the program says of a piece.
#[derive(Debug)]
pub(super) enum Said {
    Opened,
    Block(MusicBlock),
    End(MusicFrameIndex),
    Failed(CompanionFailure),
}

/// What it is worth.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Worth {
    /// Asked for, to be passed on.
    News(StreamEvent),
    /// Asked for, and nobody is to be told.
    Known,
    /// About a piece closed meanwhile.
    Late,
}

/// Frames asked for and not received: their place and their number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Read {
    from: u32,
    count: u32,
}

/// Piece that is open.
#[derive(Debug, Default)]
struct Stream {
    opened: bool,
    reads: Vec<Read>,
    /// Reads asked for that did not say yet that they reach the end.
    may_end: u32,
    /// Rank after the last frame ever asked for.
    asked: u32,
    /// Number of its frames, once it is said.
    end: Option<u32>,
}

/// The pieces of a connection.
#[derive(Debug, Default)]
pub(super) struct Streams {
    open: HashMap<StreamId, Stream>,
    /// First and last pieces opened: their numbers follow each other.
    range: Option<(StreamId, StreamId)>,
}

impl Streams {
    /// Notes what the server asks, and gives the message that asks it.
    pub(super) fn ask(&mut self, ask: SoundAsk) -> ToCompanion {
        match ask {
            SoundAsk::Open { stream, video } => {
                let first = self.range.map_or(stream, |(first, _)| first);
                self.range = Some((first, stream));
                self.open.insert(stream, Stream::default());
                ToCompanion::Open {
                    stream,
                    video_id: video,
                }
            }
            SoundAsk::Read {
                stream,
                from,
                count,
            } => {
                if let Some(open) = self.open.get_mut(&stream) {
                    let (from, count) = (rank(from), count.get() as u32);
                    open.reads.push(Read { from, count });
                    open.may_end += 1;
                    open.asked = open.asked.max(from + count);
                }
                ToCompanion::Read {
                    stream,
                    from,
                    count,
                }
            }
            SoundAsk::Close { stream } => {
                self.open.remove(&stream);
                ToCompanion::Close { stream }
            }
        }
    }

    /// Takes into account what the program says of a piece.
    pub(super) fn hear(&mut self, stream: StreamId, said: Said) -> Result<Worth, Unasked> {
        let Some(open) = self.open.get_mut(&stream) else {
            let was_open =
                |(first, last): (StreamId, StreamId)| (first.0..=last.0).contains(&stream.0);
            return match self.range.is_some_and(was_open) {
                true => Ok(Worth::Late),
                false => Err(Unasked),
            };
        };
        let news = match said {
            Said::Opened if !open.opened => {
                open.opened = true;
                return Ok(Worth::Known);
            }
            Said::Opened => return Err(Unasked),
            Said::Block(block) => open.receive(block)?,
            Said::End(frames) => open.end(rank(frames))?,
            Said::Failed(reason) => {
                self.open.remove(&stream);
                StreamEvent::Failed(reason)
            }
        };
        Ok(Worth::News(news))
    }
}

impl Stream {
    /// These frames answer a read, whole or the next part of it.
    fn receive(&mut self, block: MusicBlock) -> Result<StreamEvent, Unasked> {
        let from = rank(block.from());
        let count = block.frames().len() as u32;
        let answered = |read: &Read| read.from == from && count <= read.count;
        let place = self.reads.iter().position(answered).ok_or(Unasked)?;
        if self.end.is_some_and(|end| from + count > end) {
            return Err(Unasked);
        }
        let read = &mut self.reads[place];
        (read.from, read.count) = (from + count, read.count - count);
        if read.count == 0 {
            self.reads.remove(place);
        }
        let frames = block.into_frames().into_iter().map(Frame::from);
        Ok(StreamEvent::Frames {
            from,
            frames: frames.collect(),
        })
    }

    /// The piece has this many frames: within what was asked for, once per
    /// read at most, and always the same.
    fn end(&mut self, frames: u32) -> Result<StreamEvent, Unasked> {
        let other = self.end.is_some_and(|end| end != frames);
        if other || self.may_end == 0 || frames > self.asked {
            return Err(Unasked);
        }
        self.may_end -= 1;
        self.end = Some(frames);
        self.reads.retain(|read| read.from < frames);
        Ok(StreamEvent::End { frames })
    }
}

/// Its bound is far below 2^32 (`MAX_MUSIC_FRAMES`).
fn rank(index: MusicFrameIndex) -> u32 {
    index.get() as u32
}

#[cfg(test)]
mod tests;
