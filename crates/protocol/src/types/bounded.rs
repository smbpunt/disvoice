//! Bounded integers, validated at construction.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

/// Validation rule of a bounded integer.
pub trait RangeRule {
    /// Name of the field, repeated in errors.
    const FIELD: &'static str;
    /// Lower bound, inclusive.
    const MIN: u64;
    /// Upper bound, inclusive.
    const MAX: u64;
}

/// Integer between the bounds of the rule `R`. In JSON: an integer.
pub struct BoundedInt<R> {
    value: u64,
    rule: PhantomData<fn() -> R>,
}

impl<R: RangeRule> BoundedInt<R> {
    /// Validates and builds the value.
    pub fn new(value: u64) -> Result<Self, ValidationError> {
        if (R::MIN..=R::MAX).contains(&value) {
            Ok(Self {
                value,
                rule: PhantomData,
            })
        } else {
            Err(ValidationError::OutOfRange {
                field: R::FIELD,
                min: R::MIN,
                max: R::MAX,
                actual: value,
            })
        }
    }

    /// Builds a value known to be in range; a value out of range is a
    /// programming error, caught at compile time in a `const`.
    pub(crate) const fn constant(value: u64) -> Self {
        assert!(value >= R::MIN && value <= R::MAX, "constant out of range");
        Self {
            value,
            rule: PhantomData,
        }
    }

    /// The value.
    pub fn get(self) -> u64 {
        self.value
    }
}

impl<R> Clone for BoundedInt<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for BoundedInt<R> {}

impl<R> PartialEq for BoundedInt<R> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<R> Eq for BoundedInt<R> {}

impl<R> PartialOrd for BoundedInt<R> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<R> Ord for BoundedInt<R> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<R> Hash for BoundedInt<R> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<R> fmt::Debug for BoundedInt<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.value, f)
    }
}

impl<R> fmt::Display for BoundedInt<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.value, f)
    }
}

impl<R> Serialize for BoundedInt<R> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.value)
    }
}

impl<'de, R: RangeRule> Deserialize<'de> for BoundedInt<R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = u64::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}
