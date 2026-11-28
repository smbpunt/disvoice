//! Outils d'administration partagés par le MCP et le bot (F85 à F90) :
//! liste des outils et schémas de leurs arguments ([`ToolSpec`]), appel
//! validé ([`ToolCall`]), exécution sur une connexion ([`AdminLink`]) et
//! texte rendu au LLM ([`ToolReply`]).
//!
//! Aucune logique de configuration ici : les outils envoient du TOML au
//! serveur par le protocole et rendent ce qu'il répond. Les droits sont
//! vérifiés par le serveur ; un refus est expliqué au LLM.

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
