//! Lien `disvoice://` (F105) : inscription du schéma auprès du système,
//! instance unique du client, et liens reçus d'une seconde instance.
//!
//! Le texte d'un lien est transmis tel quel : son analyse et sa validation
//! sont faites par `disvoice-client-core`, jamais ici.
//!
//! - macOS : le schéma est déclaré dans `Info.plist` (`CFBundleURLTypes`),
//!   le système garde une seule instance et remet les liens à GPUI
//!   (`on_open_urls`). Rien à faire au lancement.
//! - Windows : GPUI ne transmet pas les liens. Le client s'inscrit sous
//!   `HKCU\Software\Classes\disvoice` à chaque lancement ; Windows lance
//!   `disvoice.exe -- "<lien>"`, et cette seconde instance passe le lien à
//!   la première (mutex nommé, puis canal nommé) avant de quitter. Une
//!   instance par dossier de données ([`instance_key`]).
//! - Autres systèmes : indisponible ; un lien collé reste accepté (F106).

use std::path::Path;

#[cfg(target_os = "macos")]
mod macos;
mod unavailable;
#[cfg(windows)]
mod windows;

/// Taille maximale d'un message reçu d'une autre instance, en octets.
/// Au-delà de la longueur d'un lien : un message plus long arrive tronqué
/// à cette taille et sera refusé comme trop long par le client.
pub const MAX_MESSAGE: usize = 2048;

/// Lien ou fonction indisponible sur ce système.
#[derive(Debug, thiserror::Error)]
pub enum UrlError {
    /// Pas de schéma d'URL ni d'instance unique sur ce système.
    #[error("liens disvoice:// non pris en charge sur ce système")]
    Unavailable,
    /// Appel au système refusé.
    #[error("liens disvoice:// : {0}")]
    System(String),
}

/// Rôle de ce processus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instance {
    /// Première instance : elle affiche l'interface et reçoit les liens
    /// des suivantes.
    Primary,
    /// Une instance tourne déjà et a reçu le lien (ou l'ordre de passer au
    /// premier plan) : ce processus doit quitter.
    Forwarded,
}

/// Ce qu'une autre instance transmet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    /// Texte d'un lien, non vérifié.
    Link(String),
    /// Lancement sans lien : passer au premier plan.
    Activate,
}

/// Clé d'une instance, tirée du chemin de son dossier de données (en
/// UTF-16, comme Windows le donne) : 16 chiffres hexadécimaux, FNV-1a sur
/// 64 bits, lettres ASCII mises en minuscules (chemins Windows insensibles
/// à la casse). Deux dossiers distincts donnent deux instances.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn instance_key(path: impl IntoIterator<Item = u16>) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let hash = path
        .into_iter()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) => u16::from(byte.to_ascii_lowercase()),
            Err(_) => unit,
        })
        .flat_map(u16::to_le_bytes)
        .fold(OFFSET, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        });
    format!("{hash:016x}")
}

/// Inscrit le schéma `disvoice://` pour ce programme, si le système le
/// demande au lancement (Windows).
pub fn register_scheme() -> Result<(), UrlError> {
    #[cfg(target_os = "macos")]
    return macos::register_scheme();
    #[cfg(windows)]
    return windows::register_scheme();
    #[cfg(not(any(target_os = "macos", windows)))]
    unavailable::register_scheme()
}

/// Prend la place de première instance pour ce dossier de données, ou
/// passe `link` à celle qui tourne déjà. En première instance, `deliver`
/// est appelé, depuis un autre fil, pour chaque lien reçu ensuite d'une
/// seconde instance.
pub fn claim_instance(
    link: Option<&str>,
    data_dir: &Path,
    deliver: impl Fn(Received) + Send + 'static,
) -> Result<Instance, UrlError> {
    #[cfg(target_os = "macos")]
    return macos::claim_instance(link, data_dir, deliver);
    #[cfg(windows)]
    return windows::claim_instance(link, data_dir, deliver);
    #[cfg(not(any(target_os = "macos", windows)))]
    unavailable::claim_instance(link, data_dir, deliver)
}

#[cfg(test)]
mod tests {
    use super::instance_key;

    fn key(path: &str) -> String {
        instance_key(path.encode_utf16())
    }

    /// Un dossier, une instance : la clé suit le dossier, sans casse.
    #[test]
    fn the_instance_follows_the_data_directory() {
        let alice = key("C:\\Users\\Bob\\disvoice-alice");
        assert_eq!(alice.len(), 16);
        assert!(alice.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(alice, key("c:\\users\\bob\\DISVOICE-ALICE"));
        assert_ne!(alice, key("C:\\Users\\Bob\\disvoice-bob"));
        assert_ne!(key("C:\\é"), key("C:\\É"));
    }
}
