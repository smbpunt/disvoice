//! History floor of a user (F54, F56).

use disvoice_protocol::MessageId;

/// History floor of a user: the last message that existed
/// at their creation. Messages above it are posterior to their arrival.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HistoryFloor(u64);

impl HistoryFloor {
    /// Floor as in the database: 0 if no message existed.
    pub(crate) fn new(last_message: u64) -> Self {
        Self(last_message)
    }

    /// Value to write to the database.
    pub(crate) fn get(self) -> u64 {
        self.0
    }

    /// Was this message posted after the user's arrival?
    pub(crate) fn admits(self, message: MessageId) -> bool {
        message.get() > self.0
    }
}
