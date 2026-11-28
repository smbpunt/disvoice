//! Texte rendu au LLM : résultats des outils, et refus expliqués avec ce
//! qu'il faut faire ensuite. Fonctions pures.

use std::fmt::Write as _;

use disvoice_protocol::{BanDuration, ChangeAction, ConfigChange, PublicKey, Role, UserId};

use super::call::ToolError;
use super::link::Presence;
use super::spec::ToolName;
use crate::requests::{ConfigOutcome, ServerConfig};

/// Réponse d'un outil au LLM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolReply {
    /// L'outil a abouti.
    Done(String),
    /// L'outil n'a rien fait : pourquoi, et quoi faire.
    Refused(String),
}

impl ToolReply {
    /// Texte de la réponse.
    pub fn text(&self) -> &str {
        match self {
            ToolReply::Done(text) | ToolReply::Refused(text) => text,
        }
    }

    /// L'outil a-t-il été refusé ?
    pub fn is_refused(&self) -> bool {
        match self {
            ToolReply::Done(_) => false,
            ToolReply::Refused(_) => true,
        }
    }
}

/// Résultat de `read_config`.
pub(crate) fn config(config: &ServerConfig) -> String {
    format!(
        "Révision : {}\n(à passer en base_revision à plan_config et apply_config)\n\n{}",
        config.revision, config.toml
    )
}

/// Résultat de `plan_config`.
pub(crate) fn plan(plan: &ConfigOutcome) -> String {
    if plan.changes.is_empty() {
        return format!(
            "Aucun changement : ce TOML correspond déjà à l'état du serveur (révision {}).",
            plan.revision
        );
    }
    let mut text = format!(
        "Plan sur la révision {}, rien n'est encore modifié :\n",
        plan.revision
    );
    push_changes(&mut text, &plan.changes);
    if plan
        .changes
        .iter()
        .any(|change| change.action == ChangeAction::Delete)
    {
        text.push_str(
            "Ce plan supprime des éléments : apply_config le refusera sans allow_deletions \
             à true. Montrer ces suppressions à l'utilisateur et obtenir son accord avant.",
        );
    }
    text
}

/// Résultat de `apply_config`.
pub(crate) fn applied(applied: &ConfigOutcome) -> String {
    if applied.changes.is_empty() {
        return format!(
            "Rien à appliquer : ce TOML correspond déjà à l'état du serveur (révision {}).",
            applied.revision
        );
    }
    let mut text = format!(
        "Configuration appliquée. Nouvelle révision : {}\n",
        applied.revision
    );
    push_changes(&mut text, &applied.changes);
    text
}

fn push_changes(text: &mut String, changes: &[ConfigChange]) {
    for change in changes {
        let action = match change.action {
            ChangeAction::Create => "création",
            ChangeAction::Modify => "modification",
            ChangeAction::Delete => "suppression",
            ChangeAction::Restart => "au redémarrage du serveur seulement",
        };
        // Écrire dans une `String` ne peut pas échouer.
        let _ = writeln!(text, "- [{action}] {}", change.summary.as_str());
    }
}

/// Résultat de `list_users`.
pub(crate) fn users(presence: &Presence) -> String {
    let mut text = format!("{} utilisateur(s) connecté(s) :\n", presence.users.len());
    for user in &presence.users {
        let role = match user.role {
            Role::Admin => "admin",
            Role::Member => "membre",
        };
        let me = if user.user_id == presence.me {
            ", cette session"
        } else {
            ""
        };
        let _ = writeln!(
            text,
            "- user_id {} : {} ({role}{me})",
            user.user_id, user.nickname
        );
    }
    text
}

/// Résultat de `kick`.
pub(crate) fn kicked(user_id: UserId) -> String {
    format!("Utilisateur {user_id} expulsé : il peut revenir.")
}

/// Résultat de `ban`.
pub(crate) fn banned(user_id: UserId, duration: BanDuration) -> String {
    match duration {
        BanDuration::Permanent => format!("Utilisateur {user_id} banni définitivement."),
        BanDuration::Temporary { seconds } => {
            format!("Utilisateur {user_id} banni pour {} s.", seconds.get())
        }
    }
}

/// Résultat de `unban`.
pub(crate) fn unbanned(public_key: PublicKey) -> String {
    format!("Bannissement de la clé {public_key} levé.")
}

/// Appel refusé avant envoi au serveur.
pub(crate) fn invalid_call(error: &ToolError) -> String {
    match error {
        ToolError::UnknownTool(name) => {
            let names: Vec<&str> = ToolName::ALL.iter().map(|tool| tool.as_str()).collect();
            format!(
                "Outil inconnu : {name}. Outils disponibles : {}.",
                names.join(", ")
            )
        }
        ToolError::InvalidArguments { tool, reason } => format!(
            "Arguments de {} invalides, rien n'a été envoyé au serveur : {reason}",
            tool.as_str()
        ),
    }
}
