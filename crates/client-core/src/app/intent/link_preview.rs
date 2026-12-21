//! Actions on the link previews (F387, F396): the click on a card, the
//! "Open" of its warning and the box of the "Appearance" tab.

use disvoice_protocol::MessageId;

/// User action on the link previews.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinkPreviewIntent {
    /// Click on the card of this message of the displayed chat, or on its
    /// title: asks "Open this link in your browser?" with the address the
    /// model reads in the message (F387). Nothing is opened yet.
    Ask(MessageId),
    /// "Open" of the warning: the interface handed its address to the
    /// browser; the warning closes. "Cancel" and Escape are
    /// [`Intent::Cancel`](super::Intent::Cancel).
    Opened,
    /// "Hide link previews" ticked or unticked in the settings (F396).
    ToggleHidden,
}
