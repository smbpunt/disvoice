//! Lecture d'un fichier à l'ancien format (V1, sans `config_version`),
//! limitée à ce qui survit au passage au fichier miroir : le réseau et les
//! admins. Il n'est jamais appliqué tel quel (« absent = supprimé »
//! effacerait les canaux créés depuis les clients).

use disvoice_protocol::PublicKey;

use super::super::NetworkConfig;
use super::super::vocabulary as word;
use super::fields::{Fields, convert};
use super::{ParseError, network, toml_of};

/// Champs admis à la racine d'un fichier V1.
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

/// Ce qu'un fichier V1 transmet au miroir neuf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LegacyFile {
    /// Adresse et ports d'écoute.
    pub(crate) network: NetworkConfig,
    /// Clés publiques des admins.
    pub(crate) admins: Vec<PublicKey>,
}

/// Réseau et admins d'un fichier V1.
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
        assert!(legacy("name = \"x\"\n").is_err(), "réseau obligatoire");
    }
}
