//! Actions on the link previews (F387, F394, F396, F398, F399): the click on
//! a card, the "Open" of its warning, the cross that removes a preview, the
//! box of the "Appearance" tab and the "Link previews" tab of the admin
//! menu.

use disvoice_protocol::{FeatureState, MessageId, PreviewDomain};

/// List of domains of the link previews (F398).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DomainList {
    /// "Allowed domains": non-empty, only their links have a preview.
    Allowed,
    /// "Blocked domains": their links never have a preview.
    Blocked,
}

/// User action on the link previews.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LinkPreviewIntent {
    /// Click on the card of this message of the displayed chat, on its title,
    /// or on the title of the note of a playback (F539): asks "Open this link in your browser?" with the address the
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
    /// "Watch together" on the preview of a video (F518): launches it in my
    /// voice channel.
    WatchTogether(MessageId),
    /// "Hide link previews" ticked or unticked in the settings (F396).
    ToggleHidden,
    /// Admin menu: the link previews enabled or disabled for the whole
    /// server (F399). The tab follows `link_preview_settings`.
    SetEnabled(FeatureState),
    /// Admin menu: adds the domain typed in the field of this list (F398).
    AddDomain(DomainList),
    /// Admin menu: removes this domain from this list (F398).
    RemoveDomain(DomainList, PreviewDomain),
}

impl LinkPreviewIntent {
    /// Is it an action of the admin menu's tab?
    pub(crate) fn in_admin_menu(&self) -> bool {
        match self {
            Self::SetEnabled(_) | Self::AddDomain(_) | Self::RemoveDomain(..) => true,
            Self::Ask(_)
            | Self::Opened
            | Self::Remove(_)
            | Self::WatchTogether(_)
            | Self::ToggleHidden => false,
        }
    }
}
