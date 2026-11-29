//! Configuration du serveur, format version 2 (F50, F51, F76 à F83).
//!
//! Moteur pur : analyse, différence, plan, retouche et rendu. Appliqué à la
//! base par `provisioning/`, relié au fichier par `mirror/`.

use std::net::{IpAddr, SocketAddr};

use disvoice_protocol::ValidationError;

pub use public_address::{PublicAddressError, PublicAudioAddress};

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
mod vocabulary;

pub(crate) use datetime::from_timestamp;
pub(crate) use diff::{Change, Parent, diff};
pub(crate) use document::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    ServerSettings,
};
pub(crate) use parse::{Element, LegacyFile, ParseError, Problem, legacy, locate, parse};
pub(crate) use patch::{PatchError, patch};
pub(crate) use plan::{MessageCounts, Plan, PlanError};
pub(crate) use rebase::rebase;
pub(crate) use render::{canonical, render};
pub(crate) use revision::ConfigRevision;

/// Fichier de configuration fourni par défaut, entièrement commenté (F51).
pub const DEFAULT_CONFIG: &str = include_str!("../../config/disvoice.toml");

/// Nombre maximal d'utilisateurs autorisé dans la configuration.
const MAX_USERS_LIMIT: u32 = 1000;

/// Configuration refusée : ligne, colonne et raison.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("configuration invalide : {0}")]
pub struct ConfigError(String);

/// Configuration de départ d'un serveur lancé par du code (tests,
/// intégration), sans fichier miroir. Même format que le fichier version 2,
/// lu par le même moteur ; le texte ne venant pas d'un fichier à migrer,
/// `config_version` y est facultatif.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    document: ConfigDocument,
}

impl Config {
    /// Analyse et valide une configuration.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        parse::parse_embedded(text)
            .map(|document| Self { document })
            .map_err(|error| ConfigError(error.to_string()))
    }

    /// Adresse et ports d'écoute.
    pub fn network(&self) -> &NetworkConfig {
        self.document.network()
    }

    /// Document complet.
    pub(crate) fn document(&self) -> &ConfigDocument {
        &self.document
    }
}

/// Adresse et ports d'écoute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkConfig {
    /// Adresse IP d'écoute.
    pub bind_address: IpAddr,
    /// Port TCP du WebSocket TLS ; 0 laisse le système choisir.
    pub websocket_port: u16,
    /// Port UDP du transport audio.
    pub audio_port: u16,
    /// Adresse UDP annoncée aux clients dans les candidats ICE, quand le
    /// serveur est derrière un NAT ou dans un conteneur ; à défaut,
    /// l'adresse d'écoute (ou celle par laquelle le client l'a joint).
    pub public_audio_address: Option<PublicAudioAddress>,
}

impl NetworkConfig {
    /// Adresse UDP à annoncer, si une adresse publique est configurée ;
    /// sans port explicite, c'est le port audio d'écoute.
    pub fn announced_audio_address(&self, listening_port: u16) -> Option<SocketAddr> {
        self.public_audio_address
            .map(|public| public.resolve(listening_port))
    }

    /// Sans adresse publique et à l'écoute sur toutes les interfaces,
    /// l'adresse audio annoncée sera celle par laquelle chaque client joint
    /// le serveur : faux dans un conteneur ou derrière un NAT, d'où un
    /// avertissement au démarrage.
    pub fn should_warn_unannounced_audio(&self) -> bool {
        self.public_audio_address.is_none() && self.bind_address.is_unspecified()
    }
}

/// Nombre maximum d'utilisateurs connectés, de 1 à 1000.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaxUsers(u32);

impl MaxUsers {
    /// Limite d'une base neuve, avant que la configuration ne l'impose.
    pub const DEFAULT: MaxUsers = MaxUsers(50);

    /// Valide et construit la limite.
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

    /// Valeur de la limite.
    pub fn get(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }

    /// Valeur de la limite, telle qu'écrite en base ou dans le fichier.
    pub fn value(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{Bitrate, ChannelKind, ChannelName};

    use super::*;

    #[test]
    fn default_file_parses_with_expected_values() {
        let document = parse(DEFAULT_CONFIG).unwrap();
        let settings = document.settings();
        assert_eq!(settings.name.as_str(), "Mon serveur Disvoice");
        assert_eq!(settings.max_users.get(), 50);
        assert_eq!(settings.default_bitrate, Bitrate::DEFAULT);
        assert!(document.admins().is_empty());
        assert_eq!(document.network().websocket_port, 7443);
        assert_eq!(document.network().audio_port, 7444);
        assert_eq!(document.channels().len(), 1);
        assert_eq!(document.categories().len(), 2);
        let games = &document.categories()[1].channels[0];
        assert_eq!(
            games.settings.kind,
            ChannelKind::Voice {
                share: disvoice_protocol::SharePolicy::Everyone,
                bitrate: Bitrate::from_kbps(96).unwrap()
            }
        );
    }

    /// F51 : chaque réglage du fichier est précédé d'un commentaire.
    fn assert_fully_commented(text: &str) {
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for (index, line) in lines.iter().enumerate() {
            let is_setting = !line.is_empty() && !line.starts_with('#');
            if is_setting {
                let previous = index.checked_sub(1).map(|i| lines[i]).unwrap_or("");
                assert!(
                    previous.starts_with('#'),
                    "ligne {} sans commentaire : {line}\n{text}",
                    index + 1
                );
            }
        }
    }

    /// Le fichier par défaut tel que réécrit par le serveur après le premier
    /// démarrage (identifiants) puis un canal créé depuis un client.
    fn rewritten_default() -> String {
        let file = parse(DEFAULT_CONFIG).unwrap();
        let mut parts = DocumentParts {
            settings: file.settings().clone(),
            network: file.network().clone(),
            admins: vec![disvoice_protocol::PublicKey::from_bytes([3; 32])],
            bans: Vec::new(),
            channels: file.channels().to_vec(),
            categories: file.categories().to_vec(),
        };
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

    /// F51 étendue : le fichier par défaut et le fichier réécrit par le
    /// serveur sont entièrement commentés.
    #[test]
    fn default_file_is_fully_commented() {
        assert_fully_commented(DEFAULT_CONFIG);
        assert_fully_commented(&rewritten_default());
    }

    #[test]
    fn embedded_configuration_may_omit_the_version() {
        let key = "ab".repeat(32);
        let text = format!(
            "name = \"Test\"\nmax_users = 3\ndefault_bitrate_kbps = 48\nadmins = [\"{key}\"]\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n"
        );
        let config = Config::from_toml(&text).unwrap();
        assert_eq!(config.document().settings().max_users.get(), 3);
        assert_eq!(config.network().websocket_port, 0);
        let versioned = Config::from_toml(&format!("config_version = 2\n{text}")).unwrap();
        assert_eq!(versioned, config);
        assert!(Config::from_toml(&format!("config_version = 3\n{text}")).is_err());
        let error = Config::from_toml(&format!("password = \"x\"\n{text}")).unwrap_err();
        assert!(error.to_string().contains("DISVOICE_INITIAL_PASSWORD"));
        assert!(
            parse(&text).is_err(),
            "un fichier sans version reste refusé"
        );
    }

    fn with_body(body: &str) -> String {
        format!(
            "name = \"Test\"\nmax_users = 5\ndefault_bitrate_kbps = 64\n{body}\n\
             [network]\nbind_address = \"0.0.0.0\"\nwebsocket_port = 1\naudio_port = 2\n"
        )
    }

    #[test]
    fn public_audio_address_is_optional_and_validated() {
        let config = Config::from_toml(&with_body("")).unwrap();
        assert_eq!(config.network().announced_audio_address(2), None);
        let read = |value: &str| {
            Config::from_toml(&format!(
                "{}public_audio_address = \"{value}\"\n",
                with_body("")
            ))
            .map(|config| config.network().announced_audio_address(2))
        };
        assert_eq!(
            read("203.0.113.7").unwrap(),
            Some("203.0.113.7:2".parse().unwrap())
        );
        assert_eq!(
            read("203.0.113.7:9000").unwrap(),
            Some("203.0.113.7:9000".parse().unwrap())
        );
        assert_eq!(
            read("[2001:db8::1]:9000").unwrap(),
            Some("[2001:db8::1]:9000".parse().unwrap())
        );
        for invalid in ["0.0.0.0", "::", "1.2.3.4:0", "exemple.org", ""] {
            assert!(read(invalid).is_err(), "devrait échouer : {invalid}");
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
