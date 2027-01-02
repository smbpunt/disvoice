//! Administration tools shared by the MCP and the bot (F85 to F90, F262):
//! list of tools and schemas of their arguments ([`ToolSpec`]), validated
//! call ([`ToolCall`]), execution on a connection ([`AdminLink`]) and
//! text returned to the LLM ([`ToolReply`]).
//!
//! No configuration logic here: the tools send TOML to the
//! server through the protocol and return what it answers. Rights are
//! checked by the server; a refusal is explained to the LLM.

mod arguments;
mod call;
mod cleanup;
mod describe;
mod execute;
mod explain;
mod human;
mod link;
mod managed;
mod preview;
mod quote;
mod spec;
mod storage;
mod users;

#[cfg(all(test, feature = "files"))]
mod direct_leak_tests;
#[cfg(test)]
mod direct_tests;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod storage_tests;
#[cfg(test)]
mod tests;
#[cfg(all(test, feature = "files"))]
mod users_tests;
#[cfg(test)]
mod version_tests;

pub use call::{ToolCall, ToolError};
pub use describe::ToolReply;
pub use execute::{call_tool, execute};
pub use explain::{stop_reason, version_refusal};
pub use human::Refusal;
pub use link::{
    AdminLink, ConfigLink, LinkError, MemberLink, ModerationLink, Presence, PresenceLink,
    StorageLink,
};
pub use managed::ManagerLink;
pub use preview::{
    CleanupPreview, ConfigPreview, execute_confirmed, preview_cleanup, preview_config,
};
pub use quote::{quoted, visible};
pub use spec::{ToolName, ToolSpec, tool_specs};
pub use storage::count_text;
pub use users::status_text;
