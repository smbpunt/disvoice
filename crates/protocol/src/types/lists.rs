//! Bounded lists, validated at construction: length, duplicates and order.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

/// Validation rule of a bounded list.
pub trait ListRule {
    /// Element of the list.
    type Item;
    /// Name of the field, repeated in errors.
    const FIELD: &'static str;
    /// Minimum number of elements.
    const MIN: usize;
    /// Maximum number of elements.
    const MAX: usize;
    /// What the list requires beyond its length: no duplicates, an order.
    fn check(items: &[Self::Item]) -> Result<(), ValidationError>;
}

/// List whose length and content comply with the rule `R`. In JSON: a
/// list.
pub struct BoundedList<R: ListRule> {
    items: Vec<R::Item>,
}

impl<R: ListRule> BoundedList<R> {
    /// Validates and builds the list.
    pub fn new(items: Vec<R::Item>) -> Result<Self, ValidationError> {
        if !(R::MIN..=R::MAX).contains(&items.len()) {
            return Err(ValidationError::OutOfRange {
                field: R::FIELD,
                min: R::MIN as u64,
                max: R::MAX as u64,
                actual: items.len() as u64,
            });
        }
        R::check(&items)?;
        Ok(Self { items })
    }

    /// Elements, in the order of the list.
    pub fn as_slice(&self) -> &[R::Item] {
        &self.items
    }

    /// The same elements in ascending order; for a rule that requires no other.
    pub(crate) fn in_order(mut self) -> Self
    where
        R::Item: Ord,
    {
        self.items.sort();
        self
    }

    /// Returns the elements.
    pub fn into_inner(self) -> Vec<R::Item> {
        self.items
    }
}

/// An empty list, for a rule that allows it.
impl<R: ListRule> Default for BoundedList<R> {
    fn default() -> Self {
        const { assert!(R::MIN == 0, "this list cannot be empty") };
        Self { items: Vec::new() }
    }
}

/// Refuses two elements with the same key.
pub(crate) fn unique_by<T, K: PartialEq>(
    items: &[T],
    key: impl Fn(&T) -> K,
    field: &'static str,
) -> Result<(), ValidationError> {
    let duplicate = items
        .iter()
        .enumerate()
        .any(|(index, item)| items[..index].iter().any(|other| key(other) == key(item)));
    if duplicate {
        Err(ValidationError::Duplicate { field })
    } else {
        Ok(())
    }
}

/// Refuses two neighbours that are not in the order `in_order`.
pub(crate) fn ordered_by<T>(
    items: &[T],
    in_order: impl Fn(&T, &T) -> bool,
    field: &'static str,
) -> Result<(), ValidationError> {
    if items.windows(2).all(|pair| in_order(&pair[0], &pair[1])) {
        Ok(())
    } else {
        Err(ValidationError::Inconsistent { field })
    }
}

impl<R: ListRule> Clone for BoundedList<R>
where
    R::Item: Clone,
{
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
        }
    }
}

impl<R: ListRule> PartialEq for BoundedList<R>
where
    R::Item: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<R: ListRule> Eq for BoundedList<R> where R::Item: Eq {}

impl<R: ListRule> fmt::Debug for BoundedList<R>
where
    R::Item: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.items).finish()
    }
}

impl<R: ListRule> Serialize for BoundedList<R>
where
    R::Item: Serialize,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.items.serialize(serializer)
    }
}

impl<'de, R: ListRule> Deserialize<'de> for BoundedList<R>
where
    R::Item: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let items = Vec::<R::Item>::deserialize(deserializer)?;
        Self::new(items).map_err(serde::de::Error::custom)
    }
}
