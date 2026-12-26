//! Actions on the player of the YouTube videos of one's voice channel (F530
//! to F534), and what the interface reports of it. What holds for everyone
//! (pause, skip, common volume) is not here.

use crate::app::video_plan::PlayerRoom;
use crate::player::{PlayerEvent, PlayerId};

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
    /// The call view was laid: room of the player (F532). A report, sent when
    /// it changes.
    Room(PlayerRoom),
    /// What this player says: a report of the interface.
    Player(PlayerId, PlayerEvent),
}

impl PlaybackIntent {
    /// Not a gesture of the user: goes through whatever is open, and closes
    /// nothing.
    pub(crate) fn is_report(&self) -> bool {
        match self {
            Self::Room(_) | Self::Player(..) => true,
            Self::Watch
            | Self::Stop
            | Self::Agree
            | Self::Decline
            | Self::WithdrawAgreement
            | Self::Rejoin
            | Self::Resynchronize => false,
        }
    }
}
