//! Everything the interface draws over its pages (F533), in one list: a
//! window, a panel, a card, a menu. The web component of the player goes in
//! front of all of them, so each says here whether it can reach the call
//! view. A new one is added to [`Overlay`]: the matches below no longer
//! compile without its answer, and the test `f533_overlays` fails on one the interface
//! draws without it.

use super::model::AppModel;

/// Something drawn over a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Overlay {
    /// A blocking window, the form that adds a server, the agreement of the
    /// YouTube videos, a panel, the card of a member. That of the music never is
    /// while the player is there: it goes to the right column (F527).
    Window,
    /// The launcher of the shares.
    Launcher,
    /// The menu of the share button, which opens upwards.
    ShareMenu,
    /// The menu of a participant, where the pointer is.
    ParticipantMenu,
    /// A dropdown, wherever it is.
    Dropdown,
    /// The menu of the name of the server.
    ServerMenu,
    /// The notification levels of a channel.
    LevelMenu,
    /// My status.
    StatusMenu,
    /// The menu of a folder of "Your servers".
    FolderMenu,
    /// The menu of a message.
    MessageMenu,
    /// The emoji and GIF pickers.
    Pickers,
    /// Who reacted, under the pointer.
    ReactionTip,
    /// The image viewer.
    ImageViewer,
}

impl Overlay {
    /// All of them.
    pub(crate) const ALL: [Self; 13] = [
        Self::Window,
        Self::Launcher,
        Self::ShareMenu,
        Self::ParticipantMenu,
        Self::Dropdown,
        Self::ServerMenu,
        Self::LevelMenu,
        Self::StatusMenu,
        Self::FolderMenu,
        Self::MessageMenu,
        Self::Pickers,
        Self::ReactionTip,
        Self::ImageViewer,
    ];

    /// Is it open where the player of the call view would hide it?
    fn over_the_call(self, model: &AppModel) -> bool {
        match self {
            Self::Window => {
                model.modals.front().is_some()
                    || model.form.is_some()
                    || model.playback.asked.is_some()
                    || model.panel.is_some()
            }
            Self::Launcher => model.launcher.is_some(),
            Self::ShareMenu => model.share.menu,
            Self::ParticipantMenu => model.direct.participant_menu.is_some(),
            Self::Dropdown => model.select.number().is_some(),
            // Within the column of the channels, whatever their length.
            Self::ServerMenu | Self::LevelMenu | Self::StatusMenu => false,
            // Of another page.
            Self::FolderMenu => false,
            // Of the chat, which takes the place of the call view.
            Self::MessageMenu | Self::Pickers | Self::ReactionTip | Self::ImageViewer => false,
        }
    }

    /// The first one open there.
    pub(crate) fn first_over_the_call(model: &AppModel) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|overlay| overlay.over_the_call(model))
    }
}
