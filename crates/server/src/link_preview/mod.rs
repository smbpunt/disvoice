//! Link previews (F381 to F428). Protocol 10 is spoken, but no preview is
//! loaded yet: the requests are refused and nothing is sent.
//!
//! The reading of a page or of a YouTube oEmbed answer and the cleaning of
//! their texts are pure code (T143), not called by the server yet.
// Wired by T146 (pipeline of a preview): until then, the reading is only
// called by its tests.
#![allow(dead_code)]

mod link;
mod page;
mod reading;
mod requests;
#[cfg(test)]
mod test_random;
mod text;
mod youtube;

pub(crate) use requests::handle;
