//! Analyse d'un fichier de configuration version 2 en [`ConfigDocument`],
//! avec la ligne et la colonne de chaque erreur (F82).

use std::ops::Range;

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelKind, ChannelType, HistoryMode, PublicKey,
    ServerName, SharePolicy, VideoBitrate,
};
use toml_edit::{Document, Table};

use super::document::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentError,
    DocumentParts, SUPPORTED_VERSION, ServerSettings,
};
use super::vocabulary as word;
use super::{MaxUsers, NetworkConfig};
use fields::{Fields, convert};

mod fields;
mod legacy;
mod locate;

pub(crate) use legacy::{LegacyFile, legacy};
pub(crate) use locate::{Element, locate};

/// Position dans le texte, comptée à partir de 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Location {
    /// Ligne.
    pub(crate) line: usize,
    /// Colonne, en caractères.
    pub(crate) column: usize,
}

impl Location {
    /// Début du fichier, quand l'erreur ne vise aucun endroit précis.
    pub(crate) const START: Location = Location { line: 1, column: 1 };

    /// Position d'un octet du texte.
    pub(crate) fn of(text: &str, offset: usize) -> Self {
        let before = text.get(..offset).unwrap_or(text);
        let line_start = before.rfind('\n').map_or(0, |index| index + 1);
        Self {
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }

    /// Position du début d'une plage, ou début du fichier.
    pub(crate) fn of_span(text: &str, span: Option<Range<usize>>) -> Self {
        span.map_or(Self::START, |span| Self::of(text, span.start))
    }
}

/// Fichier invalide : où, et pourquoi.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ligne {}, colonne {} : {problem}", location.line, location.column)]
pub(crate) struct ParseError {
    /// Endroit de l'erreur.
    pub(crate) location: Location,
    /// Raison.
    pub(crate) problem: Problem,
}

/// Raison d'un fichier invalide.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Problem {
    /// Le texte n'est pas du TOML.
    #[error("TOML invalide : {0}")]
    Syntax(String),
    /// Fichier sans `config_version` : ancien format (V1).
    #[error("« config_version = 2 » manquant : ce fichier est à l'ancien format")]
    MissingVersion,
    /// Version de format inconnue.
    #[error("config_version = {0} n'est pas pris en charge, seule la version 2 l'est")]
    UnsupportedVersion(String),
    /// Champ `password` : le mot de passe n'est plus dans le fichier (F78).
    #[error(
        "le champ « password » n'est plus accepté : le mot de passe se change dans le client, \
         ou vient de la variable d'environnement DISVOICE_INITIAL_PASSWORD au premier démarrage \
         (base vide)"
    )]
    Password,
    /// Champ inconnu.
    #[error("champ inconnu « {0} »")]
    UnknownField(String),
    /// Champ obligatoire absent.
    #[error("champ obligatoire « {0} » manquant")]
    MissingField(&'static str),
    /// Valeur de mauvais type ou hors bornes.
    #[error("« {field} » : {reason}")]
    InvalidValue {
        /// Champ en cause.
        field: &'static str,
        /// Explication.
        reason: String,
    },
    /// Doublon ou ports identiques (F77).
    #[error(transparent)]
    Document(#[from] DocumentError),
}

/// Règle de `config_version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VersionRule {
    /// Fichier sur le disque : la version est obligatoire, un fichier sans
    /// version est à l'ancien format (V1).
    Required,
    /// Texte donné par le code : la version, si elle est écrite, vaut 2.
    Implied,
}

/// Analyse et valide un fichier version 2.
pub(crate) fn parse(text: &str) -> Result<ConfigDocument, ParseError> {
    parse_with(text, VersionRule::Required)
}

/// Analyse et valide une configuration donnée par le code, où
/// `config_version` est facultatif.
pub(super) fn parse_embedded(text: &str) -> Result<ConfigDocument, ParseError> {
    parse_with(text, VersionRule::Implied)
}

/// Texte TOML, chaque erreur de syntaxe située.
fn toml_of(text: &str) -> Result<Document<&str>, ParseError> {
    Document::parse(text).map_err(|error| ParseError {
        location: Location::of_span(text, error.span()),
        problem: Problem::Syntax(error.message().trim().to_owned()),
    })
}

fn parse_with(text: &str, rule: VersionRule) -> Result<ConfigDocument, ParseError> {
    let toml = toml_of(text)?;
    let root = toml.as_table();
    check_version(text, root, rule)?;
    if let Some((key, _)) = root.get_key_value(word::PASSWORD) {
        return Err(ParseError {
            location: Location::of_span(text, key.span()),
            problem: Problem::Password,
        });
    }
    let parts = document_parts(&Fields::new(text, root, word::ROOT_KEYS)?)?;
    ConfigDocument::new(parts).map_err(|error| ParseError {
        location: locate(text, &Element::of_error(&error), 1).unwrap_or(Location::START),
        problem: Problem::Document(error),
    })
}

/// `config_version` égal à 2, présent si la règle l'exige.
fn check_version(text: &str, root: &Table, rule: VersionRule) -> Result<(), ParseError> {
    let Some(item) = root.get(word::CONFIG_VERSION) else {
        return match rule {
            VersionRule::Implied => Ok(()),
            VersionRule::Required => Err(ParseError {
                location: Location::START,
                problem: Problem::MissingVersion,
            }),
        };
    };
    if item.as_integer() == Some(SUPPORTED_VERSION) {
        return Ok(());
    }
    let shown = item
        .as_value()
        .map_or_else(|| item.type_name().to_owned(), |v| v.to_string());
    Err(ParseError {
        location: Location::of_span(text, item.span()),
        problem: Problem::UnsupportedVersion(shown.trim().to_owned()),
    })
}

/// Contenu du document, champ par champ.
fn document_parts(root: &Fields) -> Result<DocumentParts, ParseError> {
    let settings = ServerSettings {
        name: root.required(word::NAME, convert::<ServerName>)?,
        max_users: root.required(word::MAX_USERS, |item| {
            convert::<u32>(item).and_then(|n| MaxUsers::new(n).map_err(|e| e.to_string()))
        })?,
        default_bitrate: root.required(word::DEFAULT_BITRATE, convert::<Bitrate>)?,
        share_max_bitrate: root
            .optional(word::SHARE_MAX_BITRATE, convert::<VideoBitrate>)?
            .unwrap_or_default(),
    };
    let default_bitrate = settings.default_bitrate;
    let admins = root
        .optional(word::ADMINS, convert::<Vec<PublicKey>>)?
        .unwrap_or_default();
    let network_table = root.required_table(word::NETWORK)?;
    let network = network(&Fields::new(
        root.text(),
        network_table,
        word::NETWORK_KEYS,
    )?)?;
    let bans = root.tables(word::BANS, word::BAN_KEYS, ban)?;
    let channels = root.tables(word::CHANNELS, word::CHANNEL_KEYS, |fields| {
        channel(fields, default_bitrate)
    })?;
    let categories = root.tables(word::CATEGORIES, word::CATEGORY_KEYS, |fields| {
        category(fields, default_bitrate)
    })?;
    Ok(DocumentParts {
        settings,
        network,
        admins,
        bans,
        channels,
        categories,
    })
}

/// Section `[network]`.
fn network(fields: &Fields) -> Result<NetworkConfig, ParseError> {
    Ok(NetworkConfig {
        bind_address: fields.required(word::BIND_ADDRESS, convert)?,
        websocket_port: fields.required(word::WEBSOCKET_PORT, convert)?,
        audio_port: fields.required(word::AUDIO_PORT, convert)?,
        public_audio_address: fields.optional(word::PUBLIC_AUDIO_ADDRESS, convert)?,
    })
}

/// Bloc `[[bans]]` ; sans `expires`, le bannissement est définitif.
fn ban(fields: &Fields) -> Result<BanEntry, ParseError> {
    let expiry = fields.optional(word::EXPIRES, |item| {
        let datetime = item.as_datetime().ok_or("date attendue")?;
        super::datetime::to_timestamp(datetime).map_err(str::to_owned)
    })?;
    Ok(BanEntry {
        public_key: fields.required(word::PUBLIC_KEY, convert)?,
        expiry: expiry.map_or(disvoice_protocol::BanExpiry::Permanent, |at| {
            disvoice_protocol::BanExpiry::Until { at }
        }),
    })
}

/// Bloc de canal ; un canal vocal sans débit prend le débit par défaut, et
/// sans droit de partager, « tout le monde » (F119).
fn channel(fields: &Fields, default_bitrate: Bitrate) -> Result<ChannelEntry, ParseError> {
    let channel_type = fields.required(word::TYPE, convert::<ChannelType>)?;
    let bitrate = fields.optional(word::BITRATE, convert::<Bitrate>)?;
    let share = fields.optional(word::SHARE, convert::<SharePolicy>)?;
    let kind = match (channel_type, bitrate, share) {
        (ChannelType::Text, Some(_), _) => {
            return Err(fields.invalid(word::BITRATE, "un canal texte n'a pas de débit"));
        }
        (ChannelType::Text, None, Some(_)) => {
            return Err(fields.invalid(word::SHARE, "un canal texte ne partage pas d'écran"));
        }
        (ChannelType::Text, None, None) => ChannelKind::Text,
        (ChannelType::Voice, bitrate, share) => ChannelKind::Voice {
            bitrate: bitrate.unwrap_or(default_bitrate),
            share: share.unwrap_or_default(),
        },
    };
    let history = fields.optional(word::HISTORY, convert::<HistoryMode>)?;
    let audience = fields.optional(word::AUDIENCE, convert::<ChannelAudience>)?;
    let formatting = fields.optional(word::FORMATTING, convert::<ChannelFormatting>)?;
    Ok(ChannelEntry {
        id: fields.optional(word::ID, convert)?,
        name: fields.required(word::NAME, convert)?,
        settings: ChannelSettings {
            kind,
            history: history.unwrap_or_default(),
            audience: audience.unwrap_or_default(),
            formatting: formatting.unwrap_or_default(),
        },
    })
}

/// Bloc `[[categories]]` et ses `[[categories.channels]]`.
fn category(fields: &Fields, default_bitrate: Bitrate) -> Result<CategoryEntry, ParseError> {
    Ok(CategoryEntry {
        id: fields.optional(word::ID, convert)?,
        name: fields.required(word::NAME, convert)?,
        channels: fields.tables(word::CHANNELS, word::CHANNEL_KEYS, |channel_fields| {
            channel(channel_fields, default_bitrate)
        })?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_counts_lines_and_characters() {
        let text = "a = 1\nnom = \"été\"\n";
        assert_eq!(Location::of(text, 0), Location { line: 1, column: 1 });
        let offset = text.find('"').unwrap() + "\"été".len();
        assert_eq!(
            Location::of(text, offset),
            Location {
                line: 2,
                column: 11
            }
        );
    }
}
