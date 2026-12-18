//! Automatic "Away" (F288 to F290, F292): the contract of the system idle
//! reading ([`IdleSource`]), implemented for each system by
//! `disvoice-platform`, the two client settings ([`AutoAway`],
//! [`AwayDelay`]) and the pure rule that gives the status of the moment
//! ([`effective`]).
//!
//! Nothing here reads the clock or the system: the caller reads the source
//! (outside the interface task, see [`IdleSource::read`]) and hands the
//! reading to the rule.

#[cfg(test)]
mod fake;
mod rule;
mod settings;

use std::time::Duration;

#[cfg(test)]
pub(crate) use fake::FakeIdle;
pub use rule::{AwaySettings, VoicePresence, effective};
pub use settings::{AutoAway, AwayDelay, UnknownDelay};

/// State of the user's session on the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionState {
    /// Session open, screen on.
    Active,
    /// Screen locked (F289).
    Locked,
    /// Screen asleep (F289). Not read on Windows: there, a sleeping screen
    /// reads as [`SessionState::Active`] and only the delay applies.
    DisplayAsleep,
}

/// One reading of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdleReading {
    /// The system answered.
    Available {
        /// Time since the last keyboard or mouse input of the whole system.
        /// Can lag up to about half a second behind (T99): compare it to a
        /// threshold, never to another reading.
        idle: Duration,
        /// Lock and screen state.
        session: SessionState,
    },
    /// The idle time could not be read: no implementation on this system
    /// (F292), or a passing failure. An unreadable lock state alone does not
    /// make a reading unavailable: the session then counts as active.
    Unavailable,
}

/// Reading of the system idle time and session state, implemented for each
/// system by `disvoice-platform`.
pub trait IdleSource: Send + Sync {
    /// Whether this system has an implementation at all, known without a
    /// reading. `false`: "Go away automatically" is greyed with "Unavailable
    /// on this system." (F292) and [`IdleSource::read`] always gives
    /// [`IdleReading::Unavailable`]. `true`: a reading can still be
    /// unavailable for a moment, which is a passing failure, not a reason to
    /// grey the setting.
    fn supported(&self) -> bool;

    /// Reads the system now. Short calls in practice (the session state, the
    /// slowest part, p99 155 µs on macOS in T99; the Windows session manager
    /// query is not measured), but with no guaranteed delay: call it outside
    /// the interface task and outside the audio callbacks. Asks for no
    /// system permission.
    fn read(&self) -> IdleReading;
}
