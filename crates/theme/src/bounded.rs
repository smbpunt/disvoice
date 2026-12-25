//! Whole number with its bounds in its type.

/// Whole number from `MIN` to `MAX`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounded<const MIN: i32, const MAX: i32>(i32);

impl<const MIN: i32, const MAX: i32> Bounded<MIN, MAX> {
    /// Bounds, as shown to the author of a theme.
    pub(crate) const BOUNDS: (i32, i32) = (MIN, MAX);

    /// `value` if it is within the bounds.
    pub fn new(value: i64) -> Option<Self> {
        let value = i32::try_from(value).ok()?;
        (MIN..=MAX).contains(&value).then_some(Self(value))
    }

    /// The number.
    pub fn get(self) -> i32 {
        self.0
    }
}
