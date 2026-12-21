//! A preview must not take its message beyond a frame. The heaviest
//! message already fills one (`history` of one message and its five
//! reactions: 65,187 bytes of 65,536), and the heaviest preview weighs
//! 14,687 bytes: a message keeps its preview only while, with it, it leaves
//! room for the heaviest envelope that carries one message. Otherwise the
//! preview is not written; and a message read with a preview it could no
//! longer carry goes without it.

use disvoice_protocol::{ChatMessage, MAX_FRAME_BYTES};

use crate::chat::message_bytes;

/// Bytes kept for what surrounds a single message in its heaviest frame:
/// the `history` envelope and five reactions of the longest emojis
/// (measured: about 700 bytes).
const ENVELOPE_BYTES: usize = 1024;

/// Does `message`, its preview included, still fit in any frame that
/// carries it alone?
pub(crate) fn fits(message: &ChatMessage) -> bool {
    message_bytes(message) <= MAX_FRAME_BYTES - ENVELOPE_BYTES
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
