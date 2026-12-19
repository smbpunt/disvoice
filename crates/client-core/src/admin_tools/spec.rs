//! List of tools: name, description and argument schema. A single
//! source for the MCP and the bot: the schema is derived from the structs that
//! [`ToolCall::parse`](super::ToolCall::parse) reads, so it cannot
//! drift from them.

use schemars::JsonSchema;
use serde_json::{Map, Value};

use super::arguments::{
    ApplyArguments, ApplyCleanupArguments, BanArguments, NoArguments, PlanArguments,
    PlanCleanupArguments, UnbanArguments, UserArguments,
};

/// Administration tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolName {
    /// Read the current configuration (F87).
    ReadConfig,
    /// Say what a TOML would change, without modifying anything (F88).
    PlanConfig,
    /// Apply a TOML (F89).
    ApplyConfig,
    /// List connected users (F90).
    ListUsers,
    /// Kick (F90).
    Kick,
    /// Ban (F90).
    Ban,
    /// Unban (F90).
    Unban,
    /// Read the view of the storage (F255, F262).
    ReadStorage,
    /// Say what a cleanup would remove, without removing anything (F256,
    /// F262).
    PlanCleanup,
    /// Perform a cleanup (F256, F262).
    ApplyCleanup,
}

impl ToolName {
    /// All the tools, in presentation order.
    pub const ALL: [ToolName; 10] = [
        ToolName::ReadConfig,
        ToolName::PlanConfig,
        ToolName::ApplyConfig,
        ToolName::ListUsers,
        ToolName::Kick,
        ToolName::Ban,
        ToolName::Unban,
        ToolName::ReadStorage,
        ToolName::PlanCleanup,
        ToolName::ApplyCleanup,
    ];

    /// Name of the tool, as the LLM calls it.
    pub fn as_str(self) -> &'static str {
        match self {
            ToolName::ReadConfig => "read_config",
            ToolName::PlanConfig => "plan_config",
            ToolName::ApplyConfig => "apply_config",
            ToolName::ListUsers => "list_users",
            ToolName::Kick => "kick",
            ToolName::Ban => "ban",
            ToolName::Unban => "unban",
            ToolName::ReadStorage => "read_storage",
            ToolName::PlanCleanup => "plan_cleanup",
            ToolName::ApplyCleanup => "apply_cleanup",
        }
    }

    /// Tool of that name; `None` if it does not exist.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.as_str() == name)
    }

    /// Name, description and argument schema of the tool.
    pub fn spec(self) -> ToolSpec {
        let description = self.description();
        let input_schema = match self {
            ToolName::ReadConfig | ToolName::ListUsers | ToolName::ReadStorage => {
                schema::<NoArguments>()
            }
            ToolName::PlanConfig => schema::<PlanArguments>(),
            ToolName::ApplyConfig => schema::<ApplyArguments>(),
            ToolName::Kick => schema::<UserArguments>(),
            ToolName::Ban => schema::<BanArguments>(),
            ToolName::Unban => schema::<UnbanArguments>(),
            ToolName::PlanCleanup => schema::<PlanCleanupArguments>(),
            ToolName::ApplyCleanup => schema::<ApplyCleanupArguments>(),
        };
        ToolSpec {
            name: self,
            description,
            input_schema,
        }
    }

    fn description(self) -> &'static str {
        match self {
            ToolName::ReadConfig => READ_CONFIG,
            ToolName::PlanConfig => PLAN_CONFIG,
            ToolName::ApplyConfig => APPLY_CONFIG,
            ToolName::ListUsers => LIST_USERS,
            ToolName::Kick => KICK,
            ToolName::Ban => BAN,
            ToolName::Unban => UNBAN,
            ToolName::ReadStorage => READ_STORAGE,
            ToolName::PlanCleanup => PLAN_CLEANUP,
            ToolName::ApplyCleanup => APPLY_CLEANUP,
        }
    }
}

const READ_CONFIG: &str = "Lit la configuration complète du serveur Disvoice : TOML commenté (même \
    texte que son fichier disvoice.toml) et révision. À lire avant tout plan : \
    le TOML voulu se construit en modifiant ce texte, et la révision se passe \
    à plan_config et apply_config. Il porte aussi, par canal, le droit \
    d'envoyer des fichiers (files = \"everyone\", \"admins\" ou \"nobody\") et \
    la rétention (keep_files, keep_messages = \"forever\", 7, 30, 90 ou 365 \
    jours), et dans [storage] la taille maximale d'un fichier (max_file_mb), \
    les quotas (total_quota_mb, member_quota_mb ; absents : aucun ; \
    total_quota_mb refusé s'il est fixé par la variable DISVOICE_TOTAL_QUOTA_MB \
    du serveur), le seuil de l'alerte de stockage (alert_percent, de 1 à 100) et la \
    banque de GIF (gif_library = \"enabled\" ou \"disabled\"). Le contenu de la \
    banque de GIF ne se gère pas par ces outils. [profile] active ou désactive \
    les parties du profil des membres (photos, links, taglines = true ou \
    false) ; désactiver une partie ne supprime rien et ne demande pas \
    allow_deletions. Aucun outil ne modifie le profil d'un membre. \
    [direct_messages] règle les messages privés : enabled et groups (true ou \
    false, les groupes seuls avec groups), keep (rétention de tous les \
    messages privés : \"forever\", 7, 30, 90 ou 365 jours) ; server_photo \
    (true ou false, à la racine, à côté de name) active ou désactive la photo \
    du serveur. Désactiver les messages privés, les groupes ou la photo ne \
    supprime rien. Aucune conversation n'apparaît dans ce TOML, et aucun \
    outil n'ouvre, ne liste ni ne lit une conversation privée.";

const PLAN_CONFIG: &str = "Dit en clair ce qu'appliquer ce TOML changerait (créations, renommages, \
    réglages, suppressions avec le nombre de messages perdus, rétention \
    raccourcie avec ce qu'elle retirerait tout de suite, celle des canaux \
    comme keep de [direct_messages]), sans rien modifier. Activer ou \
    désactiver [direct_messages] (enabled, groups) ou server_photo est une \
    modification, jamais une suppression. \
    Le TOML est la configuration complète voulue : un canal ou une catégorie \
    absent est supprimé. Refusé si la configuration a changé depuis la \
    révision lue.";

const APPLY_CONFIG: &str = "Applique ce TOML (configuration complète voulue), en entier ou pas du \
    tout. Toute suppression (canal et son historique, catégorie, admin, \
    bannissement, rétention raccourcie qui retire des messages ou des \
    fichiers) est refusée sauf avec allow_deletions à true : ne le mettre \
    qu'après avoir montré le plan à l'utilisateur et obtenu son accord. \
    Refusé si la configuration a changé depuis la révision lue.";

const LIST_USERS: &str = "Liste les utilisateurs connectés au serveur, avec leur profil : \
    identifiant, pseudo, rôle, statut, accroche, liens, photo (présente ou non), \
    date d'arrivée et nombre de messages. Un membre Invisible hors vocal n'y \
    figure pas ; en vocal, il y figure « en ligne ». Ne modifie rien.";

const KICK: &str = "Expulse un utilisateur connecté (identifiant donné par list_users) ; il \
    peut revenir aussitôt.";

const BAN: &str = "Bannit un utilisateur (identifiant donné par list_users), définitivement \
    ou pour une durée, et le déconnecte. Pour débannir : unban avec sa clé \
    publique, lue dans les blocs [[bans]] de read_config.";

const UNBAN: &str = "Lève le bannissement d'une identité, désignée par sa clé publique \
    (champ public_key d'un bloc [[bans]] de read_config).";

const READ_STORAGE: &str = "Lit le stockage du serveur : taille de la base, des fichiers, de la banque \
    de GIF, messages privés (nombre de conversations, de messages, de fichiers \
    et leur poids, rien d'autre ; leurs fichiers comptent aussi dans les \
    fichiers), photo du serveur (aucune, ou son poids), place libre sur le \
    disque, taille maximale d'un fichier et quotas ; par canal, nombre de \
    messages, de fichiers et leur poids (channel_id) ; les 20 plus gros \
    fichiers (file_id). Aucune conversation privée n'est dans la liste par \
    canal ni dans les plus gros fichiers. Ne modifie rien.";

const PLAN_CLEANUP: &str = "Dit ce qu'un nettoyage retirerait (messages, fichiers, octets), sans rien \
    supprimer : vider un canal (channel_messages, tous ses messages, épinglés \
    compris, et leurs fichiers), supprimer les fichiers d'un canal \
    (channel_files, les messages restent), les fichiers de plus de N jours sur \
    tout le serveur (files_older_than), un fichier (file) ou les messages \
    privés de plus de N jours, épinglés épargnés, et leurs fichiers \
    (direct_messages_older_than ; seuls leur nombre et leur poids sont \
    donnés). Les autres nettoyages ne touchent à aucune conversation privée. \
    À montrer à l'utilisateur avant apply_cleanup.";

const APPLY_CLEANUP: &str = "Fait un nettoyage (mêmes arguments que plan_cleanup) et dit ce qui est \
    réellement parti. Refusé sauf avec allow_deletions à true : ne le mettre \
    qu'après avoir montré le plan (plan_cleanup) à l'utilisateur et obtenu son \
    accord. Vider un canal sauvegarde d'abord la base du serveur ; purger les \
    messages privés, non.";

/// Description of a tool, to declare to the LLM.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Tool described.
    pub name: ToolName,
    /// What the tool does and when to use it.
    pub description: &'static str,
    /// JSON schema of the arguments (an object).
    pub input_schema: Map<String, Value>,
}

/// Description of all the tools, in the order of [`ToolName::ALL`].
pub fn tool_specs() -> Vec<ToolSpec> {
    ToolName::ALL.into_iter().map(ToolName::spec).collect()
}

/// JSON schema of an argument struct, without the `$schema` line.
fn schema<T: JsonSchema>() -> Map<String, Value> {
    let mut schema = schemars::schema_for!(T);
    schema.remove("$schema");
    schema.ensure_object().clone()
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

    /// Each schema is a closed object, and its fields are the ones read.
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
        assert_eq!(required.len(), 2, "allow_deletions is optional");
        assert!(apply["properties"]["allow_deletions"]["description"].is_string());
        let ban = ToolName::Ban.spec().input_schema;
        assert_eq!(ban["required"], serde_json::json!(["user_id"]));
        let cleanup = ToolName::ApplyCleanup.spec().input_schema;
        assert_eq!(cleanup["required"], serde_json::json!(["kind"]));
        let kinds: Vec<&Value> = cleanup["properties"]["kind"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .map(|kind| &kind["const"])
            .collect();
        assert_eq!(
            kinds,
            [
                "channel_messages",
                "channel_files",
                "files_older_than",
                "file",
                "direct_messages_older_than"
            ]
        );
        assert!(
            !serde_json::to_string(&cleanup).unwrap().contains("$ref"),
            "the kind is inlined: {cleanup:?}"
        );
    }

    /// `days` is bounded in the schema; identifiers stay plain integers.
    #[test]
    fn cleanup_schemas_bound_the_days() {
        for tool in [ToolName::PlanCleanup, ToolName::ApplyCleanup] {
            let days = &tool.spec().input_schema["properties"]["days"];
            assert_eq!(days["minimum"], 1, "{tool:?}: {days}");
            assert_eq!(days["maximum"], 3650, "{tool:?}: {days}");
            let schema = tool.spec().input_schema;
            for id in ["channel_id", "file_id"] {
                let field = &schema["properties"][id];
                assert_eq!(
                    field["type"],
                    serde_json::json!(["integer", "null"]),
                    "{field}"
                );
            }
        }
        let kick = ToolName::Kick.spec().input_schema;
        assert_eq!(kick["properties"]["user_id"]["type"], "integer");
    }

    /// F262: the configuration tools name the settings of V1.6, and say
    /// that the content of the GIF library is not theirs.
    #[test]
    fn configuration_tools_name_the_storage_settings() {
        let read = ToolName::ReadConfig.spec().description;
        for key in [
            "files",
            "keep_files",
            "keep_messages",
            "[storage]",
            "max_file_mb",
            "total_quota_mb",
            "member_quota_mb",
            "gif_library",
        ] {
            assert!(read.contains(key), "{key}");
        }
        assert!(read.contains("Le contenu de la banque de GIF ne se gère pas"));
        assert!(
            ToolName::ApplyConfig
                .spec()
                .description
                .contains("rétention")
        );
    }

    /// F371: the configuration tools name `[direct_messages]` and
    /// `server_photo`, and say that no conversation is in the TOML; the
    /// storage tools name the purge of the direct messages.
    #[test]
    fn tools_describe_the_direct_messages_without_reading_them() {
        for tool in [ToolName::ReadConfig, ToolName::PlanConfig] {
            let description = tool.spec().description;
            for key in ["[direct_messages]", "server_photo"] {
                assert!(description.contains(key), "{tool:?}: {key}");
            }
        }
        let read = ToolName::ReadConfig.spec().description;
        for key in ["enabled", "groups", "keep"] {
            assert!(read.contains(key), "{key}");
        }
        assert!(read.contains("Aucune conversation n'apparaît dans ce TOML"));
        assert!(read.contains("aucun outil n'ouvre, ne liste ni ne lit une conversation"));
        let storage = ToolName::ReadStorage.spec().description;
        assert!(storage.contains("messages privés"), "{storage}");
        assert!(storage.contains("photo du serveur"), "{storage}");
        for tool in [ToolName::PlanCleanup, ToolName::ApplyCleanup] {
            let days = &tool.spec().input_schema["properties"]["days"]["description"];
            assert!(
                days.as_str()
                    .unwrap()
                    .contains("direct_messages_older_than"),
                "{tool:?}: {days}"
            );
        }
        assert!(
            ToolName::PlanCleanup
                .spec()
                .description
                .contains("direct_messages_older_than")
        );
    }

    /// F313: the MCP and the bot share this list, and V1.7 adds no tool
    /// to it. `[profile]` goes through the configuration tools, and no
    /// tool changes the profile of a member.
    #[test]
    fn no_tool_writes_a_profile() {
        let names: Vec<&str> = ToolName::ALL.iter().map(|tool| tool.as_str()).collect();
        assert_eq!(
            names,
            [
                "read_config",
                "plan_config",
                "apply_config",
                "list_users",
                "kick",
                "ban",
                "unban",
                "read_storage",
                "plan_cleanup",
                "apply_cleanup",
            ]
        );
        let read = ToolName::ReadConfig.spec().description;
        for key in ["[profile]", "photos", "links", "taglines"] {
            assert!(read.contains(key), "{key}");
        }
        assert!(read.contains("Aucun outil ne modifie le profil d'un membre."));
    }
}
