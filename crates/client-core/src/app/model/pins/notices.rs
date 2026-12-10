//! "A message was pinned." lines of the displayed thread (F219), in pure
//! logic. They are not channel messages: they do not enter
//! the message window, do not count as unread, and disappear
//! when the thread changes or reloads.

use std::collections::BTreeSet;

use disvoice_protocol::{ChannelId, MessageId};

use crate::servers::ServerId;

/// Pin lines of the displayed thread and messages deleted since its
/// opening.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PinNotices {
    /// Chat whose thread it is.
    place: Option<(ServerId, ChannelId)>,
    /// One line per pin, placed after the most recent message
    /// loaded at that moment.
    after: Vec<MessageId>,
    /// Deleted messages: a pin announced after their deletion
    /// (known protocol limit) is ignored.
    gone: BTreeSet<MessageId>,
}

impl PinNotices {
    /// The thread changed or reloaded: no line any more.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Thread of `place`, emptied if it was that of another chat.
    fn at(&mut self, place: (ServerId, ChannelId)) -> &mut Self {
        if self.place != Some(place) {
            *self = Self {
                place: Some(place),
                ..Self::default()
            };
        }
        self
    }

    /// An admin pinned a message: a line after `last`, the most
    /// recent message of the thread.
    pub(crate) fn pinned(&mut self, place: (ServerId, ChannelId), last: MessageId) {
        self.at(place).after.push(last);
    }

    /// Message deleted in the displayed thread (the caller only passes
    /// that one: a deletion elsewhere does not empty its lines).
    pub(crate) fn deleted(&mut self, place: (ServerId, ChannelId), id: MessageId) {
        self.at(place).gone.insert(id);
    }

    /// Was this message deleted in the displayed thread?
    pub(crate) fn is_gone(&self, place: (ServerId, ChannelId), id: MessageId) -> bool {
        self.place == Some(place) && self.gone.contains(&id)
    }

    /// Number of lines to show under message `id`, whose next loaded
    /// message is `next`: those placed after it or after a message
    /// that has since disappeared, which followed it.
    pub(crate) fn under(
        &self,
        place: (ServerId, ChannelId),
        id: MessageId,
        next: Option<MessageId>,
    ) -> usize {
        if self.place != Some(place) {
            return 0;
        }
        self.after
            .iter()
            .filter(|after| **after >= id && next.is_none_or(|next| **after < next))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(server: u32) -> (ServerId, ChannelId) {
        (ServerId(server), ChannelId::new(3).expect("canal"))
    }

    fn id(id: u64) -> MessageId {
        MessageId::new(id).expect("identifiant")
    }

    /// A line is displayed under the message after which it is placed,
    /// or under the previous one if that one has disappeared; nothing for another thread.
    #[test]
    fn a_notice_follows_its_message() {
        let (here, other) = (place(1), place(2));
        let mut notices = PinNotices::default();
        notices.pinned(here, id(10));
        notices.pinned(here, id(10));
        notices.pinned(here, id(12));
        assert_eq!(notices.under(here, id(10), Some(id(11))), 2);
        assert_eq!(notices.under(here, id(11), Some(id(13))), 1);
        assert_eq!(notices.under(here, id(13), None), 0);
        assert_eq!(notices.under(other, id(10), None), 0);
        notices.deleted(here, id(4));
        assert_eq!(notices.under(here, id(10), Some(id(11))), 2);
        assert!(notices.is_gone(here, id(4)));
        assert!(!notices.is_gone(other, id(4)));
    }
}
