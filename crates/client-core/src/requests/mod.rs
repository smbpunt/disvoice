//! Typed requests on a connection: each waits for the server's `ack` and
//! returns its possible refusal (`forbidden`, `not_found`, `invalid_state`...) as
//! `ConnectionError::Rejected`.

mod admin;
mod chat;
mod config;
mod layout;
mod share;
mod voice;

pub use chat::HistoryPage;
pub use config::{ConfigOutcome, ServerConfig};
