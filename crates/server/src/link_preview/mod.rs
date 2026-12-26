//! Link previews (F381 to F428): loaded by the server after a message is
//! sent or its first link edited (`service`), written if they still may be
//! (`store`), sent to the readers of the message (`publish`) and served by
//! `GET /previews` (`serve`); removed by the chat (`chat::previews`); set
//! by the admins and the configuration (`settings`, `domains`, `admin`).
//!
//! The reading of a page or of a YouTube oEmbed answer and the cleaning of
//! their texts are pure code, and so is the re-encoding of a picture
//! (`picture`, whose GIF code the drop folder of the GIF library shares).

mod admin;
pub(crate) mod domains;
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
pub(crate) mod text;
pub(crate) mod youtube;

pub(crate) use admin::publish as publish_settings;
pub(crate) use link::first_link_of;
pub(crate) use pipeline::Loader;
pub(crate) use requests::handle;
pub(crate) use serve::readable_preview;
pub(crate) use service::{Previews, spawn};
