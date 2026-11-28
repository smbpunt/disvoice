//! Liste des outils : nom, description et schéma des arguments. Une seule
//! source pour le MCP et le bot : le schéma est tiré des structures que
//! [`ToolCall::parse`](super::ToolCall::parse) lit, il ne peut donc pas
//! s'en écarter.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

/// Outil d'administration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolName {
    /// Lire la configuration courante (F87).
    ReadConfig,
    /// Dire ce qu'un TOML changerait, sans rien modifier (F88).
    PlanConfig,
    /// Appliquer un TOML (F89).
    ApplyConfig,
    /// Lister les connectés (F90).
    ListUsers,
    /// Expulser (F90).
    Kick,
    /// Bannir (F90).
    Ban,
    /// Débannir (F90).
    Unban,
}

impl ToolName {
    /// Tous les outils, dans l'ordre de présentation.
    pub const ALL: [ToolName; 7] = [
        ToolName::ReadConfig,
        ToolName::PlanConfig,
        ToolName::ApplyConfig,
        ToolName::ListUsers,
        ToolName::Kick,
        ToolName::Ban,
        ToolName::Unban,
    ];

    /// Nom de l'outil, tel que le LLM l'appelle.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolName::ReadConfig => "read_config",
            ToolName::PlanConfig => "plan_config",
            ToolName::ApplyConfig => "apply_config",
            ToolName::ListUsers => "list_users",
            ToolName::Kick => "kick",
            ToolName::Ban => "ban",
            ToolName::Unban => "unban",
        }
    }

    /// Outil de ce nom ; `None` s'il n'existe pas.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.as_str() == name)
    }

    /// Nom, description et schéma des arguments de l'outil.
    pub fn spec(self) -> ToolSpec {
        let description = self.description();
        let input_schema = match self {
            ToolName::ReadConfig | ToolName::ListUsers => schema::<NoArguments>(),
            ToolName::PlanConfig => schema::<PlanArguments>(),
            ToolName::ApplyConfig => schema::<ApplyArguments>(),
            ToolName::Kick => schema::<UserArguments>(),
            ToolName::Ban => schema::<BanArguments>(),
            ToolName::Unban => schema::<UnbanArguments>(),
        };
        ToolSpec {
            name: self,
            description,
            input_schema,
        }
    }

    fn description(self) -> &'static str {
        match self {
            ToolName::ReadConfig => {
                "Lit la configuration complète du serveur Disvoice : TOML commenté (même \
                 texte que son fichier disvoice.toml) et révision. À lire avant tout plan : \
                 le TOML voulu se construit en modifiant ce texte, et la révision se passe \
                 à plan_config et apply_config."
            }
            ToolName::PlanConfig => {
                "Dit en clair ce qu'appliquer ce TOML changerait (créations, renommages, \
                 suppressions avec le nombre de messages perdus), sans rien modifier. Le \
                 TOML est la configuration complète voulue : un canal ou une catégorie \
                 absent est supprimé. Refusé si la configuration a changé depuis la \
                 révision lue."
            }
            ToolName::ApplyConfig => {
                "Applique ce TOML (configuration complète voulue), en entier ou pas du \
                 tout. Toute suppression (canal et son historique, catégorie, admin, \
                 bannissement) est refusée sauf avec allow_deletions à true : ne le mettre \
                 qu'après avoir montré le plan à l'utilisateur et obtenu son accord. \
                 Refusé si la configuration a changé depuis la révision lue."
            }
            ToolName::ListUsers => {
                "Liste les utilisateurs connectés au serveur : identifiant, pseudo et rôle."
            }
            ToolName::Kick => {
                "Expulse un utilisateur connecté (identifiant donné par list_users) ; il \
                 peut revenir aussitôt."
            }
            ToolName::Ban => {
                "Bannit un utilisateur (identifiant donné par list_users), définitivement \
                 ou pour une durée, et le déconnecte. Pour débannir : unban avec sa clé \
                 publique, lue dans les blocs [[bans]] de read_config."
            }
            ToolName::Unban => {
                "Lève le bannissement d'une identité, désignée par sa clé publique \
                 (champ public_key d'un bloc [[bans]] de read_config)."
            }
        }
    }
}

/// Description d'un outil, à déclarer au LLM.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Outil décrit.
    pub name: ToolName,
    /// Ce que fait l'outil et quand l'utiliser.
    pub description: &'static str,
    /// Schéma JSON des arguments (un objet).
    pub input_schema: Map<String, Value>,
}

/// Description de tous les outils, dans l'ordre de [`ToolName::ALL`].
pub fn tool_specs() -> Vec<ToolSpec> {
    ToolName::ALL.into_iter().map(ToolName::spec).collect()
}

/// Schéma JSON d'une structure d'arguments, sans la ligne `$schema`.
fn schema<T: JsonSchema>() -> Map<String, Value> {
    let mut schema = schemars::schema_for!(T);
    schema.remove("$schema");
    schema.ensure_object().clone()
}

/// Aucun argument.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoArguments {}

/// Arguments de `plan_config`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanArguments {
    /// Configuration complète voulue, en TOML (32 Kio au plus).
    pub(crate) toml: String,
    /// Révision rendue par read_config (64 caractères hexadécimaux).
    pub(crate) base_revision: String,
}

/// Arguments de `apply_config`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApplyArguments {
    /// Configuration complète voulue, en TOML (32 Kio au plus).
    pub(crate) toml: String,
    /// Révision rendue par read_config (64 caractères hexadécimaux).
    pub(crate) base_revision: String,
    /// Accepte les suppressions (canaux et leur historique, catégories,
    /// admins, bannissements). Faux par défaut : seulement après accord
    /// explicite de l'utilisateur sur le plan.
    #[serde(default)]
    pub(crate) allow_deletions: bool,
}

/// Arguments de `kick`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserArguments {
    /// Identifiant de l'utilisateur, donné par list_users.
    pub(crate) user_id: u64,
}

/// Arguments de `ban`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BanArguments {
    /// Identifiant de l'utilisateur, donné par list_users.
    pub(crate) user_id: u64,
    /// Durée du bannissement en secondes ; absent : définitif.
    #[serde(default)]
    pub(crate) duration_seconds: Option<u64>,
}

/// Arguments de `unban`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnbanArguments {
    /// Clé publique de l'identité bannie (64 caractères hexadécimaux).
    pub(crate) public_key: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_are_unique() {
        for tool in ToolName::ALL {
            assert_eq!(ToolName::from_name(tool.as_str()), Some(tool));
        }
        assert_eq!(ToolName::from_name("drop_database"), None);
    }

    /// Chaque schéma est un objet fermé, et ses champs sont ceux lus.
    #[test]
    fn schemas_describe_the_arguments() {
        let specs = tool_specs();
        assert_eq!(specs.len(), ToolName::ALL.len());
        for spec in &specs {
            assert_eq!(spec.input_schema["type"], "object", "{:?}", spec.name);
            assert_eq!(spec.input_schema["additionalProperties"], false);
            assert!(!spec.input_schema.contains_key("$schema"));
            assert!(!spec.description.is_empty());
        }
        let apply = ToolName::ApplyConfig.spec().input_schema;
        let required = apply["required"].as_array().unwrap();
        assert_eq!(required.len(), 2, "allow_deletions est facultatif");
        assert!(apply["properties"]["allow_deletions"]["description"].is_string());
        let ban = ToolName::Ban.spec().input_schema;
        assert_eq!(ban["required"], serde_json::json!(["user_id"]));
    }
}
