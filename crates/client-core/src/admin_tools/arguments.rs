//! Argument structs of the tools, as the LLM sends them. Their doc
//! comments become the descriptions of the JSON schema shown to the LLM:
//! they stay in French, like every text of the tools (F189).

use disvoice_protocol::MAX_CLEANUP_DAYS;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::cleanup::identifier_error;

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
    /// admins, bannissements, rétention raccourcie qui retire des messages
    /// ou des fichiers). Faux par défaut : seulement après accord explicite
    /// de l'utilisateur sur le plan.
    #[serde(default)]
    pub(crate) allow_deletions: bool,
}

/// Arguments de `kick`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserArguments {
    /// Identifiant de l'utilisateur, donné par list_users.
    #[serde(deserialize_with = "user_id")]
    pub(crate) user_id: u64,
}

/// Arguments de `ban`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BanArguments {
    /// Identifiant de l'utilisateur, donné par list_users.
    #[serde(deserialize_with = "user_id")]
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

/// Nettoyage voulu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub(crate) enum CleanupKind {
    /// Vider un canal : tous ses messages, épinglés compris, et leurs
    /// fichiers (channel_id).
    ChannelMessages,
    /// Supprimer les fichiers d'un canal ; les messages restent
    /// (channel_id).
    ChannelFiles,
    /// Supprimer les fichiers de plus de N jours, sur tout le serveur
    /// (days).
    FilesOlderThan,
    /// Supprimer un fichier (file_id).
    File,
    /// Supprimer les messages privés de plus de N jours, épinglés épargnés,
    /// et leurs fichiers (days). Rien d'une conversation n'est montré :
    /// seulement le nombre de messages, de fichiers et leur poids.
    DirectMessagesOlderThan,
}

/// Arguments de `plan_cleanup`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanCleanupArguments {
    /// Nettoyage : channel_messages (vider un canal), channel_files
    /// (fichiers d'un canal), files_older_than (fichiers de plus de N
    /// jours), file (un fichier), direct_messages_older_than (messages
    /// privés de plus de N jours).
    pub(crate) kind: CleanupKind,
    /// Canal (channel_id de read_storage) : pour channel_messages et
    /// channel_files seulement.
    #[serde(default, deserialize_with = "channel_id")]
    pub(crate) channel_id: Option<u64>,
    /// Âge en jours, de 1 à 3650 : pour files_older_than et
    /// direct_messages_older_than seulement.
    #[serde(default)]
    #[schemars(range(min = 1, max = MAX_CLEANUP_DAYS))]
    pub(crate) days: Option<u64>,
    /// Fichier (file_id de read_storage) : pour file seulement.
    #[serde(default, deserialize_with = "file_id")]
    pub(crate) file_id: Option<u64>,
}

/// Arguments de `apply_cleanup`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ApplyCleanupArguments {
    /// Nettoyage : channel_messages (vider un canal), channel_files
    /// (fichiers d'un canal), files_older_than (fichiers de plus de N
    /// jours), file (un fichier), direct_messages_older_than (messages
    /// privés de plus de N jours).
    pub(crate) kind: CleanupKind,
    /// Canal (channel_id de read_storage) : pour channel_messages et
    /// channel_files seulement.
    #[serde(default, deserialize_with = "channel_id")]
    pub(crate) channel_id: Option<u64>,
    /// Âge en jours, de 1 à 3650 : pour files_older_than et
    /// direct_messages_older_than seulement.
    #[serde(default)]
    #[schemars(range(min = 1, max = MAX_CLEANUP_DAYS))]
    pub(crate) days: Option<u64>,
    /// Fichier (file_id de read_storage) : pour file seulement.
    #[serde(default, deserialize_with = "file_id")]
    pub(crate) file_id: Option<u64>,
    /// Accepte la suppression. Faux par défaut, et alors le serveur refuse :
    /// seulement après avoir montré le plan (plan_cleanup) à l'utilisateur
    /// et obtenu son accord explicite.
    #[serde(default)]
    pub(crate) allow_deletions: bool,
}

// Identifiers are read by hand so that a negative, decimal or textual one
// gets the same French message as zero (checked by `Id::new` afterwards).
// An optional one may be `null`, as its schema says: it reads as absent.

fn user_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    let value = Value::deserialize(deserializer)?;
    identifier(&value, "user_id")
}

fn channel_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    optional_identifier(deserializer, "channel_id")
}

fn file_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    optional_identifier(deserializer, "file_id")
}

fn optional_identifier<'de, D: Deserializer<'de>>(
    deserializer: D,
    field: &str,
) -> Result<Option<u64>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(None),
        value => identifier(&value, field).map(Some),
    }
}

fn identifier<E: serde::de::Error>(value: &Value, field: &str) -> Result<u64, E> {
    value
        .as_u64()
        .ok_or_else(|| E::custom(identifier_error(field)))
}
