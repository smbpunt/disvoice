//! Icônes du jeu Lucide (https://lucide.dev, licence ISC, texte dans
//! `assets/icons/LICENSE`), embarquées dans le binaire par `include_bytes!` :
//! GPUI les lit par cette source, rien n'est lu sur le disque (F139, F140).

use std::borrow::Cow;

use disvoice_client_core::app::VoiceIcon;
use gpui::{AssetSource, SharedString};

const MIC: &str = "icons/mic.svg";
const MIC_OFF: &str = "icons/mic-off.svg";
const HEADPHONES: &str = "icons/headphones.svg";
const HEADPHONE_OFF: &str = "icons/headphone-off.svg";
/// Icône « Accueil » de la barre des serveurs (F150).
pub(crate) const HOUSE: &str = "icons/house.svg";

/// Fichiers embarqués, par chemin.
const EMBEDDED: [(&str, &[u8]); 5] = [
    (MIC, include_bytes!("../assets/icons/mic.svg")),
    (MIC_OFF, include_bytes!("../assets/icons/mic-off.svg")),
    (HEADPHONES, include_bytes!("../assets/icons/headphones.svg")),
    (
        HEADPHONE_OFF,
        include_bytes!("../assets/icons/headphone-off.svg"),
    ),
    (HOUSE, include_bytes!("../assets/icons/house.svg")),
];

/// Source des fichiers de l'interface, donnée à GPUI au lancement.
pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(EMBEDDED
            .iter()
            .find(|(embedded, _)| *embedded == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(EMBEDDED
            .iter()
            .filter(|(embedded, _)| embedded.starts_with(path))
            .map(|(embedded, _)| SharedString::from(*embedded))
            .collect())
    }
}

/// Chemin d'une icône du micro ou du casque, pour `gpui::svg`.
pub(crate) fn path(icon: VoiceIcon) -> &'static str {
    match icon {
        VoiceIcon::Mic => MIC,
        VoiceIcon::MicOff => MIC_OFF,
        VoiceIcon::Headphones => HEADPHONES,
        VoiceIcon::HeadphoneOff => HEADPHONE_OFF,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [VoiceIcon; 4] = [
        VoiceIcon::Mic,
        VoiceIcon::MicOff,
        VoiceIcon::Headphones,
        VoiceIcon::HeadphoneOff,
    ];

    /// Chaque icône se charge par la source, depuis le binaire (`Borrowed` :
    /// les octets embarqués, sans lecture de fichier), et c'est un SVG.
    #[test]
    fn every_embedded_icon_loads_from_the_binary() {
        let paths = ALL.map(path);
        for path in paths.iter().copied().chain([HOUSE]) {
            let loaded = Assets.load(path).expect("chargement").expect(path);
            assert!(matches!(loaded, Cow::Borrowed(_)), "{path} lu ailleurs");
            let text = std::str::from_utf8(&loaded).expect("texte");
            assert!(text.trim_start().starts_with("<svg"), "{path}");
            assert!(text.contains("viewBox=\"0 0 24 24\""), "{path}");
        }
        assert_eq!(Assets.list("icons/").expect("liste").len(), EMBEDDED.len());
    }

    #[test]
    fn an_unknown_path_is_not_found() {
        assert!(Assets.load("icons/inconnue.svg").expect("source").is_none());
        assert!(Assets.load("").expect("source").is_none());
    }

    #[test]
    fn each_voice_icon_has_its_own_file() {
        let mut paths = ALL.map(path).to_vec();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), ALL.len());
    }
}
