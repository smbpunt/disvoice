//! Shared protocol types.

pub(crate) mod avatar;
pub(crate) mod binary;
pub(crate) mod bounded;
pub(crate) mod chat;
pub(crate) mod config;
pub(crate) mod content;
pub(crate) mod direct;
pub(crate) mod direct_members;
pub(crate) mod emoji;
pub(crate) mod explain;
pub(crate) mod files;
pub(crate) mod gifs;
pub(crate) mod ids;
pub(crate) mod impact;
pub(crate) mod link_preview;
pub(crate) mod lists;
pub(crate) mod members;
pub(crate) mod mention;
pub(crate) mod model;
pub(crate) mod opus;
pub(crate) mod playback;
pub(crate) mod playback_control;
pub(crate) mod playback_note;
pub(crate) mod playback_queue;
pub(crate) mod preview_address;
pub(crate) mod preview_host;
pub(crate) mod preview_text;
pub(crate) mod priority;
pub(crate) mod profile;
pub(crate) mod roles;
pub(crate) mod settings;
pub(crate) mod share;
pub(crate) mod spans;
pub(crate) mod storage;
pub(crate) mod text;
pub(crate) mod theme;
pub(crate) mod token;
pub(crate) mod tracks;
pub(crate) mod upload;
pub(crate) mod values;
pub(crate) mod video;
pub(crate) mod views;
pub(crate) mod voice;
pub(crate) mod youtube;

#[cfg(test)]
mod tests_v6;

#[cfg(test)]
mod tests_v8;

#[cfg(test)]
mod tests_v9;

#[cfg(test)]
mod tests_v10;

#[cfg(test)]
mod tests_v12;

#[cfg(test)]
mod tests_v13;

#[cfg(test)]
pub(crate) mod tests_v14;

#[cfg(test)]
mod tests_v15;

#[cfg(test)]
pub(crate) mod tests_v17;
