//! Requêtes typées sur une connexion : chacune attend l'`ack` du serveur et
//! rend son refus éventuel (`forbidden`, `not_found`, `invalid_state`…) en
//! `ConnectionError::Rejected`.

mod admin;
mod chat;
mod config;
mod layout;
mod share;
mod voice;

pub use chat::HistoryPage;
pub use config::{ConfigOutcome, ServerConfig};
