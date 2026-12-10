//! Menu of a message (F226): opened by a right click on the message or by
//! "…" in its hover bar. Choosing an entry sends that entry's own action,
//! which closes the menu like any other action.

use disvoice_protocol::MessageId;

/// Action on the menu of a message of the shown channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageMenuIntent {
    /// Right click on the message, or "…": opens its menu, closing any
    /// other.
    Open(MessageId),
    /// Click outside the menu, the thread scrolled, or the text copied by
    /// "Copier le texte": closes it.
    Close,
}
