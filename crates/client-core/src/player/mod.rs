//! The YouTube player in its web component (F530 to F538), seen from the
//! rules: what it is asked, what it answers. Each system's implementation
//! lives in `disvoice-platform`; the interface lays it in a window through a
//! [`PlayerSeat`].
//!
//! Nothing here decides: whether a player exists, whether it plays and what
//! it is ordered come from the application model, as [`PlayerCommand`]s. What
//! the page says is read by [`PageMessage::read`], bounded, and never believed
//! further than a position, a length and a state.
//!
//! Every call is made on the thread of the interface, the only one a web
//! component accepts; none waits for the page.

#[cfg(test)]
pub(crate) mod fake;
mod page;
mod pointer;
mod seat;

use std::time::Duration;

use disvoice_protocol::{PlaybackSpeed, VideoId};

pub use page::{PageMessage, PlayerEvent, PlayerFault, PlayerSample, PlayerState};
pub use pointer::{PointerOver, PointerReport, PointerReports, PointerSeen, PointerStep};
pub use seat::{PlayerCommand, PlayerId, PlayerSeat, PlayerWindow, SeatEvents};

/// Volume of the player, as YouTube counts it: 0 to 100 % (F526).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerVolume(u8);

impl PlayerVolume {
    /// Volume for a level from 0 (silent) to 1 (full), bounded.
    pub fn from_level(level: f32) -> Self {
        // Rounding of a value in [0, 100]: fits in a u8.
        Self((level.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    /// In percent, the unit of the player.
    pub fn percent(self) -> u8 {
        self.0
    }
}

/// Is the player muted? YouTube keeps its volume apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlayerMute {
    /// Nothing is heard of it.
    On,
    /// It is heard, at its volume.
    #[default]
    Off,
}

/// Sound of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerSound {
    /// Its volume, muted or not.
    pub volume: PlayerVolume,
    /// Muted?
    pub mute: PlayerMute,
}

/// What a player is opened with. Neither a link nor an address: the page only
/// receives the identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSetup {
    /// The video, stopped at its start.
    pub video: VideoId,
    /// Set before anything is heard. The volume is never set again: it is the
    /// person's from then on (F526).
    pub sound: PlayerSound,
}

/// What a player is asked. The page says nothing back: the next samples show
/// whether it was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerOrder {
    /// Plays.
    Play,
    /// Pauses.
    Pause,
    /// Goes to this position; a player that has not started may start.
    Seek(Duration),
    /// Plays at this speed.
    SetSpeed(PlaybackSpeed),
    /// Lets nothing be heard, its volume kept.
    Mute,
    /// Is heard again, at its volume.
    Unmute,
    /// Asks for one [`PlayerEvent::Sample`].
    Sample,
}

/// Place of the player in its window, in points, from the top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerFrame {
    /// From the left edge.
    pub x: f32,
    /// From the top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

/// Is the player on screen?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerShown {
    /// In its place.
    Shown,
    /// Taken off the screen, already paused, but kept for a quick return.
    Hidden,
}

/// Orders to a player.
pub trait PlayerControls {
    /// Passes on this order. One given before [`PlayerEvent::Ready`] may be
    /// lost.
    fn order(&mut self, order: PlayerOrder);
}

/// Place of a player.
pub trait PlayerSurface {
    /// Lays the player here; called at each move or resize.
    fn place(&mut self, frame: PlayerFrame);

    /// Shows it, or takes it off the screen. A player opens hidden.
    fn show(&mut self, shown: PlayerShown);
}

/// Where a player sends what its page says: called on the thread of the
/// interface, it only passes the event on.
pub type PlayerEvents = Box<dyn Fn(PlayerEvent)>;

/// Why this system has no player (F538).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlayerError {
    /// The web component is not installed.
    #[error("web component missing")]
    Missing,
    /// It is there and does not start.
    #[error("web component: {0}")]
    Failed(String),
}

/// The web component of the system.
pub trait PlayerHost {
    /// Window of the interface a player is laid in.
    type Window: ?Sized;

    /// A player. Dropping it takes it off the window and frees the web
    /// component and its processes.
    type Player: PlayerControls + PlayerSurface;

    /// Can a player be opened here? Loads no component and contacts nobody.
    fn support(&self) -> Result<(), PlayerError>;

    /// Opens a player in this window, hidden and stopped. It is the only call
    /// that contacts YouTube: made after the agreement and a click (F530,
    /// F531).
    fn open(
        &self,
        window: &Self::Window,
        setup: &PlayerSetup,
        events: PlayerEvents,
    ) -> Result<Self::Player, PlayerError>;
}
