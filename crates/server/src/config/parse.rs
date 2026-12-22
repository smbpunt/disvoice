//! Parsing of a version 2 configuration file into [`ConfigDocument`],
//! with the line and column of each error (F82).

use std::ops::Range;

use disvoice_protocol::{
    Bitrate, ChannelAudience, ChannelFormatting, ChannelKind, ChannelType, FeatureState,
    FilePolicy, GifLibraryState, HistoryMode, PriorityAttenuation, ProfileFeatures, PublicKey,
    Retention, ServerName, SharePolicy, StorageLimits, VideoBitrate,
};
use toml_edit::{Document, Table};

use super::document::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentError,
    DocumentParts, SUPPORTED_VERSION, ServerSettings,
};
use super::vocabulary as word;
use super::{MaxUsers, NetworkConfig};
use crate::server_info::DirectFeatures;
use fields::{Fields, convert};

mod fields;
mod legacy;
mod locate;
mod previews;

pub(crate) use fields::{MIB, quota_from_mb};
pub(crate) use legacy::{LegacyFile, legacy};
pub(crate) use locate::{Element, locate};

/// Position in the text, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Location {
    /// Line.
    pub(crate) line: usize,
    /// Column, in characters.
    pub(crate) column: usize,
}

impl Location {
    /// Start of the file, when the error targets no precise place.
    pub(crate) const START: Location = Location { line: 1, column: 1 };

    /// Position of a byte of the text.
    pub(crate) fn of(text: &str, offset: usize) -> Self {
        let before = text.get(..offset).unwrap_or(text);
        let line_start = before.rfind('\n').map_or(0, |index| index + 1);
        Self {
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }

    /// Position of the start of a range, or start of the file.
    pub(crate) fn of_span(text: &str, span: Option<Range<usize>>) -> Self {
        span.map_or(Self::START, |span| Self::of(text, span.start))
    }
}

/// Invalid file: where, and why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ligne {}, colonne {} : {problem}", location.line, location.column)]
pub(crate) struct ParseError {
    /// Location of the error.
    pub(crate) location: Location,
    /// Reason.
    pub(crate) problem: Problem,
}

/// Reason for an invalid file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Problem {
    /// The text is not TOML.
    #[error("TOML invalide : {0}")]
    Syntax(String),
    /// File without `config_version`: old format (V1).
    #[error("« config_version = 2 » manquant : ce fichier est à l'ancien format")]
    MissingVersion,
    /// Unknown format version.
    #[error("config_version = {0} n'est pas pris en charge, seule la version 2 l'est")]
    UnsupportedVersion(String),
    /// `password` field: the password is no longer in the file (F78).
    #[error(
        "le champ « password » n'est plus accepté : le mot de passe se change dans le client, \
         ou vient de la variable d'environnement DISVOICE_INITIAL_PASSWORD au premier démarrage \
         (base vide)"
    )]
    Password,
    /// Unknown field.
    #[error("champ inconnu « {0} »")]
    UnknownField(String),
    /// Required field missing.
    #[error("champ obligatoire « {0} » manquant")]
    MissingField(&'static str),
    /// Value of the wrong type or out of bounds.
    #[error("« {field} » : {reason}")]
    InvalidValue {
        /// Field concerned.
        field: &'static str,
        /// Explanation.
        reason: String,
    },
    /// Duplicate or identical ports (F77).
    #[error(transparent)]
    Document(#[from] DocumentError),
}

/// Rule for `config_version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VersionRule {
    /// File on disk: the version is mandatory, a file without
    /// version is in the old format (V1).
    Required,
    /// Text given by the code: the version, if written, is 2.
    Implied,
}

/// Parses and validates a version 2 file.
pub(crate) fn parse(text: &str) -> Result<ConfigDocument, ParseError> {
    parse_with(text, VersionRule::Required)
}

/// Parses and validates a configuration given by the code, where
/// `config_version` is optional.
pub(super) fn parse_embedded(text: &str) -> Result<ConfigDocument, ParseError> {
    parse_with(text, VersionRule::Implied)
}

/// TOML text, each syntax error located.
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

/// `config_version` equal to 2, present if the rule requires it.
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

/// Content of the document, field by field.
fn document_parts(root: &Fields) -> Result<DocumentParts, ParseError> {
    let (direct, direct_keep) = direct_messages(root)?;
    let (link_previews, preview_domains) = previews::link_previews(root)?;
    let settings = ServerSettings {
        name: root.required(word::NAME, convert::<ServerName>)?,
        max_users: root.required(word::MAX_USERS, |item| {
            convert::<u32>(item).and_then(|n| MaxUsers::new(n).map_err(|e| e.to_string()))
        })?,
        default_bitrate: root.required(word::DEFAULT_BITRATE, convert::<Bitrate>)?,
        share_max_bitrate: root
            .optional(word::SHARE_MAX_BITRATE, convert::<VideoBitrate>)?
            .unwrap_or_default(),
        priority_attenuation: root
            .optional(word::PRIORITY_ATTENUATION, convert::<PriorityAttenuation>)?
            .unwrap_or_default(),
        storage: storage(root)?,
        gif_library: gif_library(root)?,
        profile: profile(root)?,
        direct,
        direct_keep,
        server_photo: switch(root, word::SERVER_PHOTO)?,
        link_previews,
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
        preview_domains,
        admins,
        bans,
        channels,
        categories,
    })
}

/// `[network]` section.
fn network(fields: &Fields) -> Result<NetworkConfig, ParseError> {
    Ok(NetworkConfig {
        bind_address: fields.required(word::BIND_ADDRESS, convert)?,
        websocket_port: fields.required(word::WEBSOCKET_PORT, convert)?,
        audio_port: fields.required(word::AUDIO_PORT, convert)?,
        public_audio_address: fields.optional(word::PUBLIC_AUDIO_ADDRESS, convert)?,
    })
}

/// `[storage]` section, optional: 10 MiB per file, no quota and an alert at
/// 80 % when absent (F259, F267).
fn storage(root: &Fields) -> Result<StorageLimits, ParseError> {
    let defaults = crate::files::default_limits();
    let Some(table) = root.optional_table(word::STORAGE)? else {
        return Ok(defaults);
    };
    let fields = Fields::new(root.text(), table, word::STORAGE_KEYS)?;
    Ok(StorageLimits {
        max_file_bytes: fields
            .optional(word::MAX_FILE_MB, convert)?
            .unwrap_or(defaults.max_file_bytes),
        total_quota_bytes: fields.optional(word::TOTAL_QUOTA_MB, convert)?,
        member_quota_bytes: fields.optional(word::MEMBER_QUOTA_MB, convert)?,
        alert_percent: fields
            .optional(word::ALERT_PERCENT, convert)?
            .unwrap_or(defaults.alert_percent),
    })
}

/// `gif_library` of the `[storage]` section, optional: enabled when absent
/// (F252).
fn gif_library(root: &Fields) -> Result<GifLibraryState, ParseError> {
    let Some(table) = root.optional_table(word::STORAGE)? else {
        return Ok(GifLibraryState::default());
    };
    let fields = Fields::new(root.text(), table, word::STORAGE_KEYS)?;
    Ok(fields
        .optional(word::GIF_LIBRARY, convert)?
        .unwrap_or_default())
}

/// `[profile]` section, optional: each part enabled when absent (F312).
fn profile(root: &Fields) -> Result<ProfileFeatures, ParseError> {
    let Some(table) = root.optional_table(word::PROFILE)? else {
        return Ok(ProfileFeatures::default());
    };
    let fields = Fields::new(root.text(), table, word::PROFILE_KEYS)?;
    Ok(ProfileFeatures {
        photos: switch(&fields, word::PHOTOS)?,
        links: switch(&fields, word::LINKS)?,
        taglines: switch(&fields, word::TAGLINES)?,
    })
}

/// A switch of the file: `true` or absent is enabled.
fn switch(fields: &Fields, key: &'static str) -> Result<FeatureState, ParseError> {
    Ok(match fields.optional(key, convert::<bool>)? {
        Some(false) => FeatureState::Disabled,
        Some(true) | None => FeatureState::Enabled,
    })
}

/// `[direct_messages]` section, optional: direct messages and groups
/// enabled and kept forever when absent (F367).
fn direct_messages(root: &Fields) -> Result<(DirectFeatures, Retention), ParseError> {
    let Some(table) = root.optional_table(word::DIRECT_MESSAGES)? else {
        return Ok((DirectFeatures::default(), Retention::Forever));
    };
    let fields = Fields::new(root.text(), table, word::DIRECT_MESSAGES_KEYS)?;
    let features = DirectFeatures {
        messages: switch(&fields, word::ENABLED)?,
        groups: switch(&fields, word::GROUPS)?,
    };
    let keep = fields.optional(word::KEEP, convert::<Retention>)?;
    Ok((features, keep.unwrap_or_default()))
}

/// `[[bans]]` block; without `expires`, the ban is permanent.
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

/// Channel block; a voice channel without bitrate takes the default bitrate, and
/// without sharing right, "everyone" (F119).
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
    let files = fields.optional(word::FILES, convert::<FilePolicy>)?;
    let keep_files = fields.optional(word::KEEP_FILES, convert::<Retention>)?;
    let keep_messages = fields.optional(word::KEEP_MESSAGES, convert::<Retention>)?;
    Ok(ChannelEntry {
        id: fields.optional(word::ID, convert)?,
        name: fields.required(word::NAME, convert)?,
        settings: ChannelSettings {
            kind,
            history: history.unwrap_or_default(),
            audience: audience.unwrap_or_default(),
            formatting: formatting.unwrap_or_default(),
            files: files.unwrap_or_default(),
            keep_files: keep_files.unwrap_or_default(),
            keep_messages: keep_messages.unwrap_or_default(),
        },
    })
}

/// `[[categories]]` block and its `[[categories.channels]]`.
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
