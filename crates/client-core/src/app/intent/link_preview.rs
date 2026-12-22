//! Actions on the link previews (F387, F394, F396): the click on a card, the
//! "Open" of its warning, the cross that removes a preview and the box of
//! the "Appearance" tab.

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
    /// Cross of the preview of this message of the displayed chat (F394,
    /// F395): asks the server to remove it, without confirmation (A7). The
    /// preview goes when `link_preview_removed` arrives.
    Remove(MessageId),
    /// "Hide link previews" ticked or unticked in the settings (F396).
    ToggleHidden,
}
