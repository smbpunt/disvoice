//! The music program (F545 to F547): a program apart, optional, that searches
//! YouTube and reads it for the server. It opens a WebSocket on `/music` with
//! a key that the admin declared, and answers what the server asks. It is no
//! member: it has no place in the registry of the sessions, and is told only
//! identifiers of videos and texts of searches.
//!
//! Nothing it sends is believed: only what was asked, within its bounds, and
//! the texts cleaned.
//!
//! - `auth`: who is let in, pure.
//! - `answer`, `listing`, `pending`: the requests in progress and what their
//!   answers are worth, pure; a playlist comes in several parts.
//! - `handle`: the only program connected, and the way to ask it something.
//! - `streams`: the pieces it reads and what it sends of them, pure; `sound`:
//!   what goes between its session and the voice task, which asks for them.
//! - `link`, `entry`, `session`: its connection, from `hello` to its end.

mod answer;
mod auth;
mod entry;
mod handle;
mod link;
mod listing;
mod pending;
mod session;
pub(crate) mod sound;
mod streams;

pub(crate) use handle::{Kept, Music, MusicError, Presence};
pub(crate) use listing::Listing;
pub(crate) use session::run;
