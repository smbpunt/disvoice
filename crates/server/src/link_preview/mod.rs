//! Link previews (F381 to F428). Protocol 10 is spoken, but no preview is
//! loaded yet: the requests are refused and nothing is sent.
//!
//! The reading of a page or of a YouTube oEmbed answer and the cleaning of
//! their texts are pure code (T143), and so is the re-encoding of a picture
//! (T144, `picture`, whose GIF code the drop folder of the GIF library
//! shares); none is called for a preview yet.

pub(crate) mod frame;
mod gate;
mod limits;
mod link;
mod log;
mod page;
pub(crate) mod picture;
mod pipeline;
mod prepare;
mod publish;
mod queue;
mod reading;
mod requests;
mod serve;
mod service;
pub(crate) mod settings;
pub(crate) mod store;
pub(crate) mod stored;
#[cfg(test)]
mod test_random;
mod text;
mod youtube;

pub(crate) use link::first_link_of;
pub(crate) use pipeline::Loader;
pub(crate) use requests::handle;
pub(crate) use serve::readable_preview;
pub(crate) use service::{Previews, spawn};
