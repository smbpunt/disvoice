//! Every message of the protocol with its meaning: the value that this version
//! reads in it. The frozen sets are written from here, and read back to here.
//!
//! An example that a stable version published never changes: one field more in
//! the protocol is written here with its default value, and gets examples of its
//! own. Each `Enumeration::Variant` is written in full, since a test looks for
//! all of them in these files.

mod chat;
mod client;
mod client_features;
mod client_media;
mod client_rights;
mod companion;
mod proofs;
mod server;
mod server_events;
mod server_features;
mod server_media;
mod server_rights;
mod shared;
mod state;

pub use companion::{blocks, from_companion, to_companion};
pub use proofs::{Proof, proofs};
pub use shared::REQUEST;

use disvoice_protocol::{ClientMessage, ServerMessage};

/// Messages, each with what sets it apart from the others of its type.
pub type Examples<M> = Vec<(&'static str, M)>;

/// What a client sends.
pub fn client_messages() -> Examples<ClientMessage> {
    let mut all = client::examples();
    all.extend(client_features::examples());
    all.extend(client_media::examples());
    all.extend(client_rights::examples());
    all
}

/// What the server sends to a client.
pub fn server_messages() -> Examples<ServerMessage> {
    let mut all = server::examples();
    all.extend(server_events::examples());
    all.extend(server_features::examples());
    all.extend(server_media::examples());
    all.extend(server_rights::examples());
    all
}
