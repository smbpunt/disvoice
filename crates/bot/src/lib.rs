//! LLM admin bot for a Disvoice server (F91 to F98), built on top of
//! `client-core` without the audio chain.
//!
//! The bot connects like a client, with its own identity declared admin,
//! reads only a channel reserved to admins and obeys only admins.
//! Its tools are those of the MCP (`client-core::admin_tools`), on the same
//! engine; destructive actions wait for "confirmer CODE".
//!
//! Pure logic, testable without network or real clock: [`conversation`],
//! [`confirm`], [`reply`], [`limiter`], [`llm::sse`] and the provider
//! decoders. `run` is a thin loop around the `ServerManager`.

#![warn(missing_docs)]

pub mod config;
pub mod confirm;
mod confirming;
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
