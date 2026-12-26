//! Opus frames of a WebM file, taken out as its bytes arrive. The file comes
//! from YouTube, so from anyone: this part reads no file, starts nothing and
//! believes no size.
//!
//! What is kept between two calls is bounded: an element is only waited for
//! whole when it is known and small, any other is let go without being kept,
//! whatever size it announces. Elements are nested on a short list, never by
//! recursion, and only the few levels that lead to a frame are entered.

use disvoice_protocol::MAX_MUSIC_FRAME_BYTES;
use disvoice_protocol::companion::{MusicBlockError, MusicFrame};

mod ebml;
mod track;

use track::{Field, Track};

/// Largest element read whole: a frame with its longest header. The other
/// known ones are far smaller.
const LARGEST_READ: u64 = MAX_MUSIC_FRAME_BYTES as u64 + 11;

/// The first identifier of 4 bytes. All those of the elements of a segment
/// have 4, none of those inside a cluster: that is how a cluster of unknown
/// size ends.
const FIRST_LONG_ID: u32 = 0x1000_0000;

const EBML: u32 = 0x1a45_dfa3;
const DOC_TYPE: u32 = 0x4282;
const SEGMENT: u32 = 0x1853_8067;
const TRACKS: u32 = 0x1654_ae6b;
const TRACK_ENTRY: u32 = 0xae;
const TRACK_NUMBER: u32 = 0xd7;
const TRACK_TYPE: u32 = 0x83;
const CODEC_ID: u32 = 0x86;
const CODEC_PRIVATE: u32 = 0x63a2;
const CONTENT_ENCODINGS: u32 = 0x6d80;
const CLUSTER: u32 = 0x1f43_b675;
const SIMPLE_BLOCK: u32 = 0xa3;
const BLOCK_GROUP: u32 = 0xa0;
const BLOCK: u32 = 0xa1;

/// File that is not the sound expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum WebmError {
    /// Not WebM, or damaged.
    #[error("not a WebM file: {0}")]
    Malformed(&'static str),
    /// Not one track of Opus, mono or stereo.
    #[error("not a single Opus track")]
    NotOpus,
    /// Compressed or encrypted track, several frames in a block, block of
    /// another track: allowed by the format, never seen from YouTube.
    #[error("unexpected WebM: {0}")]
    Unsupported(&'static str),
    /// Frame that cannot be relayed.
    #[error(transparent)]
    Frame(#[from] MusicBlockError),
    /// The file stops too early.
    #[error("file cut short")]
    Truncated,
}

/// Element that is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Ebml,
    Segment,
    Tracks,
    Track,
    Cluster,
    Group,
}

/// Element that is read whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaf {
    DocType,
    Track(Field),
    Block,
}

/// What to do with an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Enter(Level),
    Read(Leaf),
    Skip,
}

/// Entered element.
#[derive(Debug, Clone, Copy)]
struct Entered {
    level: Level,
    /// Place of its end in the file; that of its parent if its size is
    /// unknown. `None`: the end of the file.
    end: Option<u64>,
    /// Is its size unknown?
    open: bool,
}

/// How far the file has been recognised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Nothing yet.
    Start,
    /// Its header says WebM.
    Webm,
    /// The segment is there: nothing may come after it.
    Segment,
}

/// Reader of one file.
#[derive(Debug)]
pub(crate) struct Demuxer {
    stage: Stage,
    /// Bytes received, not used yet.
    pending: Vec<u8>,
    /// Bytes still to let go.
    skip: u64,
    /// Place in the file of the next byte to use.
    position: u64,
    /// Entered elements, from the outermost; 4 at most.
    entered: Vec<Entered>,
    /// Track being read.
    entry: Track,
    /// Number of the only track.
    track: Option<u64>,
}

impl Demuxer {
    pub(crate) fn new() -> Self {
        Self {
            stage: Stage::Start,
            pending: Vec::new(),
            skip: 0,
            position: 0,
            entered: Vec::new(),
            entry: Track::default(),
            track: None,
        }
    }

    /// Takes the next bytes of the file, and adds the frames they complete to
    /// `frames`, in order. After an error, the file is to be given up.
    pub(crate) fn push(
        &mut self,
        bytes: &[u8],
        frames: &mut Vec<MusicFrame>,
    ) -> Result<(), WebmError> {
        let mut pending = std::mem::take(&mut self.pending);
        pending.extend_from_slice(bytes);
        let mut used = 0;
        while let Some(more) = self.step(&pending[used..], frames)? {
            used += more;
            self.position += more as u64;
        }
        pending.drain(..used);
        self.pending = pending;
        Ok(())
    }

    /// Says whether the file is whole. Without the size of its segment, only
    /// a cut in the middle of an element is seen.
    pub(crate) fn finish(mut self) -> Result<(), WebmError> {
        self.leave_ended()?;
        let whole = self.stage == Stage::Segment
            && self.skip == 0
            && self.pending.is_empty()
            && self.entered.iter().all(|entered| entered.end.is_none());
        if whole {
            Ok(())
        } else {
            Err(WebmError::Truncated)
        }
    }

    /// Uses the start of `bytes`; how many, never 0. `None`: more are needed.
    fn step(
        &mut self,
        bytes: &[u8],
        frames: &mut Vec<MusicFrame>,
    ) -> Result<Option<usize>, WebmError> {
        self.leave_ended()?;
        if bytes.is_empty() {
            return Ok(None);
        }
        if self.skip > 0 {
            let used = usize::try_from(self.skip).map_or(bytes.len(), |skip| skip.min(bytes.len()));
            self.skip -= used as u64;
            return Ok(Some(used));
        }
        let Some(header) = ebml::header(bytes)? else {
            return Ok(None);
        };
        if header.id >= FIRST_LONG_ID {
            self.entered
                .pop_if(|last| last.open && last.level == Level::Cluster);
        }
        let end = self.end_of(&header)?;
        match self.action(header.id)? {
            Action::Enter(level) => {
                self.enter(level, &header, end)?;
                Ok(Some(header.length))
            }
            Action::Read(leaf) => {
                let size = match header.size {
                    Some(size) if size <= LARGEST_READ => size as usize,
                    Some(_) | None => return Err(too_large(leaf)),
                };
                let Some(body) = bytes.get(header.length..header.length + size) else {
                    return Ok(None);
                };
                self.read(leaf, body, frames)?;
                Ok(Some(header.length + size))
            }
            Action::Skip => {
                self.skip = header.size.ok_or(WebmError::Malformed("unknown size"))?;
                Ok(Some(header.length))
            }
        }
    }

    /// Place of the end of an element, which cannot be beyond that of its
    /// parent.
    fn end_of(&self, header: &ebml::Header) -> Result<Option<u64>, WebmError> {
        let parent = self.entered.last().and_then(|parent| parent.end);
        let start = self.position.checked_add(header.length as u64);
        let own = start.and_then(|start| start.checked_add(header.size.unwrap_or(0)));
        let own = own.ok_or(WebmError::Malformed("size"))?;
        if parent.is_some_and(|parent| own > parent) {
            return Err(WebmError::Malformed("larger than its parent"));
        }
        Ok(header.size.map_or(parent, |_| Some(own)))
    }

    /// What to do with an element found in the innermost entered one.
    fn action(&self, id: u32) -> Result<Action, WebmError> {
        let Some(parent) = self.entered.last() else {
            return match (self.stage, id) {
                (Stage::Start, EBML) => Ok(Action::Enter(Level::Ebml)),
                (Stage::Webm, SEGMENT) => Ok(Action::Enter(Level::Segment)),
                (Stage::Start | Stage::Webm | Stage::Segment, _) => {
                    Err(WebmError::Malformed("unexpected element"))
                }
            };
        };
        Ok(match (parent.level, id) {
            // A second file glued to the first one.
            (_, EBML | SEGMENT) => return Err(WebmError::Malformed("file in a file")),
            (Level::Ebml, DOC_TYPE) => Action::Read(Leaf::DocType),
            (Level::Segment, TRACKS) => Action::Enter(Level::Tracks),
            (Level::Segment, CLUSTER) => Action::Enter(Level::Cluster),
            (Level::Tracks, TRACK_ENTRY) => Action::Enter(Level::Track),
            (Level::Track, TRACK_NUMBER) => Action::Read(Leaf::Track(Field::Number)),
            (Level::Track, TRACK_TYPE) => Action::Read(Leaf::Track(Field::Kind)),
            (Level::Track, CODEC_ID) => Action::Read(Leaf::Track(Field::Codec)),
            (Level::Track, CODEC_PRIVATE) => Action::Read(Leaf::Track(Field::Head)),
            (Level::Track, CONTENT_ENCODINGS) => {
                return Err(WebmError::Unsupported("encoded track"));
            }
            (Level::Cluster, SIMPLE_BLOCK) | (Level::Group, BLOCK) => Action::Read(Leaf::Block),
            (Level::Cluster, BLOCK_GROUP) => Action::Enter(Level::Group),
            (
                Level::Ebml
                | Level::Segment
                | Level::Tracks
                | Level::Track
                | Level::Cluster
                | Level::Group,
                _,
            ) => Action::Skip,
        })
    }

    fn enter(
        &mut self,
        level: Level,
        header: &ebml::Header,
        end: Option<u64>,
    ) -> Result<(), WebmError> {
        let open = header.size.is_none();
        match level {
            Level::Segment => self.stage = Stage::Segment,
            Level::Cluster if self.track.is_none() => return Err(WebmError::NotOpus),
            Level::Cluster => {}
            Level::Ebml | Level::Tracks | Level::Track | Level::Group if open => {
                return Err(WebmError::Malformed("unknown size"));
            }
            Level::Track => self.entry = Track::default(),
            Level::Ebml | Level::Tracks | Level::Group => {}
        }
        self.entered.push(Entered { level, end, open });
        Ok(())
    }

    /// Leaves the elements that end here.
    fn leave_ended(&mut self) -> Result<(), WebmError> {
        let position = self.position;
        while let Some(left) = self.entered.pop_if(|last| last.end == Some(position)) {
            match left.level {
                Level::Ebml if self.stage != Stage::Webm => {
                    return Err(WebmError::Malformed("type of the file"));
                }
                Level::Track => {
                    if self.track.is_some() {
                        return Err(WebmError::NotOpus);
                    }
                    self.track = Some(self.entry.accept()?);
                }
                Level::Ebml | Level::Segment | Level::Tracks | Level::Cluster | Level::Group => {}
            }
        }
        Ok(())
    }

    fn read(
        &mut self,
        leaf: Leaf,
        body: &[u8],
        frames: &mut Vec<MusicFrame>,
    ) -> Result<(), WebmError> {
        match leaf {
            Leaf::DocType if body == b"webm" => self.stage = Stage::Webm,
            Leaf::DocType => return Err(WebmError::Malformed("type of the file")),
            Leaf::Track(field) => self.entry.read(field, body),
            Leaf::Block => frames.push(self.frame(body)?),
        }
        Ok(())
    }

    /// The only frame of a block: number of the track, time on 2 bytes,
    /// flags, then the frame. The time is not looked at: all the frames last
    /// 20 ms and follow each other.
    fn frame(&self, block: &[u8]) -> Result<MusicFrame, WebmError> {
        const SHORT: WebmError = WebmError::Malformed("block");
        let (track, length) = ebml::variable(block)?.ok_or(SHORT)?;
        if track.is_none() || track != self.track {
            return Err(WebmError::Unsupported("block of another track"));
        }
        let [_, _, flags, frame @ ..] = &block[length..] else {
            return Err(SHORT);
        };
        if flags & 0b110 != 0 {
            return Err(WebmError::Unsupported("several frames in a block"));
        }
        Ok(MusicFrame::new(frame.to_vec())?)
    }
}

/// Refusal of an element too large to be read whole.
fn too_large(leaf: Leaf) -> WebmError {
    match leaf {
        Leaf::Block => WebmError::Unsupported("block too large"),
        Leaf::DocType => WebmError::Malformed("type of the file"),
        Leaf::Track(_) => WebmError::NotOpus,
    }
}

#[cfg(test)]
mod tests;
