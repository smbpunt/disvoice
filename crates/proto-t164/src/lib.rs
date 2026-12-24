//! T164 throwaway prototype (never merged): multi-track relay of the
//! `screen` session, and the load generator that T182 takes over.
//!
//! - `generator` + `picture` + `shaper` + `mark`: reusable, they know
//!   nothing about the prototype relay or its signaling;
//! - `relay`: receive loop, voice task and screen shards, built like
//!   `crates/server/src/voice`, whose `demux` and `keyframe` are included
//!   as they are;
//! - `signal`: throwaway JSON-lines signaling between the two binaries.

pub mod generator;
pub mod mark;
pub mod picture;
pub mod relay;
pub mod scenarios;
pub mod shaper;
pub mod signal;
/// Copy of `platform/src/share/windows/h264/sps.rs`.
#[cfg(test)]
#[allow(dead_code)]
mod sps_reader;
