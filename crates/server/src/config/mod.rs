//! Configuration TOML du serveur (F50, F51).

use std::net::{IpAddr, SocketAddr};
use std::path::Path;

use disvoice_protocol::{
    Bitrate, CategoryName, ChannelKind, ChannelName, ChannelType, PublicKey, ServerName,
    ServerPassword, ValidationError,
};
use serde::Deserialize;

pub use public_address::{PublicAddressError, PublicAudioAddress};

mod public_address;

// Moteur de configuration version 2 (F76 à F83), logique pure : analyse,
// différence, plan, retouche et rendu. Appliqué à la base par
// `provisioning/` (T13) et relié au fichier par `mirror/` (T14) ; le
// chargeur V1 ci-dessous reste branché jusqu'à T14.
mod datetime;
mod describe;
mod diff;
mod document;
#[cfg(test)]
mod engine_tests;
mod parse;
mod patch;
mod plan;
mod render;
mod revision;
mod vocabulary;

pub(crate) use datetime::from_timestamp;
pub(crate) use diff::{Change, Parent};
pub(crate) use document::{
    BanEntry, CategoryEntry, ChannelEntry, ChannelSettings, ConfigDocument, DocumentParts,
    ServerSettings,
};
pub(crate) use parse::{Element, ParseError, locate, parse};
pub(crate) use plan::{MessageCounts, Plan, PlanError};
pub(crate) use render::{canonical, render};
pub(crate) use revision::ConfigRevision;

/// Fichier de configuration fourni par défaut, entièrement commenté (F51).
pub const DEFAULT_CONFIG: &str = include_str!("../../config/disvoice.toml");

/// Nombre maximal d'utilisateurs autorisé dans la configuration.
const MAX_USERS_LIMIT: u32 = 1000;

/// Erreur de lecture ou de validation de la configuration.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Fichier illisible.
    #[error("lecture de {path} impossible : {source}")]
    Read {
        /// Chemin du fichier.
        path: String,
        /// Erreur d'entrée/sortie.
        source: std::io::Error,
    },
    /// TOML invalide ou valeur hors bornes.
    #[error("configuration invalide : {0}")]
    Parse(#[from] toml::de::Error),
    /// Les ports WebSocket et audio sont identiques.
    #[error("websocket_port et audio_port doivent être différents")]
    SamePorts,
}

/// Configuration complète du serveur, validée à la lecture.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Nom du serveur, recopié en base au premier démarrage.
    pub name: ServerName,
    /// Mot de passe serveur, recopié (haché) en base au premier démarrage.
    #[serde(default)]
    pub password: Option<ServerPassword>,
    /// Nombre maximum d'utilisateurs connectés, recopié en base à chaque démarrage.
    pub max_users: MaxUsers,
    /// Débit audio des nouveaux canaux vocaux, recopié en base à chaque démarrage.
    #[serde(rename = "default_bitrate_kbps")]
    pub default_bitrate: Bitrate,
    /// Clés publiques ajoutées aux admins de la base à chaque démarrage.
    #[serde(default)]
    pub admins: Vec<PublicKey>,
    /// Adresse et ports d'écoute.
    pub network: NetworkConfig,
    /// Canaux initiaux hors catégorie.
    #[serde(default)]
    pub channels: Vec<InitialChannel>,
    /// Catégories initiales et leurs canaux.
    #[serde(default)]
    pub categories: Vec<InitialCategory>,
}

impl Config {
    /// Lit et valide un fichier de configuration.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::from_toml(&text)
    }

    /// Lit et valide une configuration depuis du texte TOML.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Config = toml::from_str(text)?;
        let network = &config.network;
        if network.websocket_port != 0 && network.websocket_port == network.audio_port {
            return Err(ConfigError::SamePorts);
        }
        Ok(config)
    }
}

/// Adresse et ports d'écoute.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(default)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u32")]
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

impl TryFrom<u32> for MaxUsers {
    type Error = ValidationError;
    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

/// Catégorie décrite dans le fichier de configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialCategory {
    /// Nom de la catégorie.
    pub name: CategoryName,
    /// Canaux de la catégorie, dans l'ordre.
    #[serde(default)]
    pub channels: Vec<InitialChannel>,
}

/// Canal décrit dans le fichier de configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "RawChannel")]
pub struct InitialChannel {
    /// Nom du canal.
    pub name: ChannelName,
    /// Type et débit propre éventuel.
    pub setting: ChannelSetting,
}

/// Réglage d'un canal du fichier : texte, ou vocal avec un débit éventuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelSetting {
    /// Canal texte seul.
    Text,
    /// Canal vocal ; `None` prend le débit par défaut.
    Voice(Option<Bitrate>),
}

impl InitialChannel {
    /// Nature finale du canal, compte tenu du débit par défaut.
    pub fn kind(&self, default_bitrate: Bitrate) -> ChannelKind {
        match self.setting {
            ChannelSetting::Text => ChannelKind::Text,
            ChannelSetting::Voice(bitrate) => ChannelKind::Voice {
                bitrate: bitrate.unwrap_or(default_bitrate),
            },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawChannel {
    name: ChannelName,
    #[serde(rename = "type")]
    channel_type: ChannelType,
    #[serde(default)]
    bitrate_kbps: Option<Bitrate>,
}

impl TryFrom<RawChannel> for InitialChannel {
    type Error = String;
    fn try_from(raw: RawChannel) -> Result<Self, Self::Error> {
        let setting = match (raw.channel_type, raw.bitrate_kbps) {
            (ChannelType::Text, Some(_)) => {
                return Err(format!(
                    "le canal texte « {} » ne peut pas avoir de bitrate_kbps",
                    raw.name
                ));
            }
            (ChannelType::Text, None) => ChannelSetting::Text,
            (ChannelType::Voice, bitrate) => ChannelSetting::Voice(bitrate),
        };
        Ok(Self {
            name: raw.name,
            setting,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_with_expected_values() {
        let config = Config::from_toml(DEFAULT_CONFIG).unwrap();
        assert_eq!(config.name.as_str(), "Mon serveur Disvoice");
        assert!(config.password.is_none());
        assert_eq!(config.max_users.get(), 50);
        assert_eq!(config.default_bitrate, Bitrate::DEFAULT);
        assert!(config.admins.is_empty());
        assert_eq!(config.network.websocket_port, 7443);
        assert_eq!(config.network.audio_port, 7444);
        assert_eq!(config.channels.len(), 1);
        assert_eq!(config.categories.len(), 2);
        let games = &config.categories[1].channels[0];
        assert_eq!(
            games.kind(config.default_bitrate),
            ChannelKind::Voice {
                bitrate: Bitrate::from_kbps(96).unwrap()
            }
        );
    }

    /// F51 : chaque réglage du fichier par défaut est précédé d'un commentaire.
    #[test]
    fn default_file_is_fully_commented() {
        let lines: Vec<&str> = DEFAULT_CONFIG.lines().map(str::trim).collect();
        for (index, line) in lines.iter().enumerate() {
            let is_setting = !line.is_empty() && !line.starts_with('#');
            if is_setting {
                let previous = index.checked_sub(1).map(|i| lines[i]).unwrap_or("");
                assert!(
                    previous.starts_with('#'),
                    "ligne {} sans commentaire : {line}",
                    index + 1
                );
            }
        }
    }

    #[test]
    fn full_configuration_is_read() {
        let key = "ab".repeat(32);
        let text = format!(
            r#"
            name = "Test"
            password = "secret"
            max_users = 3
            default_bitrate_kbps = 48
            admins = ["{key}"]
            [network]
            bind_address = "127.0.0.1"
            websocket_port = 0
            audio_port = 0
            "#
        );
        let config = Config::from_toml(&text).unwrap();
        assert_eq!(config.password.as_ref().map(|p| p.as_str()), Some("secret"));
        assert_eq!(config.max_users.get(), 3);
        assert_eq!(config.default_bitrate.kbps(), 48);
        assert_eq!(config.admins, [PublicKey::from_hex(&key).unwrap()]);
        assert!(config.channels.is_empty() && config.categories.is_empty());
    }

    fn with_body(body: &str) -> String {
        format!(
            "name = \"Test\"\nmax_users = 5\ndefault_bitrate_kbps = 64\n{body}\n\
             [network]\nbind_address = \"0.0.0.0\"\nwebsocket_port = 1\naudio_port = 2\n"
        )
    }

    #[test]
    fn invalid_values_are_rejected() {
        let cases = [
            with_body("max_users = 0").replace("max_users = 5\n", ""),
            with_body("").replace("64", "200"),
            with_body("admins = [\"pas-une-cle\"]"),
            with_body("unknown_key = 1"),
            with_body("[[channels]]\nname = \"t\"\ntype = \"text\"\nbitrate_kbps = 64"),
            with_body("[[channels]]\nname = \"\"\ntype = \"voice\""),
            with_body("[[channels]]\nname = \"x\"\ntype = \"video\""),
            with_body("").replace("audio_port = 2", "audio_port = 1"),
        ];
        for case in cases {
            assert!(
                Config::from_toml(&case).is_err(),
                "devrait échouer :\n{case}"
            );
        }
        assert!(Config::from_toml(&with_body("")).is_ok());
    }

    #[test]
    fn public_audio_address_is_optional_and_validated() {
        let config = Config::from_toml(&with_body("")).unwrap();
        assert_eq!(config.network.announced_audio_address(2), None);
        let read = |value: &str| {
            Config::from_toml(&format!(
                "{}public_audio_address = \"{value}\"\n",
                with_body("")
            ))
            .map(|config| config.network.announced_audio_address(2))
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
                .network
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
