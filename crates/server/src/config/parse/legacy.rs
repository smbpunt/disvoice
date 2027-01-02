//! Reading of a file of an older format, limited to what survives the move to
//! a new one: the network, and the admins of a V1 file (without
//! `config_version`). It is never applied as is ("absent = deleted"
//! would erase the channels created from the clients).

use disvoice_protocol::PublicKey;
use toml_edit::Table;

use super::super::NetworkConfig;
use super::super::document::check_ports;
use super::super::vocabulary as word;
use super::fields::{Fields, convert};
use super::{Location, ParseError, Problem, locate, network, toml_of};

/// Fields allowed at the root of a V1 file.
const LEGACY_ROOT_KEYS: &[&str] = &[
    word::NAME,
    word::PASSWORD,
    word::MAX_USERS,
    "default_bitrate_kbps",
    word::ADMINS,
    word::NETWORK,
    word::CHANNELS,
    word::CATEGORIES,
];

/// What an older file passes on to the new mirror.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LegacyFile {
    /// Its version, which names the copy set aside.
    pub(crate) version: u32,
    /// Listening address and ports.
    pub(crate) network: NetworkConfig,
    /// Public keys of the admins, for a V1 file.
    pub(crate) admins: Vec<PublicKey>,
}

/// Network and admins of a V1 file.
pub(crate) fn legacy(text: &str) -> Result<LegacyFile, ParseError> {
    let toml = toml_of(text)?;
    let root = Fields::new(text, toml.as_table(), LEGACY_ROOT_KEYS)?;
    let network_table = root.required_table(word::NETWORK)?;
    let network = usable(text, network_table)?;
    let admins = root
        .optional(word::ADMINS, convert::<Vec<PublicKey>>)?
        .unwrap_or_default();
    Ok(LegacyFile {
        version: 1,
        network,
        admins,
    })
}

/// Network of a file of the version before: the database already holds the
/// rest, and what the file says of the channels no longer means anything.
pub(crate) fn previous(text: &str) -> Result<LegacyFile, ParseError> {
    Ok(LegacyFile {
        version: 2,
        network: network_of(text)?,
        admins: Vec::new(),
    })
}

/// Network of a file, whatever its version and whatever else it lacks.
pub(crate) fn network_of(text: &str) -> Result<NetworkConfig, ParseError> {
    let toml = toml_of(text)?;
    let root = Fields::any(text, toml.as_table());
    let network_table = root.required_table(word::NETWORK)?;
    usable(text, network_table)
}

/// `[network]` section that can go with the state of the database: what it has
/// wrong is said of the file, not of the database.
fn usable(text: &str, table: &Table) -> Result<NetworkConfig, ParseError> {
    let network = network(&Fields::new(text, table, word::NETWORK_KEYS)?)?;
    check_ports(&network).map_err(|error| ParseError {
        location: locate::of_error(text, &error).unwrap_or(Location::START),
        problem: Problem::Document(error),
    })?;
    Ok(network)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_and_admins_survive_from_a_v1_file() {
        let key = "ab".repeat(32);
        let text = format!(
            "name = \"Ancien\"\npassword = \"secret\"\nmax_users = 3\n\
             default_bitrate_kbps = 48\nadmins = [\"{key}\"]\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 9000\naudio_port = 9001\n\
             [[channels]]\nname = \"accueil\"\ntype = \"text\"\n"
        );
        let file = legacy(&text).unwrap();
        assert_eq!(file.network.websocket_port, 9000);
        assert_eq!(file.network.audio_port, 9001);
        assert_eq!(file.admins, [PublicKey::from_hex(&key).unwrap()]);
        assert!(legacy("name = \"x\"\n").is_err(), "network required");
    }

    #[test]
    fn only_the_network_survives_from_a_v2_file() {
        let key = "ab".repeat(32);
        let text = format!(
            "config_version = 2\nname = \"Ancien\"\nshare_max_bitrate_kbps = 3000\n\
             default_bitrate_kbps = 48\nadmins = [\"{key}\"]\n\
             [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 9000\naudio_port = 9001\n\
             [playback]\nenabled = true\n\
             [[channels]]\nid = 3\nname = \"bot\"\ntype = \"voice\"\naudience = \"admins\"\n"
        );
        let file = previous(&text).unwrap();
        assert_eq!((file.version, file.network.websocket_port), (2, 9000));
        assert!(file.admins.is_empty(), "the database has them");
        assert!(
            previous("config_version = 2\n").is_err(),
            "network required"
        );
    }
}
