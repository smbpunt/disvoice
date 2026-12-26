//! Actions on the player of the YouTube videos of one's voice channel (F530
//! to F534), and what the interface reports of it; apart, what holds for
//! everyone ([`PlaybackOrder`]).

use disvoice_protocol::{PlaybackEntryId, PlaybackSpeed};

use crate::app::model::share_viewer::ViewerMove;
use crate::app::video_plan::PlayerRoom;
use crate::player::{PlayerEvent, PlayerId, PlayerWindow};

/// User action on the player, or report of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackIntent {
    /// "Watch": the videos of the queue open here, until [`Self::Stop`], the
    /// end of the queue or the voice channel is left (F530). Without the
    /// agreement, asks for it first (F531).
    Watch,
    /// "Stop watching".
    Stop,
    /// YouTube may be contacted: kept, and what was asked opens (F531).
    Agree,
    /// Not this time: nothing is loaded.
    Decline,
    /// Agreement taken back in the settings: the player closes.
    WithdrawAgreement,
    /// "Join again", after a pause for oneself (F534).
    Rejoin,
    /// "Synchronize again", once the player gave up (F534).
    Resynchronize,
    /// To a window of its own, back to the call, to fullscreen or out of it
    /// (F535).
    Move(ViewerMove),
    /// This window was laid: room of the player in it (F532), unknown once it
    /// is closed. A report, sent when it changes.
    Room(PlayerWindow, PlayerRoom),
    /// The main window was put away by its close button: nothing stays open
    /// nor plays without it. A report.
    MainWindowClosed,
    /// What this player says: a report of the interface.
    Player(PlayerId, PlayerEvent),
    /// Launches the result at this rank of this search (F517): one of a list
    /// that is gone does nothing.
    PickResult(u64, usize),
    /// Closes the results of a title, or gives up its search.
    CloseSearch,
    /// Closes the notice of the music lost (F549).
    DismissMusicLost,
}

/// Button of the banner or of the queue of a voice channel (F523, F528): what
/// it does holds for everyone. An item is named by its number, that of the
/// screen: two people who go to the next one skip only one. The positions and
/// the common volume come from their sliders
/// ([`SharedSlider`](super::SharedSlider)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackOrder {
    /// Pauses the item where it is.
    Pause(PlaybackEntryId),
    /// Plays it again.
    Resume(PlaybackEntryId),
    /// Goes to the next one.
    Skip(PlaybackEntryId),
    /// Takes an item that waits out of the queue.
    Remove(PlaybackEntryId),
    /// Changes the speed of a video.
    SetSpeed(PlaybackEntryId, PlaybackSpeed),
    /// Opens the queue in the right column, for me alone.
    OpenQueue,
    /// Closes it.
    CloseQueue,
}

impl PlaybackIntent {
    /// Not a gesture of the user: goes through whatever is open, and closes
    /// nothing.
    pub(crate) fn is_report(&self) -> bool {
        match self {
            Self::Room(..) | Self::MainWindowClosed | Self::Player(..) => true,
            Self::Watch
            | Self::Move(_)
            | Self::Stop
            | Self::Agree
            | Self::Decline
            | Self::WithdrawAgreement
            | Self::Rejoin
            | Self::Resynchronize
            | Self::PickResult(..)
            | Self::CloseSearch
            | Self::DismissMusicLost => false,
        }
    }
}
