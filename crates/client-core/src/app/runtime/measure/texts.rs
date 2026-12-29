//! Texts of the measuring thread for the selection (T233, F560): lines that
//! wrap, every formatting, links, composed emojis, accents and Chinese.

use disvoice_protocol::MessageBody;

/// Bodies, taken in turn.
const BODIES: &str = include_str!("texts.txt");
const BETWEEN: &str = "\n====\n";

pub(super) fn body(index: u64) -> Option<MessageBody> {
    let bodies: Vec<&str> = BODIES.trim_end().split(BETWEEN).collect();
    let rank = usize::try_from(index).ok()? % bodies.len();
    MessageBody::new(bodies[rank]).ok()
}
