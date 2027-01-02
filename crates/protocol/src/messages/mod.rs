//! WebSocket messages, in each direction.

pub(crate) mod auth;
pub(crate) mod client;
pub(crate) mod config_events;
pub(crate) mod config_requests;
pub(crate) mod direct_events;
pub(crate) mod direct_requests;
pub(crate) mod edits;
pub(crate) mod file_requests;
pub(crate) mod frame;
pub(crate) mod gifs;
pub(crate) mod history;
pub(crate) mod link_preview;
pub(crate) mod members;
pub(crate) mod playback_events;
pub(crate) mod playback_requests;
pub(crate) mod priority;
pub(crate) mod profile_events;
pub(crate) mod profile_requests;
pub(crate) mod roles;
pub(crate) mod server;
pub(crate) mod settings;
pub(crate) mod storage;
pub(crate) mod theme;
pub(crate) mod video;
pub(crate) mod welcome;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests_v3;

#[cfg(test)]
mod tests_v4;

#[cfg(test)]
mod tests_v5;

#[cfg(test)]
mod tests_v6;

#[cfg(test)]
mod tests_v8;

#[cfg(test)]
mod tests_v9;

#[cfg(test)]
mod tests_v10;

#[cfg(test)]
mod tests_v11;

#[cfg(test)]
mod tests_v12;

#[cfg(test)]
mod tests_v13;

#[cfg(test)]
pub(crate) mod tests_v14;

#[cfg(test)]
mod tests_v15;

#[cfg(test)]
mod tests_v16;

#[cfg(test)]
mod tests_v17;

#[cfg(test)]
mod tests_v18;
