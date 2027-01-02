//! Server configuration, format version 2 (F50, F51, F76 to F83).
//!
//! Pure engine: parsing, difference, plan, patching and rendering. Applied to the
//! database by `provisioning/`, linked to the file by `mirror/`.

use std::net::IpAddr;

use disvoice_protocol::ValidationError;

pub(crate) use public_address::{HostName, PublicHost};
pub use public_address::{PublicAddressError, PublicAudioAddress};

/// Variable of the environment that sets the total quota, in MiB (F271).
pub const TOTAL_QUOTA_VARIABLE: &str = "DISVOICE_TOTAL_QUOTA_MB";

/// Total quota of the environment unreadable (F271).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{TOTAL_QUOTA_VARIABLE} : {0}")]
pub struct TotalQuotaError(String);

/// Reads the total quota set by the environment (F271), in MiB, whole or
/// decimal, like `total_quota_mb` in the file. An invalid value is refused:
/// the server does not start.
pub fn parse_total_quota_mb(text: &str) -> Result<disvoice_protocol::QuotaBytes, TotalQuotaError> {
    parse::quota_from_mb(text).map_err(TotalQuotaError)
}

mod complete;
mod datetime;
mod describe;
mod diff;
mod document;
#[cfg(test)]
mod engine_tests;
mod parse;
mod patch;
mod plan;
mod public_address;
mod rebase;
mod render;
mod revision;
pub(crate) mod vocabulary;

pub(crate) use complete::{CompleteError, ConfigOption, absent_options, complete, left_out};
pub(crate) use datetime::from_timestamp;
pub(crate) use describe::{exposure_text, more_exposures_text};
pub(crate) use diff::{Change, Parent, RoleChange, diff};
pub(crate) use document::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    RoleEntry, RoleNames, RoleSettings, SUPPORTED_VERSION, ServerSettings, recognized,
};
pub(crate) use parse::{
    Element, LegacyFile, ParseError, Problem, RoleAt, legacy, locate, network_of, newer_version,
    parse, previous,
};
pub(crate) use patch::{PatchError, patch};
pub(crate) use plan::{Plan, PlanError, ServerFacts};
pub(crate) use rebase::{rebase, since};
pub(crate) use render::{canonical, render};
pub(crate) use revision::ConfigRevision;

/// Default configuration file provided, fully commented (F51).
pub const DEFAULT_CONFIG: &str = include_str!("../../config/disvoice.toml");

/// Maximum number of users allowed in the configuration.
const MAX_USERS_LIMIT: u32 = 1000;

/// Configuration refused: line, column and reason.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("configuration invalide : {0}")]
pub struct ConfigError(String);

/// Starting configuration of a server launched by code (tests,
/// integration), without a mirror file. Same format as the version 2 file,
/// read by the same engine; the text not coming from a file to migrate,
/// `config_version` is optional in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    document: ConfigDocument,
}

impl Config {
    /// Parses and validates a configuration.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        parse::parse_embedded(text)
            .map(|document| Self { document })
            .map_err(|error| ConfigError(error.to_string()))
    }

    /// Listening address and ports.
    pub fn network(&self) -> &NetworkConfig {
        self.document.network()
    }

    /// Complete document.
    pub(crate) fn document(&self) -> &ConfigDocument {
        &self.document
    }
}

/// Listening address and ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkConfig {
    /// Listening IP address.
    pub bind_address: IpAddr,
    /// TCP port of the TLS WebSocket; 0 lets the system choose.
    pub websocket_port: u16,
    /// UDP port of the audio transport.
    pub audio_port: u16,
    /// UDP address announced to clients in the ICE candidates, when the
    /// server is behind a NAT or in a container; by default,
    /// the listening address (or the one through which the client reached it).
    pub public_audio_address: Option<PublicAudioAddress>,
}

impl NetworkConfig {
    /// Without a public address and listening on all interfaces,
    /// the announced audio address will be the one through which each client reaches
    /// the server: wrong in a container or behind a NAT, hence a
    /// warning at startup.
    pub fn should_warn_unannounced_audio(&self) -> bool {
        self.public_audio_address.is_none() && self.bind_address.is_unspecified()
    }
}

/// Maximum number of connected users, from 1 to 1000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxUsers(u32);

impl MaxUsers {
    /// Limit of a new database, before the configuration imposes it.
    pub const DEFAULT: MaxUsers = MaxUsers(50);

    /// Validates and builds the limit.
    pub fn new(value: u32) -> Result<Self, ValidationError> {
        if (1..=MAX_USERS_LIMIT).contains(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError::OutOfRange {
                field: "max_users",
                min: 1,
                max: MAX_USERS_LIMIT.into(),
                actual: value.into(),
            })
        }
    }

    /// Value of the limit.
    pub fn get(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    /// Value of the limit, as written in the database or in the file.
    pub fn value(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Bitrate, ChannelAction, ChannelName, ChannelType};

    use super::document::{NamedOwn, all_channels};
    use super::*;
    use crate::channel_settings::Inherited;
    use crate::channel_settings::fixtures::{OPEN_DEFAULTS, STARTING_DEFAULTS};

    /// F271: the total quota of the environment is read in MiB, whole or
    /// decimal, like `total_quota_mb`; 0, a negative number, a text or a
    /// fraction of a byte are refused.
    #[test]
    fn total_quota_of_the_environment() {
        let bytes = |text| parse_total_quota_mb(text).map(|quota| quota.get());
        assert_eq!(bytes("512"), Ok(512 * 1024 * 1024));
        assert_eq!(bytes(" 1.5 "), Ok(3 * 512 * 1024));
        assert!(bytes("0").is_err());
        assert!(bytes("-1").is_err());
        assert!(bytes("beaucoup").is_err());
        assert!(bytes("512 Mo").is_err());
        assert!(bytes("0.0000001").is_err());
        let most = crate::files::MAX_STORED_QUOTA / parse::MIB;
        let (at, above) = (most.to_string(), (most + 1).to_string());
        assert!(bytes(&at).is_ok());
        assert!(bytes(&above).is_err());
    }

    #[test]
    fn default_file_parses_with_expected_values() {
        let document = parse(DEFAULT_CONFIG).unwrap();
        let settings = document.settings();
        assert_eq!(settings.name.as_str(), "Mon serveur Disvoice");
        assert_eq!(settings.max_users.get(), 50);
        // The same as the migration gives to a server without file (F604).
        let starting = Config::from_toml(&with_body("")).unwrap();
        assert_eq!(document.defaults(), starting.document().defaults());
        assert_eq!(settings.priority_attenuation.percent(), 70);
        assert_eq!(settings.video, disvoice_protocol::VideoLimits::default());
        for key in [
            vocabulary::SHARE_MAX_DEFINITION,
            vocabulary::SHARE_MAX_FRAME_RATE,
            vocabulary::SHARE_MAX_BITRATE,
            vocabulary::WEBCAMS_PER_CHANNEL,
            vocabulary::WEBCAM_MAX_DEFINITION,
            vocabulary::WEBCAM_MAX_BITRATE,
        ] {
            let start = format!("{key} = ");
            let written = DEFAULT_CONFIG.lines().any(|line| line.starts_with(&start));
            assert!(written, "{key} is missing");
        }
        assert_eq!(settings.playback, Default::default());
        assert!(DEFAULT_CONFIG.contains("\n[playback]\n"));
        assert!(document.admins().is_empty());
        assert_eq!(document.network().websocket_port, 7443);
        assert_eq!(document.network().audio_port, 7444);
        assert_eq!(document.channels().len(), 1);
        assert_eq!(document.categories().len(), 2);
        let games = &document.categories()[1].channels[0];
        assert_eq!(games.settings.channel_type, ChannelType::Voice);
        let bitrate = Bitrate::from_kbps(96).unwrap();
        assert_eq!(games.settings.own.bitrate, Inherited::Own(bitrate));
    }

    /// F597, X210: only « accueil » of the provided file is open to everyone, to
    /// see and to write; the rest follows the server.
    #[test]
    fn only_the_welcome_channel_of_the_default_file_is_open() {
        let document = parse(DEFAULT_CONFIG).unwrap();
        let channels = all_channels(document.channels(), document.categories());
        for channel in channels {
            let welcome = channel.name.as_str() == "accueil";
            for (action, list) in channel.settings.own.allowed.iter() {
                let opened = [ChannelAction::View, ChannelAction::Write].contains(&action);
                let names = list.own().map(|list| {
                    let names = list.as_slice().iter().map(|name| name.as_str());
                    names.collect::<Vec<_>>()
                });
                let expected = (welcome && opened).then(|| vec!["Tout le monde"]);
                assert_eq!(names, expected, "{} {action:?}", channel.name);
            }
        }
        let categories = document.categories().iter();
        assert!(categories.clone().all(|c| c.own == NamedOwn::default()));
    }

    /// F51: each setting of the file is preceded by a comment.
    fn assert_fully_commented(text: &str) {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for (index, line) in lines.iter().enumerate() {
            let is_setting = !line.is_empty() && !line.starts_with('#');
            if is_setting {
                let previous = index.checked_sub(1).map(|i| lines[i]).unwrap_or("");
                assert!(
                    previous.starts_with('#'),
                    "line {} without comment: {line}\n{text}",
                    index + 1
                );
            }
        }
    }

    /// The default file as rewritten by the server after the first
    /// start (identifiers) then a channel created from a client.
    fn rewritten_default() -> String {
        let file = parse(DEFAULT_CONFIG).unwrap();
        let mut parts = DocumentParts {
            settings: file.settings().clone(),
            roles: file.roles().to_vec(),
            defaults: file.defaults().clone(),
            network: file.network().clone(),
            preview_domains: file.preview_domains().clone(),
            admins: vec![disvoice_protocol::PublicKey::from_bytes([3; 32])],
            bans: Vec::new(),
            channels: file.channels().to_vec(),
            categories: file.categories().to_vec(),
        };
        for (index, role) in parts.roles.iter_mut().enumerate() {
            role.id = disvoice_protocol::RoleId::new(index as u64 + 1).ok();
        }
        let mut next = 0;
        let mut number = |channel: &mut ChannelEntry| {
            next += 1;
            channel.id = disvoice_protocol::ChannelId::new(next).ok();
        };
        parts.channels.iter_mut().for_each(&mut number);
        for (index, category) in parts.categories.iter_mut().enumerate() {
            category.id = disvoice_protocol::CategoryId::new(index as u64 + 1).ok();
            category.channels.iter_mut().for_each(&mut number);
        }
        let mut created = parts.channels[0].clone();
        created.id = disvoice_protocol::ChannelId::new(99).ok();
        created.name = ChannelName::new("nouveau").unwrap();
        parts.channels.push(created);
        let state = ConfigDocument::new(parts).unwrap();
        let mut toml: toml_edit::DocumentMut = DEFAULT_CONFIG.parse().unwrap();
        patch(&mut toml, &diff(&file, &state)).unwrap();
        let text = toml.to_string();
        assert_eq!(parse(&text).unwrap(), state, "{text}");
        text
    }

    /// F51 extended: the default file and the file rewritten by the
    /// server are fully commented.
    #[test]
    fn default_file_is_fully_commented() {
        assert_fully_commented(DEFAULT_CONFIG);
        assert_fully_commented(&rewritten_default());
    }

    #[test]
    fn embedded_configuration_may_omit_the_version() {
        let key = "ab".repeat(32);
        let text = format!(
            "name = \"Test\"\nmax_users = 3\nadmins = [\"{key}\"]\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}"
        );
        let config = Config::from_toml(&text).unwrap();
        assert_eq!(config.document().settings().max_users.get(), 3);
        assert_eq!(config.network().websocket_port, 0);
        let versioned = Config::from_toml(&format!("config_version = 3\n{text}")).unwrap();
        assert_eq!(versioned, config);
        assert!(Config::from_toml(&format!("config_version = 2\n{text}")).is_err());
        let error = Config::from_toml(&format!("password = \"x\"\n{text}")).unwrap_err();
        assert!(error.to_string().contains("DISVOICE_INITIAL_PASSWORD"));
        assert!(
            parse(&text).is_err(),
            "a file without a version is still refused"
        );
    }

    fn with_body(body: &str) -> String {
        format!(
            "name = \"Test\"\nmax_users = 5\n{body}\n\
             {STARTING_DEFAULTS}\
             [network]\nbind_address = \"0.0.0.0\"\nwebsocket_port = 1\naudio_port = 2\n"
        )
    }

    #[test]
    fn public_audio_address_is_optional_and_validated() {
        let config = Config::from_toml(&with_body("")).unwrap();
        assert_eq!(config.network().public_audio_address, None);
        let read = |value: &str| {
            Config::from_toml(&format!(
                "{}public_audio_address = \"{value}\"\n",
                with_body("")
            ))
            .map(|config| {
                let public = config.network().public_audio_address.clone().unwrap();
                (public.to_string(), public.port_or(2))
            })
        };
        assert_eq!(read("203.0.113.7").unwrap(), ("203.0.113.7".into(), 2));
        assert_eq!(
            read("203.0.113.7:9000").unwrap(),
            ("203.0.113.7:9000".into(), 9000)
        );
        assert_eq!(
            read("[2001:db8::1]:9000").unwrap(),
            ("[2001:db8::1]:9000".into(), 9000)
        );
        assert_eq!(
            read("ts.exemple.org").unwrap(),
            ("ts.exemple.org".into(), 2)
        );
        for invalid in ["0.0.0.0", "::", "1.2.3.4:0", "exemple_org", ""] {
            assert!(read(invalid).is_err(), "should fail: {invalid}");
        }
    }

    #[test]
    fn missing_public_audio_address_warns_only_on_all_interfaces() {
        let warns = |bind: &str, extra: &str| {
            let text = format!("{}{extra}", with_body("").replace("0.0.0.0", bind));
            Config::from_toml(&text)
                .unwrap()
                .network()
                .should_warn_unannounced_audio()
        };
        assert!(warns("0.0.0.0", ""));
        assert!(warns("::", ""));
        assert!(!warns("192.0.2.10", ""));
        assert!(!warns("127.0.0.1", ""));
        let public = "public_audio_address = \"203.0.113.7\"\n";
        assert!(!warns("0.0.0.0", public));
        assert!(!warns("::", public));
    }
}
