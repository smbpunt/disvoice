//! The only track the program accepts: one sound, in Opus, mono or stereo.

use super::WebmError;
use super::ebml::unsigned;

/// Kind of a track that carries a sound.
const AUDIO: u64 = 2;

/// Name of Opus in Matroska.
const OPUS: &[u8] = b"A_OPUS";

/// Size of the shortest Opus header (RFC 7845, 5.1).
const OPUS_HEAD_BYTES: usize = 19;

/// Element of a track that is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    /// Number its blocks carry.
    Number,
    /// Sound, image...
    Kind,
    /// Name of the codec.
    Codec,
    /// Header of the codec.
    Head,
}

/// What a track says of itself.
#[derive(Debug, Default)]
pub(super) struct Track {
    number: Option<u64>,
    audio: bool,
    opus: bool,
    plain: bool,
}

impl Track {
    /// Takes one of its elements into account.
    pub(super) fn read(&mut self, field: Field, body: &[u8]) {
        match field {
            Field::Number => self.number = Some(unsigned(body)),
            Field::Kind => self.audio = unsigned(body) == AUDIO,
            // EBML allows zeros after a text.
            Field::Codec => {
                self.opus = body
                    .strip_prefix(OPUS)
                    .is_some_and(|rest| rest.iter().all(|byte| *byte == 0));
            }
            Field::Head => self.plain = is_plain(body),
        }
    }

    /// Its number, once it is known whole.
    pub(super) fn accept(&self) -> Result<u64, WebmError> {
        match self.number {
            Some(number) if self.audio && self.opus && self.plain => Ok(number),
            Some(_) | None => Err(WebmError::NotOpus),
        }
    }
}

/// Does this Opus header announce one stream, mono or stereo? With several
/// (surround), a packet holds more than the frame its first byte describes.
fn is_plain(head: &[u8]) -> bool {
    head.len() >= OPUS_HEAD_BYTES
        && head.starts_with(b"OpusHead")
        && matches!(head[9], 1 | 2)
        && head[18] == 0
}
