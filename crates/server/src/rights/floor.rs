//! History floor of a person in a place of chat (F54, F56, F608).

use disvoice_protocol::MessageId;

/// History floor of a person in a place: the last message that existed when
/// they gained it. Messages above it are posterior to their access.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HistoryFloor(u64);

impl HistoryFloor {
    /// The floor that hides nothing.
    pub(crate) const BEGINNING: Self = Self(0);

    /// Floor as in the database: 0 if no message existed.
    pub(crate) fn new(last_message: u64) -> Self {
        Self(last_message)
    }

    /// Value to write to the database.
    pub(crate) fn get(self) -> u64 {
        self.0
    }

    /// Was this message posted after they gained the place?
    pub(crate) fn admits(self, message: MessageId) -> bool {
        message.get() > self.0
    }
}
