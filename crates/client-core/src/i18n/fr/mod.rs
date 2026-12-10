//! Catalogue français : une fonction par domaine, un `match` exhaustif
//! sans `_ =>`. Les textes sont ceux de la spécification, mot pour mot.

#[cfg(feature = "share")]
pub(super) mod admin;
#[cfg(feature = "share")]
pub(super) mod alerts;
#[cfg(feature = "audio")]
pub(super) mod audio;
#[cfg(feature = "share")]
pub(super) mod chat;
pub(super) mod common;
#[cfg(feature = "share")]
pub(super) mod connection;
#[cfg(feature = "share")]
pub(super) mod format;
#[cfg(feature = "share")]
pub(super) mod formatting;
pub(super) mod identity;
pub(super) mod input;
#[cfg(feature = "share")]
pub(super) mod library;
#[cfg(feature = "share")]
pub(super) mod pins;
#[cfg(feature = "share")]
pub(super) mod reactions;
#[cfg(feature = "share")]
pub(super) mod replies;
#[cfg(feature = "share")]
pub(super) mod servers;
#[cfg(feature = "share")]
pub(super) mod settings;
#[cfg(feature = "share")]
pub(super) mod share;
#[cfg(feature = "share")]
pub(super) mod voice;
#[cfg(feature = "share")]
pub(super) mod welcome;
