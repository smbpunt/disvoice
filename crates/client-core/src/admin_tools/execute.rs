//! Exécution d'un appel d'outil sur un [`AdminLink`] : une requête au
//! serveur, puis sa réponse ou son refus mis en texte pour le LLM.

use serde_json::Value;

use super::call::ToolCall;
use super::describe::{self, ToolReply};
use super::explain;
use super::link::AdminLink;

/// Exécute un appel validé.
pub async fn execute<L: AdminLink>(link: &mut L, call: ToolCall) -> ToolReply {
    let tool = call.tool();
    let result = match call {
        ToolCall::ReadConfig => link
            .get_config()
            .await
            .map(|config| describe::config(&config)),
        ToolCall::PlanConfig {
            toml,
            base_revision,
        } => link
            .plan_config(toml, base_revision)
            .await
            .map(|plan| describe::plan(&plan)),
        ToolCall::ApplyConfig {
            toml,
            base_revision,
            deletions,
        } => link
            .apply_config(toml, base_revision, deletions)
            .await
            .map(|applied| describe::applied(&applied)),
        ToolCall::ListUsers => link
            .presence()
            .await
            .map(|presence| describe::users(&presence)),
        ToolCall::Kick { user_id } => link.kick(user_id).await.map(|()| describe::kicked(user_id)),
        ToolCall::Ban { user_id, duration } => link
            .ban(user_id, duration)
            .await
            .map(|()| describe::banned(user_id, duration)),
        ToolCall::Unban { public_key } => link
            .unban(public_key)
            .await
            .map(|()| describe::unbanned(public_key)),
    };
    match result {
        Ok(text) => ToolReply::Done(text),
        Err(error) => ToolReply::Refused(explain::failure(tool, &error, link.public_key())),
    }
}

/// Valide puis exécute l'appel de l'outil `name` avec les `arguments`
/// JSON reçus du LLM ; un appel invalide n'atteint pas le serveur.
pub async fn call_tool<L: AdminLink>(link: &mut L, name: &str, arguments: Value) -> ToolReply {
    match ToolCall::parse(name, arguments) {
        Ok(call) => execute(link, call).await,
        Err(error) => ToolReply::Refused(describe::invalid_call(&error)),
    }
}
