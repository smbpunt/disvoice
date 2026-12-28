//! Pages bounded in bytes (F32 extended), in pure logic: a page
//! stops before its frame, once in JSON, exceeds `MAX_PAGE_BYTES`,
//! joined reactions included, and always keeps at least one message.

use std::ops::Range;

use disvoice_protocol::{
    ChannelId, ChatMessage, History, HistoryState, MessageReaction, PinnedMessages, ServerMessage,
};

/// Message to keep first when the page does not fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// The last ones of the list (the most recent: anchors `latest`,
    /// `before`).
    Last,
    /// The first ones of the list (those following the anchor: `after`).
    First,
    /// The message at this index, then its nearest neighbors: the farthest
    /// go first, one side then the other, the most recent
    /// first at equal distance (`around`).
    Around(usize),
}

/// Bytes of a list element in JSON, separating comma included.
/// A protocol type always serializes; a failure would count as
/// an element too big for any page.
fn item_bytes(json: serde_json::Result<Vec<u8>>) -> usize {
    json.map_or(usize::MAX, |bytes| bytes.len() + 1)
}

/// Bytes of a message in JSON, separating comma included.
pub(crate) fn message_bytes(message: &ChatMessage) -> usize {
    item_bytes(serde_json::to_vec(message))
}

/// Bytes of a message and of its joined reactions in `history`.
pub(crate) fn message_with_reactions_bytes(
    message: &ChatMessage,
    reactions: &[MessageReaction],
) -> usize {
    reactions
        .iter()
        .map(|reaction| item_bytes(serde_json::to_vec(reaction)))
        .fold(message_bytes(message), usize::saturating_add)
}

/// Bytes of a `history` frame without message or reaction, but with these
/// pinned messages named: what remains of `MAX_PAGE_BYTES` for the messages.
pub(crate) fn history_envelope_bytes(channel_id: ChannelId, pins: PinnedMessages) -> usize {
    let empty = ServerMessage::History(History {
        channel_id,
        messages: Vec::new(),
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins,
    });
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Bytes of a `pins` frame without message.
pub(crate) fn pins_envelope_bytes(channel_id: ChannelId) -> usize {
    let empty = ServerMessage::Pins {
        channel_id,
        messages: Vec::new(),
        state: HistoryState::Complete,
    };
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Bytes of a `search_results` frame without message.
pub(crate) fn search_envelope_bytes() -> usize {
    let empty = ServerMessage::SearchResults {
        messages: Vec::new(),
        state: HistoryState::Complete,
    };
    serde_json::to_vec(&empty).map_or(usize::MAX, |bytes| bytes.len())
}

/// Kept indices of a list of elements of sizes `sizes` (in bytes),
/// so that their sum fits in `budget`. At least one element stays,
/// even too big: a message always fits alone in a frame.
pub(crate) fn fit(sizes: &[usize], budget: usize, keep: Keep) -> Range<usize> {
    let mut range = 0..sizes.len();
    let total = |range: &Range<usize>| -> usize {
        sizes[range.clone()]
            .iter()
            .fold(0usize, |sum, size| sum.saturating_add(*size))
    };
    while range.len() > 1 && total(&range) > budget {
        match keep {
            Keep::Last => range.start += 1,
            Keep::First => range.end -= 1,
            Keep::Around(target) => {
                let older = target.saturating_sub(range.start);
                let newer = range.end.saturating_sub(target + 1);
                if older > newer {
                    range.start += 1;
                } else {
                    range.end -= 1;
                }
            }
        }
    }
    range
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_fits_is_kept_whole() {
        assert_eq!(fit(&[10, 10, 10], 30, Keep::Last), 0..3);
        assert_eq!(fit(&[], 30, Keep::First), 0..0);
    }

    #[test]
    fn the_far_side_goes_first() {
        // The most recent are the last of the list.
        assert_eq!(fit(&[10, 10, 10, 10], 25, Keep::Last), 2..4);
        assert_eq!(fit(&[10, 10, 10, 10], 25, Keep::First), 0..2);
    }

    #[test]
    fn at_least_one_message_stays() {
        assert_eq!(fit(&[100, 100], 10, Keep::Last), 1..2);
        assert_eq!(fit(&[100, 100], 10, Keep::First), 0..1);
        assert_eq!(fit(&[100, 100, 100], 10, Keep::Around(1)), 1..2);
    }

    #[test]
    fn around_keeps_the_target_and_trims_both_sides() {
        // Target at index 3: three before, two after.
        let sizes = [10; 6];
        // The longest side goes first, then one side and the other.
        assert_eq!(fit(&sizes, 50, Keep::Around(3)), 1..6);
        assert_eq!(fit(&sizes, 40, Keep::Around(3)), 1..5);
        assert_eq!(fit(&sizes, 30, Keep::Around(3)), 2..5);
        assert_eq!(fit(&sizes, 10, Keep::Around(3)), 3..4);
        // Target at the edge: everything goes from the other side.
        assert_eq!(fit(&sizes, 20, Keep::Around(0)), 0..2);
        assert_eq!(fit(&sizes, 20, Keep::Around(5)), 4..6);
    }

    #[test]
    fn the_envelope_is_counted_apart() {
        let channel = ChannelId::new(2).unwrap();
        let bytes = history_envelope_bytes(channel, PinnedMessages::default());
        assert!(bytes > 0 && bytes < 200, "{bytes} bytes");
        let bytes = pins_envelope_bytes(channel);
        assert!(bytes > 0 && bytes < 200, "{bytes} bytes");
        let bytes = search_envelope_bytes();
        assert!(bytes > 0 && bytes < 200, "{bytes} bytes");
    }
}
