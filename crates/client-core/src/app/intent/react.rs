//! Actions of emojis and reactions (F203 to F210).

use disvoice_protocol::{Emoji, MessageId};

use super::super::emoji::EmojiCategory;

/// Action on the emoji picker or on the reactions of a message of the
/// displayed channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactIntent {
    /// Emoji button of the writing area: opens the picker, whose
    /// choice goes into the draft (F203).
    OpenForDraft,
    /// "React" on a message: opens the picker, whose choice
    /// becomes my reaction (F206).
    OpenForMessage(MessageId),
    /// Escape or click beside: closes the picker (F203).
    ClosePicker,
    /// Tab of a picker category: the search is cleared.
    ShowCategory(EmojiCategory),
    /// Click on a picker emoji.
    Pick(Emoji),
    /// Enter in the search: the first emoji found.
    PickFirst,
    /// Click on a pill: adds my reaction or removes it (F207).
    Toggle(MessageId, Emoji),
    /// "Remove" on a pill, for an admin: the emoji disappears from the
    /// message for everyone (F210).
    Clear(MessageId, Emoji),
    /// The cursor enters a pill or its tooltip, or leaves it:
    /// the "who reacted" tooltip is open as long as it is on one of the
    /// two (F208), whatever the arrival order of the two announcements.
    Pointer(MessageId, Emoji, HoverSpot, PointerMove),
}

/// What the cursor hovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverSpot {
    /// La pastille.
    Chip,
    /// Son infobulle.
    Tip,
}

/// The cursor enters or leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerMove {
    /// Il entre.
    Entered,
    /// Il sort.
    Left,
}
