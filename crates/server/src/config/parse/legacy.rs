//! Reading of an old-format file (V1, without `config_version`),
//! limited to what survives the move to the mirror file: the network and the
//! admins. It is never applied as is ("absent = deleted"
//! would erase the channels created from the clients).

use disvoice_protocol::PublicKey;

use super::super::NetworkConfig;
use super::super::vocabulary as word;
use super::fields::{Fields, convert};
use super::{ParseError, network, toml_of};

/// Fields allowed at the root of a V1 file.
const LEGACY_ROOT_KEYS: &[&str] = &[
    word::NAME,
    word::PASSWORD,
    word::MAX_USERS,
    word::DEFAULT_BITRATE,
    word::ADMINS,
    word::NETWORK,
    word::CHANNELS,
    word::CATEGORIES,
];

/// What a V1 file passes on to the new mirror.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LegacyFile {
    /// Listening address and ports.
    pub(crate) network: NetworkConfig,
    /// Public keys of the admins.
    pub(crate) admins: Vec<PublicKey>,
}

/// Network and admins of a V1 file.
pub(crate) fn legacy(text: &str) -> Result<LegacyFile, ParseError> {
    let toml = toml_of(text)?;
    let root = Fields::new(text, toml.as_table(), LEGACY_ROOT_KEYS)?;
    let network_table = root.required_table(word::NETWORK)?;
    let network = network(&Fields::new(text, network_table, word::NETWORK_KEYS)?)?;
    let admins = root
        .optional(word::ADMINS, convert::<Vec<PublicKey>>)?
        .unwrap_or_default();
    Ok(LegacyFile { network, admins })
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
}
