//! Actions on pinned messages (F217, F218). A click on a pin
//! in the list is an ordinary jump (`Intent::JumpToMessage`, F214).

use disvoice_protocol::MessageId;

/// User action on the pins of the displayed channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinIntent {
    /// Chat header button: opens the list of pins in the
    /// right column, or closes it and gives the column back to the members
    /// (F218).
    Toggle,
    /// Older pins, at the bottom of the list.
    More,
    /// "Pin" on a message (F217); the server judges the right.
    Pin(MessageId),
    /// "Unpin" on a pinned message (F217).
    Unpin(MessageId),
}
