//! Actions on the player of the YouTube videos of one's voice channel (F530
//! to F534), and what the interface reports of it; apart, what holds for
//! everyone ([`PlaybackOrder`]).

use disvoice_protocol::{ChannelId, MessageId, PlaybackEntryId, PlaybackMedia, PlaybackSpeed};

use super::CardAnchor;
use crate::app::model::share_viewer::ViewerMove;
use crate::app::video_plan::PlayerRoom;
use crate::player::{PlayerEvent, PlayerId, PlayerWindow, PointerReport};
use crate::servers::ServerId;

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
    /// The mouse over the fullscreen of the player (F528): a report, sent only
    /// when [`PointerReports`](crate::player::PointerReports) gives one.
    Pointer(PointerReport),
    /// A key was pressed there: a report.
    FullscreenKey,
    /// What this player says: a report of the interface.
    Player(PlayerId, PlayerEvent),
    /// Launches the result at this rank of this search (F517): one of a list
    /// that is gone does nothing.
    PickResult(u64, usize),
    /// Closes the results of a title, or gives up its search.
    CloseSearch,
    /// Closes the notice of the music lost (F549).
    DismissMusicLost,
    /// "Go to the video" under this message of this server (F539): its voice
    /// channel is joined, and its call or its window shown. Nothing is
    /// launched, nor watched.
    SeeVideo(ServerId, MessageId),
}

/// Button of a banner, of the card of the music or of a queue of a voice channel (F523, F528): what it
/// does holds for everyone, and for the music or the videos alone (F521). An item is named by its number, that of the
/// screen: two people who go to the next one skip only one. The
/// positions come from their slider ([`SharedSlider`](super::SharedSlider)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackOrder {
    /// Pauses the item where it is.
    Pause(PlaybackEntryId),
    /// Plays it again.
    Resume(PlaybackEntryId),
    /// Goes to the next one of its queue.
    Skip(PlaybackMedia, PlaybackEntryId),
    /// Takes an item that waits out of its queue.
    Remove(PlaybackMedia, PlaybackEntryId),
    /// Changes the speed of a video.
    SetSpeed(PlaybackEntryId, PlaybackSpeed),
    /// Opens this queue in the right column, for me alone.
    OpenQueue(PlaybackMedia),
    /// Closes it.
    CloseQueue,
    /// Acts on what waits in this queue, or on all of it (F562).
    Whole(PlaybackMedia, QueueOrder),
}

/// Button of a whole queue, or row dragged in it (F562).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueOrder {
    /// "Empty the queue": asks first (admins).
    AskClear,
    /// Not after all.
    Keep,
    /// The answer: removes what waits.
    Clear,
    /// "Remove my requests": those that wait (members).
    ClearMine,
    /// "Stop everything": what plays, and its queue (admins).
    Stop,
    /// A row dropped on another takes its place (admins).
    Move {
        /// The one that was dragged.
        entry: PlaybackEntryId,
        /// The one under the pointer.
        onto: PlaybackEntryId,
    },
}

/// Card of the music of a voice channel (F527), for me alone: what its buttons
/// do is in [`PlaybackOrder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicCardIntent {
    /// Click on the music of this channel: its card, near the click, or in the
    /// right column while a video is watched in the call, which it would
    /// otherwise pause (F533).
    Open(ServerId, ChannelId, CardAnchor),
    /// Its cross.
    Close,
}

impl PlaybackIntent {
    /// Not a gesture of the user: goes through whatever is open, and closes
    /// nothing.
    pub(crate) fn is_report(&self) -> bool {
        match self {
            Self::Room(..)
            | Self::MainWindowClosed
            | Self::Pointer(_)
            | Self::FullscreenKey
            | Self::Player(..) => true,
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
            | Self::DismissMusicLost
            | Self::SeeVideo(..) => false,
        }
    }
}
