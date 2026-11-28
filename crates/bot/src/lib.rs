//! Bot LLM administrateur d'un serveur Disvoice (F91 à F98), au-dessus de
//! `client-core` sans la chaîne audio.
//!
//! Le bot se connecte comme un client, avec sa propre identité déclarée
//! admin, ne lit qu'un canal réservé aux admins et n'obéit qu'aux admins.
//! Ses outils sont ceux du MCP (`client-core::admin_tools`), sur le même
//! moteur ; les actions destructives attendent « confirmer CODE ».
//!
//! Logique pure, testable sans réseau ni horloge réelle : [`conversation`],
//! [`confirm`], [`reply`], [`limiter`], [`llm::sse`] et les décodeurs des
//! fournisseurs. `run` est une boucle fine autour du `ServerManager`.

#![warn(missing_docs)]

pub mod config;
pub mod confirm;
mod conversation;
pub mod errors;
mod init;
mod limiter;
pub mod llm;
mod reply;
mod run;
mod session;
mod turn;

pub use init::{init, load};
pub use run::{BotSetup, run};
pub use turn::SYSTEM_PROMPT;
