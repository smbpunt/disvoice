//! The two automatic "Away" settings of the client (F288), kept in the
//! interface settings file.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// "Go away automatically" (F288), checked by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoAway {
    /// Idle time, a locked or a sleeping screen turn the status "Away".
    /// Default.
    #[default]
    On,
    /// The client never goes "Away" by itself.
    Off,
}

/// Idle time after which the client goes "Away" (F288): 5, 10, 15, 30 or
/// 60 minutes, 15 by default. In JSON: the number of minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub enum AwayDelay {
    /// 5 minutes.
    Minutes5,
    /// 10 minutes.
    Minutes10,
    /// 15 minutes. Default.
    #[default]
    Minutes15,
    /// 30 minutes.
    Minutes30,
    /// 60 minutes.
    Minutes60,
}

impl AwayDelay {
    /// All the choices, in display order.
    pub const ALL: [Self; 5] = [
        Self::Minutes5,
        Self::Minutes10,
        Self::Minutes15,
        Self::Minutes30,
        Self::Minutes60,
    ];

    /// Number of minutes.
    pub fn minutes(self) -> u64 {
        match self {
            Self::Minutes5 => 5,
            Self::Minutes10 => 10,
            Self::Minutes15 => 15,
            Self::Minutes30 => 30,
            Self::Minutes60 => 60,
        }
    }

    /// The delay as a duration.
    pub fn duration(self) -> Duration {
        Duration::from_secs(self.minutes() * 60)
    }
}

/// A number of minutes that is not one of the proposed delays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{0} minutes is not a proposed away delay")]
pub struct UnknownDelay(u64);

impl TryFrom<u64> for AwayDelay {
    type Error = UnknownDelay;

    fn try_from(minutes: u64) -> Result<Self, Self::Error> {
        Self::ALL
            .into_iter()
            .find(|delay| delay.minutes() == minutes)
            .ok_or(UnknownDelay(minutes))
    }
}

impl From<AwayDelay> for u64 {
    fn from(delay: AwayDelay) -> Self {
        delay.minutes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F288: the box is checked and the delay is 15 minutes by default.
    #[test]
    fn defaults_are_on_and_fifteen_minutes() {
        assert_eq!(AutoAway::default(), AutoAway::On);
        assert_eq!(AwayDelay::default().duration(), Duration::from_secs(900));
    }

    /// F288: only the five proposed delays are read back.
    #[test]
    fn only_proposed_delays_are_read() {
        for delay in AwayDelay::ALL {
            assert_eq!(AwayDelay::try_from(u64::from(delay)), Ok(delay));
        }
        assert_eq!(AwayDelay::try_from(7), Err(UnknownDelay(7)));
        assert_eq!(AwayDelay::try_from(0), Err(UnknownDelay(0)));
    }
}
