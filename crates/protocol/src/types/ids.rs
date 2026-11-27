//! Identifiants attribués par le serveur.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::num::NonZeroU64;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::ValidationError;

/// Identifiant typé, strictement positif. Le paramètre `M` empêche de
/// confondre un identifiant d'utilisateur avec un identifiant de canal.
/// En JSON : un entier.
pub struct Id<M> {
    value: NonZeroU64,
    marker: PhantomData<fn() -> M>,
}

/// Marqueur des identifiants d'utilisateur.
#[derive(Debug)]
pub enum UserMarker {}
/// Marqueur des identifiants de canal.
#[derive(Debug)]
pub enum ChannelMarker {}
/// Marqueur des identifiants de catégorie.
#[derive(Debug)]
pub enum CategoryMarker {}
/// Marqueur des identifiants de message.
#[derive(Debug)]
pub enum MessageMarker {}

/// Identifiant d'un utilisateur (une identité connue du serveur).
pub type UserId = Id<UserMarker>;
/// Identifiant d'un canal.
pub type ChannelId = Id<ChannelMarker>;
/// Identifiant d'une catégorie.
pub type CategoryId = Id<CategoryMarker>;
/// Identifiant d'un message de chat.
pub type MessageId = Id<MessageMarker>;

impl<M> Id<M> {
    /// Construit un identifiant ; refuse zéro.
    pub fn new(value: u64) -> Result<Self, ValidationError> {
        NonZeroU64::new(value)
            .map(|value| Self {
                value,
                marker: PhantomData,
            })
            .ok_or(ValidationError::OutOfRange {
                field: "id",
                min: 1,
                max: u64::MAX,
                actual: value,
            })
    }

    /// Valeur numérique de l'identifiant.
    pub fn get(self) -> u64 {
        self.value.get()
    }
}

impl<M> Clone for Id<M> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<M> Copy for Id<M> {}

impl<M> PartialEq for Id<M> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<M> Eq for Id<M> {}

impl<M> PartialOrd for Id<M> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<M> Ord for Id<M> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<M> Hash for Id<M> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<M> fmt::Debug for Id<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.value)
    }
}

impl<M> fmt::Display for Id<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

impl<M> Serialize for Id<M> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u64(self.value.get())
    }
}

impl<'de, M> Deserialize<'de> for Id<M> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = u64::deserialize(deserializer)?;
        Self::new(raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_rejected() {
        assert!(UserId::new(0).is_err());
        assert!(serde_json::from_str::<ChannelId>("0").is_err());
    }

    #[test]
    fn round_trips_as_integer() {
        let id = MessageId::new(42).unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "42");
        assert_eq!(serde_json::from_str::<MessageId>("42").unwrap(), id);
    }
}
