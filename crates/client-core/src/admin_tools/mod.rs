//! Administration tools shared by the MCP and the bot (F85 to F90):
//! list of tools and schemas of their arguments ([`ToolSpec`]), validated
//! call ([`ToolCall`]), execution on a connection ([`AdminLink`]) and
//! text returned to the LLM ([`ToolReply`]).
//!
//! No configuration logic here: the tools send TOML to the
//! server through the protocol and return what it answers. Rights are
//! checked by the server; a refusal is explained to the LLM.

mod call;
mod describe;
mod execute;
mod explain;
mod link;
mod managed;
mod spec;

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;

pub use call::{ToolCall, ToolError};
pub use describe::ToolReply;
pub use execute::{call_tool, execute};
pub use link::{AdminLink, ConfigLink, LinkError, ModerationLink, Presence, PresenceLink};
pub use managed::ManagerLink;
pub use spec::{ToolName, ToolSpec, tool_specs};
