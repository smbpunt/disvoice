//! Priority speaker (F429 to F441): how much the other sounds of the
//! channel are lowered, and whether an admin holds the priority.

use serde::{Deserialize, Serialize};

use crate::constants::{
    DEFAULT_PRIORITY_ATTENUATION_PERCENT, MAX_PRIORITY_ATTENUATION_PERCENT,
    PRIORITY_ATTENUATION_STEP_PERCENT,
};
use crate::error::ValidationError;

const FIELD: &str = "priority_attenuation_percent";

/// How much a priority speaker lowers the others, one value for the whole
/// server (F437): 0 to 100 percent, in steps of 10. At 70, the others are
/// heard at 30 % of their level. In JSON: an integer (e.g. `70`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct PriorityAttenuation(u32);

impl PriorityAttenuation {
    /// Attenuation of a server never set: 70 %.
    pub const DEFAULT: PriorityAttenuation =
        PriorityAttenuation(DEFAULT_PRIORITY_ATTENUATION_PERCENT);

    /// Validates and builds an attenuation in percent.
    pub fn from_percent(percent: u32) -> Result<Self, ValidationError> {
        if percent > MAX_PRIORITY_ATTENUATION_PERCENT {
            return Err(ValidationError::OutOfRange {
                field: FIELD,
                min: 0,
                max: MAX_PRIORITY_ATTENUATION_PERCENT.into(),
                actual: percent.into(),
            });
        }
        if !percent.is_multiple_of(PRIORITY_ATTENUATION_STEP_PERCENT) {
            return Err(ValidationError::NotAMultiple {
                field: FIELD,
                step: PRIORITY_ATTENUATION_STEP_PERCENT.into(),
                actual: percent.into(),
            });
        }
        Ok(Self(percent))
    }

    /// Attenuation in percent.
    pub fn percent(self) -> u32 {
        self.0
    }
}

impl Default for PriorityAttenuation {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TryFrom<u32> for PriorityAttenuation {
    type Error = ValidationError;
    fn try_from(percent: u32) -> Result<Self, Self::Error> {
        Self::from_percent(percent)
    }
}

impl From<PriorityAttenuation> for u32 {
    fn from(attenuation: PriorityAttenuation) -> u32 {
        attenuation.0
    }
}

/// Does an admin speak with priority (F429)? In JSON: `"priority"` or
/// `"normal"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityState {
    /// The others of the channel are lowered.
    Priority,
    /// Nothing is lowered for this user.
    Normal,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F437: only the eleven values are built, and read from JSON.
    #[test]
    fn only_the_eleven_values_are_accepted() {
        let accepted: Vec<u32> = (0..=300)
            .filter(|percent| PriorityAttenuation::from_percent(*percent).is_ok())
            .collect();
        assert_eq!(accepted, [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
        let read: Vec<u32> = (0..=300)
            .filter(|percent| {
                serde_json::from_str::<PriorityAttenuation>(&percent.to_string()).is_ok()
            })
            .collect();
        assert_eq!(read, accepted);
        for wrong in ["75", "110", "-10", "70.0", "\"70\"", "null"] {
            assert!(
                serde_json::from_str::<PriorityAttenuation>(wrong).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_refused_value_says_why() {
        let refused = |percent| {
            PriorityAttenuation::from_percent(percent)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            refused(75),
            "priority_attenuation_percent: 75 is not a multiple of 10"
        );
        assert_eq!(
            refused(110),
            "priority_attenuation_percent: 110 outside 0..=100"
        );
    }

    #[test]
    fn default_and_words() {
        assert_eq!(PriorityAttenuation::default().percent(), 70);
        let default = PriorityAttenuation::from_percent(70).unwrap();
        assert_eq!(default, PriorityAttenuation::DEFAULT);
        assert_eq!(serde_json::to_string(&default).unwrap(), "70");
        let words =
            serde_json::to_string(&(PriorityState::Priority, PriorityState::Normal)).unwrap();
        assert_eq!(words, r#"["priority","normal"]"#);
    }
}
